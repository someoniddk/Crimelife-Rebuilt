//! What the player can do, and which keys do it.
//!
//! The rest of the game asks for an `Action` and never for a key, so every key
//! can be chosen in the settings. Menus and message boxes keep keys of their own.

use bevy::prelude::*;

use crate::dialog::Dialogs;
use crate::pad::Pad;
use crate::settings::Settings;
use crate::vehicles::DrivingState;

/// The actions that are being done right now.
pub type Doing = ButtonInput<Action>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Run,
    Jump,
    Crouch,
    Dodge,
    Accelerate,
    Reverse,
    SteerLeft,
    SteerRight,
    Handbrake,
    Wheelie,
    Horn,
    /// The helicopter goes up, and down.
    Climb,
    Descend,
    NextSong,
    LastSong,
    RadioSwitch,
    Enter,
    Pay,
    Phone,
    Job,
    Map,
    Fire,
    Aim,
    PutAway,
    Pistol,
    Mk23,
    Shotgun,
    Uzi,
    Grenade,
    Grappler,
    Molotov,
    Ak47,
    Rpg,
    Sniper,
    Flamethrower,
    /// Not in the settings: the keys that reverse, without those that lift the
    /// front of a bike.
    BikeReverse,
}

/// A key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    Key(KeyCode),
    Mouse(MouseButton),
}

/// The keys of one action. The second one may be missing.
pub type Pair = [Option<Input>; 2];

impl Action {
    /// In the order of the settings page.
    pub const ALL: [Self; 39] = [
        Self::Forward,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Run,
        Self::Jump,
        Self::Crouch,
        Self::Dodge,
        Self::Accelerate,
        Self::Reverse,
        Self::SteerLeft,
        Self::SteerRight,
        Self::Handbrake,
        Self::Wheelie,
        Self::Horn,
        Self::Climb,
        Self::Descend,
        Self::NextSong,
        Self::LastSong,
        Self::RadioSwitch,
        Self::Enter,
        Self::Pay,
        Self::Phone,
        Self::Job,
        Self::Map,
        Self::Fire,
        Self::Aim,
        Self::PutAway,
        Self::Pistol,
        Self::Mk23,
        Self::Shotgun,
        Self::Uzi,
        Self::Grenade,
        Self::Grappler,
        Self::Molotov,
        Self::Ak47,
        Self::Rpg,
        Self::Sniper,
        Self::Flamethrower,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Forward => "Walk forward",
            Self::Back => "Walk back",
            Self::Left => "Walk left",
            Self::Right => "Walk right",
            Self::Run => "Run",
            Self::Jump => "Jump",
            Self::Crouch => "Crouch",
            Self::Dodge => "Dodge roll",
            Self::Accelerate => "Accelerate",
            Self::Reverse => "Brake / reverse",
            Self::SteerLeft => "Steer left",
            Self::SteerRight => "Steer right",
            Self::Handbrake => "Handbrake",
            Self::Wheelie => "Wheelie (bikes)",
            Self::Horn => "Horn",
            Self::Climb => "Helicopter: climb",
            Self::Descend => "Helicopter: descend",
            Self::NextSong => "Radio: next song",
            Self::LastSong => "Radio: previous song",
            Self::RadioSwitch => "Radio on / off",
            Self::Enter => "Get in / get out",
            Self::Pay => "Buy / pay",
            Self::Phone => "Horizon phone",
            Self::Job => "Start / stop a side job",
            Self::Map => "Map",
            Self::Fire => "Shoot / punch",
            Self::Aim => "Aim",
            Self::PutAway => "Put the weapon away",
            Self::Pistol => "Pistol",
            Self::Mk23 => "MK23",
            Self::Shotgun => "Shotgun",
            Self::Uzi => "Uzi",
            Self::Grenade => "Grenade",
            Self::Grappler => "Grappling gun",
            Self::Molotov => "Molotov",
            Self::Ak47 => "AK-47",
            Self::Rpg => "RPG",
            Self::Sniper => "Sniper rifle",
            Self::Flamethrower => "Flamethrower",
            Self::BikeReverse => "",
        }
    }

    pub fn first_keys(self) -> Pair {
        use Input::{Key, Mouse};
        use KeyCode::*;
        let one = |button| [Some(button), None];
        let two = |a, b| [Some(Key(a)), Some(Key(b))];
        match self {
            Self::Forward => one(Key(KeyW)),
            Self::Back => one(Key(KeyS)),
            Self::Left => one(Key(KeyA)),
            Self::Right => one(Key(KeyD)),
            Self::Run => two(ShiftLeft, ShiftRight),
            Self::Jump | Self::Handbrake => one(Key(Space)),
            Self::Crouch => one(Key(ControlLeft)),
            Self::Dodge => one(Key(KeyC)),
            Self::Accelerate => two(KeyW, ArrowUp),
            Self::Reverse => two(KeyS, ArrowDown),
            Self::SteerLeft => two(KeyA, ArrowLeft),
            Self::SteerRight => two(KeyD, ArrowRight),
            Self::Wheelie => one(Key(ArrowDown)),
            Self::Horn => one(Key(KeyH)),
            Self::Climb => one(Key(Space)),
            Self::Descend => one(Key(ControlLeft)),
            Self::NextSong => one(Key(KeyR)),
            Self::LastSong => one(Key(KeyT)),
            Self::RadioSwitch => one(Key(KeyG)),
            Self::Enter => one(Key(KeyE)),
            Self::Pay => one(Key(KeyF)),
            Self::Phone => one(Key(ArrowUp)),
            Self::Job => one(Key(KeyQ)),
            Self::Map => one(Key(KeyM)),
            Self::Fire => one(Mouse(MouseButton::Left)),
            Self::Aim => one(Mouse(MouseButton::Right)),
            Self::PutAway => two(Digit0, Numpad0),
            Self::Pistol => two(Digit1, Numpad1),
            Self::Mk23 => two(Digit2, Numpad2),
            Self::Shotgun => two(Digit3, Numpad3),
            Self::Uzi => two(Digit4, Numpad4),
            Self::Grenade => two(Digit5, Numpad5),
            Self::Grappler => two(Digit6, Numpad6),
            Self::Molotov => two(Digit7, Numpad7),
            Self::Ak47 => two(Digit8, Numpad8),
            Self::Rpg => two(Digit9, Numpad9),
            Self::Sniper => two(Minus, NumpadSubtract),
            Self::Flamethrower => two(Equal, NumpadAdd),
            Self::BikeReverse => [None, None],
        }
    }

    fn on_foot_only(self) -> bool {
        use Action::*;
        matches!(self, Forward | Back | Left | Right | Run | Jump | Crouch | Dodge)
    }

    fn at_the_wheel_only(self) -> bool {
        use Action::*;
        matches!(
            self,
            Accelerate
                | Reverse
                | SteerLeft
                | SteerRight
                | Handbrake
                | Wheelie
                | Horn
                | Climb
                | Descend
                | NextSong
                | LastSong
                | RadioSwitch
        )
    }

    /// Whether one key may do both, because they never compete for it.
    pub fn may_share(self, other: Self) -> bool {
        let pair = |a, b| (self, other) == (a, b) || (self, other) == (b, a);
        let apart = |a: Self, b: Self| a.on_foot_only() && b.at_the_wheel_only();
        self == other
            || apart(self, other)
            || apart(other, self)
            // As in the original: up answers the phone and down brakes a car.
            || pair(Self::Reverse, Self::Wheelie)
            || pair(Self::Phone, Self::Accelerate)
            // A helicopter has no handbrake.
            || pair(Self::Handbrake, Self::Climb)
            || pair(Self::Wheelie, Self::Descend)
    }
}

/// Every button that can be chosen, with its name on screen.
const BUTTONS: [(Input, &str); 99] = {
    use Input::{Key, Mouse};
    use KeyCode::*;
    [
        (Mouse(MouseButton::Left), "MOUSE LEFT"),
        (Mouse(MouseButton::Right), "MOUSE RIGHT"),
        (Mouse(MouseButton::Middle), "MOUSE MIDDLE"),
        (Mouse(MouseButton::Back), "MOUSE BACK"),
        (Mouse(MouseButton::Forward), "MOUSE FORWARD"),
        (Key(KeyA), "A"),
        (Key(KeyB), "B"),
        (Key(KeyC), "C"),
        (Key(KeyD), "D"),
        (Key(KeyE), "E"),
        (Key(KeyF), "F"),
        (Key(KeyG), "G"),
        (Key(KeyH), "H"),
        (Key(KeyI), "I"),
        (Key(KeyJ), "J"),
        (Key(KeyK), "K"),
        (Key(KeyL), "L"),
        (Key(KeyM), "M"),
        (Key(KeyN), "N"),
        (Key(KeyO), "O"),
        (Key(KeyP), "P"),
        (Key(KeyQ), "Q"),
        (Key(KeyR), "R"),
        (Key(KeyS), "S"),
        (Key(KeyT), "T"),
        (Key(KeyU), "U"),
        (Key(KeyV), "V"),
        (Key(KeyW), "W"),
        (Key(KeyX), "X"),
        (Key(KeyY), "Y"),
        (Key(KeyZ), "Z"),
        (Key(Digit0), "0"),
        (Key(Digit1), "1"),
        (Key(Digit2), "2"),
        (Key(Digit3), "3"),
        (Key(Digit4), "4"),
        (Key(Digit5), "5"),
        (Key(Digit6), "6"),
        (Key(Digit7), "7"),
        (Key(Digit8), "8"),
        (Key(Digit9), "9"),
        (Key(Numpad0), "NUM 0"),
        (Key(Numpad1), "NUM 1"),
        (Key(Numpad2), "NUM 2"),
        (Key(Numpad3), "NUM 3"),
        (Key(Numpad4), "NUM 4"),
        (Key(Numpad5), "NUM 5"),
        (Key(Numpad6), "NUM 6"),
        (Key(Numpad7), "NUM 7"),
        (Key(Numpad8), "NUM 8"),
        (Key(Numpad9), "NUM 9"),
        (Key(NumpadAdd), "NUM +"),
        (Key(NumpadSubtract), "NUM -"),
        (Key(NumpadMultiply), "NUM *"),
        (Key(NumpadDivide), "NUM /"),
        (Key(NumpadDecimal), "NUM ."),
        (Key(NumpadEnter), "NUM ENTER"),
        (Key(ArrowUp), "UP"),
        (Key(ArrowDown), "DOWN"),
        (Key(ArrowLeft), "LEFT"),
        (Key(ArrowRight), "RIGHT"),
        (Key(Space), "SPACE"),
        (Key(Enter), "ENTER"),
        (Key(Tab), "TAB"),
        (Key(Backspace), "BACKSPACE"),
        (Key(ShiftLeft), "LEFT SHIFT"),
        (Key(ShiftRight), "RIGHT SHIFT"),
        (Key(ControlLeft), "LEFT CTRL"),
        (Key(ControlRight), "RIGHT CTRL"),
        (Key(AltLeft), "LEFT ALT"),
        (Key(AltRight), "RIGHT ALT"),
        (Key(CapsLock), "CAPS LOCK"),
        (Key(Insert), "INSERT"),
        (Key(Home), "HOME"),
        (Key(End), "END"),
        (Key(PageUp), "PAGE UP"),
        (Key(PageDown), "PAGE DOWN"),
        (Key(Minus), "-"),
        (Key(Equal), "="),
        (Key(BracketLeft), "["),
        (Key(BracketRight), "]"),
        (Key(Semicolon), ";"),
        (Key(Quote), "'"),
        (Key(Backquote), "`"),
        (Key(Backslash), "\\"),
        (Key(IntlBackslash), "INTL \\"),
        (Key(Comma), ","),
        (Key(Period), "."),
        (Key(Slash), "/"),
        (Key(F1), "F1"),
        (Key(F2), "F2"),
        (Key(F3), "F3"),
        (Key(F4), "F4"),
        (Key(F5), "F5"),
        (Key(F6), "F6"),
        (Key(F7), "F7"),
        (Key(F8), "F8"),
        (Key(F9), "F9"),
        (Key(F10), "F10"),
    ]
};

impl Input {
    pub fn label(self) -> &'static str {
        BUTTONS
            .iter()
            .find(|(button, _)| *button == self)
            .map_or("?", |(_, label)| label)
    }

    /// How the settings file calls it, for example `KeyW` or `MouseLeft`.
    pub fn name(self) -> String {
        match self {
            Self::Key(key) => format!("{key:?}"),
            Self::Mouse(button) => format!("Mouse{button:?}"),
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        BUTTONS.iter().map(|(button, _)| *button).find(|button| button.name() == name)
    }

    fn held(self, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        match self {
            Self::Key(key) => keys.pressed(key),
            Self::Mouse(button) => mouse.pressed(button),
        }
    }

    pub fn hit(self, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        match self {
            Self::Key(key) => keys.just_pressed(key),
            Self::Mouse(button) => mouse.just_pressed(button),
        }
    }

    /// The button that has just been pressed, if it can be chosen.
    pub fn any_hit(
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
    ) -> Option<Self> {
        BUTTONS.iter().map(|(button, _)| *button).find(|button| button.hit(keys, mouse))
    }
}

/// Translates keys and buttons into actions, before anything asks for one.
pub fn read_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    settings: Res<Settings>,
    dialogs: Res<Dialogs>,
    pad: Res<Pad>,
    driving: Res<DrivingState>,
    mut doing: ResMut<Doing>,
) {
    doing.clear();
    let lifts = settings.keys(Action::Wheelie);
    for action in Action::ALL.into_iter().chain([Action::BikeReverse]) {
        let buttons = match action {
            Action::BikeReverse => settings
                .keys(Action::Reverse)
                .map(|button| button.filter(|_| !lifts.contains(&button))),
            _ => settings.keys(action),
        };
        let mut buttons = buttons.into_iter().flatten();
        // A key can go down and up again within one frame.
        let down = buttons.any(|button| button.held(&keys, &mouse) || button.hit(&keys, &mouse))
            || pad.doing(action, driving.active.is_some());
        match (doing.pressed(action), down) {
            (false, true) => doing.press(action),
            (true, false) => doing.release(action),
            _ => {}
        }
    }
    // The key that works in a menu, or closes it, does nothing else.
    if dialogs.menu_open() {
        doing.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_has_a_name_of_its_own() {
        for (number, (button, label)) in BUTTONS.iter().enumerate() {
            assert_eq!(Input::named(&button.name()), Some(*button));
            assert!(BUTTONS[number + 1..].iter().all(|(_, other)| other != label), "{label}");
        }
        for action in Action::ALL {
            for button in action.first_keys().into_iter().flatten() {
                assert_ne!(button.label(), "?", "{action:?}");
            }
        }
    }

    #[test]
    fn the_first_keys_do_not_compete() {
        for a in Action::ALL {
            for b in Action::ALL {
                let shared = a
                    .first_keys()
                    .into_iter()
                    .flatten()
                    .any(|button| b.first_keys().contains(&Some(button)));
                assert!(!shared || a.may_share(b), "{a:?} {b:?}");
            }
        }
    }
}
