//! Blood, smoke, fire, explosions and the money people drop.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{Cause, Harm, Ped};
use crate::player::{FollowCamera, PlayerState};
use crate::steps::Stepped;
use crate::tanks::Wreck;
use crate::vehicles::{Driver, DrivingState, Vehicle};
use crate::weapons::{spawn_pickup, WeaponKind};

/// Things that happen in a place, in room coordinates.
#[derive(Message, Clone, Copy, Debug)]
pub enum Effect {
    Smoke { at: Vec2, z: f32, size: f32 },
    /// A few drops flying from a wound.
    Blood { at: Vec2, z: f32 },
    Pool { at: Vec2 },
    Money { at: Vec2 },
    Muzzle { at: Vec2, z: f32 },
    /// With a power of 1 it destroys a car.
    Explosion { at: Vec2, by_player: bool, power: f32 },
    Wreck { at: Vec2, direction: f32, by_player: bool },
    Flame { at: Vec2, size: f32 },
    /// A gun that its owner no longer needs.
    Weapon { at: Vec2, kind: WeaponKind },
}

const BLAST_RADIUS: f32 = 110.0;
const SMOKE: [u8; 3] = [170; 3];
const BLOOD: [u8; 3] = [255, 0, 0];
/// Steps a wreck keeps burning before it is cleared away.
const WRECK_STEPS: f32 = 1800.0;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Smoke,
    Blood,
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
            Self::Blood => library.tinted("s_sprite2513_0", BLOOD, 255),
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
    steps_left: f32,
    grow_to: f32,
    burning: bool,
}

#[derive(Component)]
pub(crate) struct Cash {
    worth: u32,
    turn: f32,
}

/// Load what is needed later, so that the first explosion does not stutter.
pub fn setup_effects(mut library: Library) {
    for look in [Look::Smoke, Look::Blood, Look::Muzzle, Look::Fireball, Look::Fire] {
        for step in 0..240 {
            look.material(&mut library, step as f32 / 240.0);
        }
    }
    library.blended("s_sprite6466_0");
    library.solid("b_background1423");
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
    peds: Query<(Entity, &Ped)>,
    mut vehicles: Query<&mut Vehicle>,
) {
    let mut rng = rand::thread_rng();
    for effect in effects.read() {
        match *effect {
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
            Effect::Blood { at, z } => {
                for _ in 0..5 {
                    let way = Vec2::from_angle(rng.gen_range(0.0..std::f32::consts::TAU));
                    let speed = rng.gen_range(0.5..2.5);
                    let puff = Puff {
                        look: Look::Blood,
                        velocity: (way * speed).extend(rng.gen_range(1.0..5.0)),
                        gravity: 0.5,
                        growth: 0.0,
                        age: 0.0,
                        life: 40.0,
                    };
                    let size = Vec2::splat(rng.gen_range(2.0..5.0));
                    spawn_puff(&mut commands, &mut library, puff, at.extend(z), size);
                }
            }
            Effect::Pool { at } => {
                // Each pool lies a little higher, so overlapping ones do not flicker.
                let height = rng.gen_range(0.5..0.8);
                let start = Transform::from_translation(gm_to_bevy([at.x, at.y, height]))
                    .with_scale(Vec3::new(3.0, 1.0, 3.0));
                commands.spawn((
                    Remains {
                        steps_left: 1800.0,
                        grow_to: 11.0,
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
            Effect::Wreck { at, direction, .. } => {
                let start = Transform::from_translation(gm_to_bevy([at.x, at.y, 5.0]))
                    .with_rotation(Quat::from_rotation_y(direction.to_radians()));
                commands.spawn((
                    Wreck::new(),
                    Remains {
                        steps_left: WRECK_STEPS,
                        grow_to: 1.0,
                        burning: true,
                    },
                    Mesh3d(library.part("destrcar", [3.6; 3], [0.0; 3])),
                    MeshMaterial3d(library.solid("b_background1423")),
                    Stepped::new(start),
                    start,
                ));
            }
            Effect::Explosion { at, by_player, power } => {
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
                    spawn_puff(&mut commands, &mut library, puff, at.extend(z), Vec2::splat(size));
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
                    spawn_puff(&mut commands, &mut library, puff, at.extend(30.0), Vec2::splat(40.0));
                }
                let height = rng.gen_range(0.36..0.42);
                let scorch = Transform::from_translation(gm_to_bevy([at.x, at.y, height]));
                commands.spawn((
                    Remains {
                        steps_left: WRECK_STEPS,
                        grow_to: 1.0,
                        burning: false,
                    },
                    Mesh3d(library.floor([-48.0; 2], [48.0; 2])),
                    MeshMaterial3d(library.blended("s_sprite6466_0")),
                    Stepped::new(scorch),
                    scorch,
                ));

                for (entity, ped) in &peds {
                    let distance = ped.position.distance(at);
                    if distance < BLAST_RADIUS {
                        harm.write(Harm {
                            target: entity,
                            cause: Cause::Blast,
                            push: (ped.position - at).normalize_or(Vec2::X) * 7.0,
                            by_player,
                        });
                    }
                }
                for mut vehicle in &mut vehicles {
                    // As in the original, explosions do not harm tanks on the move.
                    if vehicle.spec.has_cannon() && vehicle.driver != Driver::Nobody {
                        continue;
                    }
                    let distance = vehicle.position.distance(at);
                    if distance < BLAST_RADIUS + 20.0 && vehicle.health >= 1.0 {
                        vehicle.health -= power * 130.0 * (1.0 - distance / 200.0);
                        vehicle.hit_by_player |= by_player;
                    }
                }
                let distance = player.position().distance(at);
                if distance < BLAST_RADIUS && driving.active.is_none() {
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

pub fn move_effects(
    mut commands: Commands,
    mut library: Library,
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
        if puff.age >= puff.life || to.translation.y < 0.4 {
            commands.entity(entity).despawn();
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
                spawn_puff(&mut commands, &mut library, puff, spot.extend(20.0), size);
            }
            if burnt < 900.0 && rng.gen_range(0..9) == 0 {
                effects.write(Effect::Smoke {
                    at: spot,
                    z: 24.0,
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
