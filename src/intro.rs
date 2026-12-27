//! How a new game begins: a taxi brings Eric home. In Torina City it is a bus;
//! that ride is in `arrival.rs`, what both have in common is here.
//!
//! The route, the pace, the cameras and the music are the original's
//! (`object7240taxi` and `mis_cam0` to `mis_cam6`). There the taxi vanishes at
//! the end and the player stands in its place. Here it pulls up, Eric gets out,
//! and it drives off into the traffic.

use bevy::prelude::*;

use crate::arrival::{self, Ride};
use crate::audio::{GameAudio, Sfx, Track};
use crate::cities::City;
use crate::dialog::{Dialogs, Question};
use crate::library::Library;
use crate::modelfmt::{asset, ModelCache};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{stroll, CameraRig, FollowCamera, Player, PlayerState, SPAWN_X, SPAWN_Y};
use crate::progress::{bare_run, Progress};
use crate::rig::Pose;
use crate::roads::Lane;
use crate::steps::{Presses, Stepped};
use crate::vehicles::{spawn_vehicle, Autopilot, Driver, Vehicle, FULL_HEALTH, TAXI};
use crate::wasted::{between, ease, look, mix};

pub const MUSIC: &str = "audio/intro.ogg";

/// `path178`
const ROUTE: [[f32; 2]; 20] = [
    [2224.0, 1584.0],
    [2304.0, 1760.0],
    [2240.0, 1904.0],
    [2192.0, 2032.0],
    [2192.0, 2112.0],
    [2224.0, 2160.0],
    [2272.0, 2192.0],
    [2432.0, 2192.0],
    [3264.0, 2192.0],
    [3312.0, 2208.0],
    [3328.0, 2272.0],
    [3328.0, 2944.0],
    [3328.0, 3744.0],
    [3328.0, 4752.0],
    [3328.0, 6240.0],
    [3360.0, 6288.0],
    [3424.0, 6304.0],
    [3744.0, 6304.0],
    [3808.0, 6320.0],
    [3856.0, 6320.0],
];
/// From there on past the car that is parked in front of the house.
const ONWARD: [[f32; 2]; 7] = [
    [3856.0, 6320.0],
    [3940.0, 6320.0],
    [4000.0, 6290.0],
    [4050.0, 6250.0],
    [4130.0, 6236.0],
    [4230.0, 6238.0],
    [4330.0, 6262.0],
];
/// The stretch on the wrong side of the street has to be free.
const OVERTAKING: Vec2 = Vec2::new(4130.0, 6240.0);

const TOP_SPEED: f32 = 7.0;
const PICK_UP: f32 = 0.1;
const BRAKING: f32 = 0.12;

/// `object5613train`, which the first camera looks at for this many steps.
const TRAIN: Vec2 = Vec2::new(2416.0, 962.0);
const OPENING: u32 = 200;
const FIRST_CAMERA: Vec3 = Vec3::new(2704.0, 720.0, 110.0);

/// The cameras along the road, and how far away the taxi may get before the
/// next one takes over. The fourth and the sixth stood behind bushes and a tree
/// that hid the taxi, at x = 3008 and x = 3200.
const CAMERAS: [(Vec3, f32); 6] = [
    (Vec3::new(2528.0, 1648.0, 30.0), 600.0),
    (Vec3::new(2880.0, 2304.0, 10.0), 420.0),
    (Vec3::new(3400.0, 2348.0, 30.0), 700.0),
    (Vec3::new(3190.0, 3200.0, 50.0), 600.0),
    (Vec3::new(3456.0, 4100.0, 60.0), 700.0),
    (Vec3::new(3262.0, 5900.0, 50.0), f32::INFINITY),
];
/// `distance_to_object` measures from the edge of the car.
const CAR_EDGE: f32 = 40.0;
/// Watches the taxi pull up, over its last stretch.
const KERB_CAMERA: Vec3 = Vec3::new(3985.0, 6398.0, 34.0);
const LAST_STRETCH: f32 = 260.0;

/// Eric gets out here, beside the rear door.
const KERB: Vec2 = Vec2::new(3840.0, SPAWN_Y);
const HOME: Vec2 = Vec2::new(SPAWN_X, SPAWN_Y);
/// `cam_par.direction = 90`
pub const FACING_STREET: f32 = 90.0;

// Steps after the taxi has stopped.
const DOOR_OPENS: u32 = 16;
const DOOR_CLOSES: u32 = 46;
const DRIVES_OFF: u32 = 58;
const VIEW_TURNS: u32 = 66;
const END: u32 = 108;

/// Size of the picture with the name of Torina City.
const CAPTION: Vec2 = Vec2::new(154.0, 28.0);
/// Share of the screen that each black bar covers.
const BAR: f32 = 0.125;
/// Steps until the first picture is there.
const CURTAIN: f32 = 30.0;
const QUIET_SECONDS: f32 = 3.0;

/// A line through points, rounded off as GameMaker does it with smooth paths.
pub struct Route(Vec<(Vec2, f32)>);

impl Route {
    pub fn new(points: &[[f32; 2]]) -> Self {
        fn bend(line: &mut Vec<Vec2>, depth: u32, a: Vec2, b: Vec2, c: Vec2) {
            if depth == 0 {
                return;
            }
            let middle = (a + b * 2.0 + c) / 4.0;
            if a.distance(b) > 4.0 {
                bend(line, depth - 1, a, (a + b) / 2.0, middle);
            }
            line.push(middle);
            if b.distance(c) > 4.0 {
                bend(line, depth - 1, middle, (b + c) / 2.0, c);
            }
        }
        let points: Vec<Vec2> = points.iter().map(|point| Vec2::from_array(*point)).collect();
        let mut line = vec![points[0]];
        for three in points.windows(3) {
            let (a, b, c) = (three[0], three[1], three[2]);
            bend(&mut line, 4, (a + b) / 2.0, b, (b + c) / 2.0);
        }
        line.extend(points.last());
        let mut length = 0.0;
        let mut last = line[0];
        Self(
            line.into_iter()
                .map(|point| {
                    length += point.distance(last);
                    last = point;
                    (point, length)
                })
                .collect(),
        )
    }

    pub fn length(&self) -> f32 {
        self.0.last().map_or(0.0, |end| end.1)
    }

    pub fn point(&self, along: f32) -> Vec2 {
        let along = along.clamp(0.0, self.length());
        self.0
            .windows(2)
            .find(|pair| along <= pair[1].1)
            .map_or(self.0[0].0, |pair| {
                let part = (along - pair[0].1) / (pair[1].1 - pair[0].1).max(0.001);
                pair[0].0.lerp(pair[1].0, part)
            })
    }

    /// Which way a car points here: its front and rear wheels are on the line.
    pub fn heading(&self, along: f32) -> f32 {
        const AXLE: f32 = 25.0;
        let along = along.clamp(0.5, self.length() - 0.5);
        vector_direction(self.point(along + AXLE) - self.point(along - AXLE))
    }

    pub fn distance(&self, to: Vec2) -> f32 {
        self.0
            .windows(2)
            .map(|pair| {
                let (a, b) = (pair[0].0, pair[1].0);
                let part = (to - a).dot(b - a) / a.distance_squared(b).max(0.001);
                a.lerp(b, part.clamp(0.0, 1.0)).distance(to)
            })
            .fold(f32::INFINITY, f32::min)
    }
}

/// The next speed of a taxi that has this far to go.
fn pace(speed: f32, left: f32) -> f32 {
    (speed + PICK_UP).min(TOP_SPEED).min((2.0 * BRAKING * left).sqrt())
}

#[derive(Default)]
pub(crate) enum Stage {
    /// Until it is known whether this is a new game.
    #[default]
    Waiting,
    Riding(Scene),
    /// On the way to the house in Torina City.
    Bus(Ride),
    Over,
}

pub(crate) struct Scene {
    steps: u32,
    along: f32,
    speed: f32,
    /// Number of the camera in `CAMERAS`.
    camera: usize,
    /// Steps since the taxi stopped.
    stopped: Option<u32>,
}

/// A taxi that has brought its guest home.
struct Leaving {
    along: f32,
    speed: f32,
    /// Steps spent waiting for other cars to pass.
    waited: u32,
}

#[derive(Resource)]
pub struct Intro {
    pub(crate) stage: Stage,
    route: Route,
    onward: Route,
    pub(crate) bus_route: Route,
    /// The taxi or the bus.
    pub(crate) taxi: Option<Entity>,
    leaving: Option<Leaving>,
    music: Track,
    loud: f32,
    /// How black the picture is after the intro was skipped.
    pub(crate) curtain: f32,
}

impl Default for Intro {
    fn default() -> Self {
        Self {
            stage: Stage::Waiting,
            route: Route::new(&ROUTE),
            onward: Route::new(&ONWARD),
            bus_route: arrival::route(),
            taxi: None,
            leaving: None,
            music: Track::Off,
            loud: 0.0,
            curtain: 0.0,
        }
    }
}

impl Intro {
    /// The player has the game in hand.
    pub fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Over)
    }

    /// This is not a new game.
    pub fn cancel(&mut self) {
        if matches!(self.stage, Stage::Waiting) {
            self.stage = Stage::Over;
        }
    }

    pub(crate) fn begin_music(&mut self, file: std::path::PathBuf) {
        self.music = Track::load(file, 0.0);
        self.loud = 1.0;
    }

    /// No other car may appear in the way of the taxi or the bus.
    pub fn needs(&self, spot: Vec2) -> bool {
        if matches!(self.stage, Stage::Bus(_)) {
            return arrival::needs(&self.bus_route, spot);
        }
        let coming = matches!(self.stage, Stage::Riding(_)) && self.route.distance(spot) < 30.0;
        coming || (self.leaving.is_some() && OVERTAKING.distance(spot) < 900.0)
    }
}

/// Run condition for all that the player does.
pub fn is_over(intro: Res<Intro>) -> bool {
    intro.is_over()
}

fn stand_at(
    (home, facing): (Vec2, f32),
    player: &mut PlayerState,
    rig: &mut CameraRig,
    body: &mut Query<(&mut Stepped, &mut Pose, &mut Visibility), (With<Player>, Without<Vehicle>)>,
) {
    player.place(home, facing);
    (rig.yaw, rig.pitch) = (facing, -4.0);
    if let Ok((mut stepped, _, mut visibility)) = body.single_mut() {
        stepped.jump(player.root());
        *visibility = Visibility::Inherited;
    }
}

/// One step of the taxi's way and of what Eric does.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn direct(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    audio: Res<GameAudio>,
    progress: Res<Progress>,
    mut intro: ResMut<Intro>,
    mut presses: ResMut<Presses>,
    mut player: ResMut<PlayerState>,
    mut rig: ResMut<CameraRig>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Pose, &mut Visibility), (With<Player>, Without<Vehicle>)>,
) {
    let intro = &mut *intro;
    if matches!(intro.stage, Stage::Waiting) {
        // `CL3_INTRO` shows it in screenshot runs too.
        if bare_run() && std::env::var_os("CL3_INTRO").is_none() {
            intro.stage = Stage::Over;
            return;
        }
        if progress.city == City::Torina {
            return;
        }
        intro.stage = Stage::Riding(Scene {
            steps: 0,
            along: 0.0,
            speed: 0.0,
            camera: 0,
            stopped: None,
        });
        intro.begin_music(asset(MUSIC));
        let (at, way) = (intro.route.point(0.0), intro.route.heading(0.0));
        let taxi = spawn_vehicle(&mut commands, &mut library, &cache, &TAXI, at, way, 0);
        commands.entity(taxi).entry::<Vehicle>().and_modify(|mut taxi| {
            (taxi.held, taxi.locked) = (true, true);
        });
        intro.taxi = Some(taxi);
    }

    let mut place = None;
    if let Stage::Riding(scene) = &mut intro.stage {
        *presses = Presses::default();
        scene.steps += 1;
        let length = intro.route.length();
        if scene.steps > OPENING && scene.stopped.is_none() {
            scene.speed = pace(scene.speed, length - scene.along);
            scene.along += scene.speed;
            if length - scene.along < 0.5 {
                (scene.along, scene.speed, scene.stopped) = (length, 0.0, Some(0));
            }
        }
        let at = intro.route.point(scene.along);
        let way = intro.route.heading(scene.along);
        place = Some((at, way, scene.speed));
        let (camera, reach) = CAMERAS[scene.camera];
        if at.distance(camera.truncate()) - CAR_EDGE > reach {
            scene.camera += 1;
        }
        // New cars and people stay out of the picture.
        rig.yaw = scene.sight(at).1;

        let since = scene.stopped.unwrap_or(0);
        if scene.stopped.is_some() {
            scene.stopped = Some(since + 1);
        }
        if since < DOOR_OPENS {
            player.ride(at, way, direction_vector(way) * scene.speed);
            if let Ok((mut stepped, _, mut visibility)) = body.single_mut() {
                stepped.jump(player.root());
                visibility.set_if_neq(Visibility::Hidden);
            }
        } else {
            (rig.yaw, rig.pitch) = (FACING_STREET, -4.0);
            if since == DOOR_OPENS {
                player.place(KERB, 0.0);
                audio.play(Sfx::CarDoor);
            }
            if since == DOOR_CLOSES {
                audio.play(Sfx::CarDoor);
            }
            if let Ok((mut stepped, mut pose, mut visibility)) = body.single_mut() {
                if since == DOOR_OPENS {
                    stepped.jump(player.root());
                    *visibility = Visibility::Inherited;
                } else {
                    stroll(&mut player, &mut pose, &mut stepped, HOME);
                    if player.vel == Vec2::ZERO {
                        // He watches the taxi leave.
                        let turn = turn_between(player.dir, FACING_STREET);
                        player.dir += turn.clamp(-6.0, 6.0);
                    }
                }
            }
            if since == DRIVES_OFF {
                intro.leaving = Some(Leaving { along: 0.0, speed: 0.0, waited: 0 });
            }
        }
        if since >= END {
            stand_at((HOME, FACING_STREET), &mut player, &mut rig, &mut body);
            intro.stage = Stage::Over;
        }
    }

    let Some(taxi) = intro.taxi else { return };
    if let Some(leaving) = &mut intro.leaving {
        let busy = vehicles.iter().any(|(entity, other)| {
            entity != taxi
                && matches!(other.driver, Driver::Autopilot(_))
                && other.position.distance(OVERTAKING) < 420.0
        });
        leaving.waited += 1;
        if leaving.along > 0.0 || !busy || leaving.waited > 150 {
            leaving.speed = (leaving.speed + PICK_UP).min(TOP_SPEED * 0.8);
            leaving.along += leaving.speed;
        }
        let along = leaving.along;
        place = Some((intro.onward.point(along), intro.onward.heading(along), leaving.speed));
    }
    let gone = intro.leaving.as_ref().is_some_and(|leaving| leaving.along >= intro.onward.length());
    if let (Some((at, way, speed)), Ok((_, mut vehicle))) = (place, vehicles.get_mut(taxi)) {
        vehicle.position = at;
        vehicle.motion.cruise(way, speed);
        vehicle.health = FULL_HEALTH;
        if gone {
            // From now on it is a car like any other.
            (vehicle.held, vehicle.locked, vehicle.passing) = (false, false, true);
            vehicle.driver = Driver::Autopilot(Autopilot {
                lane: Lane::nearest(at, way),
                speed,
                wait: 0,
                patience: 0,
                back: 0,
            });
        }
    }
    // `other.kill_object()`: whatever is in the taxi's way goes.
    if let Some((at, way, _)) = place.filter(|_| !gone) {
        let nose = at + direction_vector(way) * 30.0;
        for (entity, other) in &vehicles {
            if entity != taxi && other.passing && other.covers(nose, 34.0) {
                commands.entity(entity).try_despawn();
            }
        }
    }
    if gone {
        (intro.taxi, intro.leaving) = (None, None);
    }
}

impl Scene {
    /// The camera that is on: where it stands and which way it looks. It looks
    /// from 64 pixels behind that place, like all cameras of the original.
    fn sight(&self, taxi: Vec2) -> (Vec3, f32) {
        let (at, target) = if self.steps <= OPENING {
            let steps = self.steps as f32;
            (FIRST_CAMERA - Vec3::new(steps, 0.0, steps * 0.2), TRAIN)
        } else {
            (CAMERAS[self.camera].0, taxi)
        };
        (at, vector_direction(target - at.truncate()))
    }

    fn pulls_up(&self, length: f32) -> bool {
        self.stopped.is_some() || length - self.along < LAST_STRETCH
    }
}

/// Music, the engine, and the wish to skip all this.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn accompany(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    audio: Res<GameAudio>,
    mut dialogs: ResMut<Dialogs>,
    mut intro: ResMut<Intro>,
    mut player: ResMut<PlayerState>,
    mut rig: ResMut<CameraRig>,
    mut was_busy: Local<bool>,
    mut body: Query<(&mut Stepped, &mut Pose, &mut Visibility), (With<Player>, Without<Vehicle>)>,
    taxis: Query<&Transform, (With<Vehicle>, Without<FollowCamera>)>,
    camera: Query<&Transform, With<FollowCamera>>,
) {
    let skip = dialogs.answer(Question::SkipIntro) == Some(true);
    // The key that closed a question does not open the next one.
    let free = !dialogs.busy() && !std::mem::replace(&mut *was_busy, dialogs.busy());
    let on_bus = matches!(intro.stage, Stage::Bus(_));
    let riding = on_bus || matches!(intro.stage, Stage::Riding(_));
    if riding && skip {
        if let Some(taxi) = intro.taxi.take() {
            commands.entity(taxi).despawn();
        }
        intro.leaving = None;
        intro.stage = Stage::Over;
        intro.curtain = 1.0;
        let home = if on_bus { arrival::home() } else { (HOME, FACING_STREET) };
        stand_at(home, &mut player, &mut rig, &mut body);
        if on_bus {
            audio.hush();
            audio.bus(None);
            arrival::welcome(&mut dialogs);
        }
    } else if riding && free && keys.just_pressed(KeyCode::Enter) {
        dialogs.ask(Question::SkipIntro, "SKIP INTRO?");
        *was_busy = true;
    }
    intro.curtain = (intro.curtain - time.delta_secs() * 1.5).max(0.0);

    if !intro.music.is_off() {
        if intro.is_over() {
            intro.loud = (intro.loud - time.delta_secs() / QUIET_SECONDS).max(0.0);
        }
        let loud = intro.loud;
        if loud > 0.0 {
            audio.music(intro.music.clip(), loud);
        } else {
            audio.music(None, 0.0);
            intro.music = Track::Off;
        }
    }

    let speed = match (&intro.stage, &intro.leaving) {
        (_, Some(leaving)) => leaving.speed,
        (Stage::Riding(scene), _) => scene.speed,
        _ => 0.0,
    };
    let place = intro.taxi.and_then(|taxi| taxis.get(taxi).ok());
    if let Stage::Bus(ride) = &intro.stage {
        let ends = place.filter(|_| ride.hums()).zip(camera.single().ok());
        audio.bus(ends.map(|(bus, eye)| bus.translation.distance(eye.translation)));
        return;
    }
    let opening = matches!(&intro.stage, Stage::Riding(scene) if scene.steps <= OPENING);
    audio.taxi(place.filter(|_| !opening).zip(camera.single().ok()).map(|(taxi, eye)| {
        (speed, taxi.translation.distance(eye.translation))
    }));
}

/// Runs after `camera_follow` and replaces its view during the ride.
pub fn watch(
    intro: Res<Intro>,
    fixed: Res<Time<Fixed>>,
    taxis: Query<&Transform, (With<Vehicle>, Without<FollowCamera>)>,
    mut last: Local<Vec2>,
    mut camera: Query<(&mut Transform, &mut Projection), With<FollowCamera>>,
) {
    if let (Stage::Bus(ride), Ok((mut view, mut projection))) = (&intro.stage, camera.single_mut())
    {
        // Once it is a part of the traffic, nobody looks at it any more.
        if let Some(bus) = intro.taxi.and_then(|bus| taxis.get(bus).ok()) {
            *last = Vec2::new(bus.translation.x, bus.translation.z);
        }
        *view = ride.view(*last, fixed.overstep_fraction());
        if let Projection::Perspective(lens) = &mut *projection {
            lens.fov = Ride::field_of_view();
        }
        return;
    }
    let (Stage::Riding(scene), Ok((mut view, _))) = (&intro.stage, camera.single_mut()) else {
        return;
    };
    let Some(taxi) = intro.taxi.and_then(|taxi| taxis.get(taxi).ok()) else {
        return;
    };
    let taxi = Vec2::new(taxi.translation.x, taxi.translation.z);
    let part = fixed.overstep_fraction();
    if !scene.pulls_up(intro.route.length()) {
        let (mut at, yaw) = scene.sight(taxi);
        if scene.steps < OPENING {
            at -= Vec3::new(part, 0.0, part * 0.2);
        }
        *view = look(at, yaw, -4.0, 64.0);
        return;
    }
    // Once the taxi stands, the camera looks at who gets out.
    let since = scene.stopped.map_or(0.0, |steps| steps as f32 + part);
    let guest = ease(since, 0.0, DOOR_CLOSES as f32);
    let target = taxi.lerp(HOME, guest).extend(mix(14.0, 24.0, guest));
    let way = target - KERB_CAMERA;
    let pitch = way.z.atan2(way.truncate().length()).to_degrees();
    let shot = look(KERB_CAMERA, vector_direction(way.truncate()), pitch, 0.0);
    *view = between(shot, *view, ease(since, VIEW_TURNS as f32, END as f32));
}

#[derive(Component, Clone, Copy)]
pub(crate) enum IntroPart {
    Bar,
    Black,
    Skip,
    /// "Torina City 2007'"
    Caption,
}

pub fn setup_intro(mut commands: Commands, assets: Res<AssetServer>) {
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    for (top, bottom) in [(Val::Px(0.0), Val::Auto), (Val::Auto, Val::Px(0.0))] {
        commands.spawn((
            IntroPart::Bar,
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
    commands.spawn((
        IntroPart::Black,
        Visibility::Hidden,
        ZIndex(16),
        BackgroundColor(Color::BLACK),
        whole,
    ));
    // At 430, 450 of 640 by 480 in the original; here there has to be room for
    // the key that skips all this.
    commands.spawn((
        IntroPart::Caption,
        Visibility::Hidden,
        ZIndex(14),
        ImageNode::new(assets.load("textures/torina_caption.png")),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(100.0 * 390.0 / 640.0),
            top: Val::Percent(100.0 * 444.0 / 480.0),
            height: Val::Percent(100.0 * 28.0 / 480.0),
            aspect_ratio: Some(CAPTION.x / CAPTION.y),
            ..default()
        },
    ));
    commands.spawn((
        IntroPart::Skip,
        Visibility::Hidden,
        ZIndex(17),
        crate::pad::Hint("{ok}  Skip"),
        Text::default(),
        TextFont {
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(Color::srgba(0.6, 0.6, 0.6, 0.7)),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            bottom: Val::Px(12.0),
            ..default()
        },
    ));
}

pub fn show_intro(
    intro: Res<Intro>,
    dialogs: Res<Dialogs>,
    mut parts: Query<(&IntroPart, &mut Visibility, &mut Node, Option<&mut BackgroundColor>)>,
) {
    let (bars, black) = match &intro.stage {
        // Behind the question about the saved game one sees the town.
        Stage::Waiting => (0.0, if dialogs.busy() { 0.0 } else { 1.0 }),
        Stage::Riding(scene) => {
            let since = scene.stopped.unwrap_or(0) as f32;
            let steps = scene.steps as f32;
            // The picture goes dark for a moment between the train and the taxi.
            let change = 1.0 - ((steps - OPENING as f32).abs() / 12.0).min(1.0);
            let start = 1.0 - ease(steps, CURTAIN * 0.5, CURTAIN * 1.5);
            (1.0 - ease(since, VIEW_TURNS as f32, END as f32), start.max(change))
        }
        Stage::Bus(ride) => (1.0, ride.darkness()),
        Stage::Over => (0.0, intro.curtain),
    };
    let caption = matches!(&intro.stage, Stage::Bus(ride) if ride.shows_caption());
    for (part, mut visibility, mut node, background) in &mut parts {
        let shown = match part {
            IntroPart::Bar => bars > 0.0,
            IntroPart::Black => black > 0.0,
            IntroPart::Caption => caption,
            IntroPart::Skip => bars == 1.0 && black < 1.0,
        };
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        match (part, background) {
            (IntroPart::Bar, _) if shown => node.height = Val::Percent(100.0 * BAR * bars),
            (IntroPart::Black, Some(mut colour)) if shown => {
                colour.0 = Color::BLACK.with_alpha(black);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::STEPS_PER_SECOND;
    use crate::player::blocked_at;
    use crate::world::town_collision;

    /// The whole ride: place, heading and speed in every step.
    fn ride(route: &Route) -> Vec<(Vec2, f32, f32)> {
        let (mut along, mut speed) = (0.0, 0.0);
        let mut steps = Vec::new();
        while route.length() - along >= 0.5 {
            speed = pace(speed, route.length() - along);
            along += speed;
            steps.push((route.point(along), route.heading(along), speed));
            assert!(steps.len() < 2000, "the taxi never arrives");
        }
        steps
    }

    #[test]
    fn the_taxi_gets_there_smoothly() {
        let route = Route::new(&ROUTE);
        assert_eq!(route.point(0.0).to_array(), ROUTE[0]);
        assert_eq!(route.point(1e9).to_array(), ROUTE[19]);
        let steps = ride(&route);
        let seconds = steps.len() as f32 / STEPS_PER_SECOND;
        assert!((25.0..40.0).contains(&seconds), "{seconds} seconds");
        for pair in steps.windows(2) {
            assert!(pair[0].0.distance(pair[1].0) < TOP_SPEED + 0.1);
            assert!(turn_between(pair[0].1, pair[1].1).abs() < 9.0, "{:?}", pair[0]);
        }
        let (at, way, speed) = steps[steps.len() - 1];
        assert!(at.distance(Vec2::from_array(ROUTE[19])) < 0.6 && speed < 0.6);
        assert!(turn_between(way, 0.0).abs() < 2.0, "parallel to the kerb");
        // And it leaves the way it stands.
        let onward = Route::new(&ONWARD);
        assert_eq!(onward.point(0.0), route.point(1e9));
        assert!(turn_between(onward.heading(0.0), way).abs() < 2.0);
    }

    #[test]
    fn every_camera_gets_its_turn() {
        let route = Route::new(&ROUTE);
        let mut camera = 0;
        let mut turns = [0; CAMERAS.len()];
        for (at, _, _) in ride(&route) {
            turns[camera] += 1;
            if at.distance(CAMERAS[camera].0.truncate()) - CAR_EDGE > CAMERAS[camera].1 {
                camera += 1;
            }
        }
        assert!(turns.iter().all(|steps| *steps > 60), "{turns:?}");
    }

    #[test]
    fn eric_is_dropped_off_on_free_ground() {
        let world = town_collision();
        for part in 0..=10 {
            let at = KERB.lerp(HOME, part as f32 / 10.0);
            assert!(!blocked_at(&world, at.x, at.y, 5.0), "{at}");
        }
        assert!(!world.blocked(KERB_CAMERA.x, KERB_CAMERA.y));
        for route in [Route::new(&ROUTE), Route::new(&ONWARD)] {
            let mut along = 0.0;
            while along < route.length() {
                let at = route.point(along);
                assert!(!blocked_at(&world, at.x, at.y, 14.0), "{at}");
                along += 10.0;
            }
        }
    }
}
