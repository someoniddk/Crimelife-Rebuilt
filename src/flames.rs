//! Crimelife 2's flamethrower, and people on fire.
//!
//! The flamethrower shoots `object2683`: a flame that flies off ahead of the
//! player, slows down, grows and goes up in smoke once its fifteen pictures
//! have been shown. Whoever it touches catches fire. Those who burn, from it
//! or from a Molotov, are Crimelife 3's `burningman`: the flames that stand on
//! them are drawn here, and `npcs.rs` makes them run.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::dialog::Dialogs;
use crate::effects::Effect;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::npcs::{Cause, Harm, Ped};
use crate::paint::Paint;
use crate::player::FollowCamera;
use crate::ragdoll::Ragdoll;
use crate::steps::Stepped;
use crate::world::CollisionWorld;

/// The waist of somebody who lies on the ground is this high.
const LIES: f32 = 4.0;

/// `object2683`: fifteen pictures of `sprite2395`, 0.6 of one a step.
const JET_FRAMES: usize = 15;
const JET_PICTURES_A_STEP: f32 = 0.6;
const JET_FRICTION: f32 = 0.1;
const JET_GROWTH: f32 = 0.3;
/// Its wall goes from 14 to 32 above the ground, and 8 to either side; all
/// of it grows by `size`.
const JET_LOW: f32 = 14.0;
const JET_HIGH: f32 = 32.0;
const JET_HALF: f32 = 8.0;
/// Somebody this close to its middle, more as it grows, catches fire.
const JET_REACH: f32 = 10.0;
/// The flame on a burning man: `sprite2588`, one of its first fifteen
/// pictures at random each step, 24 wide and 40 high and up to 8 more.
const FIRE_FRAMES: usize = 15;
const FIRE_WIDTH: f32 = 24.0;
const FIRE_HEIGHT: f32 = 40.0;
const FIRE_GROWTH: f32 = 8.0;

/// For so many steps after the last flame the flamethrower still roars: it
/// shoots one every second step.
const ROARS_ON: u32 = 3;

/// Whether the flamethrower is being fired, for its sound.
#[derive(Resource, Default)]
pub struct Roar {
    steps: u32,
}

/// The flamethrower catches when it begins to fire, roars while it does and
/// dies away when it stops.
pub fn roar(mut roar: ResMut<Roar>, mut sprays: MessageReader<Spray>, audio: Res<GameAudio>) {
    if sprays.read().count() > 0 {
        if roar.steps == 0 {
            audio.play(Sfx::FlameIgnite);
        }
        roar.steps = ROARS_ON;
    } else if roar.steps > 0 {
        roar.steps -= 1;
        if roar.steps == 0 {
            audio.play(Sfx::FlameRelease);
        }
    }
}

/// The loops of the flamethrower and of the nearest fire, every frame. Both
/// rest while the game stands still behind a dialog or the menu.
pub fn sound_flames(
    roar: Res<Roar>,
    dialogs: Res<Dialogs>,
    audio: Res<GameAudio>,
    player: Res<crate::player::PlayerState>,
    peds: Query<&Ped>,
) {
    let still = dialogs.busy() || dialogs.menu_open();
    audio.flamethrower(roar.steps > 0 && !still);
    let here = player.position();
    let nearest = peds
        .iter()
        .filter(|ped| ped.in_flames())
        .map(|ped| ped.position.distance(here))
        .min_by(f32::total_cmp);
    audio.fire(nearest.filter(|_| !still));
}

/// The flamethrower is fired: from where, which way, and how fast the flame
/// goes, `8 + cam_par.speed * 1.5`.
#[derive(Message, Clone, Copy)]
pub struct Spray {
    pub from: Vec3,
    pub direction: f32,
    pub speed: f32,
}

/// One flame of the flamethrower.
#[derive(Component)]
pub(crate) struct Jet {
    at: Vec2,
    /// Where its shooter stands.
    ground: f32,
    way: Vec2,
    speed: f32,
    size: f32,
    pictures: f32,
}

impl Jet {
    fn new(spray: &Spray, rng: &mut impl Rng) -> Self {
        // `cam_par.direction - 6 + random(12)`, `size = random(2)`.
        let direction = spray.direction - 6.0 + rng.gen_range(0.0..12.0);
        Self {
            at: spray.from.truncate(),
            ground: spray.from.z,
            way: crate::physics::direction_vector(direction),
            speed: spray.speed,
            size: rng.gen_range(0.0..2.0),
            pictures: 0.0,
        }
    }

    /// One step; false once it has gone.
    fn fly(&mut self, world: &CollisionWorld) -> bool {
        self.pictures += JET_PICTURES_A_STEP;
        self.size += JET_GROWTH;
        let next = self.at + self.way * self.speed;
        self.speed = (self.speed - JET_FRICTION).max(0.0);
        if world.blocked(next.x, next.y) {
            return false;
        }
        self.at = next;
        (self.pictures as usize) < JET_FRAMES
    }

    fn reaches(&self, position: Vec2) -> bool {
        self.at.distance(position) < JET_REACH + self.size
    }

    fn picture(&self) -> String {
        format!("cl2_s2395_{}", (self.pictures as usize).min(JET_FRAMES - 1))
    }

    fn place(&self) -> Transform {
        let middle = self.ground + (JET_LOW + JET_HIGH) / 2.0 + self.size;
        let size = Vec3::new((JET_HALF + self.size) * 2.0, JET_HIGH - JET_LOW, 1.0);
        Transform::from_translation(gm_to_bevy([self.at.x, self.at.y, middle])).with_scale(size)
    }
}

/// The fire that stands on somebody who burns.
#[derive(Component)]
pub(crate) struct Fire {
    owner: Entity,
    /// `size = random(8)`.
    size: f32,
}

/// Load the pictures before the first flame, so that it does not stutter.
pub fn setup_flames(mut library: Library) {
    for frame in 0..JET_FRAMES {
        library.glowing(&format!("cl2_s2395_{frame}"));
    }
    for frame in 0..FIRE_FRAMES {
        library.glowing(&format!("s_sprite2588_{frame}"));
    }
}

/// Puts fire on `owner`, who has started to burn.
pub fn set_alight(commands: &mut Commands, library: &mut Library, owner: Entity) {
    let size = rand::thread_rng().gen_range(0.0..FIRE_GROWTH);
    commands.spawn((
        Fire { owner, size },
        // `d3d_draw_wall(0, -12-size, 0, 0, 12+size, 40+size)`: from the ground up.
        Mesh3d(library.standing_picture()),
        MeshMaterial3d(library.glowing("s_sprite2588_0")),
        Transform::from_scale(Vec3::ZERO),
    ));
}

pub fn spray(mut commands: Commands, mut library: Library, mut sprays: MessageReader<Spray>) {
    let mut rng = rand::thread_rng();
    for spray in sprays.read() {
        let jet = Jet::new(spray, &mut rng);
        let start = jet.place();
        commands.spawn((
            // `d3d_draw_wall(0, -8-size, 14+size, 0, 8+size, 32+size)`, which
            // turns the stored flame up.
            Mesh3d(library.standing_picture()),
            MeshMaterial3d(library.glowing(&jet.picture())),
            jet,
            Stepped::new(start),
            start,
        ));
    }
}

/// Flames fly on and set people alight; the fire on those who burn flickers,
/// and goes out with them.
#[allow(clippy::type_complexity)]
pub fn burn_on(
    mut commands: Commands,
    mut library: Library,
    world: Res<CollisionWorld>,
    mut effects: MessageWriter<Effect>,
    mut harm: MessageWriter<Harm>,
    peds: Query<(Entity, &Ped)>,
    mut jets: Query<(Entity, &mut Jet, &mut Stepped, &mut MeshMaterial3d<Paint>)>,
    mut fires: Query<(Entity, &Fire, &mut MeshMaterial3d<Paint>), Without<Jet>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut jet, mut stepped, mut material) in &mut jets {
        if !jet.fly(&world) {
            // `objSmoke2`.
            effects.write(Effect::Smoke {
                at: jet.at,
                z: jet.ground + JET_LOW + jet.size,
                size: rng.gen_range(0.0..8.0),
            });
            commands.entity(entity).despawn();
            continue;
        }
        for (target, ped) in &peds {
            if ped.can_be_hit() && !ped.burning() && jet.reaches(ped.position) {
                harm.write(Harm {
                    target,
                    cause: Cause::Fire,
                    push: Vec2::ZERO,
                    by_player: true,
                    hit: None,
                });
            }
        }
        stepped.set(jet.place());
        material.0 = library.glowing(&jet.picture());
    }
    for (entity, fire, mut material) in &mut fires {
        if !peds.get(fire.owner).is_ok_and(|(_, ped)| ped.in_flames()) {
            commands.entity(entity).despawn();
            continue;
        }
        let frame = rng.gen_range(0..FIRE_FRAMES);
        material.0 = library.glowing(&format!("s_sprite2588_{frame}"));
    }
}

/// Flames face the camera; the fire stands where its owner is. Runs after the
/// camera has moved.
#[allow(clippy::type_complexity)]
pub fn face_flames(
    camera: Query<&Transform, (With<FollowCamera>, Without<Jet>, Without<Fire>)>,
    owners: Query<(&Transform, Option<&Ragdoll>), (With<Ped>, Without<Jet>, Without<Fire>)>,
    limbs: Query<&Transform, (Without<Ped>, Without<Jet>, Without<Fire>)>,
    mut jets: Query<&mut Transform, (With<Jet>, Without<Fire>)>,
    mut fires: Query<(&Fire, &mut Transform), Without<Jet>>,
) {
    let Ok(camera) = camera.single() else { return };
    for mut transform in &mut jets {
        transform.rotation = camera.rotation;
    }
    for (fire, mut transform) in &mut fires {
        let Ok((owner, limp)) = owners.get(fire.owner) else { continue };
        // Whoever is limp may be in the air, or on a roof.
        let from = limp.and_then(|limp| limp.waist(owner, &limbs)).map_or(owner.translation, |waist| {
            Vec3::new(waist.x, (waist.y - LIES).max(owner.translation.y), waist.z)
        });
        let height = FIRE_HEIGHT + fire.size;
        let width = FIRE_WIDTH + fire.size * 2.0;
        // From the ground up, as `d3d_draw_wall(0, -12-size, 0, 0, 12+size,
        // 40+size)` stands.
        *transform = Transform::from_translation(from + Vec3::Y * height / 2.0)
            .with_rotation(camera.rotation)
            .with_scale(Vec3::new(width, height, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::town_collision;
    use rand::SeedableRng;

    #[test]
    fn a_flame_flies_slows_down_grows_and_goes_out() {
        let world = town_collision();
        let mut rng = rand::rngs::StdRng::seed_from_u64(3);
        let spray = Spray { from: Vec3::new(3881.0, 6352.0, 0.0), direction: 0.0, speed: 8.0 };
        let mut jet = Jet::new(&spray, &mut rng);
        let start = jet.at;
        let mut steps = 0;
        while jet.fly(&world) {
            steps += 1;
            assert!(steps < 100);
        }
        // Fifteen pictures at 0.6 a step.
        assert!(steps <= 25, "{steps}");
        assert!(jet.size > 7.0 && jet.speed < 8.0);
        let flown = start.distance(jet.at);
        assert!(flown > 20.0, "{flown}");
        assert!(jet.reaches(jet.at + Vec2::new(JET_REACH + 6.0, 0.0)));
        assert!(!jet.reaches(jet.at + Vec2::new(JET_REACH + jet.size + 1.0, 0.0)));
    }

    #[test]
    fn flames_do_not_go_through_walls() {
        let world = town_collision();
        // Straight at a wall, from beside it.
        let mut wall = None;
        'search: for x in (2000..6000).step_by(8) {
            for y in (2000..6000).step_by(8) {
                let (x, y) = (x as f32, y as f32);
                if !world.blocked(x, y) && world.blocked(x + 30.0, y) {
                    wall = Some(Vec2::new(x, y));
                    break 'search;
                }
            }
        }
        let wall = wall.expect("a wall in the town");
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let spray = Spray { from: wall.extend(0.0), direction: 0.0, speed: 8.0 };
        let mut jet = Jet::new(&spray, &mut rng);
        jet.way = Vec2::X;
        while jet.fly(&world) {}
        assert!(!world.blocked(jet.at.x, jet.at.y));
        assert!(jet.at.x < wall.x + 30.0);
    }
}
