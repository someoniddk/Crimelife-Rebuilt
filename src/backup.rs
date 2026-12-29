//! The user's wish, in neither original: when the player shoots at people,
//! some of those who are with them join in, at the same person and at others of
//! the crowd around. It goes for the friends of `companions.rs` and for the
//! companions of the trainer.

use bevy::prelude::*;

use crate::npcs::{Cause, Harm, Mind, Ped};

/// Steps they go on after the player's last hit.
const LASTS: u32 = 150;
/// How far around whom the player hit.
const CROWD: f32 = 170.0;
/// Whoever is after the player matters more, unless they are so much further.
pub const LESS_URGENT: f32 = 1.6;

#[derive(Resource, Default)]
pub struct Backup {
    steps: u32,
    spot: Vec2,
    victim: Option<Entity>,
    /// The victim has no mind of their own, so others of that kind will do.
    dummies: bool,
}

impl Backup {
    /// Every other one of them joins in, the first in any case.
    pub fn joins(place: usize) -> bool {
        place.is_multiple_of(2)
    }

    pub fn on(&self) -> bool {
        self.steps > 0
    }

    fn call(&mut self, who: Entity, ped: &Ped) {
        *self = Self {
            steps: LASTS,
            spot: ped.position,
            victim: Some(who),
            dummies: ped.mind() == Mind::Blank,
        };
    }

    /// Whether they shoot at somebody for the player.
    pub fn wants(&self, who: Entity, ped: &Ped) -> bool {
        if !self.on() || !ped.alive() || ped.is_companion() {
            return false;
        }
        // Those who wait for a mission, or behind a counter, are left alone.
        let one_of_them = !ped.on_post() && (ped.mind() == Mind::Blank) == self.dummies;
        self.victim == Some(who) || one_of_them && ped.position.distance(self.spot) < CROWD
    }
}

/// Sees whom the player's bullets hit.
pub fn call_backup(mut backup: ResMut<Backup>, mut harm: MessageReader<Harm>, peds: Query<&Ped>) {
    backup.steps = backup.steps.saturating_sub(1);
    for hit in harm.read() {
        if !hit.by_player || !matches!(hit.cause, Cause::Bullet | Cause::Shotgun) {
            continue;
        }
        if let Ok(ped) = peds.get(hit.target) {
            if !ped.is_companion() {
                backup.call(hit.target, ped);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::PedKind;

    #[test]
    fn they_shoot_at_the_crowd_around_the_victim() {
        let [victim, other, far] = [1, 2, 3].map(|index| Entity::from_raw_u32(index).unwrap());
        let one = |x: f32| Ped::for_tests(PedKind::Man(0), Vec2::new(x, 0.0));
        let mut backup = Backup::default();
        assert!(!backup.wants(victim, &one(0.0)), "nobody has shot yet");
        backup.call(victim, &one(0.0));
        assert!(backup.wants(victim, &one(400.0)), "even if they run");
        assert!(backup.wants(other, &one(100.0)) && !backup.wants(far, &one(400.0)));
        backup.steps = 0;
        assert!(!backup.wants(victim, &one(0.0)));
        assert!(Backup::joins(0) && !Backup::joins(1) && Backup::joins(2));
    }
}
