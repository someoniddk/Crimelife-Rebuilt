//! The health packs and the stars of Crimelife 2 in Torina City.
//!
//! `healthpak` heals the player and `want_star` takes a star of the wanted
//! level away, on foot or in a car (Crimelife 2's cars are the player too).
//! Both turn as they stand. A health pack is only taken by somebody who is
//! hurt, and a star, as in the original, only by somebody who is wanted.
//! Neither comes back, but `cre_star` puts a new star where it stands every
//! 3000 steps while there is none.

use bevy::prelude::*;

use crate::audio::{GameAudio, Sfx};
use crate::crime::{Crime, FULL_HEALTH};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::vehicles::DrivingState;

/// How close the player comes on foot, and in a car, whose middle is further
/// away from what it drives over.
const REACH: f32 = 22.0;
const REACH_DRIVING: f32 = 40.0;
/// `asddhf` of `cre_star`: the first star comes at once, then it looks again
/// every 3000 steps.
const FIRST_STAR: u32 = 5;
const NEXT_STAR: u32 = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goody {
    Health,
    Star,
}

impl Goody {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "health" => Some(Self::Health),
            "star" => Some(Self::Star),
            _ => None,
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::Health => "cl2_healthpack",
            Self::Star => "cl2_star",
        }
    }

    fn texture(self) -> &'static str {
        match self {
            Self::Health => "cl2_pickup_health",
            Self::Star => "cl2_pickup_star",
        }
    }

    /// The box stands on the ground 8 up; the star turns about its middle 15 up.
    fn height(self) -> f32 {
        match self {
            Self::Health => 8.0,
            Self::Star => 15.0,
        }
    }

    /// Degrees a step.
    fn spin(self) -> f32 {
        match self {
            Self::Health => 4.0,
            Self::Star => 5.0,
        }
    }

    /// Whether the player has a use for it, and if so uses it.
    fn take(self, crime: &mut Crime) -> bool {
        match self {
            Self::Health if crime.health < FULL_HEALTH => {
                crime.health = FULL_HEALTH;
                true
            }
            Self::Health => false,
            Self::Star => crime.lose_star(),
        }
    }
}

#[derive(Component)]
pub struct Pickup {
    goody: Goody,
    turn: f32,
    /// The `cre_star` that put it there.
    maker: Option<usize>,
}

/// The places of `cre_star`, and the steps until each looks again.
#[derive(Resource, Default)]
pub struct StarMakers {
    spots: Vec<Vec2>,
    countdown: Vec<u32>,
}

impl StarMakers {
    pub fn new(spots: Vec<Vec2>) -> Self {
        let countdown = vec![FIRST_STAR; spots.len()];
        Self { spots, countdown }
    }

    /// Counts down; the makers whose time has come.
    fn tick(&mut self) -> Vec<(usize, Vec2)> {
        let mut due = Vec::new();
        for (number, left) in self.countdown.iter_mut().enumerate() {
            *left = left.saturating_sub(1);
            if *left == 0 {
                *left = NEXT_STAR;
                due.push((number, self.spots[number]));
            }
        }
        due
    }
}

pub fn spawn(
    commands: &mut Commands,
    library: &mut Library,
    goody: Goody,
    at: Vec2,
    maker: Option<usize>,
) {
    let place = Transform::from_translation(gm_to_bevy([at.x, at.y, goody.height()]));
    commands
        .spawn((Pickup { goody, turn: 0.0, maker }, Stepped::new(place), place))
        .with_child((
            Mesh3d(library.part(goody.model(), [1.0; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(goody.texture())),
            Transform::default(),
        ));
}

/// Turn, are taken, and come again.
#[allow(clippy::too_many_arguments)]
pub fn use_pickups(
    mut commands: Commands,
    mut library: Library,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    mut crime: ResMut<Crime>,
    mut makers: ResMut<StarMakers>,
    mut pickups: Query<(Entity, &mut Pickup, &mut Stepped)>,
) {
    let reach = if driving.active.is_some() { REACH_DRIVING } else { REACH };
    for (entity, mut pickup, mut stepped) in &mut pickups {
        pickup.turn = (pickup.turn + pickup.goody.spin()) % 360.0;
        let mut to = *stepped.target();
        to.rotation = Quat::from_rotation_y(pickup.turn.to_radians());
        stepped.set(to);
        let spot = Vec2::new(to.translation.x, to.translation.z);
        let close = spot.distance(player.position()) <= reach;
        if close && crime.alive() && pickup.goody.take(&mut crime) {
            audio.play(Sfx::Pickup);
            commands.entity(entity).despawn();
        }
    }
    for (number, spot) in makers.tick() {
        let there = pickups.iter().any(|(_, pickup, _)| pickup.maker == Some(number));
        if !there {
            spawn(&mut commands, &mut library, Goody::Star, spot, Some(number));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_health_pack_is_only_taken_by_somebody_who_is_hurt() {
        let mut crime = Crime::default();
        assert!(!Goody::Health.take(&mut crime));
        crime.hurt(30.0);
        assert!(Goody::Health.take(&mut crime));
        assert_eq!(crime.health, FULL_HEALTH);
    }

    #[test]
    fn a_star_is_only_taken_by_somebody_who_is_wanted() {
        let mut crime = Crime::default();
        assert!(!Goody::Star.take(&mut crime));
        crime.police_killed();
        assert!(Goody::Star.take(&mut crime));
        assert_eq!(crime.wanted, 1);
    }

    #[test]
    fn the_makers_of_stars_come_at_once_and_then_every_3000_steps() {
        let mut makers = StarMakers::new(vec![Vec2::ZERO, Vec2::ONE]);
        let due: Vec<usize> = (0..FIRST_STAR).flat_map(|_| makers.tick()).map(|due| due.0).collect();
        assert_eq!(due, [0, 1]);
        assert!((1..NEXT_STAR).all(|_| makers.tick().is_empty()));
        assert_eq!(makers.tick().len(), 2);
    }

    /// Every health pack, star and maker of stars of Crimelife 2 is in the town.
    #[test]
    fn torina_has_its_health_packs_and_stars() {
        let (pickups, makers) = crate::torina::pickups();
        let count = |goody| pickups.iter().filter(|(other, _)| *other == goody).count();
        assert_eq!((count(Goody::Health), count(Goody::Star), makers.len()), (3, 1, 2));
        let cache = crate::modelfmt::load_model_cache();
        let textures = crate::modelfmt::asset_root().join("textures");
        for goody in [Goody::Health, Goody::Star] {
            assert!(cache.models.contains_key(goody.model()), "{goody:?}");
            assert!(textures.join(format!("{}.png", goody.texture())).exists(), "{goody:?}");
        }
    }
}
