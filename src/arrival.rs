//! How a new game begins in Torina City: a bus drives past the museum and
//! leaves the player, who has just moved here, in front of his house.
//!
//! The bus, its route and pace, the words, the sounds and the camera are those
//! of Crimelife 2 (`introcam1`, `object2505`, `object2506` and `object2508`).
//! There the game goes on as soon as the bus has left. Here the camera first
//! comes closer to the one who stands there with his bag, and the bus drives
//! on through the town. `intro.rs` has the black bars, the music and the key
//! that skips it all.

use bevy::prelude::*;

use crate::audio::{GameAudio, Sfx};
use crate::cities::{City, TORINA_CORNER};
use crate::dialog::Dialogs;
use crate::intro::{Intro, Route, Stage};
use crate::library::Library;
use crate::modelfmt::{asset, ModelCache};
use crate::physics::{direction_vector, vector_direction};
use crate::player::{CameraRig, Player, PlayerState};
use crate::progress::Progress;
use crate::roads::Lane;
use crate::steps::{Presses, Stepped};
use crate::vehicles::{spawn_vehicle, Autopilot, Driver, Vehicle, BUS, FULL_HEALTH};
use crate::wasted::{ease, look};
use crate::world::CollisionWorld;

/// `introsnd`, a MIDI file, played through a SoundFont by `make_arrival.py`.
pub const MUSIC: &str = "audio/torina_intro.ogg";

/// `buspath1`
const ROUTE: [[f32; 2]; 6] = [
    [6864.0, 3392.0],
    [7456.0, 3392.0],
    [7536.0, 3376.0],
    [7600.0, 3328.0],
    [7632.0, 3264.0],
    [7632.0, 3152.0],
];
/// It leaves to the north: `action_set_motion(90, 0.2)`.
const AWAY: f32 = 90.0;
const PACE: f32 = 3.0;
const BRAKING: f32 = 0.1;
const PICK_UP: f32 = 0.2;
const LEAVING_PACE: f32 = 4.0;
/// Room for the bus on its way, for cars that want to appear there.
const CLEAR: f32 = 70.0;
/// Where cars would come from that run into its back.
const BEHIND: f32 = 900.0;

/// `startx = x + 66`: on the pavement, behind the bus.
const DROP_OFF: Vec2 = Vec2::new(7698.0, 3152.0);
/// Towards the house.
const FACING: f32 = 0.0;

/// `introcam1` drifts along `path71` while it sinks.
const CAMERA: Vec2 = Vec2::new(7448.0, 2864.0);
const DRIFT: Vec2 = Vec2::new(64.0, 80.0);
const DRIFT_PACE: f32 = 0.2;
const CAMERA_HEIGHT: f32 = 200.0;
const SINKING: f32 = 0.5;
const VIEW: f32 = 45.0;
/// Where it goes to see him with his bag, once the bus is out of the way.
const CLOSE: Vec3 = Vec3::new(7634.0, 3092.0, 34.0);

/// Steps before the bus stands that its brakes are heard.
const BRAKES: f32 = 83.0;
/// `action_sleep(1000)`
const STANDS: u32 = 30;
// Steps after it has started again.
const JOINS_TRAFFIC: u32 = 70;
const COMES_CLOSER: f32 = 62.0;
const IS_CLOSE: f32 = 112.0;
const END: u32 = 185;
/// Steps in which the picture goes dark at the end.
const DARKENING: f32 = 12.0;
/// The words stay for 90 steps once one can see anything.
const CAPTION: std::ops::Range<u32> = 24..114;

/// The ride so far.
#[derive(Default)]
pub struct Ride {
    steps: u32,
    along: f32,
    speed: f32,
    /// Steps since the bus has stopped.
    stopped: Option<u32>,
    /// How far it has driven on.
    away: f32,
    braked: bool,
}

/// What happens in a step besides the bus moving.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Cue {
    brakes: bool,
    gets_out: bool,
    joins_traffic: bool,
    over: bool,
}

pub fn route() -> Route {
    Route::new(&ROUTE)
}

fn in_torina(at: Vec2) -> Vec2 {
    TORINA_CORNER + at
}

impl Ride {
    fn step(&mut self, route: &Route) -> Cue {
        let mut cue = Cue::default();
        self.steps += 1;
        let left = route.length() - self.along;
        if let Some(since) = &mut self.stopped {
            *since += 1;
            cue.gets_out = *since == STANDS;
            cue.joins_traffic = *since == STANDS + JOINS_TRAFFIC;
            cue.over = *since == STANDS + END;
            if *since > STANDS {
                self.speed = (self.speed + PICK_UP).min(LEAVING_PACE);
                self.away += self.speed;
            }
            return cue;
        }
        self.speed = PACE.min((2.0 * BRAKING * left).sqrt());
        self.along += self.speed;
        if left - self.speed < 0.5 {
            (self.along, self.speed, self.stopped) = (route.length(), 0.0, Some(0));
        }
        cue.brakes = !self.braked && left < BRAKES * PACE;
        self.braked |= cue.brakes;
        cue
    }

    /// Where the bus is in its town, and which way it faces.
    fn bus(&self, route: &Route) -> (Vec2, f32) {
        if self.stopped.is_some() {
            (route.point(self.along) + direction_vector(AWAY) * self.away, AWAY)
        } else {
            (route.point(self.along), route.heading(self.along))
        }
    }

    /// Steps since it drives away, 0 before that.
    fn leaving(&self) -> f32 {
        self.stopped.map_or(0.0, |since| since.saturating_sub(STANDS) as f32)
    }

    fn has_got_out(&self) -> bool {
        self.stopped.is_some_and(|since| since >= STANDS)
    }

    pub fn shows_caption(&self) -> bool {
        CAPTION.contains(&self.steps)
    }

    /// How black the picture is.
    pub fn darkness(&self) -> f32 {
        let start = 1.0 - ease(self.steps as f32, 8.0, 30.0);
        start.max(ease(self.leaving(), END as f32 - DARKENING, END as f32 - 1.0))
    }

    /// The engine is heard until the recording of the stop takes over.
    pub fn hums(&self) -> bool {
        !self.braked
    }

    /// Eye and target of the camera, in the town, `part` of a step later.
    fn sight(&self, bus: Vec2, part: f32) -> (Vec3, Vec3) {
        let steps = self.steps as f32 + part;
        let drift = DRIFT.clamp_length_max(DRIFT_PACE * steps);
        let sunk = (CAMERA_HEIGHT - SINKING * steps).max(0.0);
        let far = (CAMERA + drift).extend(50.0 + sunk);
        let since = self.stopped.map_or(0.0, |since| since as f32 + part);
        // `d3d_set_projection_ext` looks at the bus, and then at who got out.
        let on_him = ease(since, STANDS as f32, STANDS as f32 + 40.0);
        let target = bus.lerp(DROP_OFF, on_him).extend(25.0 + sunk);
        let leaving = if self.leaving() > 0.0 { self.leaving() + part } else { 0.0 };
        let closer = ease(leaving, COMES_CLOSER, IS_CLOSE);
        let him = DROP_OFF.extend(17.0);
        (far.lerp(CLOSE, closer), target.lerp(him, closer))
    }

    /// The view of the camera, with `bus` where it is drawn in the world.
    pub fn view(&self, bus: Vec2, part: f32) -> Transform {
        let (eye, target) = self.sight(bus - TORINA_CORNER, part);
        let way = target - eye;
        let pitch = way.z.atan2(way.truncate().length()).to_degrees();
        let eye = in_torina(eye.truncate()).extend(eye.z);
        look(eye, vector_direction(way.truncate()), pitch, 0.0)
    }

    pub fn field_of_view() -> f32 {
        VIEW.to_radians()
    }
}

/// No car may appear where the bus drives, or right behind it.
pub fn needs(route: &Route, spot: Vec2) -> bool {
    let spot = spot - TORINA_CORNER;
    let start = route.point(0.0);
    let away = route.point(f32::MAX) + direction_vector(AWAY) * BEHIND;
    let on = |a: Vec2, b: Vec2| {
        let part = (spot - a).dot(b - a) / a.distance_squared(b);
        a.lerp(b, part.clamp(0.0, 1.0)).distance(spot) < CLEAR
    };
    route.distance(spot) < CLEAR
        || on(start - Vec2::X * BEHIND, start)
        || on(route.point(f32::MAX), away)
}

/// Where the player is from then on, and which way he looks.
pub fn home() -> (Vec2, f32) {
    (in_torina(DROP_OFF), FACING)
}

pub fn welcome(dialogs: &mut Dialogs) {
    dialogs.say(
        "Welcome to Torina City! You have just moved here, and this is your house. Look around, \
         take a car and find the guns, go bowling or earn money with the side jobs.",
    );
}

/// The bag, in the left hand of either hero.
#[derive(Component)]
pub(crate) struct Bag;

pub fn give_bag(commands: &mut Commands, library: &mut Library, hand: Entity) {
    commands.spawn((
        Bag,
        Mesh3d(library.part("bag", [1.0; 3], [0.0; 3])),
        MeshMaterial3d(library.solid("s_tex_bag_0")),
        Transform::default(),
        Visibility::Hidden,
        ChildOf(hand),
    ));
}

pub(crate) fn show_bag(intro: Res<Intro>, mut bags: Query<&mut Visibility, With<Bag>>) {
    let held = matches!(&intro.stage, Stage::Bus(ride) if ride.has_got_out());
    for mut visibility in &mut bags {
        visibility.set_if_neq(if held { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// One step of the bus and of who sits in it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn ride(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    audio: Res<GameAudio>,
    progress: Res<Progress>,
    world: Res<CollisionWorld>,
    mut dialogs: ResMut<Dialogs>,
    mut intro: ResMut<Intro>,
    mut presses: ResMut<Presses>,
    mut player: ResMut<PlayerState>,
    mut rig: ResMut<CameraRig>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Visibility), (With<Player>, Without<Vehicle>)>,
) {
    let intro = &mut *intro;
    // The town is built in the first frame after the menu.
    let ready = progress.city == City::Torina && world.torina.is_some();
    if matches!(intro.stage, Stage::Waiting) && ready {
        let (at, way) = Ride::default().bus(&intro.bus_route);
        let at = in_torina(at);
        let bus = spawn_vehicle(&mut commands, &mut library, &cache, &BUS, at, way, 0);
        commands.entity(bus).entry::<Vehicle>().and_modify(|mut bus| {
            (bus.held, bus.locked) = (true, true);
        });
        intro.taxi = Some(bus);
        intro.begin_music(asset(MUSIC));
        intro.stage = Stage::Bus(Ride::default());
    }
    let Stage::Bus(ride) = &mut intro.stage else { return };
    *presses = Presses::default();
    let cue = ride.step(&intro.bus_route);
    let (at, way) = ride.bus(&intro.bus_route);
    let (at, speed) = (in_torina(at), ride.speed);

    if cue.brakes {
        audio.play_clear(Sfx::BusStop);
    }
    let (home, facing) = home();
    if let Ok((mut stepped, mut visibility)) = body.single_mut() {
        if cue.gets_out {
            player.place(home, facing);
            stepped.jump(player.root());
            *visibility = Visibility::Inherited;
        } else if !ride.has_got_out() {
            player.ride(at, way, direction_vector(way) * speed);
            stepped.jump(player.root());
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    // New cars and people stay out of the picture.
    let (eye, target) = ride.sight(at - TORINA_CORNER, 0.0);
    rig.yaw = vector_direction((target - eye).truncate());

    if let Some(bus) = intro.taxi {
        if let Ok((_, mut vehicle)) = vehicles.get_mut(bus) {
            vehicle.position = at;
            vehicle.motion.cruise(way, speed);
            vehicle.health = FULL_HEALTH;
            if cue.joins_traffic {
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
        // Whatever is in its way goes.
        let nose = at + direction_vector(way) * 110.0;
        for (entity, other) in &vehicles {
            if entity != bus && other.passing && other.covers(nose, 40.0) {
                commands.entity(entity).try_despawn();
            }
        }
        if cue.joins_traffic {
            intro.taxi = None;
        }
    }
    if cue.over {
        (rig.yaw, rig.pitch) = (facing, -4.0);
        intro.stage = Stage::Over;
        intro.curtain = 1.0;
        welcome(&mut dialogs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{turn_between, STEPS_PER_SECOND};
    use crate::player::blocked_at;

    /// Every step until the game goes on.
    fn whole() -> Vec<(Vec2, f32, Cue, Ride)> {
        let route = route();
        let mut ride = Ride::default();
        let mut steps = Vec::new();
        loop {
            let cue = ride.step(&route);
            let (at, way) = ride.bus(&route);
            steps.push((at, way, cue, Ride { ..ride }));
            assert!(steps.len() < 2000, "it never ends");
            if cue.over {
                return steps;
            }
        }
    }

    #[test]
    fn the_bus_drives_smoothly_and_everything_happens_once() {
        let steps = whole();
        let seconds = steps.len() as f32 / STEPS_PER_SECOND;
        assert!((15.0..22.0).contains(&seconds), "{seconds} seconds");
        for pair in steps.windows(2) {
            assert!(pair[0].0.distance(pair[1].0) <= LEAVING_PACE + 0.1);
            assert!(turn_between(pair[0].1, pair[1].1).abs() < 5.0, "{}", pair[0].0);
        }
        let when = |test: fn(&Cue) -> bool| {
            let found: Vec<usize> =
                (0..steps.len()).filter(|step| test(&steps[*step].2)).collect();
            assert_eq!(found.len(), 1);
            found[0]
        };
        let order = [
            when(|cue| cue.brakes),
            when(|cue| cue.gets_out),
            when(|cue| cue.joins_traffic),
            when(|cue| cue.over),
        ];
        assert!(order.is_sorted(), "{order:?}");
        assert!(steps[order[1]].0.distance(Vec2::new(7632.0, 3152.0)) < 0.5);
        assert!(steps[steps.len() - 1].3.darkness() > 0.99);
    }

    #[test]
    fn the_street_is_free_and_the_player_stands_on_the_pavement() {
        let world = crate::torina::collision();
        let bus = crate::vehicles::parked(&BUS, Vec2::ZERO, 0.0);
        for (at, way, cue, _) in whole() {
            let (ahead, side) = (direction_vector(way), direction_vector(way).perp());
            for (x, y) in [(1.0, 1.0), (1.0, -1.0), (0.0, 1.0), (0.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let corner = in_torina(at) + ahead * bus.half.x * x + side * bus.half.y * y;
                assert!(!blocked_at(&world, corner.x, corner.y, 1.0), "{at}: {x}, {y}");
            }
            if cue.joins_traffic {
                let lane = Lane::nearest(in_torina(at), way);
                assert!(turn_between(lane.direction(), way).abs() < 1.0);
                assert!(lane.point(lane.progress(in_torina(at))).distance(in_torina(at)) < 60.0);
                break;
            }
        }
        let (home, _) = home();
        assert!(!blocked_at(&world, home.x, home.y, 5.0));
        assert!(needs(&route(), in_torina(Vec2::new(7632.0, 3000.0))));
        assert!(!needs(&route(), in_torina(Vec2::new(4000.0, 770.0))));
    }

    /// Nothing solid, and not the bus, is between the camera and him at the end.
    #[test]
    fn one_sees_him_with_his_bag() {
        let world = crate::torina::collision();
        let mut bus = crate::vehicles::parked(&BUS, Vec2::ZERO, AWAY);
        let mut seen = 0;
        for (at, way, _, ride) in whole() {
            let (eye, target) = ride.sight(at, 0.0);
            (bus.position, bus.motion.heading) = (at, way);
            assert!(!bus.covers(eye.truncate(), 5.0), "the camera is in the bus at {at}");
            let clear = (0..=50).all(|part| {
                let spot = eye.lerp(target, part as f32 / 50.0);
                let there = in_torina(spot.truncate());
                let low = !world.blocked(there.x, there.y) || world.height_at(there) < spot.z;
                low && !bus.covers(spot.truncate(), 1.0)
            });
            if ride.leaving() >= IS_CLOSE && ride.darkness() == 0.0 {
                assert!(clear, "{at}");
                seen += 1;
            }
        }
        assert!(seen > 45, "only {seen} steps");
    }
}
