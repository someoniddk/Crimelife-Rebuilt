//! Torina City, the town of Crimelife 2.
//!
//! `tools/crimelife2/make_torina.py` has kept what every object of the original
//! room draws, and the outlines its sprites use for collisions. The town is
//! built from that once somebody goes there. Streets, people, the police and
//! cars are those of `roads.rs`, `npcs.rs` and `traffic.rs`; what is inside its
//! buildings is in `buildings.rs`. It has no story: it is the sandbox.

use bevy::prelude::*;
use std::collections::HashMap;

use crate::cities::{City, TORINA_CORNER};
use crate::clock::Clock;
use crate::layers::{separate, Triangle};
use crate::library::Library;
use crate::menu::MainMenu;
use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy, ModelCache};
use crate::paint::Paint;
use crate::player::{CameraRig, Player, PlayerState};
use crate::progress::Progress;
use crate::quality::Scenery;
use crate::steps::Stepped;
use crate::street::{self, Lamp};
use crate::textures::Tiles;
use crate::pickups::{self, Goody, StarMakers};
use crate::vehicles::{self, spawn_vehicle, VehicleSpec};
use crate::weapons::{spawn_pickup, WeaponKind};
use crate::winter;
use crate::world::CollisionWorld;

/// Crimelife 2 parks no taxi and has no fire engine, but the side jobs of
/// `jobs.rs` start in them: its cab stands at the kerb of the street west of
/// the second house, Crimelife 3's fire engine at the kerb before the hospital.
const JOB_CARS: [(&VehicleSpec, Vec2, f32); 2] = [
    (&vehicles::CAB, Vec2::new(2742.0, 2400.0), 90.0),
    (&vehicles::FIRE_TRUCK, Vec2::new(7250.0, 4625.0), 180.0),
];
const SIZE: Vec2 = Vec2::new(17_700.0, 14_400.0);

/// Squares of the ground that are known to be land or water.
const PATCH: f32 = 32.0;
const PATCHES: [usize; 2] = [554, 450];
/// What is drawn this far above the sea, out in the water, is in the way of
/// swimmers and the jet ski: boats, buoys, posts. Triangles that cover more
/// than `RAISED_AREA` or start higher than `RAISED_BELOW` are left out, as
/// a bridge high above the water is.
const RAISED_ABOVE: f32 = 2.0;
const RAISED_BELOW: f32 = 40.0;
const RAISED_AREA: f32 = 200_000.0;
/// Squares that know which solid things reach into them.
const CELL: f32 = 256.0;
/// Each mesh covers one square of this size.
const BLOCK: f32 = 1500.0;

const SEA: &str = "cl2_s2168_0";
/// Crimelife 2 draws its sea at -8 (`d3d_draw_floor(..., -8, ...)`, 24 pictures
/// over 6000 pixels). It lies where Seaside's does instead, so that swimmers,
/// the jet ski and the ripples sit on it the same way, with Seaside's waves.
const SEA_LEVEL: f32 = -3.0;
const SEA_PICTURE: f32 = 250.0;
/// `obj_SkySea` repeats its picture 50 times over 12000.
const WAVES_PICTURE: f32 = 240.0;
const SEA_MARGIN: f32 = 6500.0;

#[derive(Clone, Copy)]
struct Solid {
    low: Vec2,
    high: Vec2,
    height: f32,
}

/// What stops people and cars, in the coordinates of the world.
#[derive(Default)]
pub struct TorinaPlan {
    solids: Vec<Solid>,
    cells: HashMap<IVec2, Vec<usize>>,
    ground: Vec<bool>,
    /// Squares with something drawn above the water in them.
    raised: Vec<bool>,
    /// Squares of open sea: no ground, nothing solid, and joined to the edge.
    water: Vec<bool>,
    /// Squares of sea next to the ground, which keep people and traffic out
    /// of the water, as the shorelines of Seaside City do.
    shore: Vec<bool>,
    /// Where the original lets people appear.
    pub people: Vec<Vec2>,
}

impl TorinaPlan {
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
        let patch = ((point - TORINA_CORNER) / PATCH).floor().as_ivec2();
        let inside = patch.cmpge(IVec2::ZERO).all()
            && (patch.x as usize) < PATCHES[0]
            && (patch.y as usize) < PATCHES[1];
        inside.then(|| patch.y as usize * PATCHES[0] + patch.x as usize)
    }

    fn land(&self, point: Vec2) -> bool {
        Self::patch(point).is_some_and(|patch| self.ground[patch])
    }

    /// Walls, and holes in the ground that are not the sea.
    pub fn blocked(&self, point: Vec2) -> bool {
        self.at(point).next().is_some() || !self.land(point) && !self.sea(point)
    }

    /// Open sea, deep enough to swim in. All beyond the squares is sea.
    pub fn sea(&self, point: Vec2) -> bool {
        match Self::patch(point) {
            Some(patch) => self.water.get(patch).copied().unwrap_or(false),
            None => true,
        }
    }

    /// The edge of the sea along the ground.
    pub fn shore(&self, point: Vec2) -> bool {
        Self::patch(point).is_some_and(|patch| self.shore.get(patch).copied().unwrap_or(false))
    }

    /// Finds the open sea: squares without ground or anything solid that the
    /// edge of the squares reaches. Holes inside the town stay walls.
    fn flood_water(&mut self) {
        let [width, height] = PATCHES;
        let open = |plan: &Self, index: usize| {
            let middle = TORINA_CORNER
                + (Vec2::new((index % width) as f32, (index / width) as f32) + 0.5) * PATCH;
            let raised = plan.raised.get(index).copied().unwrap_or(false);
            !plan.ground[index] && !raised && plan.at(middle).next().is_none()
        };
        let mut water = vec![false; width * height];
        let mut waiting: Vec<usize> = (0..width * height)
            .filter(|index| {
                let (x, y) = (index % width, index / width);
                x == 0 || y == 0 || x == width - 1 || y == height - 1
            })
            .collect();
        while let Some(index) = waiting.pop() {
            if water[index] || !open(self, index) {
                continue;
            }
            water[index] = true;
            let (x, y) = (index % width, index / width);
            if x > 0 {
                waiting.push(index - 1);
            }
            if x + 1 < width {
                waiting.push(index + 1);
            }
            if y > 0 {
                waiting.push(index - width);
            }
            if y + 1 < height {
                waiting.push(index + width);
            }
        }
        let shore = (0..width * height)
            .map(|index| {
                let (x, y) = ((index % width) as i32, (index / width) as i32);
                water[index]
                    && (-1..=1).any(|dy| {
                        (-1..=1).any(|dx| {
                            let (nx, ny) = (x + dx, y + dy);
                            let inside = (0..width as i32).contains(&nx) && (0..height as i32).contains(&ny);
                            inside && !water[ny as usize * width + nx as usize]
                        })
                    })
            })
            .collect();
        self.water = water;
        self.shore = shore;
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

    /// Marks the land below a triangle that lies flat near the ground, and
    /// the squares below what stands above the water.
    fn pave(&mut self, corners: &[[f32; 5]; 3]) {
        let heights = corners.map(|corner| corner[2]);
        let lowest = heights.iter().fold(f32::MAX, |a, b| a.min(*b));
        let highest = heights.iter().fold(f32::MIN, |a, b| a.max(*b));
        let flat = heights.iter().all(|z| (-6.0..12.0).contains(z)) && highest - lowest < 2.0;
        let raised = !flat && highest > RAISED_ABOVE && lowest < RAISED_BELOW;
        if !flat && !raised {
            return;
        }
        let [a, b, c] = corners.map(|corner| Vec2::new(corner[0], corner[1]));
        let area = (b - a).perp_dot(c - a);
        if raised {
            if area.abs() / 2.0 < RAISED_AREA {
                self.raise(a, b, c);
            }
            return;
        }
        let low = (a.min(b).min(c) / PATCH).floor().max(Vec2::ZERO).as_uvec2();
        let high = (a.max(b).max(c) / PATCH).ceil().max(Vec2::ZERO).as_uvec2();
        let turn = area.signum();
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

    /// Marks every square that a triangle seen from above reaches into, also
    /// when it is as thin as the side of a boat: points a quarter of a square
    /// apart all over it.
    fn raise(&mut self, a: Vec2, b: Vec2, c: Vec2) {
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        let steps = (longest / (PATCH / 4.0)).ceil().max(1.0) as u32;
        for i in 0..=steps {
            for j in 0..=steps - i {
                let point = a + (b - a) * (i as f32 / steps as f32) + (c - a) * (j as f32 / steps as f32);
                if let Some(index) = Self::patch(TORINA_CORNER + point) {
                    self.raised[index] = true;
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
    /// light away has been made into black pictures. `OUTLINE` is added for
    /// what was drawn without hidden surfaces.
    mode: u8,
}

/// `gml.OUTLINE` of the tools: drawn with `d3d_set_hidden(false)`. Crimelife 2
/// draws a black shell that way, a little larger than a shape, and then the
/// shape inside it, so that the shell shows only as an outline.
const OUTLINE: u8 = 16;

impl Look {
    fn material(&self, library: &mut Library, snowing: bool) -> Handle<Paint> {
        let texture = &winter::ground(&self.texture, snowing);
        let white = self.colour == [255; 3];
        match (self.mode, self.alpha) {
            (mode, _) if mode & OUTLINE != 0 => library.outline(texture, self.colour),
            (1, _) => library.shining(texture, self.colour),
            (0, 255) if white => library.solid(texture),
            (0, 255) => library.coloured(texture, self.colour),
            _ => library.tinted(texture, self.colour, self.alpha),
        }
    }

    fn outline(&self) -> bool {
        self.mode & OUTLINE != 0
    }
}

/// Triangles of one draw call of one object.
struct Part {
    look: usize,
    /// The object, so that it is known which way its walls face.
    middle: Vec2,
    corners: Vec<[[f32; 5]; 3]>,
}

impl Part {
    /// The triangles with their fronts away from the middle of the part, as
    /// the culling of an outline needs: Game Maker's shapes and models do not
    /// all wind the same way.
    fn facing_out(&self) -> Vec<[[f32; 5]; 3]> {
        let bevy = |corner: &[f32; 5]| gm_to_bevy([corner[0], corner[1], corner[2]]);
        let count = (self.corners.len() * 3).max(1) as f32;
        let middle = self.corners.iter().flatten().map(bevy).sum::<Vec3>() / count;
        self.corners
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.each_ref().map(bevy);
                let front = (b - a).cross(c - a);
                if front.dot((a + b + c) / 3.0 - middle) < 0.0 {
                    [triangle[0], triangle[2], triangle[1]]
                } else {
                    *triangle
                }
            })
            .collect()
    }

    /// Its triangles, those of an outline facing out.
    fn triangles(&self, looks: &[Look]) -> Vec<[[f32; 5]; 3]> {
        if looks[self.look].outline() { self.facing_out() } else { self.corners.clone() }
    }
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
    pub plan: TorinaPlan,
    cars: Vec<(&'static VehicleSpec, Vec2, f32)>,
    guns: Vec<(WeaponKind, Vec2)>,
    /// Health packs and stars, and where new stars turn up.
    pickups: Vec<(Goody, Vec2)>,
    star_makers: Vec<Vec2>,
    /// Light poles: which kind, where and how they are turned.
    lamps: Vec<(Lamp, Vec2, f32)>,
    pub doors: Vec<Door>,
}

/// The vehicles of Crimelife 2 that are parked there.
fn car(name: &str) -> Option<&'static VehicleSpec> {
    Some(match name {
        "buick" => &vehicles::BUICK,
        "boxtruck" => &vehicles::BOX_TRUCK,
        "h2" => &vehicles::HUMMER,
        "police" => &vehicles::CRUISER,
        "chopper" => &vehicles::CHOPPER,
        "rio" => &vehicles::RIO,
        "pickup" => &vehicles::PICKUP,
        "ambulance" => &vehicles::MEDIC_TRUCK,
        "mustang" => &vehicles::FASTBACK,
        "schoolbus" => &vehicles::SCHOOL_BUS,
        "forklift" => &vehicles::FORKLIFT,
        "bus" => &vehicles::BUS,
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
    /// Reads a file of `make_torina.py`; `None` if it is not one, or cut short.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut data = Bytes(data);
        if data.take(8)? != b"TORINA1\0" {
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

    /// Every corner of what it shows, in Bevy's axes.
    pub fn corners(&self) -> impl Iterator<Item = Vec3> + '_ {
        let corners = self.parts.iter().flat_map(|part| part.corners.iter().flatten());
        corners.map(|[x, y, z, ..]| gm_to_bevy([*x, *y, *z]))
    }

    /// Meshes by square and look, in the order they are drawn, with the north-
    /// west corner of the room at `corner`. Outdoors, what lies on the ground
    /// can be `snowing` under.
    pub fn build(
        &self,
        commands: &mut Commands,
        library: &mut Library,
        tiles: &mut Tiles,
        corner: Vec2,
        snowing: bool,
    ) {
        let mut triangles = Vec::new();
        let mut pictures = Vec::new();
        let mut batches: HashMap<(IVec2, usize), Vec<usize>> = HashMap::new();
        for (number, part) in self.parts.iter().enumerate() {
            for corners in &part.triangles(&self.looks) {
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
            let material = self.looks[look].material(library, snowing);
            let centre = triangles[members[0]].corners[0];
            let (mut positions, mut uvs) = (Vec::new(), Vec::new());
            for member in members {
                positions.extend(triangles[member].corners.map(|at| (at - centre).to_array()));
                uvs.extend(pictures[member]);
            }
            let indices = (0..positions.len() as u32).collect();
            let mesh = build_mesh(positions, uvs, indices);
            commands.spawn((
                Scenery::of(&mesh, centre),
                Mesh3d(library.meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::from_translation(centre),
            ));
        }
    }
}

impl Drawing {
    /// Meshes around the middle of what moves, as children of `parent`.
    pub fn spawn_under(&self, commands: &mut Commands, library: &mut Library, parent: Entity) {
        for (mesh, material) in self.pieces(library) {
            commands.spawn((mesh, material, Transform::IDENTITY, ChildOf(parent)));
        }
    }

    /// A mesh and material for each look, to be spawned as often as needed.
    pub fn pieces(&self, library: &mut Library) -> Vec<(Mesh3d, MeshMaterial3d<Paint>)> {
        let mut batches: HashMap<usize, (Vec<[f32; 3]>, Vec<[f32; 2]>)> = HashMap::new();
        for part in &self.parts {
            let (positions, uvs) = batches.entry(part.look).or_default();
            for corner in part.triangles(&self.looks).iter().flatten() {
                positions.push(gm_to_bevy([corner[0], corner[1], corner[2]]).to_array());
                uvs.push([corner[3], corner[4]]);
            }
        }
        let mut pieces = Vec::new();
        // In the order of the looks, as the parts were drawn.
        let mut batches: Vec<_> = batches.into_iter().collect();
        batches.sort_by_key(|(look, _)| *look);
        for (look, (positions, uvs)) in batches {
            let look = &self.looks[look];
            let material = match (look.mode, look.alpha) {
                _ if look.outline() => library.outline(&look.texture, look.colour),
                (1, _) => library.shining(&look.texture, look.colour),
                (0, 255) => library.coloured(&look.texture, look.colour),
                _ => library.tinted(&look.texture, look.colour, look.alpha),
            };
            let indices = (0..positions.len() as u32).collect();
            let mesh = library.meshes.add(build_mesh(positions, uvs, indices));
            pieces.push((Mesh3d(mesh), MeshMaterial3d(material)));
        }
        pieces
    }
}

impl Town {
    pub fn read() -> Option<Self> {
        let data = std::fs::read(crate::modelfmt::asset("torina/city.bin")).ok()?;
        let places = std::fs::read_to_string(crate::modelfmt::asset("torina/places.tsv")).ok()?;
        let mut town = Self::parse(&data, &places)?;
        town.cars.extend(JOB_CARS.map(|(spec, at, direction)| (spec, TORINA_CORNER + at, direction)));
        Some(town)
    }

    fn parse(data: &[u8], places: &str) -> Option<Self> {
        let drawing = Drawing::parse(data)?;
        let mut town = Self {
            drawing,
            plan: TorinaPlan {
                ground: vec![false; PATCHES[0] * PATCHES[1]],
                raised: vec![false; PATCHES[0] * PATCHES[1]],
                ..default()
            },
            cars: Vec::new(),
            guns: Vec::new(),
            pickups: Vec::new(),
            star_makers: Vec::new(),
            lamps: Vec::new(),
            doors: Vec::new(),
        };
        for part in &town.drawing.parts {
            for triangle in &part.corners {
                town.plan.pave(triangle);
            }
        }

        // The solids are known only after the places are read.
        for line in places.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |index: usize| fields.get(index)?.parse::<f32>().ok();
            let spot = |index: usize| {
                Some(TORINA_CORNER + Vec2::new(number(index)?, number(index + 1)?))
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
                "health" | "star" | "armor" => town.pickups.push((Goody::named(fields[0])?, spot(1)?)),
                "starmaker" => town.star_makers.push(spot(1)?),
                "lamp" => town.lamps.push((Lamp::named(fields[1])?, spot(2)?, number(4)?)),
                "door" => town.doors.push(Door {
                    room: fields.get(1)?.to_string(),
                    at: spot(2)?,
                    out: Vec2::new(number(4)?, number(5)?),
                }),
                _ => {}
            }
        }
        town.plan.flood_water();
        Some(town)
    }
}

fn sea(picture: f32) -> Mesh {
    let low = TORINA_CORNER - Vec2::splat(SEA_MARGIN);
    let high = TORINA_CORNER + SIZE + Vec2::splat(SEA_MARGIN);
    let corners = [low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)];
    build_mesh(
        corners.map(|at| gm_to_bevy([at.x - low.x, at.y - low.y, 0.0]).to_array()).to_vec(),
        corners.map(|at| ((at - low) / picture).to_array()).to_vec(),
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
    clock: Res<Clock>,
    mut world: ResMut<CollisionWorld>,
    (mut tiles, mut makers): (ResMut<Tiles>, ResMut<StarMakers>),
    waves: Option<Res<crate::water::Sea>>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut figure: Query<(&mut Stepped, &mut Transform), With<Player>>,
    mut done: Local<bool>,
) {
    if *done || progress.city != City::Torina || menu.is_open() {
        return;
    }
    *done = true;
    let Some(town) = Town::read() else {
        error!("cannot load Torina City from {}", asset_root().join("torina").display());
        return;
    };
    town.drawing.build(&mut commands, &mut library, &mut tiles, TORINA_CORNER, clock.snowing());
    let low = TORINA_CORNER - Vec2::splat(SEA_MARGIN);
    let place = Transform::from_translation(gm_to_bevy([low.x, low.y, SEA_LEVEL]));
    // Seaside's rolling waves; Crimelife 2's still sea if those are missing.
    if let Some(waves) = waves {
        commands.spawn((Mesh3d(library.meshes.add(sea(WAVES_PICTURE))), MeshMaterial3d(waves.material.clone()), place));
    } else {
        tiles.0.insert(SEA.to_string());
        commands.spawn((
            Mesh3d(library.meshes.add(sea(SEA_PICTURE))),
            MeshMaterial3d(library.tinted(SEA, [255; 3], 230)),
            place,
        ));
    }
    for (number, (spec, at, direction)) in town.cars.iter().enumerate() {
        let paint = number % spec.paints();
        let car = spawn_vehicle(&mut commands, &mut library, &cache, spec, *at, *direction, paint);
        if !JOB_CARS.iter().any(|(job, ..)| job.is(spec)) {
            vehicles::belongs_to_somebody(&mut commands, car);
        }
    }
    for (kind, at) in &town.guns {
        spawn_pickup(&mut commands, &mut library, *kind, *at);
    }
    for (goody, at) in &town.pickups {
        pickups::spawn(&mut commands, &mut library, *goody, *at, None);
    }
    makers.add(&town.star_makers);
    let buildings = crate::buildings::open(&mut commands, &mut library, &mut tiles, &mut world, &town.doors);
    commands.insert_resource(buildings);
    world.torina = Some(town.plan);
    street::add_lamps(&mut commands, &mut library, &mut world, &town.lamps);

    // A saved game goes on in front of the player's house, where the bus of
    // `arrival.rs` leaves a new one.
    let (start, facing) = crate::arrival::home();
    player.place(start, facing);
    (camera.yaw, camera.pitch) = (facing, -4.0);
    if let Ok((mut stepped, mut transform)) = figure.single_mut() {
        stepped.jump(player.root());
        *transform = player.root();
    }
}

#[cfg(test)]
impl Town {
    fn posts(&self) -> Vec<street::Post> {
        let kind = street::Kind::Lamp;
        self.lamps.iter().map(|(lamp, at, way)| street::Post::new(kind(*lamp), *at, *way)).collect()
    }
}

/// The taxi and the fire engine, where they stand in the world.
#[cfg(test)]
pub fn job_cars() -> Vec<(&'static VehicleSpec, Vec2, f32)> {
    JOB_CARS.iter().map(|(spec, at, direction)| (*spec, TORINA_CORNER + *at, *direction)).collect()
}

/// The health packs and stars, and the places of the makers of stars.
#[cfg(test)]
pub fn pickups() -> (Vec<(Goody, Vec2)>, Vec<Vec2>) {
    let town = Town::read().expect("the files of Torina City");
    (town.pickups, town.star_makers)
}

/// The names of the vehicles that are parked in the town.
#[cfg(test)]
pub fn parked_names() -> Vec<&'static str> {
    Town::read().expect("the files of Torina City").cars.iter().map(|(spec, ..)| spec.name).collect()
}

/// What stops people and cars in the town, with nothing else.
#[cfg(test)]
pub fn collision() -> CollisionWorld {
    let town = Town::read().expect("the files of Torina City");
    let mut world = CollisionWorld::default();
    world.posts = town.posts();
    world.torina = Some(town.plan);
    world
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::direction_vector;
    use crate::player::blocked_at;

    fn world() -> (CollisionWorld, Town) {
        let mut town = Town::read().expect("the files of Torina City");
        let mut world = CollisionWorld::default();
        world.posts = town.posts();
        world.torina = Some(std::mem::take(&mut town.plan));
        (world, town)
    }

    #[test]
    fn every_picture_of_the_town_is_there() {
        let town = Town::read().expect("the files of Torina City");
        assert!(town.drawing.parts.len() > 6000 && town.cars.len() > 20 && town.guns.len() == 9);
        let textures = asset_root().join("textures");
        for texture in town.drawing.textures() {
            assert!(textures.join(format!("{texture}.png")).is_file(), "{texture}");
        }
        let rooms: Vec<&str> = town.doors.iter().map(|door| door.room.as_str()).collect();
        assert_eq!(rooms, ["museum", "house2", "home", "weapons", "cinema", "bowling"]);
        assert!(textures.join(format!("{SEA}.png")).is_file());
        // Half a file is no town.
        let data = std::fs::read(asset_root().join("torina/city.bin")).unwrap();
        assert!(Town::parse(&data[..data.len() / 2], "").is_none());
    }

    #[test]
    fn the_player_gets_everywhere_on_foot() {
        let (world, town) = world();
        let mut goals = vec![City::Torina.hospital_door().0];
        goals.extend(town.doors.iter().map(|door| crate::buildings::outside(&world, door)));
        goals.extend(town.guns.iter().map(|gun| gun.1));
        goals.extend(&world.torina.as_ref().unwrap().people);
        let (start, _) = crate::arrival::home();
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
        let left: Vec<Vec2> = goals.iter().map(|goal| goal - TORINA_CORNER).collect();
        assert!(left.is_empty(), "out of reach: {left:?}");
        assert!(seen.len() > 100_000, "only {} places", seen.len());
    }

    #[test]
    fn its_light_poles_stand_free_and_can_be_hit() {
        let (mut world, town) = world();
        let count = |lamp| town.lamps.iter().filter(|other| other.0 == lamp).count();
        assert_eq!(Lamp::ALL.map(count), [12, 47, 28]);
        for (number, (spec, at, heading)) in town.cars.iter().enumerate() {
            let parked = crate::vehicles::parked(spec, *at, *heading);
            for post in &world.posts {
                assert!(!parked.covers(post.at, post.radius), "car {number} at {}", post.at);
            }
        }
        // Some stand against a wall, but a car reaches all of them.
        for index in 0..world.posts.len() {
            let at = world.posts[index].at;
            let near = |way: f32, far: f32| at + direction_vector(way * 45.0) * far;
            let open = (0..8).filter(|way| {
                [20.0, 60.0].iter().all(|far| {
                    let spot = near(*way as f32, *far);
                    !world.blocked(spot.x, spot.y)
                })
            });
            assert!(open.count() > 0, "{} cannot be reached", at - TORINA_CORNER);
            assert!(blocked_at(&world, at.x + 6.0, at.y, 5.0));
            assert!(world.posts[index].strike(15.0) && !world.posts[index].standing);
        }
    }

    #[test]
    fn torina_has_sea_and_no_lakes() {
        let (world, _) = world();
        let plan = world.torina.as_ref().unwrap();
        let at = |x: f32, y: f32| TORINA_CORNER + Vec2::new(x, y);
        // Open water to swim in, east of the town and off the map's squares.
        for sea in [at(11_000.0, 3000.0), at(17_000.0, 13_000.0), at(100.0, 14_300.0)] {
            assert!(world.in_sea(sea) && !world.solid(sea.x, sea.y), "{}", sea - TORINA_CORNER);
        }
        // Outside the town's edges is no swimming.
        assert!(!world.in_sea(at(-500.0, 3000.0)));
        // The boat at the end of the pier stands in the way of swimmers.
        let boat = at(9072.0, 3200.0);
        assert!(world.solid(boat.x, boat.y) && !world.in_sea(boat));
        assert!(world.in_sea(at(9072.0, 3400.0)), "the water beside it is open");
        // Whatever is not ground nor solid has been found to join the sea.
        assert!(plan.water.iter().filter(|water| **water).count() > 100_000);
        // Streets and the home stay dry.
        let (home, _) = crate::arrival::home();
        assert!(!world.in_sea(home) && !world.in_sea(at(4000.0, 770.0)));
    }

    #[test]
    fn a_hole_in_the_ground_is_no_lake() {
        let mut plan = TorinaPlan { ground: vec![true; PATCHES[0] * PATCHES[1]], ..default() };
        let square = |x: usize, y: usize| y * PATCHES[0] + x;
        let middle = |x: usize, y: usize| TORINA_CORNER + (Vec2::new(x as f32, y as f32) + 0.5) * PATCH;
        // A hole in the middle, and a bay that opens at the western edge.
        for (x, y) in [(200, 200), (201, 200), (200, 201)] {
            plan.ground[square(x, y)] = false;
        }
        for x in 0..10 {
            plan.ground[square(x, 100)] = false;
        }
        plan.flood_water();
        assert!(!plan.sea(middle(200, 200)) && plan.blocked(middle(200, 200)), "the hole is a wall");
        assert!(plan.sea(middle(5, 100)) && !plan.blocked(middle(5, 100)), "the bay is sea");
        assert!(plan.shore(middle(5, 100)), "a bay one square wide is all shore");
        assert!(!plan.sea(middle(5, 101)) && !plan.blocked(middle(5, 101)), "the land beside it");
        assert!(plan.sea(TORINA_CORNER - Vec2::splat(10.0)), "beyond the squares");
        assert!(!plan.shore(middle(300, 300)));
    }

    #[test]
    fn a_swimmer_reaches_the_sea_off_torina() {
        let (world, _) = world();
        let plan = world.torina.as_ref().unwrap();
        // From the street near the sea, east into the water.
        let start = TORINA_CORNER + Vec2::new(8600.0, 3200.0);
        assert!(!world.in_sea(start) && !world.solid(start.x, start.y));
        let path: Vec<Vec2> = (0..200).map(|step| start + Vec2::X * step as f32 * 4.0).collect();
        let wet = path.iter().position(|point| world.in_sea(*point)).expect("the sea is near");
        for point in &path[..=wet] {
            assert!(!crate::player::solid_at(&world, point.x, point.y, 6.0), "{}", *point - TORINA_CORNER);
        }
        // People and traffic stop at the shore, as on Seaside's beaches.
        let shore = path[wet];
        assert!(plan.shore(shore) && world.blocked(shore.x, shore.y) && !world.solid(shore.x, shore.y));
        assert!(path[wet..].iter().any(|point| world.in_sea(*point) && !world.blocked(point.x, point.y)));
    }

    #[test]
    fn the_jet_ski_of_torina_floats_free() {
        let (world, _) = world();
        let (_, mooring, _) = crate::vehicles::MOORINGS[1];
        assert_eq!(City::at(mooring), City::Torina);
        for way in 0..16 {
            let out = Vec2::from_angle(way as f32 * std::f32::consts::TAU / 16.0);
            for reach in [0.0, 30.0, 60.0] {
                let point = mooring + out * reach;
                assert!(world.in_sea(point) && !world.blocked(point.x, point.y), "{point}");
            }
        }
        // The trainer finds water for one near home.
        let (home, facing) = crate::arrival::home();
        let half = Vec2::new(24.0, 8.0);
        let spot = crate::trainer::spawn_spot(&world, &crate::vehicles::JETSKI, half, home, facing, |_| false);
        assert!(spot.is_none(), "home is too far from the water for the trainer");
        let beach = TORINA_CORNER + Vec2::new(8600.0, 3200.0);
        let spot = crate::trainer::spawn_spot(&world, &crate::vehicles::JETSKI, half, beach, facing, |_| false);
        assert!(spot.is_some_and(|at| world.in_sea(at)));
    }

    #[test]
    fn nobody_walks_into_the_sea_or_through_houses() {
        let (world, _) = world();
        let at = |x: f32, y: f32| TORINA_CORNER + Vec2::new(x, y);
        let plan = world.torina.as_ref().unwrap();
        // The hospital, the cinema's block, and a street.
        assert!(world.in_building(at(6672.0, 5344.0)));
        assert!(!world.blocked(at(4000.0, 770.0).x, 770.0));
        assert!(plan.distance_to_sea(at(4040.0, 3000.0)) > 1200.0);
        assert!(plan.distance_to_sea(at(8600.0, 3200.0)) < 400.0);
    }
}
