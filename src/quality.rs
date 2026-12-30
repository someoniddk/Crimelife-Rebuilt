//! What the page of performance changes about the picture (the user's wish, not
//! in the original): a smaller 3D picture below a sharp HUD, no scenery behind
//! the haze, and a limit to the frames per second.

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::image::ImageSampler;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::{PrimaryWindow, WindowRef};
use std::time::{Duration, Instant};

use crate::player::FollowCamera;
use crate::settings::{Settings, DISTANCES};

/// A piece of town that never moves: how far it reaches from its middle.
#[derive(Component)]
pub struct Scenery {
    middle: Vec3,
    reach: f32,
}

impl Scenery {
    /// Of a mesh that stands at `place`, unturned.
    pub fn of(mesh: &Mesh, place: Vec3) -> Self {
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            return Self { middle: place, reach: f32::MAX };
        };
        let corners = |start: Vec3, pick: fn(Vec3, Vec3) -> Vec3| points.iter().map(|at| Vec3::from(*at)).fold(start, pick);
        let (low, high) = (corners(Vec3::MAX, Vec3::min), corners(Vec3::MIN, Vec3::max));
        Self { middle: place + (low + high) / 2.0, reach: (high - low).length() / 2.0 }
    }

    fn within(&self, eye: Vec3, far: f32) -> bool {
        self.middle.distance(eye) - self.reach < far
    }
}

/// Leaves out what the haze hides wholly. At the furthest distance everything
/// stays, as its outlines are seen against the sky.
pub fn hide_far_scenery(
    settings: Res<Settings>,
    camera: Query<&Transform, With<FollowCamera>>,
    mut scenery: Query<(&Scenery, &mut Visibility)>,
    mut before: Local<Option<(Vec3, usize, usize)>>,
) {
    let Ok(camera) = camera.single() else { return };
    let eye = camera.translation;
    let count = scenery.iter().len();
    // Nothing changes much within a few steps.
    if before.is_some_and(|(at, distance, had)| {
        at.distance(eye) < SLACK && distance == settings.distance && had == count
    }) {
        return;
    }
    *before = Some((eye, settings.distance, count));
    let far = if settings.sees_all() { f32::INFINITY } else { DISTANCES[settings.distance].1[1] + SLACK };
    for (piece, mut visibility) in &mut scenery {
        let show = if piece.within(eye, far) { Visibility::Inherited } else { Visibility::Hidden };
        visibility.set_if_neq(show);
    }
}

const SLACK: f32 = 20.0;

/// The small picture, and what shows it in the window.
#[derive(Resource)]
pub struct SmallPicture {
    image: Handle<Image>,
    camera: Entity,
    node: Entity,
}

fn small(size: UVec2, percent: u32) -> UVec2 {
    (size * percent / 100).max(UVec2::ONE)
}

/// Draws the town smaller and stretches it over the window. HUD and menus are
/// drawn on top as large as ever.
pub fn shrink_picture(
    mut commands: Commands,
    settings: Res<Settings>,
    mut images: ResMut<Assets<Image>>,
    picture: Option<Res<SmallPicture>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut RenderTarget, With<FollowCamera>>,
) {
    let (Ok(window), Ok(mut target)) = (windows.single(), cameras.single_mut()) else { return };
    // In a headset the picture is as large as its lenses want it.
    let percent = if crate::in_headset() { 100 } else { settings.resolution() };
    if percent == 100 {
        if let Some(picture) = picture {
            *target = RenderTarget::Window(WindowRef::Primary);
            commands.entity(picture.camera).despawn();
            commands.entity(picture.node).despawn();
            commands.remove_resource::<SmallPicture>();
        }
        return;
    }
    let size = small(window.physical_size(), percent);
    if picture.as_ref().and_then(|picture| images.get(&picture.image)).is_some_and(|image| image.size() == size) {
        return;
    }
    let extent = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    let mut image = Image::new_fill(
        extent,
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image.sampler = ImageSampler::linear();
    let image = images.add(image);
    *target = RenderTarget::Image(image.clone().into());
    if let Some(picture) = picture {
        // Another size of the window.
        commands.entity(picture.node).insert(ImageNode::new(image.clone()));
        commands.insert_resource(SmallPicture { image, camera: picture.camera, node: picture.node });
        return;
    }
    // Sees nothing but the HUD.
    let camera = commands.spawn((Camera2d, Camera { order: 1, ..default() }, Msaa::Off, RenderLayers::none())).id();
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let node = commands.spawn((ImageNode::new(image.clone()), whole, GlobalZIndex(i32::MIN))).id();
    commands.insert_resource(SmallPicture { image, camera, node });
}

/// When the next frame may begin.
fn next_frame(due: Instant, now: Instant, frame: Duration) -> Instant {
    // Whoever is late does not hurry afterwards.
    if now > due + frame { now + frame } else { due + frame }
}

/// Waits at the end of a frame that was faster than wanted.
pub fn limit_frames(settings: Res<Settings>, mut due: Local<Option<Instant>>) {
    let Some(frames) = settings.frame_limit().filter(|_| !crate::in_headset()) else {
        *due = None;
        return;
    };
    let now = Instant::now();
    let until = due.unwrap_or(now);
    if until > now {
        std::thread::sleep(until - now);
    }
    *due = Some(next_frame(until, Instant::now(), Duration::from_secs_f64(1.0 / frames as f64)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_scenery_is_measured_to_its_edge() {
        let points = vec![[-10.0, 0.0, 0.0], [30.0, 0.0, 0.0], [10.0, 0.0, 5.0]];
        let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points);
        let piece = Scenery::of(&mesh, Vec3::X * 100.0);
        assert!((piece.middle - Vec3::new(110.0, 0.0, 2.5)).length() < 0.01);
        assert!(piece.within(Vec3::ZERO, 95.0) && !piece.within(Vec3::ZERO, 80.0));
        assert!(piece.within(Vec3::ZERO, f32::INFINITY));
    }

    #[test]
    fn scenery_comes_and_goes_with_the_player_and_the_setting() {
        let mut app = App::new();
        let mut settings = Settings::default();
        settings.distance = 0;
        app.insert_resource(settings).add_systems(Update, hide_far_scenery);
        let eye = app.world_mut().spawn((FollowCamera, Transform::default())).id();
        let piece = |x: f32| (Scenery { middle: Vec3::X * x, reach: 10.0 }, Visibility::default());
        let pieces = [500.0, 4000.0].map(|x| app.world_mut().spawn(piece(x)).id());
        let seen = |app: &mut App| {
            app.update();
            pieces.map(|piece| *app.world().get::<Visibility>(piece).unwrap() != Visibility::Hidden)
        };
        assert_eq!(seen(&mut app), [true, false]);
        app.world_mut().get_mut::<Transform>(eye).unwrap().translation = Vec3::X * 3800.0;
        assert_eq!(seen(&mut app), [false, true]);
        app.world_mut().resource_mut::<Settings>().distance = 2;
        assert_eq!(seen(&mut app), [true, true]);
    }

    #[test]
    fn frames_keep_their_beat() {
        let start = Instant::now();
        let frame = Duration::from_millis(10);
        assert_eq!(next_frame(start, start + frame / 2, frame), start + frame);
        assert_eq!(next_frame(start, start + frame * 5, frame), start + frame * 6);
        assert_eq!(small(UVec2::new(1920, 1080), 50), UVec2::new(960, 540));
        assert_eq!(small(UVec2::new(1, 1), 50), UVec2::ONE);
    }
}
