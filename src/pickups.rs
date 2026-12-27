//! The health packs, the stars and the body armour of Crimelife 2, in both towns.
//!
//! `healthpak` heals the player and `want_star` takes a star of the wanted
//! level away, on foot or in a car (Crimelife 2's cars are the player too).
//! Both turn as they stand. A health pack is only taken by somebody who is
//! hurt, and a star, as in the original, only by somebody who is wanted.
//! `body_armor` protects as well as that of Weapon-Nation, and is taken as long
//! as the player's own has suffered. None comes back, but `cre_star` puts a new star where it stands every
//! 3000 steps while there is none.
//!
//! Crimelife 3 has none of them; their places in Seaside City are new.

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
    Armor,
}

impl Goody {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "health" => Some(Self::Health),
            "star" => Some(Self::Star),
            "armor" => Some(Self::Armor),
            _ => None,
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::Health => "cl2_healthpack",
            Self::Star => "cl2_star",
            Self::Armor => "cl2_armor",
        }
    }

    fn texture(self) -> &'static str {
        match self {
            Self::Health => "cl2_pickup_health",
            Self::Star => "cl2_pickup_star",
            Self::Armor => "cl2_pickup_armor",
        }
    }

    /// The box stands on the ground 8 up; the star turns about its middle 15 up.
    fn height(self) -> f32 {
        match self {
            Self::Health => 8.0,
            Self::Star | Self::Armor => 15.0,
        }
    }

    /// Degrees a step.
    fn spin(self) -> f32 {
        match self {
            Self::Health => 4.0,
            Self::Star | Self::Armor => 5.0,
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
            Self::Armor if crime.armor < FULL_HEALTH => {
                crime.armor = FULL_HEALTH;
                true
            }
            Self::Armor => false,
        }
    }
}

/// Seaside City: by the hospital, in the park, by the basketball courts, on
/// the south beach, and out in the east by the rocket launcher.
const SEASIDE_HEALTH: [Vec2; 5] = [
    Vec2::new(8080.0, 4760.0),
    Vec2::new(4650.0, 5900.0),
    Vec2::new(5930.0, 3760.0),
    Vec2::new(4600.0, 9200.0),
    Vec2::new(8300.0, 6912.0),
];
/// At the train yard, by the gun shop in the middle of town, and by the place of
/// the player's father. New, too.
const SEASIDE_ARMOR: [Vec2; 3] =
    [Vec2::new(1560.0, 1200.0), Vec2::new(5600.0, 6600.0), Vec2::new(4816.0, 4560.0)];
/// By the crane, and where new ones come: behind the gas station and at the
/// train yard.
const SEASIDE_STAR: Vec2 = Vec2::new(4000.0, 4800.0);
const SEASIDE_MAKERS: [Vec2; 2] = [Vec2::new(5300.0, 3200.0), Vec2::new(1300.0, 1200.0)];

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
    #[cfg(test)]
    fn new(spots: Vec<Vec2>) -> Self {
        let countdown = vec![FIRST_STAR; spots.len()];
        Self { spots, countdown }
    }

    pub fn add(&mut self, spots: &[Vec2]) {
        self.spots.extend(spots);
        self.countdown.resize(self.spots.len(), FIRST_STAR);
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
) -> Entity {
    let place = Transform::from_translation(gm_to_bevy([at.x, at.y, goody.height()]));
    commands
        .spawn((Pickup { goody, turn: 0.0, maker }, Stepped::new(place), place))
        .with_child((
            Mesh3d(library.part(goody.model(), [1.0; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(goody.texture())),
            Transform::default(),
        ))
        .id()
}

pub fn setup_seaside(
    mut commands: Commands,
    mut library: Library,
    mut makers: ResMut<StarMakers>,
) {
    for at in SEASIDE_HEALTH {
        spawn(&mut commands, &mut library, Goody::Health, at, None);
    }
    for at in SEASIDE_ARMOR {
        spawn(&mut commands, &mut library, Goody::Armor, at, None);
    }
    spawn(&mut commands, &mut library, Goody::Star, SEASIDE_STAR, None);
    makers.add(&SEASIDE_MAKERS);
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
    fn armor_is_only_taken_by_somebody_whose_own_has_suffered() {
        let mut crime = Crime::default();
        assert!(Goody::Armor.take(&mut crime) && crime.armor == FULL_HEALTH);
        assert!(!Goody::Armor.take(&mut crime));
        crime.hurt(30.0);
        assert!(crime.health == FULL_HEALTH && Goody::Armor.take(&mut crime));
    }

    #[test]
    fn a_star_is_only_taken_by_somebody_who_is_wanted() {
        let mut crime = Crime::default();
        assert!(!Goody::Star.take(&mut crime));
        crime.police_killed();
        assert!(Goody::Star.take(&mut crime));
        assert_eq!(crime.wanted, 1);
    }

    /// Everything in Seaside City stands in the open, beside the streets, and
    /// can be walked to from the player's home.
    #[test]
    fn seaside_can_be_walked_to_its_health_packs_and_stars() {
        use std::collections::{HashSet, VecDeque};
        let world = crate::world::town_collision();
        let free = |at: Vec2| !crate::player::blocked_at(&world, at.x, at.y, 8.0);
        const GRID: f32 = 24.0;
        let cell = |at: Vec2| ((at.x / GRID).round() as i32, (at.y / GRID).round() as i32);
        let middle = |(x, y): (i32, i32)| Vec2::new(x as f32, y as f32) * GRID;
        // In front of the player's home.
        let start = cell(Vec2::new(3881.0, 6352.0));
        let mut reached = HashSet::from([start]);
        let mut next = VecDeque::from([start]);
        while let Some((x, y)) = next.pop_front() {
            for to in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                let inside = (0..460).contains(&to.0) && (0..460).contains(&to.1);
                if inside && !reached.contains(&to) && free(middle(to)) {
                    reached.insert(to);
                    next.push_back(to);
                }
            }
        }
        let spots = SEASIDE_HEALTH.into_iter().chain(SEASIDE_ARMOR).chain([SEASIDE_STAR]).chain(SEASIDE_MAKERS);
        let bad: Vec<String> = spots
            .filter_map(|at| {
                let open = (0..8).all(|turn| {
                    let way = crate::physics::direction_vector(turn as f32 * 45.0);
                    free(at + way * 20.0)
                });
                let road = crate::roads::distance_to_street(at);
                let walk = reached.contains(&cell(at));
                (!open || !walk || road < 45.0).then(|| format!("{at}: open {open} walk {walk} road {road}"))
            })
            .collect();
        assert!(bad.is_empty(), "{bad:#?}");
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
        assert_eq!((count(Goody::Health), count(Goody::Star), count(Goody::Armor), makers.len()), (3, 1, 2, 2));
        let cache = crate::modelfmt::load_model_cache();
        let textures = crate::modelfmt::asset_root().join("textures");
        for goody in [Goody::Health, Goody::Star, Goody::Armor] {
            assert!(cache.models.contains_key(goody.model()), "{goody:?}");
            assert!(textures.join(format!("{}.png", goody.texture())).exists(), "{goody:?}");
        }
    }
}
