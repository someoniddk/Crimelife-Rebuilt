//! Sheepway 3D, the arcade machine of Torina City's cinema: Crimelife 2's room
//! 369 (the title) and rooms 368, 370, 371 and 372 (the levels).
//!
//! The sheep (`Sheep`) is steered over roads where cars, taxis and trucks go
//! up and down (`object4`, `object13`, `object14`) into four pens
//! (`object15`). Each pen is worth 100 points; a vehicle costs one of the
//! three lives and leaves blood that the sheep's hooves carry along for a
//! while. Now and then a heart (`object28`) lies on the first level, worth a
//! life. `object23` goes on to the next level once the pens are full, and
//! shows the table of high scores after the last life or the last level. The
//! original went on into the bowling alley after its fourth level; here the
//! game ends there.
//!
//! `tools/crimelife2/make_sheepway.py` takes the levels, the shapes, the
//! pictures and the sounds out of Crimelife 2. The game is played far away
//! from everything else, while the player stands at the machine.

use std::collections::HashMap;

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx, Track};
use crate::buildings::HALLS;
use crate::crime::Crime;
use crate::dialog::{close, Choice, Dialogs, Menu, MenuKind, Question, Row};
use crate::hud::Notices;
use crate::interiors::{corner, Place, TORINA_ROOMS};
use crate::library::Library;
use crate::modelfmt::{asset, gm_to_bevy};
use crate::pad::Pad;
use crate::paint::Paint;
use crate::player::{FollowCamera, Player, PlayerState};
use crate::progress::{data_file, replace_file, Progress};
use crate::settings::Settings;
use crate::steps::{Presses, Stepped};
use crate::torina::Drawing;

/// `arcadegame1`, in the cinema.
const MACHINE: Vec2 = Vec2::new(219.0, 663.0);
/// How close one has to be to play.
const NEAR: f32 = 45.0;
const LEVELS: usize = 4;
/// `action_set_life(3)` in room 369.
const LIVES: i32 = 3;
const PEN_POINTS: u32 = 100;
/// `sprite0dd`, a disc 24 pixels across, drawn twice as large for the sheep.
const SHEEP_RADIUS: f32 = 24.0;
/// `stpdsheep`, the sheep in its pen, keeps it as it is; it is solid.
const PENNED_RADIUS: f32 = 12.0;
/// `object18`: the disc four times as large.
const BLOOD_RADIUS: f32 = 48.0;
/// `sprite15`, 64 pixels square.
const PEN_HALF: f32 = 32.0;
/// What `sprite24` covers, around its middle.
const HEART_LOW: Vec2 = Vec2::new(-15.0, -14.0);
const HEART_HIGH: Vec2 = Vec2::new(15.0, 15.0);
/// `object19`'s mask, `sprite4`: 26 pixels square.
const HOOF_HALF: f32 = 13.0;
/// The markers of the roads are 32 pixels square.
const MARKER_HALF: f32 = 16.0;
/// `action_set_friction(0.2)`; up adds 0.6, down sets -4, left and right
/// turn by 8, and 7 is as fast as it goes.
const FRICTION: f32 = 0.2;
const PUSH: f32 = 0.6;
const BACKWARDS: f32 = -4.0;
const TURN: f32 = 8.0;
const TOP_SPEED: f32 = 7.0;
/// In its end step, a sheep inside a wall slows down by 2 and is pushed away
/// from it by 3.
const BUMP: f32 = 2.0;
const NUDGE: f32 = 3.0;
/// Steps with bloody hooves after the sheep walks through blood.
const BLOOD_STEPS: i32 = 50;
/// The legs swing from 0 to 4 apart.
const LEGS: i32 = 4;
/// `camera`: it follows a spot 450 behind the sheep, by a third of the way in
/// every step, 520 up, and looks at the sheep 150 up, 45 degrees high.
const CAMERA_BEHIND: f32 = 450.0;
const CAMERA_HEIGHT: f32 = 520.0;
const LOOK_HEIGHT: f32 = 150.0;
const VIEW: f32 = 45.0;
/// `object27` lays a heart within 256 of itself, after 100 to 400 steps.
const HEART_SPREAD: f32 = 256.0;
const HEART_TURN: f32 = 8.0;
/// Four paints of each vehicle: `tex = random(4)`.
const PAINTS: usize = 4;
/// The title waits this long for a key, and so does the table of high scores,
/// so that the key that came before does not count.
const WAIT_STEPS: u32 = 15;
/// Names in the table are no longer than this.
const LONGEST_NAME: usize = 20;
const TOP_TEN: usize = 10;
const NOBODY: &str = "<nobody>";
/// The room colour of the levels, `c_silver`, all around them.
const SKY: Color = Color::srgb(192.0 / 255.0, 192.0 / 255.0, 192.0 / 255.0);
/// Room 369 is 420 by 280, shown as high as the screen.
const TITLE_SIZE: Vec2 = Vec2::new(420.0, 280.0);
const SCREEN_HEIGHT: f32 = 480.0;
/// `action_highscore_show`: the new entry in `57343`, the others in `8404992`.
const NEW_COLOUR: Color = Color::srgb(1.0, 223.0 / 255.0, 0.0);
const OLD_COLOUR: Color = Color::srgb(0.0, 64.0 / 255.0, 128.0 / 255.0);
/// `action_draw_score` in `c_yellow`.
const SCORE_COLOUR: Color = Color::srgb(1.0, 1.0, 0.0);
/// As many lives as there is room for across the screen.
const SHOWN_LIVES: usize = 15;
/// Above the town's HUD, below dialogs and menus.
const SCREEN_ORDER: i32 = 9;

fn cinema() -> usize {
    TORINA_ROOMS + HALLS.iter().position(|name| *name == "cinema").unwrap_or(0)
}

/// Where the levels are put: the room after the bowling lane's.
fn origin() -> Vec2 {
    corner(TORINA_ROOMS + HALLS.len() + 1)
}

/// `lengthdir_x` and `lengthdir_y`.
fn lengthdir(length: f32, direction: f32) -> Vec2 {
    let (sin, cos) = direction.to_radians().sin_cos();
    Vec2::new(length * cos, -length * sin)
}

/// A rectangle of a level.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    low: Vec2,
    high: Vec2,
}

impl Area {
    fn around(at: Vec2, half: Vec2) -> Self {
        Self { low: at - half, high: at + half }
    }

    fn touches(&self, centre: Vec2, radius: f32) -> bool {
        centre.clamp(self.low, self.high).distance_squared(centre) < radius * radius
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.low.x < other.high.x
            && other.low.x < self.high.x
            && self.low.y < other.high.y
            && other.low.y < self.high.y
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Car,
    Taxi,
    Truck,
}

impl Kind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "car" => Self::Car,
            "taxi" => Self::Taxi,
            "truck" => Self::Truck,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Car => "car",
            Self::Taxi => "taxi",
            Self::Truck => "truck",
        }
    }

    fn speed(self) -> f32 {
        match self {
            Self::Car => 13.0,
            Self::Taxi => 9.0,
            Self::Truck => 8.0,
        }
    }

    /// Half of what their mask covers: 48 by 22 pixels of `sprite1dd`, turned
    /// upright and made 8 times as large; the truck's is 11 times as long and
    /// 10 times as wide.
    fn half(self) -> Vec2 {
        match self {
            Self::Car | Self::Taxi => Vec2::new(11.0 * 8.0, 24.0 * 8.0),
            Self::Truck => Vec2::new(11.0 * 10.0, 24.0 * 11.0),
        }
    }

    /// Where `object7`, at the top, puts them again; the truck never meets it.
    fn from_top(self) -> Option<f32> {
        match self {
            Self::Car | Self::Taxi => Some(1890.0),
            Self::Truck => None,
        }
    }

    /// Where `object8`, at the bottom, puts them again.
    fn from_bottom(self) -> f32 {
        match self {
            Self::Taxi => -1890.0,
            Self::Car | Self::Truck => -1870.0,
        }
    }
}

/// `object5` sends a vehicle up and `object6` down; `object7` and `object8`
/// put it back at the other end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Up,
    Down,
    Top,
    Bottom,
}

/// What `level1.tsv` to `level4.tsv` say.
#[derive(Clone, Debug, Default)]
pub struct Level {
    solids: Vec<Area>,
    sheep: Vec2,
    pens: Vec<Vec2>,
    vehicles: Vec<(Kind, Vec2)>,
    markers: Vec<(Marker, Vec2)>,
    /// Where `object27` stands, which lays hearts.
    hearts: Option<Vec2>,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        let mut level = Self::default();
        let mut sheep = None;
        for line in text.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |index: usize| fields.get(index).and_then(|field| field.parse::<f32>().ok());
            let spot = |index: usize| Some(Vec2::new(number(index)?, number(index + 1)?));
            match fields[0] {
                "solid" => level.solids.push(Area { low: spot(1)?, high: spot(3)? }),
                "sheep" => sheep = spot(1),
                "pen" => level.pens.push(spot(1)?),
                "vehicle" => level.vehicles.push((Kind::named(fields.get(1)?)?, spot(2)?)),
                "marker" => {
                    let marker = match *fields.get(1)? {
                        "up" => Marker::Up,
                        "down" => Marker::Down,
                        "top" => Marker::Top,
                        "bottom" => Marker::Bottom,
                        _ => return None,
                    };
                    level.markers.push((marker, spot(2)?));
                }
                "hearts" => level.hearts = spot(1),
                _ => {}
            }
        }
        level.sheep = sheep?;
        (!level.pens.is_empty()).then_some(level)
    }

    fn marked(&self, area: &Area, wanted: Marker) -> bool {
        self.markers.iter().any(|(marker, at)| {
            *marker == wanted && area.overlaps(&Area::around(*at, Vec2::splat(MARKER_HALF)))
        })
    }

    /// The solid walls and blocks, without the sheep that are penned already.
    fn walled(&self, centre: Vec2, radius: f32) -> bool {
        self.solids.iter().any(|solid| solid.touches(centre, radius))
    }
}

fn levels() -> Option<Vec<Level>> {
    (1..=LEVELS)
        .map(|number| {
            let path = asset(&format!("torina/sheepway/level{number}.tsv"));
            Level::parse(&std::fs::read_to_string(path).ok()?)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
struct Vehicle {
    kind: Kind,
    at: Vec2,
    /// Up, down, or standing where no marker set it going.
    up: Option<bool>,
    paint: usize,
}

impl Vehicle {
    /// Its create event: a paint, and the way of the marker it stands on.
    fn new(kind: Kind, at: Vec2, level: &Level, rng: &mut impl Rng) -> Self {
        let area = Area::around(at, kind.half());
        let mut up = None;
        if level.marked(&area, Marker::Down) {
            up = Some(false);
        }
        if level.marked(&area, Marker::Up) {
            up = Some(true);
        }
        Self { kind, at, up, paint: rng.gen_range(0..PAINTS) }
    }

    fn area(&self) -> Area {
        Area::around(self.at, self.kind.half())
    }

    /// Which way it faces, as `direction`.
    fn direction(&self) -> f32 {
        if self.up == Some(false) { 270.0 } else { 90.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Sheep {
    at: Vec2,
    direction: f32,
    /// Backwards below 0.
    speed: f32,
    /// How far apart the legs are, and whether they close again.
    zup: i32,
    chng: bool,
    /// Steps of bloody hooves left.
    crblood: i32,
}

impl Sheep {
    fn new(at: Vec2) -> Self {
        Self { at, direction: 0.0, speed: 0.0, zup: 0, chng: false, crblood: 0 }
    }
}

/// The arrow keys of the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steer {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// What a step brought, for the sounds and the rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    /// Run over; its blood lands.
    Hit,
    Penned,
    /// An extra life from a heart.
    Life,
    /// The pens are full.
    Cleared,
    /// No lives are left.
    Over,
}

/// Where things were before the last step, to show them between two steps.
#[derive(Clone, Debug, Default)]
struct Seen {
    sheep: Vec2,
    direction: f32,
    camera: Vec2,
    vehicles: Vec<Vec2>,
}

/// A level being played.
#[derive(Clone, Debug)]
pub struct Game {
    pub level: usize,
    layout: Level,
    sheep: Sheep,
    vehicles: Vec<Vehicle>,
    /// Each pen, and whether a sheep is in it.
    pens: Vec<(Vec2, bool)>,
    bloods: Vec<Vec2>,
    hoofs: Vec<(Vec2, f32)>,
    /// The heart, and how far it has turned.
    heart: Option<(Vec2, f32)>,
    /// Steps until `object27` looks for a heart again, where there is one.
    heart_wait: Option<f32>,
    camera: Vec2,
    pub lives: i32,
    pub score: u32,
    was: Seen,
}

fn heart_wait(rng: &mut impl Rng) -> f32 {
    100.0 + rng.gen_range(0.0..300.0)
}

impl Game {
    pub fn new(levels: &[Level], level: usize, lives: i32, score: u32, rng: &mut impl Rng) -> Self {
        let layout = levels[level].clone();
        let vehicles = layout
            .vehicles
            .iter()
            .map(|(kind, at)| Vehicle::new(*kind, *at, &layout, rng))
            .collect();
        let mut game = Self {
            level,
            sheep: Sheep::new(layout.sheep),
            vehicles,
            pens: layout.pens.iter().map(|at| (*at, false)).collect(),
            bloods: Vec::new(),
            hoofs: Vec::new(),
            heart: None,
            heart_wait: layout.hearts.map(|_| heart_wait(rng)),
            // Where `camera` stands in every level.
            camera: Vec2::new(160.0, 864.0),
            lives,
            score,
            was: Seen::default(),
            layout,
        };
        game.was = game.seen();
        game
    }

    fn seen(&self) -> Seen {
        Seen {
            sheep: self.sheep.at,
            direction: self.sheep.direction,
            camera: self.camera,
            vehicles: self.vehicles.iter().map(|vehicle| vehicle.at).collect(),
        }
    }

    fn solid(&self, centre: Vec2) -> bool {
        self.layout.walled(centre, SHEEP_RADIUS)
            || self.pens.iter().any(|(at, penned)| {
                *penned && at.distance_squared(centre) < (SHEEP_RADIUS + PENNED_RADIUS).powi(2)
            })
    }

    pub fn pens_left(&self) -> usize {
        self.pens.iter().filter(|(_, penned)| !penned).count()
    }

    /// One step of the room, in the order Game Maker has them: begin step,
    /// keys, step, motion, collisions, end step.
    pub fn step(&mut self, steer: Steer, rng: &mut impl Rng) -> Vec<Happened> {
        self.was = self.seen();
        let mut happened = Vec::new();
        let sheep = &mut self.sheep;

        // Begin step: bloody hooves leave prints where there are none yet.
        if sheep.crblood > 0 {
            let printed = self.hoofs.iter().any(|(at, _)| {
                Area::around(*at, Vec2::splat(HOOF_HALF)).touches(sheep.at, SHEEP_RADIUS)
            });
            if !printed {
                self.hoofs.push((sheep.at, sheep.direction));
            }
            sheep.crblood -= 1;
        }

        // The keys, in the order of their codes: left, up, right, down.
        if steer.left {
            sheep.direction += TURN;
        }
        if steer.up {
            // `motion_add` would turn a sheep that goes backwards around at
            // once; here it slows down first, as one would expect.
            sheep.speed += PUSH;
            sheep.zup += if sheep.chng { -1 } else { 1 };
        }
        if steer.right {
            sheep.direction -= TURN;
        }
        if steer.down {
            sheep.speed = BACKWARDS;
        }
        sheep.direction = sheep.direction.rem_euclid(360.0);

        // Step.
        if sheep.speed > TOP_SPEED {
            sheep.speed = TOP_SPEED;
        }
        if sheep.zup < 0 {
            (sheep.zup, sheep.chng) = (0, false);
        }
        if sheep.zup > LEGS {
            (sheep.zup, sheep.chng) = (LEGS, true);
        }
        if let (Some(wait), Some(home)) = (&mut self.heart_wait, self.layout.hearts) {
            *wait -= 1.0;
            if *wait < 0.0 {
                if self.heart.is_none() {
                    let mut spread = || rng.gen_range(-HEART_SPREAD..HEART_SPREAD);
                    self.heart = Some((home + Vec2::new(spread(), spread()), 0.0));
                }
                *wait = heart_wait(rng);
            }
        }
        if let Some((_, turn)) = &mut self.heart {
            *turn += HEART_TURN;
        }
        let behind = if sheep.speed >= 0.0 { -CAMERA_BEHIND } else { CAMERA_BEHIND };
        let target = sheep.at + lengthdir(behind, sheep.direction);

        // Motion.
        sheep.speed = if sheep.speed > 0.0 {
            (sheep.speed - FRICTION).max(0.0)
        } else {
            (sheep.speed + FRICTION).min(0.0)
        };
        sheep.at += lengthdir(sheep.speed, sheep.direction);
        for vehicle in &mut self.vehicles {
            if let Some(up) = vehicle.up {
                vehicle.at.y += if up { -vehicle.kind.speed() } else { vehicle.kind.speed() };
            }
        }
        self.camera += (target - self.camera) / 3.0;

        // Collisions of the sheep: a vehicle ends it, so nothing else counts.
        let start = self.layout.sheep;
        let at = self.sheep.at;
        if self.vehicles.iter().any(|vehicle| vehicle.area().touches(at, SHEEP_RADIUS)) {
            happened.push(Happened::Hit);
            self.bloods.push(at);
            self.sheep = Sheep::new(start);
            self.lives -= 1;
        } else {
            if self.bloods.iter().any(|blood| blood.distance_squared(at) < (SHEEP_RADIUS + BLOOD_RADIUS).powi(2)) {
                self.sheep.crblood = BLOOD_STEPS;
            }
            let pen = self.pens.iter().position(|(spot, penned)| {
                !penned && Area::around(*spot, Vec2::splat(PEN_HALF)).touches(at, SHEEP_RADIUS)
            });
            if let Some(pen) = pen {
                self.pens[pen].1 = true;
                self.sheep = Sheep::new(start);
                self.score += PEN_POINTS;
                happened.push(Happened::Penned);
            }
        }
        if let Some((spot, _)) = self.heart {
            let heart = Area { low: spot + HEART_LOW, high: spot + HEART_HIGH };
            if heart.touches(self.sheep.at, SHEEP_RADIUS) {
                self.heart = None;
                self.lives += 1;
                happened.push(Happened::Life);
            }
        }
        let layout = &self.layout;
        for vehicle in &mut self.vehicles {
            let area = vehicle.area();
            let kind = vehicle.kind;
            let jump = if layout.marked(&area, Marker::Bottom) {
                Some(kind.from_bottom())
            } else if layout.marked(&area, Marker::Top) {
                kind.from_top()
            } else {
                None
            };
            if let Some(jump) = jump {
                *vehicle = Vehicle::new(kind, vehicle.at + Vec2::new(0.0, jump), layout, rng);
            }
        }

        // End step: out of the walls.
        if self.solid(self.sheep.at) {
            if self.sheep.speed < 0.0 {
                self.sheep.speed += BUMP;
            }
            if self.sheep.speed > 0.0 {
                self.sheep.speed -= BUMP;
            }
        }
        for way in [Vec2::NEG_Y, Vec2::Y, Vec2::NEG_X, Vec2::X] {
            if self.solid(self.sheep.at + way * NUDGE) {
                self.sheep.at -= way * NUDGE;
            }
        }

        if self.lives <= 0 {
            happened.push(Happened::Over);
        } else if self.pens_left() == 0 {
            happened.push(Happened::Cleared);
        }
        happened
    }
}

/// The table of high scores, best first, always ten rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Scores(Vec<(String, u32)>);

impl Default for Scores {
    fn default() -> Self {
        Self(vec![(NOBODY.into(), 0); TOP_TEN])
    }
}

impl Scores {
    pub fn parse(text: &str) -> Self {
        let mut rows: Vec<(String, u32)> = text
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let (score, name) = line.split_once('\t')?;
                Some((clean_name(name)?, score.trim().parse().ok()?))
            })
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1));
        rows.truncate(TOP_TEN);
        rows.resize(TOP_TEN, (NOBODY.into(), 0));
        Self(rows)
    }

    pub fn write(&self) -> String {
        let mut text = String::from("# Sheepway 3D, the arcade machine of Torina City's cinema\n");
        for (name, score) in &self.0 {
            text += &format!("{score}\t{name}\n");
        }
        text
    }

    /// Where a score would go: only a better one than the last row's.
    pub fn place_for(&self, score: u32) -> Option<usize> {
        self.0.iter().position(|row| score > row.1)
    }

    pub fn insert(&mut self, name: &str, score: u32) -> Option<usize> {
        let place = self.place_for(score)?;
        let name = clean_name(name).unwrap_or_else(|| NOBODY.into());
        self.0.insert(place, (name, score));
        self.0.truncate(TOP_TEN);
        Some(place)
    }

    fn load() -> Self {
        let text = data_file("sheepway.txt").and_then(|path| std::fs::read_to_string(path).ok());
        text.map(|text| Self::parse(&text)).unwrap_or_default()
    }

    fn save(&self) {
        let Some(path) = data_file("sheepway.txt") else { return };
        if let Err(error) = replace_file(&path, &self.write()) {
            warn!("cannot save the high scores to {}: {error}", path.display());
        }
    }
}

/// A name as the table keeps it: one line, without tabs, not too long.
fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(LONGEST_NAME)
        .collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

#[derive(Default)]
enum Stage {
    #[default]
    Off,
    Title { steps: u32 },
    Playing(Game),
    /// A name is being typed for the table.
    Naming(Game),
    Table { game: Option<Game>, new: Option<usize>, steps: u32 },
}

/// What is shown of the game.
#[derive(Default)]
struct Looks {
    /// The level that is drawn, and what holds all that belongs to it.
    level: Option<(usize, Entity)>,
    bloods: usize,
    hoofs: usize,
    screen: Option<Entity>,
    /// Everything was put back as it was before the game.
    restored: bool,
}

#[derive(Resource, Default)]
pub struct Arcade {
    stage: Stage,
    levels: Vec<Level>,
    shapes: HashMap<String, Drawing>,
    pieces: HashMap<String, Vec<(Mesh3d, MeshMaterial3d<Paint>)>>,
    looks: Looks,
    scores: Option<Scores>,
    /// Where the player stood, to stand there again afterwards.
    stood: (Vec2, f32),
    /// Keys since the last step: any at all, and F or the controller's "no".
    any: bool,
    quit: bool,
    music: Track,
    fog: Option<FogFalloff>,
}

/// Every shape of `assets/torina/sheepway/` that moves.
fn shape_names() -> Vec<String> {
    let mut names: Vec<String> = (0..=LEGS).map(|zup| format!("sheep_{zup}")).collect();
    for kind in [Kind::Car, Kind::Taxi, Kind::Truck] {
        names.extend((0..PAINTS).map(|paint| format!("{}_{paint}", kind.name())));
    }
    names.extend(["penned", "pen", "heart", "blood", "hoof"].map(String::from));
    names.extend((1..=LEVELS).map(|number| format!("level{number}")));
    names
}

fn shapes() -> Option<HashMap<String, Drawing>> {
    shape_names()
        .into_iter()
        .map(|name| {
            let data = std::fs::read(asset(&format!("torina/sheepway/{name}.bin"))).ok()?;
            Some((name, Drawing::parse(&data)?))
        })
        .collect()
}

impl Arcade {
    /// From the question until the machine is left again.
    pub fn open(&self) -> bool {
        !matches!(self.stage, Stage::Off)
    }

    pub(crate) fn game(&self) -> Option<&Game> {
        match &self.stage {
            Stage::Playing(game) | Stage::Naming(game) => Some(game),
            Stage::Table { game, .. } => game.as_ref(),
            _ => None,
        }
    }

    fn scores(&mut self) -> &mut Scores {
        self.scores.get_or_insert_with(Scores::load)
    }

    /// Whatever it needs; false if something is missing.
    fn ready(&mut self) -> bool {
        if self.levels.is_empty() {
            self.levels = levels().unwrap_or_default();
        }
        if self.shapes.is_empty() {
            self.shapes = shapes().unwrap_or_default();
        }
        !self.levels.is_empty() && !self.shapes.is_empty()
    }

    /// After the last life or level: a name for the table if the score is
    /// good enough, then the table.
    fn finish(&mut self, game: Game, dialogs: &mut Dialogs, hero: &str) {
        if self.scores().place_for(game.score).is_some() {
            dialogs.entry = hero.to_string();
            let row = Row { picture: None, title: format!("{hero}_"), detail: format!("SCORE: {}", game.score) };
            dialogs.open(Menu { kind: MenuKind::Name, title: "TOP TEN! TYPE YOUR NAME".into(), rows: vec![row], cursor: 0 });
            self.stage = Stage::Naming(game);
        } else {
            self.stage = Stage::Table { game: Some(game), new: None, steps: 0 };
        }
    }
}

/// The steering of the keyboard and the controller.
fn steer(keys: &ButtonInput<KeyCode>, pad: &Pad) -> Steer {
    let held = |choices: [KeyCode; 2]| keys.any_pressed(choices);
    let stick = pad.steer();
    Steer {
        up: held([KeyCode::ArrowUp, KeyCode::KeyW]) || stick.y > 0.5,
        down: held([KeyCode::ArrowDown, KeyCode::KeyS]) || stick.y < -0.5,
        left: held([KeyCode::ArrowLeft, KeyCode::KeyA]) || stick.x < -0.5,
        right: held([KeyCode::ArrowRight, KeyCode::KeyD]) || stick.x > 0.5,
    }
}

/// Keys for the title and the table, between two steps. Those that close a
/// dialog are the dialog's.
pub fn collect_keys(keys: Res<ButtonInput<KeyCode>>, dialogs: Res<Dialogs>, mut arcade: ResMut<Arcade>) {
    if !arcade.open() || dialogs.busy() {
        return;
    }
    arcade.quit |= keys.just_pressed(KeyCode::KeyF);
    arcade.any |= keys
        .get_just_pressed()
        .any(|key| !matches!(key, KeyCode::KeyF | KeyCode::Escape));
}

/// The machine, the question, and one step of the game. Runs with the other
/// rooms of Torina City.
#[allow(clippy::too_many_arguments)]
pub fn play(
    mut arcade: ResMut<Arcade>,
    (place, crime, progress): (Res<Place>, Res<Crime>, Res<Progress>),
    (audio, settings): (Res<GameAudio>, Res<Settings>),
    (keys, pad): (Res<ButtonInput<KeyCode>>, Res<Pad>),
    (mut dialogs, mut notices, mut presses): (ResMut<Dialogs>, ResMut<Notices>, ResMut<Presses>),
    mut player: ResMut<PlayerState>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let arcade = &mut *arcade;
    let here = place.inside() == Some(cinema());
    let mut show_player = |player: &mut PlayerState, shown: bool| {
        if let Ok((mut stepped, mut visibility)) = body.single_mut() {
            stepped.jump(player.root());
            *visibility = if shown { Visibility::Inherited } else { Visibility::Hidden };
        }
    };
    if arcade.open() && (!here || !crime.alive()) {
        // Somebody left by other means, or died.
        if let Stage::Naming(_) = arcade.stage {
            close(&mut dialogs);
        }
        arcade.stage = Stage::Off;
        if let Ok((_, mut visibility)) = body.single_mut() {
            *visibility = Visibility::Inherited;
        }
        return;
    }
    if dialogs.answer(Question::PlayArcade) == Some(true) && here {
        if arcade.ready() {
            arcade.stood = (player.position(), player.dir);
            arcade.stage = Stage::Title { steps: 0 };
            arcade.looks.restored = false;
            // `action_message`, before room 369.
            dialogs.say(if settings.pad.is_some() { "LEFT STICK: MOVE PLAYER" } else { "ARROW KEYS: MOVE PLAYER" });
        } else {
            error!("cannot load Sheepway 3D: run tools/crimelife2/make_sheepway.py");
            dialogs.say("The arcade machine is out of order.");
        }
    }
    if !arcade.open() {
        if here && player.position().distance(corner(cinema()) + MACHINE) < NEAR {
            notices.offer = "{enter}  ARCADE MACHINE".into();
            if std::mem::take(&mut presses.enter) {
                if crime.rampage() {
                    notices.answer("YOU HAVE NO TIME FOR THAT".into());
                    return;
                }
                // `arcadegame1`'s collision event.
                dialogs.ask(Question::PlayArcade, "PLAY MINIGAME?");
            }
        }
        return;
    }

    // Nobody walks or shoots meanwhile; the player waits at the machine.
    *presses = Presses::default();
    let (stood, facing) = arcade.stood;
    player.hold(stood, facing);
    show_player(&mut player, false);
    let any = std::mem::take(&mut arcade.any);
    let quit = std::mem::take(&mut arcade.quit);
    let mut rng = rand::thread_rng();
    let hero = progress.hero.name();
    let mut leave = false;
    match std::mem::take(&mut arcade.stage) {
        Stage::Off => {}
        Stage::Title { steps } => {
            let waited = steps >= WAIT_STEPS;
            if waited && quit {
                leave = true;
            } else if waited && any {
                // `object22`: any key starts the first level.
                arcade.stage = Stage::Playing(Game::new(&arcade.levels, 0, LIVES, 0, &mut rng));
            } else {
                arcade.stage = Stage::Title { steps: steps + 1 };
            }
        }
        Stage::Playing(mut game) => {
            let happened = if quit { vec![Happened::Over] } else { game.step(steer(&keys, &pad), &mut rng) };
            for event in &happened {
                match event {
                    Happened::Hit => {
                        audio.play(Sfx::SheepHit);
                        audio.play(Sfx::SheepBlood);
                    }
                    Happened::Penned => audio.play(Sfx::SheepPen),
                    Happened::Life => audio.play(Sfx::SheepLife),
                    _ => {}
                }
            }
            if happened.contains(&Happened::Over) {
                arcade.finish(game, &mut dialogs, hero);
            } else if happened.contains(&Happened::Cleared) {
                if game.level + 1 < arcade.levels.len() {
                    audio.play(Sfx::SheepLife);
                    let next = Game::new(&arcade.levels, game.level + 1, game.lives, game.score, &mut rng);
                    arcade.stage = Stage::Playing(next);
                } else {
                    // The original went on into the bowling alley here.
                    audio.play(Sfx::SheepOver);
                    arcade.finish(game, &mut dialogs, hero);
                }
            } else {
                arcade.stage = Stage::Playing(game);
            }
        }
        Stage::Naming(game) => arcade.stage = Stage::Naming(game),
        Stage::Table { game, new, steps } => {
            if steps >= WAIT_STEPS && (any || quit) {
                leave = true;
            } else {
                arcade.stage = Stage::Table { game, new, steps: steps + 1 };
            }
        }
    }
    if leave {
        // Back in the cinema, at the machine.
        arcade.stage = Stage::Off;
        player.place(stood, facing);
        show_player(&mut player, true);
    }
}

/// The name typed for the table.
pub fn use_menus(mut arcade: ResMut<Arcade>, mut dialogs: ResMut<Dialogs>, progress: Res<Progress>) {
    while let Some(choice) = dialogs.choice(MenuKind::Name) {
        if !matches!(choice, Choice::Picked(_) | Choice::Closed) {
            continue;
        }
        close(&mut dialogs);
        let typed = std::mem::take(&mut dialogs.entry);
        if !matches!(arcade.stage, Stage::Naming(_)) {
            continue;
        }
        let Stage::Naming(game) = std::mem::take(&mut arcade.stage) else { continue };
        let name = clean_name(&typed).unwrap_or_else(|| progress.hero.name().to_string());
        let scores = arcade.scores();
        let new = scores.insert(&name, game.score);
        scores.save();
        info!("Sheepway 3D: {} points for {name}", game.score);
        arcade.stage = Stage::Table { game: Some(game), new, steps: 0 };
    }
}

/// The music of the levels, `Inner Stampede`, and of the table after them.
pub fn play_music(audio: Res<GameAudio>, mut arcade: ResMut<Arcade>) {
    let wanted = arcade.game().is_some();
    if wanted {
        if arcade.music.is_off() {
            arcade.music = Track::load(asset("audio/sheepway/music.ogg"), 0.0);
        }
        audio.music(arcade.music.clip(), 1.0);
    } else if !arcade.music.is_off() {
        audio.music(None, 0.0);
        arcade.music = Track::Off;
    }
}

/// What a shape of the game stands for.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Sheep(i32),
    Vehicle(usize, usize),
    Pen(usize),
    Penned(usize),
    Blood(usize),
    Hoof(usize),
    Heart,
}

/// A part of what the arcade shows on the screen.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Title,
    Logo,
    Press,
    Hud,
    Life(usize),
    Score,
    Hint,
    Table,
    Name(usize),
    Points(usize),
    TableHint,
}

fn spawn_shape(commands: &mut Commands, pieces: &[(Mesh3d, MeshMaterial3d<Paint>)], parent: Entity, shown: Shown) {
    let entity = commands.spawn((shown, Transform::IDENTITY, Visibility::Hidden, ChildOf(parent))).id();
    for (mesh, material) in pieces {
        commands.spawn((mesh.clone(), material.clone(), Transform::IDENTITY, ChildOf(entity)));
    }
}

/// A spot of the level, in the frame of the level's root.
fn spot(at: Vec2, z: f32) -> Vec3 {
    gm_to_bevy([at.x, at.y, z])
}

fn turned(direction: f32) -> Quat {
    Quat::from_rotation_y(direction.to_radians())
}

/// Between two angles the short way, `part` of the way.
fn between_angles(from: f32, to: f32, part: f32) -> f32 {
    let turn = (to - from + 540.0).rem_euclid(360.0) - 180.0;
    from + turn * part
}

/// The levels, the camera and the screens. Runs after the sky and the cinema
/// have set the camera's fog.
#[allow(clippy::too_many_arguments)]
pub fn show_arcade(
    mut commands: Commands,
    mut library: Library,
    (assets, settings, fixed): (Res<AssetServer>, Res<Settings>, Res<Time<Fixed>>),
    mut arcade: ResMut<Arcade>,
    mut camera: Query<(&mut Transform, &mut DistanceFog, &mut Projection, &mut Camera), With<FollowCamera>>,
    mut shown: Query<(&Shown, &mut Transform, &mut Visibility), Without<FollowCamera>>,
    mut screen: Query<
        (&Screen, &mut Node, &mut Visibility, Option<&mut Text>, Option<&mut ImageNode>, Option<&mut TextColor>),
        Without<Shown>,
    >,
) {
    let arcade = &mut *arcade;
    let Ok((mut eye, mut fog, mut projection, mut lens)) = camera.single_mut() else { return };
    let level = arcade.game().map(|game| game.level);

    // The level that is drawn, if it is not the one played.
    if arcade.looks.level.map(|(drawn, _)| drawn) != level {
        if let Some((_, root)) = arcade.looks.level.take() {
            commands.entity(root).despawn();
        }
        let made = arcade.game().map(|game| {
            (game.vehicles.iter().map(|vehicle| vehicle.kind).collect::<Vec<_>>(), game.pens.len())
        });
        if let (Some(level), Some((kinds, pens))) = (level, made) {
            let root = commands
                .spawn((Transform::from_translation(spot(origin(), 0.0)), Visibility::Inherited))
                .id();
            if let Some(drawing) = arcade.shapes.get(&format!("level{}", level + 1)) {
                drawing.spawn_under(&mut commands, &mut library, root);
            }
            let names = shape_names();
            for name in &names {
                if !name.starts_with("level") && !arcade.pieces.contains_key(name) {
                    if let Some(drawing) = arcade.shapes.get(name) {
                        arcade.pieces.insert(name.clone(), drawing.pieces(&mut library));
                    }
                }
            }
            let pieces = &arcade.pieces;
            let mut add = |name: &str, shown: Shown| {
                if let Some(pieces) = pieces.get(name) {
                    spawn_shape(&mut commands, pieces, root, shown);
                }
            };
            for zup in 0..=LEGS {
                add(&format!("sheep_{zup}"), Shown::Sheep(zup));
            }
            for (number, kind) in kinds.iter().enumerate() {
                for paint in 0..PAINTS {
                    add(&format!("{}_{paint}", kind.name()), Shown::Vehicle(number, paint));
                }
            }
            for number in 0..pens {
                add("pen", Shown::Pen(number));
                add("penned", Shown::Penned(number));
            }
            add("heart", Shown::Heart);
            arcade.looks.level = Some((level, root));
            (arcade.looks.bloods, arcade.looks.hoofs) = (0, 0);
        }
    }

    // Blood and hoofprints, as they come.
    if let (Some((_, root)), Some(game)) = (arcade.looks.level, arcade.game()) {
        let (bloods, hoofs) = (game.bloods.len(), game.hoofs.len());
        for number in arcade.looks.bloods..bloods {
            if let Some(pieces) = arcade.pieces.get("blood") {
                spawn_shape(&mut commands, pieces, root, Shown::Blood(number));
            }
        }
        for number in arcade.looks.hoofs..hoofs {
            if let Some(pieces) = arcade.pieces.get("hoof") {
                spawn_shape(&mut commands, pieces, root, Shown::Hoof(number));
            }
        }
        (arcade.looks.bloods, arcade.looks.hoofs) = (bloods, hoofs);
    }

    if let Some(game) = arcade.game() {
        // Between the last step and the next.
        let part = if matches!(arcade.stage, Stage::Playing(_)) { fixed.overstep_fraction() } else { 1.0 };
        let sheep = game.was.sheep.lerp(game.sheep.at, part);
        let direction = between_angles(game.was.direction, game.sheep.direction, part);
        // A sheep that starts again jumps there.
        let (sheep, direction) = if game.was.sheep.distance(game.sheep.at) > 50.0 {
            (game.sheep.at, game.sheep.direction)
        } else {
            (sheep, direction)
        };
        let seen_from = game.was.camera.lerp(game.camera, part);
        for (what, mut transform, mut visibility) in &mut shown {
            let (place, visible) = match *what {
                Shown::Sheep(zup) => (Transform::from_translation(spot(sheep, 0.0)).with_rotation(turned(direction)), zup == game.sheep.zup),
                Shown::Vehicle(number, paint) => match game.vehicles.get(number) {
                    Some(vehicle) => {
                        let before = game.was.vehicles.get(number).copied().unwrap_or(vehicle.at);
                        let at = if before.distance(vehicle.at) > 100.0 { vehicle.at } else { before.lerp(vehicle.at, part) };
                        let turn = turned(vehicle.direction() - 90.0);
                        (Transform::from_translation(spot(at, 0.0)).with_rotation(turn), vehicle.paint == paint)
                    }
                    None => (*transform, false),
                },
                Shown::Pen(number) | Shown::Penned(number) => match game.pens.get(number) {
                    Some((at, penned)) => {
                        let pen = matches!(what, Shown::Pen(_));
                        // `stpdsheep` faces west.
                        let turn = if pen { Quat::IDENTITY } else { turned(180.0) };
                        (Transform::from_translation(spot(*at, 0.0)).with_rotation(turn), pen != *penned)
                    }
                    None => (*transform, false),
                },
                Shown::Blood(number) => match game.bloods.get(number) {
                    Some(at) => (Transform::from_translation(spot(*at, 0.0)), true),
                    None => (*transform, false),
                },
                Shown::Hoof(number) => match game.hoofs.get(number) {
                    Some((at, turn)) => (Transform::from_translation(spot(*at, 0.0)).with_rotation(turned(*turn)), true),
                    None => (*transform, false),
                },
                Shown::Heart => match game.heart {
                    Some((at, turn)) => (Transform::from_translation(spot(at, 0.0)).with_rotation(turned(turn)), true),
                    None => (*transform, false),
                },
            };
            transform.set_if_neq(place);
            visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
        }

        // `d3d_set_projection_ext(x, y, 520, sheep.x, sheep.y, 150, 0, 0, 1, 45, ...)`
        let corner = origin();
        let from = gm_to_bevy([corner.x + seen_from.x, corner.y + seen_from.y, CAMERA_HEIGHT]);
        let to = gm_to_bevy([corner.x + sheep.x, corner.y + sheep.y, LOOK_HEIGHT]);
        *eye = Transform::from_translation(from).looking_at(to, Vec3::Y);
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = VIEW.to_radians();
        }
        // No fog, and the colour of the room all around.
        if arcade.fog.is_none() {
            arcade.fog = Some(fog.falloff.clone());
        }
        fog.falloff = FogFalloff::Linear { start: 1.0e6, end: 2.0e6 };
        if !matches!(lens.clear_color, ClearColorConfig::Custom(colour) if colour == SKY) {
            lens.clear_color = ClearColorConfig::Custom(SKY);
        }
        arcade.looks.restored = false;
    } else if !arcade.looks.restored {
        // `clock::show_sky` gives the fog its colour back, and
        // `player::camera_follow` the view.
        if let Some(falloff) = arcade.fog.take() {
            fog.falloff = falloff;
        }
        lens.clear_color = ClearColorConfig::Default;
        arcade.looks.restored = true;
    }

    // The screens.
    if !arcade.open() {
        if let Some(root) = arcade.looks.screen.take() {
            commands.entity(root).despawn();
        }
        return;
    }
    if arcade.looks.screen.is_none() {
        arcade.looks.screen = Some(spawn_screen(&mut commands, &assets));
    }
    let title_steps = match arcade.stage {
        Stage::Title { steps } => Some(steps),
        _ => None,
    };
    let (table, new) = match &arcade.stage {
        Stage::Table { new, .. } => (true, *new),
        _ => (false, None),
    };
    let playing = matches!(arcade.stage, Stage::Playing(_));
    let game = arcade.game();
    let rows = arcade.scores.as_ref().map(|scores| scores.0.clone()).unwrap_or_default();
    for (part, mut node, mut visibility, text, image, colour) in &mut screen {
        let say = |message: String| {
            if let Some(mut text) = text {
                if **text != message {
                    **text = message;
                }
            }
        };
        let visible = match *part {
            Screen::Title => title_steps.is_some(),
            Screen::Logo => {
                let steps = title_steps.unwrap_or(0);
                let (offset, frame) = logo(steps);
                let at = title_spot(Vec2::new(200.0 - 144.0, 48.0 - 24.0) + offset);
                node.left = Val::Px(at.x);
                node.top = Val::Px(at.y);
                if let Some(mut image) = image {
                    let picture = assets.load(format!("textures/cl2_sheepway_logo_{frame}.png"));
                    if image.image != picture {
                        image.image = picture;
                    }
                }
                true
            }
            Screen::Press => {
                // `image_speed` 0.1, two frames.
                let frame = (title_steps.unwrap_or(0) / 10) % 2;
                if let Some(mut image) = image {
                    let picture = assets.load(format!("textures/cl2_sheepway_press_{frame}.png"));
                    if image.image != picture {
                        image.image = picture;
                    }
                }
                true
            }
            Screen::Hud => game.is_some() && !table,
            Screen::Life(number) => game.is_some_and(|game| (number as i32) < game.lives),
            Screen::Score => {
                say(format!("Score: {}", game.map_or(0, |game| game.score)));
                true
            }
            Screen::Hint => {
                say(settings.fill(if playing { "{leave}  Quit" } else { "" }));
                true
            }
            Screen::Table => table,
            Screen::Name(number) | Screen::Points(number) => {
                let (name, score) = rows.get(number).cloned().unwrap_or_default();
                say(if matches!(part, Screen::Name(_)) { name } else { score.to_string() });
                if let Some(mut colour) = colour {
                    let wanted = if new == Some(number) { NEW_COLOUR } else { OLD_COLOUR };
                    colour.set_if_neq(TextColor(wanted));
                }
                true
            }
            Screen::TableHint => {
                say(settings.fill("{ok}  Close"));
                true
            }
        };
        visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Room 369's spots on the screen: as high as the screen, in the middle.
fn title_spot(at: Vec2) -> Vec2 {
    at * (SCREEN_HEIGHT / TITLE_SIZE.y)
}

/// Where `object21` is on path 66, from where it started, and its frame:
/// three pixels a step along a curve 32 wide, back and forth.
fn logo(steps: u32) -> (Vec2, u32) {
    let [a, b, c] = [Vec2::ZERO, Vec2::new(16.0, -16.0), Vec2::new(32.0, 0.0)];
    let curve = |t: f32| a * (1.0 - t).powi(2) + b * 2.0 * t * (1.0 - t) + c * t * t;
    const SAMPLES: usize = 64;
    let points: Vec<Vec2> = (0..=SAMPLES).map(|n| curve(n as f32 / SAMPLES as f32)).collect();
    let lengths: Vec<f32> = points
        .windows(2)
        .scan(0.0, |sum, pair| {
            *sum += pair[0].distance(pair[1]);
            Some(*sum)
        })
        .collect();
    let length = *lengths.last().unwrap_or(&1.0);
    let travelled = (steps as f32 * 3.0).rem_euclid(2.0 * length);
    let along = if travelled > length { 2.0 * length - travelled } else { travelled };
    let index = lengths.iter().position(|sum| *sum >= along).unwrap_or(SAMPLES - 1);
    // `image_speed` 0.3, five frames.
    (points[index + 1], (steps as f32 * 0.3) as u32 % 5)
}

fn spawn_screen(commands: &mut Commands, assets: &AssetServer) -> Entity {
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let picture = |name: &str| ImageNode::new(assets.load(format!("textures/{name}.png")));
    let placed = |at: Vec2, size: Vec2| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(title_spot(at).x),
        top: Val::Px(title_spot(at).y),
        width: Val::Px(title_spot(size).x),
        height: Val::Px(title_spot(size).y),
        ..default()
    };
    let font = |bold: bool, size: f32| TextFont {
        font: assets.load(if bold { "fonts/LiberationSans-Bold.ttf" } else { "fonts/LiberationSans-Regular.ttf" }).into(),
        font_size: FontSize::Px(size),
        ..default()
    };
    let shadow = TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK.with_alpha(0.8) };
    let root = commands.spawn((whole.clone(), ZIndex(SCREEN_ORDER))).id();

    // Room 369 in `c_silver`.
    let title = commands
        .spawn((
            Screen::Title,
            Node { justify_content: JustifyContent::Center, ..whole.clone() },
            BackgroundColor(SKY),
            ChildOf(root),
        ))
        .id();
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Relative,
                width: Val::Px(title_spot(TITLE_SIZE).x),
                height: Val::Px(SCREEN_HEIGHT),
                flex_shrink: 0.0,
                ..default()
            },
            ChildOf(title),
        ))
        .id();
    // `object20`, `object21` and `object22`, at their origins.
    commands.spawn((
        picture("cl2_sheepway_title"),
        placed(Vec2::new(198.0 - 71.0, 160.0 - 67.0), Vec2::new(142.0, 135.0)),
        ChildOf(panel),
    ));
    commands.spawn((
        Screen::Logo,
        picture("cl2_sheepway_logo_0"),
        placed(Vec2::new(56.0, 24.0), Vec2::new(289.0, 48.0)),
        ChildOf(panel),
    ));
    commands.spawn((
        Screen::Press,
        picture("cl2_sheepway_press_0"),
        placed(Vec2::new(208.0 - 150.0, 256.0 - 16.0), Vec2::new(300.0, 32.0)),
        ChildOf(panel),
    ));

    // `object23`'s HUD, on a screen 640 by 480.
    let hud = commands.spawn((Screen::Hud, whole.clone(), Visibility::Hidden, ChildOf(root))).id();
    for number in 0..SHOWN_LIVES {
        commands.spawn((
            Screen::Life(number),
            picture("cl2_sheepway_life"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent((50.0 - 20.0 + 40.0 * number as f32) / 640.0 * 100.0),
                top: Val::Px(50.0 - 19.0),
                width: Val::Px(40.0),
                height: Val::Px(38.0),
                ..default()
            },
            ChildOf(hud),
        ));
    }
    commands.spawn((
        Screen::Score,
        Text::default(),
        font(true, 19.0),
        TextColor(SCORE_COLOUR),
        shadow,
        Node { position_type: PositionType::Absolute, left: Val::Percent(450.0 / 640.0 * 100.0), top: Val::Px(12.0), ..default() },
        ChildOf(hud),
    ));
    commands.spawn((
        Screen::Hint,
        Text::default(),
        font(false, 12.0),
        TextColor(Color::WHITE),
        shadow,
        Node { position_type: PositionType::Absolute, right: Val::Px(12.0), bottom: Val::Px(10.0), ..default() },
        ChildOf(hud),
    ));

    // `action_highscore_show` on the grass of `background2`.
    let table = commands
        .spawn((
            Screen::Table,
            Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..whole },
            Visibility::Hidden,
            ChildOf(root),
        ))
        .id();
    let mut grass = picture("cl2_b570");
    grass.image_mode = NodeImageMode::Tiled { tile_x: true, tile_y: true, stretch_value: 1.0 };
    let frame = commands
        .spawn((
            grass,
            Node { width: Val::Px(320.0), border: UiRect::all(Val::Px(2.0)), ..default() },
            BorderColor::all(Color::BLACK),
            ChildOf(table),
        ))
        .id();
    let sheet = commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(18.0), Val::Px(14.0)),
                row_gap: Val::Px(3.0),
                ..default()
            },
            ChildOf(frame),
        ))
        .id();
    commands.spawn((
        Text::new("Top Ten Players"),
        font(true, 20.0),
        TextColor(OLD_COLOUR),
        Node { align_self: AlignSelf::Center, margin: UiRect::bottom(Val::Px(8.0)), ..default() },
        ChildOf(sheet),
    ));
    for number in 0..TOP_TEN {
        let row = commands
            .spawn((Node { justify_content: JustifyContent::SpaceBetween, ..default() }, ChildOf(sheet)))
            .id();
        commands.spawn((Screen::Name(number), Text::default(), font(false, 16.0), TextColor(OLD_COLOUR), ChildOf(row)));
        commands.spawn((Screen::Points(number), Text::default(), font(false, 16.0), TextColor(OLD_COLOUR), ChildOf(row)));
    }
    commands.spawn((
        Screen::TableHint,
        Text::default(),
        font(false, 12.0),
        TextColor(Color::WHITE),
        shadow,
        Node { align_self: AlignSelf::Center, margin: UiRect::top(Val::Px(10.0)), ..default() },
        ChildOf(sheet),
    ));
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn all_levels() -> Vec<Level> {
        (1..=LEVELS)
            .map(|number| {
                let path = asset_root().join(format!("torina/sheepway/level{number}.tsv"));
                Level::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
            })
            .collect()
    }

    fn playing(level: usize) -> (Game, StdRng) {
        let mut rng = StdRng::seed_from_u64(7);
        let levels = all_levels();
        (Game::new(&levels, level, LIVES, 0, &mut rng), rng)
    }

    /// A level without its vehicles, to steer the sheep alone.
    fn quiet(level: usize) -> (Game, StdRng) {
        let (mut game, rng) = playing(level);
        game.vehicles.clear();
        game.heart_wait = None;
        (game, rng)
    }

    const UP: Steer = Steer { up: true, down: false, left: false, right: false };

    #[test]
    fn every_level_has_four_pens_four_vehicles_and_walls() {
        let levels = all_levels();
        assert_eq!(levels.len(), LEVELS);
        for (number, level) in levels.iter().enumerate() {
            assert_eq!(level.sheep, Vec2::new(320.0, 1024.0), "level {number}");
            assert_eq!(level.pens.len(), 4, "level {number}");
            assert_eq!(level.vehicles.len(), 4, "level {number}");
            assert_eq!(level.markers.len(), 8, "level {number}");
            assert!(level.solids.len() > 50, "level {number}");
            // Where the sheep begins is free.
            assert!(!level.walled(level.sheep, SHEEP_RADIUS), "level {number}");
        }
        // Only the first level lays hearts.
        assert!(levels[0].hearts.is_some());
        assert!(levels[1..].iter().all(|level| level.hearts.is_none()));
        assert!(shapes().is_some(), "every shape is there");
    }

    #[test]
    fn the_sheep_can_walk_to_every_pen() {
        // On a grid, from where it begins, around the walls.
        for level in all_levels() {
            const CELL: f32 = 8.0;
            let (wide, high) = (2100 / CELL as usize, 2000 / CELL as usize);
            let at = |x: usize, y: usize| Vec2::new(x as f32 * CELL, y as f32 * CELL);
            let mut reached = vec![false; wide * high];
            let start = ((level.sheep.x / CELL) as usize, (level.sheep.y / CELL) as usize);
            let mut open = vec![start];
            while let Some((x, y)) = open.pop() {
                if x >= wide || y >= high || reached[y * wide + x] || level.walled(at(x, y), SHEEP_RADIUS) {
                    continue;
                }
                reached[y * wide + x] = true;
                open.extend([(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))]);
            }
            for pen in &level.pens {
                let pen_area = Area::around(*pen, Vec2::splat(PEN_HALF));
                let found = (0..wide * high)
                    .any(|cell| reached[cell] && pen_area.touches(at(cell % wide, cell / wide), SHEEP_RADIUS));
                assert!(found, "the pen at {pen} cannot be reached");
            }
            // And it stays inside: nothing outside the roads is reached.
            assert!(!reached[(1000 / CELL as usize) * wide + 2050 / CELL as usize]);
        }
    }

    #[test]
    fn vehicles_go_their_way_and_come_round_again() {
        let (mut game, mut rng) = quiet(0);
        let (fresh, _) = playing(0);
        game.vehicles = fresh.vehicles;
        let ways: Vec<Option<bool>> = game.vehicles.iter().map(|vehicle| vehicle.up).collect();
        assert!(ways.iter().all(Option::is_some), "every vehicle starts on a marker: {ways:?}");
        assert!(ways.contains(&Some(true)) && ways.contains(&Some(false)));
        let mut paints = std::collections::HashSet::new();
        for _ in 0..2000 {
            let before: Vec<Vec2> = game.vehicles.iter().map(|vehicle| vehicle.at).collect();
            game.step(Steer::default(), &mut rng);
            for (vehicle, (was, way)) in game.vehicles.iter().zip(before.iter().zip(&ways)) {
                assert_eq!(vehicle.up, *way, "it keeps its way after coming round");
                assert!(vehicle.at.y > -600.0 && vehicle.at.y < 2600.0, "{vehicle:?}");
                assert_eq!(vehicle.at.x, was.x);
                assert_ne!(vehicle.at.y, was.y, "never stops");
                paints.insert((vehicle.kind, vehicle.paint));
            }
        }
        // A new paint each time round.
        assert!(paints.len() > 6, "{paints:?}");
    }

    #[test]
    fn the_sheep_speeds_up_turns_and_backs_off() {
        let (mut game, mut rng) = quiet(0);
        let mut legs = std::collections::BTreeSet::new();
        for _ in 0..20 {
            game.step(UP, &mut rng);
            legs.insert(game.sheep.zup);
        }
        // 7 at most, less the friction.
        assert!((game.sheep.speed - (TOP_SPEED - FRICTION)).abs() < 1e-4, "{}", game.sheep.speed);
        assert_eq!(legs.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4], "the legs swing");
        assert!(game.sheep.at.x > 320.0 + 80.0, "east, where it faces");
        let turn = Steer { left: true, ..default() };
        game.step(turn, &mut rng);
        assert_eq!(game.sheep.direction, TURN);
        for _ in 0..40 {
            game.step(Steer::default(), &mut rng);
        }
        assert_eq!(game.sheep.speed, 0.0, "friction stops it");
        let x = game.sheep.at.x;
        game.step(Steer { down: true, ..default() }, &mut rng);
        assert!((game.sheep.speed - (BACKWARDS + FRICTION)).abs() < 1e-4);
        assert!(game.sheep.at.x < x, "backwards");
    }

    #[test]
    fn walls_hold_the_sheep() {
        for (direction, way) in [(180.0, Vec2::NEG_X), (90.0, Vec2::NEG_Y), (270.0, Vec2::Y)] {
            let (mut game, mut rng) = quiet(0);
            game.sheep.direction = direction;
            for _ in 0..400 {
                game.step(UP, &mut rng);
                assert!(game.sheep.speed <= TOP_SPEED);
            }
            let at = game.sheep.at;
            // Pressed against the wall, but not through it.
            assert!(game.layout.walled(at + way * 8.0, SHEEP_RADIUS), "{direction}: {at}");
            assert!(at.x > 259.0 && at.y > 99.0 && at.y < 1854.0, "{direction}: {at}");
        }
    }

    #[test]
    fn a_vehicle_costs_a_life_and_leaves_blood() {
        let (mut game, mut rng) = playing(0);
        let car = game.vehicles[0].clone();
        game.sheep.at = car.at + Vec2::new(0.0, if car.up == Some(true) { -230.0 } else { 230.0 });
        let mut happened = Vec::new();
        for _ in 0..30 {
            happened.extend(game.step(Steer::default(), &mut rng));
            if happened.contains(&Happened::Hit) {
                break;
            }
        }
        assert!(happened.contains(&Happened::Hit));
        assert_eq!(game.lives, LIVES - 1);
        assert_eq!(game.sheep.at, game.layout.sheep, "a new sheep where it began");
        assert_eq!(game.bloods.len(), 1);

        // Walking through the blood makes prints for 50 steps.
        game.vehicles.clear();
        game.sheep.at = game.bloods[0];
        game.step(Steer::default(), &mut rng);
        assert_eq!(game.sheep.crblood, BLOOD_STEPS);
        game.sheep.at = game.layout.sheep;
        for _ in 0..80 {
            game.step(UP, &mut rng);
        }
        assert_eq!(game.sheep.crblood, 0);
        assert!(game.hoofs.len() > 3, "{}", game.hoofs.len());
        for pair in game.hoofs.windows(2) {
            assert!(pair[0].0.distance(pair[1].0) > HOOF_HALF, "apart");
        }
    }

    #[test]
    fn pens_fill_up_and_then_the_level_is_cleared() {
        let (mut game, mut rng) = quiet(1);
        for number in 0..4 {
            // In front of the way into the pen, walking east.
            let pen = game.pens[number].0;
            game.sheep.at = Vec2::new(1420.0, pen.y);
            let mut happened = Vec::new();
            for _ in 0..60 {
                happened = game.step(UP, &mut rng);
                if happened.contains(&Happened::Penned) {
                    break;
                }
            }
            assert!(happened.contains(&Happened::Penned), "pen {number}");
            assert_eq!(game.score, PEN_POINTS * (number as u32 + 1));
            assert_eq!(game.sheep.at, game.layout.sheep);
            assert_eq!(happened.contains(&Happened::Cleared), number == 3);
        }
        assert_eq!(game.pens_left(), 0);
        // A sheep in its pen is solid.
        let pen = game.pens[0].0;
        assert!(game.solid(pen + Vec2::new(-30.0, 0.0)));
    }

    #[test]
    fn the_last_life_ends_the_game() {
        let (mut game, mut rng) = playing(0);
        game.lives = 1;
        let car = game.vehicles[0].clone();
        game.sheep.at = car.at;
        let happened = game.step(Steer::default(), &mut rng);
        assert_eq!(happened, [Happened::Hit, Happened::Over]);
    }

    #[test]
    fn hearts_come_on_the_first_level_and_give_a_life() {
        let (mut game, mut rng) = quiet(0);
        game.heart_wait = Some(heart_wait(&mut rng));
        for _ in 0..401 {
            game.step(Steer::default(), &mut rng);
        }
        let (heart, _) = game.heart.expect("a heart within 400 steps");
        let home = game.layout.hearts.unwrap();
        assert!((heart - home).abs().max_element() <= HEART_SPREAD);
        game.sheep.at = heart;
        let happened = game.step(Steer::default(), &mut rng);
        assert!(happened.contains(&Happened::Life));
        assert_eq!(game.lives, LIVES + 1);
        assert!(game.heart.is_none());
    }

    #[test]
    fn the_camera_trails_behind_the_sheep() {
        let (mut game, mut rng) = quiet(0);
        for _ in 0..30 {
            game.step(Steer::default(), &mut rng);
        }
        let behind = game.sheep.at + Vec2::new(-CAMERA_BEHIND, 0.0);
        assert!(game.camera.distance(behind) < 1.0, "{}", game.camera);
        // In front of it while it backs off.
        for _ in 0..30 {
            game.step(Steer { down: true, ..default() }, &mut rng);
        }
        assert!(game.camera.x > game.sheep.at.x + CAMERA_BEHIND - 40.0);
    }

    #[test]
    fn the_top_ten_keep_the_best() {
        let mut scores = Scores::default();
        assert_eq!(scores.place_for(0), None, "nothing for nothing");
        assert_eq!(scores.insert("Eric", 300), Some(0));
        assert_eq!(scores.insert("Franky", 500), Some(0));
        assert_eq!(scores.insert("Tie", 300), Some(2), "after the one who had it first");
        assert_eq!(scores.0[1], ("Eric".into(), 300));
        for _ in 0..10 {
            scores.insert("Many", 1000);
        }
        assert_eq!(scores.0.len(), TOP_TEN);
        assert_eq!(scores.place_for(1000), None, "as good as the last is not enough");
        let text = scores.write();
        assert_eq!(Scores::parse(&text), scores);
        let odd = Scores::parse("# a comment\n200\t  Bob\t\n50\t\nnot a row\n900\tAnn\n");
        assert_eq!(odd.0[0], ("Ann".into(), 900));
        assert_eq!(odd.0[1], ("Bob".into(), 200));
        assert_eq!(odd.0[2], (NOBODY.into(), 0));
        assert_eq!(clean_name(&"x".repeat(50)).unwrap().len(), LONGEST_NAME);
        assert_eq!(clean_name(" \n "), None);
    }

    #[test]
    fn the_logo_bobs_along_its_path() {
        let (start, frame) = logo(0);
        assert!(start.length() < 1.0);
        assert_eq!(frame, 0);
        let spots: Vec<Vec2> = (0..60).map(|steps| logo(steps).0).collect();
        let right = spots.iter().map(|at| at.x).fold(0.0, f32::max);
        let up = spots.iter().map(|at| at.y).fold(0.0, f32::min);
        assert!(right > 31.0 && right <= 32.0, "{right}");
        assert!(up < -7.0 && up > -9.0, "half way up the curve: {up}");
        assert_eq!(logo(10).1, 3);
    }

    #[test]
    fn angles_are_met_the_short_way() {
        assert_eq!(between_angles(350.0, 10.0, 0.5), 360.0);
        assert_eq!(between_angles(10.0, 350.0, 0.5), 0.0);
        assert_eq!(between_angles(0.0, 90.0, 0.5), 45.0);
    }
}
