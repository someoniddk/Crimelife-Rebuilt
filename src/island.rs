//! The vacation island, far out in the sea west of Seaside City. Neither game
//! has it: people on holiday lie on its beach, jet skis float at its dock, and
//! the town's helicopter stands on it, so that whoever wants to fly has to
//! cross the water first. `tools/make_island.py` draws its pictures.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::library::Library;
use crate::modelfmt::{build_mesh, gm_to_bevy};
use crate::npcs::NewPed;
use crate::player::PlayerState;
use crate::quality::Scenery;
use crate::textures::Tiles;
use crate::water::Sea;

/// The middle of the island. All other places here are seen from it.
pub const MIDDLE: Vec2 = Vec2::new(-7600.0, 6400.0);
/// Nothing of the island, nor of its dock, is farther from the middle.
const REACH: f32 = 1100.0;
/// It never snows this close to it: that is why people come here.
const WARM: f32 = 1500.0;
/// The helicopter's place, on the far side from the dock.
const PAD: Vec2 = Vec2::new(-230.0, -60.0);
const PAD_SIZE: f32 = 100.0;
pub const HELIPAD: (Vec2, f32) = (Vec2::new(MIDDLE.x + PAD.x, MIDDLE.y + PAD.y), 0.0);
/// The grass covers this share of the way from the middle to the shore.
const GRASS: f32 = 0.62;
/// The dock: from the beach out to sea, with a wider end.
const DOCK: [[Vec2; 2]; 2] = [
    [Vec2::new(620.0, -30.0), Vec2::new(1040.0, 30.0)],
    [Vec2::new(960.0, -56.0), Vec2::new(1040.0, 56.0)],
];
/// The jet skis lie beside the dock with their bows to the open water.
pub const BERTHS: [(Vec2, f32); 4] = [
    berth(790.0, -72.0, 90.0),
    berth(890.0, -72.0, 90.0),
    berth(790.0, 72.0, 270.0),
    berth(890.0, 72.0, 270.0),
];
/// People on foot stay this far from the edge of the land.
const SHORELINE: f32 = 8.0;

/// What the picture for the maps shows, from the middle.
pub const ON_THE_MAP: [Vec2; 2] = [Vec2::new(-810.0, -810.0), Vec2::new(1080.0, 810.0)];
pub const MAP_PICTURE: &str = "island_map";

const PALMS: [Vec2; 17] = [
    Vec2::new(-420.0, -230.0), Vec2::new(-250.0, -330.0), Vec2::new(-90.0, -300.0),
    Vec2::new(90.0, -400.0), Vec2::new(250.0, -330.0), Vec2::new(400.0, -270.0),
    Vec2::new(470.0, -60.0), Vec2::new(480.0, 80.0), Vec2::new(380.0, 330.0),
    Vec2::new(170.0, 380.0), Vec2::new(20.0, 300.0), Vec2::new(-150.0, 400.0),
    Vec2::new(-290.0, 260.0), Vec2::new(-450.0, 170.0), Vec2::new(-510.0, -40.0),
    Vec2::new(120.0, -110.0), Vec2::new(60.0, 120.0),
];
const PALM_HEIGHT: f32 = 100.0;
const TRUNK: f32 = 5.5;
/// What stops things at a palm: no more than the trunk, or the camera would
/// jump at every one of them.
const TRUNK_STOPS: f32 = 48.0;

/// Parasols, each with a towel on either side, and the colours of both.
const PARASOLS: [(Vec2, Cloth); 5] = [
    (Vec2::new(560.0, -190.0), Cloth::Red),
    (Vec2::new(570.0, 180.0), Cloth::Blue),
    (Vec2::new(480.0, -330.0), Cloth::Yellow),
    (Vec2::new(300.0, 470.0), Cloth::Teal),
    (Vec2::new(460.0, 330.0), Cloth::Orange),
];
/// From the parasol to the middle of each towel.
const TOWELS: [Vec2; 2] = [Vec2::new(0.0, -26.0), Vec2::new(0.0, 26.0)];
const TOWEL: Vec2 = Vec2::new(24.0, 9.0);
/// Whose towels are taken: the parasol and the side.
const SUNBATHERS: [(usize, usize); 6] = [(0, 0), (0, 1), (1, 0), (2, 1), (3, 0), (4, 1)];
/// Where the others stroll about, and how far.
const STROLLERS: [(Vec2, f32); 9] = [
    (Vec2::new(330.0, -100.0), 60.0), (Vec2::new(350.0, -80.0), 60.0),
    (Vec2::new(560.0, 20.0), 120.0), (Vec2::new(520.0, 250.0), 160.0),
    (Vec2::new(250.0, 210.0), 150.0), (Vec2::new(0.0, 0.0), 200.0),
    (Vec2::new(-40.0, -470.0), 160.0), (Vec2::new(-60.0, 520.0), 160.0),
    (Vec2::new(990.0, 0.0), 35.0),
];

/// `obj_seahouse` of Seaside's beach: the holiday cabins.
const CABINS: [Vec2; 3] = [Vec2::new(250.0, -220.0), Vec2::new(200.0, 270.0), Vec2::new(300.0, 130.0)];
const CABIN: Vec2 = Vec2::new(33.0, 31.0);
const CABIN_HEIGHT: f32 = 67.0;
/// The beach bar: a counter under a thatched roof on four posts.
const BAR: Vec2 = Vec2::new(410.0, -150.0);
const COUNTER: Vec2 = Vec2::new(11.0, 38.0);
const COUNTER_HEIGHT: f32 = 17.0;
const ROOF: Vec2 = Vec2::new(46.0, 62.0);
const ROOF_POSTS: Vec2 = Vec2::new(38.0, 54.0);

const SHALLOWS_PICTURE: &str = "island_shallows";

/// They are there while the player is nearer than the first, and gone once
/// farther off than the second, long after the fog has hidden them.
const WELCOME: f32 = 4500.0;
const FAREWELL: f32 = 6500.0;

const SAND_HEIGHT: f32 = -0.2;
const SEA_LEVEL: f32 = -3.0;
/// Steps around the island in which its ground is drawn.
const SIDES: usize = 120;

const fn berth(x: f32, y: f32, facing: f32) -> (Vec2, f32) {
    (Vec2::new(MIDDLE.x + x, MIDDLE.y + y), facing)
}

/// How far the water is from the middle, `turn` from east to south.
fn shore(turn: f32) -> f32 {
    640.0 + 55.0 * (2.0 * turn + 0.6).sin() + 35.0 * (3.0 * turn + 2.0).sin() + 18.0 * (7.0 * turn).sin()
}

fn way(turn: f32) -> Vec2 {
    Vec2::from_angle(turn)
}

/// Whether it is warm: near the island also at Christmas.
pub fn is_warm(at: Vec2) -> bool {
    at.distance(MIDDLE) < WARM
}

/// How far a place is from the beach of the island.
pub fn distance_to_shore(at: Vec2) -> f32 {
    let from = at - MIDDLE;
    (from.length() - shore(from.y.atan2(from.x))).abs()
}

/// What keeps people off: round or square, and how high it is.
#[derive(Clone, Copy)]
struct Thing {
    at: Vec2,
    half: Vec2,
    round: bool,
    height: f32,
}

impl Thing {
    fn covers(&self, point: Vec2) -> bool {
        let off = point - self.at;
        if self.round {
            off.length_squared() < self.half.x * self.half.x
        } else {
            off.abs().cmplt(self.half).all()
        }
    }
}

/// The land of the island and what stands on it, for `CollisionWorld`.
pub struct Plan(Vec<Thing>);

impl Plan {
    pub fn new() -> Self {
        let round = |at: Vec2, size: f32, height: f32| Thing { at, half: Vec2::splat(size), round: true, height };
        let square = |at: Vec2, half: Vec2, height: f32| Thing { at, half, round: false, height };
        let mut things: Vec<Thing> = PALMS.iter().map(|at| round(*at, TRUNK, TRUNK_STOPS)).collect();
        things.extend(PARASOLS.iter().map(|(at, _)| round(*at, 2.0, 40.0)));
        things.extend(CABINS.iter().map(|at| square(*at, CABIN, CABIN_HEIGHT)));
        things.push(square(BAR, COUNTER, COUNTER_HEIGHT));
        things.extend(corners(ROOF_POSTS).map(|corner| square(BAR + corner, Vec2::splat(2.5), 50.0)));
        Self(things)
    }

    /// From the middle, if the island or its dock can be there at all.
    fn local(point: Vec2) -> Option<Vec2> {
        let from = point - MIDDLE;
        (from.abs().max_element() < REACH).then_some(from)
    }

    /// How far inside the land a place lies; less than 0 in the water.
    fn inland(from: Vec2) -> f32 {
        let beach = shore(from.y.atan2(from.x)) - from.length();
        DOCK.iter()
            .map(|[low, high]| (from - *low).min(*high - from).min_element())
            .fold(beach, f32::max)
    }

    /// Sand, grass or the planks of the dock.
    pub fn is_land(&self, point: Vec2) -> bool {
        Self::local(point).is_some_and(|from| Self::inland(from) >= 0.0)
    }

    /// The edge that people on holiday keep behind.
    pub fn on_shoreline(&self, point: Vec2) -> bool {
        Self::local(point).is_some_and(|from| (0.0..SHORELINE).contains(&Self::inland(from)))
    }

    fn thing(&self, point: Vec2) -> Option<&Thing> {
        let from = Self::local(point)?;
        self.0.iter().find(|thing| thing.covers(from))
    }

    pub fn solid(&self, point: Vec2) -> bool {
        self.thing(point).is_some()
    }

    pub fn height(&self, point: Vec2) -> f32 {
        self.thing(point).map_or(0.0, |thing| thing.height)
    }
}

fn corners(half: Vec2) -> [Vec2; 4] {
    [-half, Vec2::new(half.x, -half.y), half, Vec2::new(-half.x, half.y)]
}

/// The columns of `island_cloth`.
#[derive(Clone, Copy)]
enum Cloth {
    Red,
    White,
    Blue,
    Yellow,
    Orange,
    Teal,
    Brown = 7,
}

impl Cloth {
    fn uv(self) -> [f32; 2] {
        [(self as usize as f32 + 0.5) / 8.0, 0.5]
    }
}

/// Triangles by the picture they show, from the middle of the island.
#[derive(Default)]
struct Drawing(BTreeMap<&'static str, (Vec<[f32; 3]>, Vec<[f32; 2]>)>);

impl Drawing {
    fn triangle(&mut self, picture: &'static str, corners: [(Vec3, [f32; 2]); 3]) {
        let (positions, uvs) = self.0.entry(picture).or_default();
        for (at, uv) in corners {
            positions.push(gm_to_bevy(at.to_array()).to_array());
            uvs.push(uv);
        }
    }

    fn square(&mut self, picture: &'static str, [a, b, c, d]: [(Vec3, [f32; 2]); 4]) {
        self.triangle(picture, [a, b, c]);
        self.triangle(picture, [a, c, d]);
    }

    /// A box that repeats its picture every `repeat`; the sides have another.
    fn block(&mut self, [top, side]: [&'static str; 2], low: Vec3, high: Vec3, repeat: f32) {
        let flat = |x: f32, y: f32| (Vec3::new(x, y, high.z), [y / repeat, x / repeat]);
        self.square(top, [flat(low.x, low.y), flat(high.x, low.y), flat(high.x, high.y), flat(low.x, high.y)]);
        let ends = corners((high - low).truncate() / 2.0).map(|corner| corner + (low + high).truncate() / 2.0);
        for edge in 0..4 {
            let (from, to) = (ends[edge], ends[(edge + 1) % 4]);
            let long = from.distance(to) / repeat;
            let tall = (high.z - low.z) / repeat;
            self.square(side, [
                (from.extend(low.z), [0.0, tall]),
                (to.extend(low.z), [long, tall]),
                (to.extend(high.z), [long, 0.0]),
                (from.extend(high.z), [0.0, 0.0]),
            ]);
        }
    }

    /// The beach runs down to the water, where `ring` shows it go on.
    fn ground(&mut self) {
        const STEPS: [(f32, f32); 2] = [(-55.0, SAND_HEIGHT), (4.0, SEA_LEVEL - 0.2)];
        let sand = |at: Vec2, z: f32| (at.extend(z), (at / 160.0).to_array());
        let grass = |at: Vec2| (at.extend(0.0), (at / 200.0).to_array());
        for side in 0..SIDES {
            let turns = [side, side + 1].map(|side| side as f32 * TAU / SIDES as f32);
            let at = |end: usize, off: f32| way(turns[end]) * (shore(turns[end]) + off);
            let (inner, height) = STEPS[0];
            self.triangle("island_sand", [
                sand(Vec2::ZERO, height), sand(at(0, inner), height), sand(at(1, inner), height),
            ]);
            for pair in STEPS.windows(2) {
                let [(near, high), (far, low)] = [pair[0], pair[1]];
                self.square("island_sand", [
                    sand(at(0, near), high), sand(at(0, far), low),
                    sand(at(1, far), low), sand(at(1, near), high),
                ]);
            }
            let green = |end: usize| at(end, 0.0) * GRASS;
            self.triangle("island_grass", [grass(Vec2::ZERO), grass(green(0)), grass(green(1))]);
        }
    }

    fn dock(&mut self) {
        let [walk, end] = DOCK;
        for [low, high] in [[walk[0], Vec2::new(end[0].x, walk[1].y)], end] {
            self.block(["island_planks", "island_timber"], low.extend(-2.4), high.extend(0.2), 64.0);
        }
        let mut piles = Vec::new();
        for x in [740.0, 840.0, 940.0] {
            piles.extend([Vec2::new(x, -31.0), Vec2::new(x, 31.0)]);
        }
        piles.extend(corners(Vec2::new(41.0, 57.0)).map(|corner| Vec2::new(1000.0, 0.0) + corner));
        for pile in piles {
            let half = Vec2::splat(3.0);
            self.block(["island_planks", "island_timber"], (pile - half).extend(-20.0), (pile + half).extend(11.0), 32.0);
        }
    }

    fn palm(&mut self, number: usize, foot: Vec2) {
        const RINGS: usize = 6;
        const EDGES: usize = 7;
        // Each leans its own way, by its number.
        let lean = way(number as f32 * 2.4) * (12.0 + (number * 7 % 5) as f32 * 4.0);
        let tall = PALM_HEIGHT + (number * 5 % 7) as f32 * 4.0;
        let ring = |ring: usize, edge: usize| {
            let up = ring as f32 / RINGS as f32;
            let round = way(edge as f32 * TAU / EDGES as f32) * (TRUNK - 2.3 * up);
            let at = foot + lean * up * up + round;
            (at.extend(-1.0 + up * (tall + 1.0)), [edge as f32 / EDGES as f32, up * 3.0])
        };
        for up in 0..RINGS {
            for edge in 0..EDGES {
                self.square("island_trunk", [
                    ring(up, edge), ring(up, edge + 1), ring(up + 1, edge + 1), ring(up + 1, edge),
                ]);
            }
        }
        let crown = (foot + lean).extend(tall);
        for nut in 0..3 {
            let at = crown + (way(nut as f32 * 2.1) * 4.5).extend(-4.0);
            let half = Vec3::splat(2.4);
            self.block(["island_timber"; 2], at - half, at + half, 32.0);
        }
        const FRONDS: usize = 10;
        for frond in 0..FRONDS {
            let turn = frond as f32 * TAU / FRONDS as f32 + number as f32;
            let (out, across) = (way(turn), way(turn).perp());
            // Every other one starts steeper: an upper and a lower crown.
            let rise = if frond % 2 == 0 { 0.55 } else { 0.15 };
            let bend = |along: f32| {
                let far = 58.0 * along;
                crown + (out * far * (1.0 - 0.12 * along)).extend(far * rise - 46.0 * along * along)
            };
            const PIECES: usize = 5;
            for piece in 0..PIECES {
                let [near, far] = [piece, piece + 1].map(|end| end as f32 / PIECES as f32);
                // The two halves hang from the stalk like a roof.
                for side in [-1.0, 1.0] {
                    let edge = (across * side * 15.0).extend(-5.0);
                    let v = 0.5 + side * 0.5;
                    self.square("island_palm", [
                        (bend(near), [near, 0.5]), (bend(far), [far, 0.5]),
                        (bend(far) + edge, [far, v]), (bend(near) + edge, [near, v]),
                    ]);
                }
            }
        }
    }

    fn parasol(&mut self, at: Vec2, cloth: Cloth) {
        const PANELS: usize = 12;
        let pole = Vec2::splat(0.9);
        self.block(["island_timber"; 2], (at - pole).extend(-1.0), (at + pole).extend(50.0), 32.0);
        for panel in 0..PANELS {
            let [a, b] = [panel, panel + 1].map(|end| at + way(end as f32 * TAU / PANELS as f32) * 34.0);
            let uv = if panel % 2 == 0 { cloth } else { Cloth::White }.uv();
            self.triangle("island_cloth", [(at.extend(52.0), uv), (a.extend(41.0), uv), (b.extend(41.0), uv)]);
            self.square("island_cloth", [
                (a.extend(41.0), uv), (b.extend(41.0), uv), (b.extend(38.0), uv), (a.extend(38.0), uv),
            ]);
        }
        for towel in TOWELS {
            // Three stripes, the middle one white.
            for (stripe, colour) in [cloth, Cloth::White, cloth].into_iter().enumerate() {
                let third = TOWEL.y * 2.0 / 3.0;
                let low = at + towel + Vec2::new(-TOWEL.x, -TOWEL.y + stripe as f32 * third);
                let ends = [Vec2::ZERO, Vec2::new(TOWEL.x * 2.0, 0.0), Vec2::new(TOWEL.x * 2.0, third), Vec2::new(0.0, third)];
                self.square("island_cloth", ends.map(|end| ((low + end).extend(0.15), colour.uv())));
            }
        }
    }

    fn bar(&mut self) {
        let wood = ["island_planks", "island_timber"];
        self.block(wood, (BAR - COUNTER).extend(-1.0), (BAR + COUNTER).extend(COUNTER_HEIGHT), 32.0);
        for corner in corners(ROOF_POSTS) {
            let half = Vec2::splat(2.0);
            self.block(wood, (BAR + corner - half).extend(-1.0), (BAR + corner + half).extend(52.0), 32.0);
        }
        let ends = corners(ROOF).map(|corner| BAR + corner);
        let top = BAR.extend(82.0);
        for edge in 0..4 {
            let (from, to) = (ends[edge], ends[(edge + 1) % 4]);
            let long = from.distance(to) / 64.0;
            self.triangle("island_thatch", [
                (top, [long / 2.0, 0.0]), (from.extend(48.0), [0.0, 1.0]), (to.extend(48.0), [long, 1.0]),
            ]);
        }
        // What there is to drink.
        for (glass, cloth) in [Cloth::Orange, Cloth::Red, Cloth::Yellow, Cloth::Teal].into_iter().enumerate() {
            let at = (BAR + Vec2::new(-3.0, glass as f32 * 15.0 - 24.0)).extend(COUNTER_HEIGHT);
            for (from, size, colour) in [(0.0, 1.3, cloth), (4.5, 0.4, Cloth::Brown)] {
                let half = Vec3::new(size, size, 2.3);
                let middle = at + Vec3::Z * (from + 2.3);
                for corner in 0..4 {
                    let ends = corners(half.truncate());
                    let (a, b) = (ends[corner], ends[(corner + 1) % 4]);
                    self.square("island_cloth", [
                        (middle + a.extend(-half.z), colour.uv()), (middle + b.extend(-half.z), colour.uv()),
                        (middle + b.extend(half.z), colour.uv()), (middle + a.extend(half.z), colour.uv()),
                    ]);
                }
                self.square("island_cloth", corners(half.truncate()).map(|end| (middle + end.extend(half.z), colour.uv())));
            }
        }
    }

    fn helipad(&mut self) {
        // The H is read by those who come over from the dock.
        let ends = corners(Vec2::splat(PAD_SIZE)).map(|end| (PAD + end).extend(0.15));
        let uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        self.square("island_helipad", [0, 1, 2, 3].map(|end| (ends[end], uvs[end])));
    }

    fn whole() -> Self {
        let mut drawing = Self::default();
        drawing.ground();
        drawing.dock();
        for (number, palm) in PALMS.into_iter().enumerate() {
            drawing.palm(number, palm);
        }
        for (at, cloth) in PARASOLS {
            drawing.parasol(at, cloth);
        }
        drawing.bar();
        drawing.helipad();
        drawing
    }
}

/// The surf: from the sea, where its picture begins, up the beach.
const SURF: [(f32, f32, f32); 3] = [(34.0, SEA_LEVEL + 0.2, 0.0), (0.0, SEA_LEVEL + 0.3, 0.68), (-16.0, SEA_LEVEL + 1.1, 1.0)];
/// The sand under the water, less and less of it.
const SHALLOWS: [(f32, f32, f32); 2] = [(0.0, SEA_LEVEL + 0.1, 0.0), (170.0, SEA_LEVEL + 0.1, 1.0)];

/// Rings around the island: how far off the shore, how high, and which column
/// of the picture.
fn ring(rows: &[(f32, f32, f32)]) -> Mesh {
    let (mut positions, mut uvs) = (Vec::new(), Vec::new());
    for side in 0..=SIDES {
        let turn = side as f32 * TAU / SIDES as f32;
        // A whole number of pictures goes round.
        let along = side as f32 / SIDES as f32 * 32.0;
        for &(off, z, u) in rows {
            positions.push(gm_to_bevy((way(turn) * (shore(turn) + off)).extend(z).to_array()).to_array());
            uvs.push([u, along]);
        }
    }
    let mut order = Vec::new();
    for side in 0..SIDES as u32 {
        let wide = rows.len() as u32;
        for row in 0..wide - 1 {
            let a = side * wide + row;
            order.extend([a, a + 1, a + wide + 1, a, a + wide + 1, a + wide]);
        }
    }
    build_mesh(positions, uvs, order)
}

/// Builds the island as the town is built, with the sea already there.
pub fn setup_island(mut commands: Commands, mut library: Library, sea: Res<Sea>, mut tiles: ResMut<Tiles>) {
    for picture in ["sand", "grass", "planks", "timber", "trunk", "thatch"] {
        tiles.0.insert(format!("island_{picture}"));
    }
    let place = Transform::from_translation(gm_to_bevy([MIDDLE.x, MIDDLE.y, 0.0]));
    for (picture, (positions, uvs)) in Drawing::whole().0 {
        let order = (0..positions.len() as u32).collect();
        let mesh = build_mesh(positions, uvs, order);
        commands.spawn((
            Scenery::of(&mesh, place.translation),
            Mesh3d(library.meshes.add(mesh)),
            MeshMaterial3d(library.solid(picture)),
            place,
        ));
    }
    for cabin in CABINS {
        let at = MIDDLE + cabin;
        commands.spawn((
            Mesh3d(library.part("seahouse", [6.6, 6.6, 6.7], [0.0; 3])),
            MeshMaterial3d(library.solid("b_tex_seahouse")),
            // Turned as `world_defs.tsv` turns those in town.
            Transform::from_translation(gm_to_bevy([at.x, at.y, 0.0]))
                .with_rotation(Quat::from_rotation_y(270f32.to_radians())),
        ));
    }
    commands.spawn((
        Mesh3d(library.meshes.add(ring(&SHALLOWS))),
        MeshMaterial3d(library.blended(SHALLOWS_PICTURE)),
        place,
    ));
    if let Some(foam) = sea.surf_materials.first() {
        // Drawn after the shallows, which it lies on.
        let place = place.with_translation(place.translation + Vec3::Y * 0.1);
        commands.spawn((Mesh3d(library.meshes.add(ring(&SURF))), MeshMaterial3d(foam.clone()), place));
    }
}

/// Everybody on holiday comes at once, while the island is still hidden in
/// the haze, and nobody new until the player has been far away.
pub fn welcome_guests(player: Res<PlayerState>, mut here: Local<bool>, mut arrivals: MessageWriter<NewPed>) {
    let distance = player.position().distance(MIDDLE);
    if distance > FAREWELL {
        *here = false;
    }
    if *here || distance > WELCOME {
        return;
    }
    *here = true;
    for (number, (parasol, side)) in SUNBATHERS.into_iter().enumerate() {
        let at = MIDDLE + PARASOLS[parasol].0 + TOWELS[side];
        // Feet towards the sea.
        arrivals.write(NewPed::sunbather(number, at, 0.0));
    }
    for (number, (at, reach)) in STROLLERS.into_iter().enumerate() {
        arrivals.write(NewPed::holidaymaker(number, MIDDLE + at, number as f32 * 77.0 % 360.0, reach));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    use crate::cities::City;
    use crate::modelfmt::{asset, load_model_cache};
    use crate::physics::{direction_vector, vector_direction, Controls};
    use crate::player::{blocked_at, solid_at};
    use crate::vehicles::{parked, HELICOPTER, JETSKI, MOORING};
    use crate::world::{town_collision, INDOORS};

    #[test]
    fn it_lies_far_out_in_the_sea_of_seaside() {
        let world = town_collision();
        let [low, high] = City::Seaside.bounds();
        let edge = Vec2::splat(REACH);
        assert!((MIDDLE - edge).cmpgt(low).all() && (MIDDLE + edge).cmplt(high).all());
        assert!(City::at(low) == City::Seaside && high.x < INDOORS);
        assert!(MOORING.distance(HELIPAD.0) > 8000.0);
        assert!(!world.in_sea(MIDDLE) && !world.in_sea(HELIPAD.0));
        // Water all around, and no way to walk over.
        for step in 0..360 {
            let turn = (step as f32).to_radians();
            let at = |off: f32| MIDDLE + way(turn) * (shore(turn) + off);
            assert!(shore(turn) < REACH - 100.0);
            assert!(!world.in_sea(at(-1.0)), "{step}");
            assert!(world.in_sea(MIDDLE + way(turn) * REACH), "{step}");
            assert!(world.blocked(at(-4.0).x, at(-4.0).y) || world.blocked(at(-7.0).x, at(-7.0).y)
                || Plan::inland(at(-4.0) - MIDDLE) > SHORELINE, "{step}");
        }
        assert!((0..400).all(|step| world.in_sea(Vec2::new(-6400.0 + step as f32 * 17.0, 6600.0))));
    }

    #[test]
    fn a_jet_ski_gets_there_from_town() {
        let world = town_collision();
        let mut ski = parked(&JETSKI, MOORING, 180.0);
        let goal = MIDDLE + Vec2::new(1120.0, 0.0);
        let gas = Controls { throttle: true, ..default() };
        let mut steps = 0;
        while ski.position.distance(goal) > 60.0 {
            ski.motion.heading = vector_direction(goal - ski.position);
            ski.ride(&world, gas);
            assert!(world.in_sea(ski.position), "{}", ski.position);
            steps += 1;
            assert!(steps < 2000, "stuck at {}", ski.position);
        }
        // A real trip: at 30 steps a second more than a quarter of a minute.
        assert!(steps > 450, "{steps}");
    }

    #[test]
    fn the_jet_skis_float_beside_the_dock_within_reach() {
        let world = town_collision();
        let cache = load_model_cache();
        let half = crate::vehicles::half_size(&cache, &JETSKI);
        for (at, facing) in BERTHS {
            let ahead = direction_vector(facing);
            for along in [-half.x, 0.0, half.x] {
                for across in [-half.y, 0.0, half.y] {
                    let point = at + ahead * along + ahead.perp() * across;
                    assert!(world.in_sea(point) && !world.blocked(point.x, point.y), "{point}");
                }
            }
            // From the edge of the dock one can step onto it.
            let ski = parked(&JETSKI, at, facing);
            let aboard = at - ahead * (at.y - MIDDLE.y).abs() + ahead * 20.0;
            assert!(!world.in_sea(aboard) && ski.covers(aboard, crate::vehicles::REACH), "{aboard}");
        }
    }

    /// From the end of the dock on foot to the helicopter and to everybody.
    #[test]
    fn one_walks_from_the_dock_to_the_helicopter() {
        const GRID: f32 = 10.0;
        let world = town_collision();
        let mut reached = HashSet::from([IVec2::new(100, 0)]);
        let mut next = vec![IVec2::new(100, 0)];
        while let Some(cell) = next.pop() {
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let to = cell + way;
                let at = MIDDLE + to.as_vec2() * GRID;
                if !blocked_at(&world, at.x, at.y, 7.0) && !world.in_sea(at) && reached.insert(to) {
                    next.push(to);
                }
            }
        }
        let near = |at: Vec2| reached.iter().any(|cell| (cell.as_vec2() * GRID).distance(at) < 15.0);
        assert!(near(PAD + Vec2::new(0.0, 40.0)));
        for (at, _) in STROLLERS {
            assert!(near(at) && !blocked_at(&world, MIDDLE.x + at.x, MIDDLE.y + at.y, 7.0), "{at}");
        }
        for (parasol, side) in SUNBATHERS {
            let at = PARASOLS[parasol].0 + TOWELS[side];
            assert!(near(at) && Plan::inland(at) > 30.0, "{at}");
        }
        // The rotor has room, and the helicopter can take off and land.
        let pad = HELIPAD.0;
        assert!(!solid_at(&world, pad.x, pad.y, 100.0));
        assert!(PALMS.iter().all(|palm| palm.distance(PAD) > 160.0));
        let mut heli = parked(&HELICOPTER, pad, HELIPAD.1);
        assert_eq!(heli.go_down(&world, true), None, "it stands on land");
        for turn in 0..90 {
            let turn = turn as f32 * TAU / 90.0;
            assert!(PAD.distance(way(turn) * shore(turn) * GRASS) > PAD_SIZE * 0.5);
        }
    }

    #[test]
    fn the_maps_show_the_island_where_it_is() {
        let picture = image::open(asset(&format!("textures/{MAP_PICTURE}.png"))).unwrap().to_rgba8();
        let [low, high] = ON_THE_MAP;
        let size = Vec2::new(picture.width() as f32, picture.height() as f32);
        assert!((size * 9.0 - (high - low)).abs().max_element() < 9.0);
        for step in 0..180 {
            let turn = (step as f32 * 2.0).to_radians();
            let seen = |off: f32| {
                let at = (way(turn) * (shore(turn) + off) - low) / (high - low) * size;
                picture.get_pixel(at.x as u32, at.y as u32).0[3] > 127
            };
            assert!(seen(-15.0), "{step}");
            assert!(!seen(15.0) || turn.sin().abs() < 0.08, "{step}");
        }
    }

    #[test]
    fn its_pictures_are_there() {
        for picture in Drawing::whole().0.keys().chain([&SHALLOWS_PICTURE]) {
            assert!(asset(&format!("textures/{picture}.png")).is_file(), "{picture}");
        }
        assert!(is_warm(HELIPAD.0) && !is_warm(MOORING));
        assert!(distance_to_shore(MIDDLE) > 500.0 && distance_to_shore(MIDDLE + way(1.0) * shore(1.0)) < 1.0);
    }

    #[test]
    fn everybody_is_there_once_until_the_player_was_far_away() {
        let mut app = App::new();
        app.insert_resource(PlayerState::default())
            .add_message::<NewPed>()
            .add_systems(Update, welcome_guests);
        let mut come = |at: Vec2| {
            app.world_mut().resource_mut::<Messages<NewPed>>().clear();
            app.world_mut().resource_mut::<PlayerState>().place(at, 0.0);
            app.update();
            app.world().resource::<Messages<NewPed>>().len()
        };
        let everybody = SUNBATHERS.len() + STROLLERS.len();
        assert_eq!(come(MOORING), 0);
        assert_eq!(come(MIDDLE + Vec2::X * 4000.0), everybody);
        assert_eq!(come(MIDDLE), 0);
        assert_eq!(come(MIDDLE + Vec2::X * 6000.0), 0);
        assert_eq!(come(MIDDLE), 0, "still the same people");
        assert_eq!(come(MOORING), 0);
        assert_eq!(come(MIDDLE), everybody);
    }
}
