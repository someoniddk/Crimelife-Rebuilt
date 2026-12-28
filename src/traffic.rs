//! Cars that drive themselves: the townspeople, and the police on the hunt.

use bevy::ecs::entity::EntityHashMap;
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
use crate::squads::{Squad, Squads};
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
/// A driver looks this far ahead for a way around a car that stands there, and
/// passes it at this speed with so much room.
const PASS_FROM: f32 = 105.0;
const PASS_SPEED: f32 = 3.5;
const PASS_ROOM: f32 = 5.0;
/// Officers wait until the car hardly rolls, and brake this hard for it.
const STEPS_OUT_BELOW: f32 = 3.5;
const HARD_BRAKE: f32 = 1.5;
const BACK_SPEED: f32 = 5.0;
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
                back: 0,
            });
        });
        return;
    }
}

/// Which way to go to get around whatever stands ahead: the free one closest
/// to the wanted one, `None` if all are closed.
fn way_round(vehicle: &Vehicle, wanted: f32, closed: impl Fn(Vec2) -> bool) -> Option<f32> {
    // The middle and both sides of the car, as far ahead as it looks.
    let free = |heading: f32| {
        let ahead = direction_vector(heading);
        let aside = ahead.perp() * vehicle.half.y;
        (1..=5).all(|part| {
            let at = vehicle.position + ahead * (vehicle.half.x + PASS_FROM * part as f32 / 5.0);
            [at, at + aside, at - aside].into_iter().all(|spot| !closed(spot))
        })
    };
    (0..=7)
        .flat_map(|turn| [1.0, -1.0].map(|side| wanted + side * turn as f32 * 12.0))
        .find(|heading| free(*heading))
}

/// A car nobody moves.
struct Standing {
    entity: Entity,
    position: Vec2,
    heading: f32,
    half: Vec2,
    /// The player sits in it.
    players: bool,
}

impl Standing {
    fn covers(&self, spot: Vec2, room: f32) -> bool {
        let offset = spot - self.position;
        let along = direction_vector(self.heading);
        offset.dot(along).abs() < self.half.x + room && offset.perp_dot(along).abs() < self.half.y + room
    }
}

/// How far to leave the middle of the lane to get past the cars that stand in
/// it: `None` if there are none, or no room beside them.
fn past(
    vehicle: &Vehicle,
    lane: Lane,
    standing: &[&Standing],
    world: &CollisionWorld,
) -> Option<f32> {
    let along = direction_vector(lane.direction());
    let across = along.perp();
    let mine = lane.progress(vehicle.position);
    // Where they are along the lane, how far off its middle, and how large
    // they are both ways.
    let there = standing.iter().map(|car| {
        let at = lane.progress(car.position);
        let off = (car.position - lane.point(at)).dot(across);
        let way = direction_vector(car.heading - lane.direction()).abs();
        let size = Vec2::new(
            way.x * car.half.x + way.y * car.half.y,
            way.y * car.half.x + way.x * car.half.y,
        );
        (at, off, size)
    });
    let closing: Vec<(f32, f32, Vec2)> = there
        .filter(|(at, off, size)| {
            let ahead = at - mine;
            let long = size.x + vehicle.half.x;
            ahead > -long - 6.0
                && ahead < long + PASS_FROM
                && off.abs() < size.y + vehicle.half.y + PASS_ROOM
        })
        .collect();
    if closing.is_empty() {
        return None;
    }
    let end = closing.iter().map(|(at, _, size)| at + size.x).fold(mine, f32::max);
    let clear = |aside: f32| {
        let beside_all = closing.iter().all(|(_, off, size)| {
            (aside - off).abs() >= size.y + vehicle.half.y + PASS_ROOM - 0.1
        });
        beside_all
            && (0..=((end - mine + 20.0) / 16.0) as i32).all(|piece| {
                let at = lane.point(mine + piece as f32 * 16.0) + across * aside;
                !blocked_at(world, at.x, at.y, vehicle.half.y)
                    && !standing.iter().any(|car| car.covers(at, vehicle.half.y))
            })
    };
    closing
        .iter()
        .flat_map(|(_, off, size)| {
            let room = size.y + vehicle.half.y + PASS_ROOM;
            [off - room, off + room]
        })
        .filter(|aside| aside.abs() < 90.0 && clear(*aside))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// Steps until a driver sees that the player stands in the way. One in three
/// is not looking at all.
const REACTION: u32 = 10;
const LOST_IN_THOUGHT: u32 = 40;
/// From how far away they could.
const NOTICES_FROM: f32 = 170.0;
/// From two stars on the law runs down whom it meets in the street, if they
/// are this far to either side of where it is going.
const RUNS_DOWN: u8 = 2;
const CHARGE_ANGLE: f32 = 35.0;

fn reaction(driver: Entity) -> u32 {
    if driver.index_u32() % 3 == 0 { LOST_IN_THOUGHT } else { REACTION }
}

/// Something a driver should not run into: where, how big, and which vehicle.
struct Obstacle {
    position: Vec2,
    size: f32,
    vehicle: Option<Entity>,
    player: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn steer_traffic(
    mut noticed: Local<EntityHashMap<u32>>,
    collision: Res<CollisionWorld>,
    (crime, escape, squads): (Res<Crime>, Res<Escape>, Res<Squads>),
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
            player: false,
        })
        .collect();
    obstacles.extend(peds.iter().filter(|ped| ped.alive()).map(|ped| Obstacle {
        position: ped.position,
        size: 8.0,
        vehicle: None,
        player: false,
    }));
    // Nobody brakes for a player flying over the street.
    if driving.active.is_none() && player.z < 20.0 && !player.on_deck() {
        obstacles.push(Obstacle {
            position: here,
            size: 8.0,
            vehicle: None,
            player: true,
        });
    }

    let on_foot = driving.active.is_none() && crime.alive() && player.fair_game();
    noticed.retain(|entity, _| vehicles.contains(*entity));

    // Those with somebody at the gun, whoever that is.
    let tanks: Vec<Vec2> = vehicles
        .iter()
        .filter(|(_, vehicle)| vehicle.spec.has_cannon() && vehicle.driver != Driver::Nobody)
        .map(|(_, vehicle)| vehicle.position)
        .collect();

    // Cars nobody moves: whoever comes along goes around them. The law does not
    // spare the one the player sits in.
    let standing: Vec<Standing> = vehicles
        .iter()
        .filter(|(_, vehicle)| {
            !matches!(vehicle.driver, Driver::Autopilot(_))
                && vehicle.motion.speed() < 1.0
                && !vehicle.airborne()
        })
        .map(|(entity, vehicle)| Standing {
            entity,
            position: vehicle.position,
            heading: vehicle.motion.heading,
            half: vehicle.half,
            players: vehicle.driven_by_player(),
        })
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
        if pilot.back > 0 {
            pilot.back -= 1;
            let heading = vehicle.motion.heading;
            let behind = vehicle.position - direction_vector(heading) * (vehicle.half.x + 14.0);
            let free = !blocked_at(&collision, behind.x, behind.y, 12.0);
            vehicle.motion.cruise(heading, if free { -BACK_SPEED } else { 0.0 });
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
        // Cars are all around the player: they are rammed until there is a gap.
        let ramming = chasing && squads.boxed() && distance < DIRECT_DISTANCE;
        // Or stand in the open, and are run down.
        let towards = vector_direction(here - vehicle.position);
        let charging = chasing
            && !shelling
            && on_foot
            && crime.wanted >= RUNS_DOWN
            && !escape.lost()
            && !squads.boxed()
            && turn_between(vehicle.motion.heading, towards).abs() < CHARGE_ANGLE;
        let stops = chasing && !shelling && !ramming && !charging;
        if stops && distance < ARREST_DISTANCE && slow && pilot.speed < STEPS_OUT_BELOW {
            let spot = way_out(&vehicle, &collision).unwrap_or(vehicle.position);
            crew.write(NewPed::driver_of(&vehicle, spot));
            vehicle.driver = Driver::Nobody;
            continue;
        }

        let near: Vec<&Standing> = standing
            .iter()
            .filter(|car| {
                car.entity != entity
                    && !(car.players && chasing)
                    && car.position.distance(vehicle.position)
                        < vehicle.half.x + PASS_FROM + car.half.x + 40.0
            })
            .collect();
        let mut passes = false;
        let direct = chasing
            && distance < DIRECT_DISTANCE
            && collision.sees(vehicle.position, here);
        // With a clear run at them.
        let charging = charging && direct && near.is_empty();
        let heading = vehicle.motion.heading;
        let wanted = if direct {
            let towards = vector_direction(here - vehicle.position);
            pilot.lane = Lane::nearest(vehicle.position, heading);
            let blocked = |spot: Vec2| blocked_at(&collision, spot.x, spot.y, 14.0);
            let wanted = free_heading(blocked, vehicle.position, towards, 60.0);
            // Around what stands in the way, if there is room.
            let round = (!near.is_empty() && !ramming).then(|| {
                way_round(&vehicle, wanted, |spot| {
                    near.iter().any(|car| car.covers(spot, PASS_ROOM))
                        || blocked_at(&collision, spot.x, spot.y, 3.0)
                })
            });
            round.flatten().unwrap_or(wanted)
        } else {
            if pilot.lane.length() - pilot.lane.progress(vehicle.position) < 46.0 {
                pilot.lane = if let Some(crew) = vehicle.spec.crew.filter(|_| chasing) {
                    pilot.lane.next_for(here, Squad::of_crew(crew) as usize)
                } else if let Some(destination) = vehicle.destination {
                    pilot.lane.next_towards(destination)
                } else {
                    pilot.lane.next(&mut rng)
                };
            }
            let along = pilot.lane.progress(vehicle.position).max(0.0) + 50.0;
            let mut to = pilot.lane.point(along);
            if !near.is_empty() {
                if let Some(aside) = past(&vehicle, pilot.lane, &near, &collision) {
                    to += direction_vector(pilot.lane.direction()).perp() * aside;
                    passes = true;
                }
            }
            vector_direction(to - vehicle.position)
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
        } else if direct && slow && !charging {
            // Pull up beside somebody on foot instead of running into them.
            let gentle = (distance - ARREST_DISTANCE * 0.8).max(0.0).sqrt();
            top = top.min(gentle.max(pilot.speed - HARD_BRAKE));
        }
        if passes {
            top = top.min(if chasing { 2.0 * PASS_SPEED } else { PASS_SPEED });
        }
        if ramming {
            // Take a run at whatever is in between.
            top = limit;
        }
        // Slow down for corners.
        top *= 1.0 - (turn.abs() / TURN) * 0.4;
        let ahead = direction_vector(heading);
        let reach = vehicle.half.x + 20.0 + pilot.speed * 4.0;
        // Who steps into the street right in front of a car is run over.
        let to_player = here - vehicle.position;
        let in_the_way = on_foot
            && (0.0..NOTICES_FROM).contains(&to_player.dot(ahead))
            && to_player.perp_dot(ahead).abs() < vehicle.half.y + 8.0;
        let seen = if in_the_way { noticed.get(&entity).map_or(1, |seen| seen + 1) } else { 0 };
        noticed.insert(entity, seen);
        let unseen = player.fair_game() && (panicking || seen < reaction(entity));
        let halted = !chasing
            && pilot.patience < patience
            && obstacles.iter().any(|obstacle| {
                let offset = obstacle.position - vehicle.position;
                let along = offset.dot(ahead);
                let passed = passes
                    && near.iter().any(|car| Some(car.entity) == obstacle.vehicle);
                obstacle.vehicle != Some(entity)
                    && !(obstacle.player && unseen)
                    && !passed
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

    /// Open ground on the beach, and the street of the lane it is told.
    fn drive(cars: Vec<Vehicle>, player: Vec2, wanted: u8) -> (App, Vec<Entity>) {
        let mut app = App::new();
        let mut here = PlayerState::default();
        here.place(player, 0.0);
        let mut crime = Crime::default();
        crime.set_wanted(wanted);
        crime.god = true;
        app.insert_resource(crate::world::town_collision())
            .insert_resource(here)
            .insert_resource(crime)
            .insert_resource(GameAudio::silent())
            .init_resource::<Escape>()
            .init_resource::<Squads>()
            .init_resource::<DrivingState>()
            .init_resource::<crate::controls::Doing>()
            .init_resource::<crate::pad::Pad>()
            .add_message::<NewPed>()
            .add_message::<crate::effects::Effect>()
            .add_message::<crate::street::Struck>()
            .add_message::<vehicles::Spill>()
            .add_systems(Update, (steer_traffic, vehicles::move_vehicles).chain());
        let cars = cars
            .into_iter()
            .map(|car| {
                let at = crate::steps::Stepped::new(car.root());
                app.world_mut().spawn((car, at)).id()
            })
            .collect();
        (app, cars)
    }

    fn driven(spec: &'static VehicleSpec, lane: Lane, along: f32) -> Vehicle {
        let mut car = vehicles::parked(spec, lane.point(along), lane.direction());
        car.driver = Driver::Autopilot(Autopilot { lane, speed: 5.0, wait: 0, patience: 0, back: 0 });
        car
    }

    /// The beach road, going east.
    fn beach_road() -> Lane {
        Lane::nearest(Vec2::new(5200.0, 8380.0), 0.0)
    }

    #[test]
    fn traffic_goes_around_a_car_left_in_the_street() {
        let lane = beach_road();
        assert!(lane.length() > 1500.0, "{}", lane.length());
        for spec in [&vehicles::MUSTANG, &vehicles::VAN] {
            let car = driven(spec, lane, 200.0);
            let left = vehicles::parked(&vehicles::TAXI, lane.point(520.0), lane.direction() + 8.0);
            let (mut app, cars) = drive(vec![car, left], Vec2::new(5200.0, 8900.0), 0);
            let steps = (1..600).find(|_| {
                app.update();
                let car = app.world().get::<Vehicle>(cars[0]).unwrap();
                if std::env::var_os("TRACE").is_some() {
                    println!("{:.0} {:.0} {:?}", car.position, car.motion.heading, car.driver);
                }
                lane.progress(car.position) > 800.0
            });
            assert!(steps.is_some_and(|steps| steps < 300), "{}: {steps:?}", spec.name);
            // Neither has a scratch.
            for car in &cars {
                assert_eq!(app.world().get::<Vehicle>(*car).unwrap().health, crate::crime::FULL_HEALTH);
            }
            // And it is back in its lane.
            for _ in 0..60 {
                app.update();
            }
            let car = app.world().get::<Vehicle>(cars[0]).unwrap();
            let lane_at = lane.point(lane.progress(car.position));
            assert!(car.position.distance(lane_at) < 12.0);
        }
    }

    /// The police push a car aside behind which the player hides, once there
    /// is no way in on foot.
    #[test]
    fn the_police_ram_cars_the_player_hides_between() {
        let hiding = Vec2::new(4500.0, 9500.0);
        let bus = |x: f32, y: f32, way: f32| {
            vehicles::parked(&vehicles::MUSTANG, hiding + Vec2::new(x, y), way)
        };
        let ring = [bus(0.0, -40.0, 0.0), bus(0.0, 40.0, 0.0), bus(-64.0, 0.0, 90.0), bus(64.0, 0.0, 90.0)];
        let mut police = vehicles::parked(&vehicles::POLICE_CAR, hiding + Vec2::new(400.0, 0.0), 180.0);
        let lane = Lane::nearest(police.position, 180.0);
        police.driver = Driver::Autopilot(Autopilot { lane, speed: 0.0, wait: 0, patience: 0, back: 0 });
        let mut all = vec![police];
        all.extend(ring);
        let (mut app, cars) = drive(all, hiding, 2);
        app.add_systems(PreUpdate, |world: Res<CollisionWorld>, mut squads: ResMut<Squads>, player: Res<PlayerState>, cars: Query<&Vehicle>| {
            let cars: Vec<&Vehicle> = cars.iter().collect();
            let here = player.position();
            squads.renew(here, &world, &cars, [Some(here + Vec2::X * 500.0), None, None]);
        });
        let before = app.world().get::<Vehicle>(cars[4]).unwrap().position;
        let mut opened = None;
        for step in 0..400 {
            app.update();
            if std::env::var_os("TRACE").is_some() && step % 6 == 0 {
                let all: Vec<String> = cars.iter().map(|car| {
                    let car = app.world().get::<Vehicle>(*car).unwrap();
                    format!("{:.0}@{:.0} {:.0}hp", car.position - hiding, car.motion.heading, car.health)
                }).collect();
                println!("{step} {all:?} {:?}", app.world().get::<Vehicle>(cars[0]).unwrap().driver);
            }
            if step == 60 {
                assert!(app.world().resource::<Squads>().boxed());
            }
            if step > 60 && !app.world().resource::<Squads>().boxed() {
                opened = Some(step);
                break;
            }
        }
        let moved = app.world().get::<Vehicle>(cars[4]).unwrap().position.distance(before);
        println!("opened after {opened:?}, moved {moved}");
        assert!(opened.is_some() || moved > 60.0, "{opened:?} {moved}");
    }

    /// Steps until the player is thrown, and what they look like then.
    fn run_down_after(app: &mut App, steps: u32) -> Option<u32> {
        app.init_resource::<crate::grapple::Grapple>();
        app.add_systems(PostUpdate, crate::player::run_down);
        app.world_mut().resource_mut::<Crime>().god = false;
        (1..=steps).find(|_| {
            app.update();
            app.world().resource::<PlayerState>().down()
        })
    }

    #[test]
    fn the_police_run_down_who_has_two_stars() {
        for (wanted, hit) in [(1, false), (2, true)] {
            let here = Vec2::new(4500.0, 9500.0);
            let mut police = vehicles::parked(&vehicles::POLICE_CAR, here + Vec2::new(380.0, 0.0), 180.0);
            let lane = Lane::nearest(police.position, 180.0);
            police.driver = Driver::Autopilot(Autopilot { lane, speed: 5.0, wait: 0, patience: 0, back: 0 });
            let (mut app, cars) = drive(vec![police], here, wanted);
            let after = run_down_after(&mut app, 200);
            assert_eq!(after.is_some(), hit, "{wanted} stars: {after:?}");
            let health = app.world().resource::<Crime>().health;
            assert_eq!(health < 100.0, hit);
            assert!(health > 60.0, "nobody dies of the first car: {health}");
            if !hit {
                // They pulled up and got out.
                let car = app.world().get::<Vehicle>(cars[0]).unwrap();
                assert_eq!(car.driver, Driver::Nobody);
            }
        }
    }

    #[test]
    fn who_steps_in_front_of_a_car_is_run_over_and_who_is_seen_is_not() {
        let lane = beach_road();
        // Out of nowhere, 70 ahead of the bonnet.
        let car = driven(&vehicles::MUSTANG, lane, 200.0);
        let close = lane.point(200.0 + car.half.x + 40.0);
        let (mut app, _) = drive(vec![car], close, 0);
        assert!(run_down_after(&mut app, 60).is_some());

        // Seen from afar by all who look where they are going.
        for spare in 0..3 {
            let mut all = vec![driven(&vehicles::MUSTANG, lane, 200.0)];
            // Other numbers for the car that matters.
            for number in 0..spare {
                all.insert(0, vehicles::parked(&vehicles::TAXI, Vec2::new(4500.0 + number as f32 * 200.0, 9500.0), 0.0));
            }
            let (mut app, cars) = drive(all, lane.point(700.0), 0);
            let looks = reaction(*cars.last().unwrap()) == REACTION;
            let hit = run_down_after(&mut app, 150).is_some();
            assert_eq!(hit, !looks);
        }
    }
}
