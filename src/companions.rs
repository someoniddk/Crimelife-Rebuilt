//! The friends from Miami Traffic 3, whom the player can call with the Horizon
//! phone: Dominic Binnibon and Jango Gomez. They come running, keep close,
//! shoot at whoever is after the player, ride along, and can be helped up.
//!
//! Their body is Eric's, with a head, fur and clothes of their own, and a tail;
//! see `tools/make_friends.py`.

use bevy::prelude::*;
use rand::Rng;
use std::collections::VecDeque;

use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::effects::Effect;
use crate::heroes::Hero;
use crate::hud::Notices;
use crate::interiors::Place;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{fall_dead, spawn_shadow, Ped};
use crate::paths::{Around, Waypoint, Ways};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{blocked_at, solid_at, CameraRig, PlayerState, BODIES};
use crate::progress::{Began, Progress};
use crate::rig::{figure_at, spawn_figure, BodyPart, Outfit, Pose, LEAN, PLAYER_RUN, PLAYER_WALK};
use crate::steps::{Presses, Stepped};
use crate::vehicles::{DrivingState, Vehicle};
use crate::weapons::{Shot, WeaponKind};
use crate::world::CollisionWorld;

const SCALE: f32 = 6.4;
const WIDTH: f32 = 5.0;
pub const HEALTH: f32 = 100.0;
/// What is left to who has been helped up, and what comes back in a step of
/// peace, after so many steps.
const HELPED_UP: f32 = 60.0;
const HEALS: f32 = 0.2;
const PEACE: u32 = 150;
/// As fast as the player, and a little more to catch up.
const RUN: f32 = 6.5;
const STROLL: f32 = 2.2;
/// They stop this close to the player and set off again from this far. The
/// second one keeps behind the first.
const CLOSE: [f32; 2] = [44.0, 64.0];
const SET_OFF: f32 = 34.0;
const HURRY: f32 = 130.0;
/// From here they do not find back by themselves, but turn up again.
const LOST: f32 = 900.0;
/// How far around the player they turn up.
const NEAR: f32 = 170.0;
const FAR: f32 = 400.0;
/// Steps after which they no longer mind being seen as they turn up.
const IN_A_HURRY: u32 = 90;
/// Steps until they are there after a call, and after they got lost.
const COMES: u32 = 75;
const COMES_BACK: u32 = 40;
/// Whom they fight, how close they go, and how far from the player.
const SIGHT: f32 = 330.0;
const RANGE: f32 = 170.0;
const LEASH: f32 = 280.0;
/// Steps until everybody sits in the car.
const GETS_IN: u32 = 45;
/// This close the player can help somebody up; so long they wait for it, and
/// so long they rest at home if nobody comes.
const HELP_REACH: f32 = 26.0;
const WAITS: u32 = 1200;
const RESTS: u32 = 1800;
/// Whoever was sent home is gone after so many steps.
const LEAVES: u32 = 150;
const STEPS_PER_SECOND: f32 = 30.0;
/// The tail swings on this joint, in model units.
const TAIL: Vec3 = Vec3::new(-0.2, 0.0, -0.2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Friend {
    Binnibon,
    Gomez,
}

/// What they say, with the voices the user recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    BinnibonAnswers,
    BinnibonComes,
    BinnibonForEric,
    BinnibonForFranky,
    BinnibonEric,
    BinnibonFranky,
    BinnibonWestGang,
    BinnibonHelp,
    BinnibonRevive,
    BinnibonGreat,
    GomezAnswers,
    GomezComes,
    GomezHelp,
    GomezRevive,
    GomezBinnibon,
    GomezFranky,
    GomezEric,
    GomezFight,
}

impl Says {
    /// In declaration order: files in `audio/voices/friends`.
    pub const FILES: [&'static str; 18] = [
        "binnibon_answers",
        "binnibon_comes",
        "binnibon_for_eric",
        "binnibon_for_franky",
        "binnibon_eric",
        "binnibon_franky",
        "binnibon_west_gang",
        "binnibon_help",
        "binnibon_revive",
        "binnibon_great",
        "gomez_answers",
        "gomez_comes",
        "gomez_help",
        "gomez_revive",
        "gomez_binnibon",
        "gomez_franky",
        "gomez_eric",
        "gomez_fight",
    ];
}

impl Friend {
    pub const ALL: [Self; 2] = [Self::Binnibon, Self::Gomez];

    pub fn name(self) -> &'static str {
        match self {
            Self::Binnibon => "Dominic Binnibon",
            Self::Gomez => "Jango Gomez",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Binnibon => "BINNIBON",
            Self::Gomez => "GOMEZ",
        }
    }

    pub fn photo(self) -> String {
        self.picture("photo")
    }

    fn picture(self, of: &str) -> String {
        format!("friend_{}_{of}", self.short().to_lowercase())
    }

    fn gun(self) -> WeaponKind {
        match self {
            Self::Binnibon => WeaponKind::Mk23,
            Self::Gomez => WeaponKind::Ak47,
        }
    }

    /// Steps between two shots, and how many follow each other at once.
    fn rhythm(self) -> (u32, u32) {
        match self {
            Self::Binnibon => (17, 1),
            Self::Gomez => (34, 3),
        }
    }

    fn calls(self, hero: Hero) -> Says {
        match (self, hero) {
            (Self::Binnibon, Hero::Eric) => Says::BinnibonEric,
            (Self::Binnibon, Hero::Franky) => Says::BinnibonFranky,
            (Self::Gomez, Hero::Eric) => Says::GomezEric,
            (Self::Gomez, Hero::Franky) => Says::GomezFranky,
        }
    }

    fn comes(self) -> Says {
        match self {
            Self::Binnibon => Says::BinnibonComes,
            Self::Gomez => Says::GomezComes,
        }
    }

    /// On the phone. They recorded a greeting only for Eric.
    fn answers(self, hero: Hero) -> Vec<Says> {
        match (self, hero) {
            (Self::Binnibon, Hero::Eric) => vec![Says::BinnibonAnswers],
            (Self::Gomez, Hero::Eric) => vec![Says::GomezAnswers],
            (friend, Hero::Franky) => vec![friend.calls(hero), friend.comes()],
        }
    }

    /// When a fight begins, with the law or with a gang.
    fn fights(self, hero: Hero, law: bool) -> Says {
        match (self, law) {
            (Self::Binnibon, false) => Says::BinnibonWestGang,
            (Self::Binnibon, true) if hero == Hero::Eric => Says::BinnibonForEric,
            (Self::Binnibon, true) => Says::BinnibonForFranky,
            (Self::Gomez, true) => Says::GomezFight,
            (Self::Gomez, false) => self.calls(hero),
        }
    }

    fn cries(self, again: bool) -> Says {
        match (self, again) {
            (Self::Binnibon, false) => Says::BinnibonHelp,
            (Self::Binnibon, true) => Says::BinnibonRevive,
            (Self::Gomez, false) => Says::GomezHelp,
            (Self::Gomez, true) => Says::GomezRevive,
        }
    }
}

/// Where a friend is right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Home,
    /// So many steps until they can be called again.
    Rests(u32),
    /// So many steps until they turn up; below zero they look for a place.
    Comes(i32),
    Here,
}

#[derive(Resource, Default)]
pub struct Companions {
    status: [Status; 2],
    /// Who has been told to go home.
    dismissed: [bool; 2],
    /// Who still has to say hello.
    greets: [bool; 2],
    ways: Ways,
    /// What is to be said next, and by whom if not on the phone.
    talk: VecDeque<(Says, Option<Friend>)>,
    /// Steps until the next word, and until they are heard about a fight or
    /// about the player's wounds again.
    speaking: u32,
    war_cry: u32,
    worry: u32,
    /// Since when they have been fighting, and since when all is quiet.
    fighting: u32,
    quiet: u32,
    /// Which game this is, as `Began` counts them.
    game: u64,
}

impl Companions {
    pub fn status(&self, friend: Friend) -> Status {
        self.status[friend as usize]
    }

    /// They pick up the phone, and are on their way.
    pub fn invite(&mut self, friend: Friend, hero: Hero) {
        self.talk.clear();
        self.speaking = 0;
        self.talk.extend(friend.answers(hero).into_iter().map(|line| (line, None)));
        self.dismissed[friend as usize] = false;
        // Franky has heard it on the phone already.
        self.greets[friend as usize] = hero == Hero::Eric;
        self.status[friend as usize] = Status::Comes(COMES as i32);
    }

    pub fn send_home(&mut self, friend: Friend) {
        match self.status(friend) {
            Status::Here => self.dismissed[friend as usize] = true,
            Status::Comes(_) => self.status[friend as usize] = Status::Home,
            _ => {}
        }
    }

    fn say(&mut self, line: Says, friend: Friend) {
        if self.talk.len() < 2 {
            self.talk.push_back((line, Some(friend)));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Well,
    /// Lies on the ground, for so many steps.
    Down(u32),
    /// Walks off, for so many steps.
    Leaves(u32),
}

#[derive(Component)]
pub struct Companion {
    pub friend: Friend,
    pub position: Vec2,
    direction: f32,
    velocity: Vec2,
    health: f32,
    state: State,
    /// Steps since they were hurt.
    unhurt: u32,
    /// Sits in the player's car.
    rides: bool,
    /// Steps the player has been in the car.
    boarding: u32,
    walks: bool,
    waypoint: Waypoint,
    /// Whom they aim at, how long until the next shot, and how many of a burst
    /// are left.
    aims: Option<Entity>,
    trigger: u32,
    burst: u32,
    /// Steps without getting any closer.
    stuck: u32,
    best: f32,
}

impl Companion {
    fn new(friend: Friend, position: Vec2, direction: f32) -> Self {
        Self {
            friend,
            position,
            direction,
            velocity: Vec2::ZERO,
            health: HEALTH,
            state: State::Well,
            unhurt: PEACE,
            rides: false,
            boarding: 0,
            walks: true,
            waypoint: Waypoint::default(),
            aims: None,
            trigger: 10,
            burst: 0,
            stuck: 0,
            best: f32::MAX,
        }
    }

    /// On their feet, where a bullet can reach them.
    pub fn stands(&self) -> bool {
        !self.rides && !matches!(self.state, State::Down(_))
    }

    /// Somewhere to be seen, for the map in the corner.
    pub fn on_the_street(&self) -> bool {
        !self.rides
    }

    pub fn covers(&self, point: Vec2, z: f32) -> bool {
        self.stands() && self.position.distance(point) < 8.0 && (0.0..36.0).contains(&z)
    }

    pub fn hurt(&mut self, damage: f32) {
        if !self.stands() {
            return;
        }
        self.unhurt = 0;
        self.health -= damage;
        if self.health <= 0.0 {
            self.health = 0.0;
            self.state = State::Down(0);
            self.velocity = Vec2::ZERO;
            (self.aims, self.burst) = (None, 0);
        }
    }

    fn help_up(&mut self) {
        self.state = State::Well;
        self.health = HELPED_UP;
        self.unhurt = 0;
        (self.stuck, self.best) = (0, f32::MAX);
    }
}

/// Upper body and gun while they aim.
#[derive(Component)]
pub(crate) struct Aiming(Entity);

/// Carries head and ears, which sit a little lower on an aiming body.
#[derive(Component)]
pub(crate) struct CatHead(Entity);

#[derive(Component)]
pub(crate) struct Tail(Entity);

fn outfit(library: &mut Library, friend: Friend) -> Outfit {
    let body = library.solid(&friend.picture("body"));
    let legs = library.solid(&friend.picture("legs"));
    // Eric's, down to the last limb.
    let mut outfit = Hero::Eric.outfit(library);
    outfit.torso = vec![(library.part("friend_body", [SCALE; 3], [0.1, 0.0, 0.0]), body.clone())];
    for shape in outfit.arms.iter_mut().chain(&mut outfit.forearms).flatten() {
        shape.1 = body.clone();
    }
    let lower = outfit.thighs.iter_mut().chain(&mut outfit.shins).flatten();
    for shape in lower.chain(&mut outfit.pelvis) {
        shape.1 = legs.clone();
    }
    outfit
}

fn spawn(commands: &mut Commands, library: &mut Library, friend: Friend, at: Vec2, direction: f32) -> Entity {
    let clothes = outfit(library, friend);
    let place = figure_at(at, 0.0, direction);
    let root = commands
        .spawn((
            Companion::new(friend, at, direction),
            Pose { waist_change: 0.5, max_change: 5.0, ..default() },
            Visibility::default(),
            Stepped::new(place),
            place,
        ))
        .id();
    let sockets = spawn_figure(commands, root, &clothes);
    spawn_shadow(commands, library, root);
    let still = Transform::default();
    let head = commands
        .spawn((CatHead(root), Stepped::new(still), still, Visibility::default(), ChildOf(sockets.body)))
        .id();
    let face = library.solid(&friend.picture("face"));
    for (model, material) in [("friend_head", face), ("friend_ears", library.solid("friend_ears"))] {
        commands.spawn((
            Mesh3d(library.part(model, [SCALE; 3], [0.0; 3])),
            MeshMaterial3d(material),
            Transform::default(),
            ChildOf(head),
        ));
    }
    let at = tail_at(0.0, 0.0);
    commands.spawn((
        Tail(root),
        Mesh3d(library.part("friend_tail", [SCALE; 3], [0.3, 0.0, 0.16])),
        MeshMaterial3d(library.solid(&friend.picture("fur"))),
        Stepped::new(at),
        at,
        ChildOf(sockets.body),
    ));
    let gun = friend.gun();
    let body = if gun == WeaponKind::Ak47 { "friend_aim_long" } else { "friend_aim_pistol" };
    let skin = library.solid(&friend.picture("body"));
    for (model, material) in [(body, skin), (gun.aimed_model(), library.solid(gun.texture()))] {
        commands.spawn((
            Aiming(root),
            Mesh3d(library.part(model, [SCALE; 3], [0.1, 0.0, 0.0])),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(sockets.body),
        ));
    }
    root
}

/// The tail swings to the sides, and rises behind who runs.
fn tail_at(swing: f32, lift: f32) -> Transform {
    Transform::from_translation(gm_to_bevy((TAIL * SCALE).to_array())).with_rotation(
        Quat::from_rotation_y(swing.to_radians()) * Quat::from_rotation_z(-lift.to_radians()),
    )
}

/// Whether there is a seat for somebody else.
fn has_seats(vehicle: &Vehicle) -> bool {
    let spec = vehicle.spec;
    !spec.can_wheelie() && !spec.floats() && !spec.has_cannon() && spec.spills_above(false).is_none()
}

/// Helping somebody up comes before getting into a car. Runs before the keys
/// are used up.
pub fn help_up(
    mut presses: ResMut<Presses>,
    mut companions: ResMut<Companions>,
    mut notices: ResMut<Notices>,
    audio: Res<GameAudio>,
    (crime, driving, player, progress): (
        Res<Crime>,
        Res<DrivingState>,
        Res<PlayerState>,
        Res<Progress>,
    ),
    mut friends: Query<(&mut Companion, &mut Pose)>,
) {
    if driving.active.is_some() || !crime.alive() || player.down() {
        return;
    }
    let here = player.position();
    let near = friends
        .iter_mut()
        .filter(|(one, _)| matches!(one.state, State::Down(_)) && one.position.distance(here) < HELP_REACH)
        .min_by(|(one, _), (other, _)| {
            one.position.distance(here).total_cmp(&other.position.distance(here))
        });
    let Some((mut one, mut pose)) = near else { return };
    notices.offer = format!("{{enter}}  HELP {} UP", one.friend.short());
    if !std::mem::take(&mut presses.enter) {
        return;
    }
    one.help_up();
    pose.max_change = 12.0;
    audio.play(Sfx::Pickup);
    let thanks = match one.friend {
        Friend::Binnibon => Says::BinnibonGreat,
        Friend::Gomez => one.friend.calls(progress.hero),
    };
    companions.talk.clear();
    companions.say(thanks, one.friend);
}

/// Free ground around the player from where there is a way to them.
fn turns_up(
    world: &CollisionWorld,
    ways: &Ways,
    cars: &[&Vehicle],
    here: Vec2,
    yaw: f32,
    seen: bool,
    rng: &mut impl Rng,
) -> Option<Vec2> {
    (0..12)
        .map(|_| (rng.gen_range(0.0..360.0f32), rng.gen_range(NEAR..FAR)))
        .map(|(way, far)| (way, here + direction_vector(way) * far))
        .filter(|(way, at)| seen || turn_between(yaw, *way).abs() > 50.0 || !world.sees(here, *at))
        .map(|(_, at)| at)
        .find(|at| {
            !solid_at(world, at.x, at.y, 9.0)
                && !world.in_sea(*at)
                && !cars.iter().any(|car| car.covers(*at, 14.0))
                && !ways.route(*at).is_empty()
        })
}

/// Beside the car, where there is room.
fn gets_out(car: Option<&Vehicle>, world: &CollisionWorld, player: Vec2, others: &[(Entity, Vec2)]) -> Vec2 {
    let around = |middle: Vec2, near: f32| {
        (0..16).map(move |turn| middle + direction_vector(turn as f32 * 22.5) * near)
    };
    let beside = car.into_iter().flat_map(|car| {
        let side = direction_vector(car.motion.heading).perp() * (car.half.y + 13.0);
        [car.position + side, car.position - side]
    });
    beside
        .chain(around(player, 26.0))
        .chain(around(player, 48.0))
        .find(|at| {
            !solid_at(world, at.x, at.y, 7.0)
                && at.distance(player) > BODIES
                && at.distance(player) < 140.0
                && !car.is_some_and(|car| car.covers(*at, 6.0))
                && others.iter().all(|(_, other)| other.distance(*at) > BODIES)
        })
        .unwrap_or(player)
}

/// One step on foot; whoever is in the way is walked around.
fn walk(one: &mut Companion, goal: Vec2, speed: f32, around: &Around, ways: &Ways) {
    let here = one.position;
    let way = one.waypoint.follow(ways, around.world, here, goal);
    one.direction = around.heading(here, way.unwrap_or(goal), speed, way.is_some());
    one.velocity = direction_vector(one.direction) * speed;
}

fn step(one: &mut Companion, around: &Around, player: Option<Vec2>) {
    let world = around.world;
    let here = one.position;
    if blocked_at(world, here.x, here.y, WIDTH) {
        if let Some(out) = around.out_of_wall(here) {
            one.position += (out - here).clamp_length_max(4.0);
        }
        return;
    }
    let free = |at: Vec2| {
        !blocked_at(world, at.x, at.y, WIDTH)
            && !around.cars.iter().any(|car| {
                car.motion.speed() <= 2.0 && car.covers(at, WIDTH) && !car.covers(here, WIDTH)
            })
    };
    // They make room for the player and for each other.
    let mut aside = around.apart(here);
    if let Some(player) = player.filter(|at| at.distance(here) < BODIES + 4.0) {
        aside += (here - player).normalize_or(Vec2::X) * 2.5;
    }
    if aside != Vec2::ZERO && free(here + aside) {
        one.position += aside;
    }
    let next = one.position + one.velocity;
    let meets = player.is_some_and(|at| at.distance(next) < BODIES && at.distance(next) < at.distance(here));
    if free(next) && !around.somebody(one.position, next) && !meets {
        one.position = next;
    } else {
        one.velocity = Vec2::ZERO;
    }
}

/// Everything the friends do in a step.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn accompany(
    mut commands: Commands,
    mut library: Library,
    mut companions: ResMut<Companions>,
    (collision, audio, place, camera): (
        Res<CollisionWorld>,
        Res<GameAudio>,
        Res<Place>,
        Res<CameraRig>,
    ),
    (crime, player, driving, progress, began): (
        Res<Crime>,
        Res<PlayerState>,
        Res<DrivingState>,
        Res<Progress>,
        Res<Began>,
    ),
    mut notices: ResMut<Notices>,
    mut shots: MessageWriter<Shot>,
    mut effects: MessageReader<Effect>,
    vehicles: Query<(Entity, &Vehicle)>,
    peds: Query<(Entity, &Ped)>,
    mut friends: Query<(Entity, &mut Companion, &mut Stepped, &mut Pose, &mut Visibility)>,
) {
    let companions = &mut *companions;
    let mut rng = rand::thread_rng();
    let hero = progress.hero;
    if companions.game != began.count {
        // Another game: nobody has been called yet.
        for (entity, ..) in &friends {
            commands.entity(entity).despawn();
        }
        *companions = Companions { game: began.count, ..default() };
        effects.clear();
        return;
    }
    for status in &mut companions.status {
        if let Status::Rests(steps) = status {
            *status = if *steps > 0 { Status::Rests(*steps - 1) } else { Status::Home };
        }
    }
    speak(companions, &audio, &player, &friends);
    let blasts: Vec<(Vec2, f32)> = effects
        .read()
        .filter_map(|effect| match effect {
            Effect::Explosion { at, power, .. } => Some((*at, *power)),
            _ => None,
        })
        .collect();
    let gone = |status: &Status| matches!(status, Status::Home | Status::Rests(_));
    // They wait outside while the player is in a building.
    if companions.status.iter().all(gone) || place.indoors() {
        return;
    }

    let here = player.position();
    let cars: Vec<&Vehicle> = vehicles.iter().map(|(_, vehicle)| vehicle).collect();
    let car = driving.active.and_then(|active| vehicles.get(active).ok()).map(|(_, vehicle)| vehicle);
    let on_foot = car.is_none() && crime.alive() && !player.swimming() && player.z < 20.0;
    companions.ways.renew(here, &collision, &cars, &[], PACE);

    for friend in Friend::ALL {
        let Status::Comes(steps) = companions.status(friend) else { continue };
        let steps = steps - 1;
        companions.status[friend as usize] = Status::Comes(steps);
        let calm = on_foot || car.is_some_and(|car| has_seats(car) && car.motion.speed() < 1.0 && !car.airborne());
        if steps > 0 || !calm {
            continue;
        }
        let seen = steps < -(IN_A_HURRY as i32);
        let at = turns_up(&collision, &companions.ways, &cars, here, camera.yaw, seen, &mut rng);
        if let Some(at) = at {
            spawn(&mut commands, &mut library, friend, at, vector_direction(here - at));
            companions.status[friend as usize] = Status::Here;
        }
    }

    let mut people: Vec<(Entity, Vec2)> = peds
        .iter()
        .filter(|(_, ped)| ped.can_be_hit())
        .map(|(entity, ped)| (entity, ped.position))
        .collect();
    let standing = friends.iter().filter(|(_, one, ..)| one.stands());
    people.extend(standing.map(|(entity, one, ..)| (entity, one.position)));
    let foes: Vec<(Entity, &Ped)> = peds
        .iter()
        .filter(|(_, ped)| crime.alive() && !ped.indoors() && ped.attacks(crime.wanted))
        .collect();
    companions.war_cry = companions.war_cry.saturating_sub(1);
    companions.worry = companions.worry.saturating_sub(1);
    let mut fights = false;
    let mut fell = None;
    let both = friends.iter().count() > 1;

    for (entity, mut one, mut stepped, mut pose, mut visibility) in &mut friends {
        let one = &mut *one;
        let friend = one.friend;
        let around = Around { world: &collision, cars: &cars, people: &people, me: entity };
        one.unhurt = one.unhurt.saturating_add(1);
        for (at, power) in &blasts {
            let distance = at.distance(one.position);
            if distance < 110.0 {
                one.hurt(90.0 * power * (1.0 - distance / 130.0));
            }
        }
        if one.stands() {
            if let Some(car) = cars.iter().find(|car| car.covers(one.position, WIDTH) && car.motion.speed() > 1.0) {
                let side = direction_vector(car.motion.heading).perp();
                let out = if (one.position - car.position).dot(side) < 0.0 { -side } else { side };
                let to = one.position + out * 5.0;
                if !solid_at(&collision, to.x, to.y, WIDTH) {
                    one.position = to;
                }
                // Not the player's, who only wants to park.
                if !car.driven_by_player() && car.motion.speed() > 4.0 && one.unhurt > 20 {
                    one.hurt(car.motion.speed() * 3.0);
                    audio.play_at(Sfx::PedestrianRunOver, one.position.distance(here));
                }
            }
        }
        if std::mem::take(&mut companions.dismissed[friend as usize]) {
            one.state = State::Leaves(0);
            one.aims = None;
        }
        let distance = one.position.distance(here);
        one.velocity = Vec2::ZERO;
        match one.state {
            State::Down(steps) => {
                one.state = State::Down(steps + 1);
                if steps == 0 {
                    fell = Some(friend);
                    companions.talk.clear();
                    companions.say(friend.cries(false), friend);
                } else if steps % 240 == 120 && crime.alive() {
                    companions.say(friend.cries(true), friend);
                }
                fall_dead(&mut pose, steps);
                if steps > WAITS || distance > LOST {
                    commands.entity(entity).despawn();
                    companions.status[friend as usize] = Status::Rests(RESTS);
                    notices.message(format!("{} WAS TAKEN TO THE HOSPITAL", friend.short()));
                }
                continue;
            }
            State::Leaves(steps) => {
                let behind = one.position + (one.position - here).normalize_or(Vec2::X) * 200.0;
                let was_riding = std::mem::take(&mut one.rides);
                if was_riding || steps > LEAVES || distance > 600.0 {
                    commands.entity(entity).despawn();
                    companions.status[friend as usize] = Status::Home;
                    continue;
                }
                one.state = State::Leaves(steps + 1);
                one.direction = around.heading(one.position, behind, STROLL, false);
                one.velocity = direction_vector(one.direction) * STROLL * 1.6;
                step(one, &around, on_foot.then_some(here));
            }
            State::Well => {
                if distance < 110.0 && std::mem::take(&mut companions.greets[friend as usize]) {
                    companions.say(friend.comes(), friend);
                }
                if one.unhurt > PEACE {
                    one.health = (one.health + HEALS).min(HEALTH);
                }
                if let Some(car) = car.filter(|car| has_seats(car)) {
                    one.boarding += 1;
                    if !one.rides && (one.boarding > GETS_IN || distance < car.half.y + 26.0) {
                        one.rides = true;
                        audio.play_at(Sfx::CarDoor, distance.min(200.0));
                    }
                } else if one.rides && on_foot && !player.down() {
                    let left = cars
                        .iter()
                        .copied()
                        .min_by(|a, b| a.position.distance(here).total_cmp(&b.position.distance(here)))
                        .filter(|car| car.position.distance(here) < 90.0);
                    one.position = gets_out(left, &collision, here, &people);
                    one.direction = player.dir;
                    (one.rides, one.boarding, one.walks) = (false, 0, false);
                    (one.stuck, one.best) = (0, f32::MAX);
                    stepped.jump(figure_at(one.position, 0.0, one.direction));
                } else if car.is_none() {
                    one.boarding = 0;
                }
                if one.rides {
                    one.position = here;
                }
                fights |= fight(one, entity, &foes, &collision, car, &mut shots, &mut rng);
                if !one.rides {
                    follow(one, &around, here, player.vel.length(), both, &companions.ways);
                    step(one, &around, on_foot.then_some(here));
                    // Behind a fence, or left behind.
                    let far = one.position.distance(here);
                    if far < one.best - 8.0 || far < CLOSE[1] + SET_OFF {
                        (one.best, one.stuck) = (far, 0);
                    } else {
                        one.stuck += 1;
                    }
                    if far > LOST || one.stuck > 240 && one.aims.is_none() && on_foot {
                        commands.entity(entity).despawn();
                        companions.status[friend as usize] = Status::Comes(COMES_BACK as i32);
                        continue;
                    }
                }
            }
        }
        if let Some(entry) = people.iter_mut().find(|(who, _)| *who == entity) {
            entry.1 = one.position;
        }
        visibility.set_if_neq(if one.rides { Visibility::Hidden } else { Visibility::Inherited });
        let speed = one.velocity.length();
        if speed > 3.0 {
            pose.stride(&PLAYER_RUN, speed / 17.0, -speed);
        } else if speed > 0.1 {
            pose.stride(&PLAYER_WALK, speed / 10.0, -speed);
        } else {
            pose.stand();
        }
        pose.step();
        let roll = -pose.rot[LEAN] * 1.25;
        pose.forearm_roll = if speed > 0.1 && roll <= 24.0 { roll } else { 0.0 };
        stepped.set(figure_at(one.position, 0.0, one.direction));
    }

    // The words that go with it.
    let well = |friend: Friend, friends: &Query<(Entity, &mut Companion, &mut Stepped, &mut Pose, &mut Visibility)>| {
        friends.iter().any(|(_, one, ..)| one.friend == friend && one.state == State::Well)
    };
    if fell == Some(Friend::Binnibon) && well(Friend::Gomez, &friends) {
        companions.say(Says::GomezBinnibon, Friend::Gomez);
    }
    let company: Vec<Friend> = Friend::ALL.into_iter().filter(|friend| well(*friend, &friends)).collect();
    if fights {
        (companions.fighting, companions.quiet) = (companions.fighting + 1, 0);
        if companions.war_cry == 0 && !company.is_empty() {
            let friend = company[rng.gen_range(0..company.len())];
            let law = foes.iter().any(|(_, ped)| ped.kind.crew().is_some());
            companions.say(friend.fights(hero, law), friend);
            companions.war_cry = rng.gen_range(450..900);
        }
    } else {
        companions.quiet += 1;
        if companions.quiet == 60 {
            let won = companions.fighting > 90 && crime.alive() && foes.is_empty();
            if won && company.contains(&Friend::Binnibon) {
                companions.say(Says::BinnibonGreat, Friend::Binnibon);
            }
            companions.fighting = 0;
        }
    }
    let badly = crime.alive() && crime.health < 40.0 && crime.pain > 0.9;
    if badly && companions.worry == 0 && !company.is_empty() {
        let friend = company[rng.gen_range(0..company.len())];
        companions.say(friend.calls(hero), friend);
        companions.worry = 600;
    }
}

/// Squares of the map that are looked at in a step, for the way to the player.
const PACE: usize = 700;

fn speak(
    companions: &mut Companions,
    audio: &GameAudio,
    player: &PlayerState,
    friends: &Query<(Entity, &mut Companion, &mut Stepped, &mut Pose, &mut Visibility)>,
) {
    companions.speaking = companions.speaking.saturating_sub(1);
    if companions.speaking > 0 {
        return;
    }
    let Some((line, who)) = companions.talk.pop_front() else { return };
    let distance = match who {
        // In the phone, right at the ear.
        None => 0.0,
        Some(who) => {
            let one = friends.iter().find(|(_, one, ..)| one.friend == who);
            let Some((_, one, ..)) = one else { return };
            one.position.distance(player.position())
        }
    };
    let seconds = audio.friend(line, distance);
    companions.speaking = (seconds * STEPS_PER_SECOND) as u32 + 8;
    debug!("{who:?} says {line:?}");
}

/// Keep close to the player, or close in on whom they fight.
fn follow(one: &mut Companion, around: &Around, here: Vec2, pace: f32, both: bool, ways: &Ways) {
    let distance = one.position.distance(here);
    let foe = one.aims.and_then(|foe| around.people.iter().find(|(who, _)| *who == foe)).map(|foe| foe.1);
    if let Some(foe) = foe.filter(|_| distance < LEASH) {
        let far = one.position.distance(foe);
        if far > RANGE {
            let heading = around.heading(one.position, foe, STROLL * 1.5, false);
            one.velocity = direction_vector(heading) * STROLL * 1.5;
        }
        one.direction = vector_direction(foe - one.position);
        return;
    }
    // To the door of the car.
    let close = if one.boarding > 0 { 0.0 } else { CLOSE[if both { one.friend as usize } else { 0 }] };
    one.walks = distance > if one.walks { close } else { close + SET_OFF };
    if one.walks {
        let speed = if distance > HURRY || one.boarding > 0 { RUN } else { (pace + 0.4).clamp(STROLL, RUN) };
        walk(one, here, speed, around, ways);
    } else if distance > 1.0 && one.aims.is_none() {
        let turn = turn_between(one.direction, vector_direction(here - one.position));
        one.direction += turn.clamp(-6.0, 6.0);
    }
}

/// Look for whoever is after the player, aim and fire. True while there is
/// somebody.
fn fight(
    one: &mut Companion,
    me: Entity,
    foes: &[(Entity, &Ped)],
    world: &CollisionWorld,
    car: Option<&Vehicle>,
    shots: &mut MessageWriter<Shot>,
    rng: &mut impl Rng,
) -> bool {
    let here = one.position;
    let foe = foes
        .iter()
        .filter(|(_, ped)| ped.position.distance(here) < SIGHT && world.sees(here, ped.position))
        .min_by(|a, b| a.1.position.distance(here).total_cmp(&b.1.position.distance(here)));
    let Some((foe, ped)) = foe else {
        (one.aims, one.burst) = (None, 0);
        return false;
    };
    if one.aims.is_none() {
        // It takes them a moment to draw.
        one.trigger = 12;
    }
    one.aims = Some(*foe);
    one.trigger = one.trigger.saturating_sub(1);
    if one.trigger > 0 {
        return true;
    }
    let (pause, burst) = one.friend.rhythm();
    if one.burst == 0 {
        one.burst = burst;
    }
    one.burst -= 1;
    one.trigger = if one.burst > 0 { 4 } else { pause + rng.gen_range(0..10) };
    let way = (ped.position - here).normalize_or(Vec2::X);
    // Out of the window, over the side of the car.
    let ahead = car.filter(|_| one.rides).map_or(17.0, |car| car.half.y + 12.0);
    let miss = way.perp() * rng.gen_range(-6.0..6.0);
    let target = (ped.position + miss).extend(20.0);
    shots.write(Shot::by_friend(me, one.friend.gun(), here + way * ahead, target));
    true
}

/// Shows the body that aims, or the one that walks, and moves the tail.
#[allow(clippy::type_complexity)]
pub fn dress_friends(
    mut beat: Local<f32>,
    friends: Query<(Entity, &Companion)>,
    mut parts: Query<(&BodyPart, &mut Visibility), Without<Aiming>>,
    mut aiming: Query<(&Aiming, &mut Visibility), Without<BodyPart>>,
    mut heads: Query<(&CatHead, &mut Stepped), Without<Tail>>,
    mut tails: Query<(&Tail, &mut Stepped), Without<CatHead>>,
) {
    if friends.is_empty() {
        return;
    }
    *beat += 1.0;
    let show = |visible| if visible { Visibility::Inherited } else { Visibility::Hidden };
    let aims = |one: &Companion| one.aims.is_some() && !one.rides;
    for (part, mut visibility) in &mut parts {
        if let Ok((_, one)) = friends.get(part.owner) {
            visibility.set_if_neq(show(!aims(one)));
        }
    }
    for (body, mut visibility) in &mut aiming {
        if let Ok((_, one)) = friends.get(body.0) {
            visibility.set_if_neq(show(aims(one)));
        }
    }
    for (head, mut stepped) in &mut heads {
        if let Ok((_, one)) = friends.get(head.0) {
            let lower = aims(one) && one.friend.gun() != WeaponKind::Ak47;
            stepped.set(if lower { WeaponKind::Pistol.aiming_head() } else { Transform::default() });
        }
    }
    for (tail, mut stepped) in &mut tails {
        if let Ok((_, one)) = friends.get(tail.0) {
            let speed = one.velocity.length();
            let swing = (*beat * 0.1 + one.friend as usize as f32 * 2.0).sin() * 16.0
                + (*beat * 0.45).sin() * speed * 2.0;
            let down = matches!(one.state, State::Down(_));
            stepped.set(tail_at(if down { 12.0 } else { swing }, speed * 5.0));
        }
    }
}

/// So that nothing has to be loaded when somebody turns up.
pub fn setup_companions(mut library: Library) {
    for friend in Friend::ALL {
        outfit(&mut library, friend);
        for picture in ["face", "fur"] {
            library.solid(&friend.picture(picture));
        }
    }
    for model in ["friend_head", "friend_ears"] {
        library.part(model, [SCALE; 3], [0.0; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;

    fn friend(position: Vec2) -> Companion {
        Companion::new(Friend::Binnibon, position, 0.0)
    }

    #[test]
    fn their_looks_and_words_are_there() {
        let root = asset_root();
        for model in ["head", "ears", "tail", "body", "aim_pistol", "aim_long"] {
            assert!(root.join(format!("models/friend_{model}.mod")).exists(), "{model}");
        }
        assert!(root.join("textures/friend_ears.png").exists());
        for friend in Friend::ALL {
            for of in ["face", "fur", "body", "legs", "photo"] {
                let name = friend.picture(of);
                assert!(root.join(format!("textures/{name}.png")).exists(), "{name}");
            }
        }
        assert_eq!(Says::GomezFight as usize + 1, Says::FILES.len());
    }

    #[test]
    fn everybody_speaks_with_their_own_voice_and_every_word_is_used() {
        let mut used = Vec::new();
        for friend in Friend::ALL {
            let mut lines = vec![friend.comes(), friend.cries(false), friend.cries(true)];
            for hero in [Hero::Eric, Hero::Franky] {
                lines.extend(friend.answers(hero));
                lines.extend([friend.calls(hero), friend.fights(hero, true), friend.fights(hero, false)]);
            }
            let own = friend.short().to_lowercase();
            for line in &lines {
                assert!(Says::FILES[*line as usize].starts_with(&own), "{line:?}");
            }
            used.extend(lines);
        }
        // Said elsewhere: after help or a fight, and when the other one falls.
        used.extend([Says::BinnibonGreat, Says::GomezBinnibon]);
        for number in 0..Says::FILES.len() {
            assert!(used.iter().any(|line| *line as usize == number), "{}", Says::FILES[number]);
        }
        // Nobody calls Franky Eric.
        for friend in Friend::ALL {
            let to_franky = friend.answers(Hero::Franky).into_iter().chain([
                friend.calls(Hero::Franky),
                friend.fights(Hero::Franky, true),
                friend.fights(Hero::Franky, false),
            ]);
            for line in to_franky {
                assert!(!Says::FILES[line as usize].contains("eric"), "{line:?}");
                assert!(!matches!(line, Says::BinnibonAnswers | Says::GomezAnswers));
            }
        }
    }

    #[test]
    fn a_call_brings_them_and_another_sends_them_home() {
        let mut companions = Companions::default();
        assert_eq!(companions.status(Friend::Gomez), Status::Home);
        companions.invite(Friend::Gomez, Hero::Eric);
        assert_eq!(companions.status(Friend::Gomez), Status::Comes(COMES as i32));
        assert_eq!(companions.status(Friend::Binnibon), Status::Home);
        companions.send_home(Friend::Gomez);
        assert_eq!(companions.status(Friend::Gomez), Status::Home);
    }

    #[test]
    fn they_fall_and_can_be_helped_up() {
        let mut one = friend(Vec2::new(4500.0, 9500.0));
        one.hurt(40.0);
        assert!(one.stands() && one.covers(one.position, 20.0));
        one.hurt(70.0);
        assert_eq!(one.state, State::Down(0));
        assert!(!one.stands() && !one.covers(one.position, 20.0));
        one.hurt(70.0);
        one.help_up();
        assert!(one.stands());
        assert_eq!(one.health, HELPED_UP);
    }

    /// Runs them after a player who stands still. Returns the closest they got.
    fn run_after(from: Vec2, goal: Vec2, steps: u32) -> f32 {
        let world = crate::world::town_collision();
        let mut ways = Ways::default();
        for _ in 0..200 {
            ways.renew(goal, &world, &[], &[], PACE);
        }
        let free = |at: &Vec2| !solid_at(&world, at.x, at.y, 8.0) && !ways.route(*at).is_empty();
        let from = (0..80).map(|n| from + direction_vector(n as f32 * 45.0) * n as f32 * 2.0).find(free);
        let mut one = friend(from.expect("no free ground there"));
        let mut closest = f32::MAX;
        for _ in 0..steps {
            ways.renew(goal, &world, &[], &[], PACE);
            let me = Entity::from_raw_u32(7).unwrap();
            let around = Around { world: &world, cars: &[], people: &[], me };
            one.velocity = Vec2::ZERO;
            follow(&mut one, &around, goal, 0.0, false, &ways);
            step(&mut one, &around, Some(goal));
            assert!(!world.blocked(one.position.x, one.position.y), "in a wall at {}", one.position);
            assert!(one.position.distance(goal) >= BODIES - 1.0);
            closest = closest.min(one.position.distance(goal));
        }
        closest
    }

    #[test]
    fn they_find_the_player_and_keep_a_little_away() {
        for (from, goal) in [
            (Vec2::new(4800.0, 9500.0), Vec2::new(4500.0, 9500.0)),
            (Vec2::new(3872.0, 6100.0), Vec2::new(3872.0, 6400.0)),
            (Vec2::new(5930.0, 4060.0), Vec2::new(5930.0, 3760.0)),
        ] {
            let closest = run_after(from, goal, 400);
            assert!(closest <= CLOSE[0] + 1.0, "{from} got only as close as {closest}");
            assert!(closest > CLOSE[0] - RUN - 1.0, "{from} came as close as {closest}");
        }
    }

    #[test]
    fn they_turn_up_out_of_sight_on_free_ground() {
        let world = crate::world::town_collision();
        let goal = Vec2::new(4500.0, 9500.0);
        let mut ways = Ways::default();
        for _ in 0..200 {
            ways.renew(goal, &world, &[], &[], PACE);
        }
        let mut rng = rand::thread_rng();
        let mut found = 0;
        for _ in 0..60 {
            let Some(at) = turns_up(&world, &ways, &[], goal, 90.0, false, &mut rng) else { continue };
            found += 1;
            assert!((NEAR - 1.0..FAR + 1.0).contains(&at.distance(goal)));
            assert!(!solid_at(&world, at.x, at.y, WIDTH) && !world.in_sea(at));
            let way = vector_direction(at - goal);
            assert!(turn_between(90.0, way).abs() > 49.0 || !world.sees(goal, at));
        }
        assert!(found > 40, "{found} of 60");
    }

    #[test]
    fn they_get_out_beside_the_car() {
        let world = crate::world::town_collision();
        let place = Vec2::new(4500.0, 9500.0);
        let car = crate::vehicles::parked(&crate::vehicles::MUSTANG, place, 0.0);
        let player = place + Vec2::new(0.0, car.half.y + 13.0);
        let at = gets_out(Some(&car), &world, player, &[]);
        assert!(!car.covers(at, 4.0) && at.distance(player) > BODIES);
        let other = [(Entity::from_raw_u32(1).unwrap(), at)];
        assert!(gets_out(Some(&car), &world, player, &other).distance(at) > BODIES);
        assert!(has_seats(&car));
    }
}
