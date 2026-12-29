//! Bowling in Torina City's alley: Crimelife 2's room 387.
//!
//! The ball goes from side to side (`vispath`) until the player holds it;
//! then an arrow swings (`object2667`) until they throw. Pins (`korina`) that
//! are touched count, and knock over others. Once the ball has reached a pin or
//! the gutter, `object2700` waits 48 steps and pays: more than 7 is a strike,
//! 7 a spare.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::buildings::{Buildings, Hall, HALLS};
use crate::crime::Crime;
use crate::torina::Drawing;
use crate::dialog::{Dialogs, Question};
use crate::holdup::{call_police, Holdup};
use crate::hud::Notices;
use crate::npcs::NewPed;
use crate::interiors::{corner, Place, TORINA_ROOMS};
use crate::library::Library;
use crate::modelfmt::{asset, gm_to_bevy};
use crate::physics::direction_vector;
use crate::player::{CameraRig, Player, PlayerState};
use crate::steps::{Presses, Stepped};

/// `ballbowlng`: 10 pixels wide, drawn twice as large.
const BALL: f32 = 10.0;
/// `korina`: 10 pixels wide.
const PIN: f32 = 5.0;
const BALL_FRICTION: f32 = 0.1;
const PIN_FRICTION: f32 = 0.5;
const THROW_SPEED: f32 = 9.0;
/// `visview` follows the ball up the lane, as far as its friction lets it.
const VIEW_SPEED: f32 = 7.0;
/// `vispath` with path 72 goes this far to either side, this fast.
const SWING: f32 = 36.0;
const SWING_SPEED: f32 = 4.0;
/// `object2667`: from 45 to 135 degrees, 5 a step; 10 steps before a throw.
const ARROW_TURN: f32 = 5.0;
const ARROW_WAIT: u32 = 10;
/// Game Maker draws the sprite of `object2667` flat at the height of its
/// depth, 2: above the lane, which lies at 0.5.
const ARROW_HEIGHT: f32 = 2.0;
/// `object2700`.
const RESULT_STEPS: u32 = 48;
/// After a game one stands by the lanes: `character` in room 389.
const AFTER: Vec2 = Vec2::new(370.0, 544.0);

/// The gutters and the back of the lane, `fallorio` and `object2701`, in
/// the coordinates of room 387.
const GUTTERS: [f32; 2] = [252.0, 356.0];
const BACK: f32 = 104.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pin {
    at: Vec2,
    speed: f32,
    direction: f32,
    hit: bool,
    counted: bool,
    strength: f32,
    turn: Vec2,
    falling: Vec2,
    /// `kanspelen`.
    wait: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// The ball goes from side to side.
    Swinging(f32),
    /// The arrow swings: its direction, whether it is going down, its wait.
    Aiming(f32, bool, u32),
    Rolling,
}

/// One throw, in the coordinates of room 387.
#[derive(Clone, Debug)]
pub struct Throw {
    phase: Phase,
    ball: Vec2,
    ball_speed: f32,
    ball_direction: f32,
    ball_z: f32,
    rolled: f32,
    pins: Vec<Pin>,
    view: Vec2,
    view_speed: f32,
    hits: u32,
    /// Steps since the ball reached something.
    result: Option<u32>,
}

/// What a throw earns: a word and the money.
pub fn payout(hits: u32) -> Option<(&'static str, u32)> {
    match hits {
        8.. => Some(("STRIKE ! ! !", 100)),
        7 => Some(("SPARE !", 40)),
        _ => None,
    }
}

impl Throw {
    pub fn new(pins: &[Vec2], ball: Vec2, view: Vec2) -> Self {
        Self {
            phase: Phase::Swinging(0.0),
            ball,
            ball_speed: 0.0,
            ball_direction: 90.0,
            ball_z: 0.0,
            rolled: 0.0,
            pins: pins
                .iter()
                .map(|at| Pin {
                    at: *at,
                    speed: 0.0,
                    direction: 0.0,
                    hit: false,
                    counted: false,
                    strength: 15.0,
                    turn: Vec2::ZERO,
                    falling: Vec2::ZERO,
                    wait: 10,
                })
                .collect(),
            view,
            view_speed: 0.0,
            hits: 0,
            result: None,
        }
    }

    /// One step; true once the result is due.
    pub fn step(&mut self, pressed: bool, rng: &mut impl Rng) -> bool {
        match self.phase {
            Phase::Swinging(along) => {
                // Out to the right, back across to the left, and home again.
                let along = (along + SWING_SPEED) % (SWING * 4.0);
                let offset = match along {
                    a if a < SWING => a,
                    a if a < SWING * 3.0 => SWING * 2.0 - a,
                    a => a - SWING * 4.0,
                };
                self.ball.x = 304.0 + offset;
                self.phase = if pressed {
                    Phase::Aiming(90.0, false, ARROW_WAIT)
                } else {
                    Phase::Swinging(along)
                };
            }
            Phase::Aiming(direction, down, wait) => {
                let direction = direction + if down { -ARROW_TURN } else { ARROW_TURN };
                let down = if direction > 135.0 { true } else if direction < 45.0 { false } else { down };
                if pressed && wait == 0 {
                    self.ball_speed = THROW_SPEED;
                    self.ball_direction = direction;
                    self.view_speed = VIEW_SPEED;
                    self.phase = Phase::Rolling;
                } else {
                    self.phase = Phase::Aiming(direction, down, wait.saturating_sub(1));
                }
            }
            Phase::Rolling => self.roll(rng),
        }
        if let Some(steps) = &mut self.result {
            *steps += 1;
            return *steps >= RESULT_STEPS;
        }
        false
    }

    fn roll(&mut self, rng: &mut impl Rng) {
        self.view.y -= self.view_speed;
        self.view_speed = (self.view_speed - BALL_FRICTION).max(0.0);
        if self.ball_speed > 16.0 {
            self.ball_speed *= 0.98;
        }
        let way = direction_vector(self.ball_direction);
        let before = self.ball;
        self.ball += way * self.ball_speed;
        self.rolled -= self.ball_speed * 6.0;
        self.ball_speed = (self.ball_speed - BALL_FRICTION).max(0.0);

        // Into the gutter or against the back: straight on, below the lane.
        let out = self.ball.x < GUTTERS[0] || self.ball.x > GUTTERS[1] || self.ball.y < BACK;
        if out && self.ball_z == 0.0 {
            self.ball_direction = 90.0;
            self.ball_z = -5.0;
            self.result.get_or_insert(0);
        }

        let ball = (self.ball, self.ball_speed, self.ball_direction);
        let mut stopped = false;
        for pin in &mut self.pins {
            if pin.at.distance(ball.0) >= BALL + PIN {
                continue;
            }
            self.result.get_or_insert(0);
            // Game Maker puts what runs into something solid back where it was.
            stopped |= !pin.hit;
            if knock(pin, ball.1, ball.2, 1.0, (-70.0, 140.0), rng) {
                self.hits += 1;
            }
        }
        if stopped {
            self.ball = before;
        }
        for one in 0..self.pins.len() {
            for other in 0..self.pins.len() {
                let (a, b) = (self.pins[one], self.pins[other]);
                if one == other || a.at.distance(b.at) >= PIN * 2.0 || b.speed <= 5.0 {
                    continue;
                }
                let pin = &mut self.pins[one];
                if knock(pin, b.speed, b.direction, 1.2, (-80.0, 150.0), rng) {
                    self.hits += 1;
                }
            }
        }
        for pin in &mut self.pins {
            pin.at += direction_vector(pin.direction) * pin.speed;
            pin.speed = if pin.speed > 0.0 {
                (pin.speed - PIN_FRICTION).max(0.0)
            } else {
                (pin.speed + PIN_FRICTION).min(0.0)
            };
            pin.wait -= 1;
            if pin.falling.x < 85.0 && pin.falling.y < 85.0 {
                pin.falling += pin.turn;
            }
        }
        // A ball that stops on the lane ends the throw too.
        if self.ball_speed == 0.0 {
            self.result.get_or_insert(0);
        }
    }

    pub fn hits(&self) -> u32 {
        self.hits
    }
}

/// `korina` hit by something that goes `speed` towards `direction`; true if it
/// counts now. Only the ball knocks pins that are still standing.
fn knock(
    pin: &mut Pin,
    speed: f32,
    direction: f32,
    push: f32,
    (spread, width): (f32, f32),
    rng: &mut impl Rng,
) -> bool {
    if speed <= 1.0 {
        if !pin.hit {
            pin.speed = 0.0;
        }
        return false;
    }
    let counts = !pin.counted;
    pin.counted = true;
    pin.strength -= speed;
    if !pin.hit && pin.strength <= 0.0 {
        pin.turn = Vec2::new(rng.gen_range(0.0..4.0), rng.gen_range(0.0..4.0));
        pin.hit = true;
    }
    if pin.hit {
        pin.direction = direction + spread + rng.gen_range(0.0..width);
        pin.speed = speed * push + if push == 1.0 { rng.gen_range(0.0..1.0) } else { 0.0 };
    } else if pin.wait < 1 {
        pin.wait = 10;
        pin.speed -= 2.0;
    }
    counts
}

/// A game in the alley, and what shows it.
#[derive(Resource, Default)]
pub struct Bowling {
    throw: Option<Throw>,
    lane: Option<Hall>,
    looks: Vec<Entity>,
    shapes: Option<[Drawing; 3]>,
}

#[derive(Component)]
pub(crate) enum Shown {
    Pin(usize),
    Ball,
    Arrow,
}

impl Bowling {
    pub fn playing(&self) -> bool {
        self.throw.is_some()
    }

    /// The player is on the lane, which is a room of its own: during a game,
    /// and while they are asked for another one. Nobody goes there with them.
    pub fn on_the_lane(&self) -> bool {
        self.playing() || self.lane.is_some()
    }

    /// The click of the fire button is the game's only during a game; at
    /// any other time it belongs to the gun in the player's hand.
    pub fn take_click(&self, presses: &mut Presses) -> bool {
        self.playing() && std::mem::take(&mut presses.fire)
    }

    /// A new throw on `lane`, in the coordinates of the world.
    pub fn start(&mut self, lane: &Hall) {
        let (Some(ball), Some(view)) = (lane.ball, lane.view) else { return };
        let room = corner(TORINA_ROOMS + HALLS.len() - 1);
        let local = |at: Vec2| at - room;
        let pins: Vec<Vec2> = lane.pins.iter().map(|at| local(*at)).collect();
        self.throw = Some(Throw::new(&pins, local(ball), local(view)));
        self.lane = Some(lane.clone());
    }
}

fn shapes() -> Option<[Drawing; 3]> {
    let read = |name: &str| {
        let data = std::fs::read(asset(&format!("torina/rooms/{name}.bin"))).ok()?;
        Drawing::parse(&data)
    };
    Some([read("pin")?, read("ball")?, read("arrow")?])
}

/// By the lanes.
fn back_to_the_hall(
    player: &mut PlayerState,
    body: &mut Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    player.place(corner(TORINA_ROOMS + 3) + AFTER, 90.0);
    if let Ok((mut stepped, mut visibility)) = body.single_mut() {
        stepped.jump(player.root());
        *visibility = Visibility::Inherited;
    }
}

/// One step of the game, and the end of it.
#[allow(clippy::too_many_arguments)]
pub fn play(
    mut commands: Commands,
    mut library: Library,
    mut bowling: ResMut<Bowling>,
    place: Res<Place>,
    (audio, mut crime): (Res<GameAudio>, ResMut<Crime>),
    (mut dialogs, mut notices, mut presses): (ResMut<Dialogs>, ResMut<Notices>, ResMut<Presses>),
    mut player: ResMut<PlayerState>,
    (mut holdup, buildings): (ResMut<Holdup>, Option<Res<Buildings>>),
    mut arrivals: MessageWriter<NewPed>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let pressed = bowling.take_click(&mut presses);
    let bowling = &mut *bowling;
    if let Some(again) = dialogs.answer(Question::BowlAgain) {
        if again {
            if let Some(lane) = bowling.lane.take() {
                bowling.start(&lane);
            }
        } else {
            bowling.lane = None;
            back_to_the_hall(&mut player, &mut body);
        }
    }
    if place.inside() != Some(TORINA_ROOMS + 3) {
        // Somebody left by other means; the game is over.
        (bowling.throw, bowling.lane) = (None, None);
    }
    let Some(throw) = &mut bowling.throw else {
        for entity in bowling.looks.drain(..) {
            commands.entity(entity).despawn();
        }
        return;
    };
    if bowling.looks.is_empty() {
        if bowling.shapes.is_none() {
            bowling.shapes = shapes();
        }
        let Some(shapes) = &bowling.shapes else {
            error!("cannot load what bowling needs");
            (bowling.throw, bowling.lane) = (None, None);
            return;
        };
        let mut spawn = |shown: Shown, shape: &Drawing| {
            let entity = commands.spawn((shown, Transform::IDENTITY, Visibility::Hidden)).id();
            shape.spawn_under(&mut commands, &mut library, entity);
            bowling.looks.push(entity);
        };
        for number in 0..throw.pins.len() {
            spawn(Shown::Pin(number), &shapes[0]);
        }
        spawn(Shown::Ball, &shapes[1]);
        spawn(Shown::Arrow, &shapes[2]);
    }

    let lane = corner(TORINA_ROOMS + HALLS.len() - 1);
    // Nobody is seen; the view follows `visview`.
    player.hold(lane + throw.view + Vec2::new(0.0, 45.0), 90.0);
    if let Ok((mut stepped, mut visibility)) = body.single_mut() {
        stepped.jump(player.root());
        *visibility = Visibility::Hidden;
    }
    let before = throw.hits;
    let done = throw.step(pressed, &mut rand::thread_rng());
    if throw.hits > before {
        audio.play(Sfx::SmallHit);
    }
    notices.status = format!("HITS: {}", throw.hits());
    notices.hint = match throw.phase {
        Phase::Swinging(_) => "Press {fire} to hold the ball here".into(),
        Phase::Aiming(..) => "Press {fire} to throw".into(),
        Phase::Rolling => String::new(),
    };
    if done {
        if let Some((word, money)) = payout(throw.hits) {
            crime.money += money;
            audio.play(Sfx::Money);
            dialogs.say(word);
            dialogs.say(format!("YOU WON {money}$"));
        }
        bowling.throw = None;
        if !crime.rampage() {
            dialogs.ask(Question::BowlAgain, "PLAY AGAIN?");
        } else if holdup.game_played() {
            // The police have had enough of it.
            bowling.lane = None;
            back_to_the_hall(&mut player, &mut body);
            dialogs.say("POLICE! You have been playing for too long, after all you did. The game is over!");
            if let Some(hall) = buildings.as_ref().and_then(|buildings| buildings.hall(TORINA_ROOMS + 3)) {
                call_police(hall.start, &mut arrivals);
            }
        } else {
            dialogs.ask(Question::BowlAgain, "PLAY AGAIN? IT IS FREE FOR YOU");
        }
    }
}

/// Puts the pins, the ball and the arrow where the game has them.
pub fn show(
    bowling: Res<Bowling>,
    mut camera: ResMut<CameraRig>,
    mut shown: Query<(&Shown, &mut Transform, &mut Visibility)>,
) {
    let Some(throw) = &bowling.throw else { return };
    (camera.yaw, camera.pitch) = (90.0, -16.0);
    let lane = corner(TORINA_ROOMS + HALLS.len() - 1);
    let at = |spot: Vec2, z: f32| gm_to_bevy([lane.x + spot.x, lane.y + spot.y, z]);
    for (shown, mut transform, mut visibility) in &mut shown {
        *visibility = Visibility::Inherited;
        *transform = match shown {
            Shown::Pin(number) => {
                let pin = &throw.pins[*number];
                // `d3d_transform_add_rotation_y(roty)`, then x.
                let tilt = Quat::from_rotation_x(pin.falling.x.to_radians())
                    * Quat::from_rotation_z(pin.falling.y.to_radians());
                Transform::from_translation(at(pin.at, 0.0)).with_rotation(tilt)
            }
            Shown::Ball => Transform::from_translation(at(throw.ball, throw.ball_z))
                .with_rotation(Quat::from_rotation_y(throw.ball_direction.to_radians())),
            Shown::Arrow => match throw.phase {
                Phase::Aiming(direction, ..) => Transform::from_translation(at(throw.ball, ARROW_HEIGHT))
                    .with_rotation(Quat::from_rotation_y(direction.to_radians())),
                _ => {
                    *visibility = Visibility::Hidden;
                    *transform
                }
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;
    use rand::SeedableRng;

    fn lane() -> Throw {
        let path = asset_root().join("torina/rooms/lane.tsv");
        let hall = Hall::parse(&std::fs::read_to_string(path).unwrap(), Vec2::ZERO).unwrap();
        Throw::new(&hall.pins, hall.ball.unwrap(), hall.view.unwrap())
    }

    #[test]
    fn the_fire_button_is_left_to_the_guns_outside_a_game() {
        let mut bowling = Bowling::default();
        let mut presses = Presses { fire: true, ..default() };
        assert!(!bowling.take_click(&mut presses));
        assert!(presses.fire, "the gun still gets the click");
        let path = asset_root().join("torina/rooms/lane.tsv");
        let lane = Hall::parse(&std::fs::read_to_string(path).unwrap(), Vec2::ZERO).unwrap();
        bowling.start(&lane);
        assert!(bowling.take_click(&mut presses));
        assert!(!presses.fire, "the game took it");
    }

    #[test]
    fn between_two_games_the_player_is_still_on_the_lane() {
        let hall = Hall { pins: vec![Vec2::ZERO], ball: Some(Vec2::ZERO), view: Some(Vec2::ZERO), ..default() };
        let mut bowling = Bowling::default();
        assert!(!bowling.on_the_lane());
        bowling.start(&hall);
        assert!(bowling.playing() && bowling.on_the_lane());
        // The throw is over, and nobody has answered yet.
        bowling.throw = None;
        assert!(!bowling.playing() && bowling.on_the_lane());
    }

    #[test]
    fn only_eight_or_seven_pay() {
        assert_eq!(payout(9), Some(("STRIKE ! ! !", 100)));
        assert_eq!(payout(8), Some(("STRIKE ! ! !", 100)));
        assert_eq!(payout(7), Some(("SPARE !", 40)));
        assert_eq!(payout(6), None);
        assert_eq!(payout(0), None);
    }

    #[test]
    fn the_ball_swings_until_held_and_the_arrow_until_thrown() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let mut throw = lane();
        let mut sides = (f32::MAX, f32::MIN);
        for _ in 0..80 {
            throw.step(false, &mut rng);
            sides = (sides.0.min(throw.ball.x), sides.1.max(throw.ball.x));
        }
        assert_eq!(sides, (304.0 - SWING, 304.0 + SWING));
        throw.step(true, &mut rng);
        assert!(matches!(throw.phase, Phase::Aiming(..)));
        // Too soon after the arrow appeared.
        throw.step(true, &mut rng);
        assert!(matches!(throw.phase, Phase::Aiming(..)));
        let mut turns = (f32::MAX, f32::MIN);
        for _ in 0..60 {
            throw.step(false, &mut rng);
            if let Phase::Aiming(direction, ..) = throw.phase {
                turns = (turns.0.min(direction), turns.1.max(direction));
            }
        }
        assert!(turns.0 >= 40.0 && turns.1 <= 140.0 && turns.1 - turns.0 > 80.0, "{turns:?}");
        throw.step(true, &mut rng);
        assert_eq!(throw.phase, Phase::Rolling);
    }

    /// Hits of a throw from `offset` beside the middle, at `angle`.
    fn bowl(offset: f32, angle: f32, seed: u64) -> u32 {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut throw = lane();
        throw.ball.x += offset;
        throw.phase = Phase::Aiming(angle, false, 0);
        throw.step(true, &mut rng);
        let mut steps = 0;
        while !throw.step(false, &mut rng) {
            steps += 1;
            assert!(steps < 600, "never ends");
        }
        assert!(throw.hits() <= 9);
        throw.hits()
    }

    #[test]
    fn a_good_throw_knocks_pins_down_and_a_bad_one_does_not() {
        let good: Vec<u32> = (0..20).map(|seed| bowl(0.0, 87.0, seed)).collect();
        assert!(good.iter().all(|hits| *hits >= 6), "{good:?}");
        assert!(good.iter().any(|hits| *hits >= 8), "a strike now and then: {good:?}");
        for seed in 0..5 {
            assert_eq!(bowl(-36.0, 105.0, seed), 0, "into the gutter");
            assert_eq!(bowl(36.0, 45.0, seed), 0, "into the other gutter");
        }
    }
}
