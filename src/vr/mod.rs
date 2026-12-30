//! The game in a headset, a prototype: feature `vr`, see
//! `packaging/quest/README.md`. The town stays as it is; this looks at it out
//! of the player's own eyes and gives them hands.
//!
//! `input` hears from the headset, `rules` knows how hands behave, `hands`
//! holds guns and magazines, `control` makes buttons of it all, and `panel`
//! shows menus, the HUD and everything that is a film.

pub mod control;
mod hands;
mod input;
pub mod panel;
mod rules;

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ManualTextureViewHandle, RenderTarget};
use bevy::app::PluginGroupBuilder;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::cluster::ClusterConfig;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::Screenshot;
use bevy::render::view::NoIndirectDrawing;
use bevy_mod_openxr::add_xr_plugins;
use bevy_mod_openxr::exts::OxrExtensions;
use bevy_mod_openxr::features::handtracking::HandTrackingPlugin;
use bevy_mod_openxr::init::OxrInitPlugin;
use bevy_mod_openxr::render::XR_TEXTURE_INDEX;
use bevy_mod_openxr::resources::OxrSessionConfig;
use bevy_mod_openxr::types::{AppInfo, Version};
use bevy_mod_xr::camera::{XrCamera, XrProjection};
use bevy_mod_xr::session::{XrState, XrTrackingRoot};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::arcade::Arcade;
use crate::bowling::Bowling;
use crate::cinema::Cinema;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::intro::Intro;
use crate::menu::MainMenu;
use crate::physics::turn_between;
use crate::player::{solid_at, CameraRig, FollowCamera, Player, PlayerState};
use crate::steps::Stepped;
use crate::vehicles::{DrivingState, Vehicle};
use crate::wardrobe::Wardrobe;
use crate::wasted::Film;
use crate::world::CollisionWorld;
use input::Hands;

/// People in town are 36 pixels tall.
pub const PER_METRE: f32 = 20.0;
/// How high the eyes of the player are, in metres.
const EYES: f32 = 1.6;
/// Nearer than this nothing is drawn, in metres.
const NEAR: f32 = 0.05;
/// What is only there in the headset, and is all there is during a film.
pub const LAYER: usize = 7;
/// Furthest that the body goes after the head in a step, in metres.
const STRIDE: f32 = 0.15;
/// The shoulders turn after the head when it looks further aside than this.
const NECK: f32 = 35.0;

static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Bevy's plugins, with those that draw for a headset. Without one the game
/// goes on in its window.
pub fn plugins(app: &mut App, plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    let mut exts = OxrExtensions::default();
    exts.raw_mut().fb_display_refresh_rate = true;
    #[cfg(target_os = "android")]
    {
        exts.raw_mut().khr_android_create_instance = true;
    }
    let number = |text: &str| text.parse().unwrap_or(0);
    let version = Version(
        number(env!("CARGO_PKG_VERSION_MAJOR")) as u8,
        number(env!("CARGO_PKG_VERSION_MINOR")) as u8,
        number(env!("CARGO_PKG_VERSION_PATCH")),
    );
    // The last one that the headset has is taken.
    app.insert_resource(OxrSessionConfig {
        formats: Some(vec![TextureFormat::Bgra8UnormSrgb, TextureFormat::Rgba8UnormSrgb]),
        ..default()
    });
    add_xr_plugins(plugins)
        .set(OxrInitPlugin {
            app_info: AppInfo { name: crate::brand::NAME.into(), version },
            exts,
            ..default()
        })
        // The game wants controllers.
        .disable::<HandTrackingPlugin>()
}

/// Whether there is a headset is known once the plugins are there.
fn look_for_headset(app: &App) {
    let there = app.world().get_resource::<XrState>().is_some_and(|state| *state != XrState::Unavailable);
    ACTIVE.store(there, Ordering::Relaxed);
}

pub fn add_systems(app: &mut App) {
    look_for_headset(app);
    if !active() {
        return;
    }
    app.add_plugins((input::InputPlugin, panel::PanelPlugin, hands::HandsPlugin, control::ControlPlugin))
        .init_resource::<Body>()
        .init_resource::<Scene>()
        .init_resource::<control::Comfort>()
        .add_systems(PreUpdate, (rest, choose_scene).chain().before(input::HandsRead))
        .add_systems(FixedFirst, |mut body: ResMut<Body>| body.anchor[0] = body.anchor[1])
        .add_systems(
            FixedUpdate,
            follow_head
                .after(crate::player::feel_landing)
                .before(crate::fists::fight)
                .run_if(crate::dialog::playing)
                .run_if(resource_equals(Scene::Eyes)),
        )
        .add_systems(
            Update,
            (stand, dress_cameras)
                .chain()
                .in_set(Stood)
                .after(crate::intro::watch)
                .before(crate::arrival::show_bag),
        );
}

/// The head, and with it the camera of the flat game, is in its place.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stood;

/// How the game is seen right now.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scene {
    /// On a large screen, as on a computer: menus, films, and everything that
    /// has a camera of its own.
    #[default]
    Screen,
    /// Out of the player's own eyes.
    Eyes,
    /// The same, sitting in a vehicle.
    Wheel,
}

/// Where the player is in their own room, and how that room lies in the town.
#[derive(Resource, Debug)]
pub struct Body {
    /// Degrees that the room is turned.
    turn: f32,
    /// The place in the room where the figure stands, in this step and in the
    /// last one.
    anchor: [Vec2; 2],
    following: bool,
    /// How high the eyes are when the player stands or sits upright.
    pub upright: f32,
    /// The shoulders, in degrees in the room.
    pub shoulders: f32,
    /// How far the view has come down with a crouching figure, in pixels.
    lowered: f32,
    /// Where the head was as the player got in, and where it looked.
    seat: Vec3,
    sat: f32,
    /// The eyes are where the chest of the figure is.
    pub hunched: bool,
    /// The eyes are in a wall.
    pub blind: bool,
    /// Begin again from where the player is now.
    pub recentre: bool,
    was: Scene,
    /// Where the camera of the flat game was last turned to.
    told: f32,
    /// Metres of the room to the town.
    pub root: Transform,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            turn: 0.0,
            anchor: [Vec2::ZERO; 2],
            following: false,
            upright: 0.0,
            shoulders: 0.0,
            lowered: 0.0,
            seat: Vec3::Y * EYES,
            sat: 0.0,
            hunched: false,
            blind: false,
            recentre: true,
            was: Scene::Screen,
            told: 0.0,
            root: Transform::from_scale(Vec3::splat(PER_METRE)),
        }
    }
}

/// Which way somebody looks, in degrees in the room. 0 is along -z.
pub fn yaw_of(turn: Quat) -> f32 {
    let way = turn * Vec3::NEG_Z;
    // Looking straight up or down, the top of the head tells it.
    let way = if way.y.abs() > 0.9 { turn * Vec3::Y * -way.y.signum() } else { way };
    (-way.x).atan2(-way.z).to_degrees()
}

impl Body {
    fn turned(&self) -> Quat {
        Quat::from_rotation_y(self.turn.to_radians())
    }

    /// Turns the player about their own head.
    pub fn turn_about(&mut self, head: Vec3, degrees: f32) {
        let before = self.turned();
        self.turn += degrees;
        let back = self.turned().inverse() * before;
        let head = Vec2::new(head.x, head.z);
        for anchor in &mut self.anchor {
            let away = head - *anchor;
            let away = back * Vec3::new(away.x, 0.0, away.y);
            *anchor = head - Vec2::new(away.x, away.z);
        }
    }

    /// The direction of the town that a direction of the room is.
    fn town_yaw(&self, yaw: f32) -> f32 {
        (self.turn + yaw + 90.0).rem_euclid(360.0)
    }

    /// Chest of the player, in metres in the room.
    pub fn chest(&self, head: Vec3) -> Vec3 {
        head - Vec3::Y * rules::CHEST
    }

    fn lay(&mut self, place: Vec3, spot: Vec3) {
        let rotation = self.turned();
        self.root = Transform {
            translation: place - rotation * spot * PER_METRE,
            rotation,
            scale: Vec3::splat(PER_METRE),
        };
    }
}

/// The game waits while nobody wears the headset.
fn rest(state: Res<XrState>, mut time: ResMut<Time<Virtual>>, mut cameras: Query<&mut Camera, With<XrCamera>>) {
    let running = *state == XrState::Running;
    if running == time.is_paused() {
        if running { time.unpause() } else { time.pause() }
    }
    if !running {
        // The plugin looks after them only while there are frames to draw.
        for mut camera in &mut cameras {
            if camera.is_active {
                camera.is_active = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn choose_scene(
    (menu, dialogs, intro, crime): (Res<MainMenu>, Res<Dialogs>, Res<Intro>, Res<Crime>),
    (film, wardrobe, cinema): (Res<Film>, Res<Wardrobe>, Res<Cinema>),
    (arcade, bowling): (Res<Arcade>, Res<Bowling>),
    driving: Res<DrivingState>,
    player: Option<Res<PlayerState>>,
    mut scene: ResMut<Scene>,
) {
    let screen = player.is_none()
        || menu.is_open() && !menu.is_pause()
        || dialogs.scene
        || !intro.is_over()
        || !crime.alive()
        || film.running()
        || wardrobe.open()
        || cinema.playing()
        || arcade.open()
        || bowling.on_the_lane();
    scene.set_if_neq(match () {
        _ if screen => Scene::Screen,
        _ if driving.active.is_some() => Scene::Wheel,
        _ => Scene::Eyes,
    });
}

/// Whoever walks about in their own room walks in the town as well, but not
/// through its walls.
fn follow_head(
    hands: Res<Hands>,
    collision: Res<CollisionWorld>,
    vehicles: Query<&Vehicle>,
    mut body: ResMut<Body>,
    mut state: ResMut<PlayerState>,
    mut figure: Query<&mut Stepped, With<Player>>,
) {
    let Some((head, _)) = hands.head else { return };
    if state.down() || state.rolling() {
        return;
    }
    let away = Vec2::new(head.x, head.z) - body.anchor[1];
    let step = rules::follow(&mut body.following, away, STRIDE);
    if step == Vec2::ZERO {
        return;
    }
    let way = body.turned() * Vec3::new(step.x, 0.0, step.y) * PER_METRE;
    let to = state.position() + Vec2::new(way.x, way.z);
    let barred = vehicles.iter().any(|vehicle| vehicle.covers(to, 5.0) && vehicle.top(to) > state.z + 9.0);
    if solid_at(&collision, to.x, to.y, 5.0) || barred {
        return;
    }
    (state.x, state.y) = to.into();
    body.anchor[1] += step;
    if let Ok(mut stepped) = figure.single_mut() {
        stepped.set(state.root());
    }
}

/// Where the eyes of whoever drives are, from the middle of the vehicle on the
/// ground: ahead, up and to the right.
fn seat_of(vehicle: &Vehicle, comfort: &control::Comfort) -> Vec3 {
    if comfort.drives_behind {
        let far = if vehicle.spec.flies() || vehicle.spec.is_tall() { 190.0 } else { 105.0 };
        return Vec3::new(-far, vehicle.roof + 26.0, 0.0);
    }
    vehicle.spec.eyes().unwrap_or_else(|| {
        // The painted windows cannot be looked through, so one looks out over
        // the roof, as through an open one.
        Vec3::new(vehicle.half.x * 0.12, vehicle.roof + 3.5, -vehicle.half.y * 0.38)
    })
}

/// Lays the player's room into the town, so that their eyes are where those of
/// the figure are.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn stand(
    time: Res<Time<Real>>,
    fixed: Res<Time<Fixed>>,
    scene: Res<Scene>,
    hands: Res<Hands>,
    comfort: Res<control::Comfort>,
    collision: Res<CollisionWorld>,
    driving: Res<DrivingState>,
    state: Res<PlayerState>,
    mut body: ResMut<Body>,
    mut rig: ResMut<CameraRig>,
    vehicles: Query<(&Vehicle, &Transform), (Without<XrTrackingRoot>, Without<FollowCamera>, Without<Player>)>,
    figure: Query<&Transform, (With<Player>, Without<XrTrackingRoot>, Without<FollowCamera>)>,
    mut root: Query<&mut Transform, With<XrTrackingRoot>>,
    mut camera: Query<&mut Transform, (With<FollowCamera>, Without<XrTrackingRoot>)>,
) {
    let Some((head, look)) = hands.head else { return };
    let (Ok(mut root), Ok(mut camera), Ok(figure)) = (root.single_mut(), camera.single_mut(), figure.single()) else {
        return;
    };
    let yaw = yaw_of(look);
    let flat = Vec2::new(head.x, head.z);
    if std::mem::take(&mut body.recentre) || body.upright == 0.0 {
        body.upright = head.y;
        body.was = Scene::Screen;
        body.shoulders = yaw;
    }
    // Whoever put the headset on sitting down and then stood up.
    body.upright = body.upright.max(head.y.min(2.3));
    let aside = turn_between(body.shoulders, yaw);
    body.shoulders += aside - aside.clamp(-NECK, NECK);

    let entered = std::mem::replace(&mut body.was, *scene) != *scene;
    body.blind = false;
    match *scene {
        Scene::Screen => {
            body.turn = 0.0;
            body.lay(Vec3::ZERO, Vec3::ZERO);
        }
        Scene::Eyes => {
            // Behind a door the game says which way one looks.
            let led = turn_between(body.told, rig.yaw).abs() > 0.5;
            if entered || led {
                body.turn = rig.yaw - 90.0 - yaw;
                body.anchor = [flat; 2];
                body.following = false;
            }
            // The figure crouches with the player, who is down there already.
            let share = (head.y / body.upright.max(0.1)).clamp(0.5, 1.0);
            let ducked = (1.0 - share) * body.upright * PER_METRE;
            let goal = (state.lowered() - ducked).max(0.0);
            body.hunched = ducked > state.lowered() + 1.5 || state.rolling() || state.swimming();
            body.lowered += (goal - body.lowered) * (1.0 - (-12.0 * time.delta_secs()).exp());
            let anchor = body.anchor[0].lerp(body.anchor[1], fixed.overstep_fraction());
            let up = rules::lift(body.upright, EYES);
            let lowered = Vec3::Y * body.lowered;
            body.lay(figure.translation - lowered, Vec3::new(anchor.x, -up, anchor.y));
        }
        Scene::Wheel => {
            let Some((vehicle, at)) = driving.active.and_then(|active| vehicles.get(active).ok()) else { return };
            if entered {
                (body.seat, body.sat, body.shoulders) = (head, yaw, yaw);
            }
            let ahead = at.rotation * Vec3::X;
            let heading = (-ahead.z).atan2(ahead.x).to_degrees();
            // Only the turns: whoever leans into a corner on a sofa feels sick.
            body.turn = heading - 90.0 - body.sat;
            let level = Quat::from_rotation_y(heading.to_radians());
            let seat = at.translation + level * seat_of(vehicle, &comfort);
            let spot = body.seat;
            body.lay(seat, spot);
        }
    }
    *root = body.root;

    rig.eyes = *scene == Scene::Eyes;
    if *scene == Scene::Screen {
        rig.hand = None;
        return;
    }
    // The sky, the smoke and the sounds all turn to the camera of the flat game.
    let eye = body.root.transform_point(head);
    let seen = body.root.rotation * look;
    camera.set_if_neq(Transform::from_translation(eye).with_rotation(seen));
    rig.yaw = body.town_yaw(yaw);
    body.told = rig.yaw;
    rig.pitch = (seen * Vec3::NEG_Z).y.clamp(-1.0, 1.0).asin().to_degrees();
    body.blind = *scene == Scene::Eyes && collision.hides(Vec3::new(eye.x, eye.z, eye.y));
}

/// The two eyes see the town as the camera of the flat game would.
#[allow(clippy::type_complexity)]
fn dress_cameras(
    mut commands: Commands,
    scene: Res<Scene>,
    flat: Query<(&DistanceFog, &Msaa), (With<FollowCamera>, Without<XrCamera>)>,
    new: Query<Entity, Added<XrCamera>>,
    mut eyes: Query<
        (&mut Camera, &mut Projection, Option<&mut DistanceFog>, &mut Msaa, Option<&mut RenderLayers>),
        With<XrCamera>,
    >,
) {
    let Ok((fog, msaa)) = flat.single() else { return };
    for eye in &new {
        commands.entity(eye).insert((
            Tonemapping::None,
            NoIndirectDrawing,
            ClusterConfig::Single,
            fog.clone(),
            RenderLayers::layer(LAYER),
        ));
    }
    let screen = *scene == Scene::Screen;
    let layers = if screen { RenderLayers::layer(LAYER) } else { RenderLayers::from_layers(&[0, LAYER]) };
    for (mut camera, mut projection, own_fog, mut own_msaa, own_layers) in &mut eyes {
        if let Projection::Custom(custom) = &mut *projection {
            if let Some(lens) = custom.get_mut::<XrProjection>() {
                lens.near = NEAR;
            }
        }
        if let Some(mut own) = own_fog {
            *own = fog.clone();
        }
        own_msaa.set_if_neq(*msaa);
        if let Some(mut own) = own_layers {
            own.set_if_neq(layers.clone());
        }
        let dark = matches!(camera.clear_color, ClearColorConfig::Custom(_));
        if dark != screen {
            camera.clear_color = if screen { ClearColorConfig::Custom(Color::BLACK) } else { ClearColorConfig::Default };
        }
    }
}

/// What an eye sees.
pub fn screenshot(eye: u32) -> Screenshot {
    Screenshot(RenderTarget::TextureView(ManualTextureViewHandle(XR_TEXTURE_INDEX + eye)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(one: Vec3, other: Vec3) -> bool {
        one.distance(other) < 1e-2
    }

    #[test]
    fn the_head_says_where_one_looks() {
        for degrees in [0.0f32, 30.0, -120.0, 170.0] {
            for nod in [-80f32, 0.0, 85.0] {
                let turn = Quat::from_rotation_y(degrees.to_radians()) * Quat::from_rotation_x(nod.to_radians());
                assert!((yaw_of(turn) - degrees).abs() < 0.1, "{degrees} {nod}: {}", yaw_of(turn));
            }
        }
    }

    #[test]
    fn the_town_lies_around_the_figure() {
        let mut body = Body { turn: 40.0, ..default() };
        let place = Vec3::new(4000.0, 3.0, 6000.0);
        body.lay(place, Vec3::new(0.3, 0.0, -0.2));
        assert!(close(body.root.transform_point(Vec3::new(0.3, 0.0, -0.2)), place));
        let eye = body.root.transform_point(Vec3::new(0.3, 1.6, -0.2));
        assert!(close(eye, place + Vec3::Y * 32.0));
    }

    #[test]
    fn looking_ahead_is_walking_ahead() {
        // `walk` goes along `direction_vector(rig.yaw)`; the eyes must agree.
        let body = Body { turn: 25.0, ..default() };
        for yaw in [0.0f32, 70.0, -100.0] {
            let look = body.turned() * Quat::from_rotation_y(yaw.to_radians()) * Vec3::NEG_Z;
            let way = crate::physics::direction_vector(body.town_yaw(yaw));
            assert!(close(look, Vec3::new(way.x, 0.0, way.y)), "{yaw}: {look} {way}");
        }
    }

    #[test]
    fn turning_leaves_the_head_where_it_is() {
        let mut body = Body { anchor: [Vec2::new(0.1, 0.0), Vec2::new(0.15, 0.05)], ..default() };
        let (place, head) = (Vec3::new(100.0, 0.0, 200.0), Vec3::new(0.3, 1.6, -0.1));
        let eye = |body: &mut Body| {
            let anchor = body.anchor[1];
            body.lay(place, Vec3::new(anchor.x, 0.0, anchor.y));
            body.root.transform_point(head)
        };
        let before = eye(&mut body);
        body.turn_about(head, 45.0);
        assert!(close(eye(&mut body), before));
    }
}
