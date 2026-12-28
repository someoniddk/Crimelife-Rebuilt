//! The grappling gun: its hook catches a vehicle, the rope pulls the player
//! there, and the moment they touch it they are at the wheel.

use bevy::prelude::*;

use crate::crime::Crime;
use crate::heroes::{Hero, Look, LEGS, SHOES};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::Ped;
use crate::physics::{direction_vector, vector_direction};
use crate::player::{blocked_at, Player, PlayerState};
use crate::steps::{Presses, Stepped};
use crate::vehicles::{DrivingState, Vehicle};
use crate::world::CollisionWorld;

const HOOK_SPEED: f32 = 26.0;
const RANGE: f32 = 300.0;
const ROPE: f32 = 350.0;
const PULL: f32 = 10.0;
/// This close to the bodywork they climb in.
const TOUCH: f32 = 8.0;
/// The player stays this far behind a vehicle that lets nobody in.
const NEAREST: f32 = 26.0;
/// Height of the dragged body, as drawn by the original.
const DRAG_HEIGHT: f32 = 20.0;

#[derive(Default, Clone, Copy, PartialEq)]
enum Hook {
    #[default]
    Stowed,
    Flying {
        at: Vec3,
        way: Vec3,
        flown: f32,
    },
    /// Caught at this point of the vehicle, in its own axes.
    Caught { vehicle: Entity, grip: Vec2 },
}

#[derive(Resource, Default)]
pub struct Grapple {
    hook: Hook,
    /// Where the hook is drawn.
    tip: Vec3,
}

impl Grapple {
    pub fn fire(&mut self, from: Vec3, way: Vec3) {
        if self.hook == Hook::Stowed {
            self.tip = from;
            self.hook = Hook::Flying {
                at: from,
                way,
                flown: 0.0,
            };
        }
    }

    pub fn towing(&self) -> bool {
        matches!(self.hook, Hook::Caught { .. })
    }

    fn rope(&self) -> Option<Vec3> {
        (self.hook != Hook::Stowed).then_some(self.tip)
    }
}

#[derive(Component)]
pub(crate) enum GrapplePart {
    Rope,
    Hook,
    Body,
}

pub fn setup_grapple(mut commands: Commands, mut library: Library) {
    let hidden = |part| (part, Transform::default(), Visibility::Hidden);
    let rope = library.block([1.0, 0.6, 0.6]);
    let dark = library.coloured("b_background1952", [60, 60, 60]);
    commands.spawn((hidden(GrapplePart::Rope), Mesh3d(rope), MeshMaterial3d(dark)));
    let hook = library.block([5.0, 2.2, 2.2]);
    let metal = library.solid("s_sprite5096_0");
    commands.spawn((hidden(GrapplePart::Hook), Mesh3d(hook), MeshMaterial3d(metal)));
    let body = commands.spawn(hidden(GrapplePart::Body)).id();
    let bodies = [0, 1, 2, 3].map(|part| format!("bodygrappling{part}"));
    for hero in Hero::ALL {
        let look = commands.spawn((Look(hero), ChildOf(body))).id();
        let mut shapes = hero.sitting(&mut library, "grapple", (&bodies, 6.4, [0.0; 3]));
        let below: &[_] = match hero {
            Hero::Franky => &[("fk_grapple_legs", 1.0, LEGS), ("fk_grapple_shoes", 1.0, SHOES)],
            _ => &[("legsgrappling", 6.4, LEGS)],
        };
        for (model, scale, piece) in below {
            shapes.push((library.part(model, [*scale; 3], [0.0; 3]), hero.first(&mut library, *piece)));
        }
        for (mesh, material) in shapes {
            let shape = (Mesh3d(mesh), MeshMaterial3d(material));
            commands.spawn((shape, Transform::default(), ChildOf(look)));
        }
    }
}

/// Where a grip on a vehicle is right now.
fn grip_point(vehicle: &Vehicle, grip: Vec2) -> Vec2 {
    let ahead = direction_vector(vehicle.motion.heading);
    vehicle.position + ahead * grip.x + ahead.perp() * grip.y
}

#[allow(clippy::too_many_arguments)]
pub fn swing(
    mut grapple: ResMut<Grapple>,
    mut presses: ResMut<Presses>,
    collision: Res<CollisionWorld>,
    crime: Res<Crime>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    vehicles: Query<(Entity, &Vehicle)>,
    peds: Query<&Ped>,
    mut figure: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let Ok((mut stepped, mut visibility)) = figure.single_mut() else {
        return;
    };
    let here = player.position();
    match grapple.hook {
        Hook::Stowed => {}
        Hook::Flying { mut at, way, mut flown } => {
            let mut next = None;
            const PIECES: usize = 6;
            for _ in 0..PIECES {
                at += way * HOOK_SPEED / PIECES as f32;
                flown += HOOK_SPEED / PIECES as f32;
                let flat = at.truncate();
                let caught = vehicles
                    .iter()
                    .find(|(_, vehicle)| at.z < vehicle.roof + 8.0 && vehicle.covers(flat, 3.0));
                if let Some((entity, vehicle)) = caught {
                    let ahead = direction_vector(vehicle.motion.heading);
                    let offset = flat - vehicle.position;
                    next = Some(Hook::Caught {
                        vehicle: entity,
                        grip: Vec2::new(offset.dot(ahead), offset.dot(ahead.perp())),
                    });
                    break;
                }
                let wall = collision.blocked(flat.x, flat.y) && at.z < collision.height_at(flat);
                if wall
                    || at.z < 0.0
                    || flown > RANGE
                    || peds.iter().any(|ped| ped.covers(flat, at.z))
                {
                    next = Some(Hook::Stowed);
                    break;
                }
            }
            grapple.tip = at;
            grapple.hook = next.unwrap_or(Hook::Flying { at, way, flown });
            if !crime.alive() || driving.active.is_some() {
                grapple.hook = Hook::Stowed;
            }
            if grapple.towing() {
                *visibility = Visibility::Hidden;
            }
        }
        Hook::Caught { vehicle, grip } => {
            let lets_go = std::mem::take(&mut presses.fire)
                | std::mem::take(&mut presses.jump)
                | std::mem::take(&mut presses.enter);
            let caught = vehicles.get(vehicle).ok().map(|(_, vehicle)| vehicle);
            let open = caught.is_some_and(|vehicle| !vehicle.locked);
            let target = caught
                .map(|vehicle| grip_point(vehicle, grip))
                .filter(|target| target.distance(here) <= ROPE && !lets_go && crime.alive());
            let Some(target) = target else {
                grapple.hook = Hook::Stowed;
                let direction = player.dir;
                player.place(here, direction);
                stepped.jump(player.root());
                *visibility = Visibility::Inherited;
                return;
            };
            grapple.tip = target.extend(DRAG_HEIGHT);
            let rope = target - here;
            if rope.length() > 1.0 {
                player.dir = vector_direction(rope);
            }
            let nearest = if open { 0.0 } else { NEAREST };
            let step = rope.normalize_or_zero() * (rope.length() - nearest).clamp(0.0, PULL);
            let free = |to: Vec2| !blocked_at(&collision, to.x, to.y, 5.0);
            let to = [here + step, here + step.with_y(0.0), here + step.with_x(0.0)]
                .into_iter()
                .find(|to| free(*to))
                .unwrap_or(here);
            player.vel = to - here;
            (player.x, player.y) = to.into();
            stepped.set(player.root());
            if open && caught.is_some_and(|vehicle| vehicle.covers(to, TOUCH)) {
                // `enter_and_leave` comes next and puts them behind the wheel.
                grapple.hook = Hook::Stowed;
                driving.board = Some(vehicle);
            }
        }
    }
}

/// Runs after `show_steps`, so that rope and body follow the smooth positions.
pub fn show_grapple(
    grapple: Res<Grapple>,
    time: Res<Time>,
    figure: Query<&Transform, (With<Player>, Without<GrapplePart>)>,
    mut parts: Query<(&GrapplePart, &mut Transform, &mut Visibility)>,
    mut shown: Local<Vec3>,
) {
    let Ok(figure) = figure.single() else { return };
    let tip = grapple.rope().map(|tip| gm_to_bevy(tip.to_array()));
    let ease = 1.0 - (-25.0 * time.delta_secs()).exp();
    if let Some(tip) = tip {
        *shown = if shown.distance(tip) > 120.0 { tip } else { shown.lerp(tip, ease) };
    }
    let height = if grapple.towing() { DRAG_HEIGHT + 4.0 } else { 23.0 };
    let hand = figure.translation + Vec3::Y * height + figure.rotation * Vec3::new(9.0, 0.0, 3.0);
    for (part, mut transform, mut visibility) in &mut parts {
        let visible = match part {
            GrapplePart::Body => grapple.towing(),
            _ => tip.is_some(),
        };
        visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
        let line = *shown - hand;
        let along = Quat::from_rotation_arc(Vec3::X, line.normalize_or(Vec3::X));
        *transform = match part {
            GrapplePart::Rope => Transform {
                translation: hand + line / 2.0,
                rotation: along,
                scale: Vec3::new(line.length(), 1.0, 1.0),
            },
            GrapplePart::Hook => Transform::from_translation(*shown).with_rotation(along),
            GrapplePart::Body => Transform {
                translation: figure.translation + Vec3::Y * DRAG_HEIGHT,
                ..*figure
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_hook_at_a_time() {
        let mut grapple = Grapple::default();
        assert!(grapple.rope().is_none());
        grapple.fire(Vec3::ZERO, Vec3::X);
        grapple.fire(Vec3::ONE, Vec3::Y);
        assert_eq!(grapple.rope(), Some(Vec3::ZERO));
        assert!(!grapple.towing());
    }
}
