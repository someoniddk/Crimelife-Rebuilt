//! How people find their way: around walls and parked cars to one goal, and
//! past each other. The original only looks a few steps ahead,
//! `mp_potential_step`; who stands behind a long wall never gets around it.

use bevy::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::physics::{direction_vector, vector_direction};
use crate::player::{blocked_at, BODIES};
use crate::vehicles::Vehicle;
use crate::world::CollisionWorld;

/// Half the width of a person.
pub const WIDTH: f32 = 5.0;
/// Edge of a square of the map of ways.
const CELL: f32 = 12.0;
/// Squares from the goal to each side; people further away have vanished.
const REACH: i32 = 94;
const SIDE: i32 = 2 * REACH + 1;
/// Fewer squares than this around the goal, and it is closed off.
const CLOSED_IN: usize = 120;
/// Where others are on their way already it is this many times as far, up to
/// so many squares to each side of theirs, but not so close to the goal.
const DEAR: u32 = 3;
const BESIDE_THEM: i32 = 9;
const ALL_MEET: f32 = 170.0;
/// Steps until the ways are looked for again if the player stays there.
const LATE: u32 = 30;
/// The squares of the way, counted from the walker, to which a short cut is
/// tried.
const CUTS: [usize; 7] = [1, 2, 3, 5, 8, 12, 17];
/// Straight to the goal only from this close, otherwise from square to square.
const STRAIGHT: f32 = 250.0;
/// Steps until a walker looks where to go next.
const KEEP: u32 = 5;
/// The player may move this far until a map is of no use.
const FAR: f32 = 160.0;
const UNREACHED: u32 = u32::MAX;

const WAYS: [(IVec2, u32); 8] = [
    (IVec2::new(1, 0), 10),
    (IVec2::new(-1, 0), 10),
    (IVec2::new(0, 1), 10),
    (IVec2::new(0, -1), 10),
    (IVec2::new(1, 1), 14),
    (IVec2::new(1, -1), 14),
    (IVec2::new(-1, 1), 14),
    (IVec2::new(-1, -1), 14),
];

/// What a person cannot walk through.
pub struct Around<'a> {
    pub world: &'a CollisionWorld,
    pub cars: &'a [&'a Vehicle],
    pub people: &'a [(Entity, Vec2)],
    /// Who is walking.
    pub me: Entity,
}

impl Around<'_> {
    /// Something stands in the way of a step from `here` to `to`.
    pub fn blocked(&self, here: Vec2, to: Vec2) -> bool {
        no_room(self.world, to, 1.0) || self.taken(here, to)
    }

    /// A wall or a car stands at `to`; people make room.
    pub fn walled(&self, here: Vec2, to: Vec2) -> bool {
        no_room(self.world, to, 1.0) || self.parked(here, to)
    }

    /// By a car or a person. Whoever is in it already may get out.
    fn taken(&self, here: Vec2, to: Vec2) -> bool {
        self.somebody(here, to) || self.parked(here, to)
    }

    fn parked(&self, here: Vec2, to: Vec2) -> bool {
        self.cars
            .iter()
            .any(|car| car.covers(to, WIDTH + 1.0) && !car.covers(here, WIDTH + 1.0))
    }

    /// Which way to go with this speed to get to `to`, a piece of `Ways` or,
    /// without one, just the direction.
    pub fn heading(&self, here: Vec2, to: Vec2, speed: f32, on_way: bool) -> f32 {
        let wanted = vector_direction(to - here);
        // What is behind the next corner does not matter yet.
        let distance = to.distance(here).clamp(speed, 14.0);
        let thirds = |way: Vec2, blocked: &dyn Fn(Vec2) -> bool| {
            (1..=3).any(|third| blocked(here + way * distance * third as f32 / 3.0))
        };
        let step_fits = |way: Vec2| {
            let step = here + way * speed;
            !blocked_at(self.world, step.x, step.y, WIDTH) && !self.somebody(here, step)
        };
        // The way leads around the walls: only the next step counts.
        let way = direction_vector(wanted);
        if on_way
            && step_fits(way)
            && !no_room(self.world, here + way * speed, 1.0)
            && !thirds(way, &|spot| self.taken(here, spot))
        {
            return wanted;
        }
        // `mp_potential_step`: the free direction closest to the wanted one;
        // if there is none, one that allows at least a step.
        let turns = || {
            (0..9).flat_map(|turn| [1.0, -1.0].map(|side| wanted + side * turn as f32 * 20.0))
        };
        turns()
            .find(|heading| {
                let way = direction_vector(*heading);
                step_fits(way) && !thirds(way, &|spot| self.blocked(here, spot))
            })
            .or_else(|| turns().find(|heading| step_fits(direction_vector(*heading))))
            .unwrap_or(wanted)
    }

    pub fn somebody(&self, here: Vec2, to: Vec2) -> bool {
        self.people.iter().any(|(who, at)| {
            let distance = at.distance(to);
            *who != self.me && distance < BODIES && distance < at.distance(here)
        })
    }

    /// Two who stand in each other move apart, this far in one step.
    pub fn apart(&self, here: Vec2) -> Vec2 {
        let mut push = Vec2::ZERO;
        for (who, at) in self.people.iter().filter(|(who, _)| *who != self.me) {
            let distance = at.distance(here);
            if distance < BODIES - 0.1 {
                // On the same spot, they still go two ways.
                let aside = if *who < self.me { Vec2::X } else { Vec2::NEG_X };
                push += (here - *at).normalize_or(aside) * (BODIES - distance).min(1.0) * 0.5;
            }
        }
        push.clamp_length_max(1.0)
    }

    /// The nearest place outside of the wall somebody is stuck in.
    pub fn out_of_wall(&self, here: Vec2) -> Option<Vec2> {
        (1..=20).find_map(|ring| {
            (0..16).find_map(|turn| {
                let way = Vec2::from_angle(turn as f32 * std::f32::consts::TAU / 16.0);
                let spot = here + way * ring as f32 * 6.0;
                (!no_room(self.world, spot, 1.0)).then_some(spot)
            })
        })
    }
}

/// The ways from everywhere around to the one goal all hunters have.
#[derive(Default)]
pub struct Ways {
    map: Map,
    /// The next map, while it is made.
    search: Option<Search>,
    age: u32,
    /// Walls never move, and are looked at once: in the middle of the squares
    /// and halfway between two, with a little more room than people need, as
    /// there may be something in between.
    pub walls: HashMap<IVec2, bool>,
}

/// Length of the way to the goal from each square.
#[derive(Default)]
struct Map {
    goal: Vec2,
    middle: IVec2,
    lengths: Vec<u32>,
    /// Hardly anywhere to go from the goal.
    closed_in: bool,
}

struct Search {
    map: Map,
    /// Squares under cars that stand still.
    closed: Vec<bool>,
    /// Squares near the ways of others.
    dear: Vec<bool>,
    /// What is known of the points around, in halves of a square.
    points: Vec<Option<bool>>,
    next: BinaryHeap<Reverse<(u32, i32, i32)>>,
}

fn cell_of(at: Vec2) -> IVec2 {
    (at / CELL).floor().as_ivec2()
}

fn centre(cell: IVec2) -> Vec2 {
    (cell.as_vec2() + 0.5) * CELL
}

impl Search {
    fn new(
        goal: Vec2,
        world: &CollisionWorld,
        cars: &[&Vehicle],
        taken: &[Vec2],
        walls: &mut HashMap<IVec2, bool>,
    ) -> Self {
        let size = (SIDE * SIDE) as usize;
        let middle = cell_of(goal);
        let mut search = Self {
            map: Map { goal, middle, lengths: vec![UNREACHED; size], closed_in: false },
            closed: vec![false; size],
            dear: vec![false; size],
            points: vec![None; 4 * size],
            next: BinaryHeap::new(),
        };
        // The player may sit in one of them.
        let parked = |car: &&&Vehicle| car.motion.speed() <= 2.0 && !car.covers(goal, 0.0);
        for car in cars.iter().filter(parked) {
            let reach = ((car.half.length() + WIDTH) / CELL).ceil() as i32;
            let around = cell_of(car.position);
            for cell in (-reach..=reach)
                .flat_map(|x| (-reach..=reach).map(move |y| around + IVec2::new(x, y)))
            {
                let at = centre(cell);
                if car.covers(at, WIDTH + 1.0) {
                    if let Some(slot) = search.map.slot(cell) {
                        search.closed[slot] = true;
                    }
                }
            }
        }
        for at in taken.iter().filter(|at| at.distance(goal) > ALL_MEET) {
            for x in -BESIDE_THEM..=BESIDE_THEM {
                for y in -BESIDE_THEM..=BESIDE_THEM {
                    if let Some(slot) = search.map.slot(cell_of(*at) + IVec2::new(x, y)) {
                        search.dear[slot] = true;
                    }
                }
            }
        }
        // The player may lean on a wall whose square is taken.
        for cell in near(middle).filter(|cell| centre(*cell).distance(goal) < 2.0 * CELL) {
            if search.free(cell, IVec2::ZERO, world, walls) && beside(world, centre(cell), goal) {
                let length = (centre(cell).distance(goal) / CELL * 10.0) as u32;
                search.reach(cell, length);
            }
        }
        search
    }

    fn reach(&mut self, cell: IVec2, length: u32) {
        if let Some(slot) = self.map.slot(cell) {
            self.map.lengths[slot] = length;
            self.next.push(Reverse((length, cell.x, cell.y)));
        }
    }

    /// One can stand there and get there `way`.
    fn free(
        &mut self,
        cell: IVec2,
        way: IVec2,
        world: &CollisionWorld,
        walls: &mut HashMap<IVec2, bool>,
    ) -> bool {
        if self.map.slot(cell).is_none_or(|slot| self.closed[slot]) {
            return false;
        }
        let corner = (self.map.middle - REACH) * 2;
        [cell * 2 + 1, cell * 2 + 1 - way].into_iter().all(|point| {
            let at = point - corner;
            *self.points[(at.y * 2 * SIDE + at.x) as usize].get_or_insert_with(|| {
                !*walls
                    .entry(point)
                    .or_insert_with(|| no_room(world, point.as_vec2() * (CELL / 2.0), 2.0))
            })
        })
    }

    /// Dijkstra's algorithm, from the goal outwards. True when all is done.
    fn go_on(
        &mut self,
        squares: usize,
        world: &CollisionWorld,
        walls: &mut HashMap<IVec2, bool>,
    ) -> bool {
        for _ in 0..squares {
            let Some(Reverse((length, x, y))) = self.next.pop() else { return true };
            let cell = IVec2::new(x, y);
            if length > self.map.length(cell) {
                continue;
            }
            for (way, cost) in WAYS {
                let to = cell + way;
                let dear = self.map.slot(to).is_some_and(|slot| self.dear[slot]);
                let longer = length + if dear { cost * DEAR } else { cost };
                if longer >= self.map.length(to) || !self.free(to, way, world, walls) {
                    continue;
                }
                // Not across the corner of a wall.
                let straight = way.x == 0 || way.y == 0;
                if straight
                    || self.free(cell + IVec2::new(way.x, 0), IVec2::ZERO, world, walls)
                        && self.free(cell + IVec2::new(0, way.y), IVec2::ZERO, world, walls)
                {
                    self.reach(to, longer);
                }
            }
        }
        self.next.is_empty()
    }
}

impl Map {
    fn slot(&self, cell: IVec2) -> Option<usize> {
        let at = cell - self.middle + REACH;
        let inside = at.min_element() >= 0 && at.max_element() < SIDE;
        inside.then_some((at.y * SIDE + at.x) as usize)
    }

    fn length(&self, cell: IVec2) -> u32 {
        // Until the first search is done there are no lengths at all.
        self.slot(cell).and_then(|slot| self.lengths.get(slot).copied()).unwrap_or(UNREACHED)
    }
}

impl Ways {
    /// Once in every step in which somebody hunts.
    /// `taken` are places on the ways of others, and `squares` is how much of
    /// the map is looked at, so that the game never waits for all of it.
    pub fn renew(
        &mut self,
        goal: Vec2,
        world: &CollisionWorld,
        cars: &[&Vehicle],
        taken: &[Vec2],
        squares: usize,
    ) {
        self.age += 1;
        // Far away from there all of it is worth nothing.
        if self.search.as_ref().is_some_and(|search| search.map.goal.distance(goal) > FAR) {
            self.search = None;
        }
        let due = self.map.lengths.is_empty()
            || self.age >= LATE
            || goal.distance(self.map.goal) > CELL;
        if self.search.is_none() && due {
            self.age = 0;
            self.search = Some(Search::new(goal, world, cars, taken, &mut self.walls));
        }
        if let Some(search) = &mut self.search {
            if search.go_on(squares, world, &mut self.walls) {
                self.map = self.search.take().map(|search| search.map).unwrap_or_default();
                let reached = self.map.lengths.iter().filter(|length| **length != UNREACHED);
                self.map.closed_in = reached.take(CLOSED_IN).count() < CLOSED_IN;
            }
        }
    }

    /// Nobody gets to the goal on foot.
    pub fn boxed(&self) -> bool {
        self.map.closed_in
    }

    /// The ways to there are all known.
    pub fn knows(&self, goal: Vec2) -> bool {
        self.search.is_none() && !self.map.lengths.is_empty() && self.map.goal == goal
    }

    /// Some places on the way from there to the goal.
    pub fn route(&self, from: Vec2) -> Vec<Vec2> {
        let start = cell_of(from);
        let Some(mut cell) = near(start)
            .filter(|cell| self.length(*cell) != UNREACHED)
            .min_by_key(|cell| cell.distance_squared(start))
        else {
            return Vec::new();
        };
        let mut route = Vec::new();
        for number in 0..4 * REACH {
            if number % 6 == 0 {
                route.push(centre(cell));
            }
            let best = WAYS.into_iter().map(|(way, _)| cell + way).min_by_key(|to| self.length(*to));
            match best.filter(|to| self.length(*to) < self.length(cell)) {
                Some(to) => cell = to,
                None => break,
            }
        }
        route
    }

    fn length(&self, cell: IVec2) -> u32 {
        self.map.length(cell)
    }

    /// All at once.
    #[cfg(test)]
    pub fn find(&mut self, goal: Vec2, world: &CollisionWorld, cars: &[&Vehicle]) {
        (self.search, self.age) = (None, LATE);
        self.renew(goal, world, cars, &[], 3000);
        while self.search.is_some() {
            self.renew(goal, world, cars, &[], 3000);
        }
    }

    /// Nothing but open ground between two places.
    fn open(&self, world: &CollisionWorld, from: Vec2, to: Vec2) -> bool {
        let pieces = (from.distance(to) / 3.0).ceil().max(1.0) as u32;
        let line = |every: usize| {
            (1..=pieces)
                .step_by(every)
                .map(move |piece| from.lerp(to, piece as f32 / pieces as f32))
        };
        // The squares are known already, the walls themselves take longer.
        line(4).all(|at| at.distance(from) < CELL || self.length(cell_of(at)) != UNREACHED)
            && line(1).all(|at| !no_room(world, at, 1.0))
    }

    /// Where to walk next to get to the goal; `None` if there is no way.
    fn next(&self, world: &CollisionWorld, from: Vec2, goal: Vec2) -> Option<Vec2> {
        if self.map.lengths.is_empty() || goal.distance(self.map.goal) > FAR {
            return None;
        }
        let start = cell_of(from);
        let mut cell = if self.length(start) != UNREACHED {
            start
        } else {
            near(start)
                .filter(|cell| self.length(*cell) != UNREACHED && beside(world, from, centre(*cell)))
                .min_by(|a, b| centre(*a).distance(from).total_cmp(&centre(*b).distance(from)))?
        };
        if from.distance(goal) < STRAIGHT && self.open(world, from, goal) {
            return Some(goal);
        }
        let mut target = None;
        let mut first = centre(cell);
        for number in 1..=CUTS[CUTS.len() - 1] {
            let best = WAYS
                .into_iter()
                .map(|(way, cost)| (self.length(cell + way).saturating_add(cost), cell + way))
                .filter(|(_, to)| self.length(*to) < self.length(cell))
                .min_by_key(|(length, _)| *length);
            match best {
                Some((_, to)) => cell = to,
                None => break,
            }
            if number == 1 {
                // Already on the line from this square to the next one.
                let line = centre(cell) - first;
                let part = ((from - first).dot(line) / line.length_squared()).clamp(0.0, 1.0);
                if (first + line * part).distance(from) < 3.0 {
                    first = centre(cell);
                }
            }
            if CUTS.contains(&number) {
                if self.open(world, from, centre(cell)) {
                    target = Some(centre(cell));
                } else if target.is_some() {
                    break;
                }
            }
        }
        // Around a tight corner from square to square.
        Some(target.unwrap_or(first))
    }
}

/// The next piece of the way of one walker.
#[derive(Clone, Copy, Default)]
pub struct Waypoint {
    to: Option<Vec2>,
    steps: u32,
}

impl Waypoint {
    /// Where to walk in this step to get to the goal; `None` without a way.
    pub fn follow(
        &mut self,
        ways: &Ways,
        world: &CollisionWorld,
        from: Vec2,
        goal: Vec2,
    ) -> Option<Vec2> {
        self.steps = self.steps.saturating_sub(1);
        if self.steps == 0 || self.to.is_some_and(|to| to.distance(from) < 4.0) {
            (self.to, self.steps) = (ways.next(world, from, goal), KEEP);
        }
        self.to
    }
}

/// Whether a wall reaches this close to a person. `blocked_at` looks at eight
/// points around, and a thin fence may end between those of the larger circle.
fn no_room(world: &CollisionWorld, at: Vec2, more: f32) -> bool {
    blocked_at(world, at.x, at.y, WIDTH) || blocked_at(world, at.x, at.y, WIDTH + more)
}

/// No fence between two places close to each other, however thin.
fn beside(world: &CollisionWorld, from: Vec2, to: Vec2) -> bool {
    let pieces = from.distance(to).ceil().max(1.0) as u32;
    (0..=pieces).all(|piece| {
        let at = from.lerp(to, piece as f32 / pieces as f32);
        !world.blocked(at.x, at.y)
    })
}

/// A square and those around it.
fn near(cell: IVec2) -> impl Iterator<Item = IVec2> {
    (-2..=2).flat_map(move |x| (-2..=2).map(move |y| cell + IVec2::new(x, y)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::Rng;

    /// From everywhere in both towns people get to a goal some streets away,
    /// if there is a way, and never set foot in a wall.
    /// The empty map lies around the corner of the town, where people walk too.
    #[test]
    fn there_is_no_way_before_the_first_search() {
        assert!(Ways::default().route(Vec2::new(1400.0, 1300.0)).is_empty());
    }

    #[test]
    fn people_find_their_way_around_every_wall() {
        let mut rng = rand::thread_rng();
        for (world, goals) in [
            (
                crate::world::town_collision(),
                vec![
                    Vec2::new(3872.0, 6400.0),
                    Vec2::new(5990.0, 1456.0),
                    Vec2::new(5930.0, 3760.0),
                    Vec2::new(4650.0, 5900.0),
                    Vec2::new(8080.0, 4760.0),
                ],
            ),
            (
                crate::torina::collision(),
                vec![crate::arrival::home().0, crate::cities::City::Torina.hospital_door().0],
            ),
        ] {
            let me = Entity::PLACEHOLDER;
            let around = Around { world: &world, cars: &[], people: &[], me };
            let mut ways = Ways::default();
            for goal in goals {
                ways.find(goal, &world, &[]);
                let mut walkers = 0;
                let mut lost = Vec::new();
                while walkers < 30 {
                    let mut at = goal
                        + direction_vector(rng.gen_range(0.0..360.0)) * rng.gen_range(100.0..900.0);
                    let free = !no_room(&world, at, 1.0);
                    if !free || ways.length(cell_of(at)) == UNREACHED {
                        continue;
                    }
                    walkers += 1;
                    let start = at;
                    let mut waypoint = Waypoint::default();
                    let arrived = (0..3000).any(|_| {
                        let to = waypoint.follow(&ways, &world, at, goal).expect("a way");
                        let heading = around.heading(at, to, 2.0, true);
                        let step = at + direction_vector(heading) * 2.0;
                        if !blocked_at(&world, step.x, step.y, WIDTH) {
                            at = step;
                        }
                        at.distance(goal) < 40.0
                    });
                    if !arrived {
                        lost.push((start, at));
                    }
                }
                assert!(lost.is_empty(), "to {goal}: {lost:?}");
            }
        }
    }

    /// Fast enough to do it in between.
    #[test]
    fn the_ways_are_found_quickly() {
        for (world, goal) in [
            (crate::world::town_collision(), Vec2::new(3872.0, 6400.0)),
            (crate::torina::collision(), crate::arrival::home().0),
        ] {
            let mut ways = Ways::default();
            let mut timed = |goal: Vec2, times: u32| {
                let start = std::time::Instant::now();
                for _ in 0..times {
                    ways.find(goal, &world, &[]);
                }
                start.elapsed() / times
            };
            let (first, again) = (timed(goal, 1), timed(goal, 20));
            println!("WAYS first {first:?}, then {again:?}");
            // And never all of it in one step.
            let mut ways = Ways::default();
            let mut longest = std::time::Duration::ZERO;
            let steps = (1..1000).find(|_| {
                let start = std::time::Instant::now();
                ways.renew(goal, &world, &[], &[], 3000);
                longest = longest.max(start.elapsed());
                ways.search.is_none()
            });
            println!("WAYS {steps:?} steps, longest {longest:?}");
            assert!(steps.is_some_and(|steps| steps < 30));
        }
    }

    /// Cars that stand in a gap close it, and those at the goal do not.
    #[test]
    fn the_way_leads_around_parked_cars() {
        let world = crate::world::town_collision();
        let goal = Vec2::new(3872.0, 6400.0);
        let me = Entity::PLACEHOLDER;
        let car = |at: Vec2| crate::vehicles::parked(&crate::vehicles::TANK, at, 90.0);
        // One the player sits in, and three in a row in the street.
        let cars: Vec<Vehicle> = [(0.0, 0.0), (200.0, -40.0), (200.0, 0.0), (200.0, 40.0)]
            .map(|(x, y)| car(goal + Vec2::new(x, y)))
            .into();
        let cars: Vec<&Vehicle> = cars.iter().collect();
        let mut ways = Ways::default();
        ways.find(goal, &world, &cars);
        let around = Around { world: &world, cars: &cars, people: &[], me };
        let mut at = goal + Vec2::new(330.0, 0.0);
        let mut waypoint = Waypoint::default();
        for _ in 0..1000 {
            let to = waypoint.follow(&ways, &world, at, goal).expect("a way");
            at += direction_vector(around.heading(at, to, 2.0, true)) * 2.0;
            assert!(!cars.iter().any(|car| car.covers(at, WIDTH)) || at.distance(goal) < 90.0);
            if at.distance(goal) < 85.0 {
                return;
            }
        }
        panic!("still at {at}");
    }

    #[test]
    fn nobody_walks_through_anybody() {
        let mut app = App::new();
        let [a, b] = [(); 2].map(|_| app.world_mut().spawn_empty().id());
        let world = CollisionWorld::default();
        let people = [(a, Vec2::new(-30000.0, 500.0)), (b, Vec2::new(-29980.0, 500.0))];
        let around = Around { world: &world, cars: &[], people: &people, me: a };
        let here = people[0].1;
        assert!(around.somebody(here, here + Vec2::X * 10.0));
        assert!(!around.somebody(here, here - Vec2::X * 10.0));
        // Who stands in somebody else may leave.
        let inside = people[1].1 - Vec2::X * 5.0;
        assert!(!around.somebody(inside, inside - Vec2::X * 2.0));
        assert!(around.apart(inside).x < 0.0 && around.apart(here) == Vec2::ZERO);
        let same = [(a, here), (b, here)];
        let push = [a, b].map(|me| Around { people: &same, me, ..around }.apart(here));
        assert!(push[0] == -push[1] && push[0] != Vec2::ZERO);
    }
}
