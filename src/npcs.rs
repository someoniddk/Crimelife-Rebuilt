//! Everybody else in town: how they walk about, panic, fight and die.

use bevy::prelude::*;
use rand::Rng;
use std::collections::HashMap;

use crate::aim::{self, Marksman};
use crate::audio::{GameAudio, Sfx};
use crate::chatter::{Occasion, Provoked};
use crate::companions::Companion;
use crate::cities::City;
use crate::clock::Clock;
use crate::crime::Crime;
use crate::escape::{Escape, SIGHT};
use crate::effects::Effect;
use crate::fists::{raise_guard, Blow, STRAIGHT_GUARD};
use crate::flames::set_alight;
use crate::gore::{Flesh, Hit, Limb, Slain};
use crate::hud::Notices;
use crate::library::Library;
use crate::paths::{Around, Waypoint, Ways, WIDTH};
use crate::modelfmt::gm_to_bevy;
use crate::physics::{direction_vector, turn_between, vector_direction, STEPS_PER_SECOND};
use crate::player::{blocked_at, CameraRig, PlayerState, BODIES};
use crate::ragdoll::Throw;
use crate::rig::{
    CROUCH, TUCKED, figure_at, spawn_figure, BodyPart, Outfit, Pose, LEAN, LEFT_SHIN, LEFT_THIGH,
    PED_RUN, PED_WALK, RIGHT_SHIN, RIGHT_THIGH,
};
use crate::roads::Lane;
use crate::settings::Settings;
use crate::squads::{self, Squad, Squads, SQUADS};
use crate::steps::Stepped;
use crate::street::Struck;
use crate::tactics::{self, Comrades, Danger, Move, Tactics, Target};
use crate::thrown::Thrown;
use crate::vehicles::{Driver, Spill, Theft, Vehicle};
use crate::weapons::{Shot, WeaponKind, WeaponState};
use crate::progress::Began;
use crate::world::{room_objects, CollisionWorld, INDOORS};

mod melee;
mod trained;

use crate::backup::Backup;
pub use trained::{Mind, Trained};
use melee::{Fighter, Melee, Part};
use trained::Deed;

const SCALE: f32 = 6.4;
const MOST_PEDS: usize = 8;
/// While the player has six stars: how many people are about, and how many of
/// them at most are of the law and of the West Gang.
const MOST_IN_MAYHEM: usize = 15;
const MOST_LAW: usize = 7;
const MOST_GANG: usize = 3;
/// Everybody after the player runs then, in pixels per step.
const HUNT_SPEED: f32 = 2.0;
const MAYHEM_SPEED: f32 = 3.2;
pub const DEALERS_HEALTH: f32 = 80.0;
/// To whoever survives one.
const SHELL_DAMAGE: f32 = 32.0;
/// The one townsman who fights back is hard to bring down.
const FIGHTER_HEALTH: f32 = 60.0;
/// This close to where the player was seen last they begin to look about.
const FOUND: f32 = 40.0;
const VANISH_DISTANCE: f32 = 1100.0;
/// Those on the vacation island are seen from far out at sea.
const HOLIDAY_OVER: f32 = 5500.0;
/// So far down the back of whoever lies in the sun touches the towel.
const LYING_LOWER: f32 = -1.3;
/// On the back, legs stretched out.
const SUNBATHING: [f32; 9] = [90.0, 0.0, 90.0, 0.0, 14.0, 0.0, -14.0, 0.0, 90.0];
/// Within this distance people run from gunfire, and police take notice.
pub const EARSHOT: f32 = 460.0;
const PANIC_STEPS: u32 = 80;
/// With a gun pointed at them, people freeze after this many steps, and lose
/// their nerve after 3 to 5 seconds. Then they run for a while.
const FREEZE_STEPS: u32 = 12;
const NERVE_STEPS: std::ops::RangeInclusive<u32> = 90..=150;
const FLIGHT_STEPS: u32 = 2 * PANIC_STEPS;
/// Men with better nerves than this hit back when they are punched: some four
/// in ten. They do it for so long, unless the player gets this far away.
const BRAVE: u32 = 125;
const BRAWL_STEPS: u32 = 300;
const BRAWL_ENDS: f32 = 260.0;
const BRAWL_SPEED: f32 = 3.2;
const BRAWL_DAMAGE: f32 = 4.0;
/// A blow leaves them helpless for this long: until the next one of a
/// combination lands, if it comes at once.
const STAGGER_STEPS: u32 = 12;
/// This close to a fist fight people do not stay.
const BRAWL_SCARE: f32 = 150.0;
/// Without a gun, the West Gang comes this close before the fists fly.
const FIST_FIGHT: f32 = 70.0;
/// Knocked over lamps and phone booths make this many stars at most, one for
/// the first, and one more for every third.
const VANDAL_STARS: u8 = 3;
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
/// Whoever is caught in a blast burns for so long.
const BLAST_BURNS: u32 = 300;
/// What burnt people look like, `background1423`.
const CHARRED: &str = "b_background1423";
/// `santhat` and `background1944`: what townspeople wear while it snows.
const SANTA_HAT: (&str, &str) = ("santhat", "b_background1944");
/// `burningman` leaves three notes, not one.
const BURNT_MONEY: usize = 3;
/// With ragdolls: so long people fly with their arms up before they go limp,
/// and so long the knees of those who are shot give way.
const REEL_STEPS: u32 = 3;
const REELING: [f32; 9] = [20.0, -30.0, -10.0, -30.0, 60.0, 0.0, 50.0, 0.0, 12.0];
const BUCKLES: std::ops::Range<u32> = 5..13;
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

/// Who stands behind a counter. They are people like everybody else only while
/// the player has six stars, see `holdup.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clerk {
    GunDealer,
    Waitress,
    WebDealer,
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
    Clerk(Clerk),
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
            // Whole squads of three and of two, so they come less often.
            5.. if rng.gen_bool(squads::chance(0.5, 3)) => {
                Some(if rng.gen_ratio(2, 3) { Crew::Army } else { Crew::Fbi })
            }
            3..=4 if rng.gen_bool(squads::chance(0.5, 3)) => Some(Crew::Fbi),
            1..=2 if rng.gen_bool(squads::chance(0.4, 2)) => Some(Crew::Cop),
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
            Self::Clerk(Clerk::GunDealer) => DEALERS_HEALTH,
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
        matches!(self, Self::Woman(_) | Self::FatWoman(_) | Self::Clerk(Clerk::Waitress))
    }

    /// What they shoot with, if they ever do.
    fn gun(self) -> Option<WeaponKind> {
        match self {
            Self::Law(Crew::Fbi) => Some(WeaponKind::Shotgun),
            Self::Law(Crew::Army) | Self::Clerk(Clerk::GunDealer) => Some(WeaponKind::Ak47),
            Self::Law(Crew::Cop) | Self::Gang(_) | Self::Man(_) => Some(WeaponKind::Pistol),
            _ => None,
        }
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
            Self::Clerk(Clerk::GunDealer) => "s_tex_wepguy_0".into(),
            Self::Clerk(Clerk::Waitress) => "s_sprite6526_0".into(),
            Self::Clerk(Clerk::WebDealer) => "s_tex_peds_1".into(),
        }
    }

    pub(crate) fn legs_texture(self) -> &'static str {
        match self {
            Self::Man(1) | Self::TallMan(1) => "s_tex_pllegs_1",
            Self::Man(2) | Self::TallMan(2) => "s_tex_pllegs_2",
            Self::Man(3) => "s_tex_pllegs_3",
            Self::Man(4) => "s_tex_pllegs_4",
            Self::Law(Crew::Army) => "s_tex_pllegs_5",
            Self::Clerk(Clerk::Waitress) => "s_tex_pllegs_1",
            Self::Clerk(_) => "s_tex_pllegs_4",
            _ => "s_tex_pllegs_0",
        }
    }

    fn torso_model(self) -> &'static str {
        match self {
            Self::Man(_) | Self::Gang(_) => "ped1",
            Self::FatWoman(_) | Self::Clerk(Clerk::Waitress) => "ped2fat",
            Self::TallMan(_) | Self::Clerk(_) => "ped2",
            Self::Woman(_) => "pedwmnbody",
            Self::Law(_) => "policebody",
        }
    }

    fn skirt_model(self) -> Option<&'static str> {
        match self {
            Self::Woman(_) => Some("pedwmnfousta"),
            Self::FatWoman(_) | Self::Clerk(Clerk::Waitress) => Some("ped2fatfousta"),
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
    /// With ragdolls: flinches in the air for an instant.
    Reeling { steps: u32, climb: f32 },
    /// Moved by `ragdoll.rs`, until they lie still.
    Limp { aloft: bool },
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
    /// Out to kill the player: of the West Gang, or the one townsman who
    /// fights back.
    grudge: bool,
    /// Has come to where the player was seen last, and looks about.
    searching: bool,
    /// On the way to the player.
    waypoint: Waypoint,
    /// Of the West Gang: waits where a mission put them.
    posted: bool,
    /// What they shoot with; nothing leaves them their fists.
    gun: Option<WeaponKind>,
    /// Whether it is left behind.
    drops_gun: bool,
    /// The player is to blame for the death.
    by_player: bool,
    /// Has been on fire: black all over.
    charred: bool,
    /// Steps the body still burns after a blast.
    aflame: u32,
    /// Steps without small talk or complaints.
    quiet: u32,
    /// Steps they have been looking into the player's gun, and how many they
    /// can bear.
    aimed_at: u32,
    nerve: u32,
    /// Steps in which a blow leaves them helpless, and how it throws them back.
    stagger: u32,
    shove: Vec2,
    /// Steps they still want to fight the player with their fists, and how far
    /// into a punch they are.
    brawl: u32,
    punch: u32,
    blow: Blow,
    /// Goes around the player with raised fists until it is their turn.
    waits: bool,
    /// Put there by the trainer.
    trained: Option<Trained>,
    /// On holiday, and where.
    stay: Option<Stay>,
    /// How they fight.
    tactics: Tactics,
    /// How they go down, if they do it as a ragdoll.
    throw: Option<Throw>,
    /// Figure below the root, replaced when run over.
    figure: Entity,
}

/// Squatting behind something, the head down.
const SQUAT: [f32; 9] = [112.0, -128.0, 96.0, -124.0, 30.0, 60.0, 20.0, 60.0, -18.0];
/// This close to where a grenade comes down they get away from it.
const GRENADES_SCARE: f32 = 110.0;
/// From this far they see that somebody points a rocket launcher at them.
const ROCKETS_SCARE: f32 = 480.0;

/// The holiday of somebody on the vacation island, who never leaves it.
#[derive(Clone, Copy, Debug)]
struct Stay {
    home: Vec2,
    /// How far they stroll from there.
    reach: f32,
    /// Lies in the sun until something happens.
    lying: bool,
}

impl Ped {
    pub fn alive(&self) -> bool {
        self.state == State::Alive
    }

    /// Hit, but still on their feet.
    pub fn wounded(&self) -> bool {
        self.alive() && !self.burning() && self.health < self.kind.health()
    }

    /// In the air, thrown by a car, a shotgun or a blast.
    pub fn thrown(&self) -> bool {
        matches!(self.state, State::Flying { .. } | State::Reeling { .. } | State::Limp { aloft: true })
    }

    /// The moment they go limp, and how.
    pub fn goes_limp(&self) -> Option<Throw> {
        matches!(self.state, State::Limp { .. }).then(|| self.throw.unwrap_or_default())
    }

    /// Where the physics has taken them.
    pub fn limp_at(&mut self, position: Vec2, z: f32, aloft: bool) {
        (self.position, self.z) = (position, z);
        if matches!(self.state, State::Limp { .. }) {
            self.state = State::Limp { aloft };
        }
    }

    /// Lies still for the first time, and leaves behind what the dead leave.
    pub fn lies_dead(&mut self, effects: &mut MessageWriter<Effect>) {
        self.state = State::Dead;
        leave_remains(self, effects);
        if self.throw.is_some_and(|throw| throw.burnt) {
            for _ in 1..BURNT_MONEY {
                effects.write(Effect::Money { at: self.position });
            }
        }
    }

    pub fn burning(&self) -> bool {
        matches!(self.state, State::Burning { .. })
    }

    /// In flames, alive or dead.
    pub fn in_flames(&self) -> bool {
        self.burning() || self.aflame > 0
    }

    /// The entity that carries their `Pose`, and later their limp body.
    pub fn figure(&self) -> Entity {
        self.figure
    }

    /// Of the law or with a grudge, and after the player.
    pub fn attacks(&self, wanted: u8) -> bool {
        self.alive() && self.hostile(wanted) && (self.kind.crew().is_some() || self.noticed)
    }

    /// Still on their feet, if on fire: bullets, cars and flames reach them.
    pub fn can_be_hit(&self) -> bool {
        self.alive() || self.burning()
    }

    /// Neither running away nor after anybody.
    pub fn calm(&self) -> bool {
        self.alive() && self.panic == 0 && self.flinch == 0
            && self.mind() == Mind::Own
            && self.brawl == 0
            && !self.grudge
            && !self.frozen()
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

    /// Lies in the sun.
    fn lying(&self) -> bool {
        self.stay.is_some_and(|stay| stay.lying)
    }

    /// Stands still for a talk; who lies in the sun talks lying down.
    pub fn stop_and_face(&mut self, listener: Vec2, steps: u32) {
        if self.lying() {
            return;
        }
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

    /// After the player, and not of the law.
    pub fn has_grudge(&self) -> bool {
        self.grudge
    }

    /// A shopkeeper has heard enough.
    pub fn turn_on_player(&mut self) {
        self.grudge = true;
        self.noticed = true;
    }

    /// Fights with bare hands whoever they are after.
    fn unarmed(&self) -> bool {
        self.gun.is_none() && matches!(self.kind, PedKind::Gang(_))
    }

    /// Aims at the player.
    fn aims(&self, wanted: u8) -> bool {
        self.attacks(wanted) && self.gun.is_some()
    }

    /// One of those the player has to hide from.
    pub fn hunts(&self, crime: &Crime) -> bool {
        let one_of_them = self.kind.crew().is_some() || crime.rampage();
        self.alive() && one_of_them && self.hostile(crime.wanted)
    }

    /// Draws a gun on the player.
    fn hostile(&self, wanted: u8) -> bool {
        match self.kind {
            _ if self.mind() != Mind::Own => false,
            PedKind::Law(_) => wanted > 0,
            _ => self.grudge,
        }
    }

    /// Would rather hit back than run.
    fn brave(&self) -> bool {
        matches!(self.kind, PedKind::Man(_) | PedKind::TallMan(_))
            && self.nerve > BRAVE
            && self.mind() == Mind::Own
    }

    /// In one of the rooms, not in town.
    pub fn indoors(&self) -> bool {
        self.position.x > INDOORS
    }

    /// Whose ways they take. The townsman who fights back goes with the law.
    fn squad(&self) -> Squad {
        Squad::of(self.kind).unwrap_or(Squad::Law)
    }

    /// Whether a point lies inside the body.
    pub fn covers(&self, point: Vec2, z: f32) -> bool {
        self.can_be_hit() && self.position.distance(point) < 8.0 && (0.0..self.height()).contains(&z)
    }

    /// Less for whoever keeps their head down.
    fn height(&self) -> f32 {
        if self.alive() && self.tactics.low() { tactics::LOW } else { 36.0 }
    }

    /// The part of the reach of a blast in which it gets them. Who throws
    /// themselves to the ground in time may live.
    pub fn exposed(&self) -> f32 {
        if self.lies_low() { 0.5 } else { 1.0 }
    }

    /// Behind something, or rolling out of the way of something.
    pub fn lies_low(&self) -> bool {
        self.alive() && self.tactics.low()
    }

    fn marksman(&self) -> Marksman {
        match (self.kind.crew(), self.kind) {
            (Some(crew), _) => Marksman::Law(crew),
            (None, PedKind::Gang(_) | PedKind::Clerk(_)) => Marksman::Gang,
            _ => Marksman::Townsman,
        }
    }
}

/// Somebody steps out into the town.
#[derive(Message, Clone, Copy)]
pub struct NewPed {
    kind: PedKind,
    position: Vec2,
    direction: f32,
    /// Runs for their life, and why.
    fleeing: Option<Occasion>,
    /// One of a mission's gangsters.
    posted: bool,
    stay: Option<Stay>,
    end: Option<End>,
    /// With what they fight, and how much they bear, if it is not the usual.
    armed: Option<(Option<WeaponKind>, f32)>,
    /// Takes the place of somebody in a room, see `holdup.rs`.
    stands_for: Option<Entity>,
    trained: Option<Trained>,
}

/// Whose place in a room somebody has taken.
#[derive(Component)]
pub struct StandsFor(pub Entity);

/// What kills somebody the moment they turn up.
#[derive(Clone, Copy, Debug)]
struct End {
    cause: Cause,
    push: Vec2,
    by_player: bool,
    /// So high above the ground they are then.
    height: f32,
}

impl NewPed {
    pub fn gangster(position: Vec2) -> Self {
        let rng = &mut rand::thread_rng();
        Self {
            kind: PedKind::Gang(rng.gen_range(0..GANG_LOOKS)),
            position,
            direction: rng.gen_range(0.0..360.0),
            fleeing: None,
            posted: true,
            stay: None,
            end: None,
            armed: None,
            stands_for: None,
            trained: None,
        }
    }

    /// One of the West Gang with this gun, or none.
    pub fn fighter(position: Vec2, gun: Option<WeaponKind>, health: f32) -> Self {
        Self { armed: Some((gun, health)), ..Self::gangster(position) }
    }

    /// Whoever is in a building when the player comes in with six stars.
    pub fn indoors(kind: PedKind, position: Vec2, direction: f32) -> Self {
        Self {
            kind,
            position,
            direction,
            fleeing: None,
            // They keep behind their counter.
            posted: matches!(kind, PedKind::Clerk(_)),
            stay: None,
            end: None,
            armed: None,
            stands_for: None,
            trained: None,
        }
    }

    /// Bears so much instead of the usual.
    pub fn bearing(self, health: f32) -> Self {
        Self { armed: Some((self.kind.gun(), health)), ..self }
    }

    pub fn standing_for(self, actor: Entity) -> Self {
        Self { stands_for: Some(actor), ..self }
    }

    /// Somebody on holiday who strolls about near a place.
    pub fn holidaymaker(number: usize, home: Vec2, direction: f32, reach: f32) -> Self {
        Self {
            kind: if number % 2 == 0 { PedKind::Woman(number / 2 % 4) } else { PedKind::Man(number / 2 % 5) },
            position: home,
            direction,
            fleeing: None,
            posted: false,
            stay: Some(Stay { home, reach, lying: false }),
            end: None,
            armed: None,
            stands_for: None,
            trained: None,
        }
    }

    /// Somebody on holiday who lies on a towel, the feet in `direction`.
    pub fn sunbather(number: usize, home: Vec2, direction: f32) -> Self {
        let stay = Some(Stay { home, reach: 60.0, lying: true });
        Self { stay, ..Self::holidaymaker(number + 3, home, direction, 60.0) }
    }

    /// Whoever was at the wheel gets out.
    pub fn driver_of(vehicle: &Vehicle, position: Vec2) -> Self {
        Self {
            kind: vehicle.rider,
            position,
            direction: rand::thread_rng().gen_range(0.0..360.0),
            fleeing: vehicle.spec.crew.is_none().then_some(Occasion::Robbed),
            posted: false,
            stay: None,
            end: None,
            armed: None,
            stands_for: None,
            trained: None,
        }
    }

    /// Whoever was at the wheel when it blew up: thrown out by the blast in
    /// flames, or still able to get out, and burning from head to foot.
    pub fn blown_out_of(vehicle: &Vehicle, position: Vec2, rng: &mut impl Rng) -> Self {
        let outwards = (position - vehicle.position).normalize_or(Vec2::X);
        let thrown = vehicle.airborne() || rng.gen_bool(0.6);
        let push = Vec2::from_angle(rng.gen_range(-0.5..0.5)).rotate(outwards) * rng.gen_range(3.0..6.5);
        let end = End {
            cause: if thrown { Cause::Blast } else { Cause::Fire },
            push: if thrown { push + vehicle.motion.velocity * 0.4 } else { Vec2::ZERO },
            by_player: vehicle.hit_by_player,
            height: vehicle.altitude + if thrown { 12.0 } else { 0.0 },
        };
        Self { fleeing: None, end: Some(end), ..Self::driver_of(vehicle, position) }
    }

    /// Whoever is at the wheel leaves the car to get away from a tank.
    pub fn runs_from(vehicle: &Vehicle, position: Vec2, tank: Vec2) -> Self {
        Self {
            direction: vector_direction(position - tank),
            fleeing: Some(Occasion::Gunfire { by_player: false }),
            ..Self::driver_of(vehicle, position)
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
    /// Of bare hands or a foot.
    Blow { damage: f32 },
}

#[derive(Message, Clone, Copy)]
pub struct Harm {
    pub target: Entity,
    pub cause: Cause,
    /// Motion given to the victim, pixels per step.
    pub push: Vec2,
    pub by_player: bool,
    /// Where exactly, if it does not get all of them.
    pub hit: Option<Hit>,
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
        .chain((0..GANG_LOOKS).map(PedKind::Gang))
        .chain([Clerk::GunDealer, Clerk::Waitress, Clerk::WebDealer].map(PedKind::Clerk));
    for kind in everybody {
        outfit(&mut library, kind, clock.snowing());
        library.solid(&kind.body_texture());
    }
    for kind in ["hitted", "dead"] {
        for (part, limbs) in [("legs", &Limb::LOWER[..]), ("body", &Limb::UPPER[..])] {
            for limb in limbs {
                library.limb(&format!("{kind}ped1{part}"), *limb, [SCALE; 3], [0.0; 3]);
            }
        }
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
        // It leans with the body, and is not there while they flinch.
        let (model, texture) = SANTA_HAT;
        let hat = library.part(model, [SCALE; 3], [0.1, 0.0, 1.2]);
        outfit.hat = Some((hat, library.solid(texture)));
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
    let upper = [Limb::Trunk, Limb::Head]
        .map(|limb| vec![(library.limb(torso, limb, [s; 3], [0.1, 0.0, 1.2]), body.clone())]);
    let [torso, head] = upper;
    let mut part = |model: &str, height: f32, offset: [f32; 3], body_part: bool| {
        let material = if body_part { &body } else { &legs };
        (library.part(model, [s, s, height], offset), material.clone())
    };
    Outfit {
        torso,
        head,
        hat: None,
        pelvis,
        arms: [
            Some(part("pedarml", 6.0, [0.0, 0.7, 0.1], true)),
            Some(part("pedarmr", 6.0, [0.0, -0.7, 0.1], true)),
        ],
        forearms: [None, None],
        elbow: None,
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
    (crime, escape, settings): (Res<Crime>, Res<Escape>, Res<Settings>),
    player: Res<PlayerState>,
    camera: Res<CameraRig>,
    rampage: Res<Rampage>,
    peds: Query<&Ped>,
    mut arrivals: MessageWriter<NewPed>,
) {
    *countdown = countdown.saturating_sub(1);
    let living = peds
        .iter()
        .filter(|ped| ped.alive() && !ped.posted && ped.stay.is_none() && !ped.indoors() && ped.trained.is_none())
        .count();
    let most = settings.crowd(if crime.rampage() { MOST_IN_MAYHEM } else { MOST_PEDS });
    if *countdown > 0 || living >= most {
        return;
    }
    // A larger crowd gathers as fast as a small one.
    *countdown = (12 * MOST_PEDS / settings.crowd(MOST_PEDS)).clamp(1, 12) as u32;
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
    let kind = if escape.cold() {
        // Nobody knows where to send more of them.
        PedKind::civilian(&mut rng)
    } else if crime.rampage() {
        let about = peds.iter().filter(|ped| ped.alive() && !ped.posted && !ped.indoors() && ped.trained.is_none());
        let about = about.map(|ped| ped.kind);
        let most = [MOST_LAW, MOST_GANG].map(|most| settings.crowd(most));
        in_mayhem(about, most, rampage.wants_fighter(), &mut rng)
    } else {
        match PedKind::passer_by(crime.wanted, &mut rng) {
            // They keep out of Gang Mayhem.
            PedKind::Law(_) if crime.truce() => PedKind::civilian(&mut rng),
            kind => kind,
        }
    };
    let size = squads::size(kind, crime.wanted);
    // More of a squad come where it is, and a new one from where no other is.
    let squad = Squad::of(kind).filter(|_| size > 1);
    let middles = squads_of(peds.iter(), &crime);
    let better = |spot: Vec2, than: Vec2| match squad.map(|squad| middles[squad as usize]) {
        None => false,
        Some(Some(middle)) => spot.distance(middle) < than.distance(middle),
        Some(None) => {
            let apart = |at: Vec2| {
                middles.iter().flatten().map(|middle| middle.distance(at)).fold(f32::MAX, f32::min)
            };
            apart(spot) > apart(than)
        }
    };
    let mut chosen: Option<Vec2> = None;
    for _ in 0..12 {
        // The original's spawn points, and the pavements in between.
        let spot = if crime.rampage() && !escape.cold() && rng.gen_bool(0.3) {
            // No corner of the map is safe: across open country as well.
            let spot = here + direction_vector(rng.gen_range(0.0..360.0)) * rng.gen_range(400.0..950.0);
            if collision.in_sea(spot) {
                continue;
            }
            spot
        } else if rng.gen_bool(share) {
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
            if chosen.is_none_or(|best| better(spot, best)) {
                chosen = Some(spot);
            }
            if squad.is_none() {
                break;
            }
        }
    }
    let Some(spot) = chosen else { return };
    let direction = rng.gen_range(0..4) as f32 * 90.0;
    let room = most - living;
    for position in squads::places(&collision, spot, size.min(room), &mut rng) {
        let kind = match kind {
            // The police and the FBI come together.
            PedKind::Law(Crew::Cop | Crew::Fbi) if crime.wanted >= 3 => {
                PedKind::Law(if rng.gen_bool(0.5) { Crew::Fbi } else { Crew::Cop })
            }
            PedKind::Gang(_) => PedKind::Gang(rng.gen_range(0..GANG_LOOKS)),
            kind => kind,
        };
        arrivals.write(NewPed {
            kind,
            position,
            direction,
            fleeing: None,
            posted: false,
            stay: None,
            end: None,
            armed: None,
            stands_for: None,
            trained: None,
        });
    }
}

/// The middle of each squad that is after the player: where the one of them is
/// that has the shortest way to all others.
fn squads_of<'a>(peds: impl Iterator<Item = &'a Ped>, crime: &Crime) -> [Option<Vec2>; SQUADS] {
    let mut members: [Vec<Vec2>; SQUADS] = Default::default();
    for ped in peds.filter(|ped| ped.alive() && ped.hostile(crime.wanted)) {
        members[ped.squad() as usize].push(ped.position);
    }
    members.map(|members| {
        let total = |at: Vec2| members.iter().map(|other| other.distance(at)).sum::<f32>();
        members.iter().copied().min_by(|a, b| total(*a).total_cmp(&total(*b)))
    })
}

/// Who comes round the corner while the player has six stars: the law and the
/// West Gang up to their number, and townspeople.
fn in_mayhem(
    about: impl Iterator<Item = PedKind>,
    [most_law, most_gang]: [usize; 2],
    wants_fighter: bool,
    rng: &mut impl Rng,
) -> PedKind {
    let (mut law, mut army, mut gang, mut men) = (0, 0, 0, 0);
    for kind in about {
        match kind {
            PedKind::Law(crew) => {
                law += 1;
                army += usize::from(crew == Crew::Army);
            }
            PedKind::Gang(_) => gang += 1,
            PedKind::Man(_) => men += 1,
            _ => {}
        }
    }
    if wants_fighter && men == 0 {
        return PedKind::Man(rng.gen_range(0..5));
    }
    match rng.gen_range(0..10) {
        // The army sends a little more than half of them.
        0..=2 if law < most_law => {
            PedKind::Law(if 2 * army <= law { Crew::Army } else { Crew::Fbi })
        }
        5..=6 if gang < most_gang => PedKind::Gang(rng.gen_range(0..GANG_LOOKS)),
        _ => PedKind::civilian(rng),
    }
}

/// What six stars do to the people in town.
#[derive(Resource, Default)]
pub struct Rampage {
    on: bool,
    /// The one who fights back.
    fighter: Option<Entity>,
    /// The player has killed them, and nobody takes their place.
    fallen: bool,
}

impl Rampage {
    fn wants_fighter(&self) -> bool {
        self.fighter.is_none() && !self.fallen
    }
}

/// With six stars the West Gang is always after the player, the townspeople
/// are in panic all the time, and a single one of them fights back.
pub fn run_riot(
    crime: Res<Crime>,
    player: Res<PlayerState>,
    mut rampage: ResMut<Rampage>,
    mut notices: ResMut<Notices>,
    mut provoked: MessageWriter<Provoked>,
    mut peds: Query<(Entity, &mut Ped)>,
) {
    if !crime.rampage() {
        if std::mem::take(&mut *rampage).on {
            for (_, mut ped) in &mut peds {
                ped.grudge &= ped.posted;
            }
        }
        return;
    }
    if !rampage.on {
        rampage.on = true;
        notices.message("SIX STARS! THE WHOLE TOWN IS AFTER YOU".into());
        notices.message("ONLY A VERY DARK PLACE AT NIGHT CAN HIDE YOU".into());
    }
    // Only whom the player killed is not replaced: some are left behind, and
    // the army hits whoever stands in its way.
    if let Some(fighter) = rampage.fighter {
        match peds.get(fighter) {
            Ok((_, ped)) if ped.alive() => {}
            Ok((_, ped)) => (rampage.fighter, rampage.fallen) = (None, ped.by_player),
            Err(_) => rampage.fighter = None,
        }
    }
    if rampage.wants_fighter() {
        let here = player.position();
        let brave = peds
            .iter_mut()
            .filter(|(_, ped)| {
                ped.alive() && matches!(ped.kind, PedKind::Man(_)) && !ped.indoors() && ped.mind() == Mind::Own
            })
            .map(|(entity, ped)| (ped.position.distance(here), entity, ped))
            .min_by(|one, other| one.0.total_cmp(&other.0));
        if let Some((_, entity, mut ped)) = brave {
            ped.grudge = true;
            ped.health = FIGHTER_HEALTH;
            ped.panic = 0;
            ped.aimed_at = 0;
            rampage.fighter = Some(entity);
            provoked.write(Provoked { who: entity, occasion: Occasion::FightsBack });
        }
    }
    let mut rng = rand::thread_rng();
    for (entity, mut ped) in &mut peds {
        if !ped.alive() || rampage.fighter == Some(entity) || ped.mind() != Mind::Own {
            continue;
        }
        match ped.kind {
            PedKind::Law(_) | PedKind::Clerk(_) => {}
            PedKind::Gang(_) => ped.grudge = true,
            _ => {
                if ped.panic < PANIC_STEPS / 4 {
                    ped.panic += PANIC_STEPS;
                }
                if rng.gen_ratio(1, 150) {
                    let occasion = Occasion::Gunfire { by_player: true };
                    provoked.write(Provoked { who: entity, occasion });
                }
            }
        }
    }
}

pub fn spawn_arrivals(
    mut commands: Commands,
    mut library: Library,
    clock: Res<Clock>,
    mut arrivals: MessageReader<NewPed>,
    mut provoked: MessageWriter<Provoked>,
    mut harm: MessageWriter<Harm>,
) {
    for new in arrivals.read() {
        let gun = new.armed.map_or(new.kind.gun(), |armed| armed.0);
        let hats = clock.snowing() && new.stay.is_none() && new.position.x < INDOORS;
        let clothes = outfit(&mut library, new.kind, hats);
        let height = new.end.map_or(0.0, |end| end.height);
        let at = figure_at(new.position, height, new.direction);
        let root = commands.spawn_empty().id();
        let figure = commands
            .spawn((
                Transform::default(),
                Stepped::new(Transform::default()),
                Visibility::default(),
                ChildOf(root),
            ))
            .id();
        let sockets = spawn_figure(&mut commands, figure, &clothes);
        commands.entity(figure).insert(Pose::default());
        commands.entity(root).insert((
            Ped {
                kind: new.kind,
                position: new.position,
                z: height,
                direction: new.direction,
                velocity: Vec2::ZERO,
                health: new.armed.map_or(new.kind.health(), |armed| armed.1),
                state: State::Alive,
                mood: Mood::Walking,
                mood_steps: 200,
                panic: if new.fleeing.is_some() { 3 * PANIC_STEPS } else { 0 },
                flinch: 0,
                trigger: 0.0,
                burst: 0,
                noticed: false,
                // Shopkeepers make up their mind later.
                grudge: new.posted && !matches!(new.kind, PedKind::Clerk(_)),
                posted: new.posted,
                gun,
                // In Gang Mayhem the player gets their guns otherwise.
                drops_gun: new.armed.is_none(),
                by_player: false,
                charred: false,
                aflame: 0,
                quiet: 0,
                aimed_at: 0,
                searching: false,
                waypoint: Waypoint::default(),
                nerve: rand::thread_rng().gen_range(NERVE_STEPS),
                stagger: 0,
                shove: Vec2::ZERO,
                brawl: 0,
                punch: 0,
                blow: Blow::Right,
                waits: false,
                trained: new.trained,
                stay: new.stay,
                tactics: Tactics::default(),
                throw: None,
                figure,
            },
            Stepped::new(at),
            at,
        ));
        if let Some(actor) = new.stands_for {
            commands.entity(root).insert(StandsFor(actor));
        }
        if let Some(End { cause, push, by_player, .. }) = new.end {
            harm.write(Harm { target: root, cause, push, by_player, hit: None });
        }
        if let Some(occasion) = new.fleeing {
            provoked.write(Provoked { who: root, occasion });
        }
        spawn_shadow(&mut commands, &mut library, root);

        // What takes the place of the torso, limb by limb, as each can bleed.
        let body = library.solid(&new.kind.body_texture());
        let offset = [0.1, 0.0, 1.2];
        for limb in Limb::UPPER {
            let flesh = Flesh { spare: true, ..Flesh::new(figure, limb) };
            let mut swap = |model: &str| {
                commands.spawn((
                    Mesh3d(library.limb(model, limb, [SCALE; 3], offset)),
                    MeshMaterial3d(body.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    flesh,
                    ChildOf(sockets.body),
                )).id()
            };
            // `pedhit` while flinching.
            let hit = swap("pedhit");
            // One of the townsmen may fight back one day.
            let long = matches!(gun, Some(WeaponKind::Shotgun | WeaponKind::Ak47));
            let aiming = match new.kind {
                _ if gun.is_none() => None,
                _ if long => Some(swap("polcbodytarshotgun")),
                PedKind::Law(_) => Some(swap("policebodytarg")),
                _ => Some(swap("pedbodytarg")),
            };
            commands.entity(hit).insert(FlinchingBody(root));
            if let Some(aiming) = aiming {
                commands.entity(aiming).insert(AimedBody(root));
            }
        }
        let mut hold = |model: &str, offset, texture: &str| {
            commands.spawn((
                Mesh3d(library.part(model, [SCALE; 3], offset)),
                MeshMaterial3d(library.solid(texture)),
                Transform::default(),
                Visibility::Hidden,
                AimedBody(root),
                ChildOf(sockets.body),
            )).id()
        };
        match gun {
            Some(WeaponKind::Shotgun) => {
                hold("polcshotgun", offset, "s_tex_weapons_2");
            }
            Some(WeaponKind::Ak47) => {
                hold("ak47aiming", [0.1, 0.0, 0.0], "s_tex_weapons_7");
            }
            Some(kind @ (WeaponKind::Uzi | WeaponKind::Mk23)) => {
                hold(kind.aimed_model(), [0.1, 0.0, 0.0], kind.texture());
            }
            Some(_) => {
                hold("policebodytargun", offset, "s_tex_weapons_0");
            }
            None => {}
        }
        if hats && matches!(new.kind, PedKind::Man(_)) {
            let hat = hold(SANTA_HAT.0, offset, SANTA_HAT.1);
            let flesh = Flesh { skin: false, spare: true, ..Flesh::new(figure, Limb::Head) };
            commands.entity(hat).insert(flesh);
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
    let flinches = |ped: &Ped| ped.alive() && ped.flinch > 0 || matches!(ped.state, State::Reeling { .. });
    let aims = |ped: &Ped| {
        (ped.aims(crime.wanted) || ped.covers_player()) && ped.tactics.rolling().is_none()
    };
    let owners: HashMap<Entity, &Ped> = peds.iter().map(|ped| (ped.figure, ped)).collect();
    for (part, mut visibility) in &mut parts {
        let Some(ped) = owners.get(&part.owner) else {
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
            if ped.is_companion() && vehicle.driven_by_player() {
                // They get out of the way.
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
                hit: None,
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
        if ped.mind() != Mind::Own {
            continue;
        }
        if !ped.kind.is_festive() || ped.grudge {
            // The police and the West Gang are used to it, but the gang warns
            // once.
            if matches!(ped.kind, PedKind::Gang(_)) && !ped.grudge && ped.alive() {
                ped.aimed_at = (ped.aimed_at + 1).min(FREEZE_STEPS + 1);
                if ped.aimed_at == FREEZE_STEPS {
                    provoked.write(Provoked { who: entity, occasion: Occasion::Aimed });
                }
            }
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
    (mut provoked, mut slain): (MessageWriter<Provoked>, MessageWriter<Slain>),
    mut crime: ResMut<Crime>,
    (audio, settings): (Res<GameAudio>, Option<Res<Settings>>),
    player: Res<PlayerState>,
    world: Res<CollisionWorld>,
    mut peds: Query<&mut Ped>,
    everybody: Query<Entity, With<Ped>>,
) {
    let limp = settings.as_ref().is_some_and(|settings| settings.ragdolls);
    let most_falling = settings.map_or(0, |settings| settings.most_falling());
    let mut falling = peds.iter().filter(|ped| ped.throw.is_some() && ped.state != State::Dead).count();
    let mut attacked = Vec::new();
    let mut run_over = Vec::new();
    let mut brawls = Vec::new();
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
        // What happens to the trainer's people is nobody's business.
        let own = ped.mind() == Mind::Own;
        let survives = match harm.cause {
            Cause::Bullet => ped.health > 4.0,
            // Only somebody who bears more than anybody else, `NewPed::bearing`.
            Cause::Shotgun => ped.kind == PedKind::Clerk(Clerk::GunDealer) && ped.health > DEALERS_HEALTH,
            Cause::Blow { damage } => ped.health > damage,
            _ => false,
        };
        let blow = matches!(harm.cause, Cause::Blow { .. });
        let drops = match harm.cause {
            Cause::Fire => 0,
            Cause::Blow { .. } => if survives { 3 } else { 12 },
            Cause::Bullet => 10,
            Cause::Shotgun | Cause::Car => 20,
            Cause::Blast => 24,
        };
        if drops > 0 {
            let z = harm.hit.map_or(20.0, |hit| hit.at.z.clamp(1.0, 34.0));
            effects.write(Effect::Blood { at: ped.position, z, drops });
        }
        ped.by_player |= harm.by_player;
        ped.panic = PANIC_STEPS;
        if !harm.by_player && matches!(harm.cause, Cause::Bullet | Cause::Shotgun) {
            // Only the friends of the player hit any of them.
            ped.tactics.shot_at_by_friend();
        }
        if ped.kind == PedKind::Clerk(Clerk::GunDealer) {
            ped.turn_on_player();
        }

        if matches!(ped.kind, PedKind::Gang(_)) || ped.grudge {
            ped.panic = 0;
            if harm.by_player && own && matches!(ped.kind, PedKind::Gang(_)) {
                attacked.push(ped.position);
            }
        }
        if harm.by_player && !burning && own {
            blame(&mut crime, harm.cause, law, !survives);
            if blow {
                brawls.push((harm.target, ped.position));
            }
        }
        if blow && harm.push != Vec2::ZERO {
            // Face to face with whoever did it.
            ped.direction = vector_direction(-harm.push);
        }
        if let (Cause::Blow { damage }, true) = (harm.cause, survives) {
            ped.health -= damage;
            ped.flinch = STAGGER_STEPS / 2;
            ped.stagger = STAGGER_STEPS;
            ped.shove = harm.push;
            // Whoever gets ready to fire has to begin again.
            (ped.trigger, ped.burst, ped.punch, ped.aimed_at) = (0.0, 0, 0, 0);
            let mut occasion = Occasion::Hurt;
            if harm.by_player && ped.brave() && !ped.grudge && !crime.rampage() {
                if ped.brawl == 0 {
                    occasion = Occasion::FightsBack;
                }
                ped.brawl = BRAWL_STEPS;
                ped.panic = 0;
            }
            if ped.mind() != Mind::Blank {
                provoked.write(Provoked { who: harm.target, occasion });
            }
            continue;
        }
        if survives {
            ped.health -= if harm.cause == Cause::Shotgun { SHELL_DAMAGE } else { 4.0 };
            ped.flinch = 3;
            if ped.mind() != Mind::Blank {
                provoked.write(Provoked { who: harm.target, occasion: Occasion::Hurt });
            }
            continue;
        }

        ped.health = 0.0;
        let ragdolls = limp && falling < most_falling;
        slain.write(Slain {
            figure: ped.figure,
            cause: harm.cause,
            tears: harm.hit.is_some_and(|hit| hit.tears),
            push: harm.push,
            woman: ped.kind.is_woman(),
            flies: !ragdolls && matches!(harm.cause, Cause::Blast | Cause::Shotgun),
        });
        falling += usize::from(ragdolls);
        ped.throw = ragdolls.then(|| throw_of(harm, ped.lying()));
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
            Cause::Bullet | Cause::Blow { .. } => {
                ped.state = State::Dying { steps: 0 };
                ped.velocity = Vec2::ZERO;
                // The sound of the bullet alone is the same for everybody.
                if !blow {
                    audio.play_at(Sfx::PedestrianShot, distance);
                }
                if blow || ped.kind.is_woman() {
                    audio.cry_at(ped.kind.is_woman(), distance);
                }
            }
            Cause::Shotgun | Cause::Car | Cause::Blast => {
                let climb = match harm.cause {
                    Cause::Car => (harm.push.length() / 2.4).clamp(2.5, 8.0),
                    _ => 5.0,
                };
                ped.state = if ragdolls { State::Reeling { steps: 0, climb } } else { State::Flying { climb, spin: 0.0 } };
                ped.velocity = harm.push;
                if harm.push != Vec2::ZERO && !ragdolls {
                    ped.direction = vector_direction(harm.push);
                }
                if harm.cause == Cause::Shotgun {
                    audio.play_at(Sfx::PedestrianShot, distance);
                }
                if harm.cause != Cause::Shotgun || ped.kind.is_woman() {
                    audio.cry_at(ped.kind.is_woman(), distance);
                }
                if harm.cause == Cause::Blast {
                    // On fire at once, and black.
                    if !ped.in_flames() {
                        set_alight(&mut commands, &mut library, harm.target);
                    }
                    ped.charred = true;
                    ped.aflame = BLAST_BURNS;
                }
                if !ragdolls {
                    lie_down(&mut commands, &mut library, ped, "hitted", Transform::default());
                } else if ped.charred {
                    commands.entity(ped.figure).insert(Charring);
                }
            }
        }
    }
    rouse_gang(&attacked, peds.iter_mut());
    for (victim, spot) in brawls {
        for who in everybody.iter().filter(|who| *who != victim) {
            let Ok(mut ped) = peds.get_mut(who) else { continue };
            let distance = ped.position.distance(spot);
            if !ped.alive() || distance > EARSHOT || !world.sees(ped.position, spot) {
                continue;
            }
            if ped.is_officer() {
                crime.brawl_near_police();
            } else if distance < BRAWL_SCARE && ped.kind.is_festive() && ped.calm() {
                ped.panic = PANIC_STEPS / 2;
                ped.direction = vector_direction(ped.position - spot);
            }
        }
    }
    for spot in run_over {
        for who in &everybody {
            if peds.get(who).is_ok_and(|ped| ped.witnesses(spot)) {
                provoked.write(Provoked { who, occasion: Occasion::HitAndRun });
            }
        }
    }
}

/// Whoever knocks over lamp posts and phone booths is wanted for it. People
/// see it, and put up with one lamp.
pub fn see_lights_break(
    (mut broken, mut wrecked): (Local<u32>, Local<u32>),
    mut struck: MessageReader<Struck>,
    world: Res<CollisionWorld>,
    (mut crime, mut notices): (ResMut<Crime>, ResMut<Notices>),
    mut provoked: MessageWriter<Provoked>,
    peds: Query<(Entity, &Ped)>,
) {
    if crime.wanted == 0 {
        // With a clean record the first one counts again.
        *wrecked = 0;
    }
    for struck in struck.read() {
        let post = &world.posts[struck.post];
        if !struck.falls || !struck.by_player {
            continue;
        }
        *wrecked += 1;
        if *wrecked % 3 == 1 && crime.add_star(VANDAL_STARS) {
            notices.message("VANDALISM! THE COPS WANT YOU FOR IT".into());
        }
        if !post.is_light() {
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

/// A cop who sees the player take somebody else's car does something about it.
pub fn see_thefts(
    mut thefts: MessageReader<Theft>,
    world: Res<CollisionWorld>,
    (mut crime, mut notices): (ResMut<Crime>, ResMut<Notices>),
    mut provoked: MessageWriter<Provoked>,
    peds: Query<(Entity, &Ped)>,
    vehicles: Query<&Vehicle>,
) {
    for Theft(at) in thefts.read() {
        let sees = |from: Vec2| from.distance(*at) < SIGHT && world.sees(from, *at);
        let on_foot = peds
            .iter()
            .filter(|(_, ped)| ped.alive() && ped.is_officer() && sees(ped.position))
            .min_by(|a, b| a.1.position.distance(*at).total_cmp(&b.1.position.distance(*at)));
        let driving = || {
            vehicles.iter().any(|vehicle| {
                let manned = matches!(vehicle.driver, Driver::Autopilot(_));
                manned && vehicle.spec.crew.is_some() && sees(vehicle.position)
            })
        };
        if (on_foot.is_some() || driving()) && crime.add_star(crate::crime::MAYHEM) {
            notices.message("A COP SAW YOU STEAL THAT CAR!".into());
            if let Some((who, _)) = on_foot {
                provoked.write(Provoked { who, occasion: Occasion::Pursuit });
            }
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
            && ped.mind() == Mind::Own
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
        (true, Cause::Bullet | Cause::Blow { .. }) if deadly => crime.police_killed(),
        (true, Cause::Bullet) => crime.police_shot(),
        (true, Cause::Blow { .. }) => crime.brawl_near_police(),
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
    commands.entity(ped.figure).remove::<(Pose, Stepped)>().insert(at);
    let (legs, body) = if ped.charred {
        (CHARRED.to_string(), CHARRED.to_string())
    } else {
        (ped.kind.legs_texture().to_string(), ped.kind.body_texture())
    };
    for (part, texture, limbs) in [("legs", legs, &Limb::LOWER[..]), ("body", body, &Limb::UPPER[..])] {
        for limb in limbs {
            commands.spawn((
                Mesh3d(library.limb(&format!("{kind}ped1{part}"), *limb, [SCALE; 3], [0.0; 3])),
                MeshMaterial3d(library.solid(&texture)),
                Transform::default(),
                Flesh::new(ped.figure, *limb),
                ChildOf(ped.figure),
            ));
        }
    }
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
    (mut squads, mut melee): (ResMut<Squads>, Local<Melee>),
    // The way to the player, for companions; and the game they belong to.
    (mut leads, mut game): (Local<Ways>, Local<u64>),
    collision: Res<CollisionWorld>,
    (mut crime, escape, began): (ResMut<Crime>, Res<Escape>, Option<Res<Began>>),
    (player, audio): (Res<PlayerState>, Res<GameAudio>),
    (weapons, backup): (Res<WeaponState>, Res<Backup>),
    (mut effects, mut harm): (MessageWriter<Effect>, MessageWriter<Harm>),
    mut shots: MessageWriter<Shot>,
    vehicles: Query<&Vehicle>,
    friends: Query<(Entity, &Companion)>,
    mut peds: Query<(Entity, &mut Ped, &mut Stepped)>,
    mut poses: Query<(&mut Pose, Option<&mut Stepped>), Without<Ped>>,
) {
    let mut rng = rand::thread_rng();
    let ridden = vehicles.iter().find(|vehicle| vehicle.driven_by_player());
    let driving = ridden.is_some();
    // What the player has in their hands blows up.
    let heavy = match ridden {
        Some(vehicle) => vehicle.spec.has_cannon(),
        None => weapons.loaded().is_some_and(|(kind, ammo)| ammo > 0 && kind.blows_up()),
    };
    let friends: Vec<(Entity, Vec2)> = friends
        .iter()
        .filter(|(_, friend)| friend.stands())
        .map(|(entity, friend)| (entity, friend.position))
        .chain(
            peds.iter()
                .filter(|(_, ped, _)| ped.is_companion() && ped.alive())
                .map(|(entity, ped, _)| (entity, ped.position)),
        )
        .collect();
    let on_foot = (crime.alive() && !driving).then(|| player.position());
    let cars: Vec<&Vehicle> = vehicles.iter().collect();
    // Those who are thrown through the air or lie dead are in nobody's way.
    let mut people: Vec<(Entity, Vec2)> = peds
        .iter()
        .filter(|(_, ped, _)| ped.can_be_hit())
        .map(|(entity, ped, _)| (entity, ped.position))
        .collect();
    let indoors = player.x > INDOORS;
    // Behind a closed door nobody loses the player.
    let trail = if indoors { player.position() } else { escape.trail(player.position()) };
    let here = |ped: &Ped| ped.indoors() == indoors;
    let middles = squads_of(peds.iter().map(|(_, ped, _)| ped).filter(|ped| here(ped)), &crime);
    if crime.alive() && middles.iter().any(Option::is_some) {
        squads.renew(trail, &collision, &cars, middles);
    } else {
        squads.at_ease();
    }
    let mut members: [Vec<Vec2>; SQUADS] = Default::default();
    for (_, ped, _) in &peds {
        if ped.alive() && !ped.posted && ped.hostile(crime.wanted) && Squad::of(ped.kind).is_some() {
            members[ped.squad() as usize].push(ped.position);
        }
    }
    let mut comrades: [Comrades; SQUADS] = Default::default();
    for (_, ped, _) in peds.iter().filter(|(_, ped, _)| ped.aims(crime.wanted) && here(ped)) {
        let comrades = &mut comrades[ped.squad() as usize];
        comrades.fighting += 1;
        comrades.flanking += ped.tactics.flanking() as usize;
        comrades.spots.extend(ped.tactics.spot());
    }
    // Whoever fights with bare hands takes turns.
    let fighters: Vec<Fighter> = peds
        .iter()
        .filter(|(_, ped, _)| on_foot.is_some() && here(ped) && ped.alive())
        .filter(|(_, ped, _)| ped.unarmed() && ped.hostile(crime.wanted) || ped.brawl > 0)
        .map(|(who, ped, _)| Fighter { who, at: ped.position, helpless: ped.stagger > 0 })
        .filter(|fighter| fighter.at.distance(player.position()) < melee::ENGAGED)
        .collect();
    melee.plan(&fighters, player.position(), &mut rng);
    // The player's companions, of this game.
    let new_game = began.is_some_and(|began| std::mem::replace(&mut *game, began.count) != began.count);
    let companions: Vec<Entity> = peds
        .iter()
        .filter(|(_, ped, _)| ped.is_companion() && ped.alive())
        .map(|(entity, ..)| entity)
        .collect();
    let mut foes = Vec::new();
    if !companions.is_empty() {
        leads.renew(player.position(), &collision, &cars, &[], trained::PACE);
        let there = |ped: &Ped| crime.alive() && here(ped);
        let all = peds.iter().filter(|(_, ped, _)| there(ped));
        foes.extend(all.filter_map(|(who, ped, _)| {
            let chosen = || backup.wants(who, ped).then(|| trained::Foe::chosen(who, ped));
            trained::Foe::of(who, ped, crime.wanted).or_else(chosen)
        }));
    }
    let leader = trained::Leader {
        at: player.position(),
        pace: player.vel.length(),
        facing: player.dir,
        calm: match ridden {
            Some(vehicle) => vehicle.motion.speed() < 1.0 && !vehicle.airborne(),
            None => crime.alive() && !player.swimming() && !player.out_of_reach(),
        },
        ways: &leads,
    };
    for (entity, mut ped, mut stepped) in &mut peds {
        let ped = &mut *ped;
        if new_game && ped.trained.is_some() {
            commands.entity(entity).despawn();
            continue;
        }
        // The town stands still while the player is in a building.
        if ped.indoors() != indoors {
            continue;
        }
        let around = Around { world: &collision, cars: &cars, people: &people, me: entity };
        // Those who are not of the law lose sight of the player, but for six stars.
        let gangster = ped.kind.crew().is_none() && !crime.rampage();
        let distance = ped.position.distance(player.position());
        // The West Gang waits until its mission is over.
        let vanish = if ped.stay.is_some() { HOLIDAY_OVER } else { VANISH_DISTANCE };
        if distance > vanish && !((ped.posted || ped.is_companion()) && ped.alive()) {
            commands.entity(entity).despawn();
            continue;
        }
        // Whoever has lost the player looks for them where they were.
        let lost = escape.lost() && !indoors && !ped.posted && ped.hunts(&crime);
        ped.searching &= lost;
        let mut tumble = 0.0;
        let mut jumps = false;
        let mut aimed_at = player.position();
        if !ped.aims(crime.wanted) || !crime.alive() || lost {
            ped.tactics.stand_down();
        }
        ped.aflame = ped.aflame.saturating_sub(1);
        match ped.state {
            State::Alive => {
                ped.flinch = ped.flinch.saturating_sub(1);
                ped.quiet = ped.quiet.saturating_sub(1);
                ped.stagger = ped.stagger.saturating_sub(1);
                let disturbed = !ped.calm() || ped.aimed_at > 0 || ped.stagger > 0;
                if let Some(stay) = ped.stay.as_mut().filter(|_| disturbed) {
                    stay.lying = false;
                }
                ped.noticed |= distance < GANG_SIGHT;
                // Those on the street are satisfied once the player is down.
                ped.grudge &= crime.alive() || ped.posted;
                let hunting = crime.alive()
                    && ped.hostile(crime.wanted)
                    && (!gangster || distance < GANG_SIGHT);
                let mut speed = if crime.rampage() { MAYHEM_SPEED } else { HUNT_SPEED };
                let ways = squads.ways(Some(ped.squad()));
                if !ped.posted && Squad::of(ped.kind).is_some() {
                    speed *= squads::pace(ped.position, &members[ped.squad() as usize], trail);
                }
                ped.waits = false;
                if ped.mind() != Mind::Own {
                    (ped.panic, ped.aimed_at) = (0, 0);
                }
                if ped.panic > 0 || on_foot.is_none() || crime.rampage() && !ped.unarmed() {
                    (ped.brawl, ped.punch) = (0, 0);
                }
                if ped.stagger > 0 {
                    ped.velocity = ped.shove;
                    ped.shove *= 0.7;
                } else if ped.mind() == Mind::Blank {
                    trained::stand_there(ped);
                } else if ped.is_companion() {
                    let place = companions.iter().position(|who| *who == entity).unwrap_or(0);
                    match trained::accompany(ped, place, &leader, &foes, &around, &mut rng) {
                        Deed::Nothing => {}
                        Deed::Shoots(shot) => {
                            shots.write(shot);
                        }
                        Deed::Strikes(target, damage) => {
                            audio.play_at(Sfx::Punch, distance);
                            let way = direction_vector(ped.direction);
                            let at = (ped.position + way * 10.0).extend(30.5);
                            harm.write(Harm {
                                target,
                                cause: Cause::Blow { damage },
                                push: way * 0.8,
                                by_player: false,
                                hit: Some(Hit { at, way: way.extend(0.0), tears: false }),
                            });
                        }
                        Deed::TurnsUp => jumps = true,
                    }
                } else if lost && !ped.searching {
                    close_in(ped, trail, FOUND, speed, &around, ways);
                    if ped.position.distance(trail) <= FOUND {
                        // From here in all directions, not all in one.
                        ped.searching = true;
                        ped.direction = rng.gen_range(0.0..360.0);
                        ped.mood = Mood::Walking;
                        ped.mood_steps = rng.gen_range(50..150);
                    }
                } else if lost {
                    wander(ped, &player, &around, &mut rng);
                } else if hunting && ped.unarmed() {
                    // Nobody to hit in a car or in the air; they wait for them.
                    let part = melee.part(entity, &fighters, player.position());
                    if let Part::Waits(to) = part {
                        ped.brawl = BRAWL_STEPS;
                        ped.waits = true;
                        melee::wait(ped, to, player.position(), &around);
                    } else if distance > FIST_FIGHT && part == Part::Alone || on_foot.is_none() {
                        let near = if on_foot.is_none() { FIST_FIGHT } else { 0.0 };
                        close_in(ped, trail, near, BRAWL_SPEED, &around, ways);
                    } else {
                        ped.brawl = BRAWL_STEPS;
                        let (lands, over) = brawl(ped, &player, &around, part == Part::Alone, &mut rng);
                        if let Some(blow) = lands {
                            crime.hurt(melee::damage(blow));
                            audio.play_at(blow.sound(), distance);
                        }
                        if over {
                            melee.has_struck(entity);
                        }
                    }
                } else if hunting {
                    let mut target = Target { at: player.position(), chest: player.chest(), low: player.crouching() };
                    ped.tactics.choose_foe(ped.position, player.position(), &friends, &collision, &mut rng);
                    let foe = ped.tactics.foe.and_then(|foe| friends.iter().find(|(who, _)| *who == foe));
                    if let Some((_, at)) = foe {
                        target = Target { at: *at, chest: at.extend(20.0), low: false };
                    }
                    let comrades = &mut comrades[ped.squad() as usize];
                    let heavy = heavy && foe.is_none();
                    hunt(ped, speed, target, heavy, &around, ways, comrades, &mut shots, &mut rng);
                    aimed_at = target.at;
                } else if ped.posted {
                    ped.velocity = Vec2::ZERO;
                } else if ped.lying() {
                    ped.velocity = Vec2::ZERO;
                } else if ped.brawl > 0 {
                    let part = melee.part(entity, &fighters, player.position());
                    if let Part::Waits(to) = part {
                        ped.brawl -= 1;
                        ped.waits = true;
                        melee::wait(ped, to, player.position(), &around);
                    } else {
                        let (lands, over) = brawl(ped, &player, &around, part == Part::Alone, &mut rng);
                        if let Some(blow) = lands {
                            crime.hurt(melee::damage(blow));
                            audio.play_at(blow.sound(), distance);
                        }
                        if over {
                            melee.has_struck(entity);
                        }
                    }
                } else {
                    wander(ped, &player, &around, &mut rng);
                }
                let keeps_on = hunting || ped.brawl > 0 || ped.stagger > 0 || ped.trained.is_some_and(|one| one.mind != Mind::Own);
                if !ped.lying() {
                    step_on_foot(ped, &around, on_foot, keeps_on, &mut rng);
                }
                if let Ok((mut pose, _)) = poses.get_mut(ped.figure) {
                    let speed = ped.velocity.length();
                    let rolling = ped.tactics.rolling();
                    let shifting = ped.tactics.shifting > 0 || ped.tactics.ducking();
                    ped.tactics.shifting = ped.tactics.shifting.saturating_sub(1);
                    (pose.max_change, pose.waist_change) = match () {
                        _ if rolling.is_some() => (26.0, 2.2),
                        _ if shifting => (13.0, 1.5),
                        _ => (5.0, 1.0),
                    };
                    if let Some(roll) = rolling {
                        ped.tactics.shifting = 14;
                        pose.stand();
                        pose.goal = if roll.opens() { CROUCH } else { TUCKED };
                    } else if ped.tactics.ducking() {
                        pose.phase = 0.0;
                        pose.goal = SQUAT;
                    } else if ped.lying() {
                        pose.goal = SUNBATHING;
                    } else if speed < 0.1 || ped.stagger > 0 {
                        pose.stand();
                    } else if speed > 1.5 && !ped.waits {
                        pose.stride(&PED_RUN, speed / 16.0, -speed);
                    } else {
                        pose.stride(&PED_WALK, speed / 6.0, -speed);
                    }
                    pose.step();
                    if ped.punch > 0 {
                        ped.blow.show(melee::shown(ped.blow, ped.punch), &mut pose, STRAIGHT_GUARD);
                    } else if ped.waits {
                        raise_guard(&mut pose, STRAIGHT_GUARD);
                    }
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
            State::Reeling { steps, climb } => {
                // Bit by bit, or they would leap over a thin wall.
                let bits = ped.velocity.length().ceil().max(1.0);
                for _ in 0..bits as u32 {
                    let next = ped.position + ped.velocity / bits;
                    if blocked_at(&collision, next.x, next.y, WIDTH) {
                        break;
                    }
                    ped.position = next;
                }
                ped.z += climb;
                ped.state = State::Reeling { steps: steps + 1, climb };
                if let Ok((mut pose, _)) = poses.get_mut(ped.figure) {
                    pose.goal = REELING;
                    pose.max_change = 30.0;
                    pose.step();
                }
                if steps + 1 >= REEL_STEPS {
                    ped.state = State::Limp { aloft: true };
                }
            }
            // `ragdoll.rs` has them.
            State::Limp { .. } => continue,
            State::Dying { steps } if ped.throw.is_some_and(|throw| steps >= throw.buckles) => {
                ped.state = State::Limp { aloft: false };
            }
            State::Dying { steps } => {
                // Who lay in the sun just stays there.
                if let Some((mut pose, _)) = poses.get_mut(ped.figure).ok().filter(|_| !ped.lying()) {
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
                if let Some(throw) = ped.throw.as_mut().filter(|_| falling) {
                    // Collapses on the run, and burns on for a while.
                    throw.velocity = gm_to_bevy([ped.velocity.x, ped.velocity.y, 0.0]) * STEPS_PER_SECOND;
                    ped.aflame = FALL_STEPS;
                    ped.state = State::Limp { aloft: false };
                    continue;
                }
                ped.velocity = if falling {
                    let slower = (ped.velocity.length() - BURNING_SLOWS).max(0.0);
                    ped.velocity.normalize_or_zero() * slower
                } else {
                    direction_vector(ped.direction) * BURNING_SPEED
                };
                // Off walls and cars as off a wall in the original.
                step_on_foot(ped, &around, on_foot, false, &mut rng);
                if let Ok((mut pose, _)) = poses.get_mut(ped.figure) {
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

        if let Some(entry) = people.iter_mut().find(|(who, _)| *who == entity) {
            entry.1 = ped.position;
        }

        if let Ok((pose, Some(mut figure))) = poses.get_mut(ped.figure) {
            let roll = ped.tactics.rolling().filter(|_| ped.alive());
            figure.set(roll.map_or(Transform::IDENTITY, |roll| roll.turned(&pose)));
        }
        let runs = ped.tactics.runs() || ped.tactics.rolling().is_some();
        let facing = if ped.alive()
            && !(runs && ped.velocity != Vec2::ZERO)
            && ped.hostile(crime.wanted)
            && !lost
            && (!gangster || distance < GANG_SIGHT)
        {
            vector_direction(aimed_at - ped.position)
        } else {
            ped.direction
        };
        // The limp body turns about its middle.
        let height = if matches!(ped.state, State::Flying { .. }) {
            ped.z + 12.0
        } else if ped.lying() {
            LYING_LOWER
        } else {
            ped.z
        };
        let mut root = figure_at(ped.position, height, facing);
        root.rotation *= Quat::from_rotation_z((-tumble).to_radians());
        if jumps {
            stepped.jump(root);
        } else {
            stepped.set(root);
        }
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

/// How a death throws somebody who goes limp.
fn throw_of(harm: &Harm, lies: bool) -> Throw {
    let rng = &mut rand::thread_rng();
    let level = |way: Vec2, height: f32| gm_to_bevy([way.x, way.y, height]);
    let mut throw = Throw { burnt: harm.cause == Cause::Fire, ..default() };
    match harm.cause {
        Cause::Fire => {}
        Cause::Bullet | Cause::Blow { .. } => {
            let way = harm.hit.map_or(harm.push, |hit| hit.way.truncate()).normalize_or_zero();
            let push = if harm.cause == Cause::Bullet { 130.0 } else { 95.0 };
            let at = harm.hit.map(|hit| gm_to_bevy(hit.at.to_array()));
            throw.hit = at.map(|at| (at, level(way * push, 15.0)));
            throw.buckles = if lies { 0 } else { rng.gen_range(BUCKLES) };
        }
        Cause::Shotgun | Cause::Car | Cause::Blast => {
            let climb = if harm.cause == Cause::Car { (harm.push.length() / 2.4).clamp(2.5, 8.0) } else { 4.5 };
            throw.velocity = level(harm.push, climb) * STEPS_PER_SECOND;
            throw.trips = harm.cause == Cause::Car;
        }
    }
    throw
}

fn leave_remains(ped: &Ped, effects: &mut MessageWriter<Effect>) {
    let size = rand::thread_rng().gen_range(15.0..23.0);
    effects.write(Effect::Pool { at: ped.position, size });
    effects.write(Effect::Money { at: ped.position });
    let armed = matches!(ped.kind, PedKind::Gang(_) | PedKind::Law(_)) || ped.grudge;
    if let Some(kind) = ped.gun.filter(|_| armed && ped.drops_gun) {
        effects.write(Effect::Weapon { at: ped.position + Vec2::new(14.0, 10.0), kind });
    }
}

fn wander(ped: &mut Ped, player: &PlayerState, around: &Around, rng: &mut impl Rng) {
    if ped.panic > 0 {
        ped.panic -= 1;
        // Away from the player, but not all in one line.
        let away = vector_direction(ped.position - player.position());
        if ped.panic % 40 == 39 {
            ped.direction = away + rng.gen_range(-50.0..50.0);
        }
        look_ahead(ped, around, 32.0, 40.0);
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
        // Back to where they stay, if they have gone too far.
        if let Some(stay) = ped.stay.filter(|stay| stay.home.distance(ped.position) > stay.reach) {
            ped.mood = Mood::Walking;
            ped.direction = vector_direction(stay.home - ped.position);
        }
    }
    if ped.mood == Mood::Walking {
        look_ahead(ped, around, 26.0, 12.0);
    }
    ped.velocity = match ped.mood {
        Mood::Walking => direction_vector(ped.direction),
        Mood::Standing => Vec2::ZERO,
    };
}

/// Turn before there is a wall, a car or somebody else, at most `turn` in one
/// step.
fn look_ahead(ped: &mut Ped, around: &Around, distance: f32, turn: f32) {
    let here = ped.position;
    let blocked = |spot: Vec2| around.blocked(here, spot);
    let free = free_heading(blocked, here, ped.direction, distance);
    ped.direction += turn_between(ped.direction, free).clamp(-turn, turn);
}

/// Run to a place, around whatever is in between, and stop close to it, with
/// nothing in between.
fn close_in(ped: &mut Ped, goal: Vec2, close: f32, speed: f32, around: &Around, ways: &Ways) {
    let here = ped.position;
    let way = ped.waypoint.follow(ways, around.world, here, goal);
    let there = here.distance(goal) <= close && (way.is_none() || around.world.sees(here, goal));
    if there {
        ped.direction = vector_direction(goal - here);
        ped.velocity = Vec2::ZERO;
    } else {
        ped.direction = around.heading(here, way.unwrap_or(goal), speed, way.is_some());
        ped.velocity = direction_vector(ped.direction) * speed;
    }
}

/// One step of a fist fight with the player: the blow that lands in it, and
/// whether one is over.
fn brawl(
    ped: &mut Ped,
    player: &PlayerState,
    around: &Around,
    lone: bool,
    rng: &mut impl Rng,
) -> (Option<Blow>, bool) {
    let (here, there) = (ped.position, player.position());
    let distance = here.distance(there);
    ped.velocity = Vec2::ZERO;
    ped.brawl -= 1;
    if ped.brawl == 0 || distance > BRAWL_ENDS || player.swimming() {
        (ped.brawl, ped.punch) = (0, 0);
        return (None, false);
    }
    if distance > BODIES + 6.0 {
        let way = around.heading(here, there, BRAWL_SPEED, false);
        ped.velocity = direction_vector(way) * BRAWL_SPEED.min(distance - BODIES);
    }
    ped.direction = vector_direction(there - here);
    let blow = ped.blow;
    let in_reach = distance <= blow.reach()
        && player.z < 20.0
        && !player.down()
        && !player.dodging()
        && around.world.sees(here, there);
    let (lands, over) = melee::swing(ped, in_reach, lone, rng);
    (lands.then_some(blow), over)
}

/// Officers and gangsters close in on the player, or on a friend of theirs,
/// and open fire; or whatever else they think of, see `tactics.rs`.
#[allow(clippy::too_many_arguments)]
fn hunt(
    ped: &mut Ped,
    speed: f32,
    target: Target,
    heavy: bool,
    around: &Around,
    ways: &Ways,
    comrades: &mut Comrades,
    shots: &mut MessageWriter<Shot>,
    rng: &mut impl Rng,
) {
    let marksman = ped.marksman();
    // A shopkeeper stays at the counter.
    let fights = !matches!(ped.kind, PedKind::Clerk(_));
    let next = if fights {
        ped.tactics.step(ped.position, target, marksman, heavy, around, comrades, rng)
    } else {
        Move::CloseIn
    };
    let run = |ped: &mut Ped, to: Vec2| {
        let way = to - ped.position;
        if way.length() > speed {
            ped.direction = around.heading(ped.position, to, speed, false);
            ped.velocity = direction_vector(ped.direction) * speed;
        } else {
            ped.velocity = way;
        }
    };
    match next {
        Move::Roll(velocity) => {
            ped.velocity = velocity;
            ped.direction = vector_direction(velocity);
            return;
        }
        Move::Run(to) => {
            run(ped, to);
            return;
        }
        Move::Duck => {
            if let Some(spot) = ped.tactics.spot() {
                run(ped, spot);
            }
            return;
        }
        Move::Shoot(from) => run(ped, from),
        Move::CloseIn if ped.tactics.foe.is_some() => {
            // The ways lead to the player only, but this one is in sight.
            if ped.position.distance(target.at) > aim::CLOSE {
                run(ped, target.at);
            } else {
                ped.velocity = Vec2::ZERO;
            }
        }
        Move::CloseIn => close_in(ped, target.at, aim::CLOSE, speed, around, ways),
    }
    let to_target = target.at - ped.position;
    let distance = to_target.length();
    let heading = vector_direction(to_target);

    let crew = ped.kind.crew();
    let gun = ped.gun.unwrap_or(WeaponKind::Pistol);
    let (patience, gain) = match crew {
        None if gun == WeaponKind::Shotgun => (55.0, 1.0),
        None if matches!(gun, WeaponKind::Ak47 | WeaponKind::Uzi) => (44.0, 1.0),
        None => (28.0, 1.0),
        Some(Crew::Cop | Crew::Fbi) => (48.0, 0.5),
        Some(Crew::Army) => (58.0, 1.0),
    };
    ped.trigger += gain;
    if ped.tactics.just_up() {
        // They have made up their mind behind the car.
        ped.trigger = ped.trigger.max(patience - 11.0 * gain);
    }
    if ped.trigger <= patience || distance > aim::RANGE {
        return;
    }
    if !around.world.sees(ped.position, target.at) {
        return;
    }
    let muzzle = ped.position + direction_vector(heading) * 17.0;
    let goal = marksman.aim(target.chest, heading, distance, target.low, rng);
    let shot = Shot::by_enemy(around.me, crew, gun, muzzle, goal);
    shots.write(shot.leaning_on(ped.position, goal, around.cars));
    ped.burst += 1;
    let keeps_firing =
        crew == Some(Crew::Army) || crew.is_none() && matches!(gun, WeaponKind::Ak47 | WeaponKind::Uzi);
    if keeps_firing && ped.burst < 3 {
        // Two more at once.
        ped.trigger = patience - 3.0;
    } else {
        ped.burst = 0;
        ped.trigger = rng.gen_range(0.0..22.0);
        ped.tactics.fired();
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
    around: &Around,
    player: Option<Vec2>,
    hunting: bool,
    rng: &mut impl Rng,
) {
    let world = around.world;
    let here = ped.position;
    if blocked_at(world, here.x, here.y, WIDTH) {
        // Never stay inside a wall, and never walk on through it.
        if let Some(out) = around.out_of_wall(here) {
            ped.velocity = (out - here).clamp_length_max(4.0);
            ped.position += ped.velocity;
        }
        return;
    }
    if !ped.posted {
        let aside = here + around.apart(here);
        if aside != here && !blocked_at(world, aside.x, aside.y, WIDTH) {
            ped.position = aside;
        }
    }
    if ped.velocity == Vec2::ZERO {
        return;
    }
    let next = ped.position + ped.velocity;
    let in_the_way = blocked_at(world, next.x, next.y, WIDTH)
        || around.cars.iter().any(|vehicle| {
            // Moving vehicles do not stop for anybody; see `run_over`.
            vehicle.motion.speed() <= 2.0
                && vehicle.covers(next, WIDTH)
                && !vehicle.covers(ped.position, WIDTH)
        })
        || ped.tactics.rolling().is_none() && around.somebody(ped.position, next)
        || player.is_some_and(|at| {
            at.distance(next) < BODIES && at.distance(next) < at.distance(ped.position)
        });
    if !in_the_way {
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
            if ped.mind() != Mind::Own {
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
                None if ped.grudge => {}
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

/// Those with guns look out for what the player blows up.
#[allow(clippy::too_many_arguments)]
pub fn watch_out(
    mut shots: MessageReader<Shot>,
    thrown: Query<&Thrown>,
    (weapons, player, camera): (Res<WeaponState>, Res<PlayerState>, Res<CameraRig>),
    world: Res<CollisionWorld>,
    crime: Res<Crime>,
    mut peds: Query<&mut Ped>,
) {
    let mut rng = rand::thread_rng();
    let here = player.position();
    let rockets: Vec<Shot> = shots.read().filter(|shot| shot.by_player() && shot.explodes()).copied().collect();
    let aimed = weapons.threatening() && weapons.loaded().is_some_and(|(kind, _)| kind.blows_up());
    if rockets.is_empty() && thrown.is_empty() && !aimed {
        return;
    }
    for mut ped in &mut peds {
        if !ped.aims(crime.wanted) || matches!(ped.kind, PedKind::Clerk(_)) {
            continue;
        }
        let (at, who) = (ped.position, ped.marksman());
        let rocket = rockets.iter().find(|shot| shot.comes_near(at) && world.sees(shot.from.truncate(), at));
        let grenade = thrown.iter().map(Thrown::lands).find(|spot| spot.distance(at) < GRENADES_SCARE);
        if let Some(shot) = rocket {
            ped.tactics.warn(Danger::Rocket, shot.towards(), at - shot.from.truncate(), who, &mut rng);
        } else if let Some(spot) = grenade {
            ped.tactics.warn(Danger::Grenade, (at - spot).normalize_or(Vec2::X), at - spot, who, &mut rng);
        } else if aimed
            && at.distance(here) < ROCKETS_SCARE
            && tactics::points_at(here, camera.yaw, at, 12.0)
            && world.sees(here, at)
        {
            ped.tactics.warn(Danger::Aimed, direction_vector(camera.yaw), at - here, who, &mut rng);
        }
    }
}

#[cfg(test)]
impl Ped {
    pub fn for_tests(kind: PedKind, position: Vec2) -> Self {
        Self { kind, ..tests::gangster(position, false) }
    }

    pub fn die_for_tests(&mut self) {
        self.state = State::Dead;
    }

    pub fn with_figure(self, figure: Entity) -> Self {
        Self { figure, ..self }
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
                    outfit(&mut library, kind, snowing).hat.is_some_and(|(mesh, _)| mesh == hat)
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
            gun: Some(WeaponKind::Pistol),
            drops_gun: true,
            by_player: false,
            charred: false,
            aflame: 0,
            quiet: 0,
            aimed_at: 0,
            searching: false,
            waypoint: Waypoint::default(),
            nerve: *NERVE_STEPS.start(),
            stagger: 0,
            shove: Vec2::ZERO,
            brawl: 0,
            punch: 0,
            blow: Blow::Right,
            waits: false,
            trained: None,
            stay: None,
            tactics: Tactics::default(),
            throw: None,
            figure: Entity::PLACEHOLDER,
        }
    }

    /// Open ground in Seaside City.
    pub(super) const GROUND: Vec2 = Vec2::new(4200.0, 6500.0);

    /// A town where harm is done, and people live on, with the player beside
    /// the first of `people`.
    pub(super) fn fight(people: impl IntoIterator<Item = Ped>) -> (App, Vec<Entity>) {
        let mut app = App::new();
        let mut player = PlayerState::default();
        player.place(GROUND, 0.0);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .insert_resource(crate::modelfmt::load_model_cache())
            .init_resource::<crate::library::LibraryStore>()
            .insert_resource(crate::world::town_collision())
            .insert_resource(GameAudio::silent())
            .insert_resource(player)
            .init_resource::<Crime>()
            .init_resource::<WeaponState>()
            .init_resource::<CameraRig>()
            .init_resource::<Escape>()
            .init_resource::<Squads>()
            .init_resource::<Backup>()
            .add_message::<Harm>()
            .add_message::<Effect>()
            .add_message::<Shot>()
            .add_message::<Provoked>()
            .add_message::<Slain>()
            .add_systems(Update, (watch_out, suffer, crate::backup::call_backup, live).chain());
        let people = people
            .into_iter()
            .map(|ped| {
                let figure = app.world_mut().spawn(Pose::default()).id();
                let at = Stepped::new(Transform::default());
                app.world_mut().spawn((Ped { figure, ..ped }, at)).id()
            })
            .collect();
        (app, people)
    }

    pub(super) fn man(offset: Vec2, nerve: u32) -> Ped {
        Ped { nerve, ..Ped::for_tests(PedKind::Man(0), GROUND + offset) }
    }

    pub(super) fn punch(app: &mut App, target: Entity, damage: f32) {
        let push = Vec2::X;
        app.world_mut().write_message(Harm {
            target,
            cause: Cause::Blow { damage },
            push,
            by_player: true,
            hit: None,
        });
        app.update();
    }

    pub(super) fn ped(app: &App, who: Entity) -> &Ped {
        app.world().get::<Ped>(who).unwrap()
    }

    #[test]
    fn a_sunbather_lies_there_until_disturbed_and_stays_on_the_island() {
        let home = crate::island::MIDDLE + Vec2::new(0.0, 480.0);
        let sunbather = Ped {
            stay: Some(Stay { home, reach: 60.0, lying: true }),
            ..Ped::for_tests(PedKind::Man(0), home)
        };
        let (mut app, people) = fight([sunbather]);
        app.world_mut().resource_mut::<PlayerState>().place(home + Vec2::new(0.0, -200.0), 0.0);
        for _ in 0..200 {
            app.update();
        }
        assert!(ped(&app, people[0]).lying());
        assert_eq!(ped(&app, people[0]).position, home);
        app.world_mut().get_mut::<Ped>(people[0]).unwrap().stop_and_face(home + Vec2::X, 20);
        assert_eq!(ped(&app, people[0]).direction, 0.0, "talks lying down");

        punch(&mut app, people[0], 1.0);
        let mut farthest = 0.0f32;
        for _ in 0..4000 {
            app.update();
            let ped = ped(&app, people[0]);
            assert!(!ped.lying());
            farthest = farthest.max(ped.position.distance(home));
            let world = app.world().resource::<CollisionWorld>();
            assert!(!world.in_sea(ped.position), "{}", ped.position);
        }
        assert!(farthest > 100.0, "ran {farthest}");
        assert!(ped(&app, people[0]).position.distance(home) < 350.0, "and came back");
    }

    #[test]
    fn a_punched_townsman_staggers_runs_and_goes_down_in_the_end() {
        let onlooker = man(Vec2::new(-90.0, 0.0), 90);
        let far = man(Vec2::new(-300.0, 0.0), 90);
        let (mut app, who) = fight([man(Vec2::new(16.0, 0.0), 90), onlooker, far]);
        let start = ped(&app, who[0]).position;
        punch(&mut app, who[0], 5.0);
        let victim = ped(&app, who[0]);
        assert_eq!((victim.health, victim.brawl), (15.0, 0));
        assert!(victim.stagger > 0 && victim.panic > 0 && victim.alive());
        assert!(victim.position.x > start.x, "thrown back");
        assert!(turn_between(victim.direction, 180.0).abs() < 1.0, "sees who did it");
        assert!(ped(&app, who[1]).panic > 0 && ped(&app, who[2]).panic == 0);
        assert_eq!(app.world().resource::<Crime>().wanted, 0, "no police there");
        for _ in 0..40 {
            app.update();
        }
        assert!(ped(&app, who[0]).position.x > start.x + 40.0, "and off");
        punch(&mut app, who[0], 5.0);
        punch(&mut app, who[0], 10.0);
        assert!(!ped(&app, who[0]).alive() && ped(&app, who[0]).by_player);
        // As bad as any other killing.
        assert_eq!(app.world().resource::<Crime>().nerves(), 10.0);
        for _ in 0..80 {
            app.update();
        }
        assert_eq!(ped(&app, who[0]).state, State::Dead);
    }

    #[test]
    fn a_blast_sets_people_on_fire_at_once() {
        let (mut app, who) = fight([man(Vec2::new(60.0, 0.0), 90)]);
        let harm = Harm { target: who[0], cause: Cause::Blast, push: Vec2::X * 7.0, by_player: true, hit: None };
        app.world_mut().write_message(harm);
        app.update();
        let victim = ped(&app, who[0]);
        assert!(victim.in_flames() && victim.charred && victim.thrown() && !victim.alive());
        assert_eq!(app.world().resource::<Messages<Slain>>().len(), 1);
        for _ in 0..BLAST_BURNS {
            app.update();
        }
        assert!(!ped(&app, who[0]).in_flames() && ped(&app, who[0]).state == State::Dead);
    }

    #[test]
    fn a_brave_man_hits_back_until_the_player_is_gone() {
        let (mut app, who) = fight([man(Vec2::new(60.0, 0.0), BRAVE + 1)]);
        let health = |app: &App| app.world().resource::<Crime>().health;
        let whole = health(&app);
        punch(&mut app, who[0], 5.0);
        for _ in 0..90 {
            app.update();
        }
        let lost = whole - health(&app);
        assert!((2.0..=4.0).contains(&(lost / BRAWL_DAMAGE)), "{lost}");
        let distance = ped(&app, who[0]).position.distance(GROUND);
        assert!((BODIES - 0.1..Blow::Right.reach()).contains(&distance), "{distance}");
        assert_eq!(app.world().resource::<Crime>().wanted, 0);
        assert_eq!(app.world().resource::<Messages<Shot>>().len(), 0, "with his fists only");
        app.world_mut().resource_mut::<PlayerState>().x -= BRAWL_ENDS + 50.0;
        app.update();
        assert!(ped(&app, who[0]).brawl == 0 && ped(&app, who[0]).calm());
        // Women and the timid run.
        assert!(!man(Vec2::ZERO, BRAVE).brave());
        let woman = Ped::for_tests(PedKind::Woman(0), Vec2::ZERO);
        assert!(!Ped { nerve: 150, ..woman }.brave());
    }

    #[test]
    fn the_police_mind_fist_fights() {
        let cop = |x| Ped::for_tests(PedKind::Law(Crew::Cop), GROUND + Vec2::new(x, 0.0));
        let wanted = |app: &App| app.world().resource::<Crime>().wanted;
        let (mut app, who) = fight([man(Vec2::new(16.0, 0.0), 90), cop(150.0)]);
        punch(&mut app, who[0], 5.0);
        assert_eq!(wanted(&app), 1, "an officer saw it");
        let (mut app, who) = fight([cop(16.0)]);
        punch(&mut app, who[0], 5.0);
        assert_eq!(wanted(&app), 1);
        // Blow after blow he never gets to shoot.
        app.world_mut().get_mut::<Ped>(who[0]).unwrap().health = 500.0;
        for step in 0..200 {
            if step % 10 == 0 {
                punch(&mut app, who[0], 1.0);
            }
            app.update();
        }
        assert_eq!(app.world().resource::<Messages<Shot>>().len(), 0);
        // First he may look for cover, which took up to 661 steps in 200 fights.
        for _ in 0..1500 {
            app.update();
            if !app.world().resource::<Messages<Shot>>().is_empty() {
                return;
            }
        }
        panic!("he should shoot once he is left alone");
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
    fn six_stars_turn_the_town_against_the_player() {
        let mut app = App::new();
        app.add_message::<Provoked>()
            .init_resource::<Crime>()
            .init_resource::<PlayerState>()
            .init_resource::<Rampage>()
            .init_resource::<Notices>()
            .add_systems(Update, run_riot);
        let mut add = |kind, x| app.world_mut().spawn(Ped::for_tests(kind, Vec2::new(x, 0.0))).id();
        let men = [100.0, 200.0, 300.0].map(|x| add(PedKind::Man(1), x));
        let woman = add(PedKind::Woman(1), 50.0);
        let gang = add(PedKind::Gang(0), 900.0);
        let ped = |app: &App, who: Entity| {
            let ped = app.world().get::<Ped>(who).unwrap();
            (ped.grudge, ped.panic > 0)
        };
        let fighters = |app: &App| men.into_iter().filter(|who| ped(app, *who).0).collect::<Vec<_>>();

        app.world_mut().resource_mut::<Crime>().set_wanted(5);
        app.update();
        assert!(fighters(&app).is_empty() && ped(&app, woman) == (false, false));

        app.world_mut().resource_mut::<Crime>().set_wanted(6);
        for _ in 0..200 {
            app.update();
            let brave = fighters(&app);
            assert_eq!(brave.len(), 1, "one, and only one");
            assert_eq!(ped(&app, brave[0]), (true, false));
            assert!(men.iter().all(|who| *who == brave[0] || ped(&app, *who) == (false, true)));
            assert_eq!((ped(&app, woman), ped(&app, gang).0), ((false, true), true));
        }

        // The army hits him: another one takes his place.
        let first = fighters(&app)[0];
        app.world_mut().get_mut::<Ped>(first).unwrap().state = State::Dead;
        app.world_mut().get_mut::<Ped>(first).unwrap().grudge = false;
        app.update();
        let second = fighters(&app);
        assert!(second.len() == 1 && second[0] != first);
        // The player kills that one: he was the last.
        let mut dead = app.world_mut().get_mut::<Ped>(second[0]).unwrap();
        (dead.state, dead.by_player, dead.grudge) = (State::Dead, true, false);
        for _ in 0..50 {
            app.update();
            assert!(fighters(&app).is_empty());
        }

        // It is over, and the next time begins anew.
        app.world_mut().resource_mut::<Crime>().set_wanted(0);
        app.update();
        assert!(!ped(&app, gang).0);
        app.world_mut().resource_mut::<Crime>().set_wanted(6);
        app.update();
        assert_eq!(fighters(&app).len(), 1);
    }

    #[test]
    fn whoever_drove_a_car_that_blows_up_is_thrown_out_or_burns() {
        let mut rng = rand::thread_rng();
        let mut car = crate::vehicles::tests::test_car(GROUND, Vec2::ZERO);
        car.hit_by_player = true;
        let mut seen = [0, 0];
        for _ in 0..100 {
            let spot = GROUND + Vec2::Y * 30.0;
            let out = NewPed::blown_out_of(&car, spot, &mut rng);
            let end = out.end.unwrap();
            assert!(end.by_player && out.kind == car.rider && out.fleeing.is_none());
            match end.cause {
                // Away from the car, and off the ground.
                Cause::Blast => {
                    assert!(end.push.y > 2.0 && end.height > 0.0);
                    seen[0] += 1;
                }
                Cause::Fire => {
                    assert!(end.push == Vec2::ZERO && end.height == 0.0);
                    seen[1] += 1;
                }
                _ => panic!("{:?}", end.cause),
            }
        }
        assert!(seen[0] > 20 && seen[1] > 10, "{seen:?}");
    }

    #[test]
    fn a_town_in_mayhem_keeps_people_to_scare() {
        let mut rng = rand::thread_rng();
        for _ in 0..200 {
            let mut about = Vec::new();
            while about.len() < MOST_IN_MAYHEM {
                about.push(in_mayhem(about.iter().copied(), [MOST_LAW, MOST_GANG], true, &mut rng));
            }
            let count = |is: fn(&PedKind) -> bool| about.iter().filter(|kind| is(kind)).count();
            assert!(count(|kind| kind.crew().is_some()) <= MOST_LAW);
            assert!(count(|kind| matches!(kind, PedKind::Gang(_))) <= MOST_GANG);
            assert!(count(|kind| matches!(kind, PedKind::Man(_))) >= 1);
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

    fn stroll(world: &CollisionWorld, count: usize, panic: bool, from: Vec2) -> (usize, usize) {
        let mut rng = rand::thread_rng();
        let mut app = App::new();
        let player = PlayerState::default();
        let mut peds: Vec<(Entity, Ped)> = Vec::new();
        while peds.len() < count {
            let at = from + Vec2::new(rng.gen_range(-300.0..300.0), rng.gen_range(-300.0..300.0));
            let apart = peds.iter().all(|(_, ped)| ped.position.distance(at) > BODIES);
            if apart && !blocked_at(world, at.x, at.y, WIDTH) {
                peds.push((app.world_mut().spawn_empty().id(), gangster(at, false)));
            }
        }
        let (mut stuck, mut steps) = (0, 0);
        for step in 0..600 {
            for index in 0..peds.len() {
                let people: Vec<_> = peds.iter().map(|(who, ped)| (*who, ped.position)).collect();
                let (me, ped) = &mut peds[index];
                let around = Around { world, cars: &[], people: &people, me: *me };
                ped.panic = if panic { 700 - step } else { 0 };
                wander(ped, &player, &around, &mut rng);
                let walks = ped.velocity != Vec2::ZERO;
                step_on_foot(ped, &around, None, false, &mut rng);
                steps += walks as usize;
                stuck += (walks && ped.velocity == Vec2::ZERO) as usize;
                assert!(!blocked_at(world, ped.position.x, ped.position.y, WIDTH));
                let nearest = people.iter().filter(|(who, _)| who != me);
                let nearest = nearest.map(|(_, at)| at.distance(ped.position));
                assert!(nearest.fold(f32::MAX, f32::min) > BODIES - 0.2);
            }
        }
        (stuck, steps)
    }

    #[test]
    fn strollers_turn_before_walls_and_each_other() {
        let world = crate::world::town_collision();
        for from in [Vec2::new(5760.0, 1456.0), Vec2::new(4650.0, 5900.0), Vec2::new(5930.0, 3760.0)] {
            for panic in [false, true] {
                // Several rounds, as one alone now and then is unlucky.
                let rounds = [(); 4].map(|_| stroll(&world, 12, panic, from));
                let (stuck, steps) = rounds.iter().fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
                assert!(steps > 4000 && stuck * 50 < steps, "{from} {panic}: {stuck} of {steps}");
            }
        }
    }

    #[test]
    fn who_is_in_a_wall_comes_out_the_short_way() {
        let world = crate::world::town_collision();
        let mut rng = rand::thread_rng();
        // From open ground into the first wall.
        let mut at = Vec2::new(5760.0, 1456.0);
        while !blocked_at(&world, at.x, at.y, WIDTH) {
            at.x += 1.0;
        }
        let mut ped = gangster(at + Vec2::X * 6.0, false);
        ped.velocity = Vec2::X * 4.0;
        let around = Around { world: &world, cars: &[], people: &[], me: Entity::PLACEHOLDER };
        for _ in 0..10 {
            step_on_foot(&mut ped, &around, None, true, &mut rng);
            ped.velocity = Vec2::ZERO;
        }
        assert!(!blocked_at(&world, ped.position.x, ped.position.y, WIDTH));
        assert!(ped.position.distance(at) < 25.0);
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

    /// Two squads some streets away: each stays together, and arrives.
    #[test]
    fn a_squad_arrives_together() {
        let far = |x: f32, y: f32, crew| Ped::for_tests(PedKind::Law(crew), GROUND + Vec2::new(x, y));
        let world = crate::world::town_collision();
        // The last one starts far behind the first two.
        let starts: Vec<Vec2> = [Vec2::new(0.0, -520.0), Vec2::new(30.0, -520.0), Vec2::new(0.0, -760.0)]
            .into_iter()
            .map(|start| {
                (0..400)
                    .map(|n| start + Vec2::from_angle(n as f32) * n as f32 * 0.6)
                    .find(|at| !blocked_at(&world, GROUND.x + at.x, GROUND.y + at.y, 9.0))
                    .unwrap()
            })
            .collect();
        let (mut app, people) = fight(starts.iter().map(|at| far(at.x, at.y, Crew::Cop)));
        app.world_mut().resource_mut::<Crime>().set_wanted(2);
        app.world_mut().resource_mut::<Crime>().god = true;
        let gap = |app: &App| {
            let far = people.iter().map(|who| ped(app, *who).position.distance(GROUND));
            let (low, high) = far.fold((f32::MAX, 0f32), |(low, high), at| (low.min(at), high.max(at)));
            (low, high - low)
        };
        let before = gap(&app).1;
        let mut arrived = 0;
        for _ in 0..1500 {
            app.update();
            let (nearest, gap) = gap(&app);
            if nearest < 235.0 && arrived == 0 {
                println!("gap {before:.0} before, {gap:.0} on arrival");
                assert!(gap < before * 0.75 && gap < 190.0, "{gap}");
                arrived = 1;
            }
            if people.iter().all(|who| ped(&app, *who).position.distance(GROUND) < 130.0) {
                arrived = 2;
                break;
            }
        }
        assert_eq!(arrived, 2, "{:?}", people.iter().map(|who| ped(&app, *who).position - GROUND).collect::<Vec<_>>());
    }

    #[test]
    fn a_cop_who_sees_a_theft_adds_a_star() {
        for (kind, away, stars) in [
            (PedKind::Law(Crew::Cop), 100.0, 1),
            (PedKind::Law(Crew::Cop), 3000.0, 0),
            (PedKind::Woman(0), 100.0, 0),
        ] {
            let (mut app, _) = fight([Ped::for_tests(kind, GROUND + Vec2::new(0.0, away))]);
            app.init_resource::<Notices>().add_message::<Theft>().add_systems(PostUpdate, see_thefts);
            app.world_mut().write_message(Theft(GROUND));
            app.update();
            assert_eq!(app.world().resource::<Crime>().wanted, stars, "{kind:?} {away}");
        }
    }

    #[test]
    fn lamps_and_phone_booths_cost_stars() {
        let (mut app, _) = fight([]);
        app.init_resource::<Notices>().add_message::<Struck>().add_systems(PostUpdate, see_lights_break);
        let mut world = app.world_mut().resource_mut::<CollisionWorld>();
        world.posts = vec![crate::street::Post::new(crate::street::Kind::Booth, GROUND, 0.0)];
        let mut stars = Vec::new();
        for (by_player, falls) in [(false, true), (true, false), (true, true), (true, true), (true, true), (true, true)] {
            app.world_mut().write_message(Struck { post: 0, velocity: Vec2::X, falls, by_player });
            app.update();
            stars.push(app.world().resource::<Crime>().wanted);
        }
        assert_eq!(stars, [0, 0, 1, 1, 1, 2]);
    }

    /// The beach: nothing but open ground.
    const BEACH: Vec2 = Vec2::new(4500.0, 9400.0);

    /// Officers so far from a player on the beach, at three stars.
    fn shootout(offsets: &[Vec2], cars: &[(Vec2, f32)]) -> (App, Vec<Entity>) {
        let cops = offsets.iter().map(|offset| {
            Ped { health: 5000.0, ..Ped::for_tests(PedKind::Law(Crew::Cop), BEACH + *offset) }
        });
        let (mut app, people) = fight(cops);
        app.world_mut().resource_mut::<PlayerState>().place(BEACH, 0.0);
        app.world_mut().resource_mut::<Crime>().set_wanted(3);
        app.world_mut().resource_mut::<Crime>().god = true;
        for (offset, heading) in cars {
            let car = crate::vehicles::parked(&crate::vehicles::MUSTANG, BEACH + *offset, *heading);
            app.world_mut().spawn(car);
        }
        (app, people)
    }

    #[test]
    fn officers_crouch_behind_cars_and_get_up_to_shoot() {
        let offsets = [Vec2::new(230.0, -30.0), Vec2::new(240.0, 0.0), Vec2::new(230.0, 30.0)];
        let (mut app, cops) = shootout(&offsets, &[(Vec2::new(170.0, 0.0), 90.0)]);
        let (mut ducked, mut fired_over) = (0, 0);
        let mut seen = app.world().resource::<Messages<Shot>>().get_cursor_current();
        for _ in 0..1500 {
            app.update();
            let shots: Vec<Shot> = seen.read(app.world().resource::<Messages<Shot>>()).copied().collect();
            fired_over += shots.iter().filter(|shot| shot.from.z > 23.5).count();
            for cop in &cops {
                let cop = ped(&app, *cop);
                if cop.lies_low() && cop.tactics.rolling().is_none() {
                    ducked += 1;
                    let corner = !app.world().resource::<CollisionWorld>().sees(cop.tactics.spot().unwrap(), BEACH);
                    assert!(corner || cop.position.x > BEACH.x + 170.0, "{}", cop.position - BEACH);
                    assert!(!cop.covers(cop.position, 26.0) && cop.covers(cop.position, 12.0));
                }
            }
        }
        assert!(ducked > 200 && fired_over > 3, "{ducked} steps down, {fired_over} shots over the car");
    }

    #[test]
    fn some_go_around_the_player() {
        let offsets: Vec<Vec2> = (0..6).map(|n| Vec2::new(210.0, n as f32 * 30.0 - 75.0)).collect();
        let (mut app, cops) = shootout(&offsets, &[]);
        let mut most = 0;
        for _ in 0..900 {
            app.update();
            most = most.max(cops.iter().filter(|cop| ped(&app, **cop).tactics.flanking()).count());
        }
        assert!((1..=3).contains(&most), "{most} at once");
        let sides: Vec<f32> = cops
            .iter()
            .map(|cop| vector_direction(ped(&app, *cop).position - BEACH))
            .collect();
        let widest = sides
            .iter()
            .flat_map(|one| sides.iter().map(|other| turn_between(*one, *other).abs()))
            .fold(0.0, f32::max);
        assert!(widest > 70.0, "from all sides: {sides:?}");
    }

    #[test]
    fn a_rocket_sends_them_rolling() {
        let (mut rolled, tries) = (0, 40);
        let (mut app, cops) = shootout(&[Vec2::new(260.0, 0.0)], &[]);
        for _ in 0..tries {
            let mut cop = app.world_mut().get_mut::<Ped>(cops[0]).unwrap();
            (cop.position, cop.tactics) = (BEACH + Vec2::new(260.0, 0.0), Tactics::default());
            app.update();
            app.world_mut().write_message(Shot::rocket_for_tests(BEACH, Vec2::X));
            let before = ped(&app, cops[0]).position;
            let mut rolls = false;
            for _ in 0..20 {
                app.update();
                rolls |= ped(&app, cops[0]).tactics.rolling().is_some();
            }
            assert_eq!(ped(&app, cops[0]).exposed() < 1.0, ped(&app, cops[0]).lies_low());
            if rolls {
                rolled += 1;
                let aside = (ped(&app, cops[0]).position - before).y.abs();
                assert!(aside > 60.0, "{aside}");
            }
        }
        assert!((12..36).contains(&rolled), "{rolled} of {tries}");
    }

    #[test]
    fn some_go_for_a_friend_of_the_player() {
        let offsets: Vec<Vec2> = (0..5).map(|n| Vec2::new(180.0, n as f32 * 30.0 - 60.0)).collect();
        let (mut app, cops) = shootout(&offsets, &[]);
        let friend = app.world_mut().spawn(Companion::for_tests(BEACH + Vec2::new(20.0, 110.0))).id();
        let (mut at_friend, mut at_player) = (0, 0);
        for _ in 0..900 {
            app.update();
            for cop in &cops {
                match ped(&app, *cop).tactics.foe {
                    Some(foe) => {
                        assert_eq!(foe, friend);
                        at_friend += 1;
                    }
                    None => at_player += 1,
                }
            }
        }
        assert!(at_friend > 300 && at_player > 1000, "{at_friend} and {at_player}");
        // Somebody on the ground is left alone.
        app.world_mut().get_mut::<Companion>(friend).unwrap().hurt(1000.0);
        app.update();
        assert!(cops.iter().all(|cop| ped(&app, *cop).tactics.foe.is_none()));
    }
}
