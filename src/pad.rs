//! Game controllers: Xbox, DualSense and everything that works like them, and
//! Joy-Cons, whose two halves count as one controller.
//!
//! All controllers together are one `Pad`. While the game is played it does
//! `Action`s like the keyboard does; in menus and message boxes its buttons
//! become the keys that work there.

#[cfg(any(target_os = "android", test))]
pub mod bluetooth;
pub mod touch;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
#[cfg(not(target_os = "android"))]
use gilrs::ev::filter::{axis_dpad_to_button, Filter};
#[cfg(not(target_os = "android"))]
use gilrs::{EventType, MappingSource};
use gilrs::{GamepadId, Gilrs, GilrsBuilder};
use std::collections::HashMap;

use crate::arcade::Arcade;
use crate::cinema::Cinema;
use crate::controls::Action;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::intro::Intro;
use crate::menu::MainMenu;
use crate::progress::bare_run;
use crate::settings::Settings;
use crate::vehicles::DrivingState;

/// Sticks rest a little beside their middle, above all those of old Joy-Cons.
const DEAD: f32 = 0.18;
/// From here on a stick counts as pushed, for menus.
const PUSHED: f32 = 0.6;
const TRIGGER_DOWN: f32 = 0.5;
const TRIGGER_UP: f32 = 0.35;
/// Seconds until a held direction repeats, and between repeats.
const FIRST_REPEAT: f32 = 0.4;
const REPEAT: f32 = 0.11;

/// Whether the library passes on the button numbers of the Linux kernel.
#[cfg(not(target_os = "android"))]
const KERNEL_CODES: bool = cfg!(target_os = "linux");
const SONY: u16 = 0x054c;
const NINTENDO: u16 = 0x057e;
#[cfg(not(target_os = "android"))]
const LEFT_JOYCON: u16 = 0x2006;
#[cfg(not(target_os = "android"))]
const RIGHT_JOYCON: u16 = 0x2007;

/// Whose names the buttons have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Brand {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
    /// The two halves that come with a headset, see `vr/`.
    #[cfg(feature = "vr")]
    Quest,
}

impl Brand {
    fn of(vendor: Option<u16>) -> Self {
        match vendor {
            Some(SONY) => Self::PlayStation,
            Some(NINTENDO) => Self::Nintendo,
            _ => Self::Xbox,
        }
    }

    /// The button that says yes. Nintendo has it on the right.
    pub fn yes(self) -> PadButton {
        if self == Self::Nintendo { PadButton::East } else { PadButton::South }
    }

    pub fn no(self) -> PadButton {
        if self == Self::Nintendo { PadButton::South } else { PadButton::East }
    }
}

/// Buttons by where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    Select,
    Start,
    LeftStick,
    RightStick,
    Up,
    Down,
    Left,
    Right,
}

impl PadButton {
    /// What is written on it.
    pub fn label(self, brand: Brand) -> &'static str {
        let [xbox, playstation, nintendo] = match self {
            Self::South => ["A", "CROSS", "B"],
            Self::East => ["B", "CIRCLE", "A"],
            Self::West => ["X", "SQUARE", "Y"],
            Self::North => ["Y", "TRIANGLE", "X"],
            Self::LeftShoulder => ["LB", "L1", "L"],
            Self::RightShoulder => ["RB", "R1", "R"],
            Self::LeftTrigger => ["LT", "L2", "ZL"],
            Self::RightTrigger => ["RT", "R2", "ZR"],
            Self::Select => ["VIEW", "CREATE", "MINUS"],
            Self::Start => ["MENU", "OPTIONS", "PLUS"],
            Self::LeftStick => ["LEFT STICK", "L3", "LEFT STICK"],
            Self::RightStick => ["RIGHT STICK", "R3", "RIGHT STICK"],
            Self::Up => ["D-PAD UP"; 3],
            Self::Down => ["D-PAD DOWN"; 3],
            Self::Left => ["D-PAD LEFT"; 3],
            Self::Right => ["D-PAD RIGHT"; 3],
        };
        match brand {
            #[cfg(feature = "vr")]
            Brand::Quest => match self {
                Self::LeftShoulder => "LEFT GRIP",
                Self::RightShoulder => "RIGHT GRIP",
                Self::LeftTrigger => "LEFT TRIGGER",
                Self::RightTrigger => "RIGHT TRIGGER",
                Self::Select => "HOLD MENU",
                Self::Up => "R STICK UP",
                Self::Down => "R STICK DOWN",
                Self::Left => "R STICK LEFT",
                Self::Right => "R STICK RIGHT",
                _ => xbox,
            },
            Brand::Xbox => xbox,
            Brand::PlayStation => playstation,
            Brand::Nintendo => nintendo,
        }
    }

    pub fn bit(self) -> u16 {
        1 << self as u16
    }

    #[cfg(not(target_os = "android"))]
    fn named(button: gilrs::Button) -> Option<Self> {
        use gilrs::Button as B;
        Some(match button {
            B::South => Self::South,
            B::East => Self::East,
            B::West => Self::West,
            B::North => Self::North,
            B::LeftTrigger => Self::LeftShoulder,
            B::RightTrigger => Self::RightShoulder,
            B::LeftTrigger2 => Self::LeftTrigger,
            B::RightTrigger2 => Self::RightTrigger,
            B::Select => Self::Select,
            B::Start => Self::Start,
            B::LeftThumb => Self::LeftStick,
            B::RightThumb => Self::RightStick,
            B::DPadUp => Self::Up,
            B::DPadDown => Self::Down,
            B::DPadLeft => Self::Left,
            B::DPadRight => Self::Right,
            _ => return None,
        })
    }

    /// By the numbers of `linux/input-event-codes.h`, as `hid-nintendo` uses
    /// them. The library would hold half a Joy-Con sideways.
    #[cfg(not(target_os = "android"))]
    fn of_joycon(product: u16, code: u16) -> Option<Self> {
        Some(match code {
            0x130 => Self::South,
            0x131 => Self::East,
            0x133 => Self::North,
            0x134 => Self::West,
            // The two small buttons on the rail go by the names of the
            // shoulder buttons that this half does not have.
            0x136 if product == LEFT_JOYCON => Self::LeftShoulder,
            0x138 if product == LEFT_JOYCON => Self::LeftTrigger,
            0x137 if product == RIGHT_JOYCON => Self::RightShoulder,
            0x139 if product == RIGHT_JOYCON => Self::RightTrigger,
            0x13a => Self::Select,
            0x13b => Self::Start,
            0x13d => Self::LeftStick,
            0x13e => Self::RightStick,
            0x220 => Self::Up,
            0x221 => Self::Down,
            0x222 => Self::Left,
            0x223 => Self::Right,
            _ => return None,
        })
    }
}

/// Jumping while aiming is a dodge roll.
const ROLL: u16 = 1 << PadButton::LeftTrigger as u16 | 1 << PadButton::West as u16;

/// The buttons that do something, on foot or at the wheel.
pub fn buttons(action: Action, driving: bool) -> &'static [PadButton] {
    use Action as A;
    use PadButton as B;
    match (action, driving) {
        (A::Run, false) => &[B::South],
        (A::Jump, false) => &[B::West],
        (A::Fire, false) => &[B::RightTrigger],
        (A::Aim, false) => &[B::LeftTrigger],
        (A::PutAway, false) => &[B::Down],
        (A::Accelerate, true) => &[B::RightTrigger],
        (A::Reverse | A::BikeReverse, true) => &[B::LeftTrigger],
        (A::Handbrake, true) => &[B::South],
        (A::Wheelie, true) => &[B::LeftShoulder],
        (A::Climb, true) => &[B::South],
        (A::Descend, true) => &[B::LeftShoulder],
        (A::Fire, true) => &[B::RightShoulder],
        (A::Horn, true) => &[B::LeftStick],
        (A::NextSong, true) => &[B::West],
        (A::LastSong, true) => &[B::Left],
        (A::RadioSwitch, true) => &[B::Down],
        (A::Enter, _) => &[B::North],
        (A::Pay, _) => &[B::East],
        (A::Phone, _) => &[B::Up],
        (A::Job, _) => &[B::Right],
        (A::Map, _) => &[B::Select],
        _ => &[],
    }
}

/// What is written on the button for an action.
pub fn name(action: Action, driving: bool, brand: Brand) -> &'static str {
    #[cfg(feature = "vr")]
    if let (Brand::Quest, false) = (brand, driving) {
        if let Some(name) = crate::vr::control::name(action) {
            return name;
        }
    }
    buttons(action, driving).first().map_or("?", |button| button.label(brand))
}

/// What the settings page tells about the buttons.
pub fn layout(brand: Brand) -> [Vec<(&'static str, String)>; 2] {
    let name = |action, driving: bool| {
        let buttons: Vec<_> =
            buttons(action, driving).iter().map(|button| button.label(brand)).collect();
        buttons.join(" / ")
    };
    let foot = |action| name(action, false);
    let wheel = |action| name(action, true);
    let both = [PadButton::LeftShoulder, PadButton::RightShoulder].map(|button| button.label(brand));
    let on_foot = || {
        vec![
            ("Walk", "LEFT STICK".into()),
            ("Look around", "RIGHT STICK".into()),
            ("Run", format!("{} / CLICK STICK", foot(Action::Run))),
            ("Jump", foot(Action::Jump)),
            ("Crouch / get up", "CLICK RIGHT STICK".into()),
            ("Dodge roll", format!("{} + {}", foot(Action::Aim), foot(Action::Jump))),
            ("Shoot / punch", foot(Action::Fire)),
            ("Aim", foot(Action::Aim)),
            ("Change weapon", both.join(" / ")),
            ("Put it away", foot(Action::PutAway)),
            ("Buy / pay", foot(Action::Pay)),
            ("Horizon phone", foot(Action::Phone)),
        ]
    };
    #[cfg(feature = "vr")]
    let on_foot = || if brand == Brand::Quest { crate::vr::control::layout() } else { on_foot() };
    [
        on_foot(),
        vec![
            ("Steer", "LEFT STICK".into()),
            ("Accelerate", wheel(Action::Accelerate)),
            ("Brake / reverse", wheel(Action::Reverse)),
            ("Handbrake / climb", wheel(Action::Handbrake)),
            ("Wheelie / descend", wheel(Action::Wheelie)),
            ("Tank, fire engine", wheel(Action::Fire)),
            ("Horn", format!("CLICK {}", "LEFT STICK")),
            (
                "Next / last song",
                format!("{} / {}", wheel(Action::NextSong), wheel(Action::LastSong)),
            ),
            ("Radio on / off", wheel(Action::RadioSwitch)),
            ("Get in / get out", wheel(Action::Enter)),
            ("Side job / Map", format!("{} / {}", wheel(Action::Job), wheel(Action::Map))),
            ("Pause", PadButton::Start.label(brand).into()),
        ],
    ]
}

/// What one controller is doing.
#[derive(Clone, Copy, Debug, Default)]
pub struct One {
    pub held: u16,
    pub left: Vec2,
    pub right: Vec2,
}

/// What the controllers of a headset do, see `vr/control.rs`.
#[cfg(feature = "vr")]
#[derive(Clone, Debug, Default)]
pub struct Given {
    pub one: One,
    /// On foot the hands do these things themselves, whatever is on the
    /// buttons of other controllers.
    pub does: Option<Vec<Action>>,
    pub next_weapon: i32,
}

impl One {
    fn press(&mut self, button: Option<PadButton>, value: f32) {
        let Some(button) = button else { return };
        // Triggers move, and must not flicker halfway.
        let limit = if self.held & button.bit() != 0 { TRIGGER_UP } else { TRIGGER_DOWN };
        if value > limit {
            self.held |= button.bit();
        } else {
            self.held &= !button.bit();
        }
    }
}

impl One {
    /// Axes that have no fixed meaning: by cable Xbox controllers have their
    /// triggers on Z and RZ, by Bluetooth the right stick is there and the
    /// triggers are called gas and brake.
    #[cfg(not(target_os = "android"))]
    fn move_unlisted(&mut self, code: u16, value: f32, has_rx: bool) {
        let pulled = (value + 1.0) / 2.0;
        match code {
            2 if has_rx => self.press(Some(PadButton::LeftTrigger), pulled),
            5 if has_rx => self.press(Some(PadButton::RightTrigger), pulled),
            2 => self.right.x = value,
            5 => self.right.y = -value,
            9 => self.press(Some(PadButton::RightTrigger), pulled),
            10 => self.press(Some(PadButton::LeftTrigger), pulled),
            _ => {}
        }
    }
}

/// The controllers themselves. On a phone they are in `bluetooth`.
#[cfg_attr(target_os = "android", allow(dead_code))]
#[derive(Resource, Default)]
pub struct Pads {
    library: Option<SyncCell<Gilrs>>,
    each: HashMap<GamepadId, One>,
}

/// All controllers together.
#[derive(Resource, Default)]
pub struct Pad {
    held: u16,
    /// Held in the last frame.
    before: u16,
    /// Pressed for something that is over, such as a menu; they do nothing
    /// until they are let go.
    spent: u16,
    /// To the right and up, up to a length of 1.
    pub left: Vec2,
    pub right: Vec2,
    /// Clicking the stick makes the player run until it is let go.
    running: bool,
    /// Clicking the other one makes the player crouch until it is clicked again.
    crouching: bool,
    /// Weapons to go on, or back.
    pub next_weapon: i32,
    /// Names of what is connected, and whose buttons it has.
    pub names: Vec<String>,
    pub brand: Brand,
    was: Option<(Scene, bool)>,
    way: IVec2,
    /// Seconds until the held direction counts again.
    wait: f32,
    /// Keys that were pressed for a button, to be let go in the next frame.
    keys: Vec<KeyCode>,
    /// What the buttons do in a box that is typed in, which keys pressed
    /// here cannot do: those are not typed.
    pub typing: Typing,
    #[cfg(feature = "vr")]
    pub given: Option<Given>,
}

/// The buttons in a box that is typed in, pressed in this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typing {
    pub paste: bool,
    pub done: bool,
    pub leave: bool,
}

impl Pad {
    pub fn doing(&self, action: Action, driving: bool) -> bool {
        #[cfg(feature = "vr")]
        if let Some(does) = self.given.as_ref().and_then(|given| given.does.as_ref()) {
            return self.spent == 0 && does.contains(&action);
        }
        let active = self.held & !self.spent;
        let rolls = !driving && active & ROLL == ROLL;
        match action {
            Action::Dodge => return rolls,
            Action::Jump if rolls => return false,
            Action::Crouch => return self.crouching && !driving,
            _ => {}
        }
        action == Action::Run && self.running && !driving
            || buttons(action, driving).iter().any(|button| active & button.bit() != 0)
    }

    fn hit(&self, button: PadButton) -> bool {
        self.held & !self.before & button.bit() != 0
    }

    /// Where the left stick or the cross points: right and up, each up to 1.
    pub fn steer(&self) -> Vec2 {
        let held = |button: PadButton| (self.held & button.bit() != 0) as i32 as f32;
        let cross = Vec2::new(
            held(PadButton::Right) - held(PadButton::Left),
            held(PadButton::Up) - held(PadButton::Down),
        );
        if cross != Vec2::ZERO { cross } else { self.left }
    }
}

/// Who listens to the buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scene {
    Game,
    /// The player can only look on, or skip it.
    Film,
    Dialog,
    /// A box that is typed in, such as the cinema's link.
    Typing,
    /// A film plays in the cinema.
    Cinema,
    /// Sheepway 3D, the arcade machine of the cinema: the stick steers.
    Arcade,
    Map,
    /// The phone: the cross chooses, the sticks still walk and look.
    Phone,
    /// Any button goes on.
    Title,
    Menu { in_game: bool },
    /// The menu waits for a key of the keyboard.
    KeyWanted,
}

fn dead_zone(stick: Vec2) -> Vec2 {
    let length = stick.length();
    if length <= DEAD {
        return Vec2::ZERO;
    }
    stick / length * ((length - DEAD) / (1.0 - DEAD)).min(1.0)
}

/// The keys that do in a menu what these buttons are for.
fn keys_for(pad: &Pad, scene: Scene, way: IVec2) -> Vec<KeyCode> {
    let (yes, no) = (pad.hit(pad.brand.yes()), pad.hit(pad.brand.no()));
    let start = pad.hit(PadButton::Start);
    let mut keys = Vec::new();
    let mut add = |wanted: bool, key| {
        if wanted {
            keys.push(key);
        }
    };
    match scene {
        Scene::Game => add(start, KeyCode::Escape),
        Scene::Film => {
            add(yes, KeyCode::Enter);
            add(start, KeyCode::Escape);
        }
        Scene::Cinema => {
            // As ENTER and F do.
            add(yes, KeyCode::Enter);
            add(no, KeyCode::KeyF);
            add(start, KeyCode::Escape);
        }
        // `typing_buttons` instead.
        Scene::Typing => {}
        Scene::Arcade => {
            // Any other button is the original's "any key".
            let others = !(pad.brand.no().bit() | PadButton::Start.bit());
            add(pad.held & !pad.before & others != 0, KeyCode::Enter);
            add(no, KeyCode::KeyF);
            add(start, KeyCode::Escape);
        }
        Scene::Title => add(pad.held & !pad.before != 0, KeyCode::Enter),
        Scene::KeyWanted => add(no || start, KeyCode::Escape),
        Scene::Map => add(no || start, KeyCode::Escape),
        Scene::Phone => {
            add(way.y > 0, KeyCode::ArrowUp);
            add(way.y < 0, KeyCode::ArrowDown);
            add(way.x < 0, KeyCode::ArrowLeft);
            add(way.x > 0, KeyCode::ArrowRight);
            add(yes, KeyCode::Enter);
            add(no || start, KeyCode::Escape);
        }
        Scene::Dialog | Scene::Menu { .. } => {
            add(way.y > 0, KeyCode::ArrowUp);
            add(way.y < 0, KeyCode::ArrowDown);
            add(way.x < 0, KeyCode::ArrowLeft);
            add(way.x > 0, KeyCode::ArrowRight);
            add(yes, KeyCode::Enter);
            let back = if scene == Scene::Dialog { KeyCode::KeyN } else { KeyCode::Escape };
            add(no, back);
            add(start && scene != Scene::Menu { in_game: false }, KeyCode::Escape);
            if scene != Scene::Dialog {
                add(pad.hit(PadButton::LeftShoulder), KeyCode::PageUp);
                add(pad.hit(PadButton::RightShoulder), KeyCode::PageDown);
            }
        }
    }
    keys
}

/// What the buttons do in a box that is typed in.
fn typing_buttons(pad: &Pad, scene: Scene) -> Typing {
    if scene != Scene::Typing {
        return Typing::default();
    }
    Typing {
        paste: pad.hit(PadButton::West),
        done: pad.hit(pad.brand.yes()),
        leave: pad.hit(pad.brand.no()) || pad.hit(PadButton::Start),
    }
}

pub fn find_pads(mut pads: ResMut<Pads>) {
    if bare_run() || cfg!(target_os = "android") {
        return;
    }
    let library = GilrsBuilder::new().with_default_filters(false).build();
    match library {
        Ok(library) => pads.library = Some(SyncCell::new(library)),
        Err(error) => warn!("no controllers: {error}"),
    }
}

/// Takes in what the controllers report.
#[cfg(target_os = "android")]
fn listen(_: &mut Pads, pad: &mut Pad) -> One {
    add_up(pad, bluetooth::each())
}

/// Takes in what the controllers report.
#[cfg(not(target_os = "android"))]
fn listen(pads: &mut Pads, pad: &mut Pad) -> One {
    let Pads { library, each } = pads;
    let Some(library) = library.as_mut().map(SyncCell::get) else {
        return One::default();
    };
    while let Some(event) = library.next_event().filter_ev(&axis_dpad_to_button, library) {
        // The library has to know what the filter made of it.
        library.update(&event);
        let gamepad = library.gamepad(event.id);
        let (vendor, product) = (gamepad.vendor_id(), gamepad.product_id().unwrap_or(0));
        let half = KERNEL_CODES
            && vendor == Some(NINTENDO) && [LEFT_JOYCON, RIGHT_JOYCON].contains(&product);
        // The library's list lacks some firmware. Those have the kernel's names.
        let unlisted = KERNEL_CODES && gamepad.mapping_source() == MappingSource::Driver;
        // Drivers for Microsoft's controllers and their copies swap X and Y.
        let crossed = unlisted && ![Some(SONY), Some(NINTENDO)].contains(&vendor);
        let has_rx = gamepad.axis_code(gilrs::Axis::RightStickX).is_some();
        let one = each.entry(event.id).or_default();
        match event.event {
            EventType::ButtonChanged(_, value, code) if half => {
                one.press(PadButton::of_joycon(product, code.into_u32() as u16), value);
            }
            EventType::ButtonChanged(button, value, _) => {
                let button = match PadButton::named(button) {
                    Some(PadButton::North) if crossed => Some(PadButton::West),
                    Some(PadButton::West) if crossed => Some(PadButton::North),
                    button => button,
                };
                one.press(button, value);
            }
            EventType::AxisChanged(axis, value, code) if half => {
                // The library turns round what it takes for up and down.
                let turned = matches!(axis, gilrs::Axis::LeftStickY | gilrs::Axis::RightStickY);
                let value = if turned { -value } else { value };
                match code.into_u32() as u16 {
                    0 => one.left.x = value,
                    1 => one.left.y = -value,
                    3 => one.right.x = value,
                    4 => one.right.y = -value,
                    _ => {}
                }
            }
            EventType::AxisChanged(axis, value, code) => match axis {
                gilrs::Axis::LeftStickX => one.left.x = value,
                gilrs::Axis::LeftStickY => one.left.y = value,
                gilrs::Axis::RightStickX => one.right.x = value,
                gilrs::Axis::RightStickY => one.right.y = value,
                _ if unlisted => one.move_unlisted(code.into_u32() as u16, value, has_rx),
                _ => {}
            },
            EventType::Disconnected => *one = One::default(),
            _ => {}
        }
    }

    let there = library.gamepads().map(|(id, gamepad)| {
        let one = each.get(&id).copied().unwrap_or_default();
        (gamepad.os_name().to_string(), gamepad.vendor_id(), one)
    });
    add_up(pad, there)
}

/// All controllers, each with its name, its maker and what it does, as one.
fn add_up(pad: &mut Pad, each: impl IntoIterator<Item = (String, Option<u16>, One)>) -> One {
    pad.names.clear();
    let mut sum = One::default();
    for (name, vendor, one) in each {
        pad.names.push(name);
        if one.held != 0 || pad.names.len() == 1 {
            pad.brand = Brand::of(vendor);
        }
        sum.held |= one.held;
        for (all, new) in [(&mut sum.left, one.left), (&mut sum.right, one.right)] {
            let new = dead_zone(new);
            if new.length() > all.length() {
                *all = new;
            }
        }
    }
    sum
}

/// Runs before everything else that reads keys.
#[allow(clippy::too_many_arguments)]
pub fn read_pad(
    time: Res<Time<Real>>,
    mut pads: ResMut<Pads>,
    mut pad: ResMut<Pad>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    windows: Query<&Window, With<PrimaryWindow>>,
    menu: Res<MainMenu>,
    dialogs: Res<Dialogs>,
    crime: Res<Crime>,
    intro: Res<Intro>,
    driving: Res<DrivingState>,
    (cinema, arcade, mut touch): (Res<Cinema>, Res<Arcade>, ResMut<touch::Touch>),
    mut settings: ResMut<Settings>,
) {
    let pad = &mut *pad;
    for key in pad.keys.drain(..) {
        keys.release(key);
    }
    let mut now = listen(&mut pads, pad);
    if touch.on {
        // The screen is a controller as well, whatever else is connected. Its
        // buttons are in nobody's way while another one is used.
        if now.held != 0
            || now.left.length() > 0.5
            || now.right.length() > 0.5
        {
            touch.put_away();
        }
        if !touch.away() {
            pad.brand = Brand::Xbox;
        }
        let screen = touch.state();
        now.held |= screen.held;
        now.left = (now.left + screen.left).clamp_length_max(1.0);
        if pad.names.is_empty() {
            // It has been switched off, or its battery is empty.
            touch.come_back();
            pad.names.push("Touch screen".into());
        }
    }
    // Another window has the player's attention.
    if !windows.single().is_ok_and(|window| window.focused) {
        now = One::default();
    }
    #[cfg(feature = "vr")]
    if let Some(given) = &pad.given {
        now = given.one;
        pad.brand = Brand::Quest;
        pad.names = vec!["The headset's controllers".into()];
    }
    pad.before = std::mem::replace(&mut pad.held, now.held);
    (pad.left, pad.right) = (now.left, now.right);

    // Texts name the buttons of whatever was used last.
    let typing = keys.get_just_pressed().len() > 0
        || mouse.get_just_pressed().len() > 0
        || motion.delta.length() > 2.0;
    let using = pad.held & !pad.before != 0 || pad.left.length() > 0.5 || pad.right.length() > 0.5;
    let hand = match settings.pad {
        _ if using => Some(pad.brand),
        None if touch.on => Some(pad.brand),
        Some(_) if !touch.on && (pad.names.is_empty() || typing) => None,
        hand => hand,
    };
    if settings.pad != hand {
        settings.pad = hand;
    }

    let scene = if menu.is_open() {
        menu.waits_for_key()
            .then_some(Scene::KeyWanted)
            .or(menu.at_title().then_some(Scene::Title))
            .unwrap_or(Scene::Menu { in_game: menu.is_pause() })
    } else if dialogs.map {
        Scene::Map
    } else if dialogs.busy() && !dialogs.menu_open() {
        if dialogs.typing() { Scene::Typing } else { Scene::Dialog }
    } else if !crime.alive() || !intro.is_over() {
        Scene::Film
    } else if cinema.playing() {
        Scene::Cinema
    } else if arcade.open() {
        Scene::Arcade
    } else if dialogs.phone {
        Scene::Phone
    } else {
        Scene::Game
    };
    let sits = driving.active.is_some();
    let changed = pad.was != Some((scene, sits));
    pad.was = Some((scene, sits));
    pad.spent &= pad.held;
    if changed || !matches!(scene, Scene::Game | Scene::Map) {
        // What was pressed before belongs to what was there before.
        pad.spent |= if scene == Scene::Game { pad.before & pad.held } else { pad.held };
    }
    if scene == Scene::Phone && sits {
        // The trainer is open at the wheel, and the car drives on.
        pad.spent &= !(PadButton::LeftTrigger.bit() | PadButton::RightTrigger.bit());
    }
    if scene == Scene::Map {
        // This one closes the map as well.
        pad.spent |= pad.held & !PadButton::Select.bit();
    }

    let fresh = |button| pad.held & !pad.before & !pad.spent & PadButton::bit(button) != 0;
    pad.next_weapon = if scene == Scene::Game && !sits {
        fresh(PadButton::RightShoulder) as i32 - fresh(PadButton::LeftShoulder) as i32
    } else {
        0
    };
    #[cfg(feature = "vr")]
    if let Some(given) = pad.given.as_ref().filter(|_| scene == Scene::Game) {
        pad.next_weapon = given.next_weapon;
    }
    pad.running = (pad.running || fresh(PadButton::LeftStick))
        && !sits
        && scene == Scene::Game
        && pad.left.length() > 0.3;
    // Whoever runs has got up.
    let runs = pad.doing(Action::Run, sits);
    pad.crouching = (pad.crouching != fresh(PadButton::RightStick))
        && !sits
        && !runs
        && matches!(scene, Scene::Game | Scene::Phone);

    let cross = |plus: PadButton, minus: PadButton| {
        (pad.held & plus.bit() != 0) as i32 - (pad.held & minus.bit() != 0) as i32
    };
    let mut way = IVec2::new(
        cross(PadButton::Right, PadButton::Left),
        cross(PadButton::Up, PadButton::Down),
    );
    if way == IVec2::ZERO && pad.left.length() > PUSHED && scene != Scene::Phone {
        way = if pad.left.x.abs() > pad.left.y.abs() {
            IVec2::new(pad.left.x.signum() as i32, 0)
        } else {
            IVec2::new(0, pad.left.y.signum() as i32)
        };
    }
    let mut step = IVec2::ZERO;
    if way != pad.way {
        (step, pad.wait) = (way, FIRST_REPEAT);
    } else if way != IVec2::ZERO {
        pad.wait -= time.delta_secs().min(0.1);
        if pad.wait <= 0.0 {
            (step, pad.wait) = (way, REPEAT);
        }
    }
    pad.way = way;

    pad.keys = keys_for(pad, scene, step);
    pad.typing = typing_buttons(pad, scene);
    for key in &pad.keys {
        keys.press(*key);
    }
}

/// A text with buttons in it, which change with what the player holds.
#[derive(Component)]
pub struct Hint(pub &'static str);

pub fn fill_hints(settings: Res<Settings>, mut hints: Query<(&Hint, &mut Text)>) {
    for (hint, mut text) in &mut hints {
        let filled = settings.fill(hint.0);
        if **text != filled {
            **text = filled;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRANDS: [Brand; 3] = [Brand::Xbox, Brand::PlayStation, Brand::Nintendo];

    fn pressing(button: PadButton, brand: Brand) -> Pad {
        Pad { held: button.bit(), brand, ..default() }
    }

    #[test]
    fn no_button_does_two_things_at_once() {
        for driving in [false, true] {
            let all = Action::ALL.into_iter();
            let given: Vec<(Action, PadButton)> = all
                .flat_map(|action| buttons(action, driving).iter().map(move |button| (action, *button)))
                .collect();
            // Only what can never be wanted at once, as the helicopter's climb
            // and the handbrake of a car.
            for (number, (action, button)) in given.iter().enumerate() {
                let clash = given[number + 1..]
                    .iter()
                    .any(|(other, again)| again == button && !action.may_share(*other));
                assert!(!clash, "{button:?} {driving}");
            }
            let used: Vec<PadButton> = given.iter().map(|(_, button)| *button).collect();
            // These are taken outside of the list.
            assert!(!used.contains(&PadButton::Start));
            let cycles = used.contains(&PadButton::LeftShoulder);
            assert_eq!(cycles, driving);
        }
    }

    #[test]
    fn yes_is_where_each_brand_has_it() {
        for (brand, yes, no) in [
            (Brand::Xbox, "A", "B"),
            (Brand::PlayStation, "CROSS", "CIRCLE"),
            (Brand::Nintendo, "A", "B"),
        ] {
            assert_eq!(brand.yes().label(brand), yes);
            assert_eq!(brand.no().label(brand), no);
            let menu = Scene::Menu { in_game: true };
            let keys = |button| keys_for(&pressing(button, brand), menu, IVec2::ZERO);
            assert_eq!(keys(brand.yes()), [KeyCode::Enter]);
            assert_eq!(keys(brand.no()), [KeyCode::Escape]);
        }
    }

    #[test]
    fn the_title_does_not_ask_to_quit() {
        let pad = pressing(PadButton::Start, Brand::Xbox);
        assert!(keys_for(&pad, Scene::Menu { in_game: false }, IVec2::ZERO).is_empty());
        assert_eq!(keys_for(&pad, Scene::Title, IVec2::ZERO), [KeyCode::Enter]);
        assert_eq!(keys_for(&pad, Scene::Game, IVec2::ZERO), [KeyCode::Escape]);
        // A direction must not become somebody's key for jumping.
        assert!(keys_for(&pressing(PadButton::Up, Brand::Xbox), Scene::KeyWanted, IVec2::Y).is_empty());
    }

    #[test]
    fn a_film_is_paused_and_stopped_with_yes_and_no() {
        for brand in BRANDS {
            let keys = |button| keys_for(&pressing(button, brand), Scene::Cinema, IVec2::ZERO);
            assert_eq!(keys(brand.yes()), [KeyCode::Enter]);
            assert_eq!(keys(brand.no()), [KeyCode::KeyF]);
            assert_eq!(keys(PadButton::Start), [KeyCode::Escape]);
            assert!(keys(PadButton::West).is_empty());
        }
    }

    #[test]
    fn the_arcade_takes_any_button_and_quits_with_no() {
        for brand in BRANDS {
            let keys = |button| keys_for(&pressing(button, brand), Scene::Arcade, IVec2::ZERO);
            for button in [brand.yes(), PadButton::West, PadButton::North, PadButton::RightShoulder] {
                assert_eq!(keys(button), [KeyCode::Enter], "{button:?}");
            }
            assert_eq!(keys(brand.no()), [KeyCode::KeyF]);
            assert_eq!(keys(PadButton::Start), [KeyCode::Escape]);
            // Held from before, it is no new press.
            let held = Pad { held: brand.yes().bit(), before: brand.yes().bit(), brand, ..default() };
            assert!(keys_for(&held, Scene::Arcade, IVec2::ZERO).is_empty());
        }
    }

    #[test]
    fn the_cross_steers_before_the_stick() {
        let stick = Pad { left: Vec2::new(0.0, -0.7), ..default() };
        assert_eq!(stick.steer(), Vec2::new(0.0, -0.7));
        let both = Pad { held: PadButton::Up.bit() | PadButton::Left.bit(), ..stick };
        assert_eq!(both.steer(), Vec2::new(-1.0, 1.0));
    }

    #[test]
    fn a_link_is_pasted_played_or_left_with_buttons() {
        for brand in BRANDS {
            let typing = |button| typing_buttons(&pressing(button, brand), Scene::Typing);
            assert_eq!(typing(PadButton::West), Typing { paste: true, ..default() });
            assert_eq!(typing(brand.yes()), Typing { done: true, ..default() });
            assert_eq!(typing(brand.no()), Typing { leave: true, ..default() });
            assert_eq!(typing(PadButton::Start), Typing { leave: true, ..default() });
            // No keys, which would not be typed anyway.
            assert!(keys_for(&pressing(brand.yes(), brand), Scene::Typing, IVec2::Y).is_empty());
            // Elsewhere they do none of this.
            assert_eq!(typing_buttons(&pressing(PadButton::West, brand), Scene::Dialog), Typing::default());
        }
    }

    #[test]
    fn two_halves_make_one_controller() {
        let half = |product| -> Vec<PadButton> {
            (0x130..=0x223).filter_map(|code| PadButton::of_joycon(product, code)).collect()
        };
        let (left, right) = (half(LEFT_JOYCON), half(RIGHT_JOYCON));
        for button in [PadButton::Up, PadButton::LeftTrigger, PadButton::LeftShoulder, PadButton::Select] {
            assert!(left.contains(&button));
        }
        for button in [PadButton::East, PadButton::RightTrigger, PadButton::RightShoulder, PadButton::Start] {
            assert!(right.contains(&button));
        }
        assert!(!left.contains(&PadButton::RightTrigger) && !right.contains(&PadButton::LeftTrigger));
    }

    #[test]
    fn triggers_do_not_flicker_and_sticks_do_not_drift() {
        let mut one = One::default();
        let mut pull = |value| {
            one.press(Some(PadButton::RightTrigger), value);
            one.held != 0
        };
        assert!(!pull(0.45) && pull(0.55) && pull(0.45) && !pull(0.3));
        assert_eq!(dead_zone(Vec2::new(0.1, -0.1)), Vec2::ZERO);
        assert!((dead_zone(Vec2::X).length() - 1.0).abs() < 0.001);
        // The corner of a square stick is not faster.
        assert!(dead_zone(Vec2::ONE).length() <= 1.001);
    }

    #[test]
    fn the_page_names_every_button() {
        for brand in BRANDS {
            for (what, name) in layout(brand).into_iter().flatten() {
                assert!(!name.is_empty() && !name.starts_with(" /"), "{what}");
            }
        }
    }
}
