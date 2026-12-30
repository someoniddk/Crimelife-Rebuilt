use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, OnceLock};

use crate::cities::City;
use crate::clock::Clock;
use crate::torina::TorinaPlan;
use crate::island;
use crate::layers::{separate, Triangle};
use crate::modelfmt::{
    asset_root, build_mesh, cutout_material, gm_to_bevy, wall_mesh, ModelCache,
};
use crate::player::{FollowCamera, PlayerState};
use crate::quality::Scenery;
use crate::street::{posts, stands_alone, Post};
use crate::textures::Tiles;
use crate::water::{Sea, SEA_FRAMES, SURF_FRAMES};
use crate::winter;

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

#[derive(Resource, Default)]
pub struct CollisionWorld {
    chunks: Vec<CollisionChunk>,
    /// The shorelines: people on foot keep to the land, but not the player.
    shores: Vec<CollisionChunk>,
    /// Where the coast pieces have water, `sea_par` of the original.
    seas: Vec<CollisionChunk>,
    /// Tiles of the map that hold any piece; beyond them lies the open sea.
    tiles: HashSet<(i32, i32)>,
    buildings: Vec<Building>,
    heights: HeightMap,
    rooms: Vec<RoomPlan>,
    /// Poles and phone booths.
    pub posts: Vec<Post>,
    /// What is solid in Torina City, once one is there.
    pub torina: Option<TorinaPlan>,
    /// The vacation island, far out in Seaside's sea.
    island: Option<island::Plan>,
    /// What lies where of the pieces above, made when first needed.
    index: OnceLock<PieceIndex>,
}

/// Which map pieces reach into each square of Seaside City, so that nobody has
/// to ask all of them.
struct PieceIndex {
    low: Vec2,
    width: usize,
    squares: Vec<Square>,
}

#[derive(Default, Clone)]
struct Square {
    chunks: Vec<u16>,
    shores: Vec<u16>,
    buildings: Vec<u16>,
}

const SQUARE: f32 = 144.0;

impl PieceIndex {
    fn new(world: &CollisionWorld) -> Self {
        let half = Vec2::splat(COLLISION_TILE_HALF);
        let around = |chunk: &CollisionChunk| {
            let middle = Vec2::new(chunk.x, chunk.y);
            (middle - half, middle + half)
        };
        let chunks: Vec<_> = world.chunks.iter().map(around).collect();
        let shores: Vec<_> = world.shores.iter().map(around).collect();
        let buildings: Vec<_> =
            world.buildings.iter().map(|house| (house.corner, house.corner + house.size)).collect();
        let all = || chunks.iter().chain(&shores).chain(&buildings);
        let low = all().fold(Vec2::INFINITY, |low, area| low.min(area.0)) - 1.0;
        let high = all().fold(Vec2::NEG_INFINITY, |high, area| high.max(area.1)) + 1.0;
        if !(low.is_finite() && high.is_finite()) {
            return Self { low: Vec2::ZERO, width: 0, squares: Vec::new() };
        }
        let size = ((high - low) / SQUARE).ceil().as_uvec2();
        let width = size.x as usize;
        let mut squares = vec![Square::default(); width * size.y as usize];
        let mut enter = |areas: &[(Vec2, Vec2)], list: fn(&mut Square) -> &mut Vec<u16>| {
            for (number, (from, to)) in areas.iter().enumerate() {
                // A little more, so that no rounding leaves an edge out.
                let from = ((*from - low - 0.5) / SQUARE).floor().max(Vec2::ZERO).as_uvec2();
                let to = ((*to - low + 0.5) / SQUARE).floor().as_uvec2().min(size - 1);
                for y in from.y..=to.y {
                    for x in from.x..=to.x {
                        list(&mut squares[y as usize * width + x as usize]).push(number as u16);
                    }
                }
            }
        };
        enter(&chunks, |square| &mut square.chunks);
        enter(&shores, |square| &mut square.shores);
        enter(&buildings, |square| &mut square.buildings);
        Self { low, width, squares }
    }

    fn square(&self, x: f32, y: f32) -> Option<&Square> {
        let at = ((Vec2::new(x, y) - self.low) / SQUARE).floor();
        if at.min_element() < 0.0 || at.x >= self.width as f32 {
            return None;
        }
        self.squares.get(at.y as usize * self.width + at.x as usize)
    }
}

/// Rooms inside buildings lie this far east of the town.
pub const INDOORS: f32 = 16_000.0;
/// People see, and shoot, over everything lower than this.
const FURNITURE: f32 = 23.0;
pub const CEILING: f32 = 70.0;
const LEGS: f32 = 15.0;

/// Where walls and furniture stand in a room, and how high they are.
pub struct RoomPlan {
    pub corner: Vec2,
    pub width: u32,
    /// One height for each pixel, 0 where the floor is free.
    pub heights: Vec<u8>,
}

impl RoomPlan {
    fn height(&self, point: Vec2) -> Option<f32> {
        let local = (point - self.corner).floor();
        if local.min_element() < 0.0 || local.x >= self.width as f32 {
            return None;
        }
        let index = local.y as usize * self.width as usize + local.x as usize;
        self.heights.get(index).map(|height| *height as f32)
    }
}

const HEIGHT_CELL: f32 = 16.0;
const HEIGHT_COLUMNS: usize = 800;
const HEIGHT_ROWS: usize = 640;

/// Top of whatever stands in each small square of the map. The original's
/// collision masks are flat, so a garden fence would stop a bullet that passes
/// high above it.
#[derive(Default)]
struct HeightMap(Vec<f32>);

impl HeightMap {
    fn new(triangles: &[Triangle]) -> Self {
        let mut heights = vec![0.0; HEIGHT_COLUMNS * HEIGHT_ROWS];
        for triangle in triangles {
            let [a, b, c] = triangle.corners;
            let pieces = ((b - a).length().max((c - a).length()) / 10.0).ceil() as u32 + 1;
            for i in 0..=pieces {
                for j in 0..=pieces - i {
                    let point = a
                        + (b - a) * (i as f32 / pieces as f32)
                        + (c - a) * (j as f32 / pieces as f32);
                    if let Some(index) = Self::index(Vec2::new(point.x, point.z)) {
                        heights[index] = point.y.max(heights[index]);
                    }
                }
            }
        }
        Self(heights)
    }

    fn index(point: Vec2) -> Option<usize> {
        let cell = (point / HEIGHT_CELL).floor();
        let inside = cell.min_element() >= 0.0
            && cell.x < HEIGHT_COLUMNS as f32
            && cell.y < HEIGHT_ROWS as f32;
        inside.then(|| cell.y as usize * HEIGHT_COLUMNS + cell.x as usize)
    }
}

/// Standing buildings are solid objects of their own in the original. The
/// footprint is the object's sprite: the sprite and its x/y scale.
const BUILDINGS: &[(&str, &str, f32, f32)] = &[
    ("build_Paintjobs", "s_sprite2613_0", 1.0, 1.0),
    ("obj_CarJob", "s_sprite2613_0", 1.1, 1.1),
    ("obj_garage1closed", "s_sprite2_0", 0.9, 0.9),
    ("obj_bank", "s_sprite6598_0", 5.6, 5.6),
    ("obj_build1", "s_sprite2_0", 5.3, 2.0),
    ("obj_gastas", "s_sprite6599_0", 2.7, 2.7),
    ("obj_seahouse", "s_sprite5110_0", 1.0, 1.0),
    ("obj_trainstop", "s_sprite5156_0", 4.0, 1.2),
    ("obj_wagon", "s_sprite17_0", 1.8, 1.4),
    ("train_signs", "s_sprite6476_0", 3.0, 3.0),
    ("obj_box", "s_sprite5124_0", 1.0, 1.0),
    ("object7153crane", "s_sprite5153_0", 3.05, 3.05),
    ("object7267build", "s_sprite2_0", 1.0, 1.0),
    ("object7309burg", "s_sprite2_0", 1.4, 1.4),
    ("object7446online", "s_sprite2_0", 1.4, 1.4),
    ("object7411carshop", "s_sprite2_0", 2.8, 1.3),
];

struct Building {
    /// Top-left corner of the footprint and its size in room pixels.
    corner: Vec2,
    size: Vec2,
    footprint: Arc<Footprint>,
}

struct Footprint {
    width: u32,
    height: u32,
    solid: Vec<bool>,
}

impl Building {
    fn blocks(&self, x: f32, y: f32) -> bool {
        let local = (Vec2::new(x, y) - self.corner) / self.size;
        if local.min_element() < 0.0 || local.max_element() >= 1.0 {
            return false;
        }
        let column = (local.x * self.footprint.width as f32) as u32;
        let row = (local.y * self.footprint.height as f32) as u32;
        self.footprint.solid[(row * self.footprint.width + column) as usize]
    }
}

fn load_buildings(room: &str) -> Vec<Building> {
    let mut footprints: HashMap<&str, Option<Arc<Footprint>>> = HashMap::new();
    let mut buildings = Vec::new();
    for (name, x, y) in room_objects(room) {
        let Some((_, sprite, scale_x, scale_y)) = BUILDINGS.iter().find(|entry| entry.0 == name)
        else {
            continue;
        };
        let footprint = footprints.entry(sprite).or_insert_with(|| {
            let path = asset_root().join(format!("textures/{sprite}.png"));
            match image::open(&path) {
                Ok(image) => {
                    let image = image.to_rgba8();
                    Some(Arc::new(Footprint {
                        width: image.width(),
                        height: image.height(),
                        solid: image.pixels().map(|pixel| pixel.0[3] > 127).collect(),
                    }))
                }
                Err(error) => {
                    warn!("cannot load footprint {}: {error}", path.display());
                    None
                }
            }
        });
        if let Some(footprint) = footprint {
            let size = Vec2::new(
                footprint.width as f32 * scale_x,
                footprint.height as f32 * scale_y,
            );
            buildings.push(Building {
                // Every one of these sprites has its origin in the middle.
                corner: Vec2::new(x, y) - size / 2.0,
                size,
                footprint: footprint.clone(),
            });
        }
    }
    buildings
}

/// Name and position of every object placed in the town's room.
pub fn room_objects(room: &str) -> impl Iterator<Item = (&str, f32, f32)> {
    room.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        Some((
            fields.next()?,
            fields.next()?.parse().ok()?,
            fields.next()?.parse().ok()?,
        ))
    })
}

/// How far to turn the model of a placed object.
pub fn placed_rotation(room: &str, name: &str, x: f32, y: f32) -> f32 {
    let direction = placed_direction(room, name, x, y);
    match direction {
        Some(direction) if stands_alone(name) => direction + 90.0,
        other => other.unwrap_or(0.0),
    }
}

/// Which way a placed object faces. The room editor of the original cannot turn
/// objects, so invisible markers lying on top of them do it when the game starts.
pub fn placed_direction(room: &str, name: &str, x: f32, y: f32) -> Option<f32> {
    // This one turns itself in its create event.
    if name == "obj_garage1closed" {
        return Some(180.0);
    }
    room_objects(room)
        .filter(|(_, marker_x, marker_y)| *marker_x == x && *marker_y == y)
        .find_map(|(marker, _, _)| match marker {
            "object2769" => Some(0.0),
            "object2770" => Some(270.0),
            "object2771" => Some(180.0),
            "object2772" => Some(90.0),
            _ => None,
        })
}

const COLLISION_TILE_HALF: f32 = 576.0;
const COLLISION_TILE_SIZE: f32 = 1152.0;
const COLLISION_MASK_SIZE: usize = 256;

struct CollisionChunk {
    x: f32,
    y: f32,
    mask: Arc<[bool]>,
}

impl CollisionChunk {
    /// Whether the mask is set at a point; `None` off the mask.
    fn at(&self, x: f32, y: f32) -> Option<bool> {
        // The original map pieces spawn their 256px collision sprite at
        // `(piece.x - 576, piece.y - 576)` with a 4.5x scale.
        let u = ((x - (self.x - COLLISION_TILE_HALF)) / COLLISION_TILE_SIZE
            * COLLISION_MASK_SIZE as f32)
            .floor() as i32;
        let v = ((y - (self.y - COLLISION_TILE_HALF)) / COLLISION_TILE_SIZE
            * COLLISION_MASK_SIZE as f32)
            .floor() as i32;
        let size = 0..COLLISION_MASK_SIZE as i32;
        if !size.contains(&u) || !size.contains(&v) {
            return None;
        }
        Some(self.mask[v as usize * COLLISION_MASK_SIZE + u as usize])
    }
}

/// The map tile a point lies on.
fn tile_of(x: f32, y: f32) -> (i32, i32) {
    let corner = |first: f32, at: f32| ((at - first + COLLISION_TILE_HALF) / COLLISION_TILE_SIZE).floor() as i32;
    (corner(FIRST_TILE.x, x), corner(FIRST_TILE.y, y))
}

/// Middle of the map piece in the north-west corner of Seaside City.
const FIRST_TILE: Vec2 = Vec2::new(112.0, 64.0);

impl CollisionWorld {
    /// What stops people on foot: walls, and the shorelines.
    pub fn blocked(&self, x: f32, y: f32) -> bool {
        self.solid(x, y) || self.on_shoreline(x, y)
    }

    fn square(&self, x: f32, y: f32) -> Option<&Square> {
        self.index.get_or_init(|| PieceIndex::new(self)).square(x, y)
    }

    fn on_shoreline(&self, x: f32, y: f32) -> bool {
        if x > INDOORS {
            return false;
        }
        match City::at(Vec2::new(x, y)) {
            City::Seaside => {
                self.square(x, y).is_some_and(|square| {
                    let mut shores = square.shores.iter().map(|number| &self.shores[*number as usize]);
                    shores.any(|shore| shore.at(x, y) == Some(true))
                }) || self.island.as_ref().is_some_and(|island| island.on_shoreline(Vec2::new(x, y)))
            }
            City::Torina => self.torina.as_ref().is_some_and(|plan| plan.shore(Vec2::new(x, y))),
        }
    }

    /// Walls, which stop also the player, swimmers and cars.
    pub fn solid(&self, x: f32, y: f32) -> bool {
        if x > INDOORS {
            return self.room_height(Vec2::new(x, y)) > 0.0;
        }
        if City::at(Vec2::new(x, y)) == City::Torina {
            return self.torina.as_ref().is_none_or(|plan| plan.blocked(Vec2::new(x, y)));
        }
        self.square(x, y).is_some_and(|square| {
            let mut chunks = square.chunks.iter().map(|number| &self.chunks[*number as usize]);
            let mut buildings =
                square.buildings.iter().map(|number| &self.buildings[*number as usize]);
            chunks.any(|chunk| chunk.at(x, y) == Some(true))
                || buildings.any(|building| building.blocks(x, y))
        }) || self.island.as_ref().is_some_and(|island| island.solid(Vec2::new(x, y)))
    }

    /// On the vacation island or its dock.
    pub fn on_island(&self, point: Vec2) -> bool {
        self.island.as_ref().is_some_and(|island| island.is_land(point))
    }

    /// Water deep enough to swim in: in Seaside City where a coast piece shows
    /// the sea, and all around the island beyond its tiles, but for the vacation
    /// island and its dock; in Torina City the open sea around the town.
    pub fn in_sea(&self, point: Vec2) -> bool {
        if point.x > INDOORS {
            return false;
        }
        if City::at(point) == City::Torina {
            let [low, high] = City::Torina.bounds();
            let inside = point.cmpge(low).all() && point.cmple(high).all();
            return inside && self.torina.as_ref().is_some_and(|plan| plan.sea(point));
        }
        if self.tiles.is_empty() || self.island.as_ref().is_some_and(|island| island.is_land(point)) {
            return false;
        }
        let mut coast = self.seas.iter().filter_map(|sea| sea.at(point.x, point.y));
        match coast.next() {
            Some(water) => water,
            None => !self.tiles.contains(&tile_of(point.x, point.y)),
        }
    }
}

impl CollisionWorld {
    pub fn add_room(&mut self, plan: RoomPlan) {
        self.rooms.push(plan);
    }

    fn room_height(&self, point: Vec2) -> f32 {
        // Beyond the rooms there is nothing but wall.
        self.rooms.iter().find_map(|room| room.height(point)).unwrap_or(255.0)
    }

    pub fn height_at(&self, point: Vec2) -> f32 {
        if point.x > INDOORS {
            return self.room_height(point);
        }
        if City::at(point) == City::Torina {
            return self.torina.as_ref().map_or(0.0, |plan| plan.height(point));
        }
        HeightMap::index(point)
            .and_then(|index| self.heights.0.get(index).copied())
            .or_else(|| self.island.as_ref().map(|island| island.height(point)))
            .unwrap_or(0.0)
    }

    /// Something between the camera and the player. Indoors one can look over
    /// the furniture, but not through walls or the ceiling.
    pub fn hides(&self, point: Vec3) -> bool {
        let flat = point.truncate();
        if flat.x > INDOORS {
            point.z > CEILING - 4.0 || point.z < self.room_height(flat) + 3.0
        } else {
            // Low walls count if they cover more than the player's legs.
            self.blocked(flat.x, flat.y) && self.height_at(flat) > (point.z - LEGS).min(50.0)
        }
    }

    pub fn in_building(&self, point: Vec2) -> bool {
        self.blocked(point.x, point.y) && self.height_at(point) > 50.0
    }

    /// Nothing solid stands between two points.
    pub fn sees(&self, from: Vec2, to: Vec2) -> bool {
        let pieces = (from.distance(to) / 12.0).ceil().max(1.0);
        (1..pieces as u32).all(|piece| {
            let point = from.lerp(to, piece as f32 / pieces);
            if point.x > INDOORS {
                // Over counters and tables.
                return self.room_height(point) < FURNITURE;
            }
            !self.blocked(point.x, point.y)
        })
    }
}

/// A garage door that rolls up while the player is near.
#[derive(Component)]
pub(crate) struct RollDoor {
    open: f32,
}

const DOOR_HEIGHT: f32 = 46.0;

fn spawn_garage_fronts(
    commands: &mut Commands,
    room: &str,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut material = |texture: &str| {
        materials.add(cutout_material(
            asset_server.load(format!("textures/{texture}.png")),
        ))
    };
    let door = material("b_tex_gargdoor");
    let car_job_sign = material("b_background1999");
    for (name, x, y) in room_objects(room) {
        let (offset, half_width, scale) = match name {
            "build_Paintjobs" | "obj_garage1closed" => (48.0, 37.0, 1.0),
            "obj_CarJob" => (54.0, 41.0, 51.0 / DOOR_HEIGHT),
            _ => continue,
        };
        let turn = Quat::from_rotation_y(placed_rotation(room, name, x, y).to_radians());
        let at = gm_to_bevy([x, y, 0.0]);
        let mesh = meshes.add(wall_mesh(
            [offset, -half_width, 0.0],
            [offset, half_width, DOOR_HEIGHT * scale],
        ));
        let mut entity = commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(door.clone()),
            Transform::from_translation(at).with_rotation(turn),
        ));
        // The third garage is closed for good.
        if name != "obj_garage1closed" {
            entity.insert(RollDoor { open: 0.0 });
        }
        if name == "obj_CarJob" {
            commands.spawn((
                Mesh3d(meshes.add(wall_mesh([58.0, 50.0, 70.0], [58.0, -50.0, 52.0]))),
                MeshMaterial3d(car_job_sign.clone()),
                Transform::from_translation(at),
            ));
        }
    }
}

pub(crate) fn move_garage_doors(
    time: Res<Time>,
    player: Res<PlayerState>,
    mut doors: Query<(&mut RollDoor, &mut Transform)>,
) {
    let steps = time.delta_secs().min(0.1) * 30.0;
    for (mut door, mut transform) in &mut doors {
        let distance = Vec2::new(
            transform.translation.x - player.x,
            transform.translation.z - player.y,
        )
        .length();
        // `distance_to_object` measures from the edge of the building.
        let target = if distance < 170.0 { 38.0 } else { 0.0 };
        let change = if target > door.open { 4.0 } else { 2.0 } * steps;
        door.open += (target - door.open).clamp(-change, change);
        transform.translation.y = door.open;
        transform.scale.y = 1.0 - door.open / DOOR_HEIGHT;
    }
}


#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkyLayer {
    Clear,
    Rain,
}

#[derive(Component)]
pub(crate) struct SkyDome(pub SkyLayer);

pub fn setup_world(
    mut commands: Commands,
    cache: Res<ModelCache>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut tiles: ResMut<Tiles>,
    clock: Res<Clock>,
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
    // Place every model of every room instance, in the original's draw order.
    let room = include_str!("../assets/room399.tsv");
    let skip: Vec<String> = std::env::var("CL3_SKIP")
        .map(|s| s.split(',').map(|x| x.trim().to_string()).collect())
        .unwrap_or_default();
    let mut triangles: Vec<Triangle> = Vec::new();
    let mut texture_coords: Vec<[[f32; 2]; 3]> = Vec::new();
    // (first triangle, map row, instance) of each placed model.
    let mut parts: Vec<(usize, &DrawRow, usize)> = Vec::new();
    for (instance, (name, x, y)) in room_objects(room).enumerate() {
        let Some(rows) = draw_rows.get(name) else {
            continue;
        };
        if skip.iter().any(|s| s == name) || stands_alone(name) {
            continue;
        }
        let direction = placed_rotation(room, name, x, y);
        for row in rows {
            let Some(model) = cache.models.get(&row.model) else {
                warn!("missing model {}", row.model);
                continue;
            };
            let part = parts.len();
            parts.push((triangles.len(), row, instance));
            // GameMaker's rotation_z is measured counter-clockwise from +x
            // with +y pointing south. Our GM-space math keeps +y south, so
            // the same visual rotation has the opposite mathematical sign.
            let rotation = row.rot_z + direction;
            let (sin, cos) = (-rotation).to_radians().sin_cos();
            let turn = |v: [f32; 3]| [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos, v[2]];
            for base in (0..model.verts.len().saturating_sub(2)).step_by(3) {
                let corners = [0, 1, 2].map(|i| {
                    let v = model.verts[base + i];
                    let [px, py, pz] = turn([
                        v[0] * row.scale[0],
                        v[1] * row.scale[1],
                        v[2] * row.scale[2],
                    ]);
                    gm_to_bevy([
                        x + px + row.offset[0],
                        y + py + row.offset[1],
                        pz + row.offset[2],
                    ])
                });
                triangles.push(Triangle {
                    corners,
                    facing: gm_to_bevy(turn(model.normals[base])),
                    part,
                });
                texture_coords.push([0, 1, 2].map(|i| model.uvs[base + i]));
            }
        }
    }
    let layers = separate(&mut triangles);

    // One mesh per instance and texture, so whole chunks can still be culled.
    let mut batches: Vec<((usize, String), &DrawRow, Vec<usize>)> = Vec::new();
    for (index, (first, row, instance)) in parts.iter().enumerate() {
        let end = parts.get(index + 1).map_or(triangles.len(), |next| next.0);
        let key = (*instance, texture_key(row));
        match batches.iter_mut().rev().find(|batch| batch.0 == key) {
            Some(batch) => batch.2.extend(*first..end),
            None => batches.push((key, row, (*first..end).collect())),
        }
    }
    let mut spawned = 0;
    for ((_, texture), row, members) in &batches {
        if members.is_empty() {
            continue;
        }
        let centre = triangles[members[0]].corners[0];
        let mut positions = Vec::with_capacity(members.len() * 3);
        let mut uvs = Vec::with_capacity(members.len() * 3);
        for &member in members {
            for corner in triangles[member].corners {
                positions.push((corner - centre).to_array());
            }
            uvs.extend(texture_coords[member]);
        }
        let indices = (0..positions.len() as u32).collect();
        let material = material_for(
            texture,
            row,
            clock.snowing(),
            &asset_server,
            &mut materials,
            &mut image_cache,
            &mut material_cache,
        );
        let mesh = build_mesh(positions, uvs, indices);
        commands.spawn((
            Scenery::of(&mesh, centre),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::from_translation(centre),
        ));
        spawned += 1;
    }
    info!(
        "map: {} triangles, deepest stack {} layers",
        triangles.len(),
        layers + 1
    );
    info!("spawned {} static map entities", spawned);

    spawn_garage_fronts(
        &mut commands,
        room,
        &asset_server,
        &mut meshes,
        &mut materials,
    );

    // Sea plane, and the frames it and the surf go through. Both repeat along
    // the coast and out to sea.
    for frame in 0..SEA_FRAMES {
        tiles.0.insert(format!("s_tex_sea_{frame}"));
    }
    for frame in 0..SURF_FRAMES {
        tiles.0.insert(format!("s_tex_seaside_{frame}"));
    }
    let frames: Vec<Handle<Image>> = (0..SEA_FRAMES)
        .map(|frame| asset_server.load(format!("textures/s_tex_sea_{frame}.png")))
        .collect();
    let surf: Vec<Handle<Image>> = (0..SURF_FRAMES)
        .map(|frame| asset_server.load(format!("textures/s_tex_seaside_{frame}.png")))
        .collect();
    let surf_materials: Vec<_> = material_cache
        .iter()
        .filter(|(key, _)| key.starts_with("s_tex_seaside_"))
        .map(|(_, material)| material.clone())
        .collect();
    let sea_material = materials.add(StandardMaterial {
        // `draw_set_alpha(0.6)` in obj_SkySea lets the sky show through.
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.6),
        base_color_texture: Some(frames[0].clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    });
    let sea_mesh = meshes.add(make_sea_mesh());
    commands.spawn((
        Mesh3d(sea_mesh),
        MeshMaterial3d(sea_material.clone()),
        Transform::default(),
    ));
    info!("surf materials: {}", surf_materials.len());
    commands.insert_resource(Sea {
        frames,
        material: sea_material,
        surf,
        surf_materials,
    });

    // Use the original game's sky texture on a camera-centered dome. This replaces the
    // flat blue clear-color wash while keeping the original horizon and cloud art.
    // Rain clouds are drawn over it; `clock.rs` fades them in and out.
    let sky_mesh = meshes.add(make_sky_mesh());
    for (layer, texture, scale, alpha_mode) in [
        (SkyLayer::Clear, winter::sky(clock.snowing()), 1.0, AlphaMode::Opaque),
        (SkyLayer::Rain, "b_back_rainny", 0.98, AlphaMode::Blend),
    ] {
        let visible = if layer == SkyLayer::Clear { 1.0 } else { 0.0 };
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE.with_alpha(visible),
            base_color_texture: Some(asset_server.load(format!("textures/{texture}.png"))),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            alpha_mode,
            perceptual_roughness: 1.0,
            ..default()
        });
        commands.spawn((
            SkyDome(layer),
            Mesh3d(sky_mesh.clone()),
            MeshMaterial3d(material),
            Transform::from_scale(Vec3::splat(scale)),
        ));
    }

    let mut collision = load_collision(room);
    collision.heights = HeightMap::new(&triangles);
    info!("collision chunks: {}", collision.chunks.len());
    commands.insert_resource(collision);
}

#[cfg(test)]
pub(crate) fn town_collision() -> CollisionWorld {
    load_collision(include_str!("../assets/room399.tsv"))
}

/// Each coast piece makes a shoreline (`prtseaout*`, a child of `seaout_par`)
/// and a stretch of sea (a child of `sea_par`), as `ext_models_loader` names
/// their pictures.
const COAST: [(&str, &str, &str); 13] = [
    ("map_prt_03", "s1", "mapcolseaside1"),
    ("map_prt_03a", "s5", "mapcolseaside5"),
    ("map_prt_03b", "s6", "mapcolseaside6"),
    ("map_prt_03bfix", "s6fix", "mapcolseaside6fix"),
    ("map_prt_03c", "s7", "mapcolseaside7"),
    ("map_prt_03d", "s8", "mapcolseaside8"),
    ("map_prt_03dfix", "s8fix", "mapcolseaside8fix"),
    ("map_prt_03e", "s2", "mapcolseaside2"),
    ("map_prt_03efix", "s2fix", "mapcolseaside2fix"),
    ("map_prt_03f", "s3", "mapcolseaside3"),
    ("map_prt_03g", "s4", "mapcolseaside4"),
    ("map_prt_03gfix", "s4fix", "mapcolseaside4fix"),
    ("object7208", "s7fix", "mapcolseaside7fix"),
];

/// Everything in town that stops people and cars.
fn load_collision(room: &str) -> CollisionWorld {
    let mut masks: HashMap<String, Arc<[bool]>> = HashMap::new();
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
                masks.insert(stem.to_string(), mask.into());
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
    let (mut chunks, mut shores, mut seas) = (Vec::new(), Vec::new(), Vec::new());
    let mut tiles = HashSet::new();
    for (name, x, y) in room_objects(room) {
        let on_grid = (x - FIRST_TILE.x).rem_euclid(COLLISION_TILE_SIZE) == 0.0
            && (y - FIRST_TILE.y).rem_euclid(COLLISION_TILE_SIZE) == 0.0;
        let piece = name.starts_with("map_prt_") || ["object7193", "object7208"].contains(&name);
        if on_grid && piece {
            tiles.insert(tile_of(x, y));
        }
        let add = |list: &mut Vec<CollisionChunk>, gif: &str| match masks.get(gif) {
            Some(mask) => list.push(CollisionChunk {
                x,
                y,
                mask: mask.clone(),
            }),
            None => warn!("map piece at ({x:.0}, {y:.0}) references missing mask {gif}"),
        };
        if let Some((_, shore, sea)) = COAST.iter().find(|coast| coast.0 == name) {
            add(&mut shores, shore);
            add(&mut seas, sea);
            // `map_col_03`: the rocks on the southern beach.
            if name == "map_prt_03" {
                add(&mut chunks, "mp3col");
            }
            continue;
        }
        if let Some(gif) = collision_defs.get(name) {
            add(&mut chunks, gif);
        }
    }
    CollisionWorld {
        chunks,
        shores,
        seas,
        tiles,
        buildings: load_buildings(room),
        posts: posts(room),
        island: Some(island::Plan::new()),
        ..default()
    }
}

pub fn follow_sky_dome(
    camera: Query<&Transform, (With<FollowCamera>, Without<SkyDome>)>,
    mut sky: Query<&mut Transform, With<SkyDome>>,
) {
    let Ok(camera) = camera.single() else { return };
    for mut dome in &mut sky {
        dome.translation = camera.translation;
    }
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
    snowing: bool,
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    image_cache: &mut HashMap<String, Handle<Image>>,
    material_cache: &mut HashMap<String, Handle<StandardMaterial>>,
) -> Handle<StandardMaterial> {
    if let Some(handle) = material_cache.get(key) {
        return handle.clone();
    }
    let path = format!("textures/{}.png", winter::ground(key, snowing));
    let image = image_cache
        .entry(key.to_string())
        .or_insert_with(|| asset_server.load(path.clone()))
        .clone();
    let texture_path = crate::modelfmt::asset(&path);
    let has_transparency = image::open(texture_path)
        .map(|texture| texture.to_rgba8().pixels().any(|pixel| pixel.0[3] < 255))
        .unwrap_or(false);
    let texture_name = row.texture.to_ascii_lowercase();
    // The original draws the shoreline foam with `bm_add`; its black background
    // would otherwise cover the sea.
    let additive = texture_name == "tex_seaside";
    let alpha_mode = if additive {
        AlphaMode::Add
    } else if texture_name.contains("shadow") {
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
        // Fog would light up the black parts of an additive texture.
        fog_enabled: !additive,
        ..default()
    });
    material_cache.insert(key.to_string(), material.clone());
    material
}

fn make_sea_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    // Out to where one no longer sees from the edge of `City::bounds`, past the
    // vacation island in the west.
    let (low, high) = ([-16000.0f32, -5000.0f32], [16000.0f32, 15000.0f32]);
    let z = -3.0f32;
    let corners = [
        [low[0], low[1]],
        [high[0], low[1]],
        [high[0], high[1]],
        [low[0], high[1]],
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
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, {
        // `obj_SkySea` repeats its picture 50 times over 12000.
        corners.map(|c| [(c[0] - low[0]) / 240.0, (c[1] - low[1]) / 240.0]).to_vec()
    })
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = include_str!("../assets/room399.tsv");

    /// Shop signs and doors are on the model's east side, so a shop must be
    /// turned towards the marker the player enters it through.
    #[test]
    fn shops_face_their_entrances() {
        for (shop, entrance) in [
            ("object7309burg", "burg1enter"),
            ("object7446online", "onlspot1enter"),
        ] {
            for (_, x, y) in room_objects(ROOM).filter(|object| object.0 == shop) {
                let direction = placed_rotation(ROOM, shop, x, y).to_radians();
                let front = Vec2::new(x + direction.cos() * 112.0, y - direction.sin() * 112.0);
                let found = room_objects(ROOM)
                    .filter(|object| object.0 == entrance)
                    .any(|(_, ex, ey)| front.distance(Vec2::new(ex, ey)) < 24.0);
                assert!(found, "{shop} at {x}, {y} has its back to the entrance");
            }
        }
    }

    #[test]
    fn the_sea_lies_beyond_the_beaches() {
        let world = town_collision();
        // The jet ski's mooring, the southern sea and the open sea to the east.
        for at in [Vec2::new(784.0, 6816.0), Vec2::new(6000.0, 9800.0), Vec2::new(11900.0, 3000.0)] {
            assert!(world.in_sea(at), "{at} is water");
        }
        let spawn = Vec2::new(crate::player::SPAWN_X, crate::player::SPAWN_Y);
        for at in [spawn, Vec2::new(6000.0, 9000.0), Vec2::new(4816.0, 4736.0)] {
            assert!(!world.in_sea(at), "{at} is land");
        }
        // Only people on foot are kept off the water by the shoreline.
        let shore = (9000..9856)
            .map(|y| Vec2::new(6000.0, y as f32))
            .find(|at| world.blocked(at.x, at.y))
            .expect("a shoreline south of the town");
        assert!(!world.solid(shore.x, shore.y));
        assert!(!world.in_sea(shore - Vec2::Y * 12.0), "{shore}");
        assert!(world.in_sea(shore + Vec2::Y * 24.0), "{shore}");
        // Torina City has water only once its plan is known; indoors has none.
        assert!(!world.in_sea(crate::cities::TORINA_CORNER + Vec2::splat(100.0)));
        assert!(!world.in_sea(Vec2::new(INDOORS + 500.0, 500.0)));
    }

    #[test]
    fn beach_rocks_are_solid() {
        let world = town_collision();
        let (x, y) = (5872.0, 9280.0);
        let rocks = (0..256)
            .flat_map(|u| (0..210).map(move |v| (u, v)))
            .map(|(u, v)| Vec2::new(x - 576.0 + u as f32 * 4.5, y - 576.0 + v as f32 * 4.5))
            .filter(|at| world.solid(at.x, at.y))
            .count();
        assert!(rocks > 100, "{rocks} solid spots on the beach");
    }

    /// Asking only the pieces close by gives the same answer as asking all.
    #[test]
    fn walls_are_the_same_with_the_index() {
        let world = town_collision();
        let all = |x: f32, y: f32| {
            world.chunks.iter().chain(&world.shores).any(|piece| piece.at(x, y) == Some(true))
                || world.buildings.iter().any(|building| building.blocks(x, y))
        };
        let (mut walls, mut wrong) = (0, 0);
        for row in 0..1700 {
            for column in 0..1700 {
                let (x, y) = (column as f32 * 7.03 - 700.0, row as f32 * 7.03 - 700.0);
                let solid = all(x, y);
                walls += solid as u32;
                wrong += (solid != world.blocked(x, y)) as u32;
            }
        }
        assert!(walls > 10_000 && wrong == 0, "{wrong} of {walls}");
    }

    #[test]
    fn buildings_are_solid_but_garages_can_be_entered() {
        let world = CollisionWorld {
            buildings: load_buildings(ROOM),
            ..default()
        };
        // Bank, burger shop, and the side wall of a paint shop.
        assert!(world.blocked(6608.0, 1760.0));
        assert!(world.blocked(7472.0, 6256.0));
        assert!(world.blocked(3184.0, 6640.0 - 48.0));
        // Inside the paint shop and through its door.
        for x in [3184.0, 3210.0, 3236.0] {
            assert!(!world.blocked(x, 6640.0), "door blocked at {x}");
        }
    }
}
