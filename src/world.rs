use bevy::prelude::*;
use std::collections::HashMap;
use std::fs;

use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy, ModelCache};
use crate::player::FollowCamera;

#[derive(Clone, Debug)]
struct DrawRow {
    model: String,
    texkind: char,
    texture: String,
    frame: usize,
    scale: [f32; 3],
    rot_z: f32,
    offset: [f32; 3],
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct GroupKey {
    scale: [u32; 3],
    rot: u32,
    offset: [u32; 3],
}

#[derive(Resource, Default)]
pub struct CollisionWorld {
    pub chunks: Vec<CollisionChunk>,
    pub masks: HashMap<String, Vec<bool>>,
}

const COLLISION_TILE_HALF: f32 = 576.0;
const COLLISION_TILE_SIZE: f32 = 1152.0;
const COLLISION_MASK_SIZE: usize = 256;

pub struct CollisionChunk {
    pub x: f32,
    pub y: f32,
    pub gif: String,
}

impl CollisionWorld {
    pub fn blocked(&self, x: f32, y: f32) -> bool {
        for chunk in &self.chunks {
            // The original map pieces spawn their 256px collision sprite at
            // `(piece.x - 576, piece.y - 576)` with a 4.5x scale.
            let u = ((x - (chunk.x - COLLISION_TILE_HALF)) / COLLISION_TILE_SIZE
                * COLLISION_MASK_SIZE as f32)
                .floor() as i32;
            let v = ((y - (chunk.y - COLLISION_TILE_HALF)) / COLLISION_TILE_SIZE
                * COLLISION_MASK_SIZE as f32)
                .floor() as i32;
            if !(0..COLLISION_MASK_SIZE as i32).contains(&u)
                || !(0..COLLISION_MASK_SIZE as i32).contains(&v)
            {
                continue;
            }
            if let Some(mask) = self.masks.get(&chunk.gif) {
                let index = v as usize * COLLISION_MASK_SIZE + u as usize;
                if mask.get(index).copied().unwrap_or(false) {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Resource)]
pub struct SeaTexture(pub Handle<Image>);

#[derive(Component)]
pub(crate) struct SkyDome;

pub fn setup_world(
    mut commands: Commands,
    cache: Res<ModelCache>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut draw_rows: HashMap<String, Vec<DrawRow>> = HashMap::new();
    let defs = include_str!("../assets/world_defs.tsv");
    for (i, line) in defs.lines().enumerate() {
        if i == 0 || line.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 12 {
            continue;
        }
        let row = DrawRow {
            model: p[1].to_string(),
            texkind: p[2].chars().next().unwrap_or('b'),
            texture: p[3].to_string(),
            frame: p[4].parse().unwrap_or(0),
            scale: [
                p[5].parse().unwrap_or(1.0),
                p[6].parse().unwrap_or(1.0),
                p[7].parse().unwrap_or(1.0),
            ],
            rot_z: p[8].parse().unwrap_or(0.0),
            offset: [
                p[9].parse().unwrap_or(0.0),
                p[10].parse().unwrap_or(0.0),
                p[11].parse().unwrap_or(0.0),
            ],
        };
        draw_rows.entry(p[0].to_string()).or_default().push(row);
    }

    let mut image_cache: HashMap<String, Handle<Image>> = HashMap::new();
    let mut material_cache: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let mut object_meshes: HashMap<String, Vec<(Handle<Mesh>, Handle<StandardMaterial>)>> =
        HashMap::new();

    for (object, rows) in &draw_rows {
        let mut groups: Vec<(GroupKey, Vec<&DrawRow>)> = Vec::new();
        for row in rows {
            let key = GroupKey {
                scale: row.scale.map(f32::to_bits),
                rot: row.rot_z.to_bits(),
                offset: row.offset.map(f32::to_bits),
            };
            if let Some((_, group)) = groups.iter_mut().find(|(k, _)| *k == key) {
                group.push(row);
            } else {
                groups.push((key, vec![row]));
            }
        }

        let mut object_mesh_list = Vec::new();
        for (key, group) in groups {
            let scale = [
                f32::from_bits(key.scale[0]),
                f32::from_bits(key.scale[1]),
                f32::from_bits(key.scale[2]),
            ];
            let rot = f32::from_bits(key.rot);
            let offset = [
                f32::from_bits(key.offset[0]),
                f32::from_bits(key.offset[1]),
                f32::from_bits(key.offset[2]),
            ];

            let mut by_texture: HashMap<String, Vec<&DrawRow>> = HashMap::new();
            for row in group {
                by_texture.entry(texture_key(row)).or_default().push(row);
            }

            for (texkey, texrows) in by_texture {
                let mut positions = Vec::new();
                let mut uvs = Vec::new();
                let mut indices = Vec::new();
                let (sin, cos) = rot.to_radians().sin_cos();
                for row in &texrows {
                    let Some(model) = cache.models.get(&row.model) else {
                        warn!("missing model {}", row.model);
                        continue;
                    };
                    let base = positions.len() as u32;
                    for (v, uv) in model.verts.iter().zip(model.uvs.iter()) {
                        let x = v[0] * scale[0];
                        let y = v[1] * scale[1];
                        let z = v[2] * scale[2];
                        let rx = x * cos - y * sin;
                        let ry = x * sin + y * cos;
                        let p = [rx + offset[0], ry + offset[1], z + offset[2]];
                        positions.push(gm_to_bevy(p).to_array());
                        uvs.push(*uv);
                    }
                    let count = model.verts.len() as u32;
                    let mut i = 0;
                    while i + 2 < count {
                        indices.push(base + i);
                        indices.push(base + i + 1);
                        indices.push(base + i + 2);
                        i += 3;
                    }
                }
                if indices.is_empty() {
                    continue;
                }
                let mesh = meshes.add(build_mesh(positions, uvs, indices));
                let material = material_for(
                    &texkey,
                    texrows[0],
                    &asset_server,
                    &mut materials,
                    &mut image_cache,
                    &mut material_cache,
                );
                object_mesh_list.push((mesh, material));
            }
        }
        if !object_mesh_list.is_empty() {
            object_meshes.insert(object.clone(), object_mesh_list);
        }
    }

    // Spawn all room instances that have a static definition.
    let room = include_str!("../assets/room399.tsv");
    let skip: Vec<String> = std::env::var("CL3_SKIP")
        .map(|s| s.split(',').map(|x| x.trim().to_string()).collect())
        .unwrap_or_default();
    let mut spawned = 0;
    for line in room.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 3 {
            continue;
        }
        let name = p[0];
        if skip.iter().any(|s| s == name) {
            continue;
        }
        let x: f32 = p[1].parse().unwrap_or(0.0);
        let y: f32 = p[2].parse().unwrap_or(0.0);
        if let Some(list) = object_meshes.get(name) {
            for (mesh, material) in list {
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(x, 0.0, y),
                ));
                spawned += 1;
            }
        }
    }
    info!("spawned {} static map entities", spawned);

    // Sea plane.
    let sea_handle = asset_server.load("textures/s_tex_sea_0.png");
    let sea_material = materials.add(StandardMaterial {
        base_color_texture: Some(sea_handle.clone()),
        unlit: true,
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    });
    let sea_mesh = meshes.add(make_sea_mesh());
    commands.spawn((
        Mesh3d(sea_mesh),
        MeshMaterial3d(sea_material),
        Transform::default(),
    ));
    commands.insert_resource(SeaTexture(sea_handle));

    // Use the original game's sky texture on a camera-centered dome. This replaces the
    // flat blue clear-color wash while keeping the original horizon and cloud art.
    let sky_texture = asset_server.load("textures/b_back_sky.png");
    let sky_material = materials.add(StandardMaterial {
        base_color_texture: Some(sky_texture),
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    });
    let sky_mesh = meshes.add(make_sky_mesh());
    commands.spawn((
        SkyDome,
        Mesh3d(sky_mesh),
        MeshMaterial3d(sky_material),
        Transform::default(),
    ));

    // Collision world.
    let mut collision = CollisionWorld::default();
    let mut gif_to_mask: HashMap<String, Vec<bool>> = HashMap::new();
    if let Ok(entries) = fs::read_dir(asset_root().join("collisions")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("png") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(img) = image::open(&path) {
                let rgba = img.to_rgba8();
                if rgba.dimensions() != (COLLISION_MASK_SIZE as u32, COLLISION_MASK_SIZE as u32) {
                    warn!(
                        "skipping collision mask {} with unexpected size {}x{} (expected 256x256)",
                        stem,
                        rgba.width(),
                        rgba.height()
                    );
                    continue;
                }
                let mut mask = vec![false; 256 * 256];
                for (i, px) in rgba.pixels().enumerate() {
                    if i >= mask.len() {
                        break;
                    }
                    let [r, g, b, _a] = px.0;
                    // Collision GIFs use a keyed green floor color, with darker
                    // anti-aliased variants around roads and walkable edges. Classify
                    // the green channel relationship rather than a bright-only cutoff;
                    // near-black building pixels remain solid.
                    let free = g >= 35 && g.saturating_sub(r) >= 18 && g as u32 > b as u32 * 2;
                    mask[i] = !free;
                }
                gif_to_mask.insert(stem.to_string(), mask);
            }
        }
    }
    let mut collision_defs: HashMap<String, String> = HashMap::new();
    for (i, line) in include_str!("../assets/collisions.tsv").lines().enumerate() {
        if i == 0 || line.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() >= 3 {
            collision_defs.insert(p[0].to_string(), p[2].to_string());
        }
    }
    // object7193's collision object is not named like the others.
    collision_defs.insert("object7193".to_string(), "mp28col1".to_string());
    for line in room.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 3 {
            continue;
        }
        if let Some(gif) = collision_defs.get(p[0]) {
            collision.chunks.push(CollisionChunk {
                x: p[1].parse().unwrap_or(0.0),
                y: p[2].parse().unwrap_or(0.0),
                gif: gif.clone(),
            });
        }
    }
    collision.masks = gif_to_mask;
    for chunk in &collision.chunks {
        if !collision.masks.contains_key(&chunk.gif) {
            warn!(
                "map collision chunk at ({:.0}, {:.0}) references missing mask {}",
                chunk.x, chunk.y, chunk.gif
            );
        }
    }
    info!("collision chunks: {}", collision.chunks.len());
    commands.insert_resource(collision);
}

pub fn follow_sky_dome(
    camera: Query<&Transform, (With<FollowCamera>, Without<SkyDome>)>,
    mut sky: Query<&mut Transform, With<SkyDome>>,
) {
    let (Ok(camera), Ok(mut sky)) = (camera.single(), sky.single_mut()) else {
        return;
    };
    sky.translation = camera.translation;
}

fn make_sky_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    use std::f32::consts::{PI, TAU};

    let radius = 5900.0;
    let latitudes = 32u32;
    let longitudes = 64u32;
    let mut positions = Vec::with_capacity(((latitudes + 1) * (longitudes + 1)) as usize);
    let mut uvs = Vec::with_capacity(positions.capacity());

    for lat in 0..=latitudes {
        let theta = PI * lat as f32 / latitudes as f32;
        let (sin_theta, cos_theta) = theta.sin_cos();
        let v = (theta / (PI * 0.5)).clamp(0.0, 1.0) * 0.5;
        for lon in 0..=longitudes {
            let u = lon as f32 / longitudes as f32;
            let phi = TAU * u;
            positions.push([
                radius * sin_theta * phi.cos(),
                radius * cos_theta,
                radius * sin_theta * phi.sin(),
            ]);
            // The source sky texture's lower half is its mirrored reflection. Stretch
            // the actual sky half to the upper hemisphere and hold its horizon below.
            uvs.push([u, v]);
        }
    }

    let mut indices = Vec::with_capacity((latitudes * longitudes * 6) as usize);
    for lat in 0..latitudes {
        for lon in 0..longitudes {
            let top_left = lat * (longitudes + 1) + lon;
            let bottom_left = top_left + longitudes + 1;
            indices.extend([
                top_left,
                bottom_left,
                top_left + 1,
                top_left + 1,
                bottom_left,
                bottom_left + 1,
            ]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

fn texture_key(row: &DrawRow) -> String {
    if row.texkind == 's' {
        format!("s_{}_{}", row.texture, row.frame)
    } else {
        format!("b_{}", row.texture)
    }
}

fn is_cutout(texture: &str) -> bool {
    let t = texture.to_ascii_lowercase();
    t.contains("plant")
        || t.contains("tree")
        || t.contains("fence")
        || t.contains("seaside")
        || t.contains("sign")
        || t.contains("sky")
        || t.contains("light")
        || t.contains("glass")
        || t.contains("window")
}

fn material_for(
    key: &str,
    row: &DrawRow,
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    image_cache: &mut HashMap<String, Handle<Image>>,
    material_cache: &mut HashMap<String, Handle<StandardMaterial>>,
) -> Handle<StandardMaterial> {
    if let Some(handle) = material_cache.get(key) {
        return handle.clone();
    }
    let path = format!("textures/{key}.png");
    let image = image_cache
        .entry(key.to_string())
        .or_insert_with(|| asset_server.load(path))
        .clone();
    let texture_path = asset_root().join("textures").join(format!("{key}.png"));
    let has_transparency = image::open(texture_path)
        .map(|texture| texture.to_rgba8().pixels().any(|pixel| pixel.0[3] < 255))
        .unwrap_or(false);
    let texture_name = row.texture.to_ascii_lowercase();
    let alpha_mode = if texture_name.contains("shadow") {
        AlphaMode::Blend
    } else if row.texkind == 's' || has_transparency || is_cutout(&row.texture) {
        AlphaMode::Mask(0.4)
    } else {
        AlphaMode::Opaque
    };
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(image),
        unlit: true,
        // The original camera disables backface culling for the map meshes.
        cull_mode: None,
        perceptual_roughness: 1.0,
        alpha_mode,
        ..default()
    });
    material_cache.insert(key.to_string(), material.clone());
    material
}

fn make_sea_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let size = 20000.0f32;
    let center = [6000.0f32, 5000.0f32];
    let z = -3.0f32;
    let corners = [
        [center[0] - size / 2.0, center[1] - size / 2.0],
        [center[0] + size / 2.0, center[1] - size / 2.0],
        [center[0] + size / 2.0, center[1] + size / 2.0],
        [center[0] - size / 2.0, center[1] + size / 2.0],
    ];
    let mut positions = Vec::new();
    for c in corners {
        positions.push(gm_to_bevy([c[0], c[1], z]).to_array());
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// Ensure the sea texture repeats rather than clamping at the edges.
pub fn configure_sea_sampler(
    sea: Res<SeaTexture>,
    mut images: ResMut<Assets<Image>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let Some(mut image) = images.get_mut(&sea.0) else {
        return;
    };
    use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: bevy::image::ImageFilterMode::Nearest,
        min_filter: bevy::image::ImageFilterMode::Nearest,
        ..default()
    });
    *done = true;
}
