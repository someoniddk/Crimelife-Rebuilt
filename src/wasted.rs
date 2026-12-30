//! What the player sees and hears after dying: the world slows down and loses
//! its colour while the camera sinks towards the body, everything goes black,
//! and then the view falls from far away onto the hospital, where they wake up.
//!
//! In the original one simply stands in front of the hospital. What death costs
//! is the same: the weapons and six hours.

use bevy::prelude::*;
use bevy::render::view::ColorGrading;
use bevy::ui::widget::NodeImageMode;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::clock::Clock;
use crate::crime::{Crime, FULL_HEALTH};
use crate::dialog::Dialogs;
use crate::modelfmt::gm_to_bevy;
use crate::pad::Hint;
use crate::physics::direction_vector;
use crate::progress::Progress;
use crate::player::{CameraRig, FollowCamera, Player, PlayerState};
use crate::rig::Pose;
use crate::steps::Stepped;
use crate::vehicles::{Driver, DrivingState, Vehicle};
use crate::weapons::WeaponState;

// Seconds after death.
/// The sound drops here, and the word hits the screen.
const DROP: f32 = 1.1;
const HEARTBEAT: f32 = 1.5;
const DARKENS: f32 = 4.6;
/// It is black, and nobody sees how the player gets to the hospital.
const BLACK: f32 = 5.3;
const LIGHTENS: f32 = 6.5;
const ARRIVES: f32 = 6.2;
const END: f32 = 10.4;

const CUES: [(f32, Sfx); 4] = [
    (0.0, Sfx::Drop),
    (0.3, Sfx::Rumble),
    (HEARTBEAT, Sfx::Heartbeat),
    (1.9, Sfx::Ringing),
];
const SLOW_MOTION: f32 = 0.5;

/// The scene that is on, if the player is dead.
#[derive(Resource, Default)]
pub struct Film(Option<Scene>);

struct Scene {
    clock: f32,
    /// Number of `CUES` already played.
    cue: usize,
    /// The player is at the hospital.
    woken: bool,
    /// The view at the moment of death.
    from: Option<Transform>,
    yaw: f32,
}

/// 0 before `from`, 1 after `to`, and no sudden starts or stops.
pub fn ease(at: f32, from: f32, to: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// How black the screen is.
fn darkness(clock: f32) -> f32 {
    ease(clock, DARKENS, BLACK) - ease(clock, ARRIVES - 0.1, LIGHTENS + 0.4)
}

/// How far the player is gone: 1 while dead, back to 0 as they wake up.
fn numbness(clock: f32) -> f32 {
    ease(clock, 0.0, DROP) - ease(clock, LIGHTENS, END - 1.0)
}

/// 1 at each thump of the recorded heartbeat, fading quickly.
fn pulse(clock: f32) -> f32 {
    const FIRST: f32 = 0.18;
    const EVERY: f32 = 1.31;
    const SECOND: f32 = 0.25;
    let since = clock - HEARTBEAT - FIRST;
    if !(0.0..EVERY * 6.0).contains(&since) {
        return 0.0;
    }
    let beat = since % EVERY;
    let thump = |since: f32| if since < 0.0 { 0.0 } else { (-since * 7.0).exp() };
    thump(beat).max(0.7 * thump(beat - SECOND))
}

/// Tell the story of the player's death, one frame at a time.
#[allow(clippy::too_many_arguments)]
pub fn play(
    real: Res<Time<Real>>,
    mut time: ResMut<Time<Virtual>>,
    keys: Res<ButtonInput<KeyCode>>,
    dialogs: Res<Dialogs>,
    audio: Res<GameAudio>,
    (mut film, progress): (ResMut<Film>, Res<Progress>),
    mut crime: ResMut<Crime>,
    mut player: ResMut<PlayerState>,
    mut weapons: ResMut<WeaponState>,
    mut clock: ResMut<Clock>,
    mut camera: ResMut<CameraRig>,
    mut driving: ResMut<DrivingState>,
    mut vehicles: Query<&mut Vehicle>,
    mut body: Query<(&mut Stepped, &mut Pose, &mut Visibility), With<Player>>,
) {
    if crime.alive() || crime.is_down() {
        // Somebody may still help, see `companions.rs`; all sounds far away.
        audio.muffle(if crime.is_down() { 0.45 } else { 0.0 });
        return;
    }
    let scene = film.0.get_or_insert_with(|| Scene {
        clock: 0.0,
        cue: 0,
        woken: false,
        from: None,
        yaw: camera.yaw,
    });
    audio.muffle(numbness(scene.clock));
    if dialogs.busy() {
        return;
    }
    while let Some((_, sound)) = CUES.get(scene.cue).filter(|(when, _)| *when <= scene.clock) {
        audio.play_clear(*sound);
        scene.cue += 1;
    }
    // A long frame must not swallow a part of the story.
    scene.clock += real.delta_secs().min(0.1);
    if keys.just_pressed(KeyCode::Enter) && scene.clock > DROP {
        audio.hush();
        scene.cue = CUES.len();
        scene.clock = if scene.woken { END } else { scene.clock.max(BLACK) };
    }

    let speed = if scene.woken { 1.0 } else { SLOW_MOTION };
    if time.relative_speed() != speed {
        time.set_relative_speed(speed);
    }
    if scene.clock >= BLACK && !scene.woken {
        scene.woken = true;
        // Whoever could not leave a jammed car is out of it now.
        if let Some(active) = driving.active.take() {
            driving.active_name = None;
            if let Ok(mut vehicle) = vehicles.get_mut(active) {
                vehicle.driver = Driver::Nobody;
            }
        }
        crime.bury();
        *weapons = WeaponState::default();
        clock.skip_hours(6);
        // Steps out of the hospital, away from its doors.
        let (door, facing) = progress.city.hospital_door();
        player.wake(door, facing);
        if let Ok((mut stepped, mut pose, mut visibility)) = body.single_mut() {
            stepped.jump(player.root());
            *pose = Pose {
                waist_change: pose.waist_change,
                ..default()
            };
            *visibility = Visibility::Inherited;
        }
    }
    if scene.woken {
        (camera.yaw, camera.pitch) = (player.dir, -10.0);
    }
    if scene.clock >= END {
        audio.hush();
        crime.health = FULL_HEALTH;
        film.0 = None;
    }
}

/// Looking at a point from some way off, in room coordinates.
pub fn look(at: Vec3, yaw: f32, pitch: f32, distance: f32) -> Transform {
    let (sin, cos) = pitch.to_radians().sin_cos();
    let way = (direction_vector(yaw) * cos).extend(sin);
    let eye = gm_to_bevy((at - way * distance).to_array());
    Transform::from_translation(eye).looking_to(gm_to_bevy(way.to_array()), Vec3::Y)
}

pub fn between(from: Transform, to: Transform, share: f32) -> Transform {
    Transform {
        translation: from.translation.lerp(to.translation, share),
        rotation: from.rotation.slerp(to.rotation, share),
        scale: Vec3::ONE,
    }
}

/// Sinks towards the body and turns slowly.
fn death_shot(clock: f32, yaw: f32, root: Vec3) -> Transform {
    // The figure sinks to its knees and falls flat.
    let body = root + Vec3::Z * mix(16.0, 5.0, ease(clock, 0.6, 2.8));
    let distance = 110.0 * (-clock * 0.13).exp();
    look(body, yaw + clock * 6.0, mix(-30.0, -72.0, ease(clock, 0.0, 1.8)), distance)
}

/// Falls from far away onto the front of the hospital, then swings round
/// behind the player, where the usual view begins.
fn hospital_shot(clock: f32, root: Vec3, facing: f32) -> Transform {
    let near = ease(clock, ARRIVES, ARRIVES + (END - ARRIVES) * 0.74);
    let round = ease(clock, ARRIVES + (END - ARRIVES) * 0.55, END);
    let distance = (mix(1000f32.ln(), 64f32.ln(), near)).exp();
    let yaw = mix(facing - 180.0, facing, round);
    look(root + Vec3::Z * 32.0, yaw, mix(-25.0, -10.0, near), distance)
}

impl Film {
    #[cfg(feature = "vr")]
    pub fn running(&self) -> bool {
        self.0.is_some()
    }
}

/// Runs after `camera_follow` and replaces its view while the film is on.
pub fn film_view(
    mut film: ResMut<Film>,
    player: Res<PlayerState>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut ColorGrading), With<FollowCamera>>,
) {
    let Ok((mut transform, mut projection, mut grading)) = camera.single_mut() else {
        return;
    };
    let mut colour = ColorGrading::default();
    if let Some(scene) = &mut film.0 {
        let clock = scene.clock;
        let from = *scene.from.get_or_insert(*transform);
        let root = player.position().extend(0.0);
        let mut view = 50.0;
        *transform = if scene.woken {
            let shot = hospital_shot(clock, root, player.dir);
            between(shot, *transform, ease(clock, END - 0.5, END))
        } else {
            let shot = death_shot(clock, scene.yaw, root);
            // The blow shakes the camera.
            let blow = (clock - DROP).max(0.0);
            let shake = if clock < DROP { 0.0 } else { 2.2 * (-blow * 5.0).exp() };
            view -= 8.0 * ease(clock, 0.0, DROP) + 1.5 * pulse(clock);
            let mut at = between(from, shot, ease(clock, 0.0, 1.5));
            let (right, up) = (at.right(), at.up());
            at.translation += right * (blow * 61.0).sin() * shake + up * (blow * 47.0).sin() * shake;
            at
        };
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = view.to_radians();
        }
        let gone = numbness(clock);
        colour.global.post_saturation = mix(1.0, 0.12, gone);
        colour.global.exposure = -1.1 * gone;
    }
    let (now, new) = (&grading.global, &colour.global);
    if (now.post_saturation, now.exposure) != (new.post_saturation, new.exposure) {
        *grading = colour;
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) enum FilmPart {
    Edges,
    Grain,
    Bar,
    Word,
    Black,
    Later,
    Skip,
}

pub fn setup_film(mut commands: Commands, assets: Res<AssetServer>) {
    let picture = |name: &str| ImageNode::new(assets.load(format!("textures/{name}.png")));
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let centred = Node {
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..whole.clone()
    };
    let words = |text: &str, size: f32| {
        (
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(Color::NONE),
        )
    };
    // Over the whole screen, whatever its shape; by itself a picture keeps its own.
    let mut edges = picture("film_vignette");
    edges.image_mode = NodeImageMode::Stretch;
    commands.spawn((FilmPart::Edges, Visibility::Hidden, ZIndex(11), edges, whole.clone()));
    let mut grain = picture("film_grain");
    grain.image_mode = NodeImageMode::Tiled {
        tile_x: true,
        tile_y: true,
        stretch_value: 1.0,
    };
    commands.spawn((
        FilmPart::Grain,
        Visibility::Hidden,
        ZIndex(12),
        grain,
        UiTransform::default(),
        Node {
            left: Val::Percent(-20.0),
            top: Val::Percent(-20.0),
            width: Val::Percent(140.0),
            height: Val::Percent(140.0),
            ..whole.clone()
        },
    ));
    for (top, bottom) in [(Val::Px(0.0), Val::Auto), (Val::Auto, Val::Px(0.0))] {
        commands.spawn((
            FilmPart::Bar,
            Visibility::Hidden,
            ZIndex(13),
            BackgroundColor(Color::BLACK),
            Node {
                top,
                bottom,
                height: Val::Px(0.0),
                ..whole.clone()
            },
        ));
    }
    // Below the middle, where the body is.
    let lower = Node {
        top: Val::Percent(26.0),
        ..centred.clone()
    };
    commands.spawn((ZIndex(14), lower)).with_child((
        FilmPart::Word,
        Visibility::Hidden,
        picture("wasted"),
        UiTransform::default(),
        Node {
            width: Val::Px(430.0),
            height: Val::Px(126.0),
            ..default()
        },
    ));
    commands.spawn((FilmPart::Black, Visibility::Hidden, ZIndex(16), BackgroundColor(Color::NONE), whole.clone()));
    commands.spawn((ZIndex(17), centred)).with_child((
        FilmPart::Later,
        Visibility::Hidden,
        words("SIX HOURS LATER", 15.0),
    ));
    commands.spawn((
        FilmPart::Skip,
        Visibility::Hidden,
        ZIndex(17),
        Hint("{ok}  Skip"),
        words("", 9.0),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            bottom: Val::Px(12.0),
            ..default()
        },
    ));
}

#[allow(clippy::type_complexity)]
pub fn show_film(
    film: Res<Film>,
    mut parts: Query<(
        &FilmPart,
        &mut Visibility,
        &mut Node,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
        Option<&mut TextColor>,
        Option<&mut UiTransform>,
    )>,
) {
    let clock = film.0.as_ref().map(|scene| scene.clock);
    let mut rng = rand::thread_rng();
    for (part, mut visibility, mut node, image, background, words, transform) in &mut parts {
        visibility.set_if_neq(if clock.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some(clock) = clock else { continue };
        let gone = numbness(clock);
        let colour;
        match part {
            FilmPart::Edges => {
                // The edges glow dark red with every heartbeat.
                let beat = pulse(clock) * gone;
                colour = Color::srgba(0.22 * beat, 0.0, 0.0, gone * (0.9 + 0.1 * beat));
            }
            FilmPart::Grain => {
                colour = Color::srgba(1.0, 1.0, 1.0, 0.2 * gone);
                if let Some(mut transform) = transform {
                    let mut jump = || Val::Px(rng.gen_range(-60.0..60.0));
                    transform.translation = Val2::new(jump(), jump());
                }
            }
            FilmPart::Bar => {
                let shown = ease(clock, 0.0, DROP) - ease(clock, END - 1.0, END);
                node.height = Val::Px(46.0 * shown);
                continue;
            }
            FilmPart::Word => {
                // It hits the screen, trembles and creeps closer.
                let since = clock - DROP;
                let alpha = ease(since, 0.0, 0.08) - ease(clock, DARKENS, BLACK);
                colour = Color::WHITE.with_alpha(alpha);
                if let Some(mut transform) = transform {
                    let size = 1.0 + 1.6 * (-since.max(0.0) * 16.0).exp() + 0.025 * since.max(0.0);
                    let shake = 7.0 * (-since.max(0.0) * 5.0).exp();
                    transform.scale = Vec2::splat(size + 0.015 * pulse(clock));
                    transform.translation =
                        Val2::px((clock * 83.0).sin() * shake, (clock * 71.0).cos() * shake);
                }
            }
            FilmPart::Black => colour = Color::BLACK.with_alpha(darkness(clock)),
            FilmPart::Later => {
                let alpha = ease(clock, BLACK - 0.2, BLACK) - ease(clock, ARRIVES, LIGHTENS);
                colour = Color::srgba(0.62, 0.60, 0.56, alpha);
            }
            FilmPart::Skip => {
                let alpha = ease(clock, 2.0, 2.6) - ease(clock, END - 1.0, END - 0.5);
                colour = Color::srgba(0.6, 0.6, 0.6, 0.7 * alpha);
            }
        }
        if let Some(mut image) = image {
            image.color = colour;
        } else if let Some(mut words) = words {
            words.0 = colour;
        } else if let Some(mut background) = background {
            background.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_sees_the_way_to_the_hospital() {
        assert_eq!((darkness(0.0), darkness(DARKENS)), (0.0, 0.0));
        assert_eq!((darkness(BLACK), darkness(ARRIVES - 0.1)), (1.0, 1.0));
        assert_eq!(darkness(END), 0.0);
        assert_eq!((numbness(0.0), numbness(3.0), numbness(END)), (0.0, 1.0, 0.0));
        let steps = (END * 100.0) as i32;
        let all = (0..steps).map(|step| step as f32 / 100.0);
        assert!(all.clone().all(|at| (0.0..=1.0).contains(&darkness(at))));
        assert!(all.clone().all(|at| (0.0..=1.0).contains(&numbness(at))));
        assert!(all.clone().all(|at| (0.0..=1.0).contains(&pulse(at))));
        assert!(CUES.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    }

    #[test]
    fn the_last_view_is_the_usual_one() {
        let (door, facing) = crate::cities::City::Seaside.hospital_door();
        let root = door.extend(0.0);
        let mut rig = CameraRig::default();
        (rig.yaw, rig.pitch) = (facing, -10.0);
        let (eye, way) = rig.sight(root);
        let shot = hospital_shot(END, root, facing);
        assert!(shot.translation.distance(gm_to_bevy(eye.to_array())) < 0.1);
        assert!(shot.forward().dot(gm_to_bevy(way.to_array())) > 0.999);
        // It comes from the street in front of the building.
        let start = hospital_shot(ARRIVES, root, facing).translation;
        assert!(start.x < door.x - 800.0 && start.y > 300.0);
    }

    #[test]
    fn the_camera_never_jumps() {
        let root = Vec3::new(3000.0, 3000.0, 0.0);
        let shots: [&dyn Fn(f32) -> Transform; 2] = [
            &|clock| death_shot(clock, 40.0, root),
            &|clock| hospital_shot(clock, root, 180.0),
        ];
        for (shot, from, to) in [(shots[0], 0.0, BLACK), (shots[1], ARRIVES, END)] {
            let mut clock = from;
            while clock < to {
                let (a, b) = (shot(clock), shot(clock + 0.01));
                assert!(a.is_finite() && a.translation.distance(b.translation) < 9.0);
                assert!(a.rotation.angle_between(b.rotation) < 0.05);
                assert!(a.translation.y > 2.0);
                clock += 0.01;
            }
        }
    }
}
