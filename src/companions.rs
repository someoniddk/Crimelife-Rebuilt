//! The friends whom the player can call with the Horizon phone: Dominic
//! Binnibon and Jango Gomez from Miami Traffic 3, and whoever of Eric and
//! Franky is not played. They come running, keep close, go into buildings too,
//! shoot at whoever is after the player, ride along, and help each other and
//! the player up.
//!
//! They use the gun the player gives them until it is empty. If the player
//! keeps to one gun, they get themselves the same.
//!
//! The body of Binnibon and Gomez is Eric's, with a head, fur and clothes of
//! their own, and a tail; see `tools/make_friends.py`.

use bevy::prelude::*;
use rand::Rng;
use std::collections::VecDeque;

use crate::actors::{Actor, Role};
use crate::audio::{GameAudio, Sfx};
use crate::backup::{Backup, LESS_URGENT};
use crate::bowling::Bowling;
use crate::crime::Crime;
use crate::effects::Effect;
use crate::heroes::Hero;
use crate::hud::Notices;
use crate::interiors::{Place, BURGERS, GUN_SHOP_SIGN, ONLINE};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{fall_dead, spawn_shadow, Ped};
use crate::paint::Paint;
use crate::paths::{Around, Waypoint, Ways};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{blocked_at, solid_at, CameraRig, PlayerState, BODIES};
use crate::progress::{Began, Progress};
use crate::ragdoll::{Limp, Throw};
use crate::rig::{
    figure_at, spawn_figure, BodyPart, Pose, LEAN, LEFT_SHIN, LEFT_THIGH, PLAYER_RUN,
    PLAYER_WALK, RIGHT_SHIN, RIGHT_THIGH,
};
use crate::settings::Settings;
use crate::steps::{Presses, Stepped};
use crate::tactics::shielded;
use crate::vehicles::{DrivingState, Vehicle};
use crate::weapons::{spawn_pickup, Shot, WeaponKind, WeaponState, KINDS};
use crate::world::{CollisionWorld, INDOORS};

const SCALE: f32 = 6.4;
const WIDTH: f32 = 5.0;
pub const HEALTH: f32 = 100.0;
/// What is left to who has been helped up, and what comes back in a step of
/// peace, after so many steps.
const HELPED_UP: f32 = 60.0;
const HEALS: f32 = 0.2;
const PEACE: u32 = 150;
/// As fast as the player, and faster the further they are behind.
const RUN: f32 = 6.5;
const STROLL: f32 = 2.2;
const SPRINTS: [(f32, f32); 2] = [(380.0, 10.0), (220.0, 8.2)];
/// They stop this close to the player and set off again from this far, one
/// behind the other.
const CLOSE: [f32; 3] = [44.0, 64.0, 84.0];
const SET_OFF: f32 = 34.0;
const HURRY: f32 = 130.0;
/// From this far, or after so many steps without getting closer, they do not
/// walk any more but are there: around the next corner, or after some more
/// steps in plain sight.
const TOO_FAR: f32 = 620.0;
const STUCK: u32 = 75;
const STUCK_FOR_LONG: u32 = 120;
/// Somebody on the ground this far away is not waited for.
const LOST: f32 = 900.0;
/// How far around the player they turn up, after a call and to catch up.
const NEAR: [f32; 2] = [170.0, 400.0];
const NEARER: [f32; 2] = [80.0, 210.0];
/// Steps after which they no longer mind being seen as they turn up.
const IN_A_HURRY: u32 = 90;
/// Steps until they are there after a call, and after a mission.
const COMES: u32 = 75;
const COMES_BACK: u32 = 40;
/// Steps until the first is through a door behind the player, and until the
/// next one is.
const THROUGH_THE_DOOR: u32 = 10;
const NEXT_ONE: u32 = 14;
/// Degrees they turn in a step, and while they aim; how much faster or slower
/// they get in one; and for how many steps they keep to a way around something.
const TURN: f32 = 15.0;
const AIM_TURN: f32 = 24.0;
const PUSH_OFF: f32 = 1.8;
const DETOUR: u32 = 6;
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
/// From here they help somebody up, and so many steps it takes. Friends who lie
/// further away than this have to wait for the player.
const HELPS: f32 = 23.0;
const HELP_STEPS: u32 = 55;
const HELPS_FRIENDS: f32 = 420.0;
/// The player has a friend to rely on if one is this close.
const RELIES: f32 = 700.0;
/// This close to a friend, and looking at them, the player can hand over a gun.
const GIVES: f32 = 72.0;
const GIVES_AT: f32 = 28.0;
/// How much the player has to use a gun, in pickups' worth of ammunition,
/// until it is their favourite; it must be ahead of the last one by this much.
/// Of what was before, each pickup's worth leaves so much less.
const FAVOURITE: f32 = 1.2;
const AHEAD: f32 = 1.25;
const FORGETS: f32 = 0.3;
/// Steps between two talks while all is quiet, and between two warnings.
const SMALL_TALK: std::ops::Range<u32> = 1300..2600;
const WARNS_AGAIN: u32 = 1800;
/// Whoever was sent home is gone after so many steps.
const LEAVES: u32 = 150;
const STEPS_PER_SECOND: f32 = 30.0;
/// Their knees give way for so many steps before they go limp.
const BUCKLES: u32 = 8;
/// The tail swings on this joint, in model units.
const TAIL: Vec3 = Vec3::new(-0.2, 0.0, -0.2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Friend {
    Binnibon,
    Gomez,
    Eric,
    Franky,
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
    BinnibonLostGun,
    BinnibonNoAmmo,
    BinnibonThanks,
    BinnibonGunPlace,
    BinnibonDontHurtHim,
    BinnibonAsksGomez,
    BinnibonSheepway,
    GomezBurgers,
    GomezBoogers,
    GomezLaughs,
    GomezLaughsLong,
    GomezGotYou,
    EricFranky,
    EricGreatToSeeYou,
    EricBeenAWhile,
    EricNoAmmo,
    EricLostGun,
    EricBlowThemUp,
    EricNoFear,
    EricGomez,
    EricBinnibon,
    EricOof,
    EricOoh,
    EricToTheDealer,
    FrankyEric,
    FrankyBinnibon,
    FrankyGomez,
    FrankyNoAmmo,
    FrankyCurses,
    FrankyMoveIt,
    FrankyOldFriend,
    FrankyIsFranky,
    FrankyRuleThisCity,
    FrankyWhatGames,
    FrankyNoGamer,
    FrankyLastTime,
    FrankyToTheDealer,
    FrankyGotYou,
}

impl Says {
    /// In declaration order: files in `audio/voices/friends`.
    pub const FILES: [&'static str; 56] = [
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
        "binnibon_lost_gun",
        "binnibon_no_ammo",
        "binnibon_thanks",
        "binnibon_gun_place",
        "binnibon_dont_hurt_him",
        "binnibon_asks_gomez",
        "binnibon_sheepway",
        "gomez_burgers",
        "gomez_boogers",
        "gomez_laughs",
        "gomez_laughs_long",
        "gomez_got_you",
        "eric_franky",
        "eric_great_to_see_you",
        "eric_been_a_while",
        "eric_no_ammo",
        "eric_lost_gun",
        "eric_blow_them_up",
        "eric_no_fear",
        "eric_gomez",
        "eric_binnibon",
        "eric_oof",
        "eric_ooh",
        "eric_to_the_dealer",
        "franky_eric",
        "franky_binnibon",
        "franky_gomez",
        "franky_no_ammo",
        "franky_curses",
        "franky_move_it",
        "franky_old_friend",
        "franky_is_franky",
        "franky_rule_this_city",
        "franky_what_games",
        "franky_no_gamer",
        "franky_last_time",
        "franky_to_the_dealer",
        "franky_got_you",
    ];
}

impl Friend {
    pub const ALL: [Self; 4] = [Self::Binnibon, Self::Gomez, Self::Eric, Self::Franky];

    /// Who is in the phone of whoever is played. They find themselves at the
    /// end of it, locked: nobody can call themselves.
    pub fn contacts(hero: Hero) -> Vec<Self> {
        let me = Self::of(hero);
        let mut contacts: Vec<_> = Self::ALL.into_iter().filter(|friend| *friend != me).collect();
        contacts.push(me);
        contacts
    }

    /// Whom one plays as this friend.
    pub fn hero(self) -> Hero {
        match self {
            Self::Binnibon => Hero::Binnibon,
            Self::Gomez => Hero::Gomez,
            Self::Eric => Hero::Eric,
            Self::Franky => Hero::Franky,
        }
    }

    fn of(hero: Hero) -> Self {
        match hero {
            Hero::Binnibon => Self::Binnibon,
            Hero::Gomez => Self::Gomez,
            Hero::Eric => Self::Eric,
            Hero::Franky => Self::Franky,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Binnibon => "Dominic Binnibon",
            Self::Gomez => "Jango Gomez",
            Self::Eric => "Eric",
            Self::Franky => "Franky",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Binnibon => "BINNIBON",
            Self::Gomez => "GOMEZ",
            Self::Eric => "ERIC",
            Self::Franky => "FRANKY",
        }
    }

    pub fn photo(self) -> String {
        format!("friend_{}_photo", self.short().to_lowercase())
    }

    /// What they bring along themselves.
    fn first_gun(self) -> WeaponKind {
        match self {
            Self::Binnibon => WeaponKind::Mk23,
            Self::Gomez => WeaponKind::Ak47,
            Self::Eric => WeaponKind::Uzi,
            Self::Franky => WeaponKind::Shotgun,
        }
    }

    /// The name of the player.
    fn calls(self, hero: Hero) -> Says {
        // Binnibon only ever says it when he asks him something.
        self.calls_friend(Self::of(hero)).unwrap_or(match self {
            Self::Binnibon => Says::BinnibonAsksGomez,
            _ => self.comes(),
        })
    }

    /// The name of another friend, if they have recorded it.
    fn calls_friend(self, other: Self) -> Option<Says> {
        match (self, other) {
            (Self::Binnibon, Self::Eric) => Some(Says::BinnibonEric),
            (Self::Binnibon, Self::Franky) => Some(Says::BinnibonFranky),
            (Self::Gomez, Self::Eric) => Some(Says::GomezEric),
            (Self::Gomez, Self::Franky) => Some(Says::GomezFranky),
            (Self::Gomez, Self::Binnibon) => Some(Says::GomezBinnibon),
            (Self::Eric, Self::Franky) => Some(Says::EricFranky),
            (Self::Eric, Self::Binnibon) => Some(Says::EricBinnibon),
            (Self::Eric, Self::Gomez) => Some(Says::EricGomez),
            (Self::Franky, Self::Eric) => Some(Says::FrankyEric),
            (Self::Franky, Self::Binnibon) => Some(Says::FrankyBinnibon),
            (Self::Franky, Self::Gomez) => Some(Says::FrankyGomez),
            _ => None,
        }
    }

    fn comes(self) -> Says {
        match self {
            Self::Binnibon => Says::BinnibonComes,
            Self::Gomez => Says::GomezComes,
            Self::Eric => Says::EricGreatToSeeYou,
            Self::Franky => Says::FrankyRuleThisCity,
        }
    }

    /// On the phone. The cheetahs recorded a greeting only for Eric.
    fn answers(self, hero: Hero) -> Vec<Says> {
        match (self, hero) {
            (Self::Binnibon, Hero::Eric) => vec![Says::BinnibonAnswers],
            (Self::Gomez, Hero::Eric) => vec![Says::GomezAnswers],
            (Self::Eric, _) => vec![self.calls(hero), Says::EricBeenAWhile],
            (Self::Franky, _) => vec![Says::FrankyIsFranky, Says::FrankyOldFriend],
            (friend, _) => vec![friend.calls(hero), friend.comes()],
        }
    }

    /// When a fight begins, with the law or with a gang.
    fn fights(self, hero: Hero, law: bool) -> Says {
        match (self, law) {
            (Self::Binnibon, false) => Says::BinnibonWestGang,
            (Self::Binnibon, true) => match hero {
                Hero::Eric => Says::BinnibonForEric,
                Hero::Franky => Says::BinnibonForFranky,
                _ => Says::BinnibonDontHurtHim,
            },
            (Self::Gomez, true) => Says::GomezFight,
            (Self::Gomez, false) => self.calls(hero),
            (Self::Eric, true) => Says::EricNoFear,
            (Self::Eric, false) => Says::EricBlowThemUp,
            (Self::Franky, true) => Says::FrankyMoveIt,
            (Self::Franky, false) => Says::FrankyCurses,
        }
    }

    fn cries(self, hero: Hero, again: bool) -> Says {
        match (self, again) {
            (Self::Binnibon, false) => Says::BinnibonHelp,
            (Self::Binnibon, true) => Says::BinnibonRevive,
            (Self::Gomez, false) => Says::GomezHelp,
            (Self::Gomez, true) => Says::GomezRevive,
            (Self::Eric, false) => Says::EricOof,
            (Self::Franky, false) => Says::FrankyCurses,
            (Self::Eric | Self::Franky, true) => self.calls(hero),
        }
    }

    /// For a gun, for being helped up, and at the empty gun.
    fn thanks(self, hero: Hero) -> Says {
        match self {
            Self::Binnibon => Says::BinnibonThanks,
            Self::Gomez => Says::GomezLaughs,
            Self::Eric => self.calls(hero),
            Self::Franky => Says::FrankyRuleThisCity,
        }
    }

    fn is_up(self, hero: Hero) -> Says {
        match self {
            Self::Binnibon => Says::BinnibonGreat,
            _ => self.calls(hero),
        }
    }

    fn no_ammo(self) -> Option<Says> {
        match self {
            Self::Binnibon => Some(Says::BinnibonNoAmmo),
            Self::Gomez => None,
            Self::Eric => Some(Says::EricNoAmmo),
            Self::Franky => Some(Says::FrankyNoAmmo),
        }
    }

    fn lost_gun(self) -> Option<Says> {
        match self {
            Self::Binnibon => Some(Says::BinnibonLostGun),
            Self::Eric => Some(Says::EricLostGun),
            _ => None,
        }
    }

    /// As they help somebody up.
    fn got_you(self) -> Option<Says> {
        match self {
            Self::Gomez => Some(Says::GomezGotYou),
            Self::Franky => Some(Says::FrankyGotYou),
            _ => None,
        }
    }

    /// As the player goes down.
    fn is_shocked(self, hero: Hero) -> Says {
        match self {
            Self::Binnibon => Says::BinnibonDontHurtHim,
            _ => self.calls(hero),
        }
    }
}

/// What they say to the dealer of Weapon-Nation: whom he hates most first.
pub fn retort(company: &[Friend]) -> Option<(Friend, Says)> {
    [
        (Friend::Eric, Says::EricToTheDealer),
        (Friend::Franky, Says::FrankyToTheDealer),
        (Friend::Binnibon, Says::BinnibonDontHurtHim),
    ]
    .into_iter()
    .find(|(friend, _)| company.contains(friend))
}

/// Everything these friends can talk about, in a room or anywhere.
fn talks(company: &[Friend], room: Option<usize>) -> Vec<Vec<(Friend, Says)>> {
    use Friend::{Binnibon, Franky, Gomez};
    let games = |end| {
        vec![(Franky, Says::FrankyWhatGames), (Binnibon, Says::BinnibonSheepway), (Franky, end)]
    };
    let boogers = [(Gomez, Says::GomezBoogers), (Gomez, Says::GomezLaughsLong)];
    let asks = (Binnibon, Says::BinnibonAsksGomez);
    let mut talks = match room {
        Some(BURGERS) => vec![vec![(Gomez, Says::GomezBurgers)], boogers.to_vec()],
        Some(ONLINE) => vec![
            games(Says::FrankyNoGamer),
            games(Says::FrankyLastTime),
            vec![(Binnibon, Says::BinnibonSheepway)],
        ],
        Some(_) => Vec::new(),
        None => vec![
            games(Says::FrankyNoGamer),
            games(Says::FrankyLastTime),
            vec![asks, (Gomez, Says::GomezBurgers)],
            vec![asks, boogers[0], boogers[1]],
        ],
    };
    talks.retain(|talk| talk.iter().all(|(who, _)| company.contains(who)));
    // Rather all together than one alone.
    let most = talks.iter().map(Vec::len).max().unwrap_or(0);
    if room == Some(ONLINE) {
        talks.retain(|talk| talk.len() == most);
    }
    talks
}

/// Steps between two shots of theirs, and how many follow each other at once.
pub fn rhythm(gun: WeaponKind) -> (u32, u32) {
    match gun {
        WeaponKind::Uzi => (28, 4),
        WeaponKind::Ak47 => (34, 3),
        WeaponKind::Shotgun => (36, 1),
        WeaponKind::Sniper => (58, 1),
        _ => (17, 1),
    }
}

/// The guns of a friend. The game is saved with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arms {
    /// Theirs instead of the one they came with, for as long as they want.
    own: Option<WeaponKind>,
    /// From the player, and so many shots are left in it.
    given: Option<(WeaponKind, u16)>,
}

impl Arms {
    fn gun(&self, friend: Friend) -> WeaponKind {
        let given = self.given.map(|(kind, _)| kind);
        given.or(self.own).unwrap_or(friend.first_gun())
    }

    fn take(&mut self, kind: WeaponKind, ammo: u16) {
        let had = self.given.filter(|(had, _)| *had == kind).map_or(0, |(_, ammo)| ammo);
        self.given = Some((kind, had.saturating_add(ammo)));
    }

    /// One shot. `true` if it was the last from the gun of the player.
    fn fire(&mut self) -> bool {
        let Some((_, ammo)) = &mut self.given else { return false };
        *ammo = ammo.saturating_sub(1);
        let empty = *ammo == 0;
        if empty {
            self.given = None;
        }
        empty
    }

    pub fn write(arms: &[Self]) -> String {
        let id = |kind: Option<WeaponKind>| kind.map_or(0, WeaponKind::id);
        let one = |arms: &Self| {
            let (given, ammo) = arms.given.unzip();
            format!("{} {} {}", id(arms.own), id(given), ammo.unwrap_or(0))
        };
        arms.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    pub fn read(numbers: &[u16]) -> [Self; 4] {
        std::array::from_fn(|friend| {
            let Some([own, given, ammo]) = numbers.get(friend * 3..friend * 3 + 3) else {
                return Self::default();
            };
            let kind = |id: &u16| {
                WeaponKind::ALL.into_iter().find(|kind| kind.id() == *id as usize && kind.for_friends())
            };
            Self { own: kind(own), given: kind(given).map(|kind| (kind, *ammo)).filter(|_| *ammo > 0) }
        })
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
    status: [Status; 4],
    /// Who has been told to go home.
    dismissed: [bool; 4],
    /// Who still has to say hello.
    greets: [bool; 4],
    /// Who is with the player and on their feet.
    company: Vec<Friend>,
    /// The player has left them in front of the door.
    wait_outside: bool,
    /// Steps since the player went through a door.
    door: u32,
    /// How much the player has used each gun, and which is their favourite.
    habits: [f32; KINDS],
    favourite: Option<WeaponKind>,
    /// Steps until the next talk, and until the next warning.
    chat: u32,
    warning: u32,
    /// The player lay on the ground in the last step.
    mourned: bool,
    /// The room they have said something about.
    room: Option<usize>,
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

    /// Who would come along into a building.
    pub fn company(&self) -> &[Friend] {
        &self.company
    }

    pub fn wait_outside(&mut self) {
        self.wait_outside = true;
    }

    /// Something to answer in so many steps, and nothing else until then.
    pub fn answer_in(&mut self, steps: u32, friend: Friend, line: Says) {
        self.talk.clear();
        self.talk.push_back((line, Some(friend)));
        self.speaking = steps;
    }

    /// The player pulls a trigger. Returns the gun if it is now their favourite
    /// and was not before.
    fn notice_shot(&mut self, kind: WeaponKind) -> Option<WeaponKind> {
        let part = 1.0 / kind.ammo_per_pickup().max(1) as f32;
        for habit in &mut self.habits {
            *habit *= 1.0 - FORGETS * part;
        }
        self.habits[kind.id()] += part;
        let mine = self.habits[kind.id()];
        let last = self.favourite.map_or(0.0, |last| self.habits[last.id()]);
        let new = self.favourite != Some(kind) && mine >= FAVOURITE && mine > last * AHEAD;
        if !new || !kind.for_friends() {
            return None;
        }
        self.favourite = Some(kind);
        self.favourite
    }

    /// They pick up the phone, and are on their way.
    pub fn invite(&mut self, friend: Friend, hero: Hero) {
        if friend.hero() == hero {
            return;
        }
        self.talk.clear();
        self.speaking = 0;
        let answers = friend.answers(hero);
        self.dismissed[friend as usize] = false;
        self.chat = SMALL_TALK.start;
        // Unless the player has heard it on the phone already.
        self.greets[friend as usize] = !answers.contains(&friend.comes());
        self.talk.extend(answers.into_iter().map(|line| (line, None)));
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
    /// Which way they face; it follows the way they walk, a few degrees a step.
    direction: f32,
    velocity: Vec2,
    /// How they would like to move in this step.
    wants: Vec2,
    /// The way around something, and for how many steps they keep to it.
    course: f32,
    detour: u32,
    /// What carries the gun: the upper body, and the right hand; and which gun
    /// is there.
    body: Option<Entity>,
    hand: Option<Entity>,
    shows: Option<WeaponKind>,
    /// Steps they have been helping somebody up.
    helps: u32,
    /// The gun of the player fell out of their hands.
    lost_gun: bool,
    health: f32,
    state: State,
    /// `ragdoll.rs` moves the body.
    limp: bool,
    /// Where one can stand to help them, while they are limp.
    beside: Vec2,
    /// What has just struck them down throws them, in pixels per second.
    thrown: Option<Vec3>,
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
    #[cfg(test)]
    pub fn for_tests(position: Vec2) -> Self {
        Self::new(Friend::Binnibon, position, 0.0)
    }

    #[cfg(test)]
    pub fn fell_for_tests(&mut self, thrown: bool) {
        self.strike(1000.0, Vec3::new(200.0, 0.0, 120.0));
        if !thrown {
            (self.thrown, self.state) = (None, State::Down(BUCKLES));
        }
    }

    #[cfg(test)]
    pub fn helped_for_tests(&mut self) {
        self.help_up();
    }

    #[cfg(test)]
    pub fn lies_for_tests(&mut self, beside: Option<Vec2>) {
        self.limp = beside.is_some();
        self.beside = beside.unwrap_or(self.position);
    }

    /// Where they are helped up: a body can lie on a rock.
    pub fn beside(&self) -> Vec2 {
        if self.limp { self.beside } else { self.position }
    }

    pub fn reached_from(&self, here: Vec2) -> bool {
        self.position.distance(here).min(self.beside().distance(here)) < HELP_REACH
    }

    fn new(friend: Friend, position: Vec2, direction: f32) -> Self {
        Self {
            friend,
            position,
            direction,
            velocity: Vec2::ZERO,
            wants: Vec2::ZERO,
            course: direction,
            detour: 0,
            body: None,
            hand: None,
            shows: None,
            helps: 0,
            lost_gun: false,
            health: HEALTH,
            state: State::Well,
            limp: false,
            beside: position,
            thrown: None,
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
        !self.rides && !self.limp && !matches!(self.state, State::Down(_))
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
            (self.velocity, self.wants) = (Vec2::ZERO, Vec2::ZERO);
            self.helps = 0;
            (self.aims, self.burst) = (None, 0);
        }
    }

    /// Hurt by something that throws whoever it strikes down.
    fn strike(&mut self, damage: f32, way: Vec3) {
        let stood = self.stands();
        self.hurt(damage);
        if stood && !self.stands() {
            self.thrown = Some(way);
        }
    }

    /// In one of the rooms, not in town.
    fn indoors(&self) -> bool {
        self.position.x > INDOORS
    }

    /// Not walking there, but there.
    fn turn_up(&mut self, at: Vec2, direction: f32) {
        (self.position, self.direction, self.course) = (at, direction, direction);
        (self.velocity, self.wants) = (Vec2::ZERO, Vec2::ZERO);
        (self.stuck, self.best, self.detour) = (0, f32::MAX, 0);
        self.waypoint = Waypoint::default();
        self.walks = true;
        self.limp = false;
    }

    fn face(&mut self, direction: f32, most: f32) {
        self.direction += turn_between(self.direction, direction).clamp(-most, most);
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

/// The gun in their hand while they do not.
#[derive(Component)]
pub(crate) struct Carried(Entity);

/// Carries head and ears, which sit a little lower on an aiming body.
#[derive(Component)]
pub(crate) struct CatHead(pub Entity);

#[derive(Component)]
pub(crate) struct Tail(Entity);

fn spawn(commands: &mut Commands, library: &mut Library, friend: Friend, at: Vec2, direction: f32) -> Entity {
    let hero = friend.hero();
    let clothes = hero.outfit(library);
    let place = figure_at(at, 0.0, direction);
    let root = commands
        .spawn((
            Limp::default(),
            Companion::new(friend, at, direction),
            Pose { waist_change: 0.5, max_change: 5.0, ..default() },
            Visibility::default(),
            Stepped::new(place),
            place,
        ))
        .id();
    let sockets = spawn_figure(commands, root, &clothes);
    spawn_shadow(commands, library, root);
    let (body, hand) = (Some(sockets.body), sockets.hand);
    commands
        .entity(root)
        .entry::<Companion>()
        .and_modify(move |mut one| (one.body, one.hand) = (body, hand));
    hero.put_on_shoes(commands, library, &sockets);
    let Some((tail, fur)) = hero.tail(library) else { return root };
    let still = Transform::default();
    let head = commands
        .spawn((CatHead(root), Stepped::new(still), still, Visibility::default(), ChildOf(sockets.body)))
        .id();
    for (mesh, material) in hero.head(library) {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default(), ChildOf(head)));
    }
    let at = tail_at(0.0, 0.0);
    commands.spawn((
        Tail(root),
        Mesh3d(tail),
        MeshMaterial3d(fur),
        Stepped::new(at),
        at,
        ChildOf(sockets.body),
    ));
    root
}

/// The upper body that aims with this gun, and its texture.
fn aiming_shapes(library: &mut Library, friend: Friend, gun: WeaponKind) -> Vec<(Handle<Mesh>, Handle<Paint>)> {
    let held = library.part(gun.aimed_model(), [SCALE; 3], [0.1, 0.0, 0.0]);
    let mut shapes = vec![(held, library.solid(gun.texture()))];
    shapes.extend(friend.hero().aiming(library, gun));
    shapes
}

/// Put another gun into their hands.
fn arm(
    commands: &mut Commands,
    library: &mut Library,
    me: Entity,
    one: &mut Companion,
    gun: WeaponKind,
    old: impl Iterator<Item = Entity>,
) {
    for old in old {
        commands.entity(old).despawn();
    }
    one.shows = Some(gun);
    let (Some(body), Some(hand)) = (one.body, one.hand) else { return };
    for (mesh, material) in aiming_shapes(library, one.friend, gun) {
        commands.spawn((
            Aiming(me),
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(body),
        ));
    }
    commands.spawn((
        Carried(me),
        Mesh3d(library.part(gun.model(), [SCALE, SCALE, 5.6], [-0.04, gun.grip(), 0.05])),
        MeshMaterial3d(library.solid(gun.texture())),
        Transform::default(),
        Visibility::Hidden,
        ChildOf(hand),
    ));
}

/// The tail swings to the sides, and rises behind who runs.
pub fn tail_at(swing: f32, lift: f32) -> Transform {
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
        .filter(|(one, _)| matches!(one.state, State::Down(_)) && one.reached_from(here))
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
    companions.talk.clear();
    let line = thanks_for_help(&mut one, progress.hero);
    companions.say(line, one.friend);
}

fn thanks_for_help(one: &mut Companion, hero: Hero) -> Says {
    let lost = std::mem::take(&mut one.lost_gun);
    one.friend.lost_gun().filter(|_| lost).unwrap_or(one.friend.is_up(hero))
}

/// Hand the gun one holds to the friend one looks at.
pub fn give_gun(
    mut presses: ResMut<Presses>,
    mut companions: ResMut<Companions>,
    (mut notices, mut progress, mut weapons): (
        ResMut<Notices>,
        ResMut<Progress>,
        ResMut<WeaponState>,
    ),
    audio: Res<GameAudio>,
    (crime, driving, player, camera, place): (
        Res<Crime>,
        Res<DrivingState>,
        Res<PlayerState>,
        Res<CameraRig>,
        Res<Place>,
    ),
    mut friends: Query<&mut Companion>,
) {
    // The guns of Gang Mayhem are only borrowed.
    let own = !crime.truce();
    let free = own && driving.active.is_none() && crime.alive() && !player.down() && !place.indoors();
    let Some((kind, ammo)) = weapons.loaded().filter(|(kind, ammo)| {
        free && *ammo > 0 && *kind != WeaponKind::Grappler && !weapons.aiming()
    }) else {
        return;
    };
    let here = player.position();
    let beside = |one: &Companion| turn_between(camera.yaw, vector_direction(one.position - here)).abs();
    let near = friends
        .iter_mut()
        .filter(|one| one.state == State::Well && !one.rides && one.aims.is_none())
        .filter(|one| one.position.distance(here) < GIVES && beside(one) < GIVES_AT)
        .min_by(|one, other| beside(one).total_cmp(&beside(other)));
    let Some(mut one) = near else { return };
    let friend = one.friend;
    if !kind.for_friends() {
        notices.offer = format!("{} ONLY TAKES GUNS THAT SHOOT BULLETS", friend.short());
        return;
    }
    notices.offer = format!("{{pay}}  GIVE {} YOUR {}", friend.short(), kind.label());
    if !std::mem::take(&mut presses.pay) {
        return;
    }
    let ammo = weapons.hand_over(kind, ammo);
    progress.arms[friend as usize].take(kind, ammo);
    let to_player = vector_direction(here - one.position);
    one.face(to_player, 180.0);
    audio.play(Sfx::WeaponPickup);
    notices.answer(format!("{} HAS YOUR {} NOW, WITH {ammo} SHOTS", friend.short(), kind.label()));
    companions.talk.clear();
    companions.say(friend.thanks(progress.hero), friend);
}

/// Free ground around the player from where there is a way to them.
#[allow(clippy::too_many_arguments)]
pub fn turns_up(
    world: &CollisionWorld,
    ways: &Ways,
    cars: &[&Vehicle],
    (here, [near, far]): (Vec2, [f32; 2]),
    yaw: f32,
    seen: bool,
    rng: &mut impl Rng,
) -> Option<Vec2> {
    (0..16)
        .map(|_| (rng.gen_range(0.0..360.0f32), rng.gen_range(near..far)))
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

/// Right behind the player, or wherever around them is room.
pub fn at_their_side(world: &CollisionWorld, here: Vec2, facing: f32, people: &[(Entity, Vec2)]) -> Option<Vec2> {
    [30.0, 46.0, 64.0, 22.0]
        .into_iter()
        .flat_map(|near| (0..16).map(move |turn| (near, turn)))
        .map(|(near, turn)| {
            // To the left and the right in turn, from the back to the front.
            let aside = (turn + 1) / 2 * if turn % 2 == 0 { 1 } else { -1 };
            here + direction_vector(facing + 180.0 + aside as f32 * 22.5) * near
        })
        .find(|at| {
            !solid_at(world, at.x, at.y, WIDTH + 1.0)
                && world.sees(here, *at)
                && people.iter().all(|(_, other)| other.distance(*at) > BODIES)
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

/// Choose a way for this step; whoever is in the way is walked around, and on
/// one side only. Not the other friends, who are not in `around`: with all of
/// them on the same way they would do nothing but that. `step` keeps them apart.
fn walk(one: &mut Companion, goal: Vec2, speed: f32, around: &Around, ways: Option<&Ways>) {
    let here = one.position;
    let way = ways.and_then(|ways| one.waypoint.follow(ways, around.world, here, goal));
    let to = way.unwrap_or(goal);
    if one.detour > 0 {
        one.detour -= 1;
        one.course = around.heading(here, here + direction_vector(one.course) * 20.0, speed, false);
    } else {
        one.course = around.heading(here, to, speed, way.is_some());
        if turn_between(one.course, vector_direction(to - here)).abs() > 30.0 {
            one.detour = DETOUR;
        }
    }
    one.wants = direction_vector(one.course) * speed;
}

fn step(one: &mut Companion, around: &Around, pals: &[(Entity, Vec2)], player: Option<Vec2>) {
    let world = around.world;
    let here = one.position;
    if blocked_at(world, here.x, here.y, WIDTH) {
        if let Some(out) = around.out_of_wall(here) {
            one.position += (out - here).clamp_length_max(4.0);
        }
        one.velocity = Vec2::ZERO;
        return;
    }
    let free = |at: Vec2| {
        !blocked_at(world, at.x, at.y, WIDTH)
            && !around.cars.iter().any(|car| {
                car.motion.speed() <= 2.0 && car.covers(at, WIDTH) && !car.covers(here, WIDTH)
            })
    };
    // They make room for the player and for each other, without turning.
    let mut aside = around.apart(here) + Around { people: pals, ..*around }.apart(here);
    if let Some(player) = player.filter(|at| at.distance(here) < BODIES + 4.0) {
        let far = player.distance(here);
        aside += (here - player).normalize_or(Vec2::X) * (BODIES + 4.0 - far).min(2.5);
    }
    if aside != Vec2::ZERO && free(here + aside) {
        one.position += aside;
    }
    let from = one.position;
    let fits = |velocity: Vec2| {
        let next = from + velocity;
        let meets = player.is_some_and(|at| at.distance(next) < BODIES && at.distance(next) < at.distance(from));
        free(next) && !around.somebody(from, next) && !meets
    };
    // Nobody is at full speed, or turns round, from one step to the next.
    let eased = one.velocity + (one.wants - one.velocity).clamp_length_max(PUSH_OFF);
    let eased = if one.wants == Vec2::ZERO && eased.length() < 0.6 { Vec2::ZERO } else { eased };
    one.velocity = [eased, one.wants].into_iter().find(|velocity| fits(*velocity)).unwrap_or(Vec2::ZERO);
    one.position += one.velocity;
    if one.aims.is_none() && one.velocity.length() > 0.8 {
        one.face(vector_direction(one.velocity), TURN);
    }
}

/// Down on one knee, beside somebody who lies there.
fn kneel(pose: &mut Pose) {
    pose.goal = [0.0; 9];
    pose.goal[RIGHT_THIGH] = 85.0;
    pose.goal[RIGHT_SHIN] = -85.0;
    pose.goal[LEFT_THIGH] = 0.0;
    pose.goal[LEFT_SHIN] = -90.0;
    pose.goal[LEAN] = -25.0;
    pose.max_change = 12.0;
    pose.waist_change = 2.0;
}

/// The systems' view of all friends.
type Friends<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Companion, &'static mut Stepped, &'static mut Pose, &'static mut Visibility),
>;

/// Who lies on the ground, and who goes to help them.
struct Rescue {
    helper: Entity,
    /// `None` is the player.
    whom: Option<Entity>,
    at: Vec2,
}

/// The nearest friend on their feet helps the player, or else another friend
/// once nobody is after anybody.
fn plan_rescue(friends: &Friends, player: Option<Vec2>, here: Vec2, indoors: bool, quiet: bool) -> Option<Rescue> {
    let well = |at: Vec2| {
        friends
            .iter()
            .filter(|(_, one, ..)| one.state == State::Well && !one.limp && (one.rides || one.indoors() == indoors))
            .min_by(|a, b| a.1.position.distance(at).total_cmp(&b.1.position.distance(at)))
            .map(|(entity, one, ..)| (entity, one.position))
    };
    if let Some(at) = player {
        return well(at).map(|(helper, _)| Rescue { helper, whom: None, at });
    }
    if !quiet {
        return None;
    }
    let fallen = friends.iter().filter(|(_, one, ..)| {
        matches!(one.state, State::Down(steps) if steps > 50)
            && one.indoors() == indoors
            && one.position.distance(here) < HELPS_FRIENDS
    });
    fallen
        .filter_map(|(whom, one, ..)| {
            let at = one.beside();
            let (helper, from) = well(at)?;
            Some((from.distance(at), Rescue { helper, whom: Some(whom), at }))
        })
        .filter(|(far, _)| *far < HELPS_FRIENDS)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, rescue)| rescue)
}

/// Everything the friends do in a step.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn accompany(
    mut commands: Commands,
    mut library: Library,
    mut companions: ResMut<Companions>,
    (collision, audio, place, camera, bowling): (
        Res<CollisionWorld>,
        Res<GameAudio>,
        Res<Place>,
        Res<CameraRig>,
        Res<Bowling>,
    ),
    (player, driving, began): (Res<PlayerState>, Res<DrivingState>, Res<Began>),
    (mut crime, mut progress, mut weapons, mut notices): (
        ResMut<Crime>,
        ResMut<Progress>,
        ResMut<WeaponState>,
        ResMut<Notices>,
    ),
    mut shots: MessageWriter<Shot>,
    mut effects: MessageReader<Effect>,
    vehicles: Query<(Entity, &Vehicle)>,
    (peds, backup): (Query<(Entity, &Ped)>, Res<Backup>),
    actors: Query<(Entity, &Actor)>,
    in_hands: Query<(Entity, Option<&Aiming>, Option<&Carried>), Or<(With<Aiming>, With<Carried>)>>,
    mut friends: Friends,
) {
    let companions = &mut *companions;
    let mut rng = rand::thread_rng();
    let hero = progress.hero;
    let shot = if weapons.fired.is_some() { weapons.fired.take() } else { None };
    if companions.game != began.count {
        // Another game: nobody has been called yet.
        for (entity, ..) in &friends {
            commands.entity(entity).despawn();
        }
        *companions = Companions { game: began.count, ..default() };
        crime.has_help = false;
        effects.clear();
        return;
    }
    if let Some(kind) = shot.filter(|_| !crime.truce()).and_then(|kind| companions.notice_shot(kind)) {
        adopt(kind, companions, &mut progress, &mut notices);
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
    // On the lanes the player is somewhere else altogether.
    if companions.status.iter().all(gone) || bowling.on_the_lane() {
        companions.company.clear();
        crime.has_help = false;
        return;
    }

    let here = player.position();
    let indoors = here.x > INDOORS;
    if !place.indoors() {
        companions.wait_outside = false;
    }
    let cars: Vec<&Vehicle> = vehicles.iter().map(|(_, vehicle)| vehicle).collect();
    let car = driving.active.and_then(|active| vehicles.get(active).ok()).map(|(_, vehicle)| vehicle);
    let fallen = crime.is_down();
    let there = crime.alive() || fallen;
    let on_foot = car.is_none() && there && !player.swimming() && (player.z < 20.0 || player.on_deck());
    companions.ways.renew(here, &collision, &cars, &[], PACE);
    // On foot, or in something that stands still.
    let calm = on_foot && !player.down() || car.is_some_and(|car| car.motion.speed() < 1.0 && !car.airborne());

    // One of them may have a part in the mission right now.
    let on_stage = |friend: Friend| actors.iter().any(|(_, actor)| actor.role == Role::Friend(friend.hero()));
    for friend in Friend::ALL {
        let Status::Comes(steps) = companions.status(friend) else { continue };
        if on_stage(friend) {
            continue;
        }
        let steps = steps - 1;
        companions.status[friend as usize] = Status::Comes(steps);
        if steps > 0 || !calm || indoors {
            continue;
        }
        let seen = steps < -(IN_A_HURRY as i32);
        let at = turns_up(&collision, &companions.ways, &cars, (here, NEAR), camera.yaw, seen, &mut rng);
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
    people.extend(actors.iter().filter(|(_, actor)| actor.unharmed()).map(|(who, actor)| (who, actor.position)));
    let standing = friends.iter().filter(|(_, one, ..)| one.stands());
    let mut pals: Vec<(Entity, Vec2)> = standing.map(|(entity, one, ..)| (entity, one.position)).collect();
    let everybody = |people: &[(Entity, Vec2)], pals: &[(Entity, Vec2)]| [people, pals].concat();
    let foes: Vec<(Entity, &Ped)> = peds
        .iter()
        .filter(|(_, ped)| there && ped.indoors() == indoors && ped.attacks(crime.wanted))
        .collect();
    // And those the player shoots at, for some of them.
    let mut all_foes = foes.clone();
    if there && backup.on() {
        let chosen = |(who, ped): &(Entity, &Ped)| {
            ped.indoors() == indoors && !ped.attacks(crime.wanted) && backup.wants(*who, ped)
        };
        all_foes.extend(peds.iter().filter(chosen));
    }
    companions.war_cry = companions.war_cry.saturating_sub(1);
    companions.worry = companions.worry.saturating_sub(1);
    companions.warning = companions.warning.saturating_sub(1);
    // Through the door one after another.
    let through = friends.iter().filter(|(_, one, ..)| !one.rides && one.indoors() != indoors).count();
    companions.door = if through > 0 { companions.door + 1 } else { 0 };
    let next_through = companions.door >= THROUGH_THE_DOOR && (companions.door - THROUGH_THE_DOOR) % NEXT_ONE == 0;
    let mut next_through = next_through && !(indoors && companions.wait_outside);

    let rescue = plan_rescue(&friends, fallen.then(|| player.beside()), here, indoors, foes.is_empty() && companions.quiet > 45);
    let mut helped = None;
    let mut fights = false;
    let mut fell = None;
    let mut number = 0;

    for (entity, mut one, mut stepped, mut pose, mut visibility) in &mut friends {
        let one = &mut *one;
        let friend = one.friend;
        if on_stage(friend) {
            commands.entity(entity).despawn();
            companions.status[friend as usize] = Status::Comes(COMES_BACK as i32);
            continue;
        }
        let gun = progress.arms[friend as usize].gun(friend);
        if one.shows != Some(gun) {
            let old = in_hands.iter().filter(|(_, aiming, carried)| {
                aiming.is_some_and(|of| of.0 == entity) || carried.is_some_and(|of| of.0 == entity)
            });
            arm(&mut commands, &mut library, entity, one, gun, old.map(|old| old.0));
        }
        let around = Around { world: &collision, cars: &cars, people: &people, me: entity };
        one.unhurt = one.unhurt.saturating_add(1);

        if !one.rides && one.indoors() != indoors {
            // On the other side of a door.
            (one.velocity, one.wants) = (Vec2::ZERO, Vec2::ZERO);
            (one.aims, one.burst, one.boarding) = (None, 0, 0);
            if std::mem::take(&mut companions.dismissed[friend as usize]) || matches!(one.state, State::Leaves(_)) {
                commands.entity(entity).despawn();
                companions.status[friend as usize] = Status::Home;
            } else if one.state == State::Well && next_through && on_foot {
                if let Some(at) = at_their_side(&collision, here, player.dir, &everybody(&people, &pals)) {
                    one.turn_up(at, player.dir);
                    stepped.jump(figure_at(at, 0.0, player.dir));
                    pals.push((entity, at));
                    next_through = false;
                }
            }
            continue;
        }

        for (at, power) in &blasts {
            let distance = at.distance(one.position);
            if distance < 110.0 {
                let away = (one.position - *at).normalize_or(Vec2::X) * 150.0;
                one.strike(90.0 * power * (1.0 - distance / 130.0), away.extend(130.0));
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
                    let way = car.motion.velocity * STEPS_PER_SECOND;
                    let climb = (car.motion.speed() * 12.0).clamp(75.0, 200.0);
                    one.strike(car.motion.speed() * 3.0, way.extend(climb));
                    audio.play_at(Sfx::PedestrianRunOver, one.position.distance(here));
                }
            }
        }
        if std::mem::take(&mut companions.dismissed[friend as usize]) {
            one.state = State::Leaves(0);
            one.aims = None;
        }
        let distance = one.position.distance(here);
        one.wants = Vec2::ZERO;
        let mut kneels = false;
        match one.state {
            State::Down(steps) => {
                one.state = State::Down(steps + 1);
                if steps == 0 {
                    fell = Some(friend);
                    companions.talk.clear();
                    companions.say(friend.cries(hero, false), friend);
                    if let Some((kind, _)) = progress.arms[friend as usize].given.take() {
                        // It lies there for whoever wants it.
                        one.lost_gun = true;
                        let to = one.position + direction_vector(one.direction + 90.0) * 14.0;
                        spawn_pickup(&mut commands, &mut library, kind, to);
                    }
                } else if steps % 240 == 120 && there {
                    companions.say(friend.cries(hero, true), friend);
                }
                if !one.limp {
                    fall_dead(&mut pose, steps);
                }
                if steps > WAITS || distance > LOST {
                    commands.entity(entity).despawn();
                    companions.status[friend as usize] = Status::Rests(RESTS);
                    notices.message(format!("{} WAS TAKEN TO THE HOSPITAL", friend.short()));
                }
                continue;
            }
            // Still getting up.
            _ if one.limp => continue,
            State::Leaves(steps) => {
                let behind = one.position + (one.position - here).normalize_or(Vec2::X) * 200.0;
                let was_riding = std::mem::take(&mut one.rides);
                if was_riding || steps > LEAVES || distance > 600.0 {
                    commands.entity(entity).despawn();
                    companions.status[friend as usize] = Status::Home;
                    continue;
                }
                one.state = State::Leaves(steps + 1);
                walk(one, behind, STROLL * 1.6, &around, None);
                step(one, &around, &pals, on_foot.then_some(here));
            }
            State::Well => {
                if distance < 110.0 && std::mem::take(&mut companions.greets[friend as usize]) {
                    companions.say(friend.comes(), friend);
                }
                if one.unhurt == 1 && one.friend == Friend::Eric && companions.talk.is_empty() {
                    let cry = if rng.gen_bool(0.5) { Says::EricOof } else { Says::EricOoh };
                    companions.say(cry, friend);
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
                } else if one.rides && on_foot && (fallen || !player.down()) {
                    let left = cars
                        .iter()
                        .copied()
                        .min_by(|a, b| a.position.distance(here).total_cmp(&b.position.distance(here)))
                        .filter(|car| car.position.distance(here) < 90.0);
                    let at = gets_out(left, &collision, here, &everybody(&people, &pals));
                    one.turn_up(at, player.dir);
                    (one.rides, one.boarding, one.walks) = (false, 0, false);
                    stepped.jump(figure_at(one.position, 0.0, one.direction));
                } else if car.is_none() {
                    one.boarding = 0;
                }
                if one.rides {
                    one.position = here;
                }
                let rescue = rescue.as_ref().filter(|rescue| rescue.helper == entity);
                if let Some(rescue) = rescue {
                    // Nothing else counts now.
                    (one.aims, one.burst) = (None, 0);
                    kneels = one.rides || one.position.distance(rescue.at) < HELPS;
                    if kneels {
                        one.helps += 1;
                        if one.helps == 6 {
                            companions.talk.clear();
                            companions.speaking = 0;
                            companions.talk.extend(friend.got_you().map(|line| (line, Some(friend))));
                        }
                        if one.helps >= HELP_STEPS {
                            one.helps = 0;
                            helped = Some((friend, rescue.whom));
                        }
                        one.face(vector_direction(rescue.at - one.position), TURN);
                    } else {
                        one.helps = 0;
                        let ways = rescue.whom.is_none().then_some(&companions.ways);
                        walk(one, rescue.at, SPRINTS[1].1, &around, ways);
                    }
                } else {
                    one.helps = 0;
                    fights |= fight(one, entity, gun, if Backup::joins(number) { &all_foes } else { &foes }, crime.wanted, &collision, &cars, car, &mut shots, &mut rng, || {
                        if progress.arms[friend as usize].fire() {
                            notices.answer(format!("{} IS OUT OF AMMO", friend.short()));
                            if let Some(line) = friend.no_ammo() {
                                companions.talk.clear();
                                companions.talk.push_back((line, Some(friend)));
                            }
                        }
                    });
                }
                if !one.rides {
                    let close = CLOSE[number.min(CLOSE.len() - 1)];
                    if rescue.is_none() {
                        follow(one, &around, here, player.vel.length(), close, &companions.ways);
                    }
                    step(one, &around, &pals, on_foot.then_some(here));
                    let goal = rescue.map_or(here, |rescue| rescue.at);
                    let far = one.position.distance(goal);
                    if far < one.best - 8.0 || far < close + SET_OFF || kneels {
                        (one.best, one.stuck) = (far, 0);
                    } else {
                        one.stuck += 1;
                    }
                    let helps_player = rescue.is_some_and(|rescue| rescue.whom.is_none());
                    let patience = if helps_player { STUCK / 2 } else { STUCK };
                    let behind = far > TOO_FAR || one.stuck > patience && one.aims.is_none();
                    if behind && (calm || helps_player && on_foot) {
                        // Behind a fence, or left behind: there they are again.
                        let seen = one.stuck > STUCK_FOR_LONG;
                        let ways = &companions.ways;
                        let at = turns_up(&collision, ways, &cars, (here, NEARER), camera.yaw, seen, &mut rng)
                            .filter(|_| !indoors)
                            .or_else(|| {
                                let waits = one.stuck <= patience + IN_A_HURRY && !helps_player && !indoors;
                                if waits { None } else { at_their_side(&collision, here, camera.yaw, &everybody(&people, &pals)) }
                            });
                        if let Some(at) = at {
                            let facing = vector_direction(here - at);
                            one.turn_up(at, facing);
                            stepped.jump(figure_at(at, 0.0, facing));
                        }
                    }
                }
                number += 1;
            }
        }
        if let Some(entry) = pals.iter_mut().find(|(who, _)| *who == entity) {
            entry.1 = one.position;
        }
        visibility.set_if_neq(if one.rides { Visibility::Hidden } else { Visibility::Inherited });
        let speed = one.velocity.length();
        if kneels {
            kneel(&mut pose);
        } else {
            // Quickly up again, but calm otherwise.
            (pose.max_change, pose.waist_change) = if one.unhurt < 30 { (12.0, 1.0) } else { (7.0, 0.8) };
            if speed > 3.0 {
                pose.stride(&PLAYER_RUN, speed / 17.0, -speed.min(8.0));
            } else if speed > 0.3 {
                pose.stride(&PLAYER_WALK, speed / 10.0, -speed);
            } else {
                pose.stand();
            }
        }
        pose.step();
        let roll = -pose.rot[LEAN] * 1.25;
        pose.forearm_roll = if speed > 0.3 && roll <= 24.0 { roll } else { 0.0 };
        stepped.set(figure_at(one.position, 0.0, one.direction));
    }

    // Somebody is on their feet again.
    match helped {
        Some((friend, None)) => {
            crime.get_up();
            audio.play(Sfx::Pickup);
            notices.answer(format!("{} HELPED YOU UP", friend.short()));
        }
        Some((helper, Some(whom))) => {
            if let Ok((_, mut one, _, mut pose, _)) = friends.get_mut(whom) {
                one.help_up();
                pose.max_change = 12.0;
                let line = thanks_for_help(&mut one, hero);
                companions.say(line, one.friend);
                audio.play_at(Sfx::Pickup, one.position.distance(here));
                notices.answer(format!("{} HELPED {} UP", helper.short(), one.friend.short()));
            }
        }
        None => {}
    }

    // Whom the player can rely on.
    let well: Vec<(Friend, f32)> = friends
        .iter()
        .filter(|(_, one, ..)| one.state == State::Well && (one.rides || one.indoors() == indoors))
        .map(|(_, one, ..)| (one.friend, one.position.distance(here)))
        .collect();
    companions.company = Friend::ALL
        .into_iter()
        .filter(|friend| {
            // They are told apart from who has just been sent away.
            well.iter().any(|(who, _)| who == friend) && companions.status(*friend) == Status::Here
        })
        .collect();
    let wet = player.swimming() || collision.in_sea(here);
    crime.has_help = !wet && well.iter().any(|(_, far)| *far < RELIES);
    if crime.is_down() {
        if !crime.has_help {
            crime.give_up();
        }
        let left = crime.steps_left().div_ceil(STEPS_PER_SECOND as u32);
        notices.status = format!("YOU ARE DOWN   {left}");
        let helper = rescue.and_then(|rescue| friends.get(rescue.helper).ok());
        if let Some((_, one, ..)) = helper {
            let does = if one.helps > 0 { "IS HELPING YOU UP" } else { "IS COMING TO HELP YOU" };
            notices.offer = format!("{} {does}", one.friend.short());
        }
    }

    // The words that go with it.
    let company = companions.company.clone();
    let mourns = crime.is_down();
    if mourns && !companions.mourned {
        if let Some(friend) = company.first() {
            companions.talk.clear();
            companions.speaking = 0;
            companions.say(friend.is_shocked(hero), *friend);
        }
    }
    companions.mourned = mourns;
    if let Some(fell) = fell {
        let calls = company.iter().find_map(|friend| Some((*friend, friend.calls_friend(fell)?)));
        if let Some((friend, line)) = calls {
            companions.say(line, friend);
        }
    }
    if fights {
        (companions.fighting, companions.quiet) = (companions.fighting + 1, 0);
        if companions.war_cry == 0 && !company.is_empty() && !foes.is_empty() {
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
    if company.is_empty() || !crime.alive() {
        return;
    }
    // Binnibon would not go to a gun shop with the police behind them.
    let at_the_shop = notices.offer == GUN_SHOP_SIGN && !indoors && crime.wanted > 0;
    if at_the_shop && companions.warning == 0 && company.contains(&Friend::Binnibon) {
        companions.say(Says::BinnibonGunPlace, Friend::Binnibon);
        companions.warning = WARNS_AGAIN;
    }
    small_talk(companions, &company, place.inside(), crime.wanted, &mut rng);
}

/// About where they are, or about anything when nothing goes on.
fn small_talk(companions: &mut Companions, company: &[Friend], room: Option<usize>, wanted: u8, rng: &mut impl Rng) {
    let calm = companions.quiet > 90 && wanted == 0 && companions.talk.is_empty() && companions.speaking == 0;
    companions.chat = companions.chat.saturating_sub(1);
    if companions.room != room {
        companions.room = room;
        // The people of the house say hello first.
        companions.chat = if room.is_some() { 130 } else { companions.chat.max(SMALL_TALK.start / 2) };
    }
    if companions.chat > 0 || !calm {
        return;
    }
    companions.chat = rng.gen_range(SMALL_TALK);
    let talks = talks(company, room);
    if !talks.is_empty() {
        let talk = &talks[rng.gen_range(0..talks.len())];
        companions.talk.extend(talk.iter().map(|(who, line)| (*line, Some(*who))));
    }
}

/// The friends get themselves the gun that the player likes best.
fn adopt(kind: WeaponKind, companions: &Companions, progress: &mut Progress, notices: &mut Notices) {
    let mut names = Vec::new();
    for friend in companions.company() {
        let arms = &mut progress.arms[*friend as usize];
        if arms.gun(*friend) != kind && arms.given.is_none() {
            names.push(friend.short());
        }
        arms.own = Some(kind);
    }
    if !names.is_empty() {
        let verb = if names.len() == 1 { "USES" } else { "USE" };
        notices.answer(format!("{} {verb} YOUR FAVOURITE NOW: {}", names.join(" AND "), kind.label()));
    }
}

/// Squares of the map that are looked at in a step, for the way to the player.
const PACE: usize = 700;

fn speak(
    companions: &mut Companions,
    audio: &GameAudio,
    player: &PlayerState,
    friends: &Friends,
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
fn follow(one: &mut Companion, around: &Around, here: Vec2, pace: f32, close: f32, ways: &Ways) {
    let distance = one.position.distance(here);
    let foe = one.aims.and_then(|foe| around.people.iter().find(|(who, _)| *who == foe)).map(|foe| foe.1);
    if let Some(foe) = foe.filter(|_| distance < LEASH) {
        let far = one.position.distance(foe);
        if far > RANGE {
            walk(one, foe, STROLL * 1.5, around, None);
        }
        one.face(vector_direction(foe - one.position), AIM_TURN);
        return;
    }
    // To the door of the car.
    let close = if one.boarding > 0 { 0.0 } else { close };
    one.walks = distance > if one.walks { close } else { close + SET_OFF };
    if one.walks {
        let sprint = SPRINTS.into_iter().find(|(far, _)| distance > *far).map(|(_, speed)| speed);
        let speed = match sprint {
            Some(speed) => speed,
            None if distance > HURRY || one.boarding > 0 => RUN,
            None => (pace + 0.4).clamp(STROLL, RUN),
        };
        walk(one, here, speed, around, Some(ways));
    } else if distance > 1.0 && one.velocity.length() < 0.8 {
        one.face(vector_direction(here - one.position), 6.0);
    }
}

/// Look for whoever is after the player, or shot at by them, aim and fire. True while there is
/// somebody.
#[allow(clippy::too_many_arguments)]
fn fight(
    one: &mut Companion,
    me: Entity,
    gun: WeaponKind,
    foes: &[(Entity, &Ped)],
    wanted: u8,
    world: &CollisionWorld,
    cars: &[&Vehicle],
    car: Option<&Vehicle>,
    shots: &mut MessageWriter<Shot>,
    rng: &mut impl Rng,
    mut fired: impl FnMut(),
) -> bool {
    let here = one.position;
    // Not another one in every step: it must be a good deal closer.
    let far = |foe: &(Entity, &Ped)| {
        let keeps = if one.aims == Some(foe.0) { 0.6 } else { 1.0 };
        foe.1.position.distance(here) * keeps * if foe.1.attacks(wanted) { 1.0 } else { LESS_URGENT }
    };
    let foe = foes
        .iter()
        .filter(|(_, ped)| ped.position.distance(here) < SIGHT && world.sees(here, ped.position))
        .min_by(|a, b| far(a).total_cmp(&far(b)));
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
    if ped.lies_low() && shielded(cars, here, ped.position) {
        // They wait until the head comes up again.
        one.burst = 0;
        return true;
    }
    let (pause, burst) = rhythm(gun);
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
    let shot = Shot::by_friend(me, gun, here + way * ahead, target);
    shots.write(if one.rides { shot } else { shot.leaning_on(here, target, cars) });
    fired();
    true
}

/// Shows the body that aims, or the one that walks, and moves the tail.
#[allow(clippy::type_complexity)]
pub fn dress_friends(
    mut beat: Local<f32>,
    friends: Query<(Entity, &Companion)>,
    mut parts: Query<(&BodyPart, &mut Visibility), (Without<Aiming>, Without<Carried>)>,
    mut aiming: Query<(&Aiming, &mut Visibility), Without<Carried>>,
    mut carried: Query<(&Carried, &mut Visibility)>,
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
    for (gun, mut visibility) in &mut carried {
        if let Ok((_, one)) = friends.get(gun.0) {
            let helps = one.helps > 0 || matches!(one.state, State::Down(_));
            visibility.set_if_neq(show(!aims(one) && !helps));
        }
    }
    for (head, mut stepped) in &mut heads {
        if let Ok((_, one)) = friends.get(head.0) {
            let lower = aims(one) && one.shows.is_some_and(|gun| !gun.two_handed());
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

/// With ragdolls: friends without any health go limp. Runs after `accompany`.
pub fn go_limp(settings: Res<Settings>, mut friends: Query<(&mut Companion, &mut Limp, &Stepped)>) {
    for (mut one, mut limp, stepped) in &mut friends {
        let thrown = one.thrown.take();
        if !one.limp && !limp.stands() {
            limp.cancel();
        }
        let down = matches!(one.state, State::Down(_));
        limp.may_rise = !down;
        let State::Down(steps) = one.state else { continue };
        if one.limp || !settings.ragdolls || thrown.is_none() && steps < BUCKLES {
            continue;
        }
        one.limp = true;
        let velocity = thrown.map_or(Vec3::ZERO, |way| gm_to_bevy(way.to_array()));
        let throw = Throw { velocity, trips: thrown.is_some(), ..default() };
        limp.fall(throw, stepped.target().translation.xz(), one.direction);
    }
}

/// They are where their bodies lie, until they stand again.
pub fn follow_bodies(mut friends: Query<(&mut Companion, &Limp, &Stepped)>) {
    for (mut one, limp, stepped) in friends.iter_mut().filter(|(one, ..)| one.limp) {
        one.position = stepped.target().translation.xz();
        one.beside = limp.beside;
        (one.direction, one.course) = (limp.direction, limp.direction);
        one.limp = !limp.stands();
    }
}

/// So that nothing has to be loaded when somebody turns up.
pub fn setup_companions(mut library: Library) {
    for friend in Friend::ALL {
        let hero = friend.hero();
        hero.outfit(&mut library);
        hero.head(&mut library);
        hero.tail(&mut library);
        for gun in WeaponKind::ALL.into_iter().filter(|gun| gun.for_friends()) {
            aiming_shapes(&mut library, friend, gun);
        }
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
            let own = friend.hero().cheetah().into_iter();
            let own = own.flat_map(|me| ["face", "fur", "body", "legs"].map(|of| format!("{me}_{of}")));
            for name in own.chain([friend.photo()]) {
                assert!(root.join(format!("textures/{name}.png")).exists(), "{name}");
            }
        }
        assert_eq!(Says::FrankyGotYou as usize + 1, Says::FILES.len());
    }

    #[test]
    fn everybody_speaks_with_their_own_voice_and_every_word_is_used() {
        let mut used = Vec::new();
        for friend in Friend::ALL {
            let mut lines = vec![friend.comes()];
            for hero in Hero::ALL.into_iter().filter(|hero| *hero != friend.hero()) {
                lines.extend([friend.cries(hero, false), friend.cries(hero, true)]);
                lines.extend(friend.answers(hero));
                lines.extend([friend.calls(hero), friend.fights(hero, true), friend.fights(hero, false)]);
            }
            let own = friend.short().to_lowercase();
            for line in &lines {
                assert!(Says::FILES[*line as usize].starts_with(&own), "{line:?}");
            }
            used.extend(lines);
        }
        // Those about guns, about each other, to the dealer, and in small talk.
        let mut check = |friend: Friend, line: Says| {
            let own = friend.short().to_lowercase();
            assert!(Says::FILES[line as usize].starts_with(&own), "{friend:?} {line:?}");
            used.push(line);
        };
        let all = Friend::ALL;
        for friend in all {
            for hero in Hero::ALL.into_iter().filter(|hero| *hero != friend.hero()) {
                check(friend, friend.thanks(hero));
                check(friend, friend.is_up(hero));
                check(friend, friend.is_shocked(hero));
            }
            for line in [friend.no_ammo(), friend.lost_gun(), friend.got_you()].into_iter().flatten() {
                check(friend, line);
            }
            for line in all.into_iter().filter_map(|other| friend.calls_friend(other)) {
                check(friend, line);
            }
            if let Some((who, line)) = retort(&[friend]) {
                check(who, line);
            }
        }
        for room in [None, Some(BURGERS), Some(ONLINE)] {
            for company in [&all[..], &all[..1], &all[1..2], &all[..2]] {
                for (who, line) in talks(company, room).into_iter().flatten() {
                    assert!(company.contains(&who));
                    check(who, line);
                }
            }
        }
        // As a fight is won, at the door of Weapon-Nation, and when it hurts.
        used.extend([Says::BinnibonGreat, Says::BinnibonGunPlace, Says::EricOof, Says::EricOoh]);
        for number in 0..Says::FILES.len() {
            assert!(used.iter().any(|line| *line as usize == number), "{}", Says::FILES[number]);
        }
        // Nobody calls Franky Eric, or anybody else by a wrong name.
        for hero in Hero::ALL {
            for friend in Friend::contacts(hero).into_iter().filter(|friend| friend.hero() != hero) {
                let to_them = friend.answers(hero).into_iter().chain([
                    friend.calls(hero),
                    friend.thanks(hero),
                    friend.is_up(hero),
                    friend.is_shocked(hero),
                    friend.cries(hero, true),
                    friend.fights(hero, true),
                    friend.fights(hero, false),
                ]);
                for line in to_them {
                    let file = Says::FILES[line as usize];
                    for other in Hero::ALL.into_iter().filter(|other| ![hero, friend.hero()].contains(other)) {
                        let name = other.name().to_lowercase();
                        assert!(!file.ends_with(&format!("_{name}")), "{friend:?} to {hero:?}: {file}");
                    }
                    let for_eric = matches!(line, Says::BinnibonAnswers | Says::GomezAnswers);
                    assert!(!for_eric || hero == Hero::Eric, "{file}");
                }
                assert!(Says::FILES[friend.calls(hero) as usize].ends_with(&hero.name().to_lowercase()));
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
            one.wants = Vec2::ZERO;
            follow(&mut one, &around, goal, 0.0, CLOSE[0], &ways);
            step(&mut one, &around, &[], Some(goal));
            assert!(!world.blocked(one.position.x, one.position.y), "in a wall at {}", one.position);
            assert!(one.position.distance(goal) >= BODIES - 2.0);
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
            // They need some steps to stop.
            assert!(closest > CLOSE[0] - RUN * 2.5, "{from} came as close as {closest}");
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
            let Some(at) = turns_up(&world, &ways, &[], (goal, NEAR), 90.0, false, &mut rng) else { continue };
            found += 1;
            assert!((NEAR[0] - 1.0..NEAR[1] + 1.0).contains(&at.distance(goal)));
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

    /// Three of them run behind a player who runs in a circle, stops, and turns
    /// round. Nobody spins, and all are there at the end.
    #[test]
    fn they_do_not_spin() {
        let world = crate::world::town_collision();
        // Where nothing stands in anybody's way.
        let open = |middle: Vec2| {
            (-20..=20).all(|x| (-20..=20).all(|y| {
                let at = middle + Vec2::new(x as f32, y as f32) * 22.0;
                !blocked_at(&world, at.x, at.y, 12.0) && !world.in_sea(at)
            }))
        };
        let middle = (0..60)
            .flat_map(|x| (0..60).map(move |y| Vec2::new(1000.0 + x as f32 * 100.0, 4000.0 + y as f32 * 100.0)))
            .find(|middle| open(*middle))
            .expect("open ground");
        let ids = [1, 2, 3].map(|id| Entity::from_raw_u32(id).unwrap());
        let mut all: Vec<Companion> = [Friend::Binnibon, Friend::Gomez, Friend::Eric]
            .into_iter()
            .enumerate()
            .map(|(n, who)| Companion::new(who, middle + Vec2::new(90.0 + n as f32 * 14.0, 0.0), 0.0))
            .collect();
        let mut ways = Ways::default();
        let mut player = middle;
        let (mut turned, mut swerved) = ([0.0f32; 3], [0.0f32; 3]);
        for time in 0..600 {
            let runs = (60..300).contains(&time);
            // First at a walk, all close together, then fast.
            let pace = if time < 200 { 3.0 } else { 6.0 } * f32::from(runs);
            player += direction_vector(time as f32 * 2.0) * pace;
            ways.renew(player, &world, &[], &[], PACE);
            for n in 0..3 {
                let people: Vec<_> = (0..3).map(|n| (ids[n], all[n].position)).collect();
                let around = Around { world: &world, cars: &[], people: &[], me: ids[n] };
                let one = &mut all[n];
                let (before, from) = (one.direction, one.position);
                one.wants = Vec2::ZERO;
                follow(one, &around, player, pace, CLOSE[n], &ways);
                step(one, &around, &people, Some(player));
                let turn = turn_between(before, one.direction).abs();
                assert!(turn <= TURN + 0.1, "turned by {turn} in one step");
                assert!(one.position.distance(from) < SPRINTS[0].1 + 5.0);
                if (90..300).contains(&time) {
                    swerved[n] += turn;
                }
                if time >= 450 {
                    turned[n] += turn;
                }
            }
        }
        for n in 0..3 {
            let far = all[n].position.distance(player);
            assert!(far < CLOSE[n] + SET_OFF + 5.0, "{n} is {far} away");
            // The player turned by 420 degrees.
            assert!(swerved[n] < 640.0, "{n} turned by {} on the way", swerved[n]);
            assert!(turned[n] < 90.0, "{n} turned by {} while all stood still", turned[n]);
        }
        assert!(all[0].position.distance(all[1].position) > BODIES - 1.0);
    }

    #[test]
    fn a_given_gun_is_used_until_it_is_empty() {
        let mut arms = Arms::default();
        assert_eq!(arms.gun(Friend::Gomez), WeaponKind::Ak47);
        assert!(!arms.fire(), "their own never is");
        arms.take(WeaponKind::Shotgun, 2);
        arms.take(WeaponKind::Shotgun, 1);
        assert_eq!(arms.gun(Friend::Gomez), WeaponKind::Shotgun);
        assert_eq!([(); 3].map(|()| arms.fire()), [false, false, true]);
        assert_eq!(arms.gun(Friend::Gomez), WeaponKind::Ak47);
        // The favourite of the player stays.
        arms.own = Some(WeaponKind::Uzi);
        arms.take(WeaponKind::Sniper, 7);
        let mut all = [Arms::default(); 4];
        all[2] = arms;
        let words = Arms::write(&all);
        let numbers: Vec<u16> = words.split(' ').map(|word| word.parse().unwrap()).collect();
        assert_eq!(Arms::read(&numbers), all);
        assert_eq!(Arms::read(&[]), [Arms::default(); 4]);
        assert_eq!(Arms::read(&[99, 5, 3])[0].own, None);
    }

    #[test]
    fn all_guns_for_friends_can_be_used_by_them() {
        for gun in WeaponKind::ALL {
            let explodes = [WeaponKind::Rpg, WeaponKind::Grenade, WeaponKind::Molotov, WeaponKind::Flamethrower];
            assert!(!(gun.for_friends() && explodes.contains(&gun)));
            if gun.for_friends() {
                assert!(rhythm(gun).0 > rhythm(gun).1 * 3);
            }
        }
        for friend in Friend::ALL {
            assert!(friend.first_gun().for_friends());
        }
    }

    #[test]
    fn the_gun_the_player_uses_a_lot_becomes_the_favourite() {
        let shoot = |companions: &mut Companions, kind: WeaponKind, pickups: f32| {
            let shots = (kind.ammo_per_pickup() as f32 * pickups) as u32;
            (0..shots).filter_map(|_| companions.notice_shot(kind)).collect::<Vec<_>>()
        };
        let mut companions = Companions::default();
        assert_eq!(shoot(&mut companions, WeaponKind::Pistol, 1.0), []);
        assert_eq!(shoot(&mut companions, WeaponKind::Pistol, 2.0), [WeaponKind::Pistol]);
        assert_eq!(shoot(&mut companions, WeaponKind::Pistol, 4.0), [], "only once");
        assert_eq!(shoot(&mut companions, WeaponKind::Uzi, 0.5), []);
        assert_eq!(shoot(&mut companions, WeaponKind::Uzi, 6.0), [WeaponKind::Uzi]);
        assert_eq!(shoot(&mut companions, WeaponKind::Rpg, 9.0), [], "not for friends");
    }

    #[test]
    fn everybody_has_the_other_hero_in_the_phone() {
        use Friend::{Binnibon, Eric, Franky, Gomez};
        assert_eq!(Friend::contacts(Hero::Eric), [Binnibon, Gomez, Franky, Eric]);
        assert_eq!(Friend::contacts(Hero::Franky), [Binnibon, Gomez, Eric, Franky]);
        for hero in Hero::ALL {
            let mut companions = Companions::default();
            companions.invite(Friend::of(hero), hero);
            assert_eq!(companions.status(Friend::of(hero)), Status::Home, "{hero:?} calls themselves");
        }
    }

    #[test]
    fn those_from_miami_can_call_everybody_but_themselves() {
        use Friend::{Binnibon, Eric, Franky, Gomez};
        assert_eq!(Friend::contacts(Hero::Binnibon), [Gomez, Eric, Franky, Binnibon]);
        assert_eq!(Friend::contacts(Hero::Gomez), [Binnibon, Eric, Franky, Gomez]);
        let mut companions = Companions::default();
        for friend in Friend::contacts(Hero::Gomez) {
            companions.invite(friend, Hero::Gomez);
            let comes = companions.status(friend) == Status::Comes(COMES as i32);
            assert_eq!(comes, friend != Gomez, "{friend:?}");
        }
    }

    /// In every room there is a place beside the player for all of them.
    #[test]
    fn they_can_come_in_after_the_player() {
        let mut world = crate::world::town_collision();
        for room in 0..crate::interiors::TORINA_ROOMS {
            let Some(plan) = crate::interiors::read_plan(room) else { continue };
            world.add_room(plan);
            let here = crate::interiors::entrance(room);
            let mut people = Vec::new();
            for id in 1..4 {
                let at = at_their_side(&world, here, 270.0, &people);
                let at = at.unwrap_or_else(|| panic!("no room in {room} for {id}"));
                assert!(at.distance(here) < 70.0 && world.sees(here, at));
                people.push((Entity::from_raw_u32(id).unwrap(), at));
            }
        }
    }
}
