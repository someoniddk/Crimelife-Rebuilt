//! The player's own hands: guns that are drawn, held, loaded and fired, fists
//! that hit, and gloves that fetch what lies about.

use bevy::prelude::*;

use super::control::Comfort;
use super::input::{Hands, HandsRead};
use super::rules::{self, pressed, Handling, Holster, Magazine, OneEuro, Swing, GRIP, TRIGGER};
use super::{Body, Scene, Stood, LAYER, PER_METRE};
use crate::actors::Actor;
use crate::audio::{GameAudio, Sfx};
use crate::bowling::Bowling;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::gore::Hit;
use crate::heroes::{Hero, Look};
use crate::holdup::fighting;
use crate::interiors::Place;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{Cause, Harm, Ped};
use crate::physics::STEPS_PER_SECOND;
use crate::player::{CameraRig, Head, Player, PlayerBody, PlayerState};
use crate::rig::{BodyPart, Joint};
use crate::steps::Stepped;
use crate::vehicles::{DrivingState, Rider};
use crate::weapons::{HandGun, Stance, WeaponKind, WeaponPickup, WeaponState, KINDS};
use crate::world::CollisionWorld;

/// Pixels to a unit of the models, as in `weapons.rs`.
const SCALE: f32 = 6.4;
/// A real arm throws less far than the original's.
const THROWS: f32 = 1.6;
/// Degrees that a gun at the hip points up.
const DOWN: f32 = -85.0;
/// Shells that a hand takes out of the pocket at once.
const HANDFUL: u32 = 4;
/// How much further a gun jumps in one hand than in two.
const ONE_HANDED: f32 = 3.0;

/// How a hand holds the aimed model of a gun: places on it in model units, as
/// they are in its file.
struct Hold {
    /// Degrees that the barrel points to the left and up, and that the model
    /// leans to the side.
    points: [f32; 3],
    grip: [f32; 3],
    /// For the other hand.
    fore: [f32; 3],
    /// Where a magazine or a shell goes in.
    port: [f32; 3],
    slide: [f32; 3],
    tip: [f32; 3],
    /// Bullets that go in, 0 for what is not loaded.
    room: u16,
    shells: bool,
    place: Holster,
}

fn hold(kind: WeaponKind) -> Hold {
    use WeaponKind as W;
    let pistol = Hold {
        points: [0.0, 0.0, 60.0],
        grip: [1.84, 0.80, 0.91],
        fore: [1.95, 0.78, 0.93],
        port: [1.80, 0.95, 0.81],
        slide: [1.90, 0.54, 1.08],
        tip: [2.62, 0.55, 1.06],
        room: 15,
        shells: false,
        place: Holster::Hip,
    };
    match kind {
        W::Pistol => pistol,
        W::Grappler => Hold { room: 0, ..pistol },
        W::Mk23 => Hold { tip: [3.36, 0.53, 1.06], room: 12, ..pistol },
        W::Uzi => Hold {
            grip: [1.87, 0.82, 0.88],
            fore: [2.25, 0.62, 1.02],
            port: [1.88, 1.18, 0.68],
            slide: [1.80, 0.50, 1.12],
            tip: [2.58, 0.50, 1.10],
            room: 32,
            ..pistol
        },
        W::Shotgun => Hold {
            points: [5.0, 0.0, 0.0],
            grip: [0.72, 0.41, 0.50],
            fore: [1.90, 0.30, 0.58],
            port: [1.25, 0.36, 0.56],
            slide: [1.90, 0.30, 0.58],
            tip: [3.05, 0.21, 0.70],
            room: 8,
            shells: true,
            place: Holster::Shoulder,
        },
        W::Ak47 => Hold {
            points: [5.0, -5.0, 0.0],
            grip: [0.86, 0.46, 0.52],
            fore: [2.02, 0.32, 0.74],
            port: [1.42, 0.38, 0.50],
            slide: [1.30, 0.40, 0.90],
            tip: [3.05, 0.26, 0.62],
            room: 30,
            shells: false,
            place: Holster::Shoulder,
        },
        W::Sniper => Hold {
            points: [5.3, 0.0, 0.0],
            grip: [0.80, 0.41, 0.50],
            fore: [1.90, 0.31, 0.58],
            port: [1.32, 0.36, 0.46],
            slide: [1.10, 0.38, 0.72],
            tip: [3.98, 0.11, 0.73],
            room: 5,
            shells: false,
            place: Holster::Shoulder,
        },
        W::Rpg => Hold {
            points: [0.0; 3],
            grip: [0.91, 0.46, 1.32],
            fore: [1.48, 0.46, 1.25],
            port: [2.40, 0.46, 1.61],
            slide: [1.48, 0.46, 1.25],
            tip: [3.30, 0.46, 1.61],
            room: 1,
            shells: false,
            place: Holster::Shoulder,
        },
        W::Flamethrower => Hold {
            points: [0.0; 3],
            grip: [0.86, 0.45, 0.47],
            fore: [1.64, 0.45, 0.25],
            port: [1.64, 0.45, -0.20],
            slide: [1.64, 0.45, 0.25],
            tip: [2.87, 0.45, 0.72],
            room: 0,
            shells: false,
            place: Holster::Shoulder,
        },
        // The neck of the bottle is up in the hand.
        W::Grenade | W::Molotov => Hold {
            points: if kind == W::Molotov { [0.0, -65.0, 0.0] } else { [0.0; 3] },
            grip: if kind == W::Molotov { [0.25, 0.97, 2.36] } else { [0.33, 0.96, 2.37] },
            fore: [0.33, 0.96, 2.37],
            port: [0.33, 0.96, 2.37],
            slide: [0.33, 0.96, 2.37],
            tip: if kind == W::Molotov { [0.25, 0.97, 2.36] } else { [0.33, 0.96, 2.37] },
            room: 0,
            shells: false,
            place: Holster::Chest,
        },
    }
}

fn thrown(kind: WeaponKind) -> bool {
    matches!(kind, WeaponKind::Grenade | WeaponKind::Molotov)
}

impl Hold {
    /// Turns the model so that its barrel lies along -z and its top is up.
    fn turned(&self) -> Quat {
        let [left, up, leans] = self.points.map(f32::to_radians);
        // x is ahead in the models, and z on the right.
        let ahead = Vec3::new(left.cos() * up.cos(), up.sin(), -left.sin() * up.cos());
        Quat::from_rotation_y(90f32.to_radians())
            * Quat::from_rotation_x(leans)
            * Quat::from_rotation_arc(ahead, Vec3::X)
    }

    /// A place on the gun in metres, from the hand that holds it.
    fn spot(&self, place: [f32; 3]) -> Vec3 {
        let from = gm_to_bevy(place) - gm_to_bevy(self.grip);
        self.turned() * from * SCALE / PER_METRE
    }

    /// The model below a hand, in pixels.
    fn shape(&self) -> Transform {
        let turn = self.turned();
        Transform::from_translation(-(turn * gm_to_bevy(self.grip) * SCALE)).with_rotation(turn)
    }
}

/// What the hands want the game to do, for `control`.
#[derive(Resource, Default, Debug)]
pub struct Acts {
    pub fire: bool,
    pub aim: bool,
    /// The lower button of the right hand belongs to the gun.
    pub busy_low: bool,
}

/// A magazine or shells in the other hand.
#[derive(Clone, Copy, Debug)]
struct Fresh {
    kind: WeaponKind,
    left: u32,
    /// It has been away from the gun since the last one went in.
    clear: bool,
}

#[derive(Resource)]
struct Grasp {
    grips: [bool; 2],
    trigger: bool,
    low: bool,
    /// The gun goes back as soon as the hand opens.
    drawn: bool,
    both: bool,
    /// How far ahead the other hand was as it took the slide.
    slide: Option<f32>,
    fresh: Option<Fresh>,
    magazines: [Magazine; KINDS],
    known: [u16; KINDS],
    /// What was last taken from each holster.
    last: [Option<WeaponKind>; 3],
    calm: OneEuro,
    /// The gun, in the room: where it is held and how it is turned.
    gun: Option<(WeaponKind, Vec3, Quat)>,
    swings: [Swing; 2],
    /// Seconds until a fist hurts again.
    pause: [f32; 2],
    /// Something that a hand points at, and whether it holds on to it.
    wants: [Option<(Entity, bool)>; 2],
}

impl Default for Grasp {
    fn default() -> Self {
        Self {
            grips: [false; 2],
            trigger: false,
            low: false,
            drawn: false,
            both: false,
            slide: None,
            fresh: None,
            magazines: [Magazine { loaded: 0, inside: true, open: false }; KINDS],
            known: [0; KINDS],
            last: [None; 3],
            calm: OneEuro::new(3.0, 8.0),
            gun: None,
            swings: default(),
            pause: [0.0; 2],
            wants: [None; 2],
        }
    }
}

impl Grasp {
    /// Bullets that were fired or found since the last frame.
    fn count(&mut self, weapons: &WeaponState) {
        for kind in WeaponKind::ALL {
            let (id, now, room) = (kind.id(), weapons.ammo()[kind.id()], hold(kind).room);
            let before = std::mem::replace(&mut self.known[id], now);
            let magazine = &mut self.magazines[id];
            if before == 0 && now > 0 {
                // A gun that lies about or is sold is loaded.
                *magazine = Magazine::full(room, now);
            } else if now < before && weapons.selected == Some(kind) {
                magazine.fire(before - now);
            }
            magazine.loaded = magazine.loaded.min(now);
        }
    }

    /// What is in a holster: what was there last, or else the best there is.
    fn in_holster(&self, holster: Holster, weapons: &WeaponState) -> Option<WeaponKind> {
        let owned = |kind: &WeaponKind| weapons.has(*kind) && *kind != WeaponKind::Grappler;
        let last = self.last[holster as usize].filter(|kind| owned(kind));
        last.or_else(|| WeaponKind::ALL.into_iter().rev().find(|kind| owned(kind) && hold(*kind).place == holster))
    }
}

/// `Acts` are up to date after this.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HandsDone;

pub struct HandsPlugin;

impl Plugin for HandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Acts>()
            .init_resource::<Grasp>()
            .add_systems(PostStartup, setup)
            .add_systems(PreUpdate, handle.after(HandsRead).in_set(HandsDone))
            .add_systems(
                FixedUpdate,
                (strike, fetch)
                    .chain()
                    .after(crate::fists::fight)
                    .before(crate::weapons::use_weapon)
                    .run_if(crate::dialog::playing)
                    .run_if(resource_equals(Scene::Eyes)),
            )
            .add_systems(
                Update,
                (show_guns, dress, reach, hide_driver).chain().after(Stood).before(crate::arrival::show_bag),
            );
    }
}

/// A gun in the hand or on the body.
#[derive(Component)]
struct Gun(WeaponKind);

/// A magazine in the hand, or what a glove points at.
#[derive(Component, PartialEq)]
enum Small {
    Magazine,
    Mark(usize),
}

/// Bodies with a head on them, and the same without.
#[derive(Resource)]
struct Trunks(Vec<[Handle<Mesh>; 2]>);

/// Closes the hole that the head leaves.
#[derive(Component)]
struct Neck;

fn setup(
    mut commands: Commands,
    mut library: Library,
    body: Res<PlayerBody>,
) {
    let skin = library.plain(Color::srgb(0.80, 0.60, 0.48));
    let stump = library.disc(1.4);
    for (hero, sockets) in Hero::ALL.into_iter().zip(&body.sockets) {
        // Where his collar is, and how it slopes.
        let [ahead, up, slope] = if hero == Hero::Franky { [-0.05, 10.6, 0.24] } else { [0.4, 10.4, -0.43] };
        let at = Transform::from_xyz(ahead, up, 0.0).with_rotation(Quat::from_rotation_z(slope));
        let shape = (Mesh3d(stump.clone()), MeshMaterial3d(skin.clone()));
        commands.spawn((Neck, shape, at, Visibility::Hidden, ChildOf(sockets.body)));
    }
    let trunks = Hero::ALL.into_iter().flat_map(|hero| hero.trunks(&mut library)).collect();
    commands.insert_resource(Trunks(trunks));
    for kind in WeaponKind::ALL {
        let shape = (
            Mesh3d(library.part(kind.aimed_model(), [SCALE; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(kind.texture())),
            hold(kind).shape(),
        );
        commands.spawn((Gun(kind), Transform::default(), Visibility::Hidden)).with_child(shape);
    }
    let grey = library.solid("s_tex_weapons_7");
    commands.spawn((
        Small::Magazine,
        Mesh3d(library.block([0.6, 3.0, 1.2])),
        MeshMaterial3d(grey),
        Transform::default(),
        Visibility::Hidden,
    ));
    for side in 0..2 {
        commands.spawn((
            Small::Mark(side),
            Mesh3d(library.block([0.8, 3.0, 0.8])),
            MeshMaterial3d(library.glowing("s_sprite14_0")),
            Transform::default(),
            Visibility::Hidden,
            bevy::camera::visibility::RenderLayers::layer(LAYER),
        ));
    }
}

/// Everything that hands do with guns, in the player's own room.
#[allow(clippy::too_many_arguments)]
fn handle(
    time: Res<Time<Real>>,
    (scene, dialogs): (Res<Scene>, Res<Dialogs>),
    (place, crime, bowling): (Res<Place>, Res<Crime>, Res<Bowling>),
    comfort: Res<Comfort>,
    body: Res<Body>,
    audio: Res<GameAudio>,
    player: Option<Res<PlayerState>>,
    weapons: Option<ResMut<WeaponState>>,
    pickups: Query<(Entity, &Transform), (With<WeaponPickup>, Without<Fetched>)>,
    mut commands: Commands,
    mut hands: ResMut<Hands>,
    mut grasp: ResMut<Grasp>,
    mut acts: ResMut<Acts>,
) {
    let (Some(player), Some(mut weapons)) = (player, weapons) else { return };
    let grasp = &mut *grasp;
    grasp.count(&weapons);
    *acts = Acts::default();
    let seconds = time.delta_secs().min(0.1);
    for side in 0..2 {
        grasp.pause[side] = (grasp.pause[side] - seconds).max(0.0);
        grasp.swings[side].feel(hands.each[side].speed, seconds);
    }
    let [main, other] = if comfort.left_handed { [0, 1] } else { [1, 0] };
    let before = grasp.grips;
    let trigger_before = std::mem::replace(&mut grasp.trigger, false);
    let low_before = std::mem::replace(&mut grasp.low, hands.each[1].low);
    for side in 0..2 {
        grasp.grips[side] = pressed(before[side], hands.each[side].squeeze, GRIP);
    }
    let Some((head, _)) = hands.head else { return };
    if *scene != Scene::Eyes || dialogs.busy() || player.down() {
        grasp.gun = None;
        (grasp.both, grasp.slide, grasp.fresh, grasp.wants) = (false, None, None, [None; 2]);
        // A finger that is on the trigger anyway fires nothing afterwards.
        grasp.trigger = true;
        return;
    }
    grasp.trigger = pressed(trigger_before, hands.each[main].trigger, TRIGGER);
    let closed = |side: usize| grasp.grips[side] && !before[side];
    let (main_closed, other_closed) = (closed(main), closed(other));
    let main_opened = !grasp.grips[main] && before[main];
    let (gun_hand, free_hand) = (hands.each[main], hands.each[other]);
    let side = if comfort.left_handed { -1.0 } else { 1.0 };
    let (chest, yaw) = (body.chest(head), body.shoulders.to_radians());

    // Draw, and put back.
    if main_closed && gun_hand.seen {
        let at = rules::holster_at(chest, yaw, side, gun_hand.at, gun_hand.speed.length());
        // Nobody draws in a shop that is at peace.
        let at = at.filter(|_| fighting(&place, &crime, &bowling));
        match (at, weapons.selected) {
            (Some(holster), None) => {
                weapons.selected = grasp.in_holster(holster, &weapons);
                grasp.drawn = weapons.selected.is_some();
                hands.buzz(main, if grasp.drawn { 0.5 } else { 0.1 }, 0.04);
            }
            (Some(_), Some(_)) => {
                weapons.put_away();
                hands.buzz(main, 0.3, 0.03);
            }
            _ => {}
        }
    } else if main_opened && std::mem::take(&mut grasp.drawn) {
        weapons.put_away();
    }
    // What flew into a closed hand is held by it.
    if grasp.gun.is_none() && weapons.selected.is_some() && grasp.wants[main].is_none() {
        grasp.drawn |= grasp.grips[main];
    }
    let Some(kind) = weapons.selected else {
        grasp.gun = None;
        (grasp.both, grasp.slide, grasp.fresh, grasp.drawn) = (false, None, None, false);
        for hand in [main, other] {
            glove(hand, grasp, &mut hands, &body, chest, &pickups, &mut commands, closed_now(grasp, before, hand));
        }
        return;
    };
    grasp.wants[main] = None;
    let own = hold(kind);
    grasp.last[own.place as usize] = Some(kind).filter(|kind| *kind != WeaponKind::Grappler).or(grasp.last[own.place as usize]);
    if grasp.gun.is_none_or(|gun| gun.0 != kind) {
        grasp.calm.reset();
        (grasp.both, grasp.slide, grasp.fresh) = (false, None, None);
    }

    // Aim: steady in a calm hand, and steadier in two.
    let grip = gun_hand.at;
    let ahead = grasp.calm.filter(gun_hand.turn * Vec3::NEG_Z, seconds).normalize_or(gun_hand.turn * Vec3::NEG_Z);
    let mut turn = Quat::from_rotation_arc(gun_hand.turn * Vec3::NEG_Z, ahead) * gun_hand.turn;
    let fore = own.spot(own.fore);
    let holds_fore = !thrown(kind) && free_hand.seen;
    if holds_fore && other_closed && grasp.fresh.is_none() && free_hand.at.distance(grip + turn * fore) < rules::FOREGRIP[0] {
        grasp.both = true;
        hands.buzz(other, 0.3, 0.03);
    }
    if grasp.both {
        // A pistol lies in the second hand, which gives it no direction.
        let aimed = if kind.two_handed() { rules::two_handed(turn, grip, free_hand.at, fore) } else { turn };
        if !grasp.grips[other] || free_hand.at.distance(grip + aimed * fore) > rules::FOREGRIP[1] {
            grasp.both = false;
        } else {
            turn = aimed;
        }
    }

    let bullets = weapons.ammo()[kind.id()];
    let magazine = &mut grasp.magazines[kind.id()];
    if own.room > 0 {
        load(
            Loading { kind, own: &own, grip, turn, bullets, by_hand: comfort.by_hand, low: hands.each[1].low && !low_before },
            (other, main, other_closed, grasp.grips[other]),
            rules::on_body(chest, yaw, rules::POUCH, side),
            magazine,
            (&mut grasp.fresh, &mut grasp.slide, grasp.both),
            &mut hands,
            &audio,
        );
        acts.busy_low = true;
    }
    if !grasp.both && grasp.fresh.is_none() && grasp.slide.is_none() {
        let begins = closed_now(grasp, before, other);
        glove(other, grasp, &mut hands, &body, chest, &pickups, &mut commands, begins);
    } else {
        grasp.wants[other] = None;
    }

    // Fire. What is thrown leaves as the finger opens.
    let pulled = grasp.trigger && !trigger_before;
    if thrown(kind) {
        if trigger_before && !grasp.trigger {
            let way = body.root.rotation * grasp.swings[main].throw() * THROWS;
            weapons.swing = Some(Vec3::new(way.x, way.z, way.y) * PER_METRE / STEPS_PER_SECOND);
            acts.fire = true;
            hands.buzz(main, 0.4, 0.05);
        }
    } else if own.room == 0 || grasp.magazines[kind.id()].ready() {
        acts.fire = grasp.trigger;
    } else if pulled {
        audio.play(Sfx::MenuBlip);
        hands.buzz(main, 0.2, 0.02);
    }
    if weapons.kick() >= 1.0 {
        let strength = if kind.two_handed() { 1.0 } else { 0.7 };
        hands.buzz(main, strength, 0.07);
        if grasp.both {
            hands.buzz(other, strength * 0.7, 0.06);
        }
    }

    // The barrel jumps up, and further so in one hand.
    let share = if grasp.both { 1.0 } else { ONE_HANDED };
    let jump = weapons.kick() * (kind.recoil() * 5.0 * share).min(26.0);
    let turn = turn * Quat::from_rotation_x(jump.to_radians());
    let back = turn * Vec3::Z * weapons.kick() * 0.03;
    grasp.gun = Some((kind, grip + back, turn));
    let level = (body.root.rotation * turn * Vec3::NEG_Z).y.abs();
    acts.aim = !thrown(kind) && level < 0.7;
}

fn closed_now(grasp: &Grasp, before: [bool; 2], side: usize) -> bool {
    grasp.grips[side] && !before[side]
}

struct Loading<'a> {
    kind: WeaponKind,
    own: &'a Hold,
    grip: Vec3,
    turn: Quat,
    bullets: u16,
    by_hand: bool,
    low: bool,
}

/// A magazine drops, a new one comes from the belt and goes in, and the slide
/// is pulled.
fn load(
    gun: Loading,
    (other, main, closed, holds): (usize, usize, bool, bool),
    pouch: Vec3,
    magazine: &mut Magazine,
    (fresh, slide, both): (&mut Option<Fresh>, &mut Option<f32>, bool),
    hands: &mut Hands,
    audio: &GameAudio,
) {
    let Loading { kind, own, grip, turn, bullets, by_hand, low } = gun;
    let done = |what: Handling, hands: &mut Hands, magazine: &mut Magazine| {
        let did = magazine.handle(what, own.room, bullets, own.shells);
        if did {
            audio.play(Sfx::MenuPick);
            hands.buzz(main, 0.5, 0.04);
            hands.buzz(other, 0.5, 0.04);
        }
        did
    };
    if low {
        done(if by_hand { Handling::Drop } else { Handling::Whole }, hands, magazine);
    }
    if !by_hand {
        *fresh = None;
        return;
    }
    let hand = hands.each[other];
    if !holds || !hand.seen {
        (*fresh, *slide) = (None, None);
        return;
    }
    if closed && hand.at.distance(pouch) < rules::POUCH_REACH && bullets > 0 {
        *fresh = Some(Fresh { kind, left: if own.shells { HANDFUL } else { 1 }, clear: true });
        hands.buzz(other, 0.4, 0.03);
    }
    if let Some(mut held) = *fresh {
        let away = hand.at.distance(grip + turn * own.spot(own.port));
        held.clear |= away > rules::SEAT_REACH * 1.5;
        if away < rules::SEAT_REACH && held.clear && done(Handling::Seat, hands, magazine) {
            (held.left, held.clear) = (held.left - 1, false);
        }
        *fresh = Some(held).filter(|held| held.left > 0);
        return;
    }
    // Along the barrel; ahead is more.
    let along = (hand.at - grip).dot(turn * Vec3::NEG_Z);
    if closed && (both || hand.at.distance(grip + turn * own.spot(own.slide)) < rules::SLIDE_REACH) {
        *slide = Some(along);
    }
    if let Some(start) = slide {
        *start = start.max(along);
        if magazine.open && *start - along > rules::RACK && done(Handling::Rack, hands, magazine) {
            *slide = None;
        }
    }
}

/// A gun on its way into the hand.
#[derive(Component)]
struct Fetched {
    from: Vec3,
    side: usize,
    seconds: f32,
    long: f32,
}

/// An empty hand points at a gun, closes, and pulls it here.
#[allow(clippy::too_many_arguments)]
fn glove(
    side: usize,
    grasp: &mut Grasp,
    hands: &mut Hands,
    body: &Body,
    chest: Vec3,
    pickups: &Query<(Entity, &Transform), (With<WeaponPickup>, Without<Fetched>)>,
    commands: &mut Commands,
    closed: bool,
) {
    let hand = hands.each[side];
    let into_room = body.root.compute_affine().inverse();
    let way = hand.turn * Vec3::NEG_Z;
    let rates = |at: &Transform, held| rules::points_at(hand.at, way, into_room.transform_point3(at.translation), held);
    let before = grasp.wants[side];
    if let Some((thing, true)) = before {
        let there = pickups.get(thing).ok().filter(|_| hand.seen && grasp.grips[side]);
        // Before the flick it may be anywhere near; the flick itself points
        // elsewhere.
        let Some((_, at)) = there else {
            grasp.wants[side] = None;
            return;
        };
        let home = (chest - hand.at).normalize_or_zero();
        if hand.spin.length() > rules::FLICK || hand.speed.dot(home) > rules::PULLED {
            let far = into_room.transform_point3(at.translation).distance(hand.at);
            commands.entity(thing).insert(Fetched {
                from: at.translation,
                side,
                seconds: 0.0,
                long: rules::flight_time(far),
            });
            grasp.wants[side] = None;
            hands.buzz(side, 0.7, 0.1);
        }
        return;
    }
    let best = pickups
        .iter()
        .filter(|_| hand.seen)
        .filter_map(|(thing, at)| Some((thing, rates(at, before.is_some_and(|before| before.0 == thing))?)))
        .max_by(|one, other| one.1.total_cmp(&other.1))
        .map(|(thing, _)| thing);
    if best.is_some() && before.map(|before| before.0) != best {
        hands.buzz(side, 0.15, 0.02);
    }
    grasp.wants[side] = best.map(|thing| (thing, closed));
    if best.is_some() && closed {
        hands.buzz(side, 0.4, 0.04);
    }
}

/// Moves what flies here; `collect_weapons` takes it when it is there.
fn fetch(
    mut commands: Commands,
    hands: Res<Hands>,
    body: Res<Body>,
    mut things: Query<(Entity, &mut Fetched, &mut Stepped)>,
) {
    for (thing, mut fetched, mut stepped) in &mut things {
        fetched.seconds += 1.0 / STEPS_PER_SECOND;
        let share = fetched.seconds / fetched.long;
        let to = body.root.transform_point(hands.each[fetched.side].at);
        let at = rules::fly(fetched.from / PER_METRE, to / PER_METRE, share) * PER_METRE;
        let there = Transform { translation: at, ..*stepped.target() };
        stepped.set(there);
        if share >= 1.3 {
            // It could not be taken, so it lies there now.
            commands.entity(thing).remove::<Fetched>();
        }
    }
}

/// Real fists hit whoever is where they are.
#[allow(clippy::too_many_arguments)]
fn strike(
    (place, bowling, crime): (Res<Place>, Res<Bowling>, Res<Crime>),
    comfort: Res<Comfort>,
    audio: Res<GameAudio>,
    body: Res<Body>,
    weapons: Res<WeaponState>,
    player: Res<PlayerState>,
    mut hands: ResMut<Hands>,
    mut grasp: ResMut<Grasp>,
    mut harm: MessageWriter<Harm>,
    peds: Query<(Entity, &Ped)>,
    mut actors: Query<(Entity, &mut Actor)>,
) {
    if !fighting(&place, &crime, &bowling) || !crime.alive() || player.swimming() {
        return;
    }
    for side in 0..2 {
        let hand = hands.each[side];
        let speed = hand.speed.length();
        let armed = side == comfort.gun_hand() && weapons.selected.is_some();
        if !hand.seen || armed || grasp.both || speed < rules::PUNCH || grasp.pause[side] > 0.0 {
            continue;
        }
        let at = body.root.transform_point(hand.at);
        let at = Vec3::new(at.x, at.z, at.y);
        let near = |spot: Vec2| spot.distance(at.truncate()) < 9.0 && (4.0..40.0).contains(&at.z);
        let ped = peds
            .iter()
            .find(|(_, ped)| ped.can_be_hit() && !ped.is_companion() && near(ped.position))
            .map(|(who, _)| who);
        let actor = actors.iter().find(|(_, actor)| actor.unharmed() && near(actor.position)).map(|(who, _)| who);
        let Some(target) = ped.or(actor) else { continue };
        grasp.pause[side] = rules::PUNCH_PAUSE;
        let damage = rules::blow(speed);
        if let Ok((_, mut actor)) = actors.get_mut(target) {
            actor.bruise(damage);
        }
        let way = body.root.rotation * hand.speed.normalize();
        let way = Vec3::new(way.x, way.z, way.y);
        audio.play(Sfx::Punch);
        hands.buzz(side, 0.9, 0.09);
        harm.write(Harm {
            target,
            cause: Cause::Blow { damage },
            push: way.truncate() * 0.8 * (damage / 7.0),
            by_player: true,
            hit: Some(Hit { at, way, tears: false }),
        });
    }
}

fn shown(visible: bool) -> Visibility {
    if visible { Visibility::Inherited } else { Visibility::Hidden }
}

/// Guns in the hand and on the body, and where the one in the hand points.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show_guns(
    scene: Res<Scene>,
    comfort: Res<Comfort>,
    hands: Res<Hands>,
    body: Res<Body>,
    grasp: Res<Grasp>,
    weapons: Res<WeaponState>,
    collision: Res<CollisionWorld>,
    mut rig: ResMut<CameraRig>,
    mut guns: Query<(&Gun, &mut Transform, &mut Visibility)>,
    mut small: Query<(&Small, &mut Transform, &mut Visibility), Without<Gun>>,
    things: Query<&GlobalTransform, With<WeaponPickup>>,
) {
    let town = |at: Vec3, turn: Quat| {
        Transform::from_translation(body.root.transform_point(at)).with_rotation(body.root.rotation * turn)
    };
    let eyes = *scene == Scene::Eyes;
    let side = if comfort.left_handed { -1.0 } else { 1.0 };
    let worn = Holster::ALL.map(|holster| grasp.in_holster(holster, &weapons).filter(|kind| weapons.selected != Some(*kind)));
    for (Gun(kind), mut at, mut visibility) in &mut guns {
        let mut visible = false;
        let place = hold(*kind).place;
        if let Some((_, grip, turn)) = grasp.gun.filter(|gun| eyes && gun.0 == *kind) {
            *at = town(grip, turn);
            visible = true;
        } else if let Some((head, _)) = hands.head.filter(|_| eyes && worn[place as usize] == Some(*kind)) {
            let yaw = body.shoulders.to_radians();
            let spot = rules::on_body(body.chest(head), yaw, place.place(), side);
            *at = town(spot, Quat::from_rotation_y(yaw) * Quat::from_rotation_x(DOWN.to_radians()));
            // The others would only be in the way of the eyes.
            visible = place == Holster::Hip;
        }
        visibility.set_if_neq(shown(visible));
    }

    let free = &hands.each[1 - comfort.gun_hand()];
    for (what, mut at, mut visibility) in &mut small {
        let visible = match what {
            Small::Magazine => {
                *at = town(free.at + free.turn * Vec3::new(0.0, 0.04, -0.03), free.turn);
                if let Some(fresh) = grasp.fresh.filter(|fresh| hold(fresh.kind).shells) {
                    at.scale = Vec3::new(1.0, 0.4, 0.15 * fresh.left as f32);
                }
                eyes && grasp.fresh.is_some()
            }
            Small::Mark(side) => match grasp.wants[*side].and_then(|(thing, held)| Some((things.get(thing).ok()?, held))) {
                Some((thing, held)) => {
                    let size = if held { 1.6 } else { 1.0 };
                    *at = Transform::from_translation(thing.translation() + Vec3::Y * 9.0).with_scale(Vec3::splat(size));
                    eyes
                }
                None => false,
            },
        };
        visibility.set_if_neq(shown(visible));
    }

    rig.hand = grasp.gun.filter(|_| eyes).map(|(kind, grip, turn)| {
        let flat = |at: Vec3| Vec3::new(at.x, at.z, at.y);
        let own = hold(kind);
        let way = flat(body.root.rotation * turn * Vec3::NEG_Z).normalize();
        let tip = flat(body.root.transform_point(grip + turn * own.spot(own.tip)));
        // Nobody shoots through a wall by holding the barrel into it.
        let from = if collision.hides(tip) { flat(body.root.transform_point(grip)) } else { tip };
        (from, way)
    });
    if eyes {
        rig.scoped = false;
    }
}

/// The figure is seen from inside, so it has no head, and its arms are the
/// player's own.
#[allow(clippy::type_complexity)]
fn dress(
    scene: Res<Scene>,
    body: Res<PlayerBody>,
    grasp: Res<Grasp>,
    trunks: Res<Trunks>,
    room: Res<Body>,
    mut was: Local<bool>,
    mut looks: Query<(&ChildOf, &mut Stepped), With<Look>>,
    mut parts: Query<(&BodyPart, &mut Mesh3d, &mut Visibility), (Without<HandGun>, Without<Stance>, Without<Head>)>,
    mut fists: Query<(&HandGun, &mut Visibility), (Without<Stance>, Without<Head>)>,
    mut stances: Query<&mut Visibility, (With<Stance>, Without<Head>)>,
    mut heads: Query<&mut Visibility, (With<Head>, Without<Neck>)>,
    mut necks: Query<&mut Visibility, (With<Neck>, Without<BodyPart>, Without<HandGun>, Without<Stance>)>,
) {
    let eyes = *scene == Scene::Eyes;
    if !eyes && !*was {
        return;
    }
    if *was != eyes {
        *was = eyes;
        for (look, mut stepped) in &mut looks {
            if look.parent() == body.root {
                stepped.jump(Transform::from_xyz(if eyes { -BEHIND } else { 0.0 }, 0.0, 0.0));
            }
        }
    }
    let hunched = eyes && room.hunched;
    for mut head in &mut heads {
        head.set_if_neq(shown(!eyes));
    }
    for mut neck in &mut necks {
        neck.set_if_neq(shown(eyes && !hunched));
    }
    let holds = eyes && grasp.gun.is_some();
    for (part, mut mesh, mut visibility) in &mut parts {
        if part.owner == body.root {
            let trunk = trunks.0.iter().find(|both| both.contains(&mesh.0));
            if let Some(both) = trunk {
                mesh.set_if_neq(Mesh3d(both[usize::from(eyes)].clone()));
            }
            let hidden = part.gun_hand && holds || trunk.is_some() && hunched;
            visibility.set_if_neq(shown(!hidden));
        }
    }
    for (fist, mut visibility) in &mut fists {
        visibility.set_if_neq(shown(holds && fist.0.is_none()));
    }
    for mut stance in &mut stances {
        stance.set_if_neq(Visibility::Hidden);
    }
}

/// How far the neck is behind the eyes.
const BEHIND: f32 = 2.4;
/// Nobody sits before the eyes of whoever drives.
fn hide_driver(
    scene: Res<Scene>,
    comfort: Res<Comfort>,
    driving: Res<DrivingState>,
    mut riders: Query<(&Rider, &mut Visibility)>,
) {
    if *scene != Scene::Wheel || comfort.drives_behind {
        return;
    }
    for (rider, mut visibility) in &mut riders {
        if driving.active == Some(rider.0) {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Shoulders of the figure above its feet, and how far to the side; then how
/// far to the side the shapes of upper arm and forearm lie.
const SHOULDER: [f32; 2] = [25.2, 4.8];
const ASIDE: [f32; 2] = [4.5, 5.2];
/// How much longer it gets for somebody with long arms.
const STRETCH: f32 = 1.35;
/// From the shoulder to the elbow, and on into the palm.
const ARM: [f32; 2] = [7.0, 6.2];

/// An arm from the shoulder to a hand, below the figure's root: where upper arm
/// and forearm are. `side` is 1 on the right.
fn arm(hand: Vec3, side: f32, lowered: f32) -> [Transform; 2] {
    let shoulder = Vec3::new(0.0, SHOULDER[0] - lowered, SHOULDER[1] * side);
    let down = Vec3::new(-0.4, -1.0, 0.5 * side);
    let size = (shoulder.distance(hand) / (ARM[0] + ARM[1])).clamp(1.0, STRETCH);
    let elbow = rules::elbow(shoulder, hand, ARM[0] * size, ARM[1] * size, down);
    let along = |from: Vec3, to: Vec3, aside: f32| {
        let turn = Quat::from_rotation_arc(Vec3::NEG_Y, (to - from).normalize_or(Vec3::NEG_Y));
        Transform::from_translation(from - turn * Vec3::Z * aside * side * size)
            .with_rotation(turn)
            .with_scale(Vec3::splat(size))
    };
    [along(shoulder, elbow, ASIDE[0]), along(elbow, hand, ASIDE[1])]
}

/// Moves the arms of the figure to where the controllers are.
fn reach(
    scene: Res<Scene>,
    hands: Res<Hands>,
    body: Res<Body>,
    state: Res<PlayerState>,
    figure: Query<(Entity, &Transform), With<Player>>,
    mut joints: Query<(&Joint, &mut Transform), Without<Player>>,
) {
    let Ok((figure, root)) = figure.single() else { return };
    if *scene != Scene::Eyes {
        return;
    }
    let back = root.compute_affine().inverse();
    let [left, right] = [(0, -1.0), (1, 1.0)].map(|(number, side)| {
        let hand = &hands.each[number];
        let at = if hand.seen {
            back.transform_point3(body.root.transform_point(hand.at)) + Vec3::X * BEHIND
        } else {
            // Beside the body.
            Vec3::new(1.0, 13.0, 6.0 * side)
        };
        arm(at, side, state.lowered())
    });
    let (upper, fore) = ([right[0], left[0]], [right[1], left[1]]);
    for (joint, mut at) in &mut joints {
        if joint.owner() != figure {
            continue;
        }
        if let Some(to) = joint.reach(upper, fore) {
            at.set_if_neq(to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_barrel_points_ahead_of_the_hand() {
        for kind in WeaponKind::ALL.into_iter().filter(|kind| !thrown(*kind)) {
            let own = hold(kind);
            let tip = own.spot(own.tip);
            assert!(tip.z < -0.2, "{kind:?}: {tip}");
            // The barrel is a little above the hand, and not beside it.
            assert!((0.0..0.16).contains(&tip.y) && tip.x.abs() < 0.03, "{kind:?}: {tip}");
            let fore = own.spot(own.fore);
            assert!(fore.z < 0.0 && fore.x.abs() < 0.03, "{kind:?}: {fore}");
            if own.room > 0 {
                let port = own.spot(own.port);
                assert!(port.y < own.spot(own.slide).y + 0.12 && port.x.abs() < 0.03, "{kind:?}: {port}");
            }
        }
    }

    #[test]
    fn the_shape_is_held_at_its_grip() {
        for kind in WeaponKind::ALL {
            let own = hold(kind);
            let at = own.shape().transform_point(gm_to_bevy(own.grip) * SCALE);
            assert!(at.length() < 1e-3, "{kind:?}: {at}");
        }
    }

    #[test]
    fn the_magazines_keep_count_of_the_bullets() {
        let mut weapons = WeaponState::default();
        let mut grasp = Grasp::default();
        let id = WeaponKind::Pistol.id();
        weapons.buy(WeaponKind::Pistol, 40);
        weapons.selected = Some(WeaponKind::Pistol);
        grasp.count(&weapons);
        assert_eq!((grasp.magazines[id].loaded, grasp.magazines[id].ready()), (15, true));
        let mut fire = |grasp: &mut Grasp, left: u16| {
            let mut ammo = [0; KINDS];
            ammo[id] = left;
            weapons.restore(&ammo);
            weapons.selected = Some(WeaponKind::Pistol);
            grasp.count(&weapons);
        };
        fire(&mut grasp, 39);
        assert_eq!(grasp.magazines[id].loaded, 14);
        for left in (25..39).rev() {
            fire(&mut grasp, left);
        }
        assert!(!grasp.magazines[id].ready(), "fifteen shots, and it is empty");
        // More bullets go into the pocket, not into the gun.
        fire(&mut grasp, 70);
        assert_eq!(grasp.magazines[id].loaded, 0);
    }

    #[test]
    fn a_holster_has_what_belongs_there() {
        let mut weapons = WeaponState::default();
        let mut grasp = Grasp::default();
        assert_eq!(grasp.in_holster(Holster::Hip, &weapons), None, "the hook hangs nowhere");
        for kind in [WeaponKind::Pistol, WeaponKind::Uzi, WeaponKind::Ak47, WeaponKind::Grenade] {
            weapons.buy(kind, 10);
        }
        assert_eq!(grasp.in_holster(Holster::Hip, &weapons), Some(WeaponKind::Uzi));
        assert_eq!(grasp.in_holster(Holster::Shoulder, &weapons), Some(WeaponKind::Ak47));
        assert_eq!(grasp.in_holster(Holster::Chest, &weapons), Some(WeaponKind::Grenade));
        grasp.last[Holster::Hip as usize] = Some(WeaponKind::Pistol);
        assert_eq!(grasp.in_holster(Holster::Hip, &weapons), Some(WeaponKind::Pistol));
    }

    #[test]
    fn the_palm_is_where_the_controller_is() {
        for hand in [Vec3::new(9.0, 22.0, 4.0), Vec3::new(30.0, 28.0, -2.0), Vec3::new(2.0, 14.0, 7.0)] {
            for side in [1.0, -1.0] {
                let [upper, fore] = arm(hand, side, 0.0);
                let palm = fore.transform_point(Vec3::new(0.0, -ARM[1], ASIDE[1] * side));
                assert!(palm.distance(hand) < 1e-2, "{palm} {hand}");
                let shoulder = upper.transform_point(Vec3::new(0.0, 0.0, ASIDE[0] * side));
                assert!(shoulder.distance(Vec3::new(0.0, SHOULDER[0], SHOULDER[1] * side)) < 1e-2);
            }
        }
    }
}
