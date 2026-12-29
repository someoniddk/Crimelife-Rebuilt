use bevy::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ModelData {
    pub verts: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub normals: Vec<[f32; 3]>,
}

#[derive(Resource, Default)]
pub struct ModelCache {
    pub models: HashMap<String, ModelData>,
}

/// Beside the program in a finished build, in the project while developing.
pub fn asset_root() -> PathBuf {
    #[cfg(target_os = "android")]
    return crate::android::asset_root();
    #[cfg(not(target_os = "android"))]
    {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join("assets")));
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    beside
        .into_iter()
        .chain([project])
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| PathBuf::from("assets"))
    }
}

fn parse_model(text: &str) -> Option<ModelData> {
    let mut verts = Vec::new();
    let mut uvs = Vec::new();
    let mut normals = Vec::new();
    for line in text.lines().skip(3) {
        let mut it = line.split_whitespace();
        let Some(kind) = it.next() else { continue };
        let nums: Vec<f32> = it.filter_map(|s| s.parse::<f32>().ok()).collect();
        // `d3d_model_vertex_normal_texture` and `d3d_model_vertex_texture`; the
        // second has no normal, and its texture coordinates follow the position.
        let (normal, uv) = match kind {
            "8" if nums.len() >= 8 => ([nums[3], nums[4], nums[5]], [nums[6], nums[7]]),
            "4" if nums.len() >= 5 => ([0.0, 0.0, 1.0], [nums[3], nums[4]]),
            _ => continue,
        };
        verts.push([nums[0], nums[1], nums[2]]);
        normals.push(normal);
        uvs.push(uv);
    }
    if verts.is_empty() {
        return None;
    }
    Some(ModelData {
        verts,
        uvs,
        normals,
    })
}

/// A file of the game's assets, or the copy of a mod that replaces it.
pub fn asset(path: &str) -> PathBuf {
    crate::mods::find_file(crate::mods::installed(), &asset_root(), path)
}

/// Every model of the game, and those of the mods, the first mod's first.
pub fn load_model_cache() -> ModelCache {
    let mut cache = ModelCache::default();
    let mods = crate::mods::active().filter(|found| found.has_assets).collect::<Vec<_>>();
    let folders = mods
        .iter()
        .rev()
        .map(|found| found.root.join(crate::mods::ASSETS_FOLDER).join("models"));
    for dir in std::iter::once(asset_root().join("models")).chain(folders) {
        load_models(&mut cache, &dir);
    }
    info!("loaded {} models", cache.models.len());
    cache
}

fn load_models(cache: &mut ModelCache, dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("mod") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(model) = parse_model(&text) {
                cache.models.insert(stem.to_string(), model);
            }
        }
    }
}

/// Transform a model-local GameMaker coordinate into Bevy world space.
/// GameMaker local axes: +x forward, +y right, +z up.
/// GameMaker world axes: +x east, +y south, +z up.
/// Bevy: +x east, +y up, +z south.
pub fn gm_to_bevy(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[2], p[1])
}

pub struct Part<'a> {
    pub model: &'a str,
    pub scale: [f32; 3],
    pub translation: [f32; 3],
    /// Rotation around the model's local y axis (limb swing), degrees.
    pub rot_y: f32,
}

/// Append a model into an existing vertex/uv/index buffer with a local transform.
/// The local transform is applied in GameMaker model space, then converted to Bevy.
pub fn append_part(
    cache: &ModelCache,
    part: &Part,
    positions: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) -> bool {
    let Some(model) = cache.models.get(part.model) else {
        warn!("missing model {}", part.model);
        return false;
    };
    let base = positions.len() as u32;
    let (sy, cy) = part.rot_y.to_radians().sin_cos();
    for (v, uv) in model.verts.iter().zip(model.uvs.iter()) {
        let x = v[0] * part.scale[0];
        let y = v[1] * part.scale[1];
        let z = v[2] * part.scale[2];
        // rotation around local y (right axis): swings forward/back
        let rx = x * cy + z * sy;
        let rz = -x * sy + z * cy;
        let p = [
            rx + part.translation[0],
            y + part.translation[1],
            rz + part.translation[2],
        ];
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
    true
}

pub fn build_mesh(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, indices: Vec<u32>) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut normals = Vec::with_capacity(positions.len());
    normals.resize(positions.len(), [0.0, 1.0, 0.0]);
    for tri in indices.chunks_exact(3) {
        let a = Vec3::from(positions[tri[0] as usize]);
        let b = Vec3::from(positions[tri[1] as usize]);
        let c = Vec3::from(positions[tri[2] as usize]);
        let n = (b - a).cross(c - a).normalize_or_zero().to_array();
        for &idx in tri {
            normals[idx as usize] = n;
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// `d3d_draw_wall`: an upright rectangle; the texture starts at corner 1.
pub fn wall_mesh([x1, y1, z1]: [f32; 3], [x2, y2, z2]: [f32; 3]) -> Mesh {
    quad_mesh([[x1, y1, z1], [x2, y2, z1], [x2, y2, z2], [x1, y1, z2]])
}

/// `d3d_draw_floor` at height `z`.
pub fn floor_mesh([x1, y1]: [f32; 2], [x2, y2]: [f32; 2], z: f32) -> Mesh {
    quad_mesh([[x1, y1, z], [x2, y1, z], [x2, y2, z], [x1, y2, z]])
}

fn quad_mesh(corners: [[f32; 3]; 4]) -> Mesh {
    build_mesh(
        corners.map(|corner| gm_to_bevy(corner).to_array()).to_vec(),
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        vec![0, 1, 2, 0, 2, 3],
    )
}

/// The usual material: textured, unlit, seen from both sides.
pub fn cutout_material(texture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(texture),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.25),
        perceptual_roughness: 1.0,
        ..default()
    }
}

/// Build a mesh from several parts that share one texture.
pub fn build_parts_mesh(cache: &ModelCache, parts: &[Part]) -> Option<Mesh> {
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for part in parts {
        append_part(cache, part, &mut positions, &mut uvs, &mut indices);
    }
    if indices.is_empty() {
        return None;
    }
    Some(build_mesh(positions, uvs, indices))
}
