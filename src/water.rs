//! The sea around Seaside City as Crimelife 3 has it: waves that roll, surf
//! that breaks on the beaches, and what swimmers and the jet ski stir up.

use bevy::prelude::*;
use rand::Rng;

use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::physics::direction_vector;
use crate::player::{FollowCamera, PlayerBody, PlayerShadow, PlayerState};
use crate::vehicles::{DrivingState, Vehicle};

/// `obj_SkySea` turns `tex_sea` on by half a frame a step.
pub const SEA_FRAMES: usize = 14;
const SEA_PACE: f32 = 0.5;
/// The surf of the coast pieces, `tex_seaside`, by 0.15.
pub const SURF_FRAMES: usize = 10;
const SURF_PACE: f32 = 0.15;
/// The sea lies this far below the ground.
const SEA_LEVEL: f32 = -3.0;
/// `object5586` is drawn at -2.5, the jet ski's wake just above it.
const RIPPLE_LEVEL: f32 = -2.5;
const WAKE_LEVEL: f32 = -2.3;
/// The jet ski throws up water and leaves a wake above this speed.
const SPRAYING: f32 = 4.0;

/// One drop of `object5602`, thrown up where something hits the water.
#[derive(Message, Clone, Copy)]
pub struct Splash(pub Vec2);

/// The pictures that the sea and the surf go through.
#[derive(Resource)]
pub struct Sea {
    pub frames: Vec<Handle<Image>>,
    pub material: Handle<StandardMaterial>,
    pub surf: Vec<Handle<Image>>,
    pub surf_materials: Vec<Handle<StandardMaterial>>,
}

/// How far the waves and the surf have rolled on.
#[derive(Resource, Default)]
pub struct Waves {
    sea: f32,
    surf: f32,
}

impl Waves {
    fn roll(&mut self) {
        self.sea = (self.sea + SEA_PACE) % SEA_FRAMES as f32;
        self.surf = (self.surf + SURF_PACE) % SURF_FRAMES as f32;
    }

    fn frames(&self) -> (usize, usize) {
        (self.sea as usize, self.surf as usize)
    }
}

/// `object5602`: a splash that jumps up and fades, always facing the camera.
#[derive(Component)]
pub struct Spray {
    at: Vec2,
    z: f32,
    rise: f32,
    alpha: f32,
    size: f32,
}

impl Spray {
    fn new(at: Vec2, rng: &mut impl Rng) -> Self {
        let jitter = Vec2::new(rng.gen_range(-6.0..6.0), rng.gen_range(-6.0..6.0));
        Self {
            at: at + jitter,
            z: 0.0,
            rise: rng.gen_range(0.0..3.0),
            alpha: 1.0,
            size: rng.gen_range(0.0..6.0),
        }
    }

    /// One step: up, and back down onto the water, fading all the while.
    fn step(&mut self) -> bool {
        self.z = (self.z + self.rise).max(0.0);
        self.rise -= 0.5;
        self.alpha -= 0.05;
        self.alpha >= 0.1
    }

    fn place(&self) -> Transform {
        let (width, height) = (6.0 + 2.0 * self.size, 6.0 + self.size);
        let middle = [self.at.x, self.at.y, SEA_LEVEL + self.z + height / 2.0];
        Transform::from_translation(gm_to_bevy(middle)).with_scale(Vec3::new(width, height, 1.0))
    }
}

/// `object5586`: the rings around a swimmer, played from frame 4 back to 0.
#[derive(Component)]
pub struct Ripple(f32);

/// `object5584`: the foam behind the jet ski.
#[derive(Component)]
pub struct Wake(Entity);

/// Splashes as the player goes into the water, and rings while swimming.
pub fn stir_water(
    mut commands: Commands,
    mut library: Library,
    player: Res<PlayerState>,
    mut was_swimming: Local<bool>,
    mut splashes: MessageWriter<Splash>,
    ripples: Query<(), With<Ripple>>,
) {
    let swimming = player.swimming();
    let speed = player.vel.length();
    if swimming && !*was_swimming && speed > 0.0 {
        for _ in 0..3 {
            splashes.write(Splash(player.position()));
        }
    }
    *was_swimming = swimming;
    if swimming && speed > 1.0 && ripples.is_empty() {
        let at = player.position();
        commands.spawn((
            Ripple(4.0),
            Mesh3d(library.floor([-15.0; 2], [15.0; 2])),
            MeshMaterial3d(library.glowing("s_sprite5100_4")),
            Transform::from_translation(gm_to_bevy([at.x, at.y, RIPPLE_LEVEL])),
        ));
    }
}

/// The jet ski throws up water to both sides and draws its wake.
pub fn race_jet_skis(
    mut commands: Commands,
    mut library: Library,
    driving: Res<DrivingState>,
    mut splashes: MessageWriter<Splash>,
    vehicles: Query<(Entity, &Vehicle)>,
    mut wakes: Query<(Entity, &Wake, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let mut rng = rand::thread_rng();
    for (entity, wake, mut place, mut visibility, mut material) in &mut wakes {
        let Ok((_, vehicle)) = vehicles.get(wake.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let speed = vehicle.motion.speed();
        // `object5581jetski`, the one that is ridden, sprays and leaves a wake.
        let racing = driving.active == Some(wake.0) && speed > SPRAYING;
        visibility.set_if_neq(if racing { Visibility::Inherited } else { Visibility::Hidden });
        if !racing {
            continue;
        }
        let ahead = direction_vector(vehicle.motion.heading);
        let side = ahead.perp();
        for way in [-1.0, 1.0] {
            splashes.write(Splash(vehicle.position + side * 15.0 * way));
        }
        // A floor from `-140 - speed * 7` to 30 along it, 50 wide.
        let front = vehicle.position + ahead * 30.0;
        *place = Transform::from_translation(gm_to_bevy([front.x, front.y, WAKE_LEVEL]))
            .with_rotation(Quat::from_rotation_y(vehicle.motion.heading.to_radians()))
            .with_scale(Vec3::new(170.0 + speed * 7.0, 1.0, 1.0));
        material.0 = library.tinted(&format!("s_sprite5099_{}", rng.gen_range(0..3)), [255; 3], 153);
    }
    for (entity, vehicle) in &vehicles {
        if vehicle.spec.floats() && !wakes.iter().any(|wake| wake.1 .0 == entity) {
            commands.spawn((
                Wake(entity),
                Mesh3d(library.floor([-1.0, -25.0], [0.0, 25.0])),
                MeshMaterial3d(library.tinted("s_sprite5099_0", [255; 3], 153)),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
}

/// Throw up new splashes and let the old ones and the rings fade.
pub fn splash_about(
    mut commands: Commands,
    mut library: Library,
    mut splashes: MessageReader<Splash>,
    mut sprays: Query<(Entity, &mut Spray, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
    mut ripples: Query<(Entity, &mut Ripple, &mut MeshMaterial3d<StandardMaterial>), Without<Spray>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut spray, mut place, mut material) in &mut sprays {
        if !spray.step() {
            commands.entity(entity).despawn();
            continue;
        }
        let rotation = place.rotation;
        *place = spray.place().with_rotation(rotation);
        material.0 = spray_material(&mut library, spray.alpha);
    }
    for (entity, mut ripple, mut material) in &mut ripples {
        // `sgee -= 0.2`; gone below 0.
        ripple.0 -= 0.2;
        if ripple.0 < 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        material.0 = library.glowing(&format!("s_sprite5100_{}", ripple.0 as usize));
    }
    for splash in splashes.read() {
        let spray = Spray::new(splash.0, &mut rng);
        commands.spawn((
            // `d3d_draw_wall(0, -3-size, 0, 0, 3+size, 6+size)`, from the water up.
            Mesh3d(library.standing_picture()),
            MeshMaterial3d(spray_material(&mut library, spray.alpha)),
            spray.place(),
            spray,
        ));
    }
}

/// Added light fades with its alpha; twenty shades are shared by all drops.
fn spray_material(library: &mut Library, alpha: f32) -> Handle<StandardMaterial> {
    let shade = ((alpha.clamp(0.0, 1.0) * 20.0).round() * 255.0 / 20.0) as u8;
    library.shining("s_sprite5116_0", [shade; 3])
}

/// Runs after the camera has moved.
pub fn face_spray(
    camera: Query<&Transform, (With<FollowCamera>, Without<Spray>)>,
    mut sprays: Query<&mut Transform, With<Spray>>,
) {
    let Ok(camera) = camera.single() else { return };
    for mut place in &mut sprays {
        place.rotation = camera.rotation;
    }
}

/// The sea and the surf roll on.
pub fn roll_waves(
    mut waves: ResMut<Waves>,
    sea: Option<Res<Sea>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let before = waves.frames();
    waves.roll();
    let (frame, surf) = waves.frames();
    let Some(sea) = sea else { return };
    if frame != before.0 {
        if let Some(mut material) = materials.get_mut(&sea.material) {
            material.base_color_texture = Some(sea.frames[frame].clone());
        }
    }
    if surf != before.1 {
        for handle in &sea.surf_materials {
            if let Some(mut material) = materials.get_mut(handle) {
                material.base_color_texture = Some(sea.surf[surf].clone());
            }
        }
    }
}

/// In the water only the swimmer's upper body and thighs are drawn, and
/// nothing throws a shadow on the waves.
pub fn dress_swimmer(
    player: Res<PlayerState>,
    body: Option<Res<PlayerBody>>,
    mut parts: Query<&mut Visibility, Without<PlayerShadow>>,
    mut shadows: Query<&mut Visibility, With<PlayerShadow>>,
) {
    let Some(body) = body else { return };
    let shown = if player.swimming() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let knees = body.sockets.iter().flat_map(|sockets| sockets.knees.iter().flatten());
    for knee in knees {
        if let Ok(mut visibility) = parts.get_mut(*knee) {
            visibility.set_if_neq(shown);
        }
    }
    for mut visibility in &mut shadows {
        visibility.set_if_neq(shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_and_the_surf_roll_at_the_originals_pace() {
        let mut waves = Waves::default();
        let mut seen = Vec::new();
        for _ in 0..28 {
            waves.roll();
            seen.push(waves.frames().0);
        }
        // Each of the 14 frames for two steps, and round again.
        assert_eq!(seen.iter().filter(|frame| **frame == 5).count(), 2);
        assert_eq!(waves.frames().0, 0);
        let mut waves = Waves::default();
        for _ in 0..20 {
            waves.roll();
        }
        assert_eq!(waves.frames().1, 3, "0.15 a step");
    }

    #[test]
    fn a_splash_jumps_and_fades_on_the_water() {
        let mut rng = rand::thread_rng();
        for _ in 0..50 {
            let mut spray = Spray::new(Vec2::ZERO, &mut rng);
            assert!(spray.at.length() < 9.0);
            let mut steps = 0;
            while spray.step() {
                steps += 1;
                assert!(spray.z >= 0.0);
            }
            assert!((17..=18).contains(&steps), "alpha 1 falls by 0.05 to below 0.1");
            assert_eq!(spray.z, 0.0, "back down on the water");
        }
    }
}
