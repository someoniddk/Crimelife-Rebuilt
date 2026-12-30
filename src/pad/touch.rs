//! The controls on the screen of a phone. They are one more controller: a stick
//! and buttons with the names of Xbox's, so that all texts and menus know them.
//! A finger beside them looks around, or points in a menu.
//!
//! `CL3_TOUCH=1` shows them on a computer too, where the mouse is the finger.

use bevy::input::keyboard::Key as Typed;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{AppLifecycle, PrimaryWindow};
use std::collections::HashMap;

use super::{One, Pad, PadButton, Scene};
use crate::hud::SCREEN_HEIGHT;

/// How far the knob of the stick goes, and how far a finger pushes it to run.
const REACH: f32 = 46.0;
const RUNS: f32 = 74.0;
/// A finger that lands left of this, and below the other, walks.
const STICK_SIDE: f32 = 0.42;
const STICK_TOP: f32 = 170.0;
const STICK_AT: Vec2 = Vec2::new(110.0, 356.0);
/// Counts of a mouse for a pixel of the original's screen.
const TURNS: f32 = 2.8;
/// A finger that moves less is a tap.
const STILL: f32 = 12.0;
const MOST: usize = 16;
/// A finger is no needle: this much beside a button still hits it.
const THICK: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Left(f32),
    Middle(f32),
    Right(f32),
}

/// A button on the screen, in pixels of the original's screen.
#[derive(Clone, Copy, Debug)]
struct Key {
    button: PadButton,
    x: Side,
    y: f32,
    size: f32,
    word: &'static str,
}

impl Key {
    fn at(&self, width: f32) -> Vec2 {
        let x = match self.x {
            Side::Left(x) => x,
            Side::Middle(x) => width / 2.0 + x,
            Side::Right(x) => width - x,
        };
        Vec2::new(x, self.y)
    }
}

const fn key(button: PadButton, x: Side, y: f32, size: f32, word: &'static str) -> Key {
    Key { button, x, y, size, word }
}

use Side::{Left, Middle, Right};
use PadButton as B;

const PHONE: Key = key(B::Up, Middle(-105.0), 24.0, 19.0, "PHONE");
const JOB: Key = key(B::Right, Middle(-35.0), 24.0, 19.0, "JOB");
const MAP: Key = key(B::Select, Middle(35.0), 24.0, 19.0, "MAP");
const PAUSE: Key = key(B::Start, Middle(105.0), 24.0, 19.0, "PAUSE");

const ON_FOOT: [Key; 13] = [
    key(B::RightTrigger, Right(72.0), 372.0, 42.0, "FIRE"),
    key(B::LeftTrigger, Right(164.0), 420.0, 30.0, "AIM"),
    key(B::West, Right(62.0), 282.0, 27.0, "JUMP"),
    key(B::North, Right(142.0), 340.0, 27.0, "ENTER"),
    key(B::East, Right(130.0), 270.0, 24.0, "PAY"),
    key(B::RightStick, Right(236.0), 432.0, 23.0, "CROUCH"),
    key(B::RightShoulder, Right(214.0), 372.0, 23.0, "GUN"),
    key(B::Down, Right(196.0), 306.0, 21.0, "HANDS"),
    key(B::LeftShoulder, Right(272.0), 372.0, 21.0, "GUN"),
    PHONE,
    JOB,
    MAP,
    PAUSE,
];

const AT_THE_WHEEL: [Key; 15] = [
    key(B::RightTrigger, Right(68.0), 366.0, 44.0, "GAS"),
    key(B::LeftTrigger, Right(166.0), 412.0, 34.0, "BRAKE"),
    key(B::South, Right(58.0), 270.0, 27.0, "BRAKE/UP"),
    key(B::LeftShoulder, Right(136.0), 312.0, 25.0, "LIFT/DN"),
    key(B::North, Right(212.0), 346.0, 25.0, "EXIT"),
    key(B::RightShoulder, Right(126.0), 244.0, 23.0, "SHOOT"),
    key(B::East, Right(196.0), 284.0, 21.0, "PAY"),
    key(B::LeftStick, Left(212.0), 436.0, 23.0, "HORN"),
    key(B::Down, Left(266.0), 446.0, 19.0, "RADIO"),
    key(B::West, Left(314.0), 446.0, 19.0, "SONG"),
    key(B::Left, Left(362.0), 446.0, 19.0, "LAST"),
    PHONE,
    JOB,
    MAP,
    PAUSE,
];

const CROSS: [Key; 4] = [
    key(B::Up, Left(110.0), 300.0, 25.0, "^"),
    key(B::Down, Left(110.0), 412.0, 25.0, "v"),
    key(B::Left, Left(54.0), 356.0, 25.0, "<"),
    key(B::Right, Left(166.0), 356.0, 25.0, ">"),
];
const YES: Key = key(B::South, Right(150.0), 420.0, 30.0, "OK");
const NO: Key = key(B::East, Right(66.0), 380.0, 30.0, "BACK");
const DIALOG: [Key; 6] = [CROSS[0], CROSS[1], CROSS[2], CROSS[3], YES, NO];
/// The phone of the game stands on the right.
const WITH_PHONE: [Key; 6] = [
    CROSS[0],
    CROSS[1],
    CROSS[2],
    CROSS[3],
    key(B::South, Left(258.0), 390.0, 30.0, "OK"),
    key(B::East, Left(330.0), 430.0, 27.0, "BACK"),
];
const TYPING: [Key; 3] = [key(B::West, Right(234.0), 432.0, 28.0, "PASTE"), YES, NO];
const FILM: [Key; 1] = [key(B::South, Right(66.0), 420.0, 27.0, "SKIP")];
const CINEMA: [Key; 2] = [YES, NO];
const CLOSE: [Key; 1] = [NO];

fn keys(scene: Scene, sits: bool) -> &'static [Key] {
    match scene {
        Scene::Game if sits => &AT_THE_WHEEL,
        Scene::Game => &ON_FOOT,
        Scene::Phone => &WITH_PHONE,
        Scene::Dialog => &DIALOG,
        Scene::Typing => &TYPING,
        Scene::Film => &FILM,
        Scene::Cinema | Scene::Arcade => &CINEMA,
        Scene::Map | Scene::KeyWanted => &CLOSE,
        // One points at what is there.
        Scene::Title | Scene::Menu { .. } => &[],
    }
}

/// One points at what is there.
fn points(scene: Scene) -> bool {
    matches!(scene, Scene::Title | Scene::Menu { .. })
}

fn has_stick(scene: Scene) -> bool {
    matches!(scene, Scene::Game | Scene::Arcade)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Walk,
    Look,
    /// Moving on from the button also looks around, as for shooting.
    Hold(PadButton),
    /// Presses the mouse where it is.
    Point,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    does: Does,
    from: Vec2,
    at: Vec2,
    moved: Vec2,
    fresh: bool,
    /// Lifted, but it still counts in this frame: a tap can begin and end
    /// between two of them.
    gone: bool,
}

#[derive(Resource)]
pub struct Touch {
    pub on: bool,
    fingers: HashMap<u64, Finger>,
    /// Aiming goes on until the button is tapped again: the thumb is needed
    /// for looking around.
    aims: bool,
    /// The player has taken a controller, until a finger is back.
    away: bool,
    /// The app comes back from behind another one.
    pauses: bool,
    scene: Option<(Scene, bool)>,
    /// Where the last finger was, in the window.
    pub pointer: Option<Vec2>,
    presses: bool,
    now: One,
}

impl Default for Touch {
    fn default() -> Self {
        Self {
            on: cfg!(target_os = "android") && !crate::in_headset() || std::env::var_os("CL3_TOUCH").is_some(),
            fingers: HashMap::new(),
            aims: false,
            away: false,
            pauses: false,
            scene: None,
            pointer: None,
            presses: false,
            now: One::default(),
        }
    }
}

/// What the system says about one finger.
#[derive(Clone, Copy, Debug)]
enum News {
    Down(u64, Vec2),
    Move(u64, Vec2),
    Up(u64),
}

/// What a frame of touching comes to, besides the buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Moves {
    /// As the mouse would have moved.
    drag: Vec2,
    pointer: Option<Vec2>,
    /// The mouse button is down.
    press: bool,
}

impl Touch {
    pub(super) fn state(&self) -> One {
        self.now
    }

    pub(super) fn away(&self) -> bool {
        self.away
    }

    pub(super) fn come_back(&mut self) {
        self.away = false;
    }

    pub(super) fn put_away(&mut self) {
        if !self.away {
            (self.away, self.aims) = (true, false);
            self.fingers.clear();
        }
    }

    /// The buttons that can be seen.
    fn keys(&self, scene: Scene, sits: bool) -> &'static [Key] {
        if self.away { &[] } else { keys(scene, sits) }
    }

    fn feel(&mut self, news: &[News], width: f32, scene: Scene, sits: bool) -> Moves {
        self.fingers.retain(|_, finger| !finger.gone);
        for finger in self.fingers.values_mut() {
            (finger.fresh, finger.moved) = (false, Vec2::ZERO);
        }
        if self.scene != Some((scene, sits)) {
            // What was held down belongs to what was there before.
            self.scene = Some((scene, sits));
            self.fingers.clear();
            self.aims = false;
        }
        for new in news {
            match *new {
                // Nobody presses what they cannot see. This one only calls the
                // buttons back.
                News::Down(..) if std::mem::take(&mut self.away) && !points(scene) => {}
                News::Down(id, at) => {
                    let does = self.meaning(at, width, scene, sits);
                    if does == Does::Hold(PadButton::LeftTrigger) && scene == Scene::Game && !sits {
                        self.aims = !self.aims;
                    }
                    self.fingers.insert(id, Finger { does, from: at, at, moved: Vec2::ZERO, fresh: true, gone: false });
                }
                News::Move(id, at) => {
                    if let Some(finger) = self.fingers.get_mut(&id) {
                        finger.moved += at - finger.at;
                        finger.at = at;
                    }
                }
                News::Up(id) => {
                    if let Some(finger) = self.fingers.get_mut(&id) {
                        finger.gone = true;
                    }
                }
            }
        }

        let mut now = One::default();
        let mut moves = Moves::default();
        for finger in self.fingers.values() {
            match finger.does {
                Does::Walk => {
                    let push = finger.at - finger.from;
                    now.left = (push / REACH).clamp_length_max(1.0) * Vec2::new(1.0, -1.0);
                    if push.length() > RUNS && !sits && scene == Scene::Game {
                        now.held |= PadButton::LeftStick.bit();
                    }
                }
                Does::Look => {
                    // The map is pulled along, everything else is looked over.
                    moves.drag += finger.moved * if scene == Scene::Map { -1.0 } else { TURNS };
                    let tap = finger.gone && finger.at.distance(finger.from) < STILL;
                    if tap && scene == Scene::Dialog {
                        (moves.press, moves.pointer) = (true, Some(finger.at));
                    }
                }
                Does::Hold(button) => {
                    let aim = button == PadButton::LeftTrigger && scene == Scene::Game && !sits;
                    if !aim {
                        now.held |= button.bit();
                    }
                    if scene == Scene::Game {
                        moves.drag += finger.moved * TURNS;
                    }
                }
                Does::Point => (moves.press, moves.pointer) = (!finger.gone || finger.fresh, Some(finger.at)),
            }
        }
        if self.aims {
            now.held |= PadButton::LeftTrigger.bit();
        }
        if std::mem::take(&mut self.pauses) && matches!(scene, Scene::Game) {
            now.held |= PadButton::Start.bit();
        }
        self.now = now;
        moves
    }

    fn meaning(&self, at: Vec2, width: f32, scene: Scene, sits: bool) -> Does {
        let near = |key: &&Key| at.distance(key.at(width)) - key.size;
        let hit = keys(scene, sits).iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(key) = hit.filter(|key| near(key) < THICK) {
            return Does::Hold(key.button);
        }
        let walks = self.fingers.values().any(|finger| finger.does == Does::Walk && !finger.gone);
        if has_stick(scene) && !walks && at.x < width * STICK_SIDE && at.y > STICK_TOP {
            return Does::Walk;
        }
        if points(scene) { Does::Point } else { Does::Look }
    }
}

/// Runs before `read_pad`, which takes the buttons from here.
#[allow(clippy::too_many_arguments)]
pub fn feel_fingers(
    touches: Res<Touches>,
    mut cycle: MessageReader<AppLifecycle>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pad: Res<Pad>,
    keys: Res<ButtonInput<Typed>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut touch: ResMut<Touch>,
) {
    if !touch.on {
        cycle.clear();
        return;
    }
    if cycle.read().any(|event| *event == AppLifecycle::Running) {
        touch.fingers.clear();
        touch.pauses = true;
        #[cfg(target_os = "android")]
        {
            crate::android::hide_bars();
            super::bluetooth::forget();
        }
    }
    let Ok(window) = windows.single() else { return };
    // The menu makes everything smaller in a narrow window; the fingers don't care.
    let scale = window.height() / SCREEN_HEIGHT;
    if scale <= 0.0 {
        return;
    }
    let mut news = Vec::new();
    for finger in touches.iter_just_pressed() {
        news.push(News::Down(finger.id(), finger.start_position() / scale));
    }
    for finger in touches.iter().filter(|finger| finger.delta() != Vec2::ZERO) {
        news.push(News::Move(finger.id(), finger.position() / scale));
    }
    for finger in touches.iter_just_released().chain(touches.iter_just_canceled()) {
        news.push(News::Move(finger.id(), finger.position() / scale));
        news.push(News::Up(finger.id()));
    }
    if cfg!(not(target_os = "android")) {
        // The mouse is a finger, and nothing else.
        const MOUSE: u64 = u64::MAX;
        if let Some(at) = window.cursor_position() {
            let [down, up] = [mouse.just_pressed(MouseButton::Left), mouse.just_released(MouseButton::Left)];
            news.push(if down { News::Down(MOUSE, at / scale) } else { News::Move(MOUSE, at / scale) });
            if up {
                news.push(News::Up(MOUSE));
            }
        }
        mouse.reset(MouseButton::Left);
        motion.delta = Vec2::ZERO;
    }

    let (scene, sits) = pad.was.unwrap_or((Scene::Title, false));
    // Until the window has the player's attention no button counts.
    let waits = !window.focused && std::mem::take(&mut touch.pauses);
    let moves = touch.feel(&news, window.width() / scale, scene, sits);
    touch.pauses |= waits;
    // The button of the phone itself leaves whatever is open, or opens the menu.
    // It has no `KeyCode`.
    if keys.just_pressed(Typed::BrowserBack) {
        let button = match scene {
            Scene::Game | Scene::Film | Scene::Map | Scene::KeyWanted | Scene::Title => PadButton::Start,
            _ => PadButton::East,
        };
        touch.now.held |= button.bit();
    }
    motion.delta += moves.drag;
    if let Some(at) = moves.pointer {
        touch.pointer = Some(at * scale);
    }
    match (touch.presses, moves.press) {
        (false, true) => mouse.press(MouseButton::Left),
        (true, false) => mouse.release(MouseButton::Left),
        _ => {}
    }
    touch.presses = moves.press;
}

/// One of the pictures on the screen.
#[derive(Component, Clone, Copy)]
pub(crate) enum TouchPart {
    Button(usize),
    Name(usize),
    Word(usize),
    Ring,
    Knob,
}

pub fn setup_touch(mut commands: Commands, touch: Res<Touch>) {
    if !touch.on {
        return;
    }
    let circle = || Node {
        position_type: PositionType::Absolute,
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::MAX,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let line = BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.45));
    let dark = BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.28));
    for part in [TouchPart::Ring, TouchPart::Knob] {
        commands.spawn((part, Visibility::Hidden, ZIndex(21), circle(), line, dark));
    }
    for number in 0..MOST {
        let text = |part, size, shade: f32| {
            (
                part,
                Text::default(),
                TextFont { font_size: FontSize::Px(size), ..default() },
                TextLayout::new(Justify::Center, LineBreak::NoWrap),
                TextColor(Color::srgba(1.0, 1.0, 1.0, shade)),
            )
        };
        commands.spawn((TouchPart::Button(number), Visibility::Hidden, ZIndex(21), circle(), line, dark)).with_children(
            |button| {
                button.spawn(text(TouchPart::Name(number), 8.0, 0.75));
                button.spawn(text(TouchPart::Word(number), 9.0, 0.95));
            },
        );
    }
}

/// Short, as the circles are small.
fn short(button: PadButton) -> &'static str {
    match button {
        B::Up | B::Down | B::Left | B::Right | B::LeftStick | B::RightStick => "",
        button => button.label(super::Brand::Xbox),
    }
}

#[allow(clippy::type_complexity)]
pub fn show_touch(
    touch: Res<Touch>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut parts: Query<(&TouchPart, Option<&mut Node>, Option<&mut Visibility>, Option<&mut BackgroundColor>, Option<&mut Text>)>,
) {
    let (Some((scene, sits)), Ok(window)) = (touch.scene, windows.single()) else { return };
    if !touch.on {
        return;
    }
    // From the pixels of the fingers to those of the pictures.
    let own = window.height() / SCREEN_HEIGHT;
    let fit = own / scale.0;
    let width = window.width() / own;
    let keys = touch.keys(scene, sits);
    let has_stick = has_stick(scene) && !touch.away;
    let stick = touch.fingers.values().find(|finger| finger.does == Does::Walk);
    for (part, node, visibility, background, text) in &mut parts {
        let place = match *part {
            TouchPart::Button(number) => keys.get(number).map(|key| {
                let held = touch.now.held & key.button.bit() != 0;
                (key.at(width), key.size, if held { 0.62 } else { 0.28 })
            }),
            TouchPart::Ring => has_stick.then(|| (stick.map_or(STICK_AT, |finger| finger.from), REACH + 14.0, 0.18)),
            TouchPart::Knob => has_stick.then(|| {
                let at = stick.map_or(STICK_AT, |finger| {
                    finger.from + (finger.at - finger.from).clamp_length_max(REACH)
                });
                (at, 24.0, 0.45)
            }),
            TouchPart::Name(number) | TouchPart::Word(number) => {
                let name = matches!(part, TouchPart::Name(_));
                let says = keys.get(number).map_or("", |key| if name { short(key.button) } else { key.word });
                if let Some(mut text) = text.filter(|text| text.as_str() != says) {
                    **text = says.to_string();
                }
                continue;
            }
        };
        if let Some(mut visibility) = visibility {
            visibility.set_if_neq(if place.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        }
        let (Some((at, size, dark)), Some(mut node)) = (place, node) else { continue };
        let side = Val::Px(size * 2.0 * fit);
        let (left, top) = (Val::Px((at.x - size) * fit), Val::Px((at.y - size) * fit));
        if (node.left, node.top, node.width) != (left, top, side) {
            (node.left, node.top, node.width, node.height) = (left, top, side, side);
        }
        if let Some(mut background) = background {
            background.set_if_neq(BackgroundColor(Color::srgba(0.0, 0.0, 0.0, dark)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone held on its side, twice as wide as high.
    const WIDTH: f32 = 960.0;
    const SCENES: [(Scene, bool); 11] = [
        (Scene::Game, false),
        (Scene::Game, true),
        (Scene::Film, false),
        (Scene::Dialog, false),
        (Scene::Typing, false),
        (Scene::Cinema, false),
        (Scene::Arcade, false),
        (Scene::Map, false),
        (Scene::Phone, false),
        (Scene::Title, false),
        (Scene::Menu { in_game: true }, false),
    ];

    fn at(button: PadButton, sits: bool) -> Vec2 {
        keys(Scene::Game, sits).iter().find(|key| key.button == button).unwrap().at(WIDTH)
    }

    #[test]
    fn buttons_are_on_the_screen_and_apart() {
        // From a tablet to the longest phones.
        for width in [768.0, 854.0, WIDTH, 1120.0] {
            for (scene, sits) in SCENES {
                let keys = keys(scene, sits);
                assert!(keys.len() <= MOST);
                for (number, key) in keys.iter().enumerate() {
                    let here = key.at(width);
                    let room = Rect::from_corners(Vec2::ZERO, Vec2::new(width, SCREEN_HEIGHT)).inflate(-key.size);
                    assert!(room.contains(here), "{scene:?} {}", key.word);
                    for other in &keys[number + 1..] {
                        let gap = here.distance(other.at(width)) - key.size - other.size;
                        assert!(gap >= 0.0, "{scene:?} {width}: {} {} {gap}", key.word, other.word);
                        assert_ne!(key.button, other.button);
                    }
                    if has_stick(scene) {
                        assert!(here.distance(STICK_AT) > key.size + REACH, "{}", key.word);
                    }
                }
            }
        }
    }

    #[test]
    fn everything_a_player_does_has_a_button() {
        use crate::controls::Action as A;
        let foot = [A::Jump, A::Fire, A::Aim, A::PutAway, A::Enter, A::Pay, A::Phone, A::Job, A::Map];
        let wheel = [
            A::Accelerate, A::Reverse, A::Handbrake, A::Wheelie, A::Climb, A::Descend, A::Fire, A::Horn, A::NextSong,
            A::LastSong, A::RadioSwitch, A::Enter, A::Pay, A::Phone, A::Job, A::Map,
        ];
        for (sits, actions) in [(false, &foot[..]), (true, &wheel[..])] {
            for action in actions {
                let there = super::super::buttons(*action, sits)
                    .iter()
                    .any(|button| keys(Scene::Game, sits).iter().any(|key| key.button == *button));
                assert!(there, "{action:?}");
            }
        }
    }

    #[test]
    fn two_thumbs_walk_and_look() {
        let mut touch = Touch::default();
        let feel = |touch: &mut Touch, news: &[News]| touch.feel(news, WIDTH, Scene::Game, false);
        feel(&mut touch, &[News::Down(1, Vec2::new(120.0, 350.0)), News::Down(2, Vec2::new(600.0, 200.0))]);
        let moves = feel(
            &mut touch,
            &[News::Move(1, Vec2::new(120.0, 320.0)), News::Move(2, Vec2::new(610.0, 200.0))],
        );
        assert_eq!(moves.drag, Vec2::new(10.0 * TURNS, 0.0));
        assert!(touch.now.left.y > 0.5 && touch.now.left.x == 0.0 && touch.now.held == 0);
        // Pushed further, the player runs.
        feel(&mut touch, &[News::Move(1, Vec2::new(120.0, 260.0))]);
        assert_eq!((touch.now.left, touch.now.held), (Vec2::Y, PadButton::LeftStick.bit()));
        feel(&mut touch, &[News::Up(1), News::Up(2)]);
        feel(&mut touch, &[]);
        assert_eq!((touch.now.left, touch.now.held), (Vec2::ZERO, 0));
    }

    #[test]
    fn a_quick_tap_is_not_lost_and_aiming_stays() {
        let mut touch = Touch::default();
        let feel = |touch: &mut Touch, news: &[News]| touch.feel(news, WIDTH, Scene::Game, false);
        feel(&mut touch, &[News::Down(1, at(PadButton::North, false)), News::Up(1)]);
        assert_eq!(touch.now.held, PadButton::North.bit());
        feel(&mut touch, &[]);
        assert_eq!(touch.now.held, 0);
        let aim = [News::Down(2, at(PadButton::LeftTrigger, false)), News::Up(2)];
        feel(&mut touch, &aim);
        feel(&mut touch, &[]);
        assert_eq!(touch.now.held, PadButton::LeftTrigger.bit());
        // The finger that shoots also aims.
        let fire = at(PadButton::RightTrigger, false);
        feel(&mut touch, &[News::Down(3, fire)]);
        let moves = feel(&mut touch, &[News::Move(3, fire + Vec2::X * 5.0)]);
        assert!(moves.drag.x > 0.0 && touch.now.held & PadButton::RightTrigger.bit() != 0);
        feel(&mut touch, &aim);
        assert_eq!(touch.now.held & PadButton::LeftTrigger.bit(), 0);
        // At the wheel the same button is a brake, only while it is held.
        let brake = at(PadButton::LeftTrigger, true);
        touch.feel(&[], WIDTH, Scene::Game, true);
        touch.feel(&[News::Down(4, brake)], WIDTH, Scene::Game, true);
        assert_eq!(touch.now.held, PadButton::LeftTrigger.bit());
        touch.feel(&[News::Up(4)], WIDTH, Scene::Game, true);
        touch.feel(&[], WIDTH, Scene::Game, true);
        assert_eq!(touch.now.held, 0);
    }

    #[test]
    fn a_controller_puts_the_buttons_away() {
        let mut touch = Touch::default();
        let fire = at(PadButton::RightTrigger, false);
        touch.put_away();
        assert!(touch.keys(Scene::Game, false).is_empty());
        touch.feel(&[News::Down(1, fire)], WIDTH, Scene::Game, false);
        assert_eq!((touch.away(), touch.now.held), (false, 0), "it could not be seen");
        touch.feel(&[News::Up(1), News::Down(2, fire)], WIDTH, Scene::Game, false);
        assert_eq!(touch.now.held, PadButton::RightTrigger.bit());
        // In a menu there is something to see.
        let menu = Scene::Menu { in_game: true };
        touch.put_away();
        assert!(touch.feel(&[News::Down(3, fire)], WIDTH, menu, false).press && !touch.away());
    }

    #[test]
    fn menus_are_pointed_at() {
        let mut touch = Touch::default();
        let menu = Scene::Menu { in_game: false };
        let spot = Vec2::new(480.0, 240.0);
        let down = touch.feel(&[News::Down(1, spot)], WIDTH, menu, false);
        assert_eq!(down, Moves { press: true, pointer: Some(spot), drag: Vec2::ZERO });
        assert!(!touch.feel(&[News::Up(1)], WIDTH, menu, false).press);
        // In a message the finger may turn the player in front of the mirror;
        // only a tap goes on.
        touch.feel(&[News::Down(2, spot)], WIDTH, Scene::Dialog, false);
        assert!(touch.feel(&[News::Up(2)], WIDTH, Scene::Dialog, false).press);
        touch.feel(&[News::Down(3, spot)], WIDTH, Scene::Dialog, false);
        let moves = touch.feel(&[News::Move(3, spot * 1.2), News::Up(3)], WIDTH, Scene::Dialog, false);
        assert!(!moves.press && moves.drag != Vec2::ZERO);
    }
}
