//! How well those who are after the player shoot. The user's wish: in the
//! original the police never miss.
//!
//! A shot goes past the player by a random distance. Close by that is less than
//! the player is wide; from there on it grows with the distance.

use bevy::prelude::*;
use rand::Rng;

use crate::physics::direction_vector;
use crate::npcs::Crew;

/// From this far they open fire.
pub const RANGE: f32 = 320.0;
/// Up to here they shoot as well as they can; they come no closer than this.
pub const CLOSE: f32 = 90.0;
/// Whoever crouches is this much harder to hit.
const CROUCHED: f32 = 1.8;
/// Up and down they are off by less than to the sides.
const UPRIGHT: f32 = 0.35;
/// A shell misses by this much for every pixel beyond `SHELLS_CLOSE`.
const SHELLS_CLOSE: f32 = 200.0;
const SHELLS_STRAY: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marksman {
    Law(Crew),
    /// The West Gang, and the dealer of Weapon-Nation.
    Gang,
    /// Somebody from the street who fights back.
    Townsman,
}

impl Marksman {
    /// Furthest to the side when close, and how much is added for every pixel
    /// further away.
    fn error(self) -> (f32, f32) {
        match self {
            Self::Law(Crew::Army) => (5.0, 0.16),
            Self::Law(Crew::Fbi) => (5.0, 0.18),
            Self::Law(Crew::Cop) => (6.0, 0.22),
            Self::Gang => (10.0, 0.26),
            Self::Townsman => (12.0, 0.32),
        }
    }

    /// The furthest a shot goes past somebody so far away.
    pub fn spread(self, distance: f32, crouched: bool) -> f32 {
        let (close, further) = self.error();
        let spread = close + (distance - CLOSE).max(0.0) * further;
        if crouched { spread * CROUCHED } else { spread }
    }

    /// Where a shot at `target` really goes, fired in the direction `heading`.
    pub fn aim(
        self,
        target: Vec3,
        heading: f32,
        distance: f32,
        crouched: bool,
        rng: &mut impl Rng,
    ) -> Vec3 {
        let spread = self.spread(distance, crouched);
        let aside = direction_vector(heading + 90.0) * rng.gen_range(-spread..spread);
        target + aside.extend(rng.gen_range(-spread..spread) * UPRIGHT)
    }
}

/// Where a tank's shell comes down that is meant for a place so far away.
pub fn stray_shell(target: Vec2, distance: f32, rng: &mut impl Rng) -> Vec2 {
    let far = (distance - SHELLS_CLOSE).max(0.0) * SHELLS_STRAY;
    target + direction_vector(rng.gen_range(0.0..360.0)) * far * rng.gen_range(0.0..1.0f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Marksman; 5] = [
        Marksman::Law(Crew::Army),
        Marksman::Law(Crew::Fbi),
        Marksman::Law(Crew::Cop),
        Marksman::Gang,
        Marksman::Townsman,
    ];

    /// The share of shots that hit somebody who stands still.
    fn hits(who: Marksman, distance: f32, crouched: bool) -> f32 {
        let mut rng = rand::thread_rng();
        let height = if crouched { crate::player::CROUCHING_HEIGHT } else { 36.0 };
        let target = Vec3::new(distance, 0.0, 20.0);
        let hit = (0..4000)
            .filter(|_| {
                let at = who.aim(target, 0.0, distance, crouched, &mut rng);
                at.y.abs() < 7.0 && (0.0..height).contains(&at.z)
            })
            .count();
        hit as f32 / 4000.0
    }

    #[test]
    fn close_shots_hit_and_far_ones_mostly_miss() {
        for who in ALL {
            let shares = [60.0, CLOSE, 150.0, 220.0, RANGE].map(|far| hits(who, far, false));
            assert!(shares[0] > 0.5 && (shares[0] - shares[1]).abs() < 0.06, "{who:?} {shares:?}");
            assert!(shares[1..].windows(2).all(|pair| pair[0] > pair[1] + 0.02), "{who:?} {shares:?}");
            assert!(shares[4] < 0.2, "{who:?} {shares:?}");
        }
        assert_eq!(hits(Marksman::Law(Crew::Cop), 50.0, false), 1.0);
    }

    #[test]
    fn soldiers_shoot_best_and_townspeople_worst() {
        for distance in [CLOSE, 200.0, RANGE] {
            let spreads = ALL.map(|who| who.spread(distance, false));
            assert!(spreads.is_sorted(), "{spreads:?}");
        }
    }

    #[test]
    fn who_crouches_is_hit_less() {
        for who in ALL {
            for distance in [CLOSE, 160.0, 240.0] {
                let (up, low) = (hits(who, distance, false), hits(who, distance, true));
                assert!(low < up * 0.8, "{who:?} at {distance}: {low} of {up}");
            }
        }
    }

    #[test]
    fn shells_stray_only_from_afar() {
        let mut rng = rand::thread_rng();
        assert_eq!(stray_shell(Vec2::ONE, 150.0, &mut rng), Vec2::ONE);
        let far = (0..500).map(|_| stray_shell(Vec2::ZERO, 700.0, &mut rng).length());
        let most = far.fold(0.0, f32::max);
        assert!((60.0..=110.0).contains(&most), "{most}");
    }
}
