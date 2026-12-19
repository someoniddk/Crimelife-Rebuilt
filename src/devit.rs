//! Devit City, the town of Crimelife 2.
//!
//! `tools/crimelife2/make_devit.py` has kept what every object of the original
//! room draws, and the outlines its sprites use for collisions. The town is
//! built from that once somebody goes there. Streets, people, the police and
//! cars are those of `roads.rs`, `npcs.rs` and `traffic.rs`; what is inside its
//! buildings is in `buildings.rs`. It has no story: it is the sandbox.

use bevy::prelude::*;
use std::collections::HashMap;

use crate::cities::{City, DEVIT_CORNER};
use crate::dialog::Dialogs;
use crate::layers::{separate, Triangle};
use crate::library::Library;
use crate::menu::MainMenu;
use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy, ModelCache};
use crate::player::{CameraRig, Player, PlayerState};
use crate::progress::Progress;
use crate::steps::Stepped;
use crate::textures::Tiles;
use crate::vehicles::{self, spawn_vehicle, VehicleSpec};
use crate::weapons::{spawn_pickup, WeaponKind};
use crate::world::CollisionWorld;

/// On the pavement in front of the first house of Crimelife 2.
const START: Vec2 = Vec2::new(2790.0, 3150.0);
const FACING: f32 = 0.0;
/// Crimelife 2 parks no taxi and no fire engine, but the side jobs of
/// `jobs.rs` start in them: one stands near home, the other at the kerb before the
/// hospital.
const JOB_CARS: [(&VehicleSpec, Vec2, f32); 2] = [
    (&vehicles::TAXI, Vec2::new(2850.0, 2400.0), 270.0),
    (&vehicles::FIRE_TRUCK, Vec2::new(7250.0, 4625.0), 180.0),
];
const SIZE: Vec2 = Vec2::new(17_700.0, 14_400.0);

/// Squares of the ground that are known to be land or water.
const PATCH: f32 = 32.0;
const PATCHES: [usize; 2] = [554, 450];
/// Squares that know which solid things reach into them.
const CELL: f32 = 256.0;
/// Each mesh covers one square of this size.
const BLOCK: f32 = 1500.0;

const SEA: &str = "cl2_s2168_0";
/// `d3d_draw_floor(..., -8, ...)`, 24 pictures over 6000 pixels.
const SEA_LEVEL: f32 = -8.0;
const SEA_PICTURE: f32 = 250.0;
const SEA_MARGIN: f32 = 6500.0;

#[derive(Clone, Copy)]
struct Solid {
    low: Vec2,
    high: Vec2,
    height: f32,
}

/// What stops people and cars, in the coordinates of the world.
#[derive(Default)]
pub struct DevitPlan {
    solids: Vec<Solid>,
    cells: HashMap<IVec2, Vec<usize>>,
    ground: Vec<bool>,
    /// Where the original lets people appear.
    pub people: Vec<Vec2>,
}

impl DevitPlan {
    fn add(&mut self, solid: Solid) {
        let [low, high] = [solid.low, solid.high].map(|at| (at / CELL).floor().as_ivec2());
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                self.cells.entry(IVec2::new(x, y)).or_default().push(self.solids.len());
            }
        }
        self.solids.push(solid);
    }

    fn at(&self, point: Vec2) -> impl Iterator<Item = &Solid> {
        let near = self.cells.get(&(point / CELL).floor().as_ivec2());
        near.into_iter().flatten().map(|index| &self.solids[*index]).filter(move |solid| {
            point.cmpge(solid.low).all() && point.cmplt(solid.high).all()
        })
    }

    fn patch(point: Vec2) -> Option<usize> {
        let patch = ((point - DEVIT_CORNER) / PATCH).floor().as_ivec2();
        let inside = patch.cmpge(IVec2::ZERO).all()
            && (patch.x as usize) < PATCHES[0]
            && (patch.y as usize) < PATCHES[1];
        inside.then(|| patch.y as usize * PATCHES[0] + patch.x as usize)
    }

    fn land(&self, point: Vec2) -> bool {
        Self::patch(point).is_some_and(|patch| self.ground[patch])
    }

    pub fn blocked(&self, point: Vec2) -> bool {
        !self.land(point) || self.at(point).next().is_some()
    }

    pub fn height(&self, point: Vec2) -> f32 {
        self.at(point).map(|solid| solid.height).fold(0.0, f32::max)
    }

    /// Roughly, and no more than 1600.
    pub fn distance_to_sea(&self, from: Vec2) -> f32 {
        (0..16)
            .map(|ring| ring as f32 * 100.0)
            .find(|reach| {
                (0..16).any(|way| {
                    let way = Vec2::from_angle(way as f32 * std::f32::consts::TAU / 16.0);
                    let point = from + way * *reach;
                    !self.land(point) && self.at(point).next().is_none()
                })
            })
            .unwrap_or(1600.0)
    }

    /// Marks the land below a triangle that lies flat near the ground.
    fn pave(&mut self, corners: &[[f32; 5]; 3]) {
        let heights = corners.map(|corner| corner[2]);
        let flat = heights.iter().all(|z| (-6.0..12.0).contains(z))
            && heights.iter().fold(f32::MIN, |a, b| a.max(*b))
                - heights.iter().fold(f32::MAX, |a, b| a.min(*b))
                < 2.0;
        if !flat {
            return;
        }
        let [a, b, c] = corners.map(|corner| Vec2::new(corner[0], corner[1]));
        let low = (a.min(b).min(c) / PATCH).floor().max(Vec2::ZERO).as_uvec2();
        let high = (a.max(b).max(c) / PATCH).ceil().max(Vec2::ZERO).as_uvec2();
        let turn = (b - a).perp_dot(c - a).signum();
        for y in low.y..high.y.min(PATCHES[1] as u32) {
            for x in low.x..high.x.min(PATCHES[0] as u32) {
                let middle = (Vec2::new(x as f32, y as f32) + 0.5) * PATCH;
                let side = |from: Vec2, to: Vec2| (to - from).perp_dot(middle - from) * turn;
                if side(a, b) >= -0.5 && side(b, c) >= -0.5 && side(c, a) >= -0.5 {
                    self.ground[y as usize * PATCHES[0] + x as usize] = true;
                }
            }
        }
    }
}

/// How something is painted.
struct Look {
    texture: String,
    colour: [u8; 3],
    alpha: u8,
    /// `draw_set_blend_mode`: 0 is the normal one, 1 adds light. What takes
    /// light away has been made into black pictures.
    mode: u8,
}

/// Triangles of one draw call of one object.
struct Part {
    look: usize,
    /// The object, so that it is known which way its walls face.
    middle: Vec2,
    corners: Vec<[[f32; 5]; 3]>,
}

/// What a room of Crimelife 2 draws, in its own coordinates.
pub struct Drawing {
    looks: Vec<Look>,
    parts: Vec<Part>,
}

/// A door into one of the rooms of `buildings.rs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Door {
    pub room: String,
    pub at: Vec2,
    /// Where one comes out, from the marker.
    pub out: Vec2,
}

/// Everything in the two files, still in the coordinates of the room.
pub struct Town {
    drawing: Drawing,
    pub plan: DevitPlan,
    cars: Vec<(&'static VehicleSpec, Vec2, f32)>,
    guns: Vec<(WeaponKind, Vec2)>,
    pub doors: Vec<Door>,
}

/// The cars of Crimelife 3 that come closest to those that are parked there.
fn car(name: &str) -> Option<&'static VehicleSpec> {
    Some(match name {
        "buick" => &vehicles::LOWRIDER,
        "truck" => &vehicles::RAM,
        "h2" => &vehicles::H2,
        "police" => &vehicles::POLICE_CAR,
        "bike" => &vehicles::CROSSBIKE,
        "rio" => &vehicles::GOLF,
        "van" => &vehicles::VAN,
        "ambulance" => &vehicles::AMBULANCE,
        "mustang" => &vehicles::MUSTANG,
        _ => return None,
    })
}

fn gun(name: &str) -> Option<WeaponKind> {
    Some(match name {
        "pistol" => WeaponKind::Pistol,
        "mk23" => WeaponKind::Mk23,
        "uzi" => WeaponKind::Uzi,
        "shotgun" => WeaponKind::Shotgun,
        "sniper" => WeaponKind::Sniper,
        "ak47" => WeaponKind::Ak47,
        "rpg" => WeaponKind::Rpg,
        _ => return None,
    })
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }

    fn real(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
}

impl Drawing {
    /// Reads a file of `make_devit.py`; `None` if it is not one, or cut short.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut data = Bytes(data);
        if data.take(8)? != b"DEVIT1\n\0" {
            return None;
        }
        let (looks, parts) = (data.number()?, data.number()?);
        let mut drawing = Self { looks: Vec::new(), parts: Vec::new() };
        for _ in 0..looks {
            let length = data.take(1)?[0] as usize;
            let texture = String::from_utf8(data.take(length)?.to_vec()).ok()?;
            let [r, g, b, alpha, mode] = data.take(5)?.try_into().ok()?;
            drawing.looks.push(Look { texture, colour: [r, g, b], alpha, mode });
        }
        for _ in 0..parts {
            let (look, count) = (data.number()?, data.number()?);
            let middle = Vec2::new(data.real()?, data.real()?);
            drawing.looks.get(look)?;
            let mut corners = Vec::new();
            for _ in 0..count {
                let mut triangle = [[0.0; 5]; 3];
                for value in triangle.iter_mut().flatten() {
                    *value = data.real()?;
                }
                corners.push(triangle);
            }
            drawing.parts.push(Part { look, middle, corners });
        }
        Some(drawing)
    }

    #[cfg(test)]
    pub fn textures(&self) -> impl Iterator<Item = &str> {
        self.looks.iter().map(|look| look.texture.as_str())
    }

    /// Meshes by square and look, in the order they are drawn, with the north-
    /// west corner of the room at `corner`.
    pub fn build(
        &self,
        commands: &mut Commands,
        library: &mut Library,
        tiles: &mut Tiles,
        corner: Vec2,
    ) {
        let mut triangles = Vec::new();
        let mut pictures = Vec::new();
        let mut batches: HashMap<(IVec2, usize), Vec<usize>> = HashMap::new();
        for (number, part) in self.parts.iter().enumerate() {
            for corners in &part.corners {
                let at = corners.map(|[x, y, z, _, _]| gm_to_bevy([x + corner.x, y + corner.y, z]));
                let middle = (at[0] + at[1] + at[2]) / 3.0;
                let home = gm_to_bevy([part.middle.x + corner.x, part.middle.y + corner.y, 0.0]);
                let block = (Vec2::new(middle.x, middle.z) / BLOCK).floor().as_ivec2();
                batches.entry((block, part.look)).or_default().push(triangles.len());
                // Walls are seen from outside.
                triangles.push(Triangle {
                    corners: at,
                    facing: middle - home,
                    part: number,
                });
                pictures.push(corners.map(|[.., u, v]| [u, v]));
            }
        }
        for part in &self.parts {
            let mut uvs = part.corners.iter().flatten().flat_map(|corner| [corner[3], corner[4]]);
            if uvs.any(|value| !(-0.02..1.02).contains(&value)) {
                tiles.0.insert(self.looks[part.look].texture.clone());
            }
        }
        separate(&mut triangles);
        for ((_, look), members) in batches {
            let look = &self.looks[look];
            let white = look.colour == [255; 3];
            let material = match (look.mode, look.alpha) {
                (1, _) => library.shining(&look.texture, look.colour),
                (0, 255) if white => library.solid(&look.texture),
                (0, 255) => library.coloured(&look.texture, look.colour),
                _ => library.tinted(&look.texture, look.colour, look.alpha),
            };
            let centre = triangles[members[0]].corners[0];
            let (mut positions, mut uvs) = (Vec::new(), Vec::new());
            for member in members {
                positions.extend(triangles[member].corners.map(|at| (at - centre).to_array()));
                uvs.extend(pictures[member]);
            }
            let indices = (0..positions.len() as u32).collect();
            commands.spawn((
                Mesh3d(library.meshes.add(build_mesh(positions, uvs, indices))),
                MeshMaterial3d(material),
                Transform::from_translation(centre),
            ));
        }
    }
}

impl Drawing {
    /// Meshes around the middle of what moves, as children of `parent`.
    pub fn spawn_under(&self, commands: &mut Commands, library: &mut Library, parent: Entity) {
        let mut batches: HashMap<usize, (Vec<[f32; 3]>, Vec<[f32; 2]>)> = HashMap::new();
        for part in &self.parts {
            let (positions, uvs) = batches.entry(part.look).or_default();
            for corner in part.corners.iter().flatten() {
                positions.push(gm_to_bevy([corner[0], corner[1], corner[2]]).to_array());
                uvs.push([corner[3], corner[4]]);
            }
        }
        for (look, (positions, uvs)) in batches {
            let look = &self.looks[look];
            let material = match (look.mode, look.alpha) {
                (1, _) => library.shining(&look.texture, look.colour),
                (0, 255) => library.coloured(&look.texture, look.colour),
                _ => library.tinted(&look.texture, look.colour, look.alpha),
            };
            let indices = (0..positions.len() as u32).collect();
            let mesh = library.meshes.add(build_mesh(positions, uvs, indices));
            commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::IDENTITY, ChildOf(parent)));
        }
    }
}

impl Town {
    pub fn read() -> Option<Self> {
        let folder = asset_root().join("devit");
        let data = std::fs::read(folder.join("city.bin")).ok()?;
        let places = std::fs::read_to_string(folder.join("places.tsv")).ok()?;
        let mut town = Self::parse(&data, &places)?;
        town.cars.extend(JOB_CARS.map(|(spec, at, direction)| (spec, DEVIT_CORNER + at, direction)));
        Some(town)
    }

    fn parse(data: &[u8], places: &str) -> Option<Self> {
        let drawing = Drawing::parse(data)?;
        let mut town = Self {
            drawing,
            plan: DevitPlan { ground: vec![false; PATCHES[0] * PATCHES[1]], ..default() },
            cars: Vec::new(),
            guns: Vec::new(),
            doors: Vec::new(),
        };
        for part in &town.drawing.parts {
            for triangle in &part.corners {
                town.plan.pave(triangle);
            }
        }

        for line in places.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |index: usize| fields.get(index)?.parse::<f32>().ok();
            let spot = |index: usize| {
                Some(DEVIT_CORNER + Vec2::new(number(index)?, number(index + 1)?))
            };
            match fields[0] {
                "solid" | "post" => town.plan.add(Solid {
                    low: spot(1)?,
                    high: spot(3)?,
                    height: number(5)?,
                }),
                "person" => town.plan.people.push(spot(1)?),
                "car" => town.cars.push((car(fields[1])?, spot(2)?, number(4)?)),
                "gun" => town.guns.push((gun(fields[1])?, spot(2)?)),
                "door" => town.doors.push(Door {
                    room: fields.get(1)?.to_string(),
                    at: spot(2)?,
                    out: Vec2::new(number(4)?, number(5)?),
                }),
                _ => {}
            }
        }
        Some(town)
    }
}

fn sea() -> Mesh {
    let low = DEVIT_CORNER - Vec2::splat(SEA_MARGIN);
    let high = DEVIT_CORNER + SIZE + Vec2::splat(SEA_MARGIN);
    let corners = [low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)];
    build_mesh(
        corners.map(|at| gm_to_bevy([at.x - low.x, at.y - low.y, 0.0]).to_array()).to_vec(),
        corners.map(|at| ((at - low) / SEA_PICTURE).to_array()).to_vec(),
        vec![0, 2, 1, 0, 3, 2],
    )
}

/// Builds the town and puts the player there, once that is where the game is
/// played.
#[allow(clippy::too_many_arguments)]
pub fn open_city(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    progress: Res<Progress>,
    menu: Res<MainMenu>,
    mut world: ResMut<CollisionWorld>,
    mut tiles: ResMut<Tiles>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut dialogs: ResMut<Dialogs>,
    mut figure: Query<(&mut Stepped, &mut Transform), With<Player>>,
    mut done: Local<bool>,
) {
    if *done || progress.city != City::Devit || menu.is_open() {
        return;
    }
    *done = true;
    let Some(town) = Town::read() else {
        error!("cannot load Devit City from {}", asset_root().join("devit").display());
        return;
    };
    town.drawing.build(&mut commands, &mut library, &mut tiles, DEVIT_CORNER);
    tiles.0.insert(SEA.to_string());
    let low = DEVIT_CORNER - Vec2::splat(SEA_MARGIN);
    commands.spawn((
        Mesh3d(library.meshes.add(sea())),
        MeshMaterial3d(library.tinted(SEA, [255; 3], 230)),
        Transform::from_translation(gm_to_bevy([low.x, low.y, SEA_LEVEL])),
    ));
    for (number, (spec, at, direction)) in town.cars.iter().enumerate() {
        let paint = number % spec.paints();
        spawn_vehicle(&mut commands, &mut library, &cache, spec, *at, *direction, paint);
    }
    for (kind, at) in &town.guns {
        spawn_pickup(&mut commands, &mut library, *kind, *at);
    }
    let buildings = crate::buildings::open(&mut commands, &mut library, &mut tiles, &mut world, &town.doors);
    commands.insert_resource(buildings);
    world.devit = Some(town.plan);

    player.place(DEVIT_CORNER + START, FACING);
    (camera.yaw, camera.pitch) = (FACING, -4.0);
    if let Ok((mut stepped, mut transform)) = figure.single_mut() {
        stepped.jump(player.root());
        *transform = player.root();
    }
    if *progress == Progress::new(progress.hero, City::Devit) && !crate::progress::bare_run() {
        dialogs.say(
            "Welcome to Devit City! This town is still being built: look around, take a car and \
             find the guns, go bowling or earn money with the side jobs.",
        );
    }
}

/// The taxi and the fire engine, where they stand in the world.
#[cfg(test)]
pub fn job_cars() -> Vec<(&'static VehicleSpec, Vec2, f32)> {
    JOB_CARS.iter().map(|(spec, at, direction)| (*spec, DEVIT_CORNER + *at, *direction)).collect()
}

/// The names of the vehicles that are parked in the town.
#[cfg(test)]
pub fn parked_names() -> Vec<&'static str> {
    Town::read().expect("the files of Devit City").cars.iter().map(|(spec, ..)| spec.name).collect()
}

/// What stops people and cars in the town, with nothing else.
#[cfg(test)]
pub fn collision() -> CollisionWorld {
    let mut world = CollisionWorld::default();
    world.devit = Some(Town::read().expect("the files of Devit City").plan);
    world
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::blocked_at;

    fn world() -> (CollisionWorld, Town) {
        let mut town = Town::read().expect("the files of Devit City");
        let mut world = CollisionWorld::default();
        world.devit = Some(std::mem::take(&mut town.plan));
        (world, town)
    }

    #[test]
    fn every_picture_of_the_town_is_there() {
        let town = Town::read().expect("the files of Devit City");
        assert!(town.drawing.parts.len() > 6000 && town.cars.len() > 20 && town.guns.len() == 9);
        let textures = asset_root().join("textures");
        for texture in town.drawing.textures() {
            assert!(textures.join(format!("{texture}.png")).is_file(), "{texture}");
        }
        let rooms: Vec<&str> = town.doors.iter().map(|door| door.room.as_str()).collect();
        assert_eq!(rooms, ["museum", "home", "house2", "bowling"]);
        assert!(textures.join(format!("{SEA}.png")).is_file());
        // Half a file is no town.
        let data = std::fs::read(asset_root().join("devit/city.bin")).unwrap();
        assert!(Town::parse(&data[..data.len() / 2], "").is_none());
    }

    #[test]
    fn the_player_gets_everywhere_on_foot() {
        let (world, town) = world();
        let mut goals = vec![City::Devit.hospital_door().0];
        goals.extend(town.doors.iter().map(|door| crate::buildings::outside(&world, door)));
        goals.extend(town.guns.iter().map(|gun| gun.1));
        goals.extend(&world.devit.as_ref().unwrap().people);
        let start = DEVIT_CORNER + START;
        assert!(!blocked_at(&world, start.x, start.y, 5.0));
        // Flood fill in steps of 16 pixels.
        let step = 16.0;
        let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
        let mut open = vec![IVec2::ZERO];
        while let Some(cell) = open.pop() {
            let here = start + cell.as_vec2() * step;
            goals.retain(|goal| goal.distance(here) > 19.0);
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = cell + way;
                let at = start + next.as_vec2() * step;
                if !blocked_at(&world, at.x, at.y, 5.0) && seen.insert(next) {
                    open.push(next);
                }
            }
        }
        let left: Vec<Vec2> = goals.iter().map(|goal| goal - DEVIT_CORNER).collect();
        assert!(left.is_empty(), "out of reach: {left:?}");
        assert!(seen.len() > 100_000, "only {} places", seen.len());
    }

    #[test]
    fn nobody_walks_into_the_sea_or_through_houses() {
        let (world, _) = world();
        let at = |x: f32, y: f32| DEVIT_CORNER + Vec2::new(x, y);
        let plan = world.devit.as_ref().unwrap();
        // Open water, the hospital, the cinema's block, and a street.
        assert!(world.blocked(at(11_000.0, 3000.0).x, 3000.0));
        assert!(world.in_building(at(6672.0, 5344.0)));
        assert!(!world.blocked(at(4000.0, 770.0).x, 770.0));
        assert!(plan.distance_to_sea(at(4040.0, 3000.0)) > 1200.0);
        assert!(plan.distance_to_sea(at(8600.0, 3200.0)) < 400.0);
    }
}
