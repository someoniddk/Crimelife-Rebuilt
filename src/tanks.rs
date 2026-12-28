//! Tanks: what they crush, and the army at the gun.
//!
//! Whatever the player's tank touches has `damage = 0` in the original; what
//! happens to the wrecks under its tracks is in `wrecks.rs`. The army of the
//! original only drives; that it shoots at five stars is new.

use bevy::prelude::*;
use rand::Rng;

use crate::aim::stray_shell;
use crate::crime::Crime;
use crate::physics::{turn_between, vector_direction};
use crate::player::PlayerState;
use crate::traffic::chasing;
use crate::vehicles::{Driver, Vehicle};
use crate::weapons::Shot;
use crate::world::CollisionWorld;

/// The army shoots from this many stars on.
pub const WAR: u8 = 5;
/// Its tanks come this close and shoot from there.
pub const STANDOFF: f32 = 260.0;
const GUN_RANGE: f32 = 760.0;
/// Closer than this the player is beside the barrel.
const BLIND: f32 = 100.0;
/// Degrees a step the turret turns, and how well it has to point.
const TURRET_TURN: f32 = 4.0;
const ON_TARGET: f32 = 2.5;
/// Steps from seeing the player to the first shell, and between two.
const AIMING_STEPS: u32 = 40;
const RELOAD_STEPS: u32 = 90;

/// The gun of a tank that drives itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gun {
    /// Degrees from the nose of the tank, in the last step and in this one.
    pub turned: [f32; 2],
    reload: u32,
}

impl Gun {
    /// One step. With a target, the direction to it from the nose; true when it
    /// fires.
    fn follow(&mut self, target: Option<f32>, pause: u32) -> bool {
        self.turned[0] = self.turned[1];
        let off = turn_between(self.turned[1], target.unwrap_or(0.0));
        self.turned[1] += off.clamp(-TURRET_TURN, TURRET_TURN);
        self.reload = self.reload.saturating_sub(1);
        if target.is_none() {
            self.reload = self.reload.max(AIMING_STEPS);
            return false;
        }
        if self.reload > 0 || off.abs() > ON_TARGET {
            return false;
        }
        self.reload = pause;
        true
    }

    pub fn between(&self, fraction: f32) -> f32 {
        self.turned[0] + (self.turned[1] - self.turned[0]) * fraction
    }
}

/// Whether one vehicle does not survive touching the other. The player's tank
/// crushes everything; the army leaves its own side and the player's vehicle
/// alone, and what a mission or a race still needs.
pub fn crushes(tank: &Vehicle, other: &Vehicle, wanted: u8) -> bool {
    if !tank.spec.has_cannon() || other.spec.has_cannon() || other.health < 1.0 {
        return false;
    }
    match tank.driver {
        Driver::Player => true,
        Driver::Autopilot(_) => {
            wanted >= WAR
                && other.spec.crew.is_none()
                && !other.driven_by_player()
                && !other.locked
                && !other.held
        }
        Driver::Nobody => false,
    }
}

/// The crews of the army's tanks aim and fire.
pub fn fire_at_player(
    collision: Res<CollisionWorld>,
    (crime, escape): (Res<Crime>, Res<crate::escape::Escape>),
    player: Res<PlayerState>,
    mut shots: MessageWriter<Shot>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
) {
    let mut rng = rand::thread_rng();
    let here = player.position();
    let comrades: Vec<(Entity, Vec2)> = vehicles
        .iter()
        .filter(|(_, vehicle)| {
            vehicle.spec.crew.is_some() && matches!(vehicle.driver, Driver::Autopilot(_))
        })
        .map(|(entity, vehicle)| (entity, vehicle.position))
        .collect();
    for (entity, mut tank) in &mut vehicles {
        if !tank.spec.has_cannon() {
            continue;
        }
        let from = tank.position;
        let way = here - from;
        let distance = way.length();
        let hostile = matches!(tank.driver, Driver::Autopilot(_))
            && chasing(tank.spec, &crime)
            && crime.wanted >= WAR
            && !escape.lost()
            && (BLIND..GUN_RANGE).contains(&distance)
            && collision.sees(from, here);
        let target = hostile.then(|| {
            // Some shells go where the player is, others where they will be.
            let flight = distance / Shot::SHELL_SPEED;
            let ahead = here + player.vel * flight * rng.gen_range(0.0..1.0);
            stray_shell(ahead, distance, &mut rng)
        });
        // The gun follows the player and not its own guesses.
        let bearing = hostile.then(|| turn_between(tank.motion.heading, vector_direction(way)));
        let ahead = way.normalize_or(Vec2::X);
        let clear = !comrades.iter().any(|(other, at)| {
            let offset = *at - from;
            *other != entity
                && (0.0..distance).contains(&offset.dot(ahead))
                && offset.perp_dot(ahead).abs() < 34.0
        });
        let pause = RELOAD_STEPS + rng.gen_range(0..30);
        let mut gun = tank.gun;
        // A comrade in the way only holds the shell back.
        let fires = gun.follow(bearing, if clear { pause } else { 10 }) && clear;
        if tank.gun != gun {
            tank.gun = gun;
        }
        if let Some(target) = target.filter(|_| fires) {
            shots.write(Shot::by_army(entity, from, target, player.z, distance));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gun_turns_the_short_way_and_waits_until_it_points() {
        let mut gun = Gun::default();
        // It has not seen anybody yet.
        assert!(!gun.follow(None, 90));
        let shots = |gun: &mut Gun, target: f32, steps: usize| {
            (0..steps).filter(|_| gun.follow(Some(target), 90)).count()
        };
        assert_eq!(shots(&mut gun, -170.0, 39), 0, "time to run");
        assert!(gun.turned[1] < -150.0);
        assert_eq!(shots(&mut gun, -170.0, 20), 1);
        // Over the back, from -170 to 170.
        let before = gun.turned[1];
        assert_eq!(shots(&mut gun, 170.0, 5), 0);
        assert!((turn_between(before, gun.turned[1]) + 20.0).abs() < 0.01);
        assert_eq!(shots(&mut gun, 170.0, 300), 3);
        for _ in 0..100 {
            assert!(!gun.follow(None, 90));
        }
        assert!(turn_between(gun.turned[1], 0.0).abs() < 0.01, "it looks ahead again");
    }
}
