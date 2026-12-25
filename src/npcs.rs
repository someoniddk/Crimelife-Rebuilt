//! Everybody else in town: how they walk about, panic, fight and die.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::chatter::{Occasion, Provoked};
use crate::cities::City;
use crate::clock::Clock;
use crate::crime::Crime;
use crate::effects::Effect;
use crate::flames::set_alight;
use crate::library::Library;
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{blocked_at, CameraRig, PlayerState, BODIES};
use crate::rig::{
    figure_at, spawn_figure, BodyPart, Outfit, Pose, LEAN, LEFT_SHIN, LEFT_THIGH,
    PED_RUN, PED_WALK, RIGHT_SHIN, RIGHT_THIGH,
};
use crate::roads::Lane;
use crate::steps::Stepped;
use crate::street::Struck;
use crate::vehicles::{Spill, Vehicle};
use crate::weapons::{Shot, WeaponKind, WeaponState};
use crate::world::{room_objects, CollisionWorld};

const SCALE: f32 = 6.4;
const MOST_PEDS: usize = 8;
const VANISH_DISTANCE: f32 = 1100.0;
/// Within this distance people run from gunfire, and police take notice.
pub const EARSHOT: f32 = 460.0;
const PANIC_STEPS: u32 = 80;
/// With a gun pointed at them, people freeze after this many steps, and lose
/// their nerve after 3 to 5 seconds. Then they run for a while.
const FREEZE_STEPS: u32 = 12;
const NERVE_STEPS: std::ops::RangeInclusive<u32> = 90..=150;
const FLIGHT_STEPS: u32 = 2 * PANIC_STEPS;
/// How far off the middle of the screen they may be, in room pixels.
const SIGHTS_WIDTH: f32 = 14.0;
/// From here people see who did it.
const WITNESSES: f32 = 350.0;
/// `burningman` runs at 4 while its `heal` goes from 20 down by 0.5 a step;
/// then it falls, slows down by 0.8 a step, and burns out when its
/// `deathtime` has gone from 50 below 10.
const BURNING_SPEED: f32 = 4.0;
const BURN_STEPS: u32 = 39;
const FALL_STEPS: u32 = 40;
const BURNING_SLOWS: f32 = 0.8;
/// What burnt people look like, `background1423`.
const CHARRED: &str = "b_background1423";
/// `santhat` and `background1944`: what townspeople wear while it snows.
const SANTA_HAT: (&str, &str) = ("santhat", "b_background1944");
/// `burningman` leaves three notes, not one.
const BURNT_MONEY: usize = 3;
const WIDTH: f32 = 5.0;
const GANG_LOOKS: usize = 3;
/// One passer-by in this many belongs to the West Gang.
const GANG_SHARE: u32 = 6;
/// The West Gang notices the player from here.
const GANG_SIGHT: f32 = 700.0;

/// Those who work for the law.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crew {
    Cop,
    Fbi,
    Army,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PedKind {
    /// Each with the number of the texture they wear.
    Man(usize),
    TallMan(usize),
    Woman(usize),
    FatWoman(usize),
    Law(Crew),
    /// A member of the West Gang. Those on the street mind their own business
    /// until the player shoots at them; those of a mission do not wait for that.
    Gang(usize),
}

impl PedKind {
    pub(crate) fn civilian(rng: &mut impl Rng) -> Self {
        match rng.gen_range(0..4) {
            0 => Self::Man(rng.gen_range(0..5)),
            1 => Self::TallMan(rng.gen_range(0..3)),
            2 => Self::Woman(rng.gen_range(0..4)),
            _ => Self::FatWoman(rng.gen_range(0..4)),
        }
    }

    /// Who is out on the street depends on how badly the player is wanted.
    fn passer_by(wanted: u8, rng: &mut impl Rng) -> Self {
        let law = match wanted {
            5.. if rng.gen_bool(0.5) => Some(Crew::Army),
            3..=4 if rng.gen_bool(0.5) => Some(if rng.gen_bool(0.5) { Crew::Fbi } else { Crew::Cop }),
            1..=2 if rng.gen_bool(0.4) => Some(Crew::Cop),
            0 if rng.gen_bool(0.15) => Some(Crew::Cop),
            _ => None,
        };
        match law {
            Some(crew) => Self::Law(crew),
            None if rng.gen_ratio(1, GANG_SHARE) => Self::Gang(rng.gen_range(0..GANG_LOOKS)),
            None => Self::civilian(rng),
        }
    }

    fn health(self) -> f32 {
        match self {
            Self::Law(Crew::Fbi) => 35.0,
            Self::Law(Crew::Army) => 50.0,
            _ => 20.0,
        }
    }

    pub fn crew(self) -> Option<Crew> {
        match self {
            Self::Law(crew) => Some(crew),
            _ => None,
        }
    }

    /// `pedman1`, `pedman2`, `pedwoman` and `pedwomanfat1` put on a Santa hat
    /// in the snow; the police and the West Gang do not.
    fn is_festive(self) -> bool {
        matches!(self, Self::Man(_) | Self::TallMan(_) | Self::Woman(_) | Self::FatWoman(_))
    }

    pub fn is_woman(self) -> bool {
        matches!(self, Self::Woman(_) | Self::FatWoman(_))
    }

    pub(crate) fn body_texture(self) -> String {
        match self {
            Self::Gang(look) => format!("s_tex_gangmemb_{look}"),
            Self::Man(look) => format!("s_tex_peds_{look}"),
            Self::TallMan(look) => format!("s_tex_peds2_{look}"),
            Self::Woman(look) | Self::FatWoman(look) => format!("s_tex_pedsfemales_{look}"),
            Self::Law(Crew::Cop) => "s_tex_cop_0".into(),
            Self::Law(Crew::Fbi) => "s_tex_fbi_0".into(),
            Self::Law(Crew::Army) => "s_tex_army_0".into(),
        }
    }

    pub(crate) fn legs_texture(self) -> &'static str {
        match self {
            Self::Man(1) | Self::TallMan(1) => "s_tex_pllegs_1",
            Self::Man(2) | Self::TallMan(2) => "s_tex_pllegs_2",
            Self::Man(3) => "s_tex_pllegs_3",
            Self::Man(4) => "s_tex_pllegs_4",
            Self::Law(Crew::Army) => "s_tex_pllegs_5",
            _ => "s_tex_pllegs_0",
        }
    }

    fn torso_model(self) -> &'static str {
        match self {
            Self::Man(_) | Self::Gang(_) => "ped1",
            Self::TallMan(_) => "ped2",
            Self::Woman(_) => "pedwmnbody",
            Self::FatWoman(_) => "ped2fat",
            Self::Law(_) => "policebody",
        }
    }

    fn skirt_model(self) -> Option<&'static str> {
        match self {
            Self::Woman(_) => Some("pedwmnfousta"),
            Self::FatWoman(_) => Some("ped2fatfousta"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Alive,
    /// Hit by a car or a blast; falls back down to the ground.
    Flying { climb: f32, spin: f32 },
    /// Shot: first to the knees, then onto the face.
    Dying { steps: u32 },
    /// On fire: runs straight on, then falls and burns out.
    Burning { steps: u32 },
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mood {
    Walking,
    Standing,
}

#[derive(Component)]
pub struct Ped {
    pub kind: PedKind,
    pub position: Vec2,
    pub z: f32,
    direction: f32,
    velocity: Vec2,
    health: f32,
    state: State,
    mood: Mood,
    /// Steps until the mood changes.
    mood_steps: u32,
    panic: u32,
    flinch: u32,
    /// Builds up until the police fire, `canshoot`.
    trigger: f32,
    burst: u32,
    /// The player has come into sight once.
    noticed: bool,
    /// Of the West Gang: out to kill the player.
    grudge: bool,
    /// Of the West Gang: waits where a mission put them.
    posted: bool,
    /// The player is to blame for the death.
    by_player: bool,
    /// Has been on fire: black all over.
    charred: bool,
    /// Steps without small talk or complaints.
    quiet: u32,
    /// Steps they have been looking into the player's gun, and how many they
    /// can bear.
    aimed_at: u32,
    nerve: u32,
    /// Figure below the root, replaced when run over.
    figure: Entity,
}

impl Ped {
    pub fn alive(&self) -> bool {
        self.state == State::Alive
    }

    pub fn burning(&self) -> bool {
        matches!(self.state, State::Burning { .. })
    }

    /// Still on their feet, if on fire: bullets, cars and flames reach them.
    pub fn can_be_hit(&self) -> bool {
        self.alive() || self.burning()
    }

    /// Neither running away nor after anybody.
    pub fn calm(&self) -> bool {
        self.alive() && self.panic == 0 && self.flinch == 0 && !self.grudge && !self.frozen()
    }

    /// Stares into the player's gun.
    fn frozen(&self) -> bool {
        self.aimed_at >= FREEZE_STEPS
    }

    /// Is near enough, and calm enough, to remark on what happens there.
    fn witnesses(&self, spot: Vec2) -> bool {
        self.calm() && self.position.distance(spot) < WITNESSES
    }

    pub fn has_said_enough(&self) -> bool {
        self.quiet > 0
    }

    pub fn hold_tongue(&mut self, steps: u32) {
        self.quiet = steps;
    }

    /// Stands still for a talk.
    pub fn stop_and_face(&mut self, listener: Vec2, steps: u32) {
        self.mood = Mood::Standing;
        self.mood_steps = steps.max(1);
        self.direction = vector_direction(listener - self.position);
    }

    /// One more step in front of the player's gun.
    fn stare(&mut self, gunman: Vec2) -> Option<Occasion> {
        if self.panic > 0 {
            // On the run already, and not about to stop.
            self.aimed_at = 0;
            if self.panic < PANIC_STEPS / 4 {
                self.panic += PANIC_STEPS;
            }
            return None;
        }
        self.aimed_at += 1;
        if self.aimed_at >= self.nerve {
            self.aimed_at = 0;
            self.panic = FLIGHT_STEPS;
            self.direction = vector_direction(self.position - gunman);
            self.mood = Mood::Walking;
            return Some(Occasion::Threatened);
        }
        if self.frozen() {
            self.stop_and_face(gunman, 2);
        }
        (self.aimed_at == FREEZE_STEPS).then_some(Occasion::Aimed)
    }

    /// Belongs to a mission.
    pub fn on_post(&self) -> bool {
        self.posted
    }

    /// Of the West Gang, and after the player.
    pub fn has_grudge(&self) -> bool {
        self.grudge
    }

    /// Draws a gun on the player.
    fn hostile(&self, wanted: u8) -> bool {
        match self.kind {
            PedKind::Gang(_) => self.grudge,
            PedKind::Law(_) => wanted > 0,
            _ => false,
        }
    }

    /// Whether a point lies inside the body.
    pub fn covers(&self, point: Vec2, z: f32) -> bool {
        self.can_be_hit() && self.position.distance(point) < 8.0 && (0.0..36.0).contains(&z)
    }
}

/// Somebody steps out into the town.
#[derive(Message, Clone, Copy)]
pub struct NewPed {
    kind: PedKind,
    position: Vec2,
    direction: f32,
    panicked: bool,
    /// One of a mission's gangsters.
    posted: bool,
}

impl NewPed {
    pub fn gangster(position: Vec2) -> Self {
        let rng = &mut rand::thread_rng();
        Self {
            kind: PedKind::Gang(rng.gen_range(0..GANG_LOOKS)),
            position,
            direction: rng.gen_range(0.0..360.0),
            panicked: false,
            posted: true,
        }
    }

    /// Whoever was at the wheel gets out.
    pub fn driver_of(vehicle: &Vehicle, position: Vec2) -> Self {
        Self {
            kind: vehicle.rider,
            position,
            direction: rand::thread_rng().gen_range(0.0..360.0),
            panicked: vehicle.spec.crew.is_none(),
            posted: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    Bullet,
    /// Throws people off their feet.
    Shotgun,
    Car,
    Blast,
    Fire,
}

#[derive(Message, Clone, Copy)]
pub struct Harm {
    pub target: Entity,
    pub cause: Cause,
    /// Motion given to the victim, pixels per step.
    pub push: Vec2,
    pub by_player: bool,
}

/// The weapon a law officer aims, shown while the player is wanted.
#[derive(Component)]
pub(crate) struct AimedBody(Entity);

pub fn setup_people(mut library: Library, clock: Res<Clock>) {
    // Load what everybody wears now rather than when they first turn up.
    let everybody = (0..5)
        .map(PedKind::Man)
        .chain((0..3).map(PedKind::TallMan))
        .chain((0..4).map(PedKind::Woman))
        .chain([PedKind::FatWoman(0)])
        .chain([Crew::Cop, Crew::Fbi, Crew::Army].map(PedKind::Law))
        .chain((0..GANG_LOOKS).map(PedKind::Gang));
    for kind in everybody {
        outfit(&mut library, kind, clock.snowing());
        library.solid(&kind.body_texture());
    }
    for model in ["hittedped1legs", "hittedped1body", "deadped1legs", "deadped1body"] {
        library.part(model, [SCALE; 3], [0.0; 3]);
    }
}

pub fn spawn_shadow(commands: &mut Commands, library: &mut Library, owner: Entity) {
    commands.spawn((
        // The floor quad x-6..x+8, y-8..y+6 of the original.
        Mesh3d(library.floor([-6.0, -8.0], [8.0, 6.0])),
        MeshMaterial3d(library.blended("b_pl_shadow")),
        Transform::from_xyz(0.0, 0.4, 0.0),
        ChildOf(owner),
    ));
}

fn outfit(library: &mut Library, kind: PedKind, snowing: bool) -> Outfit {
    let mut outfit = dress(
        library,
        kind.torso_model(),
        &kind.body_texture(),
        kind.legs_texture(),
        kind.skirt_model(),
    );
    if snowing && kind.is_festive() {
        // Part of the torso, as it is drawn with it: it leans with the body,
        // and is not there while they flinch.
        let (model, texture) = SANTA_HAT;
        let hat = library.part(model, [SCALE; 3], [0.1, 0.0, 1.2]);
        outfit.torso.push((hat, library.solid(texture)));
    }
    outfit
}

/// A townsperson made of these models and textures.
pub fn dress(
    library: &mut Library,
    torso: &str,
    body_texture: &str,
    legs_texture: &str,
    skirt: Option<&str>,
) -> Outfit {
    let body = library.solid(body_texture);
    let legs = library.solid(legs_texture);
    let s = SCALE;
    let mut part = |model: &str, height: f32, offset: [f32; 3], body_part: bool| {
        let material = if body_part { &body } else { &legs };
        (library.part(model, [s, s, height], offset), material.clone())
    };
    let pelvis = match skirt {
        Some(skirt) => vec![part(skirt, s, [0.1, 0.0, 1.2], false)],
        None => vec![part("lowbody", s, [0.1, 0.0, -0.04], false)],
    };
    Outfit {
        torso: vec![part(torso, s, [0.1, 0.0, 1.2], true)],
        pelvis,
        arms: [
            Some(part("pedarml", 6.0, [0.0, 0.7, 0.1], true)),
            Some(part("pedarmr", 6.0, [0.0, -0.7, 0.1], true)),
        ],
        forearms: [None, None],
        thighs: [
            Some(part("peduplegl", 6.0, [0.05, 0.27, 0.0], false)),
            Some(part("peduplegr", 6.0, [0.05, -0.27, 0.0], false)),
        ],
        shins: [
            Some(part("pedlegr", 5.5, [0.0, 0.35, 0.0], false)),
            Some(part("pedlegl", 5.5, [0.0, -0.35, 0.0], false)),
        ],
    }
}

/// People come round the corner where the player is not looking.
pub fn populate(
    mut countdown: Local<u32>,
    collision: Res<CollisionWorld>,
    crime: Res<Crime>,
    player: Res<PlayerState>,
    camera: Res<CameraRig>,
    peds: Query<&Ped>,
    mut arrivals: MessageWriter<NewPed>,
) {
    *countdown = countdown.saturating_sub(1);
    let living = peds
        .iter()
        .filter(|ped| ped.alive() && !ped.posted)
        .count();
    if *countdown > 0 || living >= MOST_PEDS {
        return;
    }
    *countdown = 12;
    let mut rng = rand::thread_rng();
    let here = player.position();
    let city = City::at(here);
    // The streets of Torina City are wider.
    let (markers, pavement, share) = match &collision.torina {
        Some(torina) if city == City::Torina => (torina.people.clone(), 114.0, 0.7),
        _ => {
            let markers = room_objects(include_str!("../assets/room399.tsv"))
                .filter(|object| object.0 == "object2781")
                .map(|(_, x, y)| Vec2::new(x, y))
                .collect();
            (markers, 56.0, 0.3)
        }
    };
    for _ in 0..12 {
        // The original's spawn points, and the pavements in between.
        let spot = if rng.gen_bool(share) {
            markers[rng.gen_range(0..markers.len())]
        } else {
            let lane = Lane::pick(city, &mut rng);
            let pavement = direction_vector(lane.direction() - 90.0) * pavement;
            lane.point(rng.gen_range(0.0..lane.length())) + pavement
        };
        let distance = here.distance(spot);
        let seen = turn_between(camera.yaw, vector_direction(spot - here)).abs() < 40.0;
        let nearest = if seen { 750.0 } else { 400.0 };
        if (nearest..950.0).contains(&distance) && !blocked_at(&collision, spot.x, spot.y, 8.0) {
            arrivals.write(NewPed {
                kind: PedKind::passer_by(crime.wanted, &mut rng),
                position: spot,
                direction: rng.gen_range(0..4) as f32 * 90.0,
                panicked: false,
                posted: false,
            });
            return;
        }
    }
}

pub fn spawn_arrivals(
    mut commands: Commands,
    mut library: Library,
    clock: Res<Clock>,
    mut arrivals: MessageReader<NewPed>,
    mut provoked: MessageWriter<Provoked>,
) {
    for new in arrivals.read() {
        let clothes = outfit(&mut library, new.kind, clock.snowing());
        let at = figure_at(new.position, 0.0, new.direction);
        let root = commands.spawn_empty().id();
        let figure = commands
            .spawn((Transform::default(), Visibility::default(), ChildOf(root)))
            .id();
        let sockets = spawn_figure(&mut commands, figure, &clothes);
        commands.entity(figure).insert(Pose::default());
        commands.entity(root).insert((
            Ped {
                kind: new.kind,
                position: new.position,
                z: 0.0,
                direction: new.direction,
                velocity: Vec2::ZERO,
                health: new.kind.health(),
                state: State::Alive,
                mood: Mood::Walking,
                mood_steps: 200,
                panic: if new.panicked { 3 * PANIC_STEPS } else { 0 },
                flinch: 0,
                trigger: 0.0,
                burst: 0,
                noticed: false,
                grudge: new.posted,
                posted: new.posted,
                by_player: false,
                charred: false,
                quiet: 0,
                aimed_at: 0,
                nerve: rand::thread_rng().gen_range(NERVE_STEPS),
                figure,
            },
            Stepped::new(at),
            at,
        ));
        if new.panicked {
            provoked.write(Provoked { who: root, occasion: Occasion::Robbed });
        }
        spawn_shadow(&mut commands, &mut library, root);

        // `pedhit` takes the place of the torso while flinching.
        let mut swap = |model: &str, offset, texture: &str, marker: bool| {
            let mut entity = commands.spawn((
                Mesh3d(library.part(model, [SCALE; 3], offset)),
                MeshMaterial3d(library.solid(texture)),
                Transform::default(),
                Visibility::Hidden,
                ChildOf(sockets.body),
            ));
            if marker {
                entity.insert(AimedBody(root));
            } else {
                entity.insert(FlinchingBody(root));
            }
        };
        let body = new.kind.body_texture();
        swap("pedhit", [0.1, 0.0, 1.2], &body, false);
        let offset = [0.1, 0.0, 1.2];
        if let PedKind::Gang(_) = new.kind {
            swap("pedbodytarg", offset, &body, true);
            swap("policebodytargun", offset, "s_tex_weapons_0", true);
        }
        match new.kind.crew() {
            Some(Crew::Cop) => {
                swap("policebodytarg", offset, &body, true);
                swap("policebodytargun", offset, "s_tex_weapons_0", true);
            }
            Some(Crew::Fbi) => {
                swap("polcbodytarshotgun", offset, &body, true);
                swap("polcshotgun", offset, "s_tex_weapons_2", true);
            }
            Some(Crew::Army) => {
                swap("polcbodytarshotgun", offset, &body, true);
                swap("ak47aiming", [0.1, 0.0, 0.0], "s_tex_weapons_7", true);
            }
            None => {}
        }
    }
}

#[derive(Component)]
pub(crate) struct FlinchingBody(Entity);

/// Show the torso that goes with what somebody is doing.
pub fn swap_bodies(
    crime: Res<Crime>,
    peds: Query<&Ped>,
    mut parts: Query<(&BodyPart, &mut Visibility), (Without<AimedBody>, Without<FlinchingBody>)>,
    mut aimed: Query<(&AimedBody, &mut Visibility), Without<FlinchingBody>>,
    mut flinching: Query<(&FlinchingBody, &mut Visibility), Without<AimedBody>>,
) {
    let show = |visible| {
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let flinches = |ped: &Ped| ped.alive() && ped.flinch > 0;
    let aims = |ped: &Ped| {
        ped.alive()
            && ped.hostile(crime.wanted)
            && (ped.kind.crew().is_some() || ped.noticed)
    };
    for (part, mut visibility) in &mut parts {
        let Some(ped) = peds.iter().find(|ped| ped.figure == part.owner) else {
            continue;
        };
        visibility.set_if_neq(show(!flinches(ped) && !aims(ped)));
    }
    for (body, mut visibility) in &mut aimed {
        if let Ok(ped) = peds.get(body.0) {
            visibility.set_if_neq(show(aims(ped) && !flinches(ped)));
        }
    }
    for (body, mut visibility) in &mut flinching {
        if let Ok(ped) = peds.get(body.0) {
            visibility.set_if_neq(show(flinches(ped)));
        }
    }
}

/// Vehicles that reach somebody on foot.
pub fn run_over(
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    vehicles: Query<&Vehicle>,
    peds: Query<(Entity, &Ped)>,
    mut harm: MessageWriter<Harm>,
    mut spills: MessageWriter<Spill>,
) {
    let mut rng = rand::thread_rng();
    for vehicle in &vehicles {
        let speed = vehicle.motion.speed();
        if speed <= 2.0 {
            continue;
        }
        let way = vector_direction(vehicle.motion.velocity);
        for (entity, ped) in &peds {
            if !ped.can_be_hit() || !vehicle.covers(ped.position, WIDTH) {
                continue;
            }
            // Over the bonnet, or thrown back over the roof.
            let push = if rng.gen_bool(0.5) {
                direction_vector(way + rng.gen_range(-20.0..20.0)) * speed * 1.2
            } else {
                -direction_vector(way) * speed * 1.1
            };
            harm.write(Harm {
                target: entity,
                cause: Cause::Car,
                push,
                by_player: vehicle.driven_by_player(),
            });
            // A fat woman throws the rider of a fast bike off: `pedwomanfat1`.
            let fat = matches!(ped.kind, PedKind::FatWoman(_));
            let above = vehicle.spec.spills_above(true).filter(|_| fat);
            if vehicle.driven_by_player() && above.is_some_and(|above| speed > above) {
                let way = vehicle.motion.velocity / speed;
                spills.write(Spill { speed, way, sound: Sfx::PedestrianRunOver });
                continue;
            }
            let distance = ped.position.distance(player.position());
            audio.play_at(Sfx::PedestrianRunOver, distance);
        }
    }
}

/// Whom the player points a gun at: the nearest near the middle of the screen.
fn in_sights<'a>(
    player: &PlayerState,
    camera: &CameraRig,
    world: &CollisionWorld,
    peds: impl Iterator<Item = (Entity, &'a Ped)>,
) -> Option<Entity> {
    let here = player.position();
    let at = here.extend(player.z);
    let (eye, way) = camera.sight(at);
    let level = way.truncate().length_squared();
    if level < 0.01 {
        return None;
    }
    // Nobody between the camera and the player.
    let nearest = (here - eye.truncate()).dot(way.truncate()) / level;
    peds.filter(|(_, ped)| ped.alive() && ped.position.distance(here) < EARSHOT)
        .filter_map(|(entity, ped)| {
            // Where the line of sight comes closest to them.
            let along = (ped.position - eye.truncate()).dot(way.truncate()) / level;
            let point = eye + way * along;
            let meant = along > nearest.max(0.0)
                && point.truncate().distance(ped.position) < SIGHTS_WIDTH
                && (ped.z - 6.0..ped.z + 46.0).contains(&point.z);
            meant.then_some((entity, ped.position, along))
        })
        .min_by(|one, other| one.2.total_cmp(&other.2))
        .filter(|(_, position, _)| world.sees(here, *position))
        .map(|(entity, ..)| entity)
}

/// Townspeople who look into the player's gun freeze, and run when they can
/// bear it no longer. Not in the original.
pub fn fear_guns(
    weapons: Res<WeaponState>,
    player: Res<PlayerState>,
    camera: Res<CameraRig>,
    world: Res<CollisionWorld>,
    mut provoked: MessageWriter<Provoked>,
    mut peds: Query<(Entity, &mut Ped)>,
) {
    let target = weapons
        .threatening()
        .then(|| in_sights(&player, &camera, &world, peds.iter()))
        .flatten();
    for (entity, mut ped) in &mut peds {
        if target != Some(entity) {
            if ped.aimed_at > 0 {
                ped.aimed_at -= 1;
            }
            continue;
        }
        if !ped.kind.is_festive() {
            // The police and the West Gang are used to it.
            continue;
        }
        if let Some(occasion) = ped.stare(player.position()) {
            provoked.write(Provoked { who: entity, occasion });
        }
    }
}

pub fn suffer(
    mut commands: Commands,
    mut library: Library,
    mut harm: MessageReader<Harm>,
    mut effects: MessageWriter<Effect>,
    mut provoked: MessageWriter<Provoked>,
    mut crime: ResMut<Crime>,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    mut peds: Query<&mut Ped>,
    everybody: Query<Entity, With<Ped>>,
) {
    let mut attacked = Vec::new();
    let mut run_over = Vec::new();
    for harm in harm.read() {
        let Ok(mut ped) = peds.get_mut(harm.target) else {
            continue;
        };
        // Who burns is doomed already: more fire changes nothing, and nobody
        // is blamed twice.
        let burning = ped.burning();
        if !ped.can_be_hit() || burning && harm.cause == Cause::Fire {
            continue;
        }
        let ped = &mut *ped;
        let distance = ped.position.distance(player.position());
        let law = ped.kind.crew().is_some();
        if harm.cause != Cause::Fire {
            effects.write(Effect::Blood {
                at: ped.position,
                z: 20.0,
            });
        }
        ped.by_player |= harm.by_player;
        ped.panic = PANIC_STEPS;

        if matches!(ped.kind, PedKind::Gang(_)) {
            ped.panic = 0;
            if harm.by_player {
                attacked.push(ped.position);
            }
        }
        let survives = harm.cause == Cause::Bullet && ped.health > 4.0;
        if harm.by_player && !burning {
            blame(&mut crime, harm.cause, law, !survives);
        }
        if survives {
            ped.health -= 4.0;
            ped.flinch = 3;
            provoked.write(Provoked { who: harm.target, occasion: Occasion::Hurt });
            continue;
        }

        ped.health = 0.0;
        if harm.cause == Cause::Car && harm.by_player {
            run_over.push(ped.position);
        }
        match harm.cause {
            Cause::Fire => {
                // `burningman`: off in any direction, black and in flames.
                ped.state = State::Burning { steps: 0 };
                ped.direction = rand::thread_rng().gen_range(0.0..360.0);
                ped.velocity = direction_vector(ped.direction) * BURNING_SPEED;
                ped.charred = true;
                audio.cry_at(ped.kind.is_woman(), distance);
                commands.entity(ped.figure).insert(Charring);
                set_alight(&mut commands, &mut library, harm.target);
            }
            Cause::Bullet => {
                ped.state = State::Dying { steps: 0 };
                ped.velocity = Vec2::ZERO;
                // The sound of the bullet alone is the same for everybody.
                audio.play_at(Sfx::PedestrianShot, distance);
                if ped.kind.is_woman() {
                    audio.cry_at(ped.kind.is_woman(), distance);
                }
            }
            Cause::Shotgun | Cause::Car | Cause::Blast => {
                let climb = match harm.cause {
                    Cause::Car => (harm.push.length() / 2.4).clamp(2.5, 8.0),
                    _ => 5.0,
                };
                ped.state = State::Flying { climb, spin: 0.0 };
                ped.velocity = harm.push;
                if harm.push != Vec2::ZERO {
                    ped.direction = vector_direction(harm.push);
                }
                if harm.cause == Cause::Shotgun {
                    audio.play_at(Sfx::PedestrianShot, distance);
                }
                if harm.cause != Cause::Shotgun || ped.kind.is_woman() {
                    audio.cry_at(ped.kind.is_woman(), distance);
                }
                lie_down(&mut commands, &mut library, ped, "hitted", Transform::default());
            }
        }
    }
    rouse_gang(&attacked, peds.iter_mut());
    for spot in run_over {
        for who in &everybody {
            if peds.get(who).is_ok_and(|ped| ped.witnesses(spot)) {
                provoked.write(Provoked { who, occasion: Occasion::HitAndRun });
            }
        }
    }
}

/// People see the player knock over the lamp posts, and put up with one.
pub fn see_lights_break(
    mut broken: Local<u32>,
    mut struck: MessageReader<Struck>,
    world: Res<CollisionWorld>,
    mut provoked: MessageWriter<Provoked>,
    peds: Query<(Entity, &Ped)>,
) {
    for struck in struck.read() {
        let post = &world.posts[struck.post];
        if !struck.falls || !struck.by_player || !post.is_light() {
            continue;
        }
        *broken += 1;
        if *broken < 2 {
            continue;
        }
        for (who, _) in peds.iter().filter(|(_, ped)| ped.witnesses(post.at)) {
            provoked.write(Provoked { who, occasion: Occasion::LightsOut });
        }
    }
}

/// The West Gang stands up for its own: whoever is near one that was attacked
/// goes after the player.
fn rouse_gang<'a>(attacked: &[Vec2], peds: impl Iterator<Item = Mut<'a, Ped>>) {
    if attacked.is_empty() {
        return;
    }
    for mut ped in peds {
        if matches!(ped.kind, PedKind::Gang(_))
            && attacked.iter().any(|at| at.distance(ped.position) < EARSHOT)
        {
            ped.grudge = true;
        }
    }
}

/// What the police make of it.
fn blame(crime: &mut Crime, cause: Cause, law: bool, deadly: bool) {
    match (law, cause) {
        (true, Cause::Car) => crime.police_run_over(),
        (true, Cause::Blast | Cause::Fire) => crime.police_blown_up(),
        (true, Cause::Shotgun) => {
            crime.police_shot();
            crime.upset(8.0);
        }
        (true, Cause::Bullet) if deadly => crime.police_killed(),
        (true, Cause::Bullet) => crime.police_shot(),
        (false, _) if deadly => crime.upset(10.0),
        (false, _) => {}
    }
}

/// Replace the walking figure by one of the original's limp bodies.
fn lie_down(
    commands: &mut Commands,
    library: &mut Library,
    ped: &mut Ped,
    kind: &str,
    at: Transform,
) {
    commands.entity(ped.figure).despawn_related::<Children>();
    commands.entity(ped.figure).remove::<Pose>().insert(at);
    let mut add = |model: &str, texture: &str| {
        commands.spawn((
            Mesh3d(library.part(model, [SCALE; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(texture)),
            Transform::default(),
            ChildOf(ped.figure),
        ));
    };
    let (legs, body) = if ped.charred {
        (CHARRED.to_string(), CHARRED.to_string())
    } else {
        (ped.kind.legs_texture().to_string(), ped.kind.body_texture())
    };
    add(&format!("{kind}ped1legs"), &legs);
    add(&format!("{kind}ped1body"), &body);
}

/// A figure that has caught fire; everything it wears turns black.
#[derive(Component)]
pub(crate) struct Charring;

/// What burns is drawn with `background1423` all over, as `burningman` is.
pub fn char_figures(
    mut commands: Commands,
    mut library: Library,
    figures: Query<Entity, With<Charring>>,
    children: Query<&Children>,
    mut materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for figure in &figures {
        let black = library.solid(CHARRED);
        for part in children.iter_descendants(figure) {
            if let Ok(mut material) = materials.get_mut(part) {
                material.0 = black.clone();
            }
        }
        commands.entity(figure).remove::<Charring>();
    }
}

/// Walking, running away, flying through the air and dying.
#[allow(clippy::too_many_arguments)]
pub fn live(
    mut commands: Commands,
    mut library: Library,
    collision: Res<CollisionWorld>,
    crime: Res<Crime>,
    player: Res<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut shots: MessageWriter<Shot>,
    vehicles: Query<&Vehicle>,
    mut peds: Query<(Entity, &mut Ped, &mut Stepped)>,
    mut poses: Query<&mut Pose>,
) {
    let mut rng = rand::thread_rng();
    let driving = vehicles.iter().any(Vehicle::driven_by_player);
    let on_foot = (crime.alive() && !driving).then(|| player.position());
    for (entity, mut ped, mut stepped) in &mut peds {
        let ped = &mut *ped;
        let gangster = matches!(ped.kind, PedKind::Gang(_));
        let distance = ped.position.distance(player.position());
        // The West Gang waits until its mission is over.
        if distance > VANISH_DISTANCE && !(ped.posted && ped.alive()) {
            commands.entity(entity).despawn();
            continue;
        }
        let mut tumble = 0.0;
        match ped.state {
            State::Alive => {
                ped.flinch = ped.flinch.saturating_sub(1);
                ped.quiet = ped.quiet.saturating_sub(1);
                ped.noticed |= distance < GANG_SIGHT;
                // Those on the street are satisfied once the player is down.
                ped.grudge &= crime.alive() || ped.posted;
                let hunting = crime.alive()
                    && ped.hostile(crime.wanted)
                    && (!gangster || distance < GANG_SIGHT);
                if hunting {
                    hunt(
                        ped, entity, &player, &collision, &vehicles, &mut shots, &mut rng,
                    );
                } else if ped.posted {
                    ped.velocity = Vec2::ZERO;
                } else {
                    wander(ped, &player, &mut rng);
                }
                step_on_foot(ped, &collision, &vehicles, on_foot, hunting, &mut rng);
                if let Ok(mut pose) = poses.get_mut(ped.figure) {
                    let speed = ped.velocity.length();
                    if speed < 0.1 {
                        pose.stand();
                    } else if speed > 1.5 {
                        pose.stride(&PED_RUN, speed / 16.0, -speed);
                    } else {
                        pose.stride(&PED_WALK, speed / 6.0, -speed);
                    }
                    pose.step();
                }
            }
            State::Flying { climb, spin } => {
                let next = ped.position + ped.velocity;
                if blocked_at(&collision, next.x, next.y, WIDTH) {
                    ped.velocity = -ped.velocity * 0.3;
                } else {
                    ped.position = next;
                }
                let slower = (ped.velocity.length() - 0.1).max(0.0);
                ped.velocity = ped.velocity.normalize_or_zero() * slower;
                ped.z += climb;
                tumble = spin + 8.0;
                ped.state = State::Flying {
                    climb: climb - 0.5,
                    spin: tumble,
                };
                if ped.z <= 0.0 {
                    ped.z = 0.0;
                    tumble = 0.0;
                    ped.state = State::Dead;
                    let at = if rng.gen_bool(0.5) {
                        Transform::from_xyz(0.0, 0.6, 0.0)
                            .with_rotation(Quat::from_rotation_y(180f32.to_radians()))
                    } else {
                        Transform::from_xyz(0.0, 4.6, 0.0)
                            .with_rotation(Quat::from_rotation_z(180f32.to_radians()))
                    };
                    lie_down(&mut commands, &mut library, ped, "dead", at);
                    leave_remains(ped, &mut effects);
                }
            }
            State::Dying { steps } => {
                if let Ok(mut pose) = poses.get_mut(ped.figure) {
                    fall_dead(&mut pose, steps);
                }
                ped.state = State::Dying { steps: steps + 1 };
                if steps == 70 {
                    ped.state = State::Dead;
                    leave_remains(ped, &mut effects);
                }
            }
            State::Burning { steps } => {
                let falling = steps >= BURN_STEPS;
                ped.velocity = if falling {
                    let slower = (ped.velocity.length() - BURNING_SLOWS).max(0.0);
                    ped.velocity.normalize_or_zero() * slower
                } else {
                    direction_vector(ped.direction) * BURNING_SPEED
                };
                // Off walls and cars as off a wall in the original.
                step_on_foot(ped, &collision, &vehicles, on_foot, false, &mut rng);
                if let Ok(mut pose) = poses.get_mut(ped.figure) {
                    if falling {
                        fall_dead(&mut pose, steps - BURN_STEPS);
                    } else {
                        pose.stride(&PED_RUN, BURNING_SPEED / 16.0, -BURNING_SPEED);
                        pose.step();
                    }
                }
                ped.state = State::Burning { steps: steps + 1 };
                if steps + 1 >= BURN_STEPS + FALL_STEPS {
                    // `deadburnedman`, with what it leaves behind.
                    ped.state = State::Dead;
                    let at = Transform::from_xyz(0.0, 0.6, 0.0)
                        .with_rotation(Quat::from_rotation_y(180f32.to_radians()));
                    lie_down(&mut commands, &mut library, ped, "dead", at);
                    leave_remains(ped, &mut effects);
                    for _ in 1..BURNT_MONEY {
                        effects.write(Effect::Money { at: ped.position });
                    }
                }
            }
            State::Dead => continue,
        }

        let facing = if ped.alive()
            && ped.hostile(crime.wanted)
            && (!gangster || distance < GANG_SIGHT)
        {
            vector_direction(player.position() - ped.position)
        } else {
            ped.direction
        };
        // The limp body turns about its middle.
        let height = if matches!(ped.state, State::Flying { .. }) {
            ped.z + 12.0
        } else {
            ped.z
        };
        let mut root = figure_at(ped.position, height, facing);
        root.rotation *= Quat::from_rotation_z((-tumble).to_radians());
        stepped.set(root);
    }
}

/// The original's `death_2ped` timeline.
pub fn fall_dead(pose: &mut Pose, steps: u32) {
    match steps {
        0 => {
            pose.goal = [0.0; 9];
            pose.goal[RIGHT_SHIN] = -90.0;
            pose.goal[LEFT_SHIN] = -90.0;
            pose.max_change = 3.0;
        }
        5 => pose.max_change = 13.0,
        10 => pose.max_change = 14.0,
        30 => {
            pose.goal[RIGHT_THIGH] = -90.0;
            pose.goal[RIGHT_SHIN] = 0.0;
            pose.goal[LEFT_THIGH] = -90.0;
            pose.goal[LEFT_SHIN] = 0.0;
            pose.goal[LEAN] = -90.0;
            pose.max_change = 16.0;
        }
        _ => {}
    }
    pose.step();
}

fn leave_remains(ped: &Ped, effects: &mut MessageWriter<Effect>) {
    effects.write(Effect::Pool { at: ped.position });
    effects.write(Effect::Money { at: ped.position });
    if let PedKind::Gang(_) = ped.kind {
        effects.write(Effect::Weapon {
            at: ped.position + Vec2::new(14.0, 10.0),
            kind: WeaponKind::Pistol,
        });
    }
    if let Some(crew) = ped.kind.crew() {
        effects.write(Effect::Weapon {
            at: ped.position + Vec2::new(14.0, 10.0),
            kind: match crew {
                Crew::Cop => WeaponKind::Pistol,
                Crew::Fbi => WeaponKind::Shotgun,
                Crew::Army => WeaponKind::Ak47,
            },
        });
    }
}

fn wander(ped: &mut Ped, player: &PlayerState, rng: &mut impl Rng) {
    if ped.panic > 0 {
        ped.panic -= 1;
        // Away from the player, but not all in one line.
        let away = vector_direction(ped.position - player.position());
        if ped.panic % 40 == 39 {
            ped.direction = away + rng.gen_range(-50.0..50.0);
        }
        ped.velocity = direction_vector(ped.direction) * 4.0;
        return;
    }
    ped.mood_steps = ped.mood_steps.saturating_sub(1);
    if ped.mood_steps == 0 {
        ped.mood_steps = 50 + rng.gen_range(0..100);
        match rng.gen_range(0..3) {
            0 => ped.mood = Mood::Walking,
            1 => ped.mood = Mood::Standing,
            _ => {
                ped.mood = Mood::Walking;
                ped.direction = rng.gen_range(0.0..360.0);
            }
        }
    }
    ped.velocity = match ped.mood {
        Mood::Walking => direction_vector(ped.direction),
        Mood::Standing => Vec2::ZERO,
    };
}

/// Officers and gangsters close in on the player and open fire.
fn hunt(
    ped: &mut Ped,
    entity: Entity,
    player: &PlayerState,
    world: &CollisionWorld,
    vehicles: &Query<&Vehicle>,
    shots: &mut MessageWriter<Shot>,
    rng: &mut impl Rng,
) {
    let to_player = player.position() - ped.position;
    let distance = to_player.length();
    let heading = vector_direction(to_player);
    if distance > 90.0 {
        let here = ped.position;
        let blocked = |spot: Vec2| {
            blocked_at(world, spot.x, spot.y, WIDTH + 1.0)
                || vehicles.iter().any(|vehicle| {
                    vehicle.covers(spot, WIDTH + 1.0) && !vehicle.covers(here, WIDTH + 1.0)
                })
        };
        ped.direction = free_heading(blocked, here, heading, 14.0);
        ped.velocity = direction_vector(ped.direction) * 2.0;
    } else {
        ped.direction = heading;
        ped.velocity = Vec2::ZERO;
    }

    let crew = ped.kind.crew();
    let (patience, gain) = match crew {
        None => (28.0, 1.0),
        Some(Crew::Cop | Crew::Fbi) => (48.0, 0.5),
        Some(Crew::Army) => (58.0, 1.0),
    };
    ped.trigger += gain;
    if ped.trigger <= patience || distance > 200.0 {
        return;
    }
    if !world.sees(ped.position, player.position()) {
        return;
    }
    let muzzle = ped.position + direction_vector(heading) * 17.0;
    let mut target = player.chest();
    if crew.is_none() {
        // Gangsters are no trained marksmen.
        let side = direction_vector(heading + 90.0) * rng.gen_range(-16.0..16.0);
        target += side.extend(0.0);
    }
    shots.write(Shot::by_enemy(entity, crew, muzzle, target));
    ped.burst += 1;
    if crew == Some(Crew::Army) && ped.burst < 3 {
        // Two more at once.
        ped.trigger = patience - 3.0;
    } else {
        ped.burst = 0;
        ped.trigger = rng.gen_range(0.0..22.0);
    }
}

/// `mp_potential_step`: the free direction closest to the wanted one.
pub fn free_heading(
    blocked: impl Fn(Vec2) -> bool,
    from: Vec2,
    wanted: f32,
    look_ahead: f32,
) -> f32 {
    let free = |heading: f32| {
        let way = direction_vector(heading);
        (1..=3).all(|third| {
            !blocked(from + way * look_ahead * third as f32 / 3.0)
        })
    };
    for turn in 0..9 {
        for side in [1.0, -1.0] {
            let heading = wanted + side * turn as f32 * 20.0;
            if free(heading) {
                return heading;
            }
        }
    }
    wanted
}

fn step_on_foot(
    ped: &mut Ped,
    world: &CollisionWorld,
    vehicles: &Query<&Vehicle>,
    player: Option<Vec2>,
    hunting: bool,
    rng: &mut impl Rng,
) {
    if ped.velocity == Vec2::ZERO {
        return;
    }
    let next = ped.position + ped.velocity;
    let in_the_way = blocked_at(world, next.x, next.y, WIDTH)
        || vehicles.iter().any(|vehicle| {
            // Moving vehicles do not stop for anybody; see `run_over`.
            vehicle.motion.speed() <= 2.0
                && vehicle.covers(next, WIDTH)
                && !vehicle.covers(ped.position, WIDTH)
        })
        || player.is_some_and(|at| {
            at.distance(next) < BODIES && at.distance(next) < at.distance(ped.position)
        });
    if !in_the_way {
        ped.position = next;
    } else if blocked_at(world, ped.position.x, ped.position.y, WIDTH) {
        // Never stay inside a wall.
        ped.position = next;
    } else if hunting {
        ped.velocity = Vec2::ZERO;
    } else {
        // Strollers turn back; people in panic look for a way around.
        let turn = if ped.panic > 0 {
            rng.gen_range(50.0..120.0) * if rng.gen_bool(0.5) { 1.0 } else { -1.0 }
        } else {
            180.0 + rng.gen_range(-60.0..60.0)
        };
        ped.direction = (ped.direction + turn).rem_euclid(360.0);
        ped.velocity = Vec2::ZERO;
    }
}

/// Gunfire sends people running, and angers the West Gang if it is meant for
/// one of them.
pub fn hear_shots(
    mut shots: MessageReader<Shot>,
    world: Res<CollisionWorld>,
    mut crime: ResMut<Crime>,
    mut provoked: MessageWriter<Provoked>,
    mut peds: Query<(Entity, &mut Ped)>,
) {
    let mut attacked = Vec::new();
    for shot in shots.read() {
        for (entity, mut ped) in &mut peds {
            if !ped.alive() || ped.position.distance(shot.from.truncate()) > EARSHOT {
                continue;
            }
            match ped.kind.crew() {
                Some(_) if shot.by_player() => crime.shots_near_police(),
                Some(_) => {}
                None if matches!(ped.kind, PedKind::Gang(_)) => {
                    let meant = shot.by_player()
                        && shot.threatens(ped.position)
                        && world.sees(shot.from.truncate(), ped.position);
                    if meant {
                        attacked.push(ped.position);
                    }
                }
                None => {
                    ped.panic = ped.panic.max(PANIC_STEPS);
                    let occasion = Occasion::Gunfire { by_player: shot.by_player() };
                    provoked.write(Provoked { who: entity, occasion });
                }
            }
        }
    }
    rouse_gang(&attacked, peds.iter_mut().map(|(_, ped)| ped));
}

#[cfg(test)]
impl Ped {
    pub fn for_tests(kind: PedKind, position: Vec2) -> Self {
        Self { kind, ..tests::gangster(position, false) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::BODY_HEIGHT;

    #[test]
    fn every_kind_has_its_models_and_textures() {
        let cache = crate::modelfmt::load_model_cache();
        let textures = crate::modelfmt::asset_root().join("textures");
        let mut rng = rand::thread_rng();
        for _ in 0..400 {
            for wanted in 0..=5 {
                let kind = PedKind::passer_by(wanted, &mut rng);
                for texture in [kind.body_texture(), kind.legs_texture().to_string()] {
                    let file = textures.join(format!("{texture}.png"));
                    assert!(file.exists(), "{file:?}");
                }
                assert!(cache.models.contains_key(kind.torso_model()), "{kind:?}");
                if let Some(skirt) = kind.skirt_model() {
                    assert!(cache.models.contains_key(skirt), "{kind:?}");
                }
                assert!(kind.health() >= 20.0);
            }
        }
        for model in [
            "pedhit", "policebodytarg", "policebodytargun", "polcbodytarshotgun", "polcshotgun",
            "ak47aiming", "hittedped1legs", "hittedped1body", "deadped1legs", "deadped1body",
            "pedarml", "pedarmr", "peduplegl", "peduplegr", "pedlegl", "pedlegr", "lowbody",
        ] {
            assert!(cache.models.contains_key(model), "{model}");
        }
    }

    #[test]
    fn townspeople_wear_santa_hats_in_the_snow() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .insert_resource(crate::modelfmt::load_model_cache())
            .init_resource::<crate::library::LibraryStore>();
        app.world_mut()
            .run_system_once(|mut library: Library| {
                let hat = library.part(SANTA_HAT.0, [SCALE; 3], [0.1, 0.0, 1.2]);
                let mut wears = |kind, snowing| {
                    outfit(&mut library, kind, snowing).torso.iter().any(|(mesh, _)| *mesh == hat)
                };
                for look in 0..3 {
                    for kind in [PedKind::Man, PedKind::TallMan, PedKind::Woman, PedKind::FatWoman] {
                        assert!(wears(kind(look), true) && !wears(kind(look), false), "{:?}", kind(look));
                    }
                    assert!(!wears(PedKind::Gang(look), true));
                }
                for crew in [Crew::Cop, Crew::Fbi, Crew::Army] {
                    assert!(!wears(PedKind::Law(crew), true), "{crew:?}");
                }
            })
            .unwrap();
        // It sits on the head, not above it or inside it.
        let cache = crate::modelfmt::load_model_cache();
        let top = |model: &str| cache.models[model].verts.iter().map(|v| v[2]).fold(f32::MIN, f32::max);
        let brim = cache.models[SANTA_HAT.0].verts.iter().map(|v| v[2]).fold(f32::MAX, f32::min);
        for kind in [PedKind::Man(0), PedKind::TallMan(0), PedKind::Woman(0), PedKind::FatWoman(0)] {
            let head = top(kind.torso_model());
            assert!(brim < head && head < top(SANTA_HAT.0), "{kind:?}");
        }
        let textures = crate::modelfmt::asset_root().join("textures");
        assert!(textures.join(format!("{}.png", SANTA_HAT.1)).is_file());
    }

    pub(super) fn gangster(position: Vec2, posted: bool) -> Ped {
        Ped {
            kind: PedKind::Gang(0),
            position,
            z: 0.0,
            direction: 0.0,
            velocity: Vec2::ZERO,
            health: 20.0,
            state: State::Alive,
            mood: Mood::Walking,
            mood_steps: 0,
            panic: 0,
            flinch: 0,
            trigger: 0.0,
            burst: 0,
            noticed: true,
            grudge: posted,
            posted,
            by_player: false,
            charred: false,
            quiet: 0,
            aimed_at: 0,
            nerve: *NERVE_STEPS.start(),
            figure: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn the_west_gang_on_the_street_only_fights_back() {
        let mut world = World::new();
        let spots = [0.0, 300.0, 2000.0].map(|x| Vec2::new(x, 0.0));
        let gang = spots.map(|spot| world.spawn(gangster(spot, false)).id());
        assert!(gang.iter().all(|one| !world.get::<Ped>(*one).unwrap().hostile(5)));
        assert!(gangster(Vec2::ZERO, true).hostile(0), "a mission's gangsters do not wait");

        rouse_gang(&[], world.query::<&mut Ped>().iter_mut(&mut world));
        assert!(!world.get::<Ped>(gang[0]).unwrap().hostile(0));
        rouse_gang(&[spots[0]], world.query::<&mut Ped>().iter_mut(&mut world));
        let angry = gang.map(|one| world.get::<Ped>(one).unwrap().hostile(0));
        assert_eq!(angry, [true, true, false], "friends nearby help, others do not know");
    }

    #[test]
    fn the_west_gang_is_out_on_the_street() {
        let mut rng = rand::thread_rng();
        let count = (0..6000)
            .filter(|_| matches!(PedKind::passer_by(0, &mut rng), PedKind::Gang(_)))
            .count();
        assert!((600..1100).contains(&count), "{count}");
    }

    #[test]
    fn women_cry_out_with_the_voice_of_a_woman() {
        use crate::audio::Sfx::*;
        for _ in 0..50 {
            let of = |kind: PedKind| Sfx::scream(kind.is_woman(), &mut rand::thread_rng());
            assert!(matches!(of(PedKind::Woman(1)), WomanScream1 | WomanScream2 | WomanScream3));
            assert!(matches!(of(PedKind::FatWoman(1)), WomanScream1 | WomanScream2 | WomanScream3));
            assert!(matches!(of(PedKind::Man(1)), Scream1 | Scream2 | Scream3 | Scream4));
        }
    }

    #[test]
    fn who_looks_into_a_gun_freezes_and_then_runs() {
        let gunman = Vec2::new(100.0, 0.0);
        for nerve in [*NERVE_STEPS.start(), *NERVE_STEPS.end()] {
            let mut ped = Ped { nerve, ..Ped::for_tests(PedKind::Man(0), Vec2::ZERO) };
            let mut happened = Vec::new();
            for step in 1..=nerve {
                assert_eq!(ped.panic, 0, "not before {nerve}");
                happened.extend(ped.stare(gunman).map(|occasion| (step, occasion)));
                if (FREEZE_STEPS..nerve).contains(&step) {
                    assert!(ped.mood == Mood::Standing && ped.direction == 0.0 && !ped.calm());
                }
            }
            assert_eq!(happened, [(FREEZE_STEPS, Occasion::Aimed), (nerve, Occasion::Threatened)]);
            assert!((ped.direction - 180.0).abs() < 0.1, "away from the gun");
            // Still aimed at, they run on and turn now and then; left alone they stop.
            for _ in 0..1000 {
                assert!(ped.stare(gunman).is_none() && ped.panic > 0);
                ped.panic -= 1;
            }
            assert!(ped.panic <= PANIC_STEPS * 5 / 4);
        }
        // 3 to 5 seconds.
        assert_eq!((*NERVE_STEPS.start(), *NERVE_STEPS.end()), (90, 150));
    }

    #[test]
    fn a_gun_is_pointed_at_whoever_is_in_the_middle_of_the_screen() {
        let mut world = World::new();
        let town = crate::world::town_collision();
        let mut player = PlayerState::default();
        // On the road before the player's home.
        (player.x, player.y, player.z) = (3881.0, 6352.0, 0.0);
        let mut camera = CameraRig::default();
        camera.pitch = -4.0;
        let clear = (0..36).map(|turn| turn as f32 * 10.0).find(|yaw| {
            town.sees(player.position(), player.position() + direction_vector(*yaw) * 300.0)
        });
        camera.yaw = clear.unwrap();
        let ahead = |way: f32, far: f32| player.position() + direction_vector(way) * far;
        let mut add = |spot| world.spawn(Ped::for_tests(PedKind::Man(0), spot)).id();
        let far = add(ahead(camera.yaw, 200.0));
        add(ahead(camera.yaw + 30.0, 100.0));
        add(ahead(camera.yaw + 180.0, 20.0));
        let target = |world: &mut World, camera: &CameraRig| {
            let mut peds = world.query::<(Entity, &Ped)>();
            in_sights(&player, camera, &town, peds.iter(world))
        };
        assert_eq!(target(&mut world, &camera), Some(far));
        let near = world.spawn(Ped::for_tests(PedKind::Man(0), ahead(camera.yaw, 90.0))).id();
        assert_eq!(target(&mut world, &camera), Some(near));
        // At the sky, over everybody's head.
        camera.pitch = 40.0;
        assert_eq!(target(&mut world, &camera), None);
    }

    #[test]
    fn the_dying_fall_to_their_knees_and_then_on_their_face() {
        let mut pose = Pose::default();
        for steps in 0..30 {
            fall_dead(&mut pose, steps);
        }
        assert!((6.5..8.0).contains(&pose.waist), "kneeling at {}", pose.waist);
        assert_eq!(pose.rot[LEAN], 0.0);
        for steps in 30..70 {
            fall_dead(&mut pose, steps);
        }
        assert!(pose.waist < 0.1 && pose.rot[LEAN] == -90.0);
        assert!(BODY_HEIGHT + pose.waist < 5.0);
    }

    #[test]
    fn the_burning_run_until_they_fall_and_can_still_be_hit() {
        let mut ped = gangster(Vec2::ZERO, false);
        ped.state = State::Burning { steps: 0 };
        assert!(ped.burning() && !ped.alive() && ped.can_be_hit());
        assert!(ped.covers(Vec2::new(3.0, 0.0), 20.0), "bullets and cars still find them");
        // `burningman`: heal 20 down by 0.5 a step, then 40 steps on the ground.
        assert_eq!(BURN_STEPS, (20.0f32 / 0.5) as u32 - 1);
        assert_eq!(BURN_STEPS + FALL_STEPS, 79);
        ped.state = State::Dead;
        assert!(!ped.can_be_hit() && !ped.covers(Vec2::ZERO, 20.0));
    }

    #[test]
    fn officers_walk_round_walls() {
        let world = crate::world::town_collision();
        // From behind the burger shop to its front door.
        let mut at = Vec2::new(5760.0, 1456.0);
        let goal = Vec2::new(5990.0, 1456.0);
        for _ in 0..400 {
            if at.distance(goal) < 20.0 {
                return;
            }
            let blocked = |spot: Vec2| blocked_at(&world, spot.x, spot.y, 6.0);
            let heading = free_heading(blocked, at, vector_direction(goal - at), 14.0);
            let next = at + direction_vector(heading) * 2.0;
            assert!(!world.blocked(next.x, next.y));
            at = next;
        }
        // Straight-line chasing may hang behind a wide wall, but never in it.
        assert!(!world.blocked(at.x, at.y));
    }

    #[test]
    fn the_police_only_care_about_what_the_player_did() {
        let mut crime = Crime::default();
        blame(&mut crime, Cause::Bullet, false, false);
        assert_eq!(crime.wanted, 0);
        blame(&mut crime, Cause::Car, true, true);
        assert_eq!(crime.wanted, 1);
        blame(&mut crime, Cause::Bullet, true, true);
        assert_eq!(crime.wanted, 2);
    }
}
