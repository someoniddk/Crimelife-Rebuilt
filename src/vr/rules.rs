//! How things in the hands behave, without anything of the engine, so that
//! tests can try all of it. Metres, seconds and radians; y is up.
//!
//! The rules and most of the numbers come from the Chasms VR Framework,
//! Copyright (c) 2026 chasmlol, MIT licence: see `LICENSE-CHASMS` beside this
//! file. They are written anew for this game.

use bevy::prelude::*;
use std::collections::VecDeque;

/// A button that moves: down from the first number on, up from the second.
pub const GRIP: [f32; 2] = [0.6, 0.4];
pub const TRIGGER: [f32; 2] = [0.6, 0.3];

/// Whether something that moves counts as pressed.
pub fn pressed(was: bool, value: f32, [down, up]: [f32; 2]) -> bool {
    if was { value > up } else { value >= down }
}

/// Turning at once by a part of a circle, once for each push of the stick.
#[derive(Default, Debug)]
pub struct SnapTurn {
    pushed: bool,
}

impl SnapTurn {
    /// Degrees to the left for a stick at `x`.
    pub fn turn(&mut self, x: f32, degrees: f32) -> f32 {
        let was = self.pushed;
        self.pushed = pressed(was, x.abs(), [0.7, 0.4]);
        if self.pushed && !was { -degrees * x.signum() } else { 0.0 }
    }
}

/// The 1€ filter (Casiez, Roussel, Vogel 2012): steady when slow, quick when
/// fast.
#[derive(Clone, Copy, Debug)]
pub struct OneEuro {
    slowest: f32,
    beta: f32,
    last: Option<(Vec3, Vec3)>,
}

impl OneEuro {
    pub fn new(slowest: f32, beta: f32) -> Self {
        Self { slowest, beta, last: None }
    }

    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn filter(&mut self, value: Vec3, seconds: f32) -> Vec3 {
        let Some((before, speed)) = self.last.filter(|_| seconds > 0.0) else {
            let known = self.last.map_or(value, |last| last.0);
            self.last.get_or_insert((value, Vec3::ZERO));
            return known;
        };
        let share = |cutoff: f32| {
            let time = 1.0 / (std::f32::consts::TAU * cutoff);
            1.0 / (1.0 + time / seconds)
        };
        let speed = speed.lerp((value - before) / seconds, share(1.0));
        let value = before.lerp(value, share(self.slowest + self.beta * speed.length()));
        self.last = Some((value, speed));
        value
    }
}

/// Walking about in the real room: the body follows once the head is this far
/// away from it, until it is this near.
pub const FOLLOW: [f32; 2] = [0.20, 0.05];

/// How far the body goes after the head now.
pub fn follow(following: &mut bool, away: Vec2, most: f32) -> Vec2 {
    *following = pressed(*following, away.length(), FOLLOW);
    if *following { away.clamp_length_max(most) } else { Vec2::ZERO }
}

/// How high the eyes of somebody who stands may be.
const UPRIGHT: [f32; 2] = [0.9, 2.3];
/// Whose eyes are lower than this is sitting.
const SEATED: f32 = 1.25;

/// How much higher than it is the head is shown, for eyes at `eyes` to look at
/// the town from `wanted`. Somebody tall or small keeps their own height.
pub fn lift(eyes: f32, wanted: f32) -> f32 {
    let eyes = eyes.clamp(UPRIGHT[0], UPRIGHT[1]);
    if eyes < SEATED { wanted - eyes } else { 0.0 }
}

/// The player ducks behind a car for real: down from this share of the usual
/// height on.
pub fn ducks(was: bool, eyes: f32, upright: f32) -> bool {
    let share = eyes / upright.max(0.1);
    if was { share < 0.82 } else { share < 0.74 }
}

/// What hangs on the body, and where: ahead, to the side of the gun hand and
/// up from the chest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holster {
    /// A pistol.
    Hip,
    /// A long gun.
    Shoulder,
    /// Grenades and petrol bombs.
    Chest,
}

impl Holster {
    pub const ALL: [Self; 3] = [Self::Hip, Self::Shoulder, Self::Chest];

    pub fn place(self) -> Vec3 {
        match self {
            Self::Hip => Vec3::new(0.02, 0.24, -0.42),
            Self::Shoulder => Vec3::new(-0.14, 0.18, 0.24),
            Self::Chest => Vec3::new(0.14, -0.14, 0.02),
        }
    }

    pub fn reach(self) -> f32 {
        match self {
            Self::Hip => 0.17,
            // Nobody sees their own back.
            Self::Shoulder => 0.24,
            Self::Chest => 0.16,
        }
    }
}

/// The magazines, on the belt on the other side.
pub const POUCH: Vec3 = Vec3::new(0.10, -0.20, -0.42);
pub const POUCH_REACH: f32 = 0.18;
/// From the eyes down to the chest.
pub const CHEST: f32 = 0.35;
/// A hand faster than this only passes by.
const PASSES: f32 = 1.2;

/// Where a place on the body is. `yaw` turns about y, and at 0 one looks along
/// -z; `side` is -1 for whoever shoots with the left hand.
pub fn on_body(chest: Vec3, yaw: f32, place: Vec3, side: f32) -> Vec3 {
    chest + Quat::from_rotation_y(yaw) * Vec3::new(place.y * side, place.z, -place.x)
}

/// The holster that a hand is at.
pub fn holster_at(chest: Vec3, yaw: f32, side: f32, hand: Vec3, speed: f32) -> Option<Holster> {
    if speed > PASSES {
        return None;
    }
    Holster::ALL
        .into_iter()
        .map(|holster| (holster, on_body(chest, yaw, holster.place(), side).distance(hand)))
        .filter(|(holster, away)| *away < holster.reach())
        .min_by(|one, other| one.1.total_cmp(&other.1))
        .map(|(holster, _)| holster)
}

/// The other hand holds the gun as well from this near on, and lets go of it
/// when it is this far away.
pub const FOREGRIP: [f32; 2] = [0.14, 0.30];
/// Two hands nearer than this give no direction.
const APART: f32 = 0.06;

/// Which way a gun points that is held with both hands; `aim` is how the first
/// hand holds it, and the second one holds it at `fore`, both from the grip on.
pub fn two_handed(aim: Quat, grip: Vec3, other: Vec3, fore: Vec3) -> Quat {
    let line = other - grip;
    if line.length() < APART || fore.length() < APART {
        return aim;
    }
    // The first hand still says how the gun is rolled.
    (Quat::from_rotation_arc((aim * fore).normalize(), line.normalize()) * aim).normalize()
}

/// How long the slide has to be pulled.
pub const RACK: f32 = 0.05;
pub const SEAT_REACH: f32 = 0.09;
pub const SLIDE_REACH: f32 = 0.11;

/// What is in the guns. The game knows only how many bullets there are in all,
/// so this is a window on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Magazine {
    pub loaded: u16,
    /// A magazine is in the gun.
    pub inside: bool,
    /// The slide has to be pulled before the next shot.
    pub open: bool,
}

/// What somebody does with a gun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    Drop,
    /// Bring a new magazine, or one shell.
    Seat,
    Rack,
    /// All of it at once, for those who do not want to do it by hand.
    Whole,
}

impl Magazine {
    pub fn full(room: u16, bullets: u16) -> Self {
        Self { loaded: room.min(bullets), inside: true, open: false }
    }

    pub fn ready(&self) -> bool {
        self.loaded > 0 && self.inside && !self.open
    }

    /// `count` bullets have left the gun.
    pub fn fire(&mut self, count: u16) {
        self.loaded = self.loaded.saturating_sub(count);
        self.open |= self.loaded == 0;
    }

    /// True if that did something. `bullets` are all the player has, and
    /// `shells` go in one by one.
    pub fn handle(&mut self, what: Handling, room: u16, bullets: u16, shells: bool) -> bool {
        let before = *self;
        match what {
            Handling::Drop if !shells => {
                // The bullets in it go back into the pocket.
                (self.inside, self.loaded) = (false, 0);
                self.open = true;
            }
            Handling::Drop => {}
            Handling::Seat if shells => self.loaded = (self.loaded + 1).min(room).min(bullets),
            Handling::Seat if !self.inside => {
                self.inside = true;
                self.loaded = room.min(bullets);
            }
            Handling::Seat => {}
            Handling::Rack => self.open &= self.loaded == 0,
            Handling::Whole => *self = Self::full(room, bullets),
        }
        *self != before
    }
}

/// Faster than this a fist hurts.
pub const PUNCH: f32 = 2.8;
pub const PUNCH_PAUSE: f32 = 0.5;

/// What a blow does: twice as much at twice the speed, and no more.
pub fn blow(speed: f32) -> f32 {
    7.0 * (speed / PUNCH).clamp(1.0, 2.0)
}

/// The last few places of a hand, for how fast it throws. The hand is slower
/// again by the time the fingers open.
#[derive(Default, Debug)]
pub struct Swing {
    speeds: VecDeque<(f32, Vec3)>,
}

impl Swing {
    /// Seconds that are remembered.
    const LONG: f32 = 0.12;

    pub fn feel(&mut self, speed: Vec3, seconds: f32) {
        for (age, _) in &mut self.speeds {
            *age += seconds;
        }
        self.speeds.push_back((0.0, speed));
        while self.speeds.front().is_some_and(|(age, _)| *age > Self::LONG) {
            self.speeds.pop_front();
        }
    }

    /// The fastest of the last moments.
    pub fn throw(&self) -> Vec3 {
        self.speeds
            .iter()
            .map(|(_, speed)| *speed)
            .max_by(|one, other| one.length_squared().total_cmp(&other.length_squared()))
            .unwrap_or_default()
    }
}

/// Gravity gloves: point at something, close the hand, flick the wrist.
pub const PULL_CONE: [f32; 2] = [0.965, 0.94];
pub const PULL_RANGE: [f32; 2] = [0.35, 10.16];
/// Radians a second that count as a flick, and metres a second as a pull.
pub const FLICK: f32 = 5.0;
pub const PULLED: f32 = 1.3;
/// It takes at least this long to fly here.
const FLIGHT: f32 = 0.5;

/// How well a hand points at something: more is better, `None` not at all.
pub fn points_at(hand: Vec3, way: Vec3, thing: Vec3, held: bool) -> Option<f32> {
    let line = thing - hand;
    let far = line.length();
    let straight = line.normalize_or_zero().dot(way);
    let cone = PULL_CONE[held as usize];
    ((PULL_RANGE[0]..PULL_RANGE[1]).contains(&far) && straight > cone).then_some(straight - far * 0.002)
}

pub fn flight_time(far: f32) -> f32 {
    FLIGHT + far * 0.03
}

/// Where a thing is that flies into the hand, after a `share` of its way.
pub fn fly(from: Vec3, to: Vec3, share: f32) -> Vec3 {
    let share = share.clamp(0.0, 1.0);
    let height = 0.25 + from.distance(to) * 0.08;
    from.lerp(to, share) + Vec3::Y * height * 4.0 * share * (1.0 - share)
}

/// The elbow of an arm that reaches from `shoulder` to `hand`, bent towards
/// `down`; the hand is always reached.
pub fn elbow(shoulder: Vec3, hand: Vec3, upper: f32, fore: f32, down: Vec3) -> Vec3 {
    let line = hand - shoulder;
    let far = line.length().max(1e-4);
    let along = line / far;
    if far >= upper + fore {
        return hand - along * fore;
    }
    let far = far.max((upper - fore).abs() + 1e-3);
    let near = (upper * upper - fore * fore + far * far) / (2.0 * far);
    let out = (upper * upper - near * near).max(0.0).sqrt();
    let aside = (down - along * down.dot(along)).normalize_or(along.any_orthonormal_vector());
    let elbow = shoulder + along * near + aside * out;
    // The hand stays where it is, whatever rounding does.
    hand + (elbow - hand).normalize_or(-along) * fore
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(one: Vec3, other: Vec3) -> bool {
        one.distance(other) < 1e-3
    }

    #[test]
    fn a_button_does_not_flicker_halfway() {
        assert!(!pressed(false, 0.5, GRIP) && pressed(true, 0.5, GRIP));
        assert!(pressed(false, 0.6, GRIP) && !pressed(true, 0.4, GRIP));
    }

    #[test]
    fn one_push_is_one_turn() {
        let mut snap = SnapTurn::default();
        assert_eq!(snap.turn(0.9, 45.0), -45.0);
        assert_eq!(snap.turn(1.0, 45.0), 0.0);
        assert_eq!(snap.turn(0.5, 45.0), 0.0);
        assert_eq!(snap.turn(0.0, 45.0), 0.0);
        assert_eq!(snap.turn(-0.8, 45.0), 45.0);
    }

    #[test]
    fn the_filter_calms_and_still_arrives() {
        let mut filter = OneEuro::new(1.5, 0.4);
        filter.filter(Vec3::ZERO, 0.01);
        let shaken = filter.filter(Vec3::X * 0.002, 0.01).x;
        assert!(shaken > 0.0 && shaken < 0.001, "{shaken}");
        let mut at = Vec3::ZERO;
        for _ in 0..200 {
            at = filter.filter(Vec3::X, 0.01);
        }
        assert!(near(at, Vec3::X));
        // Two frames at the same time are no reason to divide by zero.
        assert!(near(filter.filter(Vec3::Y, 0.0), Vec3::X));
    }

    #[test]
    fn the_body_goes_after_the_head_until_it_is_there() {
        let mut following = false;
        assert_eq!(follow(&mut following, Vec2::X * 0.19, 0.1), Vec2::ZERO);
        let (mut away, mut steps) = (0.4, 0);
        loop {
            let step = follow(&mut following, Vec2::X * away, 0.1);
            if step == Vec2::ZERO {
                break;
            }
            (away, steps) = (away - step.x, steps + 1);
        }
        assert!(away <= FOLLOW[1] && steps == 4, "{away} {steps}");
    }

    #[test]
    fn who_sits_sees_the_town_from_standing_height() {
        assert_eq!(lift(1.7, 1.6), 0.0);
        assert!((lift(1.1, 1.6) - 0.5).abs() < 1e-5);
        // Nonsense from a headset on the floor goes no further than this.
        assert!((lift(0.0, 1.6) - 0.7).abs() < 1e-5);
        assert!(!ducks(false, 1.3, 1.6) && ducks(false, 1.1, 1.6));
        assert!(ducks(true, 1.25, 1.6) && !ducks(true, 1.4, 1.6));
    }

    #[test]
    fn every_holster_is_found_and_none_is_in_the_way_of_another() {
        let chest = Vec3::new(1.0, 1.25, -2.0);
        for side in [1.0, -1.0] {
            for yaw in [0.0, 1.0, -2.5] {
                for holster in Holster::ALL {
                    let at = on_body(chest, yaw, holster.place(), side);
                    assert_eq!(holster_at(chest, yaw, side, at, 0.2), Some(holster));
                    assert_eq!(holster_at(chest, yaw, side, at, 3.0), None);
                }
                let pouch = on_body(chest, yaw, POUCH, side);
                assert_eq!(holster_at(chest, yaw, side, pouch, 0.0), None);
                // Nor is a gun held out in front at one.
                let out = on_body(chest, yaw, Vec3::new(0.45, 0.1, 0.1), side);
                assert_eq!(holster_at(chest, yaw, side, out, 0.0), None);
            }
        }
        // Looking along -z the gun hand is on the right.
        assert!(on_body(Vec3::ZERO, 0.0, Holster::Hip.place(), 1.0).x > 0.0);
        assert!(on_body(Vec3::ZERO, 0.0, POUCH, 1.0).x < 0.0);
    }

    #[test]
    fn both_hands_point_the_gun() {
        let fore = Vec3::new(0.0, 0.02, -0.3);
        let held = two_handed(Quat::IDENTITY, Vec3::ZERO, Vec3::new(0.3, 0.0, -0.3), fore);
        let line = (held * fore).normalize();
        assert!(near(line, Vec3::new(0.3, 0.0, -0.3).normalize()));
        // The top stays up.
        assert!((held * Vec3::Y).y > 0.95);
        let close = two_handed(Quat::IDENTITY, Vec3::ZERO, Vec3::X * 0.02, fore);
        assert_eq!(close, Quat::IDENTITY);
    }

    #[test]
    fn a_magazine_goes_in_and_an_empty_gun_wants_its_slide_pulled() {
        let mut gun = Magazine::full(15, 40);
        assert!(gun.ready());
        for _ in 0..15 {
            assert!(gun.ready());
            gun.fire(1);
        }
        assert!(!gun.ready() && gun.open);
        assert!(!gun.handle(Handling::Rack, 15, 25, false), "there is nothing to load");
        assert!(gun.handle(Handling::Drop, 15, 25, false));
        assert!(gun.handle(Handling::Seat, 15, 25, false));
        assert!(!gun.handle(Handling::Seat, 15, 25, false), "there is one in it");
        assert!(!gun.ready());
        assert!(gun.handle(Handling::Rack, 15, 25, false) && gun.ready());
        assert_eq!(gun.loaded, 15);
        // The last few.
        gun.handle(Handling::Whole, 15, 4, false);
        assert_eq!((gun.loaded, gun.ready()), (4, true));
    }

    #[test]
    fn shells_go_in_one_by_one() {
        let mut gun = Magazine::full(8, 0);
        gun.open = true;
        assert!(!gun.handle(Handling::Drop, 8, 3, true));
        for count in 1..=3 {
            assert!(gun.handle(Handling::Seat, 8, 3, true));
            assert_eq!(gun.loaded, count);
        }
        assert!(!gun.handle(Handling::Seat, 8, 3, true), "all are in it");
        assert!(gun.handle(Handling::Rack, 8, 3, true) && gun.ready());
    }

    #[test]
    fn a_throw_is_as_fast_as_the_hand_was() {
        let mut swing = Swing::default();
        for speed in [0.5, 4.0, 3.0, 1.0] {
            swing.feel(Vec3::X * speed, 0.02);
        }
        assert_eq!(swing.throw(), Vec3::X * 4.0);
        for _ in 0..20 {
            swing.feel(Vec3::ZERO, 0.02);
        }
        assert_eq!(swing.throw(), Vec3::ZERO);
    }

    #[test]
    fn a_harder_blow_hurts_more_up_to_twice() {
        assert_eq!(blow(1.0), 7.0);
        assert_eq!(blow(PUNCH * 1.5), 10.5);
        assert_eq!(blow(50.0), 14.0);
    }

    #[test]
    fn a_glove_takes_what_it_points_at() {
        let thing = Vec3::new(0.3, 0.0, -5.0);
        assert!(points_at(Vec3::ZERO, Vec3::NEG_Z, thing, false).is_some());
        assert!(points_at(Vec3::ZERO, Vec3::X, thing, false).is_none());
        assert!(points_at(Vec3::ZERO, Vec3::NEG_Z, Vec3::NEG_Z * 12.0, false).is_none());
        // Held, it may slip a little further.
        let aside = Vec3::new(1.65, 0.0, -5.0);
        assert!(points_at(Vec3::ZERO, Vec3::NEG_Z, aside, false).is_none());
        assert!(points_at(Vec3::ZERO, Vec3::NEG_Z, aside, true).is_some());
        assert!(near(fly(thing, Vec3::Y, 0.0), thing) && near(fly(thing, Vec3::Y, 1.0), Vec3::Y));
        assert!(fly(thing, Vec3::ZERO, 0.5).y > 0.3);
    }

    #[test]
    fn an_arm_always_reaches_the_hand() {
        let shoulder = Vec3::new(0.0, 25.0, 5.0);
        for hand in [
            Vec3::new(9.0, 22.0, 4.0),
            Vec3::new(40.0, 25.0, 5.0),
            Vec3::new(0.5, 25.0, 5.0),
            shoulder,
        ] {
            let elbow = elbow(shoulder, hand, 7.0, 7.0, Vec3::NEG_Y);
            assert!(elbow.is_finite() && (elbow.distance(hand) - 7.0).abs() < 1e-3, "{hand}");
        }
        let bent = elbow(shoulder, Vec3::new(9.0, 25.0, 5.0), 7.0, 7.0, Vec3::NEG_Y);
        assert!(bent.y < 24.0 && (bent.distance(shoulder) - 7.0).abs() < 1e-3);
    }
}
