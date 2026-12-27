//! What is left of a vehicle that blew up: its own burnt shell, thrown up in
//! the air, which comes down somewhere near.
//!
//! `obj_destrcar` goes off in any direction with `speed = random(5)` and
//! `z_inc = 3 + random(5)`, and falls by 0.5 a step. It always shows the same
//! car and never turns; here everything leaves a wreck of its own model that
//! tumbles on its way, and bikes come to lie on their sides.

use std::f32::consts::PI;

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::effects::{Effect, Remains};
use crate::flight::roof;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::physics::direction_vector;
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::vehicles::{wreck_parts, Driver, Vehicle, VehicleSpec};
use crate::water::Splash;
use crate::world::CollisionWorld;

const GRAVITY: f32 = 0.5;
const FRICTION: f32 = 0.25;
/// Degrees a step that its tilt still changes once it is down.
const SETTLING: f32 = 12.0;
/// Higher than this it was in the air already and may come down on a roof.
const ALOFT: f32 = 10.0;
/// Steps a boat burns before it goes down, how fast that is, and how deep.
const AFLOAT: u32 = 150;
const SINKING: f32 = 0.6;
const GONE: f32 = -45.0;
/// `sclz`: how high a wreck is, and what is left under the tracks. The drawing
/// adds 0.3, and 3.6 is the scale of the model.
const HIGH: f32 = 2.9;
const FLAT: f32 = 0.2;
const PRESS: f32 = 0.4;
const WRECK_SCALE: f32 = 3.6;

/// The end of its fall.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Landing {
    Ground,
    Sea,
}

/// What is left of a vehicle, until a tank comes.
#[derive(Component, Clone, Debug)]
pub struct Wreck {
    at: Vec2,
    z: f32,
    half: Vec2,
    /// Half as wide as what it lies on: a helicopter on its skids.
    flank: f32,
    velocity: Vec2,
    climb: f32,
    heading: f32,
    /// Degrees a step it turns round in the air.
    turning: f32,
    /// How far it tumbles on its way, nose up and to the side.
    tumble: [f32; 2],
    /// How far it lies on its side in the end.
    rest: f32,
    /// `tumble` and `rest` as they are now.
    tilt: [f32; 2],
    /// Steps the fall takes over open ground.
    airtime: f32,
    aloft: bool,
    floats: bool,
    age: u32,
    landed: Option<(Landing, u32)>,
    pressed: bool,
    /// `sclz`
    high: f32,
}

/// The part of a wreck that tumbles; the whole of it is pressed flat.
#[derive(Component)]
pub(crate) struct Shell(Entity);

impl Wreck {
    pub fn new(spec: &VehicleSpec, half: Vec2, at: Vec2, z: f32, heading: f32, rng: &mut impl Rng) -> Self {
        let climb = 3.0 + rng.gen_range(0.0..5.0);
        let either = |rng: &mut dyn rand::RngCore| if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
        let rest = if spec.can_wheelie() {
            82.0
        } else if spec.flies() {
            11.0
        } else {
            0.0
        };
        Self {
            at,
            z,
            half,
            flank: if spec.flies() { 6.0 } else { half.y },
            velocity: direction_vector(rng.gen_range(0.0..360.0)) * rng.gen_range(0.0..5.0),
            climb,
            heading,
            turning: rng.gen_range(2.0..8.0) * either(rng),
            tumble: [rng.gen_range(10.0..32.0) * either(rng), rng.gen_range(10.0..38.0) * either(rng)],
            rest: rest * either(rng),
            tilt: [0.0; 2],
            airtime: (climb + (climb * climb + 2.0 * GRAVITY * z.max(0.0)).sqrt()) / GRAVITY,
            aloft: z > ALOFT,
            floats: spec.floats(),
            age: 0,
            landed: None,
            pressed: false,
            high: HIGH,
        }
    }

    /// Height of the model, compared to its other sides.
    fn scale(&self) -> f32 {
        if self.pressed { (self.high + 0.3) / WRECK_SCALE } else { 1.0 }
    }

    /// One step through the air, or down in the sea; how it landed in the one
    /// in which it does.
    fn fly(&mut self, world: &CollisionWorld) -> Option<Landing> {
        self.age += 1;
        if let Some((landing, steps)) = &mut self.landed {
            *steps += 1;
            if *landing == Landing::Sea && (*steps > AFLOAT || !self.floats) {
                self.z -= SINKING;
            }
            for (tilt, end) in self.tilt.iter_mut().zip([0.0, self.rest]) {
                *tilt += (end - *tilt).clamp(-SETTLING, SETTLING);
            }
            return None;
        }
        let speed = self.velocity.length();
        let way = self.velocity.normalize_or_zero();
        let next = self.at + self.velocity;
        // Some walls are thinner than a car is wide.
        let ahead = next + way * self.half.y;
        // Walls throw it back; only what comes from above lands on a roof.
        let height = roof(world, ahead).max(roof(world, next));
        if height > 0.0 && (!self.aloft || self.z < height) {
            self.velocity *= -0.3;
        } else {
            self.at += self.velocity;
            self.velocity = way * (speed - FRICTION).max(0.0);
        }
        self.z += self.climb;
        self.climb -= GRAVITY;
        self.heading += self.turning;
        let done = (self.age as f32 / self.airtime).min(1.0);
        self.tilt = self.tumble.map(|most| most * (done * PI).sin());
        self.tilt[1] += self.rest * done;
        let floor = if self.aloft { roof(world, self.at) } else { 0.0 };
        if self.climb >= 0.0 || self.z > floor {
            return None;
        }
        self.z = floor;
        let sea = floor == 0.0 && world.in_sea(self.at);
        let landing = if sea { Landing::Sea } else { Landing::Ground };
        self.landed = Some((landing, 0));
        Some(landing)
    }

    fn flying(&self) -> bool {
        self.landed.is_none()
    }

    fn gone(&self) -> bool {
        self.z < GONE
    }

    /// One step; true in the one in which it is pressed.
    fn step(&mut self, under_tank: bool) -> bool {
        if self.pressed {
            if self.high > FLAT {
                self.high -= PRESS;
            }
            return false;
        }
        self.pressed = under_tank && matches!(self.landed, Some((Landing::Ground, _)));
        self.pressed
    }

    fn root(&self) -> Transform {
        // It lies on the ground now, `z = 0`.
        let z = if self.pressed { 1.0 } else { self.z };
        Transform::from_translation(gm_to_bevy([self.at.x, self.at.y, z]))
            .with_rotation(Quat::from_rotation_y(self.heading.to_radians()))
            .with_scale(Vec3::new(1.0, self.scale(), 1.0))
    }

    fn shell(&self) -> Transform {
        let [pitch, roll] = self.tilt.map(f32::to_radians);
        // On its side it lies on its flank, not half in the ground.
        let lift = roll.sin().abs() * self.flank;
        Transform::from_xyz(0.0, lift, 0.0)
            .with_rotation(Quat::from_rotation_z(pitch) * Quat::from_rotation_x(roll))
    }
}

pub fn spawn_wreck(
    commands: &mut Commands,
    library: &mut Library,
    spec: &VehicleSpec,
    paint: usize,
    wreck: Wreck,
    remains: Remains,
) {
    let (root, shell) = (wreck.root(), wreck.shell());
    let entity = commands
        .spawn((wreck, remains, Stepped::new(root), root, Visibility::default()))
        .id();
    let shell = commands
        .spawn((Shell(entity), Stepped::new(shell), shell, Visibility::default(), ChildOf(entity)))
        .id();
    for (mesh, material, place) in wreck_parts(library, spec, paint) {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), place, ChildOf(shell)));
    }
}

/// Wrecks fly, land and go down, and go flat under the tracks of a tank.
#[allow(clippy::too_many_arguments)]
pub fn move_wrecks(
    mut commands: Commands,
    mut library: Library,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    world: Res<CollisionWorld>,
    vehicles: Query<&Vehicle>,
    mut effects: MessageWriter<Effect>,
    mut splashes: MessageWriter<Splash>,
    mut wrecks: Query<(Entity, &mut Wreck, &mut Remains, &mut Stepped), Without<Shell>>,
    mut shells: Query<(&Shell, &mut Stepped), Without<Wreck>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut wreck, mut remains, mut stepped) in &mut wrecks {
        let landing = wreck.fly(&world);
        let distance = wreck.at.distance(player.position());
        if wreck.flying() && wreck.age % 2 == 0 {
            effects.write(Effect::Smoke { at: wreck.at, z: wreck.z + 12.0, size: rng.gen_range(6.0..14.0) });
        }
        match landing {
            Some(Landing::Ground) => {
                audio.play_at(Sfx::CarHit, distance);
                let [long, wide] = [wreck.half.x.min(60.0) * 1.2, wreck.half.y.min(30.0) * 1.3];
                commands.spawn((
                    Mesh3d(library.floor([-long, -wide], [long, wide])),
                    MeshMaterial3d(library.blended("s_spr_carshadow_0")),
                    Transform::from_xyz(0.0, 0.45, 0.0),
                    ChildOf(entity),
                ));
                for _ in 0..6 {
                    let way = direction_vector(rng.gen_range(0.0..360.0));
                    effects.write(Effect::Smoke {
                        at: wreck.at + way * wreck.half.x * 0.7,
                        z: wreck.z + 4.0,
                        size: rng.gen_range(6.0..14.0),
                    });
                }
            }
            Some(Landing::Sea) => {
                audio.play_at(Sfx::HitWater, distance);
                for _ in 0..12 {
                    let off = Vec2::new(rng.gen_range(-25.0..25.0), rng.gen_range(-25.0..25.0));
                    splashes.write(Splash(wreck.at + off));
                }
            }
            None => {}
        }
        // Flames stay where they are, so they wait until it lies, above water.
        remains.burning = !wreck.flying() && wreck.z >= 0.0;
        if wreck.gone() {
            commands.entity(entity).despawn();
            continue;
        }
        let under = !wreck.pressed
            && !wreck.flying()
            && wreck.z < 1.0
            && vehicles.iter().any(|tank| {
                tank.spec.has_cannon() && tank.driver != Driver::Nobody && tank.covers(wreck.at, 20.0)
            });
        if wreck.step(under) {
            audio.play_at(Sfx::Crush, distance);
        }
        stepped.set(wreck.root());
    }
    for (shell, mut stepped) in &mut shells {
        if let Ok((_, wreck, ..)) = wrecks.get(shell.0) {
            stepped.set(wreck.shell());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::{ALL_VEHICLES, CROSSBIKE, HELICOPTER, JETSKI, MUSTANG};

    const STREET: Vec2 = Vec2::new(4200.0, 6500.0);

    fn blown(spec: &'static VehicleSpec, at: Vec2, z: f32) -> Wreck {
        Wreck::new(spec, Vec2::new(43.0, 17.0), at, z, 0.0, &mut rand::thread_rng())
    }

    /// How it landed, how many steps that took and how high it got.
    fn fall(wreck: &mut Wreck, world: &CollisionWorld) -> (Landing, u32, f32) {
        let mut top = wreck.z;
        for step in 1..400 {
            if let Some(landing) = wreck.fly(world) {
                return (landing, step, top);
            }
            top = top.max(wreck.z);
        }
        panic!("{wreck:?} never comes down");
    }

    #[test]
    fn every_wreck_goes_up_a_little_and_lands_nearby() {
        let world = crate::world::town_collision();
        let mut spots = Vec::new();
        for spec in ALL_VEHICLES {
            for _ in 0..10 {
                let mut wreck = blown(spec, STREET, 0.0);
                let (landing, steps, top) = fall(&mut wreck, &world);
                assert_eq!(landing, Landing::Ground);
                assert!((12..=36).contains(&steps), "{}: {steps}", spec.name);
                assert!((8.0..75.0).contains(&top), "{}: {top}", spec.name);
                assert_eq!(wreck.z, 0.0);
                assert!(wreck.at.distance(STREET) < 60.0);
                spots.push(wreck.at);
                for _ in 0..30 {
                    wreck.fly(&world);
                }
                assert_eq!(wreck.tilt, [0.0, wreck.rest], "{} lies still", spec.name);
            }
        }
        let far = spots.iter().filter(|at| at.distance(STREET) > 10.0).count();
        assert!(far > spots.len() / 3, "{far} of {} moved away", spots.len());
    }

    #[test]
    fn a_helicopter_falls_from_where_it_was_and_a_bike_lies_down() {
        let world = crate::world::town_collision();
        let mut heli = blown(&HELICOPTER, STREET, 200.0);
        let (landing, steps, top) = fall(&mut heli, &world);
        assert_eq!((landing, heli.z), (Landing::Ground, 0.0));
        assert!(top > 200.0 && steps > 28, "{top} {steps}");
        assert_eq!(blown(&CROSSBIKE, STREET, 0.0).rest.abs(), 82.0);
        assert_eq!(blown(&MUSTANG, STREET, 0.0).rest, 0.0);
    }

    #[test]
    fn walls_stop_a_wreck() {
        let world = crate::world::town_collision();
        // Beside every wall that can be found around the town.
        let mut tried = 0;
        for number in 0..4000 {
            let at = Vec2::new(3000.0 + (number % 80) as f32 * 75.0, 2000.0 + (number / 80) as f32 * 130.0);
            let near = (0..8).any(|way| roof(&world, at + direction_vector(way as f32 * 45.0) * 45.0) > 0.0);
            if roof(&world, at) > 0.0 || !near {
                continue;
            }
            tried += 1;
            let mut wreck = blown(&MUSTANG, at, 0.0);
            fall(&mut wreck, &world);
            assert_eq!(roof(&world, wreck.at), 0.0, "in the wall at {}", wreck.at);
        }
        assert!(tried > 100, "{tried}");
    }

    #[test]
    fn at_sea_it_goes_down() {
        let world = crate::world::town_collision();
        let at = crate::island::BERTHS[0].0 + Vec2::new(0.0, 3000.0);
        assert!(world.in_sea(at));
        for (spec, least) in [(&JETSKI, AFLOAT), (&MUSTANG, 30)] {
            let mut wreck = blown(spec, at, 0.0);
            assert_eq!(fall(&mut wreck, &world).0, Landing::Sea);
            let steps = (0..600).take_while(|_| {
                wreck.fly(&world);
                !wreck.gone()
            });
            let steps = steps.count() as u32;
            assert!((least..500).contains(&steps), "{}: {steps}", spec.name);
        }
    }

    #[test]
    fn a_wreck_is_pressed_once_and_not_in_the_air() {
        let world = crate::world::town_collision();
        let mut wreck = blown(&MUSTANG, STREET, 0.0);
        assert!(!wreck.step(true));
        fall(&mut wreck, &world);
        assert_eq!(wreck.scale(), 1.0);
        assert!(!wreck.step(false));
        assert!(wreck.step(true));
        assert!((0..30).all(|_| !wreck.step(true)));
        assert!((0.05..0.15).contains(&wreck.scale()), "{}", wreck.scale());
    }
}
