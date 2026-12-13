//! The streets of the town, for traffic.
//!
//! The original steers its cars with turn markers on the map. Some of them
//! miss, and the car drives off through the trees and out of town. The same
//! streets are a small graph here, so every car always has a way to go.

use bevy::math::Vec2;
use rand::Rng;

/// Distance between the middle of the road and the middle of a lane.
const LANE: f32 = 36.0;

const CROSSINGS: [Vec2; 30] = [
    Vec2::new(3352.0, 1340.0),
    Vec2::new(4936.0, 1340.0),
    Vec2::new(6088.0, 1340.0),
    Vec2::new(7240.0, 1340.0),
    // 4: the street south of the bank
    Vec2::new(3352.0, 2144.0),
    Vec2::new(4936.0, 2144.0),
    Vec2::new(6088.0, 2144.0),
    Vec2::new(7240.0, 2144.0),
    // 8
    Vec2::new(3352.0, 3272.0),
    Vec2::new(4936.0, 3272.0),
    Vec2::new(6088.0, 3272.0),
    Vec2::new(7240.0, 3272.0),
    // 12: north side of the crane and the houses
    Vec2::new(3352.0, 4200.0),
    Vec2::new(4936.0, 4200.0),
    Vec2::new(5160.0, 4200.0),
    // 15: bend past the hospital
    Vec2::new(6420.0, 4225.0),
    Vec2::new(6840.0, 4305.0),
    Vec2::new(7190.0, 4515.0),
    Vec2::new(7400.0, 4830.0),
    Vec2::new(7470.0, 5180.0),
    Vec2::new(7435.0, 5600.0),
    Vec2::new(7290.0, 5930.0),
    // 22
    Vec2::new(3352.0, 6272.0),
    Vec2::new(5160.0, 6272.0),
    // 24
    Vec2::new(7290.0, 6712.0),
    Vec2::new(3352.0, 7175.0),
    Vec2::new(4936.0, 7175.0),
    // 27: the beach road
    Vec2::new(3352.0, 8352.0),
    Vec2::new(4936.0, 8352.0),
    Vec2::new(7290.0, 8352.0),
];

const BENDS: [Vec2; 6] = [
    // 30: west end of the hospital bend
    Vec2::new(6980.0, 6125.0),
    Vec2::new(6560.0, 6251.0),
    // 32: from the church up to the burger shop
    Vec2::new(4950.0, 6960.0),
    Vec2::new(5055.0, 6825.0),
    Vec2::new(5300.0, 6734.0),
    Vec2::new(5500.0, 6712.0),
];

const STREETS: &[(usize, usize)] = &[
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
    (4, 5),
    (5, 6),
    (6, 7),
    (4, 8),
    (5, 9),
    (6, 10),
    (7, 11),
    (8, 9),
    (9, 10),
    (10, 11),
    (8, 12),
    (9, 13),
    (12, 13),
    (13, 14),
    (14, 15),
    (15, 16),
    (16, 17),
    (17, 18),
    (18, 19),
    (19, 20),
    (20, 21),
    (21, 30),
    (30, 31),
    (31, 23),
    (12, 22),
    (14, 23),
    (22, 23),
    (21, 24),
    (22, 25),
    (25, 26),
    (25, 27),
    (26, 32),
    (32, 33),
    (33, 34),
    (34, 35),
    (35, 24),
    (26, 28),
    (27, 28),
    (28, 29),
    (24, 29),
];

fn corner(index: usize) -> Vec2 {
    if index < CROSSINGS.len() {
        CROSSINGS[index]
    } else {
        BENDS[index - CROSSINGS.len()]
    }
}

/// One direction of one street. Cars keep to the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    from: usize,
    to: usize,
}

impl Lane {
    pub fn all() -> impl Iterator<Item = Lane> {
        STREETS
            .iter()
            .flat_map(|&(a, b)| [Lane { from: a, to: b }, Lane { from: b, to: a }])
    }

    fn ahead(self) -> Vec2 {
        (corner(self.to) - corner(self.from)).normalize()
    }

    pub fn length(self) -> f32 {
        corner(self.to).distance(corner(self.from))
    }

    pub fn direction(self) -> f32 {
        crate::physics::vector_direction(self.ahead())
    }

    /// A point on the lane, `along` pixels from its start.
    pub fn point(self, along: f32) -> Vec2 {
        let ahead = self.ahead();
        corner(self.from) + ahead * along + Vec2::new(-ahead.y, ahead.x) * LANE
    }

    /// How far along the lane something is.
    pub fn progress(self, position: Vec2) -> f32 {
        (position - corner(self.from)).dot(self.ahead())
    }

    /// The closest lane that runs roughly in `direction`.
    pub fn nearest(position: Vec2, direction: f32) -> Lane {
        let cost = |lane: Lane| {
            let along = lane.progress(position).clamp(0.0, lane.length());
            let turn = crate::physics::turn_between(direction, lane.direction()).abs();
            lane.point(along).distance(position) + turn
        };
        Lane::all()
            .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
            .expect("the town has streets")
    }

    /// Any lane, long streets more often than short ones.
    pub fn pick(rng: &mut impl Rng) -> Lane {
        let total: f32 = Lane::all().map(Lane::length).sum();
        let mut left = rng.gen_range(0.0..total);
        for lane in Lane::all() {
            left -= lane.length();
            if left <= 0.0 {
                return lane;
            }
        }
        Lane { from: 4, to: 5 }
    }

    /// The street that leads to `target` by the shortest way.
    pub fn next_towards(self, target: Vec2) -> Lane {
        let goal = Lane::nearest(target, self.direction());
        let count = CROSSINGS.len() + BENDS.len();
        let mut cost: Vec<f32> = vec![f32::INFINITY; count];
        for end in [goal.from, goal.to] {
            cost[end] = corner(end).distance(target);
        }
        for _ in 0..count {
            for lane in Lane::all() {
                cost[lane.from] = cost[lane.from].min(cost[lane.to] + lane.length());
            }
        }
        Lane::all()
            .filter(|lane| lane.from == self.to)
            .min_by(|a, b| {
                let total = |lane: &Lane| {
                    // The last street is left somewhere in the middle.
                    let reaches = [(goal.from, goal.to), (goal.to, goal.from)]
                        .contains(&(lane.from, lane.to));
                    if reaches {
                        corner(lane.from).distance(target)
                    } else {
                        lane.length() + cost[lane.to]
                    }
                };
                total(a).total_cmp(&total(b))
            })
            .expect("every street ends at a crossing")
    }

    /// Any street leading on; turning round only at a dead end.
    pub fn next(self, rng: &mut impl Rng) -> Lane {
        let onward: Vec<Lane> = Lane::all()
            .filter(|lane| lane.from == self.to && lane.to != self.from)
            .collect();
        if onward.is_empty() {
            Lane {
                from: self.to,
                to: self.from,
            }
        } else {
            onward[rng.gen_range(0..onward.len())]
        }
    }
}

/// From anywhere to the middle of the nearest street.
pub fn distance_to_street(position: Vec2) -> f32 {
    STREETS
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (corner(a), corner(b));
            let part = (position - a).dot(b - a) / a.distance_squared(b);
            a.lerp(b, part.clamp(0.0, 1.0)).distance(position)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Share of places in the lanes of the town that pass a check, for the maps.
#[cfg(test)]
pub fn share_on_asphalt(check: impl Fn(Vec2) -> bool) -> f32 {
    let places: Vec<Vec2> = Lane::all()
        .flat_map(|lane| {
            let count = (lane.length() / 40.0) as usize;
            (0..count).map(move |step| lane.point(step as f32 * 40.0))
        })
        .collect();
    places.iter().filter(|place| check(**place)).count() as f32 / places.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::town_collision;

    #[test]
    fn lanes_are_on_the_right_and_free_of_obstacles() {
        let world = town_collision();
        for lane in Lane::all() {
            let mut along = 0.0;
            while along <= lane.length() {
                let point = lane.point(along);
                assert!(!world.blocked(point.x, point.y), "{lane:?} at {point}");
                along += 16.0;
            }
        }
        // Eastbound cars use the south side of the street.
        let east = Lane { from: 4, to: 5 };
        assert_eq!(east.direction(), 0.0);
        assert!(east.point(100.0).y > corner(4).y);
    }

    #[test]
    fn the_police_find_their_way_from_anywhere() {
        for target in [Vec2::new(7470.0, 5200.0), Vec2::new(4000.0, 8352.0)] {
            for start in Lane::all() {
                let mut lane = start;
                let mut crossings = 0;
                while lane.point(lane.progress(target).clamp(0.0, lane.length())).distance(target)
                    > 250.0
                {
                    lane = lane.next_towards(target);
                    crossings += 1;
                    assert!(crossings < 25, "lost on the way from {start:?} to {target}");
                }
            }
        }
    }

    #[test]
    fn every_lane_leads_somewhere() {
        let mut rng = rand::thread_rng();
        for lane in Lane::all() {
            assert_eq!(lane.next(&mut rng).from, lane.to);
        }
        let lane = Lane::nearest(Vec2::new(4000.0, 2180.0), 0.0);
        assert_eq!(lane, Lane { from: 4, to: 5 });
    }
}
