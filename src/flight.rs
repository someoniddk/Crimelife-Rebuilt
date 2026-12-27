//! The helicopter, as `object7457heli1` flies it. Crimelife 3 has the
//! helicopter but never puts it in a room; here it stands in both towns.

use bevy::prelude::*;
use rand::Rng;

use crate::physics::direction_vector;
use crate::vehicles::Vehicle;
use crate::world::CollisionWorld;

/// `speed` with the forward key held, and how much it gains a step.
const TOP_SPEED: f32 = 17.0;
const GAIN: f32 = 0.3;
/// The back key slows it down this much a step, then backs it up.
const BRAKE: f32 = 0.7;
const BACKING: f32 = 0.35;
const TOP_BACKING: f32 = 6.0;
/// GameMaker's `friction`.
const FRICTION: f32 = 0.2;
const TURN: f32 = 4.0;
/// The nose and the lean move 4 a step up to 18, and go back 2.
const TILT: f32 = 4.0;
const MOST_TILT: f32 = 18.0;
const SETTLE: f32 = 2.0;
/// Up or down a step.
const CLIMB: f32 = 4.0;
/// `autoheightgain`: steps of lifting off by itself, 3 up each.
pub const LIFT_STEPS: u32 = 40;
const LIFT: f32 = 3.0;
/// Below this it flies into anything that blocks, whatever its height
/// (`object25` stops it below `z = 40`).
const LOWEST_ROOF: f32 = 40.0;
/// A hit faster than this dents it.
pub const DENTING: f32 = 5.0;
/// Flown into a building faster than this, it blows up at once (the user's
/// wish; the original only stops it).
pub const CRASHING: f32 = 8.0;
/// One gets out once it is lower than this.
pub const LANDED: f32 = 2.0;
/// With nobody at the stick, the rotor loses this much of its turn a step:
/// from the fastest, it stops in about two seconds.
const SPIN_DOWN: f32 = 0.5;

/// What the helicopter does, besides where it is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flight {
    /// `speed`, along the nose; negative while backing.
    pub speed: f32,
    /// `autoheightgain`
    pub lift: u32,
    /// `y_rot`: the nose dips going forward.
    pub pitch: f32,
    /// `x_rot`: it leans into a turn.
    pub roll: f32,
    /// `elicdir`: how far the rotor turns this step. The original draws the
    /// rotor at this angle, so it only shivers; here the turns add up.
    pub spin: f32,
    /// How far the rotor has turned round, in degrees.
    pub rotor: f32,
}

impl Flight {
    /// The rotor goes on round by this step's turn.
    fn turn_rotor(&mut self) {
        self.rotor = (self.rotor + self.spin).rem_euclid(360.0);
    }
}

/// The keys that fly it.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlightKeys {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub climb: bool,
    pub descend: bool,
}

/// How high what stands at a point reaches, for a helicopter; 0 where it is
/// open.
pub fn roof(world: &CollisionWorld, point: Vec2) -> f32 {
    if world.solid(point.x, point.y) {
        world.height_at(point).max(LOWEST_ROOF)
    } else {
        0.0
    }
}

/// The highest roof under the helicopter.
fn floor(world: &CollisionWorld, vehicle: &Vehicle, position: Vec2) -> f32 {
    vehicle
        .outline(position, vehicle.motion.heading)
        .into_iter()
        .map(|point| roof(world, point))
        .fold(0.0, f32::max)
}

/// Whether it would hit something at a place.
fn strikes(world: &CollisionWorld, vehicle: &Vehicle, position: Vec2) -> bool {
    vehicle.altitude < floor(world, vehicle, position)
}

/// What it flew into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub speed: f32,
    /// Something that can be seen and is as high as this, not the edge of the
    /// town or the air over a low fence.
    wall: bool,
}

impl Hit {
    pub fn crashes(&self) -> bool {
        self.wall && self.speed > CRASHING
    }
}

/// One step of flying with the player at the stick.
pub fn fly(vehicle: &mut Vehicle, keys: FlightKeys, world: &CollisionWorld) -> Option<Hit> {
    let mut rng = rand::thread_rng();
    let flight = &mut vehicle.flight;
    flight.spin = 24.0 + rng.gen_range(0.0..12.0);
    flight.turn_rotor();
    // The body settles, in the step event.
    if flight.pitch > 0.0 && !keys.back {
        flight.pitch = (flight.pitch - SETTLE).max(0.0);
    }
    if flight.pitch < 0.0 && !keys.forward {
        flight.pitch = (flight.pitch + SETTLE).min(0.0);
    }
    if flight.roll < 0.0 && !keys.left {
        flight.roll = (flight.roll + SETTLE).min(0.0);
    }
    if flight.roll > 0.0 && !keys.right {
        flight.roll = (flight.roll - SETTLE).max(0.0);
    }

    // The keys, which do nothing while it lifts off. GameMaker runs them before
    // the step event, which counts the lift down.
    let mut heading = vehicle.motion.heading;
    if flight.lift == 0 {
        if keys.forward {
            flight.speed = (flight.speed + GAIN).min(TOP_SPEED);
            if flight.speed > 2.0 && flight.pitch > -MOST_TILT {
                flight.pitch -= TILT;
            }
        }
        if keys.back {
            if flight.speed > 0.0 {
                flight.speed -= BRAKE;
            }
            if flight.speed < 1.0 {
                flight.speed = (flight.speed - BACKING).max(-TOP_BACKING);
            }
            if flight.speed > 1.0 && flight.pitch < MOST_TILT {
                flight.pitch += TILT;
            }
        }
        // Backing turns the other way. Hovering, it turns on the spot.
        let way = if flight.speed < 0.0 { -1.0 } else { 1.0 };
        if keys.left {
            heading += TURN * way;
            if flight.roll > -MOST_TILT {
                flight.roll -= TILT;
            }
        }
        if keys.right {
            heading -= TURN * way;
            if flight.roll < MOST_TILT {
                flight.roll += TILT;
            }
        }
        if keys.climb {
            vehicle.altitude += CLIMB;
        }
    }
    let flight = &mut vehicle.flight;
    if flight.lift > 0 {
        flight.lift -= 1;
        vehicle.altitude += LIFT;
    }
    // Friction, as GameMaker applies it after the events.
    flight.speed = if flight.speed > 0.0 {
        (flight.speed - FRICTION).max(0.0)
    } else {
        (flight.speed + FRICTION).min(0.0)
    };
    let speed = flight.speed;
    vehicle.motion.pitch = vehicle.flight.pitch;
    vehicle.motion.roll = vehicle.flight.roll;

    // It turns only where it then still fits.
    let old = vehicle.motion.heading;
    vehicle.motion.heading = heading.rem_euclid(360.0);
    if strikes(world, vehicle, vehicle.position) && !strikes_with(world, vehicle, old) {
        vehicle.motion.heading = old;
    }
    if keys.descend && vehicle.flight.lift == 0 && vehicle.altitude > 0.0 {
        let lowest = floor(world, vehicle, vehicle.position);
        vehicle.altitude = (vehicle.altitude - CLIMB).max(lowest.min(vehicle.altitude)).max(0.0);
    }

    // Move in pieces no longer than 4, and stop at whatever is in the way.
    let velocity = direction_vector(vehicle.motion.heading) * speed;
    vehicle.motion.velocity = velocity;
    let pieces = (speed.abs() / 4.0).ceil().max(1.0);
    let already = strikes(world, vehicle, vehicle.position);
    for _ in 0..pieces as u32 {
        let next = vehicle.position + velocity / pieces;
        if strikes(world, vehicle, next) && !already {
            vehicle.flight.speed = 0.0;
            vehicle.motion.velocity = Vec2::ZERO;
            let wall = vehicle.outline(next, vehicle.motion.heading).into_iter().any(|point| {
                world.solid(point.x, point.y) && world.height_at(point) > vehicle.altitude
            });
            return Some(Hit { speed: speed.abs(), wall });
        }
        vehicle.position = next;
    }
    None
}

fn strikes_with(world: &CollisionWorld, vehicle: &mut Vehicle, heading: f32) -> bool {
    let now = vehicle.motion.heading;
    vehicle.motion.heading = heading;
    let hit = strikes(world, vehicle, vehicle.position);
    vehicle.motion.heading = now;
    hit
}

/// Left alone in the air, as when its pilot is gone, it comes down.
pub fn settle(vehicle: &mut Vehicle, world: &CollisionWorld) {
    let flight = &mut vehicle.flight;
    flight.lift = 0;
    flight.speed = 0.0;
    flight.pitch = 0.0;
    flight.roll = 0.0;
    flight.spin = (flight.spin - SPIN_DOWN).max(0.0);
    flight.turn_rotor();
    vehicle.motion.velocity = Vec2::ZERO;
    vehicle.motion.pitch = 0.0;
    vehicle.motion.roll = 0.0;
    let lowest = floor(world, vehicle, vehicle.position);
    vehicle.altitude = (vehicle.altitude - CLIMB).max(lowest.min(vehicle.altitude)).max(0.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::{parked, HELICOPTER};

    fn open() -> (CollisionWorld, Vehicle) {
        let world = crate::world::town_collision();
        let mut heli = parked(&HELICOPTER, Vec2::new(4200.0, 6500.0), 0.0);
        heli.flight.lift = LIFT_STEPS;
        (world, heli)
    }

    fn steps(world: &CollisionWorld, heli: &mut Vehicle, keys: FlightKeys, count: u32) {
        for _ in 0..count {
            fly(heli, keys, world);
        }
    }

    #[test]
    fn the_rotor_turns_round() {
        let (world, mut heli) = open();
        let mut turned = 0.0;
        for _ in 0..30 {
            let before = heli.flight.rotor;
            fly(&mut heli, FlightKeys::default(), &world);
            let step = (heli.flight.rotor - before).rem_euclid(360.0);
            assert!((24.0..36.0).contains(&step), "{step}");
            assert!((0.0..360.0).contains(&heli.flight.rotor));
            turned += step;
        }
        // Two and a half times round, or more, in a second.
        assert!(turned >= 720.0, "{turned}");
    }

    #[test]
    fn the_rotor_spins_down() {
        let (world, mut heli) = open();
        fly(&mut heli, FlightKeys::default(), &world);
        let mut steps = 0;
        while heli.flight.spin > 0.0 {
            let before = heli.flight.rotor;
            settle(&mut heli, &world);
            assert!(heli.flight.rotor != before || heli.flight.spin == 0.0);
            steps += 1;
            assert!(steps <= 72, "it stops in under two and a half seconds");
        }
        assert!(steps >= 48, "{steps}: it slows down, not all at once");
        let still = heli.flight.rotor;
        settle(&mut heli, &world);
        assert_eq!(heli.flight.rotor, still);
    }

    #[test]
    fn getting_in_lifts_it_120() {
        let (world, mut heli) = open();
        let forward = FlightKeys { forward: true, left: true, ..default() };
        steps(&world, &mut heli, forward, LIFT_STEPS);
        assert_eq!(heli.altitude, 120.0);
        assert_eq!(heli.flight.speed, 0.0, "no orders while it lifts off");
        assert_eq!(heli.motion.heading, 0.0);
        assert_eq!(heli.position, Vec2::new(4200.0, 6500.0));
    }

    #[test]
    fn it_tops_out_at_17() {
        let (world, mut heli) = open();
        steps(&world, &mut heli, FlightKeys::default(), LIFT_STEPS);
        heli.altitude = 400.0;
        let forward = FlightKeys { forward: true, ..default() };
        steps(&world, &mut heli, forward, 300);
        // 0.3 more and 0.2 friction a step, and 17 at most before friction.
        assert!((heli.flight.speed - 16.8).abs() < 1e-3, "{}", heli.flight.speed);
        assert_eq!(heli.flight.pitch, -20.0);
        steps(&world, &mut heli, FlightKeys::default(), 10);
        assert_eq!(heli.flight.pitch, 0.0, "the nose comes back up");
    }

    #[test]
    fn it_backs_up_to_6() {
        let (world, mut heli) = open();
        steps(&world, &mut heli, FlightKeys::default(), LIFT_STEPS);
        heli.altitude = 400.0;
        let back = FlightKeys { back: true, ..default() };
        steps(&world, &mut heli, back, 100);
        assert!((heli.flight.speed + 5.8).abs() < 1e-3, "{}", heli.flight.speed);
        assert!(heli.position.x < 4200.0 - 300.0, "it backed away westwards");
    }

    #[test]
    fn a_hovering_helicopter_turns_on_the_spot() {
        let (world, mut heli) = open();
        steps(&world, &mut heli, FlightKeys::default(), LIFT_STEPS);
        let left = FlightKeys { left: true, ..default() };
        steps(&world, &mut heli, left, 10);
        assert_eq!(heli.motion.heading, 40.0);
        assert_eq!(heli.flight.roll, -20.0);
        assert_eq!(heli.position, Vec2::new(4200.0, 6500.0));
    }

    #[test]
    fn walls_stop_it_low_and_not_high() {
        let world = crate::world::town_collision();
        // Find a wall to the east of an open spot.
        let start = Vec2::new(4200.0, 6500.0);
        let wall = (1..400)
            .map(|step| start + Vec2::X * step as f32 * 10.0)
            .find(|at| world.solid(at.x, at.y))
            .expect("a wall to the east");
        for (altitude, stopped) in [(0.0, true), (30.0, true), (roof(&world, wall) + 40.0, false)] {
            let mut heli = parked(&HELICOPTER, start, 0.0);
            heli.altitude = altitude;
            heli.flight.speed = 10.0;
            let mut hit = None;
            for _ in 0..800 {
                hit = hit.or(fly(&mut heli, FlightKeys { forward: true, ..default() }, &world));
                if heli.position.x > wall.x + 200.0 {
                    break;
                }
            }
            assert_eq!(hit.is_some(), stopped, "at {altitude}");
            assert_eq!(heli.position.x < wall.x, stopped, "at {altitude}");
        }
    }

    #[test]
    fn flown_fast_into_a_house_it_crashes() {
        // The map of Seaside City that tests have knows no heights.
        let world = crate::torina::collision();
        let house = |at: Vec2| world.height_at(at) > 100.0;
        let open = |at: Vec2| (0..13).all(|piece| !world.solid(at.x + piece as f32 * 25.0 - 100.0, at.y));
        let [low, _] = crate::cities::City::Torina.bounds();
        let start = (0..200_000)
            .map(|number| low + Vec2::new((number % 500) as f32, (number / 500) as f32) * 32.0)
            .find(|at| open(*at) && house(*at + Vec2::X * 300.0))
            .expect("a house to the east");
        let forward = FlightKeys { forward: true, ..default() };
        // From where it stands it is as fast as it gets, or slow.
        for (speed, crashes) in [(TOP_SPEED, true), (CRASHING - 1.0, false)] {
            let mut heli = parked(&HELICOPTER, start, 0.0);
            heli.altitude = 60.0;
            let hit = (0..800).find_map(|_| {
                heli.flight.speed = speed;
                fly(&mut heli, forward, &world)
            });
            assert_eq!(hit.unwrap().crashes(), crashes, "{hit:?}");
        }
        // The air above a low fence, or the edge of the town, is no wall.
        assert!(!Hit { speed: TOP_SPEED, wall: false }.crashes());
    }

    #[test]
    fn it_cannot_descend_into_a_roof() {
        let world = crate::world::town_collision();
        let start = Vec2::new(4200.0, 6500.0);
        let wall = (1..400)
            .map(|step| start + Vec2::X * step as f32 * 10.0)
            .find(|at| world.solid(at.x, at.y))
            .unwrap();
        let mut heli = parked(&HELICOPTER, wall + Vec2::X * 30.0, 0.0);
        let top = floor(&world, &heli, heli.position);
        assert!(top >= LOWEST_ROOF);
        heli.altitude = top + 100.0;
        let down = FlightKeys { descend: true, ..default() };
        steps(&world, &mut heli, down, 100);
        assert_eq!(heli.altitude, top);
        heli.altitude = 6.0;
        heli.position = start;
        steps(&world, &mut heli, down, 3);
        assert_eq!(heli.altitude, 0.0, "it lands on open ground");
    }

    #[test]
    fn left_alone_it_comes_down() {
        let (world, mut heli) = open();
        heli.altitude = 100.0;
        heli.flight.speed = 12.0;
        for _ in 0..30 {
            settle(&mut heli, &world);
        }
        assert_eq!((heli.altitude, heli.flight.speed), (0.0, 0.0));
    }
}
