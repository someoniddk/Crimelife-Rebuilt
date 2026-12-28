//! Blood, smoke, dust, fire, explosions and the money people drop.

use bevy::prelude::*;
use rand::Rng;
use std::collections::VecDeque;

use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{Cause, Harm, Ped};
use crate::player::{FollowCamera, PlayerState};
use crate::settings::{Gore, Settings};
use crate::steps::Stepped;
use crate::vehicles::{Driver, DrivingState, Vehicle, VehicleSpec};
use crate::weapons::{spawn_pickup, WeaponKind};
use crate::world::CollisionWorld;
use crate::wrecks::{spawn_wreck, Wreck};

/// Things that happen in a place, in room coordinates.
#[derive(Message, Clone, Copy, Debug)]
pub enum Effect {
    Smoke { at: Vec2, z: f32, size: f32 },
    /// A cloud from under the wheels, going `way` a step.
    Dust { at: Vec2, way: Vec2, size: f32, kind: Dust },
    /// Drops flying from a wound; each leaves a spot where it comes down.
    Blood { at: Vec2, z: f32, drops: u32 },
    /// Spreads to this many units around the middle.
    Pool { at: Vec2, size: f32 },
    Money { at: Vec2 },
    Muzzle { at: Vec2, z: f32 },
    /// With a power of 1 it destroys a car.
    Explosion { at: Vec2, z: f32, by_player: bool, power: f32 },
    /// What is left of a vehicle.
    Wreck {
        at: Vec2,
        z: f32,
        direction: f32,
        half: Vec2,
        spec: &'static VehicleSpec,
        paint: usize,
        by_player: bool,
    },
    Flame { at: Vec2, size: f32 },
    /// A gun that its owner no longer needs.
    Weapon { at: Vec2, kind: WeaponKind },
}

/// What vehicles whirl up, see `tyres.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dust {
    Sand,
    /// Under torn up grass.
    Earth,
    Snow,
    /// Smoke of sliding tyres.
    Tyre,
}

impl Dust {
    const ALL: [Self; 4] = [Self::Sand, Self::Earth, Self::Snow, Self::Tyre];

    /// Pictures of Crimelife 2, their colour and how solid they are.
    fn look(self) -> (&'static str, [u8; 3], u8) {
        match self {
            Self::Sand => ("cl2_dust", [255; 3], 200),
            Self::Earth => ("cl2_puff", [150, 128, 98], 170),
            Self::Snow => ("cl2_snow", [255; 3], 200),
            Self::Tyre => ("cl2_puff", [215; 3], 95),
        }
    }
}

/// Pictures of `object2748`, the drops, and of the spots they leave.
const DROPS: u8 = 5;
const SPOTS: u8 = 3;
/// Most spots on the ground; then the oldest dry up.
const MOST_SPOTS: usize = 300;
const SPOT_STEPS: f32 = 1200.0;
/// How large the original's pools of blood grow.
const CLASSIC_POOL: f32 = 11.0;
/// Fire this much above or below something still reaches it as if beside it.
const BLAST_HEIGHT: f32 = 30.0;

const BLAST_RADIUS: f32 = 110.0;
const SMOKE: [u8; 3] = [170; 3];
const BLOOD: [u8; 3] = [255, 0, 0];
/// Steps a wreck keeps burning before it is cleared away.
const WRECK_STEPS: f32 = 1800.0;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Smoke,
    Dust(Dust, u8),
    /// A red cloud, one drop, and the splash of `object2750`.
    Blood,
    Drop(u8),
    Spray,
    Muzzle,
    Fireball,
    Fire,
}

impl Look {
    /// Material at a point of its life, from 0 to 1.
    fn material(self, library: &mut Library, age: f32) -> Handle<StandardMaterial> {
        let frame = |count: usize| ((age * count as f32) as usize).min(count - 1);
        // Ten shades are enough for a smooth fade, and they can be shared.
        let fading = 9 - frame(10) as u8;
        match self {
            Self::Smoke => library.tinted("s_sprite2513_0", SMOKE, fading * 14),
            Self::Dust(kind, picture) => {
                let (name, colour, most) = kind.look();
                let alpha = (fading as u32 * most as u32 / 9) as u8;
                library.tinted(&format!("{name}_{picture}"), colour, alpha)
            }
            Self::Blood => library.tinted("s_sprite2513_0", BLOOD, 60 + fading * 15),
            Self::Drop(picture) => library.solid(&format!("s_sprite2518_{picture}")),
            Self::Spray => library.solid("s_sprite2520_0"),
            Self::Muzzle => library.glowing("s_sprite14_0"),
            Self::Fireball => library.glowing(&format!("s_sprite2589_{}", frame(16))),
            Self::Fire => {
                let picture = (age * 8.0).fract();
                library.glowing(&format!("s_sprite2588_{}", (picture * 24.0) as usize))
            }
        }
    }
}

/// A picture that always faces the camera.
#[derive(Component)]
pub(crate) struct Puff {
    look: Look,
    /// GameMaker axes, pixels per step.
    velocity: Vec3,
    gravity: f32,
    growth: f32,
    age: f32,
    life: f32,
}

/// Something flat or solid that is cleared away after a while.
#[derive(Component)]
pub(crate) struct Remains {
    pub steps_left: f32,
    pub grow_to: f32,
    pub burning: bool,
}

/// Blood on the ground.
#[derive(Component)]
pub struct Stain;

#[derive(Component)]
pub(crate) struct Cash {
    worth: u32,
    turn: f32,
}

/// Load what is needed later, so that the first explosion does not stutter.
pub fn setup_effects(mut library: Library) {
    let clouds = Dust::ALL.into_iter().flat_map(|kind| (0..3).map(move |picture| Look::Dust(kind, picture)));
    let drops = (0..DROPS).map(Look::Drop);
    let looks = [Look::Smoke, Look::Blood, Look::Spray, Look::Muzzle, Look::Fireball, Look::Fire];
    for look in looks.into_iter().chain(clouds).chain(drops) {
        for step in 0..240 {
            look.material(&mut library, step as f32 / 240.0);
        }
    }
    library.blended("s_sprite6466_0");
    for picture in 0..SPOTS {
        spot_material(&mut library, picture);
    }
    for note in ["b_tex_money", "b_tex_moneyb", "b_tex_moneyc"] {
        library.solid(note);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_effects(
    mut commands: Commands,
    mut library: Library,
    mut effects: MessageReader<Effect>,
    mut harm: MessageWriter<Harm>,
    audio: Res<GameAudio>,
    driving: Res<DrivingState>,
    mut crime: ResMut<Crime>,
    player: Res<PlayerState>,
    (world, settings): (Res<CollisionWorld>, Res<Settings>),
    // Of this step, shown in the next one.
    mut bleeding: Local<VecDeque<Effect>>,
    peds: Query<(Entity, &Ped)>,
    mut vehicles: Query<&mut Vehicle>,
) {
    let mut rng = rand::thread_rng();
    let gore = settings.gore();
    let earlier = std::mem::take(&mut *bleeding);
    for effect in earlier.into_iter().chain(effects.read().copied()) {
        match effect {
            Effect::Smoke { at, z, size } => {
                let drift = Vec3::new(rng.gen_range(-0.3..0.3), rng.gen_range(-0.3..0.3), 1.0);
                let puff = Puff {
                    look: Look::Smoke,
                    velocity: drift,
                    gravity: 0.0,
                    growth: 0.4,
                    age: 0.0,
                    life: rng.gen_range(30.0..60.0),
                };
                spawn_puff(&mut commands, &mut library, puff, at.extend(z), Vec2::splat(size));
            }
            Effect::Dust { at, way, size, kind } => {
                let puff = Puff {
                    look: Look::Dust(kind, rng.gen_range(0..3)),
                    velocity: way.extend(rng.gen_range(0.1..1.5)),
                    gravity: 0.0,
                    growth: 0.8,
                    age: 0.0,
                    life: rng.gen_range(20.0..40.0),
                };
                let middle = at.extend(2.0 + size * 0.4);
                spawn_puff(&mut commands, &mut library, puff, middle, Vec2::splat(size));
            }
            Effect::Blood { .. } | Effect::Pool { .. } if gore == Gore::Off => {}
            Effect::Blood { at, z, drops } if gore == Gore::Classic => {
                // Nobody drips in the original, and nothing stays.
                for _ in 0..if drops > 1 { drops.min(5) } else { 0 } {
                    let way = Vec2::from_angle(rng.gen_range(0.0..std::f32::consts::TAU));
                    let puff = Puff {
                        look: Look::Blood,
                        velocity: (way * rng.gen_range(0.5..2.5)).extend(rng.gen_range(1.0..5.0)),
                        gravity: 0.5,
                        growth: 0.0,
                        age: 0.0,
                        life: 40.0,
                    };
                    let size = Vec2::splat(rng.gen_range(2.0..5.0));
                    spawn_puff(&mut commands, &mut library, puff, at.extend(z), size);
                }
            }
            Effect::Blood { at, z, drops } => {
                for _ in 0..drops {
                    let way = Vec2::from_angle(rng.gen_range(0.0..std::f32::consts::TAU));
                    let speed = rng.gen_range(0.3..3.0);
                    let climb = if drops > 1 { rng.gen_range(0.5..6.0) } else { 0.0 };
                    let puff = Puff {
                        look: Look::Drop(rng.gen_range(0..DROPS)),
                        velocity: (way * speed).extend(climb),
                        gravity: 0.5,
                        growth: 0.0,
                        age: 0.0,
                        life: 60.0,
                    };
                    let size = rng.gen_range(3.0..7.0);
                    spawn_puff(&mut commands, &mut library, puff, at.extend(z), Vec2::new(size, size * 1.4));
                }
                if drops < 5 {
                    continue;
                }
                for look in [Look::Spray, Look::Blood, Look::Blood] {
                    let off = Vec2::new(rng.gen_range(-4.0..4.0), rng.gen_range(-4.0..4.0));
                    let puff = Puff {
                        look,
                        velocity: Vec3::new(0.0, 0.0, rng.gen_range(0.2..1.0)),
                        gravity: 0.0,
                        growth: 0.9,
                        age: 0.0,
                        life: 9.0,
                    };
                    spawn_puff(&mut commands, &mut library, puff, (at + off).extend(z), Vec2::splat(9.0));
                }
            }
            Effect::Pool { at, size } => {
                if world.in_sea(at) {
                    continue;
                }
                // Each pool lies a little higher, so overlapping ones do not flicker.
                let height = rng.gen_range(0.5..0.8);
                let start = Transform::from_translation(gm_to_bevy([at.x, at.y, height]))
                    .with_scale(Vec3::new(3.0, 1.0, 3.0));
                let size = if gore == Gore::Classic { size.min(CLASSIC_POOL) } else { size };
                commands.spawn((
                    Stain,
                    Remains {
                        steps_left: 1800.0,
                        grow_to: size,
                        burning: false,
                    },
                    Mesh3d(library.floor([-1.0; 2], [1.0; 2])),
                    MeshMaterial3d(library.tinted("s_sprite2513_0", BLOOD, 230)),
                    Stepped::new(start),
                    start,
                ));
            }
            Effect::Money { at } => {
                for note in ["b_tex_money", "b_tex_moneyb", "b_tex_moneyc"] {
                    let spot = at + Vec2::new(rng.gen_range(-16.0..16.0), rng.gen_range(-16.0..16.0));
                    let start = Transform::from_translation(gm_to_bevy([spot.x, spot.y, 5.0]));
                    commands.spawn((
                        Cash {
                            worth: 3 + rng.gen_range(0..90),
                            turn: rng.gen_range(0.0..360.0),
                        },
                        Mesh3d(library.block([6.0, 1.5, 3.0])),
                        MeshMaterial3d(library.solid(note)),
                        Stepped::new(start),
                        start,
                    ));
                }
            }
            Effect::Muzzle { at, z } => {
                let puff = Puff {
                    look: Look::Muzzle,
                    velocity: Vec3::ZERO,
                    gravity: 0.0,
                    growth: 0.0,
                    age: 0.0,
                    life: 2.0,
                };
                spawn_puff(&mut commands, &mut library, puff, at.extend(z), Vec2::new(9.0, 6.0));
            }
            Effect::Flame { at, size } => {
                let puff = Puff {
                    look: Look::Fire,
                    velocity: Vec3::new(0.0, 0.0, 0.15),
                    gravity: 0.0,
                    growth: 0.0,
                    age: 0.0,
                    life: rng.gen_range(50.0..80.0),
                };
                let shape = Vec2::new(size, size * 1.35);
                let middle = at.extend(size * 0.6);
                spawn_puff(&mut commands, &mut library, puff, middle, shape);
            }
            Effect::Weapon { at, kind } => {
                spawn_pickup(&mut commands, &mut library, kind, at);
            }
            Effect::Wreck { at, z, direction, half, spec, paint, .. } => {
                let wreck = Wreck::new(spec, half, at, z, direction, &mut rng);
                let remains = Remains { steps_left: WRECK_STEPS, grow_to: 0.0, burning: false };
                spawn_wreck(&mut commands, &mut library, spec, paint, wreck, remains);
            }
            Effect::Explosion { at, z: base, by_player, power } => {
                // How far away something is that stands at a height.
                let far = |spot: Vec2, z: f32| {
                    spot.distance(at).hypot(((z - base).abs() - BLAST_HEIGHT).max(0.0))
                };
                audio.play_at(Sfx::Explosion, at.distance(player.position()) * 0.5);
                for (z, size) in [(25.0, 70.0), (45.0, 110.0), (70.0, 150.0)] {
                    let puff = Puff {
                        look: Look::Fireball,
                        velocity: Vec3::new(0.0, 0.0, 3.0),
                        gravity: 0.0,
                        growth: 1.5,
                        age: 0.0,
                        life: 27.0,
                    };
                    spawn_puff(&mut commands, &mut library, puff, at.extend(base + z), Vec2::splat(size));
                }
                for _ in 0..6 {
                    let puff = Puff {
                        look: Look::Smoke,
                        velocity: Vec3::new(
                            rng.gen_range(-1.0..1.0),
                            rng.gen_range(-1.0..1.0),
                            rng.gen_range(1.0..2.5),
                        ),
                        gravity: 0.0,
                        growth: 1.0,
                        age: 0.0,
                        life: 60.0,
                    };
                    spawn_puff(&mut commands, &mut library, puff, at.extend(base + 30.0), Vec2::splat(40.0));
                }
                let height = rng.gen_range(0.36..0.42);
                let scorch = Transform::from_translation(gm_to_bevy([at.x, at.y, height]));
                let burns = base < BLAST_HEIGHT && !world.in_sea(at);
                burns.then(|| commands.spawn((
                    Remains {
                        steps_left: WRECK_STEPS,
                        grow_to: 1.0,
                        burning: false,
                    },
                    Mesh3d(library.floor([-48.0; 2], [48.0; 2])),
                    MeshMaterial3d(library.blended("s_sprite6466_0")),
                    Stepped::new(scorch),
                    scorch,
                )));

                for (entity, ped) in &peds {
                    let distance = far(ped.position, ped.z);
                    if distance < BLAST_RADIUS * ped.exposed() {
                        harm.write(Harm {
                            target: entity,
                            cause: Cause::Blast,
                            push: (ped.position - at).normalize_or(Vec2::X) * 7.0,
                            by_player,
                            hit: None,
                        });
                    }
                }
                for mut vehicle in &mut vehicles {
                    // As in the original, explosions do not harm tanks on the move.
                    if vehicle.spec.has_cannon() && vehicle.driver != Driver::Nobody {
                        continue;
                    }
                    let distance = far(vehicle.position, vehicle.altitude);
                    if distance < BLAST_RADIUS + 20.0 && vehicle.health >= 1.0 {
                        vehicle.health -= power * 130.0 * (1.0 - distance / 200.0);
                        vehicle.hit_by_player |= by_player;
                    }
                }
                let distance = far(player.position(), player.z);
                if distance < BLAST_RADIUS && driving.active.is_none() {
                    let (at, z) = (player.position(), player.z + 20.0);
                    bleeding.push_back(Effect::Blood { at, z, drops: 9 });
                    crime.hurt(power * (45.0 * (1.0 - distance / BLAST_RADIUS) + 5.0));
                }
            }
        }
    }
}

fn spawn_puff(
    commands: &mut Commands,
    library: &mut Library,
    puff: Puff,
    at: Vec3,
    size: Vec2,
) {
    let start = Transform::from_translation(gm_to_bevy(at.to_array())).with_scale(size.extend(1.0));
    // Flames are stored upside down, as `d3d_draw_wall` turns them up.
    let mesh = if puff.look == Look::Fire { library.standing_picture() } else { library.picture() };
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(puff.look.material(library, 0.0)),
        puff,
        Stepped::new(start),
        start,
    ));
}

fn spot_material(library: &mut Library, picture: u8) -> Handle<StandardMaterial> {
    library.tinted(&format!("cl2_blood_{picture}"), [255; 3], 225)
}

/// `bloodfnl` of Crimelife 2: where a drop came down.
fn spawn_spot(commands: &mut Commands, library: &mut Library, at: Vec2, rng: &mut impl Rng) -> Entity {
    let height = rng.gen_range(0.43..0.5);
    let size = rng.gen_range(1.2..4.2);
    let place = Transform::from_translation(gm_to_bevy([at.x, at.y, height]))
        .with_rotation(Quat::from_rotation_y(rng.gen_range(0.0..std::f32::consts::TAU)))
        .with_scale(Vec3::new(size * rng.gen_range(1.0..1.6), 1.0, size));
    let material = spot_material(library, rng.gen_range(0..SPOTS));
    let spot = (
        Stain,
        Remains { steps_left: SPOT_STEPS, grow_to: 0.0, burning: false },
        Mesh3d(library.floor([-1.0; 2], [1.0; 2])),
        MeshMaterial3d(material),
        Stepped::new(place),
        place,
    );
    commands.spawn(spot).id()
}

#[allow(clippy::type_complexity)]
pub fn move_effects(
    mut commands: Commands,
    mut library: Library,
    world: Res<CollisionWorld>,
    mut spots: Local<VecDeque<Entity>>,
    mut effects: MessageWriter<Effect>,
    mut puffs: Query<
        (
            Entity,
            &mut Puff,
            &mut Stepped,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<Remains>,
    >,
    mut remains: Query<(Entity, &mut Remains, &mut Stepped), Without<Puff>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut puff, mut stepped, mut material) in &mut puffs {
        puff.age += 1.0;
        puff.velocity.z -= puff.gravity;
        let mut to = *stepped.target();
        to.translation += gm_to_bevy(puff.velocity.to_array());
        let down = to.translation.y < 0.4;
        if puff.age >= puff.life || down {
            commands.entity(entity).despawn();
            let at = Vec2::new(to.translation.x, to.translation.z);
            if down && matches!(puff.look, Look::Drop(_)) && !world.in_sea(at) {
                spots.push_back(spawn_spot(&mut commands, &mut library, at, &mut rng));
                if spots.len() > MOST_SPOTS {
                    let oldest = spots.pop_front();
                    oldest.map(|oldest| commands.entity(oldest).try_despawn());
                }
            }
            continue;
        }
        to.scale += Vec3::new(puff.growth, puff.growth, 0.0);
        stepped.set(to);
        let shade = puff.look.material(&mut library, puff.age / puff.life);
        if material.0 != shade {
            material.0 = shade;
        }
    }
    for (entity, mut left, mut stepped) in &mut remains {
        left.steps_left -= 1.0;
        if left.steps_left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let mut to = *stepped.target();
        if to.scale.x < left.grow_to {
            to.scale += Vec3::new(0.2, 0.0, 0.2);
            stepped.set(to);
        }
        // The fire dies after ten seconds or so; smoke goes on longer.
        if left.burning {
            let burnt = WRECK_STEPS - left.steps_left;
            let spot = Vec2::new(
                to.translation.x + rng.gen_range(-25.0..25.0),
                to.translation.z + rng.gen_range(-12.0..12.0),
            );
            if burnt < 350.0 && rng.gen_range(0..14) == 0 {
                let puff = Puff {
                    look: Look::Fire,
                    velocity: Vec3::new(0.0, 0.0, 0.15),
                    gravity: 0.0,
                    growth: 0.0,
                    age: 0.0,
                    life: rng.gen_range(80.0..120.0),
                };
                let size = Vec2::new(22.0, 30.0);
                spawn_puff(&mut commands, &mut library, puff, spot.extend(to.translation.y + 20.0), size);
            }
            if burnt < 900.0 && rng.gen_range(0..9) == 0 {
                effects.write(Effect::Smoke {
                    at: spot,
                    z: to.translation.y + 24.0,
                    size: rng.gen_range(6.0..16.0),
                });
            }
        }
    }
}

pub fn collect_money(
    mut commands: Commands,
    mut crime: ResMut<Crime>,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    mut notes: Query<(Entity, &mut Cash, &mut Stepped)>,
) {
    for (entity, mut cash, mut stepped) in &mut notes {
        cash.turn += 8.0;
        let mut to = *stepped.target();
        to.rotation = Quat::from_rotation_y(cash.turn.to_radians());
        stepped.set(to);
        let distance = Vec2::new(to.translation.x, to.translation.z).distance(player.position());
        if distance < 16.0 && driving.active.is_none() && crime.alive() {
            crime.money += cash.worth;
            audio.play(Sfx::Money);
            commands.entity(entity).despawn();
        } else if distance > 1200.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// Runs after the camera has moved.
pub fn face_camera(
    camera: Query<&Transform, (With<FollowCamera>, Without<Puff>)>,
    mut puffs: Query<&mut Transform, With<Puff>>,
) {
    let Ok(camera) = camera.single() else { return };
    for mut transform in &mut puffs {
        transform.rotation = camera.rotation;
    }
}
