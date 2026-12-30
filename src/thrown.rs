//! Grenades, petrol bombs and the fires they leave.

use bevy::prelude::*;
use rand::Rng;

use crate::actors::Actor;
use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::effects::Effect;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{Cause, Harm, Ped};
use crate::physics::direction_vector;
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::vehicles::{DrivingState, Vehicle};
use crate::weapons::WeaponKind;
use crate::world::CollisionWorld;

const SPEED: f32 = 15.0;
const CLIMB: f32 = SPEED / 2.0;
const GRAVITY: f32 = 0.5;
const FRICTION: f32 = 0.25;
/// Fires a petrol bomb starts, and how far around it.
const FIRES: usize = 5;
const SPLASH: f32 = 40.0;
const FIRE_REACH: f32 = 22.0;
const FIRE_STEPS: f32 = 300.0;

/// Something leaves the player's hand. Room coordinates.
#[derive(Message, Clone, Copy)]
pub struct Throw {
    pub from: Vec3,
    pub direction: f32,
    pub pitch: f32,
    pub burns: bool,
    /// How a real hand threw it, in pixels per step.
    pub swing: Option<Vec3>,
}

#[derive(Component)]
pub struct Thrown {
    at: Vec3,
    way: Vec2,
    speed: f32,
    climb: f32,
    turn: f32,
    burns: bool,
}

impl Thrown {
    fn new(throw: &Throw) -> Self {
        if let Some(swing) = throw.swing {
            let flat = swing.truncate();
            return Self {
                at: throw.from,
                way: flat.normalize_or(direction_vector(throw.direction)),
                // It goes off as soon as it lies still, but not in the hand.
                speed: flat.length().clamp(3.0, 1.6 * SPEED),
                climb: swing.z.clamp(-10.0, 14.0),
                turn: 0.0,
                burns: throw.burns,
            };
        }
        Self {
            at: throw.from,
            way: direction_vector(throw.direction),
            speed: SPEED,
            // Looking up throws higher, looking down throws at one's feet.
            climb: (CLIMB + 10.0 * throw.pitch.to_radians().sin()).max(-4.0),
            turn: 0.0,
            burns: throw.burns,
        }
    }

    /// About where it comes down, or where it is once it rolls.
    pub fn lands(&self) -> Vec2 {
        let steps = if self.at.z > 4.0 {
            (self.climb + (self.climb * self.climb + 2.0 * GRAVITY * self.at.z).sqrt()) / GRAVITY
        } else {
            0.0
        };
        self.at.truncate() + self.way * (self.speed - FRICTION * steps / 2.0).max(0.0) * steps
    }

    /// Fly one step; true when it touched the ground or a wall.
    fn fly(&mut self, world: &CollisionWorld) -> bool {
        self.turn += self.speed * 3.0;
        let next = self.at.truncate() + self.way * self.speed;
        let mut struck = false;
        if world.blocked(next.x, next.y) && self.at.z < world.height_at(next) {
            // Back off the wall, along whichever axis was free.
            let here = self.at.truncate();
            let free_x = !world.blocked(next.x, here.y);
            let free_y = !world.blocked(here.x, next.y);
            match (free_x, free_y) {
                (true, false) => self.way.y = -self.way.y,
                (false, true) => self.way.x = -self.way.x,
                _ => self.way = -self.way,
            }
            self.speed *= 0.5;
            struck = true;
        } else {
            (self.at.x, self.at.y) = next.into();
        }
        self.speed = (self.speed - FRICTION).max(0.0);
        self.climb -= GRAVITY;
        self.at.z += self.climb;
        if self.at.z <= 2.0 {
            self.at.z = 2.0;
            self.climb = if self.climb < -1.5 { -self.climb * 0.45 } else { 0.0 };
            struck = true;
        }
        struck
    }
}

/// A fire on the ground. Water takes away from its strength.
#[derive(Component)]
pub struct Blaze {
    pub at: Vec2,
    pub strength: f32,
    /// A burning place of the fire brigade does not go out by itself.
    pub lasting: bool,
}

pub fn throw_things(
    mut commands: Commands,
    mut library: Library,
    mut throws: MessageReader<Throw>,
) {
    for throw in throws.read() {
        let kind = if throw.burns { WeaponKind::Molotov } else { WeaponKind::Grenade };
        let start = Transform::from_translation(gm_to_bevy(throw.from.to_array()));
        let middle = library.middle(kind.model()) * 6.4;
        commands
            .spawn((Thrown::new(throw), Stepped::new(start), start))
            .with_child((
                Mesh3d(library.part(kind.model(), [6.4; 3], [0.0; 3])),
                MeshMaterial3d(library.solid(kind.texture())),
                Transform::from_translation(-middle),
            ));
    }
}

pub fn fly_thrown(
    mut commands: Commands,
    world: Res<CollisionWorld>,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut thrown: Query<(Entity, &mut Thrown, &mut Stepped)>,
    peds: Query<&Ped>,
    vehicles: Query<&Vehicle>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut thing, mut stepped) in &mut thrown {
        let mut struck = thing.fly(&world);
        let flat = thing.at.truncate();
        struck |= peds.iter().any(|ped| ped.covers(flat, thing.at.z))
            || vehicles
                .iter()
                .any(|vehicle| thing.at.z < vehicle.roof && vehicle.covers(flat, 0.0));
        if thing.burns && struck {
            audio.play_at(Sfx::Molotov, flat.distance(player.position()));
            for number in 0..FIRES {
                let spread = if number == 0 { 1.0 } else { SPLASH };
                let at = flat
                    + Vec2::new(rng.gen_range(-spread..spread), rng.gen_range(-spread..spread));
                if !world.blocked(at.x, at.y) || number == 0 {
                    commands.spawn(Blaze {
                        at,
                        strength: FIRE_STEPS,
                        lasting: false,
                    });
                }
            }
            commands.entity(entity).despawn();
            continue;
        }
        if thing.speed < 1.0 {
            effects.write(Effect::Explosion {
                at: flat,
                z: 0.0,
                by_player: true,
                power: 1.0,
            });
            commands.entity(entity).despawn();
            continue;
        }
        let turn = Quat::from_rotation_y(thing.way.x.atan2(thing.way.y))
            * Quat::from_rotation_x(thing.turn.to_radians());
        stepped
            .set(Transform::from_translation(gm_to_bevy(thing.at.to_array())).with_rotation(turn));
    }
}

/// Flames hurt whoever stands in them.
#[allow(clippy::too_many_arguments)]
pub fn burn(
    mut commands: Commands,
    mut crime: ResMut<Crime>,
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut harm: MessageWriter<Harm>,
    mut fires: Query<(Entity, &mut Blaze)>,
    peds: Query<(Entity, &Ped)>,
    mut actors: Query<&mut Actor>,
    mut vehicles: Query<&mut Vehicle>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut fire) in &mut fires {
        if !fire.lasting {
            fire.strength -= 1.0;
        }
        if fire.strength <= 0.0 {
            for _ in 0..3 {
                effects.write(Effect::Smoke {
                    at: fire.at,
                    z: 10.0,
                    size: 14.0,
                });
            }
            commands.entity(entity).despawn();
            continue;
        }
        let (often, size) = if fire.lasting { (3, 46.0) } else { (9, 22.0) };
        if rng.gen_range(0..often) == 0 {
            let spot = fire.at + Vec2::new(rng.gen_range(-8.0..8.0), rng.gen_range(-8.0..8.0));
            effects.write(Effect::Flame { at: spot, size });
        }
        if rng.gen_range(0..14) == 0 {
            effects.write(Effect::Smoke {
                at: fire.at,
                z: 26.0,
                size: 9.0,
            });
        }
        if driving.active.is_none() && player.position().distance(fire.at) < FIRE_REACH {
            crime.hurt(0.6);
        }
        for (target, ped) in &peds {
            if ped.alive() && ped.position.distance(fire.at) < FIRE_REACH {
                harm.write(Harm {
                    target,
                    cause: Cause::Fire,
                    push: Vec2::ZERO,
                    by_player: !fire.lasting,
                    hit: None,
                });
            }
        }
        for mut actor in &mut actors {
            if actor.position.distance(fire.at) < FIRE_REACH {
                actor.harm();
            }
        }
        if !fire.lasting {
            for mut vehicle in &mut vehicles {
                if vehicle.covers(fire.at, 8.0) {
                    vehicle.health -= 0.5;
                    vehicle.hit_by_player = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::town_collision;

    #[test]
    fn a_grenade_flies_bounces_and_comes_to_rest() {
        let world = town_collision();
        let mut thing = Thrown::new(&Throw {
            from: Vec3::new(3881.0, 6352.0, 22.0),
            direction: 0.0,
            pitch: 0.0,
            burns: false,
            swing: None,
        });
        let mut steps = 0;
        while thing.speed >= 1.0 {
            thing.fly(&world);
            assert!(thing.at.z >= 2.0 && thing.at.z < 120.0);
            steps += 1;
            assert!(steps < 100);
        }
        assert!(steps > 30, "{steps}");
        assert!(!world.blocked(thing.at.x, thing.at.y), "never inside a wall");
    }
}
