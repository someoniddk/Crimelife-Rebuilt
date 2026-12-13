//! The player on foot, and the camera.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use std::f32::consts::PI;

use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::grapple::{Grapple, GrapplePart};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::fall_dead;
use crate::pad::Pad;
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::progress::Progress;
use crate::rig::{
    figure_at, spawn_figure, Outfit, Pose, Sockets, LEAN, PLAYER_RUN, PLAYER_WALK,
};
use crate::settings::Settings;
use crate::steps::{Presses, Stepped};
use crate::vehicles::{DrivingState, Rider, Vehicle};
use crate::weapons::WeaponState;
use crate::world::{CollisionWorld, INDOORS};

pub const SPAWN_X: f32 = 3881.0;
pub const SPAWN_Y: f32 = 6352.0;

const WALK_SPEED: f32 = 3.0;
const RUN_SPEED: f32 = 6.0;
const JUMP_SPEED: f32 = 4.0;
const GRAVITY: f32 = 0.5;
const WIDTH: f32 = 5.0;

/// Degrees the view turns per pixel of mouse movement.
const MOUSE_TURN: f32 = 1.0 / 12.0;
/// Degrees per second with the stick of a controller pushed all the way.
const STICK_TURN: f32 = 190.0;
const EYE_HEIGHT: f32 = 32.0;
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
        }
    }
}

impl PlayerState {
    pub fn position(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    /// Where the police aim, in room coordinates.
    pub fn chest(&self) -> Vec3 {
        let height = if self.driving { 14.0 } else { 20.0 };
        Vec3::new(self.x, self.y, self.z + height)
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
            ..default()
        };
    }

    /// Stand somewhere after having died.
    pub fn wake(&mut self, position: Vec2, direction: f32) {
        self.place(position, direction);
        self.waking = true;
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

/// A part of the player's figure that shows clothes from the wardrobe.
#[derive(Component, Clone, Copy)]
pub enum Cloth {
    Torso = 0,
    Legs = 1,
}

/// A hat or glasses, with its number in the wardrobe.
#[derive(Component)]
pub struct Headgear(pub usize);

/// Models and texture numbers of the hats and glasses, in wardrobe order.
pub const HATS: [&str; 4] = ["hat1", "hat2", "glasses1", "spikes"];

/// Carries what the player wears on the head. The head of an aiming body is
/// part of that body, so this has to move along with it.
#[derive(Component)]
pub struct Head;

#[derive(Component)]
pub struct FollowCamera;

/// Entities that weapons attach to.
#[derive(Resource)]
pub struct PlayerBody {
    pub root: Entity,
    pub sockets: Sockets,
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
        }
    }
}

impl CameraRig {
    /// Eye and viewing direction on foot, in room coordinates.
    pub fn sight(&self, at: Vec3) -> (Vec3, Vec3) {
        let (sin, cos) = self.pitch.to_radians().sin_cos();
        let way = (direction_vector(self.yaw) * cos).extend(sin);
        let right = direction_vector(self.yaw - 90.0) * AIM_SHOULDER * self.shoulder;
        let mut eye = at + Vec3::Z * EYE_HEIGHT - way * self.distance + right.extend(0.0);
        eye.z = eye.z.max(1.5);
        (eye, way)
    }

    pub fn kick(&mut self, degrees: f32) {
        self.pitch = (self.pitch + degrees).min(60.0);
    }
}

pub fn setup_player(mut commands: Commands, mut library: Library) {
    let body = library.solid("s_tex_plbody_0");
    let legs = library.solid("s_tex_pllegs_0");
    const S: f32 = 6.4;
    let mut part = |model: &str, height: f32, offset: [f32; 3], material: &Handle<_>| {
        (library.part(model, [S, S, height], offset), material.clone())
    };
    let outfit = Outfit {
        torso: ["body0", "body1", "body2"]
            .map(|model| part(model, S, [0.1, 0.0, 0.0], &body))
            .to_vec(),
        pelvis: vec![part("lowbody", S, [0.1, 0.0, -0.04], &legs)],
        arms: [
            Some(part("ruparm", 6.6, [0.0, 0.7, 0.0], &body)),
            Some(part("luparm", 6.6, [0.0, -0.7, 0.0], &body)),
        ],
        forearms: [
            Some(part("rlowarm", 5.6, [-0.04, 0.81, 0.05], &body)),
            Some(part("llowarm", 5.6, [-0.04, -0.81, 0.05], &body)),
        ],
        thighs: [
            Some(part("rupleg", 6.0, [0.05, 0.27, 0.0], &legs)),
            Some(part("lupleg", 6.0, [0.05, -0.27, 0.0], &legs)),
        ],
        shins: [
            Some(part("rlowleg", 5.5, [0.0, 0.4, 0.0], &legs)),
            Some(part("llowleg", 5.5, [0.0, -0.4, 0.0], &legs)),
        ],
    };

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
    let sockets = spawn_figure(&mut commands, root, &outfit);
    let head = commands
        .spawn((Head, Stepped::new(Transform::default()), ChildOf(sockets.body)))
        .id();
    for (number, model) in HATS.into_iter().enumerate() {
        commands.spawn((
            Headgear(number + 1),
            Mesh3d(library.part(model, [S; 3], [0.1, 0.0, -0.01])),
            MeshMaterial3d(library.solid(&format!("s_tex_hats_{number}"))),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(head),
        ));
    }
    commands.spawn((
        Mesh3d(library.floor([-12.0; 2], [12.0; 2])),
        MeshMaterial3d(library.blended("b_pl_shadow")),
        Transform::from_xyz(0.0, 0.42, 0.0),
        ChildOf(root),
    ));
    commands.insert_resource(PlayerBody { root, sockets });

    commands.spawn((
        FollowCamera,
        Camera3d::default(),
        Tonemapping::None,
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

/// Find the jackets and trousers of the player among everything new.
#[allow(clippy::type_complexity)]
pub fn mark_clothes(
    mut commands: Commands,
    mut library: Library,
    new: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
    parents: Query<&ChildOf>,
    owners: Query<(), Or<(With<Player>, With<GrapplePart>, With<Rider>)>>,
) {
    let cloths = [
        (library.solid("s_tex_plbody_0"), Cloth::Torso),
        (library.solid("s_tex_pllegs_0"), Cloth::Legs),
    ];
    for (entity, material) in &new {
        let Some((_, cloth)) = cloths.iter().find(|(handle, _)| *handle == material.0) else {
            continue;
        };
        if parents.iter_ancestors(entity).any(|owner| owners.contains(owner)) {
            commands.entity(entity).insert(*cloth);
        }
    }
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
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut in_menu: Local<bool>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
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
    pad: Res<Pad>,
    mut rig: ResMut<CameraRig>,
) {
    if dialogs.map || dialogs.menu_open() {
        return;
    }
    let locked = windows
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

#[allow(clippy::too_many_arguments)]
pub fn walk(
    (doing, pad): (Res<Doing>, Res<Pad>),
    mut presses: ResMut<Presses>,
    rig: Res<CameraRig>,
    mut crime: ResMut<Crime>,
    driving: Res<DrivingState>,
    weapons: Res<WeaponState>,
    grapple: Res<Grapple>,
    mut progress: ResMut<Progress>,
    collision: Res<CollisionWorld>,
    vehicles: Query<&Vehicle>,
    mut state: ResMut<PlayerState>,
    mut body: Query<(&mut Stepped, &mut Pose), With<Player>>,
) {
    // On the rope the hook decides where the player goes.
    if grapple.towing() {
        return;
    }
    let jump = std::mem::take(&mut presses.jump);
    if frozen() || driving.active.is_some() {
        return;
    }
    let Ok((mut stepped, mut pose)) = body.single_mut() else {
        return;
    };
    if !crime.alive() && state.waking {
        pose.stand();
        pose.step();
        stepped.set(state.root());
        return;
    }
    if !crime.alive() {
        state.z = 0.0;
        state.vel = Vec2::ZERO;
        fall_dead(&mut pose, state.dying_steps);
        state.dying_steps += 1;
        stepped.set(state.root());
        return;
    }
    pose.max_change = 5.0;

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
    let running = doing.pressed(Action::Run) && !weapons.aiming();
    let top = if running { RUN_SPEED } else { WALK_SPEED * pace };
    state.vel += input;
    state.vel *= if input == Vec2::ZERO { 0.8 } else { 0.97 };
    state.vel = state.vel.clamp_length_max(top);
    if state.vel.length() < 0.05 {
        state.vel = Vec2::ZERO;
    }

    if jump && state.on_ground {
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

    if weapons.aiming() {
        state.dir = rig.yaw;
    } else if state.vel != Vec2::ZERO {
        state.dir = vector_direction(state.vel);
    }

    let here = state.position();
    let stuck = blocked_at(&collision, here.x, here.y, WIDTH);
    let free = |to: Vec2| {
        (stuck || !blocked_at(&collision, to.x, to.y, WIDTH))
            && !vehicles
                .iter()
                .any(|vehicle| vehicle.covers(to, WIDTH) && !vehicle.covers(here, WIDTH))
    };
    let (dx, dy) = (Vec2::new(state.vel.x, 0.0), Vec2::new(0.0, state.vel.y));
    let to = [here + state.vel, here + dx, here + dy]
        .into_iter()
        .find(|to| free(*to))
        .unwrap_or(here);
    state.vel = to - here;
    // `global.playersteps`
    progress.walked += match state.vel.length() {
        speed if running && speed > 5.0 => 0.4,
        speed if speed > 0.5 => 0.2,
        _ => 0.0,
    };
    (state.x, state.y) = to.into();
    if to.x < INDOORS {
        state.x = to.x.clamp(80.0, 12220.0);
        state.y = to.y.clamp(80.0, 9920.0);
    }

    // A vehicle that reaches the player shoves them aside.
    for vehicle in &vehicles {
        let here = state.position();
        if !vehicle.covers(here, WIDTH) {
            continue;
        }
        let speed = vehicle.motion.speed();
        if speed > 4.0 && crime.pain < 0.3 {
            crime.hurt(speed * 1.5);
        }
        let side = direction_vector(vehicle.motion.heading - 90.0);
        let offset = here - vehicle.position;
        let outwards = if offset.dot(side) < 0.0 { -side } else { side };
        let to = here + outwards * 4.0 + vehicle.motion.velocity * 0.5;
        if !blocked_at(&collision, to.x, to.y, WIDTH) {
            (state.x, state.y) = to.into();
        }
    }

    move_limbs(&state, &mut pose, running);
    stepped.set(state.root());
}

/// Walk towards a place without being told to by the keys.
pub fn stroll(state: &mut PlayerState, pose: &mut Pose, stepped: &mut Stepped, goal: Vec2) {
    const PACE: f32 = 1.6;
    state.vel = (goal - state.position()).clamp_length_max(PACE);
    if state.vel.length() > 0.1 {
        state.dir = vector_direction(state.vel);
    }
    (state.x, state.y) = (state.position() + state.vel).into();
    move_limbs(state, pose, false);
    stepped.set(state.root());
}

fn move_limbs(state: &PlayerState, pose: &mut Pose, running: bool) {
    let speed = state.vel.length();
    let moving = speed > 0.08;
    if moving && running {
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
    pose.forearm_roll = if moving && roll <= 24.0 { roll } else { 0.0 };
    pose.leg_spread = if moving && running { 3.0 } else { 0.0 };
}

pub(crate) fn blocked_at(collision: &CollisionWorld, x: f32, y: f32, radius: f32) -> bool {
    if collision.blocked(x, y) {
        return true;
    }
    for i in 0..8 {
        let a = i as f32 / 8.0 * PI * 2.0;
        if collision.blocked(x + a.cos() * radius, y + a.sin() * radius) {
            return true;
        }
    }
    false
}

#[allow(clippy::type_complexity)]
pub fn camera_follow(
    time: Res<Time>,
    mut rig: ResMut<CameraRig>,
    driving: Res<DrivingState>,
    weapons: Res<WeaponState>,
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

    rig.scoped = false;
    let mut view = NORMAL_VIEW + (AIM_VIEW - NORMAL_VIEW) * rig.aim;
    if let Some((vehicle, at)) = driving.active.and_then(|active| vehicles.get(active).ok()) {
        let tall = vehicle.spec.is_tall();
        let (distance, height) = if tall { (200.0, 42.0) } else { (110.0, 24.0) };
        let (sin, cos) = rig.pitch.to_radians().sin_cos();
        let way = gm_to_bevy((direction_vector(rig.yaw) * cos).extend(sin).to_array());
        let target = at.translation + Vec3::Y * height;
        // Stay out of buildings, looking down on the car if there is little room.
        const PIECES: i32 = 16;
        let free = (1..=PIECES)
            .find(|piece| {
                let point = target - way * distance * *piece as f32 / PIECES as f32;
                collision.in_building(Vec2::new(point.x, point.z))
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
        let at = Vec3::new(at.x, at.z, at.y);
        // Come closer rather than look at the player through a wall or a car.
        const PIECES: i32 = 16;
        let before = rig.distance.max(0.0);
        rig.distance = EYE_DISTANCE;
        rig.shoulder = 0.0;
        let (eye, _) = rig.sight(at);
        let pivot = at + Vec3::Z * EYE_HEIGHT;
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
}
