//! What wheels leave behind, as in Crimelife 2: clouds of dust on sand
//! (`objSmokeSand`, at more than 4 a step) and skid marks in hard turns
//! (object 959). The smoke of sliding tyres, the earth of torn up grass, snow
//! and the dust under a helicopter are made of the same pictures.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use rand::Rng;

use crate::clock::Clock;
use crate::effects::{Dust, Effect};
use crate::ground::{ground_at, Ground};
use crate::island::is_warm;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::paint::Paint;
use crate::physics::{direction_vector, vector_direction};
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::vehicles::{Driver, DrivingState, Vehicle};
use crate::world::CollisionWorld;

/// Slower than this, sand stays where it is (`speed > 4`).
const DUSTY: f32 = 4.0;
/// Sliding more than this leaves marks and smoke.
const SLIDING: f32 = 0.3;
/// Crimelife 2 marks turns of more than 5 degrees at more than 5 a step.
const SHARP: f32 = 5.0;
/// Farther from the player than this nobody sees it.
const SEEN: f32 = 900.0;
/// A mark is this long at least, and what is longer than `JUMP` was no driving.
const SHORTEST: f32 = 8.0;
const JUMP: f32 = 70.0;
/// Steps a mark lasts, and the frames in which it wears off.
const LASTS: u32 = 240;
const FRAMES: u32 = 11;
/// Most marks there are at a time.
const MOST: usize = 700;
/// A helicopter lower than this, with its blades this fast, blows dust about.
const DOWNWASH: (f32, f32) = (70.0, 8.0);

#[derive(Component)]
pub(crate) struct Mark {
    age: u32,
}

fn mark_material(library: &mut Library, frame: u32) -> Handle<Paint> {
    library.tinted(&format!("cl2_skid_{frame}"), [255; 3], 150)
}

pub fn setup_tyres(mut library: Library) {
    for frame in 0..FRAMES {
        mark_material(&mut library, frame);
    }
    library.floor([-1.0; 2], [1.0; 2]);
}

/// How much its tyres slide, 0 to 1.
fn sliding(vehicle: &Vehicle, player_skid: f32) -> f32 {
    let speed = vehicle.motion.speed();
    match vehicle.driver {
        Driver::Player => player_skid,
        // Its driver has left it with the handbrake on.
        Driver::Nobody => if speed > 2.0 { 1.0 } else { 0.0 },
        Driver::Autopilot(_) => {
            if vehicle.motion.steering.abs() > SHARP && speed > SHARP { 0.6 } else { 0.0 }
        }
    }
}

/// What flies up from a kind of ground at a speed: the kind of dust, and how
/// many clouds a wheel makes in a step.
fn dust(ground: Ground, snow: bool, speed: f32, slide: f32) -> Option<(Dust, f32)> {
    let slides = slide > SLIDING && speed > 2.0;
    let fast = speed > DUSTY;
    match ground {
        Ground::Hard => slides.then_some((Dust::Tyre, slide * 0.7)),
        _ if snow => (fast || slides).then_some((Dust::Snow, if slides { 1.5 } else { 0.7 })),
        // Two at every wheel.
        Ground::Sand => (fast || slides).then_some((Dust::Sand, if slides { 1.7 } else { 1.5 })),
        Ground::Grass if slides => Some((Dust::Earth, 1.0)),
        Ground::Grass => fast.then_some((Dust::Earth, 0.2)),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn kick_up(
    mut commands: Commands,
    mut library: Library,
    mut effects: MessageWriter<Effect>,
    mut last: Local<HashMap<Entity, [Vec2; 2]>>,
    clock: Res<Clock>,
    world: Res<CollisionWorld>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    vehicles: Query<(Entity, &Vehicle)>,
    marks: Query<(), With<Mark>>,
) {
    let mut rng = rand::thread_rng();
    let mut room = MOST.saturating_sub(marks.iter().len());
    let mut now = HashMap::default();
    for (entity, vehicle) in &vehicles {
        let here = vehicle.position;
        if vehicle.spec.floats() || vehicle.sinking() || here.distance(player.position()) > SEEN {
            continue;
        }
        let snow = clock.snowing() && !is_warm(here);
        let mine = vehicle.driven_by_player();
        if vehicle.spec.flies() {
            let (low, fast) = DOWNWASH;
            let ground = ground_at(&world, here);
            let open = !world.solid(here.x, here.y) && !world.in_sea(here);
            if vehicle.altitude > low || vehicle.flight.spin < fast || !open {
                continue;
            }
            let Some((kind, _)) = dust(ground, snow, DUSTY + 1.0, 0.0) else { continue };
            let way = direction_vector(rng.gen_range(0.0..360.0));
            let size = rng.gen_range(6.0..16.0);
            effects.write(Effect::Dust { at: here + way * 40.0, way: way * 2.5, size, kind });
            continue;
        }
        let speed = vehicle.motion.speed();
        let slide = sliding(vehicle, driving.skid);
        if speed < 1.0 {
            continue;
        }
        let wheels = vehicle.rear_wheels();
        for wheel in wheels {
            let ground = ground_at(&world, wheel);
            let Some((kind, mut many)) = dust(ground, snow, speed, slide) else { continue };
            if !mine {
                many *= 0.3;
            }
            for _ in 0..(many + rng.gen_range(0.0..1.0)) as u32 {
                effects.write(Effect::Dust {
                    at: wheel + Vec2::new(rng.gen_range(-3.0..3.0), rng.gen_range(-3.0..3.0)),
                    way: vehicle.motion.velocity * 0.12,
                    size: rng.gen_range(3.0..13.0),
                    kind,
                });
            }
        }
        if slide <= SLIDING || speed < 2.0 {
            continue;
        }
        let mut from = last.get(&entity).copied().unwrap_or(wheels);
        let both = if wheels[0] == wheels[1] { 1 } else { 2 };
        for side in 0..both {
            let way = wheels[side] - from[side];
            let long = way.length();
            if long < SHORTEST {
                continue;
            }
            if long < JUMP && room > 0 {
                room -= 1;
                let middle = from[side] + way / 2.0;
                // Never two at one height, so that crossing ones do not flicker.
                let height = rng.gen_range(0.30..0.36);
                let place = Transform::from_translation(gm_to_bevy([middle.x, middle.y, height]))
                    .with_rotation(Quat::from_rotation_y(vector_direction(way).to_radians()))
                    .with_scale(Vec3::new(long / 2.0 + 0.6, 1.0, if both == 1 { 1.4 } else { 2.2 }));
                commands.spawn((
                    Mark { age: 0 },
                    Mesh3d(library.floor([-1.0; 2], [1.0; 2])),
                    MeshMaterial3d(mark_material(&mut library, 0)),
                    Stepped::new(place),
                    place,
                ));
            }
            from[side] = wheels[side];
        }
        now.insert(entity, from);
    }
    *last = now;
}

pub fn wear_off(
    mut commands: Commands,
    mut library: Library,
    mut marks: Query<(Entity, &mut Mark, &mut MeshMaterial3d<Paint>)>,
) {
    for (entity, mut mark, mut material) in &mut marks {
        mark.age += 1;
        if mark.age >= LASTS {
            commands.entity(entity).despawn();
        } else if mark.age * FRAMES % LASTS < FRAMES {
            material.0 = mark_material(&mut library, mark.age * FRAMES / LASTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::{parked, ALL_VEHICLES, CROSSBIKE};

    #[test]
    fn sand_flies_when_driving_and_tyres_smoke_only_when_sliding() {
        assert_eq!(dust(Ground::Sand, false, 3.0, 0.0), None);
        assert_eq!(dust(Ground::Sand, false, 5.0, 0.0).unwrap().0, Dust::Sand);
        assert_eq!(dust(Ground::Hard, false, 20.0, 0.0), None);
        assert_eq!(dust(Ground::Hard, true, 20.0, 0.8).unwrap().0, Dust::Tyre);
        assert_eq!(dust(Ground::Grass, true, 9.0, 0.0).unwrap().0, Dust::Snow);
        let [slow, slid] = [0.0, 1.0].map(|slide| dust(Ground::Grass, false, 9.0, slide).unwrap().1);
        assert!(slid > slow);
        assert_eq!(dust(Ground::Hard, false, 0.5, 1.0), None, "it stands");
    }

    #[test]
    fn who_slides() {
        let mut car = parked(ALL_VEHICLES[0], Vec2::ZERO, 0.0);
        assert_eq!(sliding(&car, 1.0), 0.0, "parked");
        car.motion.velocity = Vec2::new(8.0, 0.0);
        assert_eq!(sliding(&car, 0.0), 1.0, "left behind on the move");
        car.driver = Driver::Player;
        assert_eq!(sliding(&car, 0.4), 0.4);
    }

    #[test]
    fn the_rear_wheels_are_behind_and_on_both_sides() {
        for spec in ALL_VEHICLES {
            let car = parked(spec, Vec2::ZERO, 0.0);
            let [left, right] = car.rear_wheels();
            assert!(left.x < 0.0 && right.x < 0.0, "{}: {left} {right}", spec.name);
            assert!(left.x > -car.half.x - 3.0, "{}: {left}", spec.name);
            if spec.can_wheelie() {
                assert_eq!(left, right, "{}", spec.name);
            } else {
                assert!((left.y - right.y).abs() > 8.0, "{}: {left} {right}", spec.name);
            }
        }
        // Heading 90 is up the map.
        let bike = parked(&CROSSBIKE, Vec2::ZERO, 90.0);
        assert!(bike.rear_wheels()[0].y > 0.0);
    }
}
