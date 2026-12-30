//! The player's health and money, and how badly the police want them.

use bevy::prelude::*;
use rand::Rng;

use crate::achievements::Achievement;
use crate::audio::{GameAudio, Sfx};
use crate::library::Library;
use crate::paint::Paint;
use crate::steps::Presses;
use crate::vehicles::{Bodywork, DrivingState, Vehicle};
use crate::world::room_objects;

pub const FULL_HEALTH: f32 = 100.0;
/// With this many stars the whole town is at war with the player, until they
/// are dead or have hidden in the dark, see `escape.rs`.
pub const MAYHEM: u8 = 6;
/// `global.copnerves` needed for each star, and what it must fall below to
/// lose that star again.
const STARS: [(f32, f32); MAYHEM as usize] = [
    (50.0, 1.0),
    (100.0, 60.0),
    (170.0, 100.0),
    (250.0, 160.0),
    (360.0, 220.0),
    // Not in the original. These stars do not go; see `Crime::rampage`.
    (470.0, 470.0),
];
const MOST_NERVES: f32 = 500.0;
const START_MONEY: u32 = 300;
const CALMING: f32 = 0.002;
const PAINT_PRICE: u32 = 1000;
/// Whoever has friends lies on the ground for so long until they are dead, and
/// gets up again with so much health. Nothing hurts them right after that.
pub const DOWN_STEPS: u32 = 360;
const HELPED_UP: f32 = 45.0;
const GRACE_STEPS: u32 = 75;

#[derive(Resource)]
pub struct Crime {
    pub health: f32,
    /// Body armour from the gun shop; it wears off before health does.
    pub armor: f32,
    pub money: u32,
    pub wanted: u8,
    nerves: f32,
    /// Strength of the red flash after being hurt, 0 to 1.
    pub pain: f32,
    /// The trainer's god mode: nothing hurts.
    pub god: bool,
    /// The police stay out of it, whatever the player does: Gang Mayhem.
    truce: bool,
    /// A friend is near who can help the player up; `companions.rs` sees to it.
    pub has_help: bool,
    /// Steps the player still lies on the ground before they are dead.
    down: u32,
    /// Steps after that in which nothing hurts.
    grace: u32,
}

impl Default for Crime {
    fn default() -> Self {
        Self {
            health: FULL_HEALTH,
            armor: 0.0,
            money: START_MONEY,
            wanted: 0,
            nerves: 0.0,
            pain: 0.0,
            god: false,
            truce: false,
            has_help: false,
            down: 0,
            grace: 0,
        }
    }
}

impl Crime {
    pub fn alive(&self) -> bool {
        self.health > 0.0
    }

    /// On the ground without any health, but not dead yet: a friend can still
    /// help. Everything else in the game takes them for dead.
    pub fn is_down(&self) -> bool {
        !self.alive() && self.down > 0
    }

    pub fn steps_left(&self) -> u32 {
        self.down
    }

    /// There is nobody left who could come.
    pub fn give_up(&mut self) {
        self.down = 0;
    }

    pub fn get_up(&mut self) {
        if self.is_down() {
            (self.down, self.grace) = (0, GRACE_STEPS);
            (self.health, self.pain) = (HELPED_UP, 0.0);
        }
    }

    /// While it lasts nobody is wanted, and no cop minds what happens.
    pub fn set_truce(&mut self, truce: bool) {
        self.truce = truce;
        if truce {
            self.forget();
        }
    }

    pub fn truce(&self) -> bool {
        self.truce
    }

    /// Six stars: the law and the West Gang never let go, and nothing but the
    /// player's death or a dark night (`escape.rs`) ends it.
    pub fn rampage(&self) -> bool {
        self.wanted >= MAYHEM && self.alive()
    }

    pub fn hurt(&mut self, damage: f32) {
        if self.alive() && !self.god && self.grace == 0 {
            let caught = damage.min(self.armor);
            self.armor -= caught;
            self.health = (self.health - (damage - caught)).max(0.0);
            self.pain = 1.0;
            if !self.alive() && self.has_help {
                self.down = DOWN_STEPS;
            }
        }
    }

    /// How upset the police are.
    pub fn nerves(&self) -> f32 {
        self.nerves
    }

    pub fn upset(&mut self, nerves: f32) {
        if self.truce {
            return;
        }
        self.nerves = (self.nerves + nerves).min(MOST_NERVES);
    }

    /// Become wanted at once if the player was not yet.
    fn provoke(&mut self, nerves: f32) {
        if self.wanted == 0 && !self.truce {
            self.wanted = 1;
            self.nerves = self.nerves.max(nerves);
        }
    }

    pub fn shots_near_police(&mut self) {
        self.provoke(60.0);
    }

    /// They saw the player's fists at work, or felt them.
    pub fn brawl_near_police(&mut self) {
        self.provoke(60.0);
    }

    pub fn police_run_over(&mut self) {
        self.provoke(80.0);
        self.upset(20.0);
    }

    pub fn police_shot(&mut self) {
        self.provoke(90.0);
    }

    pub fn police_killed(&mut self) {
        if self.wanted > 1 || self.truce {
            self.upset(20.0);
        } else {
            self.wanted = 2;
            self.nerves = self.nerves.max(120.0);
        }
    }

    pub fn police_blown_up(&mut self) {
        self.provoke(90.0);
        self.upset(20.0);
    }

    /// The trainer sets the stars, with the police as upset as the middle of
    /// that many, so that they stay.
    pub fn set_wanted(&mut self, stars: u8) {
        if self.truce {
            return;
        }
        let stars = (stars as usize).min(STARS.len());
        self.wanted = stars as u8;
        self.nerves = match stars {
            0 => 0.0,
            _ if stars == STARS.len() => (STARS[stars - 1].1 + MOST_NERVES) / 2.0,
            _ => (STARS[stars - 1].1 + STARS[stars].0) / 2.0,
        };
    }

    /// Death costs everything but the money. The player has no health until
    /// the story of their death is told, see `wasted.rs`.
    pub fn bury(&mut self) {
        *self = Self {
            health: 0.0,
            money: self.money,
            god: self.god,
            ..default()
        };
    }

    /// One star less, with the police calmed down to the middle of the stars
    /// that are left, so that they neither come back nor go at once.
    /// `false` if the player was not wanted, or far too much for that.
    pub fn lose_star(&mut self) -> bool {
        if self.wanted == 0 || self.wanted >= MAYHEM {
            return false;
        }
        self.wanted -= 1;
        let stars = self.wanted as usize;
        self.nerves = match stars {
            0 => 0.0,
            _ => (STARS[stars - 1].1 + STARS[stars].0) / 2.0,
        };
        true
    }

    /// One star more, for what somebody saw the player do. Such things alone
    /// make no more than `most` stars, and never the sixth.
    /// `false` if there are as many already.
    pub fn add_star(&mut self, most: u8) -> bool {
        if self.wanted >= most.min(MAYHEM - 1) || !self.alive() || self.truce {
            return false;
        }
        self.set_wanted(self.wanted + 1);
        true
    }

    /// A clean record, for whom the police would still forgive.
    pub fn pardon(&mut self) {
        if self.wanted < MAYHEM {
            self.forget();
        }
    }

    pub fn forget(&mut self) {
        self.wanted = 0;
        self.nerves = 0.0;
    }

    fn step(&mut self) {
        self.nerves = (self.nerves - CALMING).max(0.0);
        self.pain = (self.pain - 0.03).max(0.0);
        self.grace = self.grace.saturating_sub(1);
        self.down = if self.alive() { 0 } else { self.down.saturating_sub(1) };
        let stars = self.wanted as usize;
        if stars < STARS.len() && self.nerves > STARS[stars].0 {
            self.wanted += 1;
        } else if (1..STARS.len()).contains(&stars) && self.nerves < STARS[stars - 1].1 {
            self.wanted -= 1;
        }
    }
}

pub fn keep_score(mut crime: ResMut<Crime>) {
    crime.step();
    // Whatever got past `hurt` in god mode is undone.
    if crime.god && crime.alive() {
        crime.health = FULL_HEALTH;
    }
}

/// Set while the player's car stands in a paint shop.
#[derive(Resource, Default)]
pub struct PaintShop {
    pub offer: Option<String>,
}

/// A new colour also means a repaired car and a clean record.
#[allow(clippy::too_many_arguments)]
pub fn visit_paint_shop(
    mut presses: ResMut<Presses>,
    mut crime: ResMut<Crime>,
    mut shop: ResMut<PaintShop>,
    driving: Res<DrivingState>,
    audio: Res<GameAudio>,
    mut achieved: MessageWriter<Achievement>,
    mut library: Library,
    mut vehicles: Query<&mut Vehicle>,
    mut bodywork: Query<(&Bodywork, &mut MeshMaterial3d<Paint>)>,
) {
    let pays = std::mem::take(&mut presses.pay);
    shop.offer = None;
    let Some(active) = driving.active else { return };
    let Ok(mut vehicle) = vehicles.get_mut(active) else {
        return;
    };
    let inside = room_objects(include_str!("../assets/room399.tsv"))
        .filter(|object| object.0 == "build_Paintjobs")
        .any(|(_, x, y)| vehicle.position.distance(Vec2::new(x, y)) < 45.0);
    if !inside || driving.speed > 1.0 {
        return;
    }
    if crime.money < PAINT_PRICE {
        shop.offer = Some(format!("PAINT JOB ${PAINT_PRICE}: NOT ENOUGH MONEY"));
        return;
    }
    if !pays {
        shop.offer = Some(format!("{{pay}}  NEW PAINT AND REPAIR, ${PAINT_PRICE}"));
        return;
    }
    crime.money -= PAINT_PRICE;
    if crime.wanted > 2 {
        achieved.write(Achievement::ThreeForMyKind);
    }
    crime.pardon();
    vehicle.health = FULL_HEALTH;
    audio.play(Sfx::Money);
    let paint = rand::thread_rng().gen_range(0..vehicle.spec.paints());
    vehicle.paint = paint;
    let material = library.solid(&vehicle.spec.paint(paint));
    for (part, mut current) in &mut bodywork {
        if part.0 == active {
            current.0 = material.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn god_mode_takes_no_harm() {
        let mut crime = Crime { god: true, ..default() };
        crime.hurt(500.0);
        assert!(crime.alive() && crime.health == FULL_HEALTH);
        crime.health = 3.0;
        keep_score_once(&mut crime);
        assert_eq!(crime.health, FULL_HEALTH, "whatever got past is undone");
        crime.god = false;
        crime.hurt(500.0);
        assert!(!crime.alive());
    }

    fn keep_score_once(crime: &mut Crime) {
        let mut app = bevy::app::App::new();
        app.insert_resource(std::mem::take(crime)).add_systems(bevy::app::Update, keep_score);
        app.update();
        *crime = app.world_mut().remove_resource::<Crime>().unwrap();
    }

    #[test]
    fn wanted_levels_can_be_set() {
        let mut crime = Crime::default();
        for stars in [3, 5, 1, 6, 0, 4, 9] {
            crime.set_wanted(stars);
            let wanted = stars.min(6);
            assert_eq!(crime.wanted, wanted);
            // And it stays so.
            for _ in 0..30 {
                crime.step();
            }
            assert_eq!(crime.wanted, wanted, "{stars}");
        }
    }

    #[test]
    fn small_crimes_add_a_star_at_a_time_and_never_the_sixth() {
        let mut crime = Crime::default();
        for stars in 1..=3 {
            assert!(crime.add_star(3));
            crime.step();
            assert_eq!(crime.wanted, stars);
        }
        assert!(!crime.add_star(3));
        assert!(crime.add_star(9) && crime.add_star(9) && !crime.add_star(9));
        assert_eq!(crime.wanted, MAYHEM - 1);
        crime.set_wanted(MAYHEM);
        assert!(!crime.add_star(9) && crime.rampage());
    }

    /// The star of Torina City takes one star away, and it stays away.
    #[test]
    fn a_star_that_is_taken_away_stays_away() {
        for wanted in 1..=5u8 {
            let mut crime = Crime::default();
            crime.set_wanted(5);
            while crime.wanted > wanted {
                crime.lose_star();
            }
            assert_eq!(crime.wanted, wanted);
            assert!(crime.lose_star());
            for _ in 0..30 {
                crime.step();
            }
            assert_eq!(crime.wanted, wanted - 1);
        }
        assert!(!Crime::default().lose_star());
    }

    #[test]
    fn stars_follow_the_originals_thresholds() {
        let mut crime = Crime::default();
        for _ in 0..5 {
            crime.upset(10.0);
            crime.step();
        }
        assert_eq!(crime.wanted, 0, "five people are not enough");
        crime.upset(10.0);
        crime.step();
        assert_eq!(crime.wanted, 1);
        crime.upset(400.0);
        for _ in 0..10 {
            crime.step();
        }
        assert_eq!((crime.wanted, crime.nerves > 459.0), (5, true));
        crime.nerves = 30.0;
        for _ in 0..10 {
            crime.step();
        }
        assert_eq!(crime.wanted, 1, "the last star goes only when all is calm");
        crime.nerves = 0.5;
        crime.step();
        assert_eq!(crime.wanted, 0);
    }

    #[test]
    fn six_stars_do_not_wear_off() {
        let mut crime = Crime::default();
        crime.set_wanted(5);
        let mut victims = 0;
        while crime.wanted < MAYHEM {
            crime.upset(10.0);
            crime.step();
            victims += 1;
            assert!(victims < 20);
        }
        assert!(crime.rampage());
        crime.nerves = 0.0;
        for _ in 0..1000 {
            crime.step();
        }
        assert!(!crime.lose_star(), "stars from the street are no help");
        crime.pardon();
        assert_eq!(crime.wanted, MAYHEM);
        crime.hurt(500.0);
        assert!(!crime.rampage());
        crime.bury();
        crime.step();
        assert_eq!(crime.wanted, 0);
        crime.set_wanted(5);
        crime.pardon();
        assert_eq!(crime.wanted, 0);
    }

    #[test]
    fn killing_police_is_worse_than_hitting_them() {
        let mut crime = Crime::default();
        crime.police_shot();
        assert_eq!(crime.wanted, 1);
        crime.police_killed();
        crime.step();
        assert_eq!(crime.wanted, 2);
        let mut crime = Crime::default();
        crime.police_run_over();
        crime.step();
        assert_eq!((crime.wanted, crime.nerves > 99.0), (1, true));
    }

    #[test]
    fn armour_wears_off_first() {
        let mut crime = Crime {
            armor: 30.0,
            ..default()
        };
        crime.hurt(20.0);
        assert_eq!((crime.armor, crime.health), (10.0, 100.0));
        crime.hurt(25.0);
        assert_eq!((crime.armor, crime.health), (0.0, 85.0));
    }

    #[test]
    fn whoever_has_a_friend_is_not_dead_at_once() {
        let mut crime = Crime { has_help: true, ..default() };
        crime.set_wanted(3);
        crime.hurt(500.0);
        assert!(!crime.alive() && crime.is_down());
        crime.hurt(500.0);
        for _ in 0..DOWN_STEPS - 1 {
            crime.step();
        }
        assert!(crime.is_down());
        crime.get_up();
        assert!(crime.alive() && !crime.is_down() && crime.wanted > 0);
        assert_eq!(crime.health, HELPED_UP);
        crime.hurt(500.0);
        assert!(crime.alive(), "not again at once");
        for _ in 0..GRACE_STEPS {
            crime.step();
        }
        crime.hurt(500.0);
        for _ in 0..DOWN_STEPS {
            assert!(crime.is_down());
            crime.step();
        }
        assert!(!crime.alive() && !crime.is_down(), "nobody came");
        crime.get_up();
        assert!(!crime.alive());
        // Alone it is over at once.
        let mut crime = Crime::default();
        crime.hurt(500.0);
        assert!(!crime.is_down());
    }

    /// Everything a cop could mind, for as long as Gang Mayhem goes on.
    #[test]
    fn the_police_keep_out_of_a_truce() {
        let mut crime = Crime::default();
        crime.set_wanted(2);
        crime.set_truce(true);
        for _ in 0..200 {
            crime.shots_near_police();
            crime.brawl_near_police();
            crime.police_shot();
            crime.police_killed();
            crime.police_run_over();
            crime.police_blown_up();
            crime.upset(50.0);
            crime.set_wanted(4);
            assert!(!crime.add_star(5));
            assert_eq!(crime.wanted, 0);
            crime.step();
            assert_eq!(crime.wanted, 0);
        }
        crime.set_truce(false);
        crime.step();
        assert_eq!(crime.wanted, 0, "nothing comes back later");
        crime.police_shot();
        assert_eq!(crime.wanted, 1);
    }

    #[test]
    fn only_the_money_survives_death() {
        let mut crime = Crime {
            armor: 10.0,
            money: 77,
            ..default()
        };
        crime.police_killed();
        crime.hurt(500.0);
        crime.bury();
        assert_eq!((crime.money, crime.wanted, crime.alive()), (77, 0, false));
        assert_eq!((crime.armor, crime.nerves), (0.0, 0.0));
    }

    #[test]
    fn health_never_drops_below_zero() {
        let mut crime = Crime::default();
        crime.hurt(250.0);
        assert!(!crime.alive() && crime.health == 0.0);
    }
}
