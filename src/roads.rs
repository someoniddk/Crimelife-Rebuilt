//! The streets of the town, for traffic.
//!
//! The original steers its cars with turn markers on the map. Some of them
//! miss, and the car drives off through the trees and out of town. The same
//! streets are a small graph here, so every car always has a way to go.

use bevy::math::Vec2;
use rand::Rng;

use crate::cities::{City, TORINA_CORNER};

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

/// Corners of Torina City, whose numbers begin here.
const TORINA: usize = CROSSINGS.len() + BENDS.len();
const TORINA_CORNERS: [Vec2; 41] = [
    // 0: the northern side of the boulevard, and 5: the southern one
    Vec2::new(2640.0, 770.0),
    Vec2::new(5180.0, 770.0),
    Vec2::new(8110.0, 770.0),
    Vec2::new(14700.0, 780.0),
    Vec2::new(15360.0, 940.0),
    Vec2::new(2640.0, 1150.0),
    Vec2::new(5180.0, 1150.0),
    Vec2::new(8110.0, 1150.0),
    Vec2::new(14700.0, 1120.0),
    // 9: between the shops and the houses
    Vec2::new(2640.0, 2050.0),
    Vec2::new(4040.0, 2050.0),
    Vec2::new(5180.0, 2050.0),
    Vec2::new(6465.0, 2050.0),
    Vec2::new(7550.0, 2050.0),
    // 14: the old road behind the garages
    Vec2::new(8110.0, 2820.0),
    Vec2::new(7550.0, 2820.0),
    // 16: between the two squares
    Vec2::new(6465.0, 3325.0),
    Vec2::new(7550.0, 3325.0),
    // 18
    Vec2::new(2640.0, 3970.0),
    Vec2::new(3650.0, 3970.0),
    Vec2::new(4040.0, 3970.0),
    Vec2::new(5180.0, 3970.0),
    Vec2::new(6465.0, 3970.0),
    // 23: in front of the hospital
    Vec2::new(5180.0, 4540.0),
    Vec2::new(6465.0, 4540.0),
    Vec2::new(7550.0, 4540.0),
    // 26: the road to the south
    Vec2::new(3650.0, 4640.0),
    Vec2::new(3560.0, 5700.0),
    Vec2::new(3535.0, 6500.0),
    Vec2::new(3590.0, 7300.0),
    Vec2::new(3610.0, 8700.0),
    Vec2::new(3630.0, 10900.0),
    Vec2::new(3660.0, 12600.0),
    Vec2::new(3700.0, 13400.0),
    Vec2::new(3900.0, 13840.0),
    // 35: the island in the east
    Vec2::new(17080.0, 900.0),
    Vec2::new(17280.0, 1150.0),
    Vec2::new(17280.0, 2560.0),
    Vec2::new(16350.0, 2560.0),
    Vec2::new(15360.0, 2560.0),
    Vec2::new(17280.0, 3440.0),
];
const TORINA_STREETS: &[(usize, usize)] = &[
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (5, 6),
    (6, 7),
    (7, 8),
    (8, 4),
    (0, 5),
    (1, 6),
    (2, 7),
    (5, 9),
    (6, 11),
    (9, 10),
    (10, 11),
    (11, 12),
    (12, 13),
    (7, 14),
    (14, 15),
    (13, 15),
    (15, 17),
    (12, 16),
    (16, 17),
    (9, 18),
    (10, 20),
    (11, 21),
    (16, 22),
    (17, 25),
    (18, 19),
    (19, 20),
    (20, 21),
    (21, 22),
    (21, 23),
    (22, 24),
    (23, 24),
    (24, 25),
    (19, 26),
    (26, 27),
    (27, 28),
    (28, 29),
    (29, 30),
    (30, 31),
    (31, 32),
    (32, 33),
    (33, 34),
    (4, 35),
    (35, 36),
    (36, 37),
    (37, 38),
    (38, 39),
    (39, 4),
    (37, 40),
];

fn corner(index: usize) -> Vec2 {
    if index < CROSSINGS.len() {
        CROSSINGS[index]
    } else if index < TORINA {
        BENDS[index - CROSSINGS.len()]
    } else {
        TORINA_CORNER + TORINA_CORNERS[index - TORINA]
    }
}

/// The two ends of each street.
fn streets(city: City) -> impl Iterator<Item = (usize, usize)> {
    let (streets, first) = match city {
        City::Seaside => (STREETS, 0),
        City::Torina => (TORINA_STREETS, TORINA),
    };
    streets.iter().map(move |&(a, b)| (first + a, first + b))
}

/// One direction of one street. Cars keep to the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    from: usize,
    to: usize,
}

impl Lane {
    pub fn all(city: City) -> impl Iterator<Item = Lane> {
        streets(city).flat_map(|(a, b)| [Lane { from: a, to: b }, Lane { from: b, to: a }])
    }

    fn city(self) -> City {
        if self.from < TORINA { City::Seaside } else { City::Torina }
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
        Lane::all(City::at(position))
            .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
            .expect("the town has streets")
    }

    /// Any lane of a town, long streets more often than short ones.
    pub fn pick(city: City, rng: &mut impl Rng) -> Lane {
        let total: f32 = Lane::all(city).map(Lane::length).sum();
        let mut left = rng.gen_range(0.0..total);
        Lane::all(city)
            .find(|lane| {
                left -= lane.length();
                left <= 0.0
            })
            .or_else(|| Lane::all(city).next())
            .expect("the town has streets")
    }

    /// The street that leads to `target` by the shortest way.
    pub fn next_towards(self, target: Vec2) -> Lane {
        self.next_by(target, |_, _| 1.0)
    }

    /// The same for the cars of one squad: each finds some streets longer than
    /// they are, so that they come from different sides.
    pub fn next_for(self, target: Vec2, squad: usize) -> Lane {
        self.next_by(target, |from, to| {
            if (from.min(to) * 7 + from.max(to) * 3) % 3 == squad % 3 { 1.0 } else { 1.6 }
        })
    }

    fn next_by(self, target: Vec2, dear: impl Fn(usize, usize) -> f32) -> Lane {
        let long = |lane: &Lane| lane.length() * dear(lane.from, lane.to);
        let goal = Lane::nearest(target, self.direction());
        let city = self.city();
        let count = TORINA + TORINA_CORNERS.len();
        let mut cost: Vec<f32> = vec![f32::INFINITY; count];
        for end in [goal.from, goal.to] {
            cost[end] = corner(end).distance(target);
        }
        for _ in 0..count {
            for lane in Lane::all(city) {
                cost[lane.from] = cost[lane.from].min(cost[lane.to] + long(&lane));
            }
        }
        Lane::all(city)
            .filter(|lane| lane.from == self.to)
            .min_by(|a, b| {
                let total = |lane: &Lane| {
                    // The last street is left somewhere in the middle.
                    let reaches = [(goal.from, goal.to), (goal.to, goal.from)]
                        .contains(&(lane.from, lane.to));
                    if reaches {
                        corner(lane.from).distance(target)
                    } else {
                        long(lane) + cost[lane.to]
                    }
                };
                total(a).total_cmp(&total(b))
            })
            .expect("every street ends at a crossing")
    }

    /// Any street leading on; turning round only at a dead end.
    pub fn next(self, rng: &mut impl Rng) -> Lane {
        let onward: Vec<Lane> = Lane::all(self.city())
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
    streets(City::at(position))
        .map(|(a, b)| {
            let (a, b) = (corner(a), corner(b));
            let part = (position - a).dot(b - a) / a.distance_squared(b);
            a.lerp(b, part.clamp(0.0, 1.0)).distance(position)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Share of places in the lanes of a town that pass a check, for the maps.
#[cfg(test)]
pub fn share_on_asphalt(city: City, check: impl Fn(Vec2) -> bool) -> f32 {
    let places: Vec<Vec2> = Lane::all(city)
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
        let mut world = town_collision();
        world.torina = Some(crate::torina::Town::read().unwrap().plan);
        for lane in City::ALL.into_iter().flat_map(Lane::all) {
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
        let torina = TORINA_CORNER + Vec2::new(17280.0, 2000.0);
        for target in [Vec2::new(7470.0, 5200.0), Vec2::new(4000.0, 8352.0), torina] {
            for start in Lane::all(City::at(target)) {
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
        for lane in City::ALL.into_iter().flat_map(Lane::all) {
            assert_eq!(lane.next(&mut rng).from, lane.to);
        }
        let lane = Lane::nearest(Vec2::new(4000.0, 2180.0), 0.0);
        assert_eq!(lane, Lane { from: 4, to: 5 });
    }
}
