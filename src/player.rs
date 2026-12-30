//! The player on foot, and the camera.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::cluster::ClusterConfig;
use bevy::prelude::*;
use bevy::render::view::NoIndirectDrawing;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use rand::Rng;
use std::f32::consts::PI;

use crate::actors::Actor;
use crate::audio::{GameAudio, Sfx};
use crate::cities::City;
use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::fists::Fists;
use crate::effects::Effect;
use crate::flight::roof;
use crate::grapple::Grapple;
use crate::companions::tail_at;
use crate::heroes::{Hero, Look, PlayerTail};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{fall_dead, Ped};
use crate::pad::touch::Touch;
use crate::pad::Pad;
use crate::physics::{direction_vector, turn_between, vector_direction, STEPS_PER_SECOND};
use crate::progress::Progress;
use crate::ragdoll::{Limp, Throw, GRAVITY as GRAVITY_LIMP};
use crate::rig::{
    approach, figure_at, spawn_look, Pose, Sockets, CROUCH, CROUCH_WALK, LEAN, LEFT_ARM, LEFT_FOREARM, LEFT_SHIN,
    LEFT_THIGH, PLAYER_RUN, PLAYER_WALK, RIGHT_ARM, RIGHT_FOREARM, RIGHT_SHIN, RIGHT_THIGH,
    STANDING_WAIST, TUCKED,
};
use crate::settings::Settings;
use crate::steps::{Presses, Stepped};
use crate::vehicles::{Driver, DrivingState, Vehicle};
use crate::water::Splash;
use crate::weapons::WeaponState;
use crate::world::{CollisionWorld, INDOORS};

pub const SPAWN_X: f32 = 3881.0;
pub const SPAWN_Y: f32 = 6352.0;

const WALK_SPEED: f32 = 3.0;
const RUN_SPEED: f32 = 6.0;
/// The trainer's flight on foot: speed, with Shift, and up or down a step.
const FLY_SPEED: f32 = 11.0;
const FLY_RUN_SPEED: f32 = 32.0;
const FLY_CLIMB: [f32; 2] = [7.0, 15.0];
/// The part of the way to the wanted speed that is made in a step, and of the
/// way to standing still.
const FLY_PUSH: f32 = 0.16;
const FLY_BRAKE: f32 = 0.22;
/// Looking up or down leads there, but not if it is less than this far from
/// where one usually looks.
const FLY_LEVEL: f32 = -6.0;
const FLY_STEEP: f32 = 12.0;
/// Close to the ground a flyer comes down no faster than this and a share of
/// the height.
const FLY_LANDS: [f32; 2] = [1.5, 0.22];
/// Degrees that a flyer turns in a step, and how far they lean over at full
/// speed, into a turn and forwards.
const FLY_TURN: f32 = 16.0;
const FLY_BANK: f32 = 38.0;
const FLY_LEAN: f32 = 78.0;
/// This high the feet are off the ground.
const FLY_OFF: f32 = 5.0;
/// Degrees that full speed opens the view.
const FLY_VIEW: f32 = 14.0;
/// Higher than this the player reaches no vehicle.
const REACHES_UP: f32 = 10.0;
const JUMP_SPEED: f32 = 4.0;
const GRAVITY: f32 = 0.5;
const WIDTH: f32 = 5.0;
/// The middles of two people never come closer than this. Less than any reach
/// of beacons, doors and things on the ground.
pub const BODIES: f32 = 14.0;

/// Thrown off a bike: steps in the air, on the ground (`thrth`), and getting up.
const FLIGHT_STEPS: u32 = 12;
const LYING_STEPS: u32 = 30;
const RISING_STEPS: u32 = 8;
/// Highest point of the flight above the ground.
const FLIGHT_HEIGHT: f32 = 20.0;

/// A vehicle this fast knocks the player down; a slower one shoves them aside.
pub const KNOCKS_DOWN: f32 = 4.0;
/// What that costs for every pixel per step.
const KNOCK_HARM: f32 = 2.0;
/// How far one is thrown, how high, and for how many steps in the air, all for
/// the speed of the car.
const KNOCK_FAR: f32 = 12.0;
const KNOCK_HIGH: f32 = 3.6;
const KNOCK_AIR: f32 = 1.3;
/// The law does not run for the player again until so many steps later.
const SPARED: u32 = 150;

/// Falling out of the sky hurts this much for every unit of height: from full
/// health one lives through the crash and a fall from less than 400.
const FALL_HARM: f32 = 0.1;
/// Whoever jumps higher than this clears the bonnet.
const KNOCK_REACH: f32 = 14.0;
/// This much higher than the feet one gets onto a car, and so much in a step.
const STEP_UP: f32 = 9.0;
const STEP_LIFT: f32 = 4.5;
/// Lower than this one walks down, further one falls.
const STEP_DOWN: f32 = 9.0;
/// How far the feet may stand over the edge.
const DECK_EDGE: f32 = 1.5;
/// Water is softer.
const SPLASH_HARM: f32 = 0.04;
/// How far from the crash one comes down, at least and at most: not under the
/// wreck, if there is room.
const FALL_NEAR: f32 = 80.0;
const FALL_FAR: f32 = 900.0;

/// `objplswiming`: as fast as walking, or 5.5 while running.
const SWIM_SPEED: f32 = 3.0;
const SWIM_RUN_SPEED: f32 = 5.5;
/// The swimmer is drawn this far down, `z = -25`.
pub const SWIM_DEPTH: f32 = -25.0;
/// The camera follows a swimmer as if they were this high.
const SWIM_WATCH: f32 = -14.0;
/// `swimz` turns round at this height above or below.
const BOBBING: f32 = 2.0;

/// Degrees the view turns per pixel of mouse movement.
const MOUSE_TURN: f32 = 1.0 / 12.0;
/// Degrees per second with the stick of a controller pushed all the way.
const STICK_TURN: f32 = 190.0;
const EYE_HEIGHT: f32 = 32.0;

/// `if crouch=1 { if speed>2 then speed=1.98; }` in Crimelife 2.
const CROUCH_SPEED: f32 = 1.98;
/// `crouch*16`: leaning forwards.
const CROUCH_LEAN: f32 = -16.0;
pub const CROUCHING_HEIGHT: f32 = 31.0;
/// A dodge roll: its length, its speed at first and at last, and the steps in
/// which nothing hits the player. Then the player has to get their breath back.
const ROLL_STEPS: u32 = 15;
const ROLL_SPEED: [f32; 2] = [8.5, 5.0];
const DODGE_STEPS: u32 = 11;
const ROLL_PAUSE: u32 = 14;
/// The middle of the rolled up figure, forwards and up.
const ROLL_MIDDLE: Vec2 = Vec2::new(4.0, 15.0);
/// It takes about this long to stand upright again.
const SHIFT_STEPS: u32 = 14;
const EYE_DISTANCE: f32 = 64.0;
const AIM_SHOULDER: f32 = 10.0;
const NORMAL_VIEW: f32 = 50.0;
const AIM_VIEW: f32 = 38.0;
const SCOPE_VIEW: f32 = 9.0;
/// The eye at the telescope is this far ahead of the player's middle.
const SCOPE_REACH: f32 = 8.0;

#[derive(Resource)]
pub struct PlayerState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub dir: f32,
    /// Pixels per step.
    pub vel: Vec2,
    on_ground: bool,
    vertical_vel: f32,
    dying_steps: u32,
    /// Back on their feet, though the player cannot move them yet.
    waking: bool,
    driving: bool,
    /// Thrown off a bike or out of a helicopter.
    tumble: Option<Tumble>,
    /// Steps in which nobody goes for the player with a car, after one did.
    spared: u32,
    /// Came down in this step from so high, on land or not.
    landed: Option<(f32, bool)>,
    /// Kept where the game wants them, out of sight, as while bowling.
    held: bool,
    /// In the sea.
    swim: Option<Swim>,
    /// The trainer lets the player fly about, outdoors.
    pub flying: bool,
    pub flight: Flight,
    crouched: bool,
    roll: Option<Roll>,
    /// Steps until the next roll.
    winded: u32,
    /// Steps in which the limbs still move faster, to get down or up again.
    shifting: u32,
    /// How much lower than standing the body is.
    lowered: f32,
    /// The car the player stands on.
    deck: Option<Deck>,
    /// `ragdoll.rs` moves the body.
    limp: bool,
    /// Where one can stand to help, while limp.
    beside: Vec2,
}

/// Where on a car somebody stands, however it moves.
#[derive(Clone, Copy, Debug)]
struct Deck {
    car: Entity,
    /// Along the car and across it.
    spot: Vec2,
    heading: f32,
}

impl Deck {
    fn on(car: Entity, vehicle: &Vehicle, at: Vec2) -> Self {
        let heading = vehicle.motion.heading;
        let ahead = direction_vector(heading);
        let offset = at - vehicle.position;
        Self { car, spot: Vec2::new(offset.dot(ahead), offset.perp_dot(ahead)), heading }
    }

    fn place(&self, vehicle: &Vehicle) -> Vec2 {
        let ahead = direction_vector(vehicle.motion.heading);
        vehicle.position + ahead * self.spot.x - ahead.perp() * self.spot.y
    }
}

/// The car under somebody at a height, and how high it is there.
fn deck_under<'a>(
    vehicles: impl IntoIterator<Item = (Entity, &'a Vehicle)>,
    at: Vec2,
    reaches: f32,
) -> Option<(Entity, &'a Vehicle, f32)> {
    vehicles
        .into_iter()
        .filter(|(_, vehicle)| vehicle.has_deck() && !vehicle.sinking() && vehicle.covers(at, DECK_EDGE))
        .map(|(entity, vehicle)| (entity, vehicle, vehicle.top(at)))
        .filter(|(_, _, top)| *top <= reaches)
        .max_by(|one, other| one.2.total_cmp(&other.2))
}

/// Whether a car is in the way of a step at height `z`. One can step from the
/// bonnet onto the roof, and jump onto either.
fn bars(vehicle: &Vehicle, here: Vec2, to: Vec2, z: f32) -> bool {
    if !vehicle.covers(to, WIDTH) {
        return false;
    }
    if !vehicle.has_deck() {
        return !vehicle.covers(here, WIDTH);
    }
    if vehicle.top(to) <= z + STEP_UP {
        return false;
    }
    // Whoever is in it already may get out.
    let stuck = vehicle.covers(here, WIDTH) && vehicle.top(here) > z + STEP_UP;
    !stuck && (!vehicle.covers(here, WIDTH) || vehicle.covers(to, 0.0))
}

/// How the player moves through the air with the trainer's help.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flight {
    velocity: Vec3,
    /// Degrees forwards, and to the side in a turn.
    lean: f32,
    bank: f32,
    /// Goes on in the air, for a gentle up and down.
    beat: f32,
    height: f32,
}

impl Flight {
    fn off_the_ground(&self) -> bool {
        self.height > FLY_OFF
    }

    /// 0 when hovering, 1 at full speed.
    fn haste(&self) -> f32 {
        (self.velocity.length() / FLY_RUN_SPEED).min(1.0)
    }

    /// The figure lies in the air, turned about its middle.
    fn turned(&self) -> Transform {
        let middle = Vec3::Y * STANDING_WAIST;
        let turn = Quat::from_rotation_x(self.bank.to_radians()) * Quat::from_rotation_z(-self.lean.to_radians());
        let up = self.beat.sin() * 1.4 * (1.0 - self.haste()) * (self.height / 20.0).min(1.0);
        Transform::from_translation(middle - turn * middle + Vec3::Y * up).with_rotation(turn)
    }
}

/// A dodge roll, head over heels.
#[derive(Clone, Copy, Debug)]
pub struct Roll {
    way: Vec2,
    /// For how many steps now.
    steps: u32,
}

impl Roll {
    pub fn new(way: Vec2) -> Self {
        Self { way, steps: 1 }
    }

    /// Another step; false once it is over.
    pub fn go_on(&mut self) -> bool {
        self.steps += 1;
        self.steps <= ROLL_STEPS
    }

    /// About to land on the feet.
    pub fn opens(self) -> bool {
        self.steps + 4 > ROLL_STEPS
    }

    pub fn velocity(self) -> Vec2 {
        self.way * self.speed()
    }

    fn speed(self) -> f32 {
        let done = self.steps as f32 / ROLL_STEPS as f32;
        ROLL_SPEED[0] + (ROLL_SPEED[1] - ROLL_SPEED[0]) * done
    }

    /// Turns the figure about its middle and keeps it on the ground.
    pub fn turned(self, pose: &Pose) -> Transform {
        let done = self.steps as f32 / ROLL_STEPS as f32;
        let angle = 360.0 * done * done * (3.0 - 2.0 * done);
        let middle = Vec3::new(ROLL_MIDDLE.x, ROLL_MIDDLE.y, 0.0);
        let turn = Quat::from_rotation_z(-angle.to_radians());
        let mut at = Transform::from_translation(middle - turn * middle).with_rotation(turn);
        // On the feet at first and at last, as everywhere else.
        let share = (4.0 * done.min(1.0 - done)).min(1.0);
        at.translation.y -= pose.lowest(at) * share;
        at
    }
}

/// A fall, from where to where.
#[derive(Clone, Copy, Debug)]
struct Tumble {
    from: Vec2,
    to: Vec2,
    /// How high it began.
    height: f32,
    /// How far it goes up on the way.
    arc: f32,
    /// Steps in the air.
    air: u32,
    /// Ends in the water.
    sea: bool,
    /// Which way they faced before.
    faced: f32,
    /// For how many steps now.
    steps: u32,
}

impl Tumble {
    /// Place and height after so many steps.
    fn at(&self, steps: u32) -> (Vec2, f32) {
        let flown = (steps as f32 / self.air as f32).min(1.0);
        let drop = self.height * (1.0 - flown * flown);
        (self.from.lerp(self.to, flown), drop + self.arc * 4.0 * flown * (1.0 - flown))
    }

    /// Nothing is in the way.
    fn is_clear(&self, world: &CollisionWorld) -> bool {
        (1..self.air).all(|step| {
            let (at, z) = self.at(step);
            z >= roof(world, at)
        })
    }

    /// Out of the sky to the nearest free ground or water that can be reached,
    /// `back` first.
    fn out_of_the_sky(
        world: &CollisionWorld,
        from: Vec2,
        height: f32,
        back: f32,
        taken: impl Fn(Vec2) -> bool,
    ) -> Self {
        let air = ((2.0 * height / GRAVITY).sqrt() as u32).max(FLIGHT_STEPS);
        let rings = ((FALL_FAR - FALL_NEAR) / 18.0) as u32;
        let spots: Vec<Vec2> = (0..=rings)
            .flat_map(|ring| (0..16).map(move |turn| (ring, turn)))
            .map(|(ring, turn)| {
                // To the left and the right in turn, away from behind.
                let aside = (turn + 1) / 2 * if turn % 2 == 0 { 1 } else { -1 };
                let way = direction_vector(back + aside as f32 * 22.5);
                from + way * (FALL_NEAR + ring as f32 * 18.0)
            })
            .filter(|spot| !solid_at(world, spot.x, spot.y, 7.0) && !taken(*spot))
            .collect();
        let fall = |to: Vec2, arc: f32| Self { from, to, height, arc, air, sea: world.in_sea(to), faced: back - 180.0, steps: 0 };
        [0.0, 40.0, 120.0]
            .into_iter()
            .flat_map(|arc| spots.iter().map(move |to| (*to, arc)))
            .map(|(to, arc)| fall(to, arc))
            .find(|fall| fall.is_clear(world))
            .unwrap_or_else(|| fall(spots.first().copied().unwrap_or(from), 0.0))
    }
}

/// How the swimmer floats and strokes.
#[derive(Clone, Copy, Default, Debug)]
pub struct Swim {
    /// `swimz`, up and down on the waves.
    pub bob: f32,
    /// `chngswimz`: going down.
    sinking: bool,
    /// `rot5`, from which both upper arms are drawn.
    stroke: f32,
}

impl Swim {
    /// `swimz` drifts by up to 0.4 a step and turns round at 2 above or below.
    pub fn float(&mut self, rng: &mut impl rand::Rng) {
        let drift = rng.gen_range(0.0..0.4);
        self.bob += if self.sinking { -drift } else { drift };
        if self.bob < -BOBBING {
            self.sinking = false;
        }
        if self.bob > BOBBING {
            self.sinking = true;
        }
    }
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            x: SPAWN_X,
            y: SPAWN_Y,
            z: 0.0,
            // The source game's new character starts with global.chardir = 0.
            dir: 0.0,
            vel: Vec2::ZERO,
            on_ground: true,
            vertical_vel: 0.0,
            dying_steps: 0,
            waking: false,
            driving: false,
            tumble: None,
            spared: 0,
            landed: None,
            held: false,
            swim: None,
            flying: false,
            flight: Flight::default(),
            crouched: false,
            roll: None,
            winded: 0,
            shifting: 0,
            lowered: 0.0,
            deck: None,
            limp: false,
            beside: Vec2::ZERO,
        }
    }
}

impl PlayerState {
    pub fn position(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    /// Where the police aim, in room coordinates.
    pub fn chest(&self) -> Vec3 {
        let height = match () {
            _ if self.driving => 14.0,
            _ if self.crouched || self.rolling() => 15.0,
            _ => 20.0,
        };
        Vec3::new(self.x, self.y, self.z + height)
    }

    /// Bullets above this fly over the player's head.
    pub fn height(&self) -> f32 {
        if self.crouched || self.rolling() { CROUCHING_HEIGHT } else { 36.0 }
    }

    /// Hard to hit.
    pub fn crouching(&self) -> bool {
        self.crouched
    }

    pub fn rolling(&self) -> bool {
        self.roll.is_some()
    }

    /// No bullet and no fist hits the player right now.
    pub fn dodging(&self) -> bool {
        self.roll.is_some_and(|roll| roll.steps <= DODGE_STEPS)
    }

    /// How much lower than standing the upper body is.
    pub fn lowered(&self) -> f32 {
        self.lowered
    }

    pub fn root(&self) -> Transform {
        figure_at(self.position(), self.z, self.dir)
    }

    /// Stand somewhere else.
    pub fn place(&mut self, position: Vec2, direction: f32) {
        *self = Self {
            x: position.x,
            y: position.y,
            dir: direction,
            flying: self.flying,
            ..default()
        };
    }

    /// Too high up to get into anything.
    pub fn out_of_reach(&self) -> bool {
        self.z > REACHES_UP && !self.on_deck()
    }

    /// Stands on a car.
    pub fn on_deck(&self) -> bool {
        self.deck.is_some()
    }

    /// Stand somewhere after having died.
    pub fn wake(&mut self, position: Vec2, direction: f32) {
        self.place(position, direction);
        self.waking = true;
    }

    /// Fly off a bike from `from` and come down at `to`.
    pub fn throw(&mut self, from: Vec2, to: Vec2, direction: f32) {
        let faced = self.dir;
        self.place(from, direction);
        self.tumble = Some(Tumble {
            from,
            to,
            height: 0.0,
            arc: FLIGHT_HEIGHT,
            air: FLIGHT_STEPS,
            sea: false,
            faced,
            steps: 0,
        });
    }

    /// Run down by a vehicle: fly from here to `to` and come down on the back.
    fn knock_down(&mut self, to: Vec2, speed: f32, sea: bool) {
        let from = self.position();
        let direction = vector_direction(to - from);
        self.throw(from, to, direction);
        self.spared = SPARED;
        if let Some(fall) = &mut self.tumble {
            fall.arc = (speed * KNOCK_HIGH).clamp(16.0, 48.0);
            fall.air = ((speed * KNOCK_AIR) as u32 + 6).clamp(FLIGHT_STEPS, 24);
            fall.sea = sea;
        }
    }

    #[cfg(test)]
    pub fn knocked_for_tests(&mut self, world: &CollisionWorld, from: Vec2, way: Vec2, speed: f32) -> Vec2 {
        let to = thrown_to(world, from, way, speed * KNOCK_FAR, |_| false).unwrap_or(from);
        self.knock_down(to, speed, false);
        to - from
    }

    /// On their feet, and not run down just now.
    pub fn fair_game(&self) -> bool {
        self.spared == 0 && self.tumble.is_none() && !self.on_deck() && self.z < KNOCK_REACH && !self.swimming()
    }

    /// Fall out of the sky, away from what is ahead.
    pub fn fall(
        &mut self,
        world: &CollisionWorld,
        from: Vec2,
        height: f32,
        direction: f32,
        taken: impl Fn(Vec2) -> bool,
    ) {
        self.place(from, direction);
        self.z = height;
        self.tumble = Some(Tumble::out_of_the_sky(world, from, height, direction + 180.0, taken));
    }

    /// Stand still somewhere for the length of a step, not moved by the keys.
    pub fn hold(&mut self, position: Vec2, direction: f32) {
        self.place(position, direction);
        self.held = true;
    }

    /// Whether this step was held; the next one is not, unless held again.
    fn let_go(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }

    /// Come up in the sea, as out of a sinking car.
    pub fn dive(&mut self, position: Vec2, direction: f32) {
        self.place(position, direction);
        self.swim = Some(Swim::default());
        self.z = SWIM_DEPTH;
    }

    pub fn swimming(&self) -> bool {
        self.swim.is_some()
    }

    /// Where the feet of a limp body have to be, on the way out of the sky.
    fn guide(&self) -> Option<Vec3> {
        let fall = self.tumble.filter(|fall| self.limp && fall.height > 0.0)?;
        let (at, z) = fall.at(fall.steps + 1);
        (fall.sea || z > HANGS_ABOVE).then(|| gm_to_bevy([at.x, at.y, z]))
    }

    /// Where friends come to help: a body can lie on a rock.
    pub fn beside(&self) -> Vec2 {
        if self.limp { self.beside } else { self.position() }
    }

    /// On the way down or lying after a fall; nothing can be done meanwhile.
    pub fn down(&self) -> bool {
        self.tumble.is_some() || self.limp
    }

    /// Sit in a moving vehicle.
    pub fn ride(&mut self, position: Vec2, direction: f32, velocity: Vec2) {
        self.place(position, direction);
        self.vel = velocity;
        self.driving = true;
    }
}

#[derive(Component)]
pub struct Player;

/// A hat or glasses, with its number in the wardrobe.
#[derive(Component)]
pub struct Headgear(pub usize);

/// Models and texture numbers of the hats and glasses, in wardrobe order.
pub const HATS: [&str; 4] = ["hat1", "hat2", "glasses1", "spikes"];

/// Carries what the player wears on the head, and the head of a cheetah. That
/// of Eric is part of his body, also of an aiming one, so this has to move
/// along with it.
#[derive(Component)]
pub struct Head;

#[derive(Component)]
pub struct FollowCamera;

/// The shadow under the player's feet.
#[derive(Component)]
pub struct PlayerShadow;

const SHADOW_HEIGHT: f32 = 0.42;

/// Entities that weapons attach to.
#[derive(Resource)]
pub struct PlayerBody {
    pub root: Entity,
    /// Of each of `Hero::ALL`.
    pub sockets: [Sockets; Hero::ALL.len()],
}

#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    /// Seconds since the mouse last moved.
    idle: f32,
    /// How far the eye is behind the player right now.
    distance: f32,
    /// 0 for the normal view, 1 while aiming.
    aim: f32,
    /// Part of the usual distance behind a car that is free.
    drive_room: f32,
    /// Looking through a telescope, out of the player's own eyes.
    pub scoped: bool,
    /// How far the eye is over the right (1) or left (-1) shoulder.
    shoulder: f32,
    /// How far the eye has come down with a player who crouches.
    lowered: f32,
    /// In a headset one looks out of the player's own eyes,
    pub eyes: bool,
    /// and aims with the hand: the end of the barrel and where it points, in
    /// room coordinates.
    pub hand: Option<(Vec3, Vec3)>,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            // The original GameMaker camera starts at 20 degrees.
            yaw: 20.0,
            pitch: -4.0,
            idle: 10.0,
            distance: EYE_DISTANCE,
            aim: 0.0,
            drive_room: 1.0,
            scoped: false,
            shoulder: 0.0,
            lowered: 0.0,
            eyes: false,
            hand: None,
        }
    }
}

impl CameraRig {
    /// Eye and viewing direction on foot, in room coordinates.
    pub fn sight(&self, at: Vec3) -> (Vec3, Vec3) {
        if let Some(hand) = self.hand {
            return hand;
        }
        let (sin, cos) = self.pitch.to_radians().sin_cos();
        let way = (direction_vector(self.yaw) * cos).extend(sin);
        let right = direction_vector(self.yaw - 90.0) * AIM_SHOULDER * self.shoulder;
        let mut eye = at + Vec3::Z * (EYE_HEIGHT - self.lowered) - way * self.distance + right.extend(0.0);
        eye.z = eye.z.max(1.5);
        (eye, way)
    }

    pub fn kick(&mut self, degrees: f32) {
        self.pitch = (self.pitch + degrees).min(60.0);
    }
}

pub fn setup_player(mut commands: Commands, mut library: Library) {
    let mut state = PlayerState::default();
    if let Some(direction) = std::env::var("CL3_DIR").ok().and_then(|d| d.parse().ok()) {
        state.dir = direction;
    }
    let at = state.root();
    commands.insert_resource(state);
    commands.insert_resource(CameraRig::default());
    let root = commands
        .spawn((
            Player,
            Limp::default(),
            Pose {
                waist_change: 0.5,
                ..default()
            },
            Stepped::new(at),
            at,
        ))
        .id();
    if std::env::var_os("CL3_HIDE_PLAYER").is_some() {
        commands.entity(root).insert(Visibility::Hidden);
    }
    let sockets = Hero::ALL.map(|hero| {
        let still = Stepped::new(Transform::IDENTITY);
        let look = commands.spawn((Look(hero), still, ChildOf(root))).id();
        let outfit = hero.outfit(&mut library);
        let sockets = spawn_look(&mut commands, root, look, &outfit);
        hero.put_on_shoes(&mut commands, &mut library, &sockets);
        if let Some(hand) = sockets.left_hand {
            crate::arrival::give_bag(&mut commands, &mut library, hand);
        }
        sockets
    });
    for (hero, sockets) in Hero::ALL.into_iter().zip(&sockets) {
        if hero == Hero::Franky {
            // His hair leaves no room for anything.
            continue;
        }
        let head = commands
            .spawn((Head, Stepped::new(Transform::default()), ChildOf(sockets.body)))
            .id();
        for (mesh, material) in hero.head(&mut library) {
            let shape = (Mesh3d(mesh), MeshMaterial3d(material));
            commands.spawn((shape, Transform::default(), ChildOf(head)));
        }
        if let Some((mesh, fur)) = hero.tail(&mut library) {
            let at = tail_at(0.0, 0.0);
            let shape = (Mesh3d(mesh), MeshMaterial3d(fur));
            commands.spawn((PlayerTail, shape, Stepped::new(at), at, ChildOf(sockets.body)));
        }
        for (number, model) in HATS.into_iter().enumerate() {
            let [ahead, side, up] = hero.hat_offset(number + 1);
            commands.spawn((
                Headgear(number + 1),
                Mesh3d(library.part(model, [6.4; 3], [0.1 + ahead, side, up - 0.01])),
                MeshMaterial3d(library.solid(&format!("s_tex_hats_{number}"))),
                Transform::default(),
                Visibility::Hidden,
                ChildOf(head),
            ));
        }
    }
    commands.spawn((
        PlayerShadow,
        Mesh3d(library.floor([-12.0; 2], [12.0; 2])),
        MeshMaterial3d(library.blended("b_pl_shadow")),
        Stepped::new(Transform::from_xyz(0.0, SHADOW_HEIGHT, 0.0)),
        ChildOf(root),
    ));
    commands.insert_resource(PlayerBody { root, sockets });

    commands.spawn((
        FollowCamera,
        Camera3d::default(),
        Tonemapping::None,
        // For a few hundred things to draw it only costs time.
        NoIndirectDrawing,
        // There is no light in the game to sort. `None` crashes Bevy 0.19.
        ClusterConfig::Single,
        Projection::Perspective(PerspectiveProjection {
            fov: NORMAL_VIEW.to_radians(),
            near: 1.0,
            far: 6000.0,
            ..default()
        }),
        DistanceFog {
            color: Color::srgb(160.0 / 255.0, 160.0 / 255.0, 165.0 / 255.0),
            falloff: FogFalloff::Linear {
                start: 1500.0,
                end: 3000.0,
            },
            ..default()
        },
        Transform::default(),
    ));
}

fn frozen() -> bool {
    // Deterministic screenshot mode: nothing moves.
    std::env::var_os("CL3_FREEZE").is_some()
}

/// The mouse belongs to the game while it is played. The menu and other windows
/// get it back.
pub fn lock_mouse(
    dialogs: Res<Dialogs>,
    settings: Res<Settings>,
    touch: Res<Touch>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut in_menu: Local<bool>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    if touch.on || crate::in_headset() {
        // Fingers have no pointer.
        return;
    }
    let left_menu = std::mem::replace(&mut *in_menu, dialogs.menu_open()) && !*in_menu;
    let locked = cursor.grab_mode != CursorGrabMode::None;
    let mut lock = locked;
    if *in_menu || !window.focused {
        lock = false;
    } else if left_menu || settings.pad.is_some() {
        lock = true;
    } else if !locked && mouse.just_pressed(MouseButton::Left) {
        // This click only takes the mouse back; it fires nothing.
        mouse.reset(MouseButton::Left);
        lock = true;
    }
    // The menu draws a pointer of its own.
    let visible = !lock && !*in_menu;
    if lock != locked || cursor.visible != visible {
        cursor.visible = visible;
        cursor.grab_mode = if lock {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
    }
}

pub fn look_around(
    time: Res<Time>,
    motion: Res<AccumulatedMouseMotion>,
    driving: Res<DrivingState>,
    vehicles: Query<&Vehicle>,
    windows: Query<&CursorOptions, With<PrimaryWindow>>,
    dialogs: Res<Dialogs>,
    settings: Res<Settings>,
    (pad, touch): (Res<Pad>, Res<Touch>),
    mut rig: ResMut<CameraRig>,
) {
    if dialogs.map || dialogs.menu_open() || dialogs.scene || crate::in_headset() {
        return;
    }
    let locked = touch.on || windows
        .single()
        .is_ok_and(|cursor| cursor.grab_mode != CursorGrabMode::None);
    rig.idle += time.delta_secs();
    if locked && motion.delta != Vec2::ZERO && !frozen() {
        let turn = if rig.scoped { MOUSE_TURN * SCOPE_VIEW / NORMAL_VIEW } else { MOUSE_TURN };
        let turn = turn * settings.mouse as f32 / 100.0;
        rig.yaw -= motion.delta.x * turn;
        rig.pitch -= motion.delta.y * if settings.upside_down { -turn } else { turn };
        rig.idle = 0.0;
    }
    if pad.right != Vec2::ZERO && !dialogs.busy() && !frozen() {
        // Gentle near the middle, for aiming.
        let push = pad.right * pad.right.length();
        let finer = if rig.scoped { SCOPE_VIEW / NORMAL_VIEW } else { 1.0 - 0.5 * rig.aim };
        let turn = STICK_TURN * finer * settings.stick as f32 / 100.0 * time.delta_secs();
        rig.yaw -= push.x * turn;
        rig.pitch += push.y * if settings.stick_upside_down { -turn } else { turn } * 0.7;
        rig.idle = 0.0;
    }
    if let Some(vehicle) = driving.active.and_then(|active| vehicles.get(active).ok()) {
        // Once the mouse rests, the view swings back behind the moving car.
        let speed = vehicle.motion.speed();
        // The gun of a tank stays where it has been aimed.
        if speed > 1.0 && rig.idle > 0.7 && !vehicle.spec.has_cannon() {
            let goal = if vehicle.motion.forward_speed() < 0.0 {
                vehicle.motion.heading
            } else {
                vector_direction(vehicle.motion.velocity)
            };
            let ease = 1.0 - (-5.0 * time.delta_secs()).exp();
            rig.yaw += turn_between(rig.yaw, goal) * ease;
            rig.pitch += (-9.0 - rig.pitch) * ease;
        }
        rig.pitch = rig.pitch.clamp(-60.0, 8.0);
    }
    rig.pitch = rig.pitch.clamp(-80.0, 60.0);
    rig.yaw = rig.yaw.rem_euclid(360.0);
}

/// The place next to `to` that does not bring the player into anybody. Whoever
/// walks into somebody slides past; whoever is too close already gets away.
fn around_people(people: &[Vec2], here: Vec2, to: Vec2) -> Vec2 {
    let room = |person: Vec2| BODIES.min(person.distance(here));
    let mut spot = to;
    for person in people {
        if person.distance(spot) < room(*person) {
            spot = person + (spot - person).normalize_or(here - person) * room(*person);
        }
    }
    let clear = |spot: Vec2| people.iter().all(|at| at.distance(spot) > room(*at) - 0.01);
    if clear(spot) { spot } else { here }
}

/// One step away from people who stand in the player.
fn shoved_by(people: &[Vec2], here: Vec2) -> Vec2 {
    people
        .iter()
        .filter(|person| person.distance(here) < BODIES - 0.1)
        .map(|person| {
            let away = (here - person).normalize_or(Vec2::X);
            away * (BODIES - person.distance(here)).min(2.0)
        })
        .sum::<Vec2>()
        .clamp_length_max(2.0)
}

#[allow(clippy::too_many_arguments)]
pub fn walk(
    (doing, pad): (Res<Doing>, Res<Pad>),
    mut presses: ResMut<Presses>,
    rig: Res<CameraRig>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    (weapons, fists): (Res<WeaponState>, Res<Fists>),
    grapple: Res<Grapple>,
    mut progress: ResMut<Progress>,
    collision: Res<CollisionWorld>,
    vehicles: Query<(Entity, &Vehicle)>,
    (peds, actors): (Query<&Ped>, Query<&Actor>),
    settings: Option<Res<Settings>>,
    mut state: ResMut<PlayerState>,
    mut body: Query<(&mut Stepped, &mut Pose), With<Player>>,
) {
    // On the rope the hook decides where the player goes.
    if grapple.towing() {
        state.deck = None;
        return;
    }
    let jump = std::mem::take(&mut presses.jump);
    let dodge = std::mem::take(&mut presses.dodge);
    if state.let_go() || frozen() || driving.active.is_some() {
        return;
    }
    let Ok((mut stepped, mut pose)) = body.single_mut() else {
        return;
    };
    if state.limp {
        state.vel = Vec2::ZERO;
        if let Some(fall) = state.tumble {
            // Out of the sky; the body hangs on this way until near the ground.
            let fall = Tumble { steps: fall.steps + 1, ..fall };
            let (at, z) = fall.at(fall.steps);
            (state.x, state.y, state.z, state.tumble) = (at.x, at.y, z, Some(fall));
            if fall.steps >= fall.air {
                state.landed = Some((fall.height, fall.sea));
                state.tumble = None;
                if fall.sea {
                    let landed = state.landed;
                    let direction = state.dir;
                    state.dive(at, direction);
                    state.landed = landed;
                    pose.stand();
                }
            }
        }
        return;
    }
    if let Some(fall) = state.tumble {
        tumble(&mut state, &mut pose, Tumble { steps: fall.steps + 1, ..fall }, crime.alive());
        stepped.set(state.root());
        return;
    }
    if !crime.alive() {
        (state.crouched, state.roll, state.lowered) = (false, None, 0.0);
    }
    if !crime.alive() && state.waking {
        pose.stand();
        pose.step();
        stepped.set(state.root());
        return;
    }
    if !crime.alive() {
        // A limp body falls from where it is, off a car's roof too.
        let limp = settings.is_some_and(|settings| settings.ragdolls) && !collision.in_sea(state.position());
        if !limp {
            (state.deck, state.z) = (None, 0.0);
        }
        // Whoever dies in the sea floats on it.
        state.swim = None;
        state.vel = Vec2::ZERO;
        fall_dead(&mut pose, state.dying_steps);
        state.dying_steps += 1;
        stepped.set(state.root());
        return;
    }
    pose.max_change = 5.0;
    state.dying_steps = 0;

    let held = |action| doing.pressed(action) as i32 as f32;
    let forward = direction_vector(rig.yaw);
    let right = direction_vector(rig.yaw - 90.0);
    let input = (forward * (held(Action::Forward) - held(Action::Back))
        + right * (held(Action::Right) - held(Action::Left)))
    .normalize_or_zero();
    // A stick that is pushed only a little makes for a slow walk.
    let (input, pace) = if input == Vec2::ZERO && pad.left != Vec2::ZERO {
        let way = forward * pad.left.y + right * pad.left.x;
        (way.normalize_or_zero(), way.length().clamp(0.35, 1.0))
    } else {
        (input, 1.0)
    };
    let running = doing.pressed(Action::Run) && (rig.eyes || !weapons.aiming());
    if state.flying && state.x < INDOORS {
        state.deck = None;
        (state.crouched, state.roll) = (false, None);
        fly(&mut state, &doing, &rig, input * pace, running, weapons.aiming());
        if state.flight.off_the_ground() {
            fly_limbs(&state.flight, &mut pose);
        } else {
            (pose.max_change, pose.waist_change) = (5.0, 0.5);
            move_limbs(&state, &mut pose, running, false);
        }
        stepped.set(state.root());
        return;
    }
    state.flight = Flight::default();
    let swimming = state.swimming();
    let grounded = state.on_ground && !swimming;
    let striking = fists.facing().is_some();
    state.winded = state.winded.saturating_sub(1);
    // Nobody jumps out of a crouch; as in Crimelife 2, one has to get up.
    let begins = dodge || jump && state.crouched;
    if begins && grounded && !striking && state.roll.is_none() && state.winded == 0 {
        // Without a direction to go, to where the player looks.
        let way = if input == Vec2::ZERO { direction_vector(state.dir) } else { input };
        state.roll = Some(Roll { way, steps: 0 });
    }
    state.roll = state.roll.filter(|roll| grounded && roll.steps < ROLL_STEPS);
    if let Some(roll) = &mut state.roll {
        roll.steps += 1;
        state.winded = ROLL_PAUSE;
    }
    state.crouched =
        doing.pressed(Action::Crouch) && grounded && !striking && state.roll.is_none();
    if let Some(roll) = state.roll {
        state.vel = roll.velocity();
    } else if swimming {
        // Each key adds 1 to the motion, and letting go of them stops it.
        let top = if running { SWIM_RUN_SPEED } else { SWIM_SPEED * pace };
        state.vel = if input == Vec2::ZERO {
            Vec2::ZERO
        } else {
            (state.vel + input).clamp_length_max(top)
        };
    } else {
        let top = match running {
            _ if state.crouched => CROUCH_SPEED * pace,
            true => RUN_SPEED,
            false => WALK_SPEED * pace,
        };
        state.vel += input;
        state.vel *= if input == Vec2::ZERO { 0.8 } else { 0.97 };
        state.vel = state.vel.clamp_length_max(top);
        if state.vel.length() < 0.05 {
            state.vel = Vec2::ZERO;
        }
    }

    if jump && grounded && !state.crouched && state.roll.is_none() {
        state.vertical_vel = JUMP_SPEED;
        state.on_ground = false;
    }
    if !state.on_ground {
        state.z += state.vertical_vel;
        state.vertical_vel -= GRAVITY;
        if state.z <= 0.0 {
            state.z = 0.0;
            state.vertical_vel = 0.0;
            state.on_ground = true;
        }
    }

    if let Some(roll) = state.roll {
        state.dir = vector_direction(roll.way);
    } else if weapons.aiming() || rig.eyes {
        state.dir = rig.yaw;
    } else if let Some(facing) = fists.facing() {
        state.dir = facing;
    } else if state.vel != Vec2::ZERO {
        state.dir = vector_direction(state.vel);
    }

    // Only the player may cross the shorelines, into the sea and out again.
    let here = state.position();
    let stuck = solid_at(&collision, here.x, here.y, WIDTH);
    let z = state.z;
    let free = |to: Vec2| {
        (stuck || !solid_at(&collision, to.x, to.y, WIDTH))
            && !vehicles
                .iter()
                .any(|(_, vehicle)| bars(vehicle, here, to, z))
    };
    let (dx, dy) = (Vec2::new(state.vel.x, 0.0), Vec2::new(0.0, state.vel.y));
    let standing = peds.iter().filter(|ped| ped.alive() && !ped.is_companion()).map(|ped| ped.position);
    let people: Vec<Vec2> = standing
        .chain(actors.iter().filter(|actor| actor.unharmed()).map(|actor| actor.position))
        .filter(|person| person.distance(here) < 4.0 * BODIES)
        .collect();
    let mut to = [here + state.vel, here + dx, here + dy]
        .into_iter()
        .map(|to| around_people(&people, here, to))
        .find(|to| free(*to))
        .unwrap_or(here);
    state.vel = to - here;
    // Those who come too close themselves make room.
    let aside = to + shoved_by(&people, to);
    if free(aside) {
        to = aside;
    }
    // `global.playersteps`, which only counts on land.
    progress.walked += match state.vel.length() {
        _ if swimming => 0.0,
        speed if running && speed > 5.0 && !state.rolling() => 0.4,
        speed if speed > 0.5 => 0.2,
        _ => 0.0,
    };
    (state.x, state.y) = to.into();
    if to.x < INDOORS {
        let [low, high] = City::at(here).bounds();
        (state.x, state.y) = to.clamp(low, high).into();
    }

    // A slow vehicle shoves the player aside; `knock_down` is for the others.
    for (_, vehicle) in &vehicles {
        let here = state.position();
        if !vehicle.covers(here, WIDTH) || vehicle.has_deck() && vehicle.top(here) <= state.z + STEP_UP {
            continue;
        }
        let side = direction_vector(vehicle.motion.heading - 90.0);
        let offset = here - vehicle.position;
        let outwards = if offset.dot(side) < 0.0 { -side } else { side };
        let to = here + outwards * 4.0 + vehicle.motion.velocity * 0.5;
        if !solid_at(&collision, to.x, to.y, WIDTH) {
            (state.x, state.y) = to.into();
        }
    }

    if !swimming {
        stand_on_cars(&mut state, &vehicles);
    }

    // `sea_par` makes a swimmer of the player, the beach a walker again.
    let wet = collision.in_sea(state.position());
    if swimming && !wet {
        state.swim = None;
        state.z = 0.0;
    } else if !swimming && wet && state.on_ground {
        state.swim = Some(Swim::default());
    }
    let low = state.crouched || state.rolling();
    state.shifting = if low { SHIFT_STEPS } else { state.shifting.saturating_sub(1) };
    (pose.max_change, pose.waist_change) = match () {
        _ if state.rolling() => (26.0, 2.2),
        _ if state.shifting > 0 => (10.0, 1.2),
        _ => (5.0, 0.5),
    };
    if state.swimming() {
        swim_limbs(&mut state, &mut pose, running);
    } else {
        move_limbs(&state, &mut pose, running, weapons.aiming());
        fists.show(&mut pose);
    }
    state.lowered = if state.shifting > 0 { (STANDING_WAIST - pose.waist).max(0.0) } else { 0.0 };
    stepped.set(state.root());
}

/// Onto the bonnet or the roof below the player's feet, or off the edge.
fn stand_on_cars(state: &mut PlayerState, vehicles: &Query<(Entity, &Vehicle)>) {
    let at = state.position();
    // Whoever falls fast still does not fall through.
    let reaches = state.z + STEP_UP.max(-state.vertical_vel + 1.0);
    let below = deck_under(vehicles, at, reaches);
    let floor = below.map_or(0.0, |(_, _, top)| top);
    if state.on_ground {
        if floor < state.z - STEP_DOWN {
            (state.on_ground, state.vertical_vel) = (false, 0.0);
        } else {
            state.z += (floor - state.z).min(STEP_LIFT);
        }
    } else if state.vertical_vel <= 0.0 && state.z <= floor {
        state.z += (floor - state.z).min(STEP_LIFT);
        (state.on_ground, state.vertical_vel) = (true, 0.0);
    }
    state.deck = below
        .filter(|_| state.on_ground)
        .map(|(car, vehicle, _)| Deck::on(car, vehicle, at));
}

/// Whoever stands on a car goes where it goes. Runs after the cars have moved.
pub fn ride_along(
    collision: Res<CollisionWorld>,
    vehicles: Query<&Vehicle>,
    mut state: ResMut<PlayerState>,
    mut body: Query<&mut Stepped, With<Player>>,
) {
    let Some(deck) = state.deck else { return };
    let Ok(vehicle) = vehicles.get(deck.car) else {
        // It has blown up, or somebody took it away.
        state.deck = None;
        return;
    };
    let to = deck.place(vehicle);
    if to.distance(state.position()) < 0.01 || solid_at(&collision, to.x, to.y, 2.0) {
        return;
    }
    (state.x, state.y) = to.into();
    state.dir += turn_between(deck.heading, vehicle.motion.heading);
    state.deck = Some(Deck { heading: vehicle.motion.heading, ..deck });
    if let Ok(mut stepped) = body.single_mut() {
        stepped.set(state.root());
    }
}

/// Shows the dodge roll on the figure, and not on its shadow.
pub fn roll_over(
    audio: Res<GameAudio>,
    state: Res<PlayerState>,
    poses: Query<&Pose, With<Player>>,
    mut looks: Query<&mut Stepped, With<Look>>,
    mut shadows: Query<&mut Stepped, (With<PlayerShadow>, Without<Look>)>,
) {
    if state.roll.is_some_and(|roll| roll.steps == 1) {
        audio.play(Sfx::Swing);
    }
    let at = match (state.roll, poses.single()) {
        (Some(roll), Ok(pose)) => roll.turned(pose),
        _ => state.flight.turned(),
    };
    // It stays on the ground below a flyer.
    let below = if state.flying || state.limp { state.z } else { 0.0 };
    for mut shadow in &mut shadows {
        shadow.set(Transform::from_xyz(0.0, SHADOW_HEIGHT - below, 0.0));
    }
    for mut look in &mut looks {
        look.set(at);
    }
}

/// The trainer's flight: no walls, no gravity, never into the sea. It takes a
/// moment to get to full speed and to stop, and goes where the player looks.
fn fly(state: &mut PlayerState, doing: &Doing, rig: &CameraRig, input: Vec2, running: bool, aiming: bool) {
    state.swim = None;
    let height = state.z.max(0.0);
    let top = if running { FLY_RUN_SPEED } else { FLY_SPEED };
    // Up or down with the view, forwards and backwards alike.
    let off = rig.pitch - FLY_LEVEL;
    let steep = off.signum() * (off.abs() - FLY_STEEP).max(0.0);
    let ahead = input.dot(direction_vector(rig.yaw));
    let steep = if height == 0.0 { steep.max(0.0) } else { steep };
    let (rise, level) = (steep.to_radians() * ahead).sin_cos();
    // Crouching is on the same key; with a controller it is the only one.
    let sinks = doing.pressed(Action::Descend) || doing.pressed(Action::Crouch);
    let lift = match (doing.pressed(Action::Jump), sinks) {
        (true, _) => 1.0,
        (false, true) => -1.0,
        _ => 0.0,
    };
    let climb = lift * FLY_CLIMB[running as usize] + rise * input.length() * top;
    let wanted = (input * level * top).extend(climb);
    let before = state.flight.velocity;
    let share = if wanted.length() < before.length() { FLY_BRAKE } else { FLY_PUSH };
    let mut velocity = before.lerp(wanted, share);
    if wanted == Vec3::ZERO && velocity.length() < 0.15 {
        velocity = Vec3::ZERO;
    }
    // Softly down to the ground.
    velocity.z = velocity.z.max(-(FLY_LANDS[0] + height * FLY_LANDS[1]));
    state.z = (height + velocity.z).max(0.0);
    if state.z == 0.0 {
        velocity.z = 0.0;
    }
    state.on_ground = state.z == 0.0;
    state.vertical_vel = 0.0;
    state.vel = velocity.truncate();
    let goal = match () {
        _ if aiming => rig.yaw,
        _ if state.vel.length() > 0.5 => vector_direction(state.vel),
        _ => state.dir,
    };
    let turn = turn_between(state.dir, goal).clamp(-FLY_TURN, FLY_TURN);
    state.dir += turn;
    let flight = &mut state.flight;
    (flight.velocity, flight.height) = (velocity, state.z);
    flight.beat += 0.1;
    // Whoever aims stays upright, and so do feet on the ground.
    let lies = flight.off_the_ground() && !aiming;
    let haste = flight.haste();
    let slope = velocity.z.atan2(velocity.truncate().length().max(4.0)).to_degrees();
    let (lean, bank) = match lies {
        true => (FLY_LEAN * haste.sqrt() * (state.vel.length() / 6.0).min(1.0) - slope * haste, turn / FLY_TURN * FLY_BANK * haste.sqrt()),
        false => (0.0, 0.0),
    };
    flight.lean += (lean - flight.lean) * 0.2;
    flight.bank += (bank - flight.bank) * 0.2;
    let to = state.position() + state.vel;
    let [low, high] = City::at(state.position()).bounds();
    (state.x, state.y) = to.clamp(low, high).into();
}

/// Legs together behind, and the arms ahead the faster it goes.
fn fly_limbs(flight: &Flight, pose: &mut Pose) {
    let haste = flight.haste();
    let kick = (flight.beat * 1.3).sin() * 5.0;
    pose.stand();
    let hangs = 1.0 - haste;
    pose.goal[RIGHT_THIGH] = 14.0 * hangs + kick * haste;
    pose.goal[RIGHT_SHIN] = -26.0 * hangs - 4.0;
    pose.goal[LEFT_THIGH] = -4.0 * hangs - kick * haste;
    pose.goal[LEFT_SHIN] = -14.0 * hangs - 4.0;
    // One fist ahead, and both at full speed.
    let reach = |from: f32| ((haste - from) / 0.25).clamp(0.0, 1.0);
    pose.goal[RIGHT_ARM] = 16.0 + 154.0 * reach(0.15);
    pose.goal[RIGHT_FOREARM] = 24.0 - 20.0 * reach(0.15);
    pose.goal[LEFT_ARM] = 10.0 + 160.0 * reach(0.65);
    pose.goal[LEFT_FOREARM] = 24.0 - 20.0 * reach(0.65);
    (pose.max_change, pose.waist_change) = (12.0, 1.2);
    pose.step();
    (pose.forearm_roll, pose.leg_spread) = (0.0, 0.0);
}

/// `objplswiming`: the walk of the legs, both arms stroking together, the body
/// bent forwards and bobbing on the waves.
fn swim_limbs(state: &mut PlayerState, pose: &mut Pose, running: bool) {
    let speed = state.vel.length();
    if speed > 0.0 && running {
        pose.stride(&PLAYER_RUN, speed / 17.0, -speed);
    } else if speed > 0.0 {
        pose.stride(&PLAYER_WALK, speed / 10.0, -speed);
    } else {
        pose.stand();
    }
    let goal = pose.goal[RIGHT_ARM];
    let max_change = pose.max_change;
    pose.step();
    let Some(swim) = state.swim.as_mut() else { return };
    swim.stroke = approach(swim.stroke, goal, max_change);
    swim.float(&mut rand::thread_rng());
    state.z = SWIM_DEPTH + swim.bob;
    let arm = 20.0 + swim.stroke * 2.0;
    pose.rot[RIGHT_ARM] = arm;
    pose.rot[LEFT_ARM] = arm;
    pose.rot[LEFT_FOREARM] = pose.rot[RIGHT_FOREARM];
    pose.rot[LEAN] = -10.0;
    pose.forearm_roll = 0.0;
    pose.leg_spread = 0.0;
}

/// Coming down from high up hurts, and is heard.
pub fn feel_landing(
    mut state: ResMut<PlayerState>,
    mut crime: ResMut<Crime>,
    audio: Res<GameAudio>,
    mut splashes: MessageWriter<Splash>,
) {
    if state.landed.is_none() {
        return;
    }
    let Some((height, sea)) = state.landed.take().filter(|(height, sea)| *height > 0.0 || *sea) else {
        return;
    };
    if sea {
        audio.play(Sfx::HitWater);
        for turn in 0..12 {
            splashes.write(Splash(state.position() + direction_vector(turn as f32 * 30.0) * 9.0));
        }
        crime.hurt(height * SPLASH_HARM);
    } else {
        audio.play(Sfx::PedestrianRunOver);
        crime.hurt(height * FALL_HARM);
    }
}

/// Where somebody comes down whom a car throws this way: as far as there is
/// room, before the first wall.
fn thrown_to(world: &CollisionWorld, from: Vec2, way: Vec2, far: f32, taken: impl Fn(Vec2) -> bool) -> Option<Vec2> {
    (1..=(far / 6.0) as u32)
        .map(|piece| from + way * piece as f32 * 6.0)
        .take_while(|at| !solid_at(world, at.x, at.y, 7.0))
        .filter(|at| !taken(*at))
        .last()
}

/// Cars run the player down as they do everybody else: over the bonnet or
/// over the roof, and hard onto the street. Runs after the cars have moved.
#[allow(clippy::too_many_arguments)]
pub fn run_down(
    collision: Res<CollisionWorld>,
    audio: Res<GameAudio>,
    (driving, grapple): (Res<DrivingState>, Res<Grapple>),
    mut crime: ResMut<Crime>,
    mut state: ResMut<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut vehicles: Query<&mut Vehicle>,
    mut body: Query<&mut Stepped, With<Player>>,
) {
    state.spared = state.spared.saturating_sub(1);
    let here = state.position();
    let busy = driving.active.is_some() || grapple.towing() || state.held || state.flying || state.on_deck();
    if busy || state.down() || state.z >= KNOCK_REACH || state.swimming() || !crime.alive() || here.x >= INDOORS {
        return;
    }
    let hit = vehicles
        .iter()
        .filter(|vehicle| vehicle.motion.speed() > KNOCKS_DOWN && vehicle.covers(here, WIDTH))
        // Not one that already rolls away from them.
        .filter(|vehicle| (here - vehicle.position).dot(vehicle.motion.velocity) > 0.0)
        .max_by(|one, other| one.motion.speed().total_cmp(&other.motion.speed()));
    let Some((velocity, long)) = hit.map(|car| (car.motion.velocity, car.half.x)) else {
        return;
    };
    let speed = velocity.length();
    let mut rng = rand::thread_rng();
    let ahead = vector_direction(velocity);
    let far = (speed * KNOCK_FAR).clamp(48.0, 170.0);
    // Fast enough, some go over the roof and come down behind the car.
    let over = speed > 8.0 && rng.gen_bool(0.35);
    let turn = rng.gen_range(-20.0..20.0);
    let ways = if over { [ahead + 180.0 + turn * 0.4, ahead + turn] } else { [ahead + turn, ahead - turn] };
    let aside = [ahead + 60.0, ahead - 60.0, ahead + 90.0, ahead - 90.0, ahead + 180.0];
    let to = ways
        .into_iter()
        .chain(aside)
        .find_map(|way| {
            let behind = turn_between(ahead, way).abs() > 120.0;
            let far = if behind { long * 2.0 + 24.0 } else { far };
            let taken = |at: Vec2| vehicles.iter().any(|car| car.covers(at, 9.0));
            thrown_to(&collision, here, direction_vector(way), far, taken)
                .filter(|to| to.distance(here) > if behind { long } else { 20.0 })
        })
        .unwrap_or(here);
    crime.hurt(speed * KNOCK_HARM);
    audio.play(Sfx::PedestrianRunOver);
    effects.write(Effect::Blood { at: here, z: 14.0, drops: 9 });
    let sea = collision.in_sea(to);
    state.knock_down(to, speed, sea);
    if let Ok(mut stepped) = body.single_mut() {
        stepped.set(state.root());
    }
    // Whoever sits at the wheel stands on the brake.
    for mut vehicle in &mut vehicles {
        let near = vehicle.motion.velocity == velocity && vehicle.covers(here, WIDTH);
        if let (true, Driver::Autopilot(pilot)) = (near, &mut vehicle.driver) {
            pilot.wait = 45;
            pilot.speed = 0.0;
        }
    }
}

/// Lower than this the ground, walls and cars stop who falls out of the sky.
const HANGS_ABOVE: f32 = 45.0;
/// Without health the knees give way for so many steps first.
const BUCKLES: u32 = 8;

/// With ragdolls: whoever is knocked down, falls or has no health left goes
/// limp. Small things and falls into the sea stay as they were.
pub fn go_limp(
    settings: Res<Settings>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    grapple: Res<Grapple>,
    world: Res<CollisionWorld>,
    mut state: ResMut<PlayerState>,
    mut body: Query<(&mut Limp, &mut Stepped), With<Player>>,
) {
    let Ok((mut limp, mut stepped)) = body.single_mut() else { return };
    if !state.limp && !limp.stands() {
        // Something has put the player on their feet elsewhere.
        limp.cancel();
    }
    limp.may_rise = crime.alive();
    if state.limp {
        limp.guide = state.guide();
        return;
    }
    if !settings.ragdolls || driving.active.is_some() || grapple.towing() || state.held {
        return;
    }
    let here = state.position();
    let throw = if let Some(fall) = state.tumble {
        let out_of_the_sky = fall.height > 0.0;
        if fall.sea && !out_of_the_sky || fall.steps > 1 {
            return;
        }
        state.dir = fall.faced;
        let way = fall.to - fall.from;
        if out_of_the_sky {
            let rng = &mut rand::thread_rng();
            let axis = direction_vector(rng.gen_range(0.0..360.0)) * rng.gen_range(2.5..4.5);
            let velocity = gm_to_bevy([way.x, way.y, 0.0]) / fall.air as f32 * STEPS_PER_SECOND;
            Throw { velocity, spin: Vec3::new(axis.x, 0.0, axis.y), ..default() }
        } else {
            // Up and down again until there, as `Arena` has it.
            state.tumble = None;
            let up = (2.0 * GRAVITY_LIMP * fall.arc).sqrt();
            let far = way / (2.0 * up / GRAVITY_LIMP);
            Throw { velocity: gm_to_bevy([far.x, far.y, up]), trips: true, ..default() }
        }
    } else if !crime.alive() && !state.waking && !world.in_sea(here) {
        if state.dying_steps < BUCKLES && (state.z < 3.0 || state.on_deck()) {
            return;
        }
        let along = state.vel * STEPS_PER_SECOND * 0.6;
        state.deck = None;
        Throw { velocity: gm_to_bevy([along.x, along.y, 0.0]), ..default() }
    } else {
        return;
    };
    (state.crouched, state.roll, state.lowered, state.flight) = (false, None, 0.0, Flight::default());
    (state.vel, state.limp) = (Vec2::ZERO, true);
    stepped.set(state.root());
    limp.guide = state.guide();
    let stood = if throw.trips || limp.guide.is_none() { here } else { state.tumble.map_or(here, |fall| fall.to) };
    limp.fall(throw, stood, state.dir);
}

/// The player is where the body lies, until they stand again.
pub fn follow_body(
    world: Res<CollisionWorld>,
    crime: Res<Crime>,
    mut state: ResMut<PlayerState>,
    body: Query<(&Limp, &Stepped), With<Player>>,
) {
    let Ok((limp, stepped)) = body.single() else { return };
    if !state.limp {
        return;
    }
    let [x, y, z] = {
        let at = stepped.target().translation;
        [at.x, at.z, at.y]
    };
    (state.x, state.y, state.dir) = (x, y, limp.direction);
    state.beside = limp.beside;
    if state.tumble.is_none() || limp.guide.is_none() {
        state.z = z;
    }
    if limp.stands() {
        (state.limp, state.tumble, state.z, state.on_ground) = (false, None, 0.0, true);
        state.spared = state.spared.max(SPARED / 2);
    } else if limp.falls() && limp.guide.is_none() && crime.alive() && z < 10.0 && world.in_sea(Vec2::new(x, y)) {
        state.dive(Vec2::new(x, y), limp.direction);
        state.landed = Some((0.0, true));
    }
}

/// One step of a fall off a bike or out of the sky.
fn tumble(state: &mut PlayerState, pose: &mut Pose, fall: Tumble, alive: bool) {
    let steps = fall.steps;
    let (at, z) = fall.at(steps);
    (state.x, state.y) = at.into();
    state.z = z;
    state.vel = Vec2::ZERO;
    if steps == fall.air {
        state.landed = Some((fall.height, fall.sea));
        if fall.sea {
            // One comes up swimming.
            let landed = state.landed;
            state.dive(at, state.dir);
            state.landed = landed;
            pose.stand();
            return;
        }
    }
    let up = fall.air + LYING_STEPS;
    if steps == 1 {
        // Flat on the ground, as `obj_plfallendown` lies.
        pose.goal = [0.0; 9];
        pose.goal[RIGHT_THIGH] = -90.0;
        pose.goal[LEFT_THIGH] = -90.0;
        pose.goal[RIGHT_SHIN] = 0.0;
        pose.goal[LEFT_SHIN] = 0.0;
        pose.goal[LEAN] = -90.0;
        pose.max_change = 16.0;
    } else if steps == up && alive {
        pose.stand();
        pose.max_change = 12.0;
    }
    pose.step();
    state.tumble = if !alive && steps >= fall.air {
        // Whoever does not get up again stays where they are.
        state.dying_steps = 31;
        None
    } else if steps >= up + RISING_STEPS {
        None
    } else {
        Some(fall)
    };
}

/// Walk towards a place without being told to by the keys.
pub fn stroll(state: &mut PlayerState, pose: &mut Pose, stepped: &mut Stepped, goal: Vec2) {
    const PACE: f32 = 1.6;
    state.vel = (goal - state.position()).clamp_length_max(PACE);
    if state.vel.length() > 0.1 {
        state.dir = vector_direction(state.vel);
    }
    (state.x, state.y) = (state.position() + state.vel).into();
    move_limbs(state, pose, false, false);
    stepped.set(state.root());
}

fn move_limbs(state: &PlayerState, pose: &mut Pose, running: bool, aiming: bool) {
    let speed = state.vel.length();
    let moving = speed > 0.08;
    if state.rolling() {
        pose.stand();
        // Out of the ball again to land on the feet.
        let opens = state.roll.is_some_and(Roll::opens);
        pose.goal = if opens { CROUCH } else { TUCKED };
    } else if state.crouched {
        if moving {
            pose.stride(&CROUCH_WALK, speed / 10.0, CROUCH_LEAN - speed);
        } else {
            pose.phase = 0.5;
            pose.goal = CROUCH;
            pose.goal[LEAN] = CROUCH_LEAN;
        }
        if aiming {
            // The gun is held level.
            pose.goal[LEAN] = 0.0;
        }
    } else if moving && running {
        pose.stride(&PLAYER_RUN, speed / 17.0, -speed);
    } else if moving {
        pose.stride(&PLAYER_WALK, speed / 10.0, -speed);
    } else {
        pose.stand();
    }
    if !state.on_ground {
        let z = state.z;
        pose.goal = [
            40.0 + z,
            -70.0 - z,
            z,
            -50.0 - z,
            10.0 + z / 2.0,
            60.0 + z / 2.0,
            55.0 + z / 2.0,
            40.0 + z / 2.0,
            pose.goal[LEAN],
        ];
    }
    pose.step();
    // `fkxrot`: the forearms roll with the lean of the body.
    let roll = -pose.rot[LEAN] * 1.25;
    let upright = state.shifting == 0;
    pose.forearm_roll = if moving && upright && roll <= 24.0 { roll } else { 0.0 };
    pose.leg_spread = if moving && running && upright { 3.0 } else { 0.0 };
}

pub(crate) fn blocked_at(collision: &CollisionWorld, x: f32, y: f32, radius: f32) -> bool {
    around(collision, x, y, radius, |x, y| collision.blocked(x, y))
}

/// The same for the player, who is not kept off the water by the shoreline.
pub(crate) fn solid_at(collision: &CollisionWorld, x: f32, y: f32, radius: f32) -> bool {
    around(collision, x, y, radius, |x, y| collision.solid(x, y))
}

fn around(
    collision: &CollisionWorld,
    x: f32,
    y: f32,
    radius: f32,
    wall: impl Fn(f32, f32) -> bool,
) -> bool {
    let at = Vec2::new(x, y);
    let mut standing = collision.posts.iter().filter(|post| post.standing);
    if wall(x, y) || standing.any(|post| post.at.distance(at) < post.radius + radius) {
        return true;
    }
    (0..8).any(|i| {
        let a = i as f32 / 8.0 * PI * 2.0;
        wall(x + a.cos() * radius, y + a.sin() * radius)
    })
}

#[allow(clippy::type_complexity)]
pub fn camera_follow(
    time: Res<Time>,
    mut rig: ResMut<CameraRig>,
    driving: Res<DrivingState>,
    (weapons, state): (Res<WeaponState>, Res<PlayerState>),
    collision: Res<CollisionWorld>,
    vehicles: Query<(&Vehicle, &Transform), (Without<FollowCamera>, Without<Player>)>,
    player: Query<&Transform, (With<Player>, Without<FollowCamera>)>,
    mut camera: Query<(&mut Transform, &mut Projection), With<FollowCamera>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let ease = 1.0 - (-12.0 * time.delta_secs()).exp();
    let aiming = weapons.sighting() && driving.active.is_none();
    rig.aim += (aiming as i32 as f32 - rig.aim) * ease;
    let lowered = if driving.active.is_some() { 0.0 } else { state.lowered() };
    rig.lowered += (lowered - rig.lowered) * ease;

    rig.scoped = false;
    let mut view = NORMAL_VIEW + (AIM_VIEW - NORMAL_VIEW) * rig.aim;
    if let Some((vehicle, at)) = driving.active.and_then(|active| vehicles.get(active).ok()) {
        let tall = vehicle.spec.is_tall();
        let (distance, height) = match () {
            _ if vehicle.spec.flies() => (230.0, 60.0),
            _ if tall => (200.0, 42.0),
            _ => (110.0, 24.0),
        };
        let (sin, cos) = rig.pitch.to_radians().sin_cos();
        let way = gm_to_bevy((direction_vector(rig.yaw) * cos).extend(sin).to_array());
        let target = at.translation + Vec3::Y * height;
        // Stay out of buildings, looking down on the car if there is little room.
        const PIECES: i32 = 16;
        let free = (1..=PIECES)
            .find(|piece| {
                let point = target - way * distance * *piece as f32 / PIECES as f32;
                let flat = Vec2::new(point.x, point.z);
                // A helicopter is watched over the roofs it flies over.
                collision.in_building(flat) && collision.height_at(flat) > point.y
            })
            .map_or(1.0, |piece| ((piece - 2) as f32 / PIECES as f32).max(0.3));
        rig.drive_room = free.min(rig.drive_room + (free - rig.drive_room) * ease);
        let mut eye = target - way * distance * rig.drive_room;
        eye.y = eye.y.max(6.0) + (1.0 - rig.drive_room) * 40.0;
        *transform = Transform::from_translation(eye).looking_at(target + way * 20.0, Vec3::Y);
        // Speed opens the view a little.
        view += 10.0 * (driving.speed / 15.0).min(1.0);
    } else if let Ok(player) = player.single() {
        let at = player.translation;
        // A swimmer is watched from a little above the water.
        let at = Vec3::new(at.x, at.z, at.y.max(SWIM_WATCH));
        // Come closer rather than look at the player through a wall or a car.
        const PIECES: i32 = 16;
        let before = rig.distance.max(0.0);
        rig.distance = EYE_DISTANCE;
        rig.shoulder = 0.0;
        let (eye, _) = rig.sight(at);
        let pivot = at + Vec3::Z * (EYE_HEIGHT - rig.lowered);
        let hidden = |point: Vec3| {
            collision.hides(point)
                || vehicles.iter().any(|(vehicle, _)| {
                    point.z < vehicle.roof + 2.0 && vehicle.covers(point.truncate(), 3.0)
                })
        };
        let free = (1..=PIECES)
            .find(|piece| hidden(pivot.lerp(eye, *piece as f32 / PIECES as f32)))
            .map_or(EYE_DISTANCE, |piece| {
                (EYE_DISTANCE * (piece - 1) as f32 / PIECES as f32).max(12.0)
            });
        // Closer at once, back out gently.
        rig.distance = free.min(before + (free - before) * ease);
        // While aiming, or with little room behind the player, look over a
        // shoulder: the right one if nothing is in the way there.
        let shoulder = rig.aim.max(1.0 - rig.distance / EYE_DISTANCE);
        for side in [shoulder, -shoulder, 0.0] {
            rig.shoulder = side;
            if !hidden(rig.sight(at).0) {
                break;
            }
        }
        view += FLY_VIEW * state.flight.haste();
        rig.scoped = weapons.scoped();
        if rig.scoped {
            (rig.distance, rig.shoulder) = (-SCOPE_REACH, 0.0);
            view = SCOPE_VIEW;
        }
        let (eye, way) = rig.sight(at);
        let eye = gm_to_bevy(eye.to_array());
        *transform = Transform::from_translation(eye)
            .looking_at(eye + gm_to_bevy(way.to_array()), Vec3::Y);
    }
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = view.to_radians();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn being_held_lasts_one_step() {
        let mut state = PlayerState::default();
        assert!(!state.let_go());
        state.hold(Vec2::new(10.0, 20.0), 90.0);
        assert!(state.let_go(), "held in this step");
        assert!(!state.let_go(), "free to walk in the next");
    }

    #[test]
    fn a_thrown_rider_lands_lies_and_gets_up() {
        let (from, to) = (Vec2::new(100.0, 100.0), Vec2::new(160.0, 100.0));
        let mut state = PlayerState::default();
        let mut pose = Pose::default();
        state.throw(from, to, 0.0);
        assert!(state.down());
        let mut highest: f32 = 0.0;
        for steps in 1..=FLIGHT_STEPS + LYING_STEPS + RISING_STEPS {
            assert!(state.down(), "still down at {steps}");
            let fall = Tumble { steps, ..state.tumble.unwrap() };
            tumble(&mut state, &mut pose, fall, true);
            highest = highest.max(state.z);
            if steps == FLIGHT_STEPS + LYING_STEPS - 1 {
                assert!(pose.rot[LEAN] < -80.0, "lies flat");
            }
        }
        assert!(!state.down());
        assert_eq!((state.position(), state.z), (to, 0.0));
        assert!(highest > 15.0 && highest <= FLIGHT_HEIGHT);

        // Who dies of the fall stays down.
        let mut state = PlayerState::default();
        state.throw(from, to, 0.0);
        for steps in 1..=FLIGHT_STEPS {
            let fall = Tumble { steps, ..state.tumble.unwrap() };
            tumble(&mut state, &mut pose, fall, false);
        }
        assert!(!state.down() && state.dying_steps > 30 && state.position() == to);
    }

    #[test]
    fn out_of_the_sky_one_falls_past_the_houses_to_the_ground() {
        // Beside and above all kinds of houses, and over the sea.
        let towns = [
            (crate::world::town_collision(), Vec2::new(3000.0, 3000.0)),
            (crate::torina::collision(), City::Torina.bounds()[0] + 2000.0),
        ];
        let mut falls = 0;
        for (world, corner) in &towns {
            for number in 0..300 {
                let from = corner + Vec2::new((number % 20) as f32 * 311.0, (number / 20) as f32 * 443.0);
                let height = roof(world, from) + 60.0;
                let mut state = PlayerState::default();
                state.fall(world, from, height, 90.0, |_| false);
                assert_eq!((state.position(), state.z), (from, height));
                let fall = state.tumble.unwrap();
                assert!(!solid_at(world, fall.to.x, fall.to.y, 7.0), "{from} into {}", fall.to);
                assert!(fall.is_clear(world), "{from} to {}", fall.to);
                let mut pose = Pose::default();
                let mut steps = 0;
                while state.down() {
                    steps += 1;
                    assert!(steps < 200);
                    tumble(&mut state, &mut pose, Tumble { steps, ..fall }, true);
                }
                assert_eq!(state.landed, Some((height, fall.sea)));
                assert_eq!(state.position(), fall.to);
                assert_eq!(state.swimming(), fall.sea);
                assert!(fall.sea || state.z == 0.0);
                falls += 1;
            }
        }
        assert_eq!(falls, 600);
    }

    #[test]
    fn nobody_walks_through_people() {
        let people = [Vec2::new(40.0, 0.5), Vec2::new(40.0, 25.0)];
        let nearest = |at: Vec2| {
            people.iter().map(|person| person.distance(at)).fold(f32::INFINITY, f32::min)
        };
        for angle in -30..30 {
            let way = direction_vector(angle as f32) * 6.0;
            let mut here = Vec2::ZERO;
            for _ in 0..40 {
                let to = around_people(&people, here, here + way);
                assert!(to.distance(here) < 14.0 && nearest(to) > BODIES - 0.02, "{angle}: {to}");
                here = to;
            }
        }
        // A little to the side of somebody one slides past.
        let mut here = Vec2::new(0.0, -3.0);
        for _ in 0..60 {
            here = around_people(&people[..1], here, here + Vec2::new(5.0, 0.0));
        }
        assert!(here.x > 60.0, "{here}");

        // Whoever is in somebody else gets out, by walking or by standing still.
        let inside = people[0] + Vec2::new(3.0, 0.0);
        let out = around_people(&people[..1], inside, inside + Vec2::new(6.0, 0.0));
        assert_eq!(out, inside + Vec2::new(6.0, 0.0));
        let mut here = people[0];
        for _ in 0..10 {
            here += shoved_by(&people[..1], here);
        }
        assert!(nearest(here) > BODIES - 0.2);
    }

    /// The player alone in Seaside City, walking where the camera looks.
    fn walker(at: Vec2, yaw: f32) -> App {
        let mut app = App::new();
        let mut state = PlayerState::default();
        state.place(at, yaw);
        app.insert_resource(state)
            .insert_resource(CameraRig { yaw, ..default() })
            .insert_resource(crate::world::town_collision())
            .init_resource::<Doing>()
            .init_resource::<Pad>()
            .init_resource::<Presses>()
            .init_resource::<Crime>()
            .init_resource::<DrivingState>()
            .init_resource::<WeaponState>()
            .init_resource::<Fists>()
            .init_resource::<Grapple>()
            .init_resource::<Progress>()
            .add_systems(Update, walk);
        let root = state_root(&app);
        app.world_mut().spawn((Player, Pose::default(), Stepped::new(root), root));
        app
    }

    fn state_root(app: &App) -> Transform {
        app.world().resource::<PlayerState>().root()
    }

    fn steps(app: &mut App, count: usize) -> &PlayerState {
        for _ in 0..count {
            app.update();
        }
        app.world().resource::<PlayerState>()
    }

    #[test]
    fn a_flyer_neither_swims_nor_boards() {
        // Over the beach and out over the sea, rising.
        let mut app = walker(Vec2::new(6000.0, 9600.0), 270.0);
        app.world_mut().resource_mut::<PlayerState>().flying = true;
        let mut doing = app.world_mut().resource_mut::<Doing>();
        doing.press(Action::Forward);
        doing.press(Action::Jump);
        let before = app.world().resource::<PlayerState>().y;
        let state = steps(&mut app, 1);
        assert!(state.y - before < FLY_SPEED / 2.0, "it begins gently");
        let state = steps(&mut app, 30);
        assert!(!state.swimming() && state.y > 9800.0, "{}", state.y);
        assert!((140.0..220.0).contains(&state.z), "{}", state.z);
        assert!(state.out_of_reach());
        // Stops in the air without a key, and stays there.
        app.world_mut().resource_mut::<Doing>().reset_all();
        let stopped = steps(&mut app, 40).position().extend(app.world().resource::<PlayerState>().z);
        let state = steps(&mut app, 40);
        assert_eq!(state.position().extend(state.z), stopped);
        assert!(stopped.z > 150.0);
        // Straight through a wall.
        let world = crate::world::town_collision();
        let start = Vec2::new(4200.0, 6500.0);
        let wall = (1..400).map(|step| start + Vec2::X * step as f32 * 10.0)
            .find(|at| world.solid(at.x, at.y)).unwrap();
        let mut app = walker(wall - Vec2::X * 30.0, 0.0);
        app.world_mut().resource_mut::<PlayerState>().flying = true;
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        assert!(steps(&mut app, 20).x > wall.x + 50.0, "it went through");
        assert_eq!(app.world().resource::<PlayerState>().z, 0.0, "the usual view leads neither up nor down");
        // Down again with the descend key, and flying stays on when placed.
        let mut doing = app.world_mut().resource_mut::<Doing>();
        doing.release(Action::Forward);
        doing.press(Action::Descend);
        app.world_mut().resource_mut::<PlayerState>().z = 200.0;
        let mut last = 200.0;
        let mut landed = 0.0;
        for _ in 0..90 {
            let z = steps(&mut app, 1).z;
            if z == 0.0 && last > 0.0 {
                landed = last;
            }
            last = z;
        }
        assert!(last == 0.0 && landed < 4.0, "it lands softly: {landed}");
        // Up and down where the player looks.
        for (pitch, up) in [(40.0, true), (-50.0, false)] {
            app.world_mut().resource_mut::<PlayerState>().z = 300.0;
            app.world_mut().resource_mut::<CameraRig>().pitch = pitch;
            let mut doing = app.world_mut().resource_mut::<Doing>();
            doing.reset_all();
            doing.press(Action::Forward);
            let state = steps(&mut app, 25);
            assert!(if up { state.z > 380.0 } else { state.z < 220.0 }, "{pitch}: {}", state.z);
        }
        let mut state = PlayerState { flying: true, ..default() };
        state.place(Vec2::ZERO, 0.0);
        assert!(state.flying);
    }

    #[test]
    fn walking_into_the_sea_starts_a_swim() {
        // South of the town the beach runs down to the sea at y 9685.
        let mut app = walker(Vec2::new(6000.0, 9600.0), 270.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        let state = steps(&mut app, 50);
        assert!(state.swimming() && state.y > 9700.0, "{}", state.y);
        assert!((SWIM_DEPTH - BOBBING - 0.4..SWIM_DEPTH + BOBBING + 0.4).contains(&state.z));
        // Back to the beach, and on foot again.
        app.world_mut().resource_mut::<CameraRig>().yaw = 90.0;
        let state = steps(&mut app, 50);
        assert!(!state.swimming() && state.z == 0.0 && state.y < 9685.0, "{}", state.y);
    }

    #[test]
    fn a_swimmer_is_as_fast_as_the_original() {
        let mut app = walker(Vec2::new(6000.0, 9800.0), 180.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        assert!(steps(&mut app, 1).swimming());
        assert!((steps(&mut app, 5).vel.length() - SWIM_SPEED).abs() < 0.001);
        app.world_mut().resource_mut::<Doing>().press(Action::Run);
        assert!((steps(&mut app, 5).vel.length() - SWIM_RUN_SPEED).abs() < 0.001);
        let mut doing = app.world_mut().resource_mut::<Doing>();
        doing.release(Action::Forward);
        doing.release(Action::Run);
        let state = steps(&mut app, 1);
        assert!(state.vel == Vec2::ZERO && state.swimming());
        // No jumping out of the water.
        app.world_mut().resource_mut::<Presses>().jump = true;
        assert!(steps(&mut app, 3).z < SWIM_DEPTH + BOBBING + 0.4);
    }

    #[test]
    fn a_swimmer_strokes_with_both_arms() {
        let mut app = walker(Vec2::new(6000.0, 9800.0), 180.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        let (mut lowest, mut highest) = (f32::MAX, f32::MIN);
        for _ in 0..90 {
            app.update();
            let mut poses = app.world_mut().query::<&Pose>();
            let pose = poses.single(app.world()).unwrap();
            assert_eq!(pose.rot[RIGHT_ARM], pose.rot[LEFT_ARM]);
            assert_eq!(pose.rot[RIGHT_FOREARM], pose.rot[LEFT_FOREARM]);
            assert_eq!(pose.rot[LEAN], -10.0);
            lowest = lowest.min(pose.rot[RIGHT_ARM]);
            highest = highest.max(pose.rot[RIGHT_ARM]);
        }
        // `20 + rot5 * 2`, with `rot5` swinging by 25 either way.
        assert!(lowest < -20.0 && highest > 60.0, "{lowest} to {highest}");
    }

    #[test]
    fn the_swimmer_bobs_within_two() {
        let mut swim = Swim::default();
        let mut rng = rand::thread_rng();
        let (mut lowest, mut highest) = (0.0f32, 0.0f32);
        for _ in 0..2000 {
            swim.float(&mut rng);
            lowest = lowest.min(swim.bob);
            highest = highest.max(swim.bob);
        }
        assert!(lowest < -1.9 && lowest >= -2.4 && highest > 1.9 && highest <= 2.4);
    }

    #[test]
    fn the_view_is_behind_the_player_and_never_underground() {
        let mut rig = CameraRig {
            yaw: 90.0,
            pitch: 0.0,
            ..default()
        };
        let (eye, way) = rig.sight(Vec3::ZERO);
        // Looking north, which is -y, from the south.
        assert!(way.y < -0.99 && (eye.y - EYE_DISTANCE).abs() < 0.01);
        rig.pitch = 60.0;
        assert!(rig.sight(Vec3::ZERO).0.z >= 1.5);
        rig.shoulder = 1.0;
        rig.pitch = 0.0;
        assert!(rig.sight(Vec3::ZERO).0.x > 9.0, "over the right shoulder");
    }

    /// Thrown by a car, one comes down where nothing is and gets up again.
    #[test]
    fn who_is_run_down_flies_and_gets_up_again() {
        let mut state = PlayerState::default();
        let from = Vec2::new(4500.0, 9500.0);
        let world = crate::world::town_collision();
        for speed in [KNOCKS_DOWN, 6.5, 12.5, 20.0] {
            state.place(from, 0.0);
            let to = thrown_to(&world, from, Vec2::X, speed * KNOCK_FAR, |_| false).unwrap();
            assert!(to.x > from.x + 40.0);
            state.knock_down(to, speed, false);
            assert!(!state.fair_game());
            let mut pose = Pose::default();
            let (mut highest, mut steps) = (0.0f32, 0);
            while let Some(fall) = state.tumble {
                tumble(&mut state, &mut pose, Tumble { steps: fall.steps + 1, ..fall }, true);
                highest = highest.max(state.z);
                steps += 1;
                assert!(steps < 90);
            }
            assert!(highest > 13.0, "{highest}");
            assert_eq!((state.position(), state.z), (to, 0.0));
        }
        // Not through a wall.
        let wall = (0..400)
            .map(|step| from + Vec2::new(0.0, -(step as f32) * 10.0))
            .find(|at| solid_at(&world, at.x, at.y, 7.0))
            .expect("a wall somewhere to the north");
        let near = wall + Vec2::new(0.0, 40.0);
        let to = thrown_to(&world, near, Vec2::NEG_Y, 170.0, |_| false);
        assert!(to.is_none_or(|to| to.y > wall.y && !solid_at(&world, to.x, to.y, 7.0)));
    }

    /// Open ground in Seaside City with nobody about.
    const OPEN: Vec2 = Vec2::new(SPAWN_X, SPAWN_Y);

    fn pose(app: &mut App) -> [f32; 2] {
        let mut poses = app.world_mut().query_filtered::<&Pose, With<Player>>();
        let pose = poses.single(app.world()).unwrap();
        [pose.waist, pose.rot[LEAN]]
    }

    #[test]
    fn crouching_is_low_and_slow_and_ends_with_the_key() {
        let mut app = walker(OPEN, 0.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Crouch);
        let state = steps(&mut app, 20);
        assert!(state.crouching() && state.height() < 36.0 && state.chest().z < 20.0);
        assert!(state.lowered() > 3.0, "{}", state.lowered());
        let [waist, lean] = pose(&mut app);
        assert!(waist < STANDING_WAIST - 3.0 && lean == CROUCH_LEAN, "{waist} {lean}");
        // Neither running nor jumping while down there.
        for action in [Action::Forward, Action::Run] {
            app.world_mut().resource_mut::<Doing>().press(action);
        }
        let state = steps(&mut app, 20);
        assert!((1.8..2.0).contains(&state.vel.length()), "{}", state.vel);
        app.world_mut().resource_mut::<Doing>().release(Action::Crouch);
        let state = steps(&mut app, 25);
        assert!(!state.crouching() && state.lowered() == 0.0 && state.vel.length() > 5.0);
        assert!(pose(&mut app)[0] > 10.0);
    }

    #[test]
    fn a_roll_goes_where_the_keys_say_and_nothing_hits_meanwhile() {
        let mut app = walker(OPEN, 0.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Left);
        app.world_mut().resource_mut::<Presses>().dodge = true;
        let state = steps(&mut app, 1);
        assert!(state.rolling() && state.dodging() && state.dir == 90.0);
        // A second press during it does nothing.
        app.world_mut().resource_mut::<Presses>().dodge = true;
        let state = steps(&mut app, DODGE_STEPS as usize);
        assert!(state.rolling() && !state.dodging());
        app.world_mut().resource_mut::<Doing>().release(Action::Left);
        let state = steps(&mut app, (ROLL_STEPS - DODGE_STEPS) as usize);
        assert!(!state.rolling() && state.z == 0.0);
        let far = OPEN.y - state.y;
        assert!((85.0..130.0).contains(&far) && (state.x - OPEN.x).abs() < 1.0, "{far}");
        // Not again at once, but after a moment.
        app.world_mut().resource_mut::<Presses>().dodge = true;
        assert!(!steps(&mut app, 1).rolling());
        steps(&mut app, ROLL_PAUSE as usize);
        app.world_mut().resource_mut::<Presses>().dodge = true;
        assert!(steps(&mut app, 1).rolling());
    }

    #[test]
    fn jumping_out_of_a_crouch_is_a_roll() {
        let mut app = walker(OPEN, 0.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Crouch);
        steps(&mut app, 5);
        app.world_mut().resource_mut::<Presses>().jump = true;
        let state = steps(&mut app, 1);
        assert!(state.rolling() && state.z == 0.0);
        // Still held, one is down again afterwards.
        assert!(steps(&mut app, ROLL_STEPS as usize).crouching());
    }

    #[test]
    fn nobody_rolls_through_a_wall_or_after_death() {
        let world = crate::world::town_collision();
        for yaw in (0..360).step_by(45) {
            let mut app = walker(OPEN, yaw as f32);
            for _ in 0..12 {
                app.world_mut().resource_mut::<Presses>().dodge = true;
                app.world_mut().resource_mut::<Doing>().press(Action::Forward);
                for _ in 0..ROLL_STEPS + ROLL_PAUSE {
                    let state = steps(&mut app, 1);
                    assert!(!solid_at(&world, state.x, state.y, WIDTH), "{}", state.position());
                }
            }
        }
        let mut app = walker(OPEN, 0.0);
        app.world_mut().resource_mut::<Presses>().dodge = true;
        steps(&mut app, 3);
        app.world_mut().resource_mut::<Crime>().hurt(500.0);
        let state = steps(&mut app, 1);
        assert!(!state.rolling() && !state.crouching() && state.lowered() == 0.0);
    }

    #[test]
    fn the_figure_turns_once_and_stays_on_the_ground() {
        let mut app = walker(OPEN, 0.0);
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        app.world_mut().resource_mut::<Presses>().dodge = true;
        let (mut turned, mut last) = (0.0, Transform::IDENTITY);
        for step in 1..=ROLL_STEPS {
            steps(&mut app, 1);
            let roll = app.world().resource::<PlayerState>().roll.unwrap();
            let mut poses = app.world_mut().query_filtered::<&Pose, With<Player>>();
            let pose = poses.single(app.world()).unwrap();
            let at = roll.turned(pose);
            let low = pose.lowest(at);
            // Crimelife 2's crouch puts the toes of one foot down that far.
            let most = if (4..12).contains(&step) { 0.01 } else { 4.0 };
            assert!(low.abs() <= most, "{low} in step {step}");
            let turn = last.rotation.angle_between(at.rotation);
            assert!(turn < 0.8, "it would be shown the wrong way round");
            assert!((at.translation - last.translation).length() < 13.0, "{step}");
            turned += turn;
            last = at;
        }
        assert!((turned - 2.0 * PI).abs() < 0.01, "{turned}");
        assert!(last.translation.length() < 0.01);
        // Standing and walking, the feet are where the ground is.
        assert!(Pose::default().lowest(Transform::IDENTITY).abs() < 0.1);
    }

    /// A Mustang across the way of a player who walks along y, its bonnet to
    /// the right.
    fn beside_a_car() -> (App, Entity) {
        let mut app = walker(OPEN, 90.0);
        let car = crate::vehicles::parked(&crate::vehicles::MUSTANG, OPEN - Vec2::new(0.0, 40.0), 0.0);
        let car = app.world_mut().spawn(car).id();
        app.add_systems(Update, ride_along.after(walk));
        (app, car)
    }

    #[test]
    fn a_car_is_in_the_way_until_one_jumps() {
        let (mut app, _) = beside_a_car();
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        let state = steps(&mut app, 60);
        assert!(state.y > OPEN.y - 26.0 && state.z == 0.0, "walked to {}", state.y);
        assert!(!state.on_deck());
        // Up onto the roof, and there to stay.
        app.world_mut().resource_mut::<Presses>().jump = true;
        let mut stood = 0;
        for _ in 0..30 {
            let state = steps(&mut app, 1);
            if state.on_deck() {
                stood += 1;
                if stood > 2 {
                    assert!(state.z > 20.0, "{}", state.z);
                    app.world_mut().resource_mut::<Doing>().release(Action::Forward);
                }
            }
        }
        let state = steps(&mut app, 60);
        assert!(state.on_deck() && state.on_ground && state.z > 20.0 && !state.out_of_reach());
        // And down again on the other side.
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        let state = steps(&mut app, 40);
        assert!(!state.on_deck() && state.z == 0.0 && state.y < OPEN.y - 60.0, "{} {}", state.y, state.z);
    }

    #[test]
    fn one_walks_from_the_bonnet_onto_the_roof_and_off_the_boot() {
        let (mut app, car) = beside_a_car();
        let (half, at) = {
            let car = app.world().get::<Vehicle>(car).unwrap();
            (car.half.x, car.position)
        };
        let mut state = app.world_mut().resource_mut::<PlayerState>();
        state.place(at + Vec2::new(half - 6.0, 0.0), 180.0);
        state.z = 17.0;
        app.world_mut().resource_mut::<CameraRig>().yaw = 180.0;
        app.world_mut().resource_mut::<Doing>().press(Action::Forward);
        let mut highest = 0.0f32;
        for _ in 0..90 {
            let state = steps(&mut app, 1);
            highest = highest.max(state.z);
            let inside = state.x > at.x - half && state.x < at.x + half;
            assert!(!inside || state.z > 11.0, "{} at {}", state.z, state.x - at.x);
        }
        assert!((22.0..26.0).contains(&highest), "{highest}");
        let state = steps(&mut app, 1);
        assert!(state.z == 0.0 && state.x < at.x - half);
    }

    #[test]
    fn who_stands_on_a_car_rides_along() {
        let (mut app, car) = beside_a_car();
        let at = app.world().get::<Vehicle>(car).unwrap().position;
        let mut state = app.world_mut().resource_mut::<PlayerState>();
        state.place(at + Vec2::new(-5.0, 3.0), 0.0);
        state.z = 23.0;
        steps(&mut app, 3);
        let drive = |mut cars: Query<&mut Vehicle>| {
            for mut car in &mut cars {
                car.position.x += 3.0;
                car.motion.heading += 1.0;
                car.motion.velocity = Vec2::new(3.0, 0.0);
            }
        };
        app.add_systems(Update, drive.after(walk).before(ride_along));
        for step in 1..=40 {
            steps(&mut app, 1);
            let far = app.world().get::<Vehicle>(car).unwrap().position;
            let state = app.world().resource::<PlayerState>();
            assert!(state.on_deck() && !state.fair_game(), "step {step}");
            assert!((state.position().distance(far) - 34f32.sqrt()).abs() < 0.2);
        }
        assert!((app.world().resource::<PlayerState>().dir - 40.0).abs() < 0.5);
        // The car is gone from under the player.
        app.world_mut().entity_mut(car).despawn();
        let state = steps(&mut app, 25);
        assert!(!state.on_deck() && state.z == 0.0);
    }

    #[test]
    fn a_bike_is_no_place_to_stand_and_a_van_is_too_high() {
        for spec in [&crate::vehicles::CROSSBIKE, &crate::vehicles::BOX_TRUCK] {
            let mut app = walker(OPEN, 90.0);
            app.world_mut().spawn(crate::vehicles::parked(spec, OPEN - Vec2::new(0.0, 50.0), 0.0));
            app.world_mut().resource_mut::<Doing>().press(Action::Forward);
            for step in 0..90 {
                app.world_mut().resource_mut::<Presses>().jump = step % 40 == 20;
                assert!(!steps(&mut app, 1).on_deck(), "{}", spec.name);
            }
        }
    }
}
