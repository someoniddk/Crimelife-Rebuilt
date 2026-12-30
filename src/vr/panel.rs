//! The flat things of the game in a headset: menus and films on a large
//! screen, the HUD in front of the eyes or over the wrist, and a laser out of
//! the hand to click with.

use bevy::asset::{embedded_asset, embedded_path, AssetPath, RenderAssetUsages};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::RenderTarget;
use bevy::image::ImageSampler;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat, TextureUsages,
};
use bevy::shader::ShaderRef;
use bevy_mod_xr::session::XrTrackingRoot;

use super::control::Comfort;
use super::input::{Hands, HandsRead, LEFT};
use super::rules::{pressed, OneEuro, TRIGGER};
use super::{yaw_of, Body, Scene, LAYER};
use crate::dialog::Dialogs;
use crate::pad::touch::Touch;
use crate::physics::turn_between;
use crate::player::FollowCamera;

/// Of the picture, twice the screen of the original.
pub const SIZE: UVec2 = UVec2::new(1280, 960);
/// How wide it is and how far away, in metres.
const SCREEN: [f32; 2] = [3.0, 2.4];
const MENU: [f32; 2] = [1.7, 1.5];
const HUD: [f32; 2] = [1.75, 1.7];
const WRIST: f32 = 0.34;
/// A panel comes along when somebody looks this many degrees past it.
const PAST: f32 = 65.0;

/// A picture or a colour that nothing hides.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct Glass {
    #[uniform(0)]
    pub colour: LinearRgba,
    #[texture(1)]
    #[sampler(2)]
    pub picture: Option<Handle<Image>>,
    /// The higher, the later it is drawn.
    pub level: f32,
}

fn shader() -> ShaderRef {
    AssetPath::from_path_buf(embedded_path!("glass.wgsl")).with_source("embedded").into()
}

impl Material for Glass {
    fn vertex_shader() -> ShaderRef {
        shader()
    }

    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn depth_bias(&self) -> f32 {
        self.level
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let corners = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?;
        descriptor.vertex.buffers = vec![corners];
        descriptor.primitive.cull_mode = None;
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_compare = Some(CompareFunction::Always);
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

/// What the panel is for right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shows {
    #[default]
    Screen,
    /// A menu, a message or the map, with the town around it.
    Menu,
    Hud,
    Wrist,
}

#[derive(Resource)]
struct Panel {
    picture: Handle<Image>,
    shows: Shows,
    /// It has to be put in front of the player first.
    fresh: bool,
    /// Where the HUD looks from.
    calm: OneEuro,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Piece {
    Panel,
    Ray,
    Dot,
    /// Black before the eyes, for a head in a wall.
    Curtain,
    Hand(usize),
}

/// Draws HUD and menus, unless the camera of the flat game does.
#[derive(Component)]
struct FlatCamera;

pub struct PanelPlugin;

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "glass.wgsl");
        app.add_plugins(MaterialPlugin::<Glass>::default())
            .add_systems(PostStartup, setup)
            .add_systems(PreUpdate, point.after(HandsRead).before(crate::pad::read_pad).after(bevy::input::InputSystems))
            .add_systems(PostUpdate, (choose_camera, place).chain().before(bevy::transform::TransformSystems::Propagate));
    }
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut glasses: ResMut<Assets<Glass>>,
    root: Query<Entity, With<XrTrackingRoot>>,
) {
    let Ok(root) = root.single() else { return };
    let size = Extent3d { width: SIZE.x, height: SIZE.y, depth_or_array_layers: 1 };
    let clear = [0, 0, 0, 0];
    let format = TextureFormat::Rgba8UnormSrgb;
    let mut picture = Image::new_fill(size, TextureDimension::D2, &clear, format, RenderAssetUsages::default());
    picture.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    picture.sampler = ImageSampler::linear();
    let picture = images.add(picture);
    commands.spawn((
        FlatCamera,
        Camera2d,
        Camera { order: 1, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
        RenderTarget::Image(picture.clone().into()),
        Msaa::Off,
        RenderLayers::none(),
    ));
    let whole = meshes.add(Rectangle::new(1.0, 1.0));
    let block = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let blue = LinearRgba::new(0.25, 0.65, 1.0, 0.8);
    let skin = LinearRgba::new(0.55, 0.32, 0.2, 1.0);
    for (piece, mesh, colour, picture, level) in [
        (Piece::Curtain, &whole, LinearRgba::BLACK, None, 9000.0),
        (Piece::Panel, &whole, LinearRgba::WHITE, Some(picture.clone()), 10000.0),
        (Piece::Ray, &block, blue, None, 11000.0),
        (Piece::Dot, &whole, LinearRgba::WHITE, None, 12000.0),
        (Piece::Hand(0), &block, skin, None, 11500.0),
        (Piece::Hand(1), &block, skin, None, 11500.0),
    ] {
        commands.spawn((
            piece,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(glasses.add(Glass { colour, picture, level })),
            Transform::default(),
            Visibility::Hidden,
            RenderLayers::layer(LAYER),
            NoFrustumCulling,
            ChildOf(root),
        ));
    }
    commands.insert_resource(Panel { picture, shows: Shows::Screen, fresh: true, calm: OneEuro::new(0.6, 0.6) });
}

/// The point of the panel, from its middle and up to 0.5 away, that a ray
/// meets, and how far away.
fn meets(panel: &Transform, from: Vec3, way: Vec3) -> Option<(Vec2, f32)> {
    let normal = panel.rotation * Vec3::Z;
    let towards = way.dot(normal);
    // From behind there is nothing to click on.
    if towards > -1e-3 {
        return None;
    }
    let far = (panel.translation - from).dot(normal) / towards;
    let at = panel.rotation.inverse() * (from + way * far - panel.translation) / panel.scale;
    (far > 0.0 && at.x.abs() <= 0.5 && at.y.abs() <= 0.5).then_some((at.truncate(), far))
}

/// The hand that pulled its trigger last clicks, wherever its laser points.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn point(
    panel: Option<Res<Panel>>,
    comfort: Res<Comfort>,
    mut hands: ResMut<Hands>,
    mut touch: ResMut<Touch>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    (mut side, mut down, mut last): (Local<Option<usize>>, Local<[bool; 2]>, Local<Option<IVec2>>),
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility)>,
) {
    let Some(panel) = panel else { return };
    let works = matches!(panel.shows, Shows::Screen | Shows::Menu);
    let before = *down;
    for hand in 0..2 {
        down[hand] = pressed(before[hand], hands.each[hand].trigger, TRIGGER);
        if down[hand] && !before[hand] {
            *side = Some(hand);
        }
    }
    let side = side.unwrap_or(comfort.gun_hand());
    let hand = hands.each[side];
    let way = hand.turn * Vec3::NEG_Z;
    let plane = pieces.iter().find(|(piece, ..)| **piece == Piece::Panel).map(|(_, at, _)| *at);
    let hit = plane.filter(|_| works && hand.seen).and_then(|plane| meets(&plane, hand.at, way));
    let spot = hit.map(|(at, _)| (Vec2::new(0.5 + at.x, 0.5 - at.y)) * SIZE.as_vec2());
    touch.pointer = spot;
    // A little tick for each thing that it goes over would need to know the
    // menu; for every few letters it does as well.
    let tick = spot.map(|at| (at / 48.0).as_ivec2());
    if works && tick != *last && tick.is_some() {
        hands.buzz(side, 0.06, 0.008);
    }
    *last = tick;
    match (mouse.pressed(MouseButton::Left), works && down[side]) {
        (false, true) if !before[side] => mouse.press(MouseButton::Left),
        (true, false) => mouse.release(MouseButton::Left),
        _ => {}
    }
    for (piece, mut at, mut visibility) in &mut pieces {
        let shown = match piece {
            Piece::Ray => {
                let far = hit.map_or(0.6, |(_, far)| far);
                *at = Transform::from_translation(hand.at + way * far / 2.0)
                    .with_rotation(hand.turn)
                    .with_scale(Vec3::new(0.004, 0.004, far));
                works && hand.seen
            }
            Piece::Dot => {
                if let (Some((_, far)), Some(plane)) = (hit, &plane) {
                    *at = Transform::from_translation(hand.at + way * far)
                        .with_rotation(plane.rotation)
                        .with_scale(Vec3::splat(0.022));
                }
                hit.is_some()
            }
            _ => continue,
        };
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// A film has its own camera, and the menus are drawn on top of it. Otherwise
/// that camera rests.
#[allow(clippy::type_complexity)]
fn choose_camera(
    mut commands: Commands,
    scene: Res<Scene>,
    panel: Option<Res<Panel>>,
    mut film: Query<(Entity, &mut Camera, &mut RenderTarget, Has<IsDefaultUiCamera>), (With<FollowCamera>, Without<FlatCamera>)>,
    mut flat: Query<(Entity, &mut Camera), With<FlatCamera>>,
) {
    let (Some(panel), Ok((film, mut lens, mut target, main)), Ok((flat, mut own))) =
        (panel, film.single_mut(), flat.single_mut())
    else {
        return;
    };
    let screen = *scene == Scene::Screen;
    if lens.is_active != screen {
        lens.is_active = screen;
    }
    if own.is_active == screen {
        own.is_active = !screen;
    }
    if !matches!(&*target, RenderTarget::Image(image) if image.handle == panel.picture) {
        *target = RenderTarget::Image(panel.picture.clone().into());
    }
    let (on, off) = if screen { (film, flat) } else { (flat, film) };
    if main != screen {
        commands.entity(off).remove::<IsDefaultUiCamera>();
        commands.entity(on).insert(IsDefaultUiCamera);
    }
}

fn facing(head: Vec3, yaw: f32, pitch: f32, [width, far]: [f32; 2]) -> Transform {
    let turn = Quat::from_rotation_y(yaw.to_radians()) * Quat::from_rotation_x(pitch.to_radians());
    let height = width * SIZE.y as f32 / SIZE.x as f32;
    Transform::from_translation(head + turn * Vec3::NEG_Z * far)
        .with_rotation(turn)
        .with_scale(Vec3::new(width, height, 1.0))
}

#[allow(clippy::too_many_arguments)]
fn place(
    time: Res<Time<Real>>,
    scene: Res<Scene>,
    dialogs: Res<Dialogs>,
    comfort: Res<Comfort>,
    hands: Res<Hands>,
    body: Res<Body>,
    panel: Option<ResMut<Panel>>,
    mut dark: Local<f32>,
    mut glasses: ResMut<Assets<Glass>>,
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility, &MeshMaterial3d<Glass>)>,
) {
    let (Some(mut panel), Some((head, look))) = (panel, hands.head) else { return };
    let shows = match *scene {
        Scene::Screen => Shows::Screen,
        _ if dialogs.busy() => Shows::Menu,
        _ if comfort.wrist && !dialogs.phone => Shows::Wrist,
        _ => Shows::Hud,
    };
    panel.fresh |= shows != panel.shows || body.recentre;
    panel.shows = shows;
    let way = look * Vec3::NEG_Z;
    let yaw = yaw_of(look);
    let seconds = time.delta_secs();
    let goal = body.blind as i32 as f32;
    *dark += (goal - *dark).clamp(-6.0 * seconds, 6.0 * seconds);
    for (piece, mut at, mut visibility, glass) in &mut pieces {
        let shown = match *piece {
            Piece::Panel => match shows {
                Shows::Screen | Shows::Menu => {
                    let size = if shows == Shows::Screen { SCREEN } else { MENU };
                    let now = yaw_of(at.rotation);
                    if panel.fresh || turn_between(now, yaw).abs() > PAST {
                        *at = facing(head, yaw, 0.0, size);
                    }
                    true
                }
                Shows::Hud => {
                    if panel.fresh {
                        panel.calm.reset();
                    }
                    // It hangs a little behind the eyes' own small movements.
                    let calm = panel.calm.filter(way, seconds).normalize_or(way);
                    let pitch = calm.y.clamp(-1.0, 1.0).asin().to_degrees();
                    let yaw = if calm.y.abs() > 0.95 { yaw } else { (-calm.x).atan2(-calm.z).to_degrees() };
                    *at = facing(head, yaw, pitch, HUD);
                    true
                }
                Shows::Wrist => {
                    let hand = &hands.each[if comfort.left_handed { 1 - LEFT } else { LEFT }];
                    let spot = hand.at + Vec3::Y * 0.17;
                    let line = (spot - head).normalize_or(way);
                    let turn = Transform::default().looking_to(line, Vec3::Y).rotation;
                    let height = WRIST * SIZE.y as f32 / SIZE.x as f32;
                    *at = Transform::from_translation(spot).with_rotation(turn).with_scale(Vec3::new(WRIST, height, 1.0));
                    // Raised, and looked at.
                    hand.seen && line.dot(way) > 0.86 && hand.at.y > head.y - 0.45
                }
            },
            Piece::Curtain => {
                *at = Transform::from_translation(head + way * 0.2).with_rotation(look).with_scale(Vec3::splat(3.0));
                if *dark > 0.0 {
                    if let Some(mut glass) = glasses.get_mut(&glass.0) {
                        glass.colour.alpha = *dark;
                    }
                }
                *dark > 0.0
            }
            Piece::Hand(side) => {
                let hand = &hands.each[side];
                *at = Transform::from_translation(hand.at).with_rotation(hand.turn).with_scale(Vec3::new(0.05, 0.06, 0.1));
                hand.seen && *scene != Scene::Eyes
            }
            Piece::Ray | Piece::Dot => continue,
        };
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
    panel.fresh = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_laser_finds_the_point_of_the_panel() {
        let head = Vec3::new(0.2, 1.6, 0.1);
        for yaw in [0.0, 90.0, -140.0] {
            let panel = facing(head, yaw, 0.0, MENU);
            for corner in [Vec2::ZERO, Vec2::new(0.4, -0.3), Vec2::new(-0.49, 0.49)] {
                let spot = panel.transform_point(corner.extend(0.0));
                let (at, far) = meets(&panel, head, (spot - head).normalize()).expect("it hits");
                assert!(at.distance(corner) < 1e-3 && (far - spot.distance(head)).abs() < 1e-3);
            }
            let past = panel.transform_point(Vec3::new(0.6, 0.0, 0.0));
            assert!(meets(&panel, head, (past - head).normalize()).is_none());
            let behind = head + (panel.translation - head) * 2.0;
            assert!(meets(&panel, behind, (head - behind).normalize()).is_none());
        }
    }
}
