//! Who hunts together. The police and the FBI, the army, and the West Gang
//! are a squad each: they turn up side by side, wait for each other on the
//! way, and take other streets than the squads before them. Not in the
//! original, where everybody comes alone.

use bevy::prelude::*;
use rand::Rng;

use crate::npcs::{Crew, PedKind};
use crate::paths::{Ways, WIDTH};
use crate::player::blocked_at;
use crate::vehicles::Vehicle;
use crate::world::CollisionWorld;

pub const SQUADS: usize = 3;
/// Squares of the map of ways looked at in one step by all squads together.
const PACE: usize = 5400;
/// Those further from each other than this are not on their way together.
const TOGETHER: f32 = 700.0;
/// Who is this much closer to the player than the last one waits for them.
const AHEAD: f32 = 110.0;
/// But not this close to the player, where they fight.
const FIGHTING: f32 = 230.0;
/// Between two who turn up together.
const SHOULDER: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Squad {
    Law,
    Army,
    Gang,
}

impl Squad {
    pub fn of(kind: PedKind) -> Option<Self> {
        match kind {
            PedKind::Law(crew) => Some(Self::of_crew(crew)),
            PedKind::Gang(_) => Some(Self::Gang),
            _ => None,
        }
    }

    pub fn of_crew(crew: Crew) -> Self {
        match crew {
            Crew::Cop | Crew::Fbi => Self::Law,
            Crew::Army => Self::Army,
        }
    }
}

/// How many of them come at once.
pub fn size(kind: PedKind, wanted: u8) -> usize {
    match kind {
        PedKind::Law(_) if wanted == 0 => 1,
        PedKind::Law(Crew::Cop) if wanted < 3 => 2,
        PedKind::Law(_) => 3,
        PedKind::Gang(_) if wanted >= crate::crime::MAYHEM => 3,
        _ => 1,
    }
}

/// How often a squad of so many has to come among people who come alone, so
/// that this share of everybody belongs to one.
pub fn chance(share: f64, size: usize) -> f64 {
    share / (size as f64 - share * (size as f64 - 1.0))
}

/// Free places side by side around a spot, itself the first.
pub fn places(world: &CollisionWorld, spot: Vec2, count: usize, rng: &mut impl Rng) -> Vec<Vec2> {
    let turn = rng.gen_range(0.0..std::f32::consts::TAU);
    let ring = (0..6).map(|n| {
        spot + Vec2::from_angle(turn + n as f32 * std::f32::consts::TAU / 6.0) * SHOULDER
    });
    std::iter::once(spot)
        .chain(ring.filter(|at| !blocked_at(world, at.x, at.y, WIDTH + 2.0) && world.sees(spot, *at)))
        .take(count)
        .collect()
}

/// How fast somebody runs to stay with their squad, 1 being the usual speed.
pub fn pace(me: Vec2, squad: &[Vec2], goal: Vec2) -> f32 {
    let mine = me.distance(goal);
    if mine < FIGHTING {
        return 1.0;
    }
    let others = squad.iter().filter(|at| at.distance(me) < TOGETHER).map(|at| at.distance(goal));
    let (nearest, furthest) = others.fold((mine, mine), |(near, far), at| (near.min(at), far.max(at)));
    if furthest - mine > AHEAD {
        0.45
    } else if mine - nearest > AHEAD * 0.7 {
        1.2
    } else {
        1.0
    }
}

/// The ways each squad takes to the player.
#[derive(Resource, Default)]
pub struct Squads {
    ways: [Ways; SQUADS],
    /// Cars stand all around the player, and nobody gets there on foot.
    boxed: bool,
}

impl Squads {
    pub fn ways(&self, squad: Option<Squad>) -> &Ways {
        // The townsman who fights back follows the police.
        &self.ways[squad.unwrap_or(Squad::Law) as usize]
    }

    pub fn boxed(&self) -> bool {
        self.boxed
    }

    pub fn at_ease(&mut self) {
        self.boxed = false;
    }

    /// Once in every step in which somebody hunts. `middles` is where the
    /// squads are, for those that are after the player.
    pub fn renew(
        &mut self,
        goal: Vec2,
        world: &CollisionWorld,
        cars: &[&Vehicle],
        middles: [Option<Vec2>; SQUADS],
    ) {
        let hunting = middles.iter().flatten().count().max(1);
        let mut taken: Vec<Vec2> = Vec::new();
        self.boxed = false;
        for (number, middle) in middles.into_iter().enumerate() {
            let Some(middle) = middle else { continue };
            // The walls are the same for all.
            let walls = std::mem::take(&mut self.ways[(number + SQUADS - 1) % SQUADS].walls);
            let ways = &mut self.ways[number];
            if ways.walls.is_empty() {
                ways.walls = walls;
            } else {
                ways.walls.extend(walls);
            }
            ways.renew(goal, world, cars, &taken, PACE / hunting);
            taken.extend(ways.route(middle));
            self.boxed |= ways.boxed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squads_are_as_common_as_those_who_came_alone() {
        for (share, size) in [(0.4, 2), (0.5, 3), (0.15, 1)] {
            let chance = chance(share, size);
            let members = chance * size as f64;
            assert!((members / (members + 1.0 - chance) - share).abs() < 1e-9);
        }
        assert_eq!(Squad::of(PedKind::Law(Crew::Fbi)), Squad::of(PedKind::Law(Crew::Cop)));
        assert_ne!(Squad::of(PedKind::Law(Crew::Army)), Squad::of(PedKind::Law(Crew::Cop)));
        assert_eq!(Squad::of(PedKind::Man(0)), None);
    }

    #[test]
    fn the_first_wait_for_the_last() {
        let goal = Vec2::ZERO;
        let squad = [Vec2::new(500.0, 0.0), Vec2::new(520.0, 0.0), Vec2::new(700.0, 0.0)];
        assert!(pace(squad[0], &squad, goal) < 1.0);
        assert!(pace(squad[2], &squad, goal) > 1.0);
        // Those too far away to come together do not matter, nor does it in a fight.
        assert_eq!(pace(squad[0], &[squad[0], Vec2::new(1300.0, 0.0)], goal), 1.0);
        assert_eq!(pace(Vec2::new(200.0, 0.0), &squad, goal), 1.0);
    }

    /// From the same place the three squads come through other streets.
    #[test]
    fn squads_take_other_ways() {
        let world = crate::world::town_collision();
        let mut differ = 0;
        let goals = [Vec2::new(3872.0, 6400.0), Vec2::new(5930.0, 3760.0), Vec2::new(4650.0, 5900.0)];
        for goal in goals {
            for from in [Vec2::new(0.0, -700.0), Vec2::new(700.0, 0.0), Vec2::new(-600.0, 400.0)] {
                let from = goal + from;
                let mut squads = Squads::default();
                let mut longest = std::time::Duration::ZERO;
                for _ in 0..200 {
                    let start = std::time::Instant::now();
                    squads.renew(goal, &world, &[], [Some(from); SQUADS]);
                    longest = longest.max(start.elapsed());
                }
                let routes: Vec<Vec<Vec2>> = squads.ways.iter().map(|ways| ways.route(from)).collect();
                if routes[0].is_empty() {
                    continue;
                }
                assert!(!squads.boxed());
                // How far the middle of one route is from the other one.
                let apart = |a: &Vec<Vec2>, b: &Vec<Vec2>| {
                    a.iter()
                        .map(|at| b.iter().map(|to| to.distance(*at)).fold(f32::MAX, f32::min))
                        .fold(0.0, f32::max)
                };
                let [law, army, gang] = [&routes[0], &routes[1], &routes[2]];
                println!("{goal} {longest:?} {:.0} {:.0} {:.0}", apart(army, law), apart(gang, law), apart(gang, army));
                differ += usize::from(apart(army, law) > 90.0) + usize::from(apart(gang, army) > 90.0);
            }
        }
        assert!(differ >= 8, "{differ}");
    }

    /// Cars all around the player close them in, one missing car does not.
    #[test]
    fn a_ring_of_cars_is_noticed() {
        let world = crate::world::town_collision();
        let goal = Vec2::new(4500.0, 9500.0);
        let car = |x: f32, y: f32, way: f32| {
            crate::vehicles::parked(&crate::vehicles::MUSTANG, goal + Vec2::new(x, y), way)
        };
        let ring = [car(0.0, -40.0, 0.0), car(0.0, 40.0, 0.0), car(-64.0, 0.0, 90.0), car(64.0, 0.0, 90.0)];
        for missing in [None, Some(3), Some(0)] {
            let cars: Vec<&Vehicle> =
                ring.iter().enumerate().filter(|(n, _)| Some(*n) != missing).map(|(_, car)| car).collect();
            let mut squads = Squads::default();
            for _ in 0..200 {
                squads.renew(goal, &world, &cars, [Some(goal + Vec2::X * 500.0), None, None]);
            }
            assert_eq!(squads.boxed(), missing.is_none(), "{missing:?}");
        }
    }
}
