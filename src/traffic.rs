//! Cars that drive themselves: the townspeople, and the police on the hunt.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::cities::City;
use crate::crime::{Crime, MAYHEM};
use crate::escape::Escape;
use crate::intro::Intro;
use crate::library::Library;
use crate::modelfmt::ModelCache;
use crate::npcs::{free_heading, NewPed, Ped};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{blocked_at, CameraRig, PlayerState};
use crate::roads::Lane;
use crate::tanks::{STANDOFF, WAR};
use crate::vehicles::{
    self, spawn_vehicle, way_out, Autopilot, Driver, DrivingState, Vehicle, VehicleSpec,
    FBI_TRUCK, TANK,
};
use crate::world::CollisionWorld;

const MOST_CARS: usize = 7;
const MOST_IN_MAYHEM: usize = 10;
/// With this many cars left standing in the street, only the law still comes.
const MOST_LEFT: usize = 8;
const SPAWN_STEPS: u32 = 50;
const VANISH_DISTANCE: f32 = 1700.0;
/// Everyday speed, in pixels per step.
const TOWN_SPEED: f32 = 6.5;
const CHASE_SPEED: f32 = 12.5;
/// While the player has six stars, townspeople drive as if for their life.
const PANIC_SPEED: f32 = 11.0;
/// They leave their car when they see a tank this close, once it hardly rolls.
const TANK_SCARE: f32 = 450.0;
const STEP_OUT_SPEED: f32 = 1.5;
/// Steps a driver waits behind something before pushing through.
const PATIENCE: u32 = 240;
const PANIC_PATIENCE: u32 = 60;
const ACCELERATION: f32 = 0.4;
/// Sharpest turn in one step.
const TURN: f32 = 10.0;
/// Officers get out this close to the player.
const ARREST_DISTANCE: f32 = 90.0;
/// Closer than this the police leave the street and come straight on.
const DIRECT_DISTANCE: f32 = 420.0;
/// Tanks in town at once.
const MOST_TANKS: usize = 2;

/// Torina City has the cars and the police car of Crimelife 2; the FBI and
/// the army, which that game does not have, come in those of Crimelife 3.
fn roll_spec(city: City, wanted: u8, rng: &mut impl Rng) -> &'static VehicleSpec {
    let roster = vehicles::roster(city);
    let civilian = roster[rng.gen_range(0..roster.len())];
    let police = vehicles::police_car(city);
    match (wanted, rng.gen_range(0..8)) {
        // The army, the FBI, the police, and those who try to get away.
        (MAYHEM.., 0..=1) => &TANK,
        (MAYHEM.., 2) => &FBI_TRUCK,
        (MAYHEM.., 3..=4) => police,
        (MAYHEM.., _) => civilian,
        (5, 0..=1) => &TANK,
        (5, 2..=3) => &FBI_TRUCK,
        (5, 4..=6) => police,
        (3..=4, 0..=1) => &FBI_TRUCK,
        (3..=4, 2..=4) => police,
        (1..=2, 0..=2) => police,
        (0, 0) => police,
        _ => civilian,
    }
}

/// Whether somebody who drives this is after the player.
pub fn chasing(spec: &VehicleSpec, crime: &Crime) -> bool {
    spec.crew.is_some() && crime.wanted > 0 && crime.alive()
}

/// New cars turn up out of sight; those far away leave.
#[allow(clippy::too_many_arguments)]
pub fn renew_traffic(
    mut countdown: Local<u32>,
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    (crime, escape): (Res<Crime>, Res<Escape>),
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    camera: Res<CameraRig>,
    intro: Res<Intro>,
    vehicles: Query<(Entity, &Vehicle)>,
) {
    let here = player.position();
    let (mut moving, mut tanks, mut left) = (0, 0, 0);
    for (entity, vehicle) in &vehicles {
        if matches!(vehicle.driver, Driver::Autopilot(_)) {
            moving += 1;
            tanks += vehicle.spec.has_cannon() as usize;
        } else if vehicle.passing && vehicle.driver == Driver::Nobody {
            left += 1;
        }
        let far = vehicle.position.distance(here) > VANISH_DISTANCE;
        if vehicle.passing && far && driving.active != Some(entity) {
            commands.entity(entity).despawn();
        }
    }
    *countdown = countdown.saturating_sub(1);
    if *countdown > 0 || moving >= if crime.rampage() { MOST_IN_MAYHEM } else { MOST_CARS } {
        return;
    }
    *countdown = SPAWN_STEPS;
    let mut rng = rand::thread_rng();
    for _ in 0..12 {
        let lane = Lane::pick(City::at(here), &mut rng);
        let spot = lane.point(rng.gen_range(0.0..lane.length()));
        let distance = spot.distance(here);
        let seen = turn_between(camera.yaw, vector_direction(spot - here)).abs() < 40.0;
        let nearest = if seen { 1100.0 } else { 700.0 };
        let taken = vehicles
            .iter()
            .any(|(_, vehicle)| vehicle.position.distance(spot) < 170.0);
        if !(nearest..1500.0).contains(&distance) || taken || intro.needs(spot) {
            continue;
        }
        let spec = match roll_spec(City::at(here), crime.wanted, &mut rng) {
            // Nobody knows where to send more of them.
            spec if spec.crew.is_some() && escape.cold() => {
                let roster = vehicles::roster(City::at(here));
                roster[rng.gen_range(0..roster.len())]
            }
            spec if spec.has_cannon() && tanks >= MOST_TANKS => &FBI_TRUCK,
            spec if spec.crew.is_none() && crime.rampage() && left >= MOST_LEFT => {
                vehicles::police_car(City::at(here))
            }
            spec => spec,
        };
        let paint = rng.gen_range(0..spec.paints());
        let entity = spawn_vehicle(
            &mut commands,
            &mut library,
            &cache,
            spec,
            spot,
            lane.direction(),
            paint,
        );
        commands.entity(entity).entry::<Vehicle>().and_modify(move |mut vehicle| {
            vehicle.passing = true;
            vehicle.driver = Driver::Autopilot(Autopilot {
                lane,
                speed: TOWN_SPEED,
                wait: 0,
                patience: 0,
            });
        });
        return;
    }
}

/// Something a driver should not run into: where, how big, and which vehicle.
struct Obstacle {
    position: Vec2,
    size: f32,
    vehicle: Option<Entity>,
}

#[allow(clippy::too_many_arguments)]
pub fn steer_traffic(
    collision: Res<CollisionWorld>,
    (crime, escape): (Res<Crime>, Res<Escape>),
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    audio: Res<GameAudio>,
    peds: Query<&Ped>,
    mut crew: MessageWriter<NewPed>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
) {
    let mut rng = rand::thread_rng();
    let here = player.position();
    let mut obstacles: Vec<Obstacle> = vehicles
        .iter()
        .filter(|(_, vehicle)| !vehicle.airborne())
        .map(|(entity, vehicle)| Obstacle {
            position: vehicle.position,
            size: vehicle.half.y + 12.0,
            vehicle: Some(entity),
        })
        .collect();
    obstacles.extend(peds.iter().filter(|ped| ped.alive()).map(|ped| Obstacle {
        position: ped.position,
        size: 8.0,
        vehicle: None,
    }));
    // Nobody brakes for a player flying over the street.
    if driving.active.is_none() && player.z < 20.0 {
        obstacles.push(Obstacle {
            position: here,
            size: 8.0,
            vehicle: None,
        });
    }

    // Those with somebody at the gun, whoever that is.
    let tanks: Vec<Vec2> = vehicles
        .iter()
        .filter(|(_, vehicle)| vehicle.spec.has_cannon() && vehicle.driver != Driver::Nobody)
        .map(|(_, vehicle)| vehicle.position)
        .collect();

    for (entity, mut vehicle) in &mut vehicles {
        let Driver::Autopilot(mut pilot) = vehicle.driver else {
            continue;
        };
        // Everybody but the law, and those a mission or a race needs.
        let panicking = crime.rampage() && vehicle.passing && vehicle.spec.crew.is_none();
        let scare = nearest_tank(vehicle.position, &tanks)
            .filter(|tank| panicking && collision.sees(vehicle.position, *tank));
        if let Some(tank) = scare.filter(|_| pilot.speed < STEP_OUT_SPEED) {
            let spot = way_out(&vehicle, &collision).unwrap_or(vehicle.position);
            crew.write(NewPed::runs_from(&vehicle, spot, tank));
            vehicle.driver = Driver::Nobody;
            vehicle.motion.velocity = Vec2::ZERO;
            continue;
        }
        if pilot.wait > 0 {
            pilot.wait -= 1;
            vehicle.driver = Driver::Autopilot(pilot);
            continue;
        }
        let chasing = chasing(vehicle.spec, &crime);
        // The law goes where it saw the player last.
        let here = if chasing { escape.trail(here) } else { here };
        let distance = vehicle.position.distance(here);
        let slow = driving.speed < 4.0 || escape.lost();
        // The army stays in its tank and shoots.
        let shelling = chasing && vehicle.spec.has_cannon() && crime.wanted >= WAR;
        if chasing && !shelling && distance < ARREST_DISTANCE && slow {
            let spot = way_out(&vehicle, &collision).unwrap_or(vehicle.position);
            crew.write(NewPed::driver_of(&vehicle, spot));
            vehicle.driver = Driver::Nobody;
            continue;
        }

        let direct = chasing
            && distance < DIRECT_DISTANCE
            && collision.sees(vehicle.position, here);
        let heading = vehicle.motion.heading;
        let wanted = if direct {
            let towards = vector_direction(here - vehicle.position);
            pilot.lane = Lane::nearest(vehicle.position, heading);
            let blocked = |spot: Vec2| blocked_at(&collision, spot.x, spot.y, 14.0);
            free_heading(blocked, vehicle.position, towards, 60.0)
        } else {
            if pilot.lane.length() - pilot.lane.progress(vehicle.position) < 46.0 {
                pilot.lane = if chasing {
                    pilot.lane.next_towards(here)
                } else if let Some(destination) = vehicle.destination {
                    pilot.lane.next_towards(destination)
                } else {
                    pilot.lane.next(&mut rng)
                };
            }
            let along = pilot.lane.progress(vehicle.position).max(0.0) + 50.0;
            vector_direction(pilot.lane.point(along) - vehicle.position)
        };
        let sharpest = if shelling && pilot.speed < 1.0 { TURN * 0.3 } else { TURN };
        let turn = turn_between(heading, wanted).clamp(-sharpest, sharpest);
        let heading = heading + turn;

        let limit = vehicle.spec.top_speed().min(CHASE_SPEED);
        let everyday = if panicking { PANIC_SPEED } else { TOWN_SPEED };
        let mut top = if chasing { limit } else { everyday.min(limit) };
        let patience = if panicking { PANIC_PATIENCE } else { PATIENCE };
        let mut least = 2.0;
        if direct && shelling {
            top = top.min((distance - STANDOFF).max(0.0).sqrt());
            least = 0.0;
        } else if direct && slow {
            // Pull up beside somebody on foot instead of running into them.
            top = top.min((distance - ARREST_DISTANCE * 0.8).max(0.0).sqrt());
        }
        // Slow down for corners.
        top *= 1.0 - (turn.abs() / TURN) * 0.4;
        let ahead = direction_vector(heading);
        let reach = vehicle.half.x + 20.0 + pilot.speed * 4.0;
        let halted = !chasing
            && pilot.patience < patience
            && obstacles.iter().any(|obstacle| {
                let offset = obstacle.position - vehicle.position;
                let along = offset.dot(ahead);
                obstacle.vehicle != Some(entity)
                    && (0.0..reach + obstacle.size).contains(&along)
                    && offset.perp_dot(ahead).abs() < vehicle.half.y + obstacle.size
            });
        if scare.is_some() {
            pilot.speed = (pilot.speed - 0.9).max(0.0);
        } else if halted {
            pilot.speed = (pilot.speed - 0.9).max(0.0);
            pilot.patience += 1;
            if pilot.patience == patience * 3 / 8 {
                audio.play_at(Sfx::Horn, distance);
            }
        } else {
            pilot.speed = (pilot.speed + ACCELERATION).min(top.max(least));
            // After a long wait push through for a while, then be polite again.
            pilot.patience = match pilot.patience {
                waited if (patience..patience + 60).contains(&waited) => waited + 1,
                _ => 0,
            };
        }
        vehicle.motion.cruise(heading, pilot.speed);
        vehicle.driver = Driver::Autopilot(pilot);
    }
}

fn nearest_tank(from: Vec2, tanks: &[Vec2]) -> Option<Vec2> {
    tanks
        .iter()
        .copied()
        .filter(|tank| tank.distance(from) < TANK_SCARE)
        .min_by(|one, other| one.distance(from).total_cmp(&other.distance(from)))
}

/// Where the law is, for the map in the corner.
pub fn pursuers<'a>(
    vehicles: impl Iterator<Item = &'a Vehicle>,
    peds: impl Iterator<Item = &'a Ped>,
) -> Vec<Vec2> {
    let cars = vehicles
        .filter(|vehicle| {
            vehicle.spec.crew.is_some() && matches!(vehicle.driver, Driver::Autopilot(_))
        })
        .map(|vehicle| vehicle.position);
    let officers = peds
        .filter(|ped| ped.alive() && ped.kind.crew().is_some())
        .map(|ped| ped.position);
    cars.chain(officers).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::Crew;

    #[test]
    fn the_law_sends_more_as_the_stars_add_up() {
        let mut rng = rand::thread_rng();
        let mut share = |wanted, crew| {
            (0..4000)
                .filter(|_| roll_spec(City::Seaside, wanted, &mut rng).crew == Some(crew))
                .count()
        };
        assert!(share(0, Crew::Cop) < share(1, Crew::Cop));
        assert_eq!(share(2, Crew::Fbi), 0);
        assert!(share(3, Crew::Fbi) > 0);
        assert_eq!(share(4, Crew::Army), 0);
        assert!(share(5, Crew::Army) > 0);
        assert!([Crew::Cop, Crew::Fbi, Crew::Army].iter().all(|crew| share(6, *crew) > 0));
        let civilians = (0..4000).filter(|_| roll_spec(City::Seaside, 6, &mut rng).crew.is_none());
        assert!(civilians.count() > 800, "somebody has to panic");
    }

    /// Torina City drives the cars of Crimelife 2, its police included.
    #[test]
    fn torina_drives_the_cars_of_crimelife_2() {
        let mut rng = rand::thread_rng();
        for _ in 0..400 {
            let spec = roll_spec(City::Torina, 1, &mut rng);
            assert!(spec.paint(0).starts_with("s_tex_cl2_"), "{}", spec.name);
        }
    }
}
