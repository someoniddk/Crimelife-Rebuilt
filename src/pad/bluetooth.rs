//! The controllers of a phone, by Bluetooth or by cable. `gilrs` knows none
//! there, and the library with the window takes their sticks for fingers. So
//! `__wrap_AInputQueue_getEvent` sees all input before that library does and
//! keeps what comes from a controller; `packaging/android/build.sh` tells the
//! linker to put it there (`--wrap`).

use bevy::prelude::*;
use std::collections::BTreeMap;

use super::{One, PadButton};

/// `AXIS_...` of `MotionEvent` in Android.
pub mod axis {
    pub const X: i32 = 0;
    pub const Y: i32 = 1;
    pub const Z: i32 = 11;
    pub const RX: i32 = 12;
    pub const RY: i32 = 13;
    pub const RZ: i32 = 14;
    pub const HAT_X: i32 = 15;
    pub const HAT_Y: i32 = 16;
    pub const LEFT_TRIGGER: i32 = 17;
    pub const RIGHT_TRIGGER: i32 = 18;
    pub const GAS: i32 = 22;
    pub const BRAKE: i32 = 23;
}

/// What the system tells about a controller.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub name: String,
    pub vendor: u16,
    /// Whether there are RX and RY, and whether an axis is called a trigger.
    pub has_rx: bool,
    pub has_triggers: bool,
}

#[derive(Clone, Debug, Default)]
struct Device {
    facts: Option<Facts>,
    /// Buttons, the cross where it is an axis, and pulled triggers. Many
    /// controllers report a trigger both as a button and as an axis.
    keys: u16,
    hat: u16,
    pulled: One,
    left: Vec2,
    right: Vec2,
}

/// The `KEYCODE_...` of Android. It has them by place, as the game does.
fn named(code: i32) -> Option<PadButton> {
    use PadButton as B;
    Some(match code {
        19 => B::Up,
        20 => B::Down,
        21 => B::Left,
        22 => B::Right,
        // The middle of a cross, as remote controls have it.
        23 | 96 => B::South,
        97 => B::East,
        99 => B::West,
        100 => B::North,
        102 => B::LeftShoulder,
        103 => B::RightShoulder,
        104 => B::LeftTrigger,
        105 => B::RightTrigger,
        106 => B::LeftStick,
        107 => B::RightStick,
        82 | 108 => B::Start,
        109 => B::Select,
        _ => return None,
    })
}

impl Device {
    /// False for a button that is none of the game's, such as the volume.
    fn press(&mut self, code: i32, down: bool) -> bool {
        let Some(button) = named(code) else { return false };
        if down {
            self.keys |= button.bit();
        } else {
            self.keys &= !button.bit();
        }
        true
    }

    fn shift(&mut self, at: impl Fn(i32) -> f32) {
        // A controller that the system has no list for keeps the axes of the
        // Linux drivers: triggers on Z and RZ, the right stick on RX and RY.
        let swapped = self.facts.as_ref().is_some_and(|facts| facts.has_rx && !facts.has_triggers);
        self.left = Vec2::new(at(axis::X), -at(axis::Y));
        let mut pull = [at(axis::LEFT_TRIGGER).max(at(axis::BRAKE)), at(axis::RIGHT_TRIGGER).max(at(axis::GAS))];
        if swapped {
            self.right = Vec2::new(at(axis::RX), -at(axis::RY));
            pull = [axis::Z, axis::RZ].map(|trigger| (at(trigger) + 1.0) / 2.0);
        } else {
            self.right = Vec2::new(at(axis::Z), -at(axis::RZ));
        }
        for (button, pull) in [PadButton::LeftTrigger, PadButton::RightTrigger].into_iter().zip(pull) {
            self.pulled.press(Some(button), pull);
        }
        let (x, y) = (at(axis::HAT_X), at(axis::HAT_Y));
        let cross = [
            (x < -0.5, PadButton::Left),
            (x > 0.5, PadButton::Right),
            (y < -0.5, PadButton::Up),
            (y > 0.5, PadButton::Down),
        ];
        self.hat = cross.iter().filter(|(on, _)| *on).fold(0, |sum, (_, button)| sum | button.bit());
    }

    fn state(&self) -> One {
        One { held: self.keys | self.hat | self.pulled.held, left: self.left, right: self.right }
    }
}

/// All of them, by the number the system gives them.
#[derive(Default)]
struct Devices(BTreeMap<i32, Device>);

impl Devices {
    /// Those that went away let go of everything.
    fn keep(&mut self, there: &[i32]) {
        self.0.retain(|id, _| there.contains(id));
    }

    fn each(&self) -> Vec<(String, Option<u16>, One)> {
        let known = self.0.values().filter_map(|device| Some((device.facts.as_ref()?, device.state())));
        known.map(|(facts, one)| (facts.name.clone(), Some(facts.vendor), one)).collect()
    }
}

#[cfg(target_os = "android")]
pub(super) use system::{each, forget};

#[cfg(target_os = "android")]
mod system {
    use super::*;
    use std::ffi::c_void;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    /// `AINPUT_SOURCE_...`
    const GAMEPAD: u32 = 0x0000_0401;
    const JOYSTICK: u32 = 0x0100_0010;
    const KEY: i32 = 1;
    const MOTION: i32 = 2;
    const DOWN: i32 = 0;
    /// Seconds between two looks at what is connected.
    const LOOKS: Duration = Duration::from_secs(1);

    static DEVICES: Mutex<Devices> = Mutex::new(Devices(BTreeMap::new()));
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);

    fn devices() -> MutexGuard<'static, Devices> {
        DEVICES.lock().unwrap_or_else(PoisonError::into_inner)
    }

    unsafe extern "C" {
        fn __real_AInputQueue_getEvent(queue: *mut c_void, event: *mut *mut c_void) -> i32;
        fn AInputQueue_finishEvent(queue: *mut c_void, event: *mut c_void, handled: i32);
        fn AInputEvent_getType(event: *const c_void) -> i32;
        fn AInputEvent_getSource(event: *const c_void) -> i32;
        fn AInputEvent_getDeviceId(event: *const c_void) -> i32;
        fn AKeyEvent_getAction(event: *const c_void) -> i32;
        fn AKeyEvent_getKeyCode(event: *const c_void) -> i32;
        fn AMotionEvent_getAxisValue(event: *const c_void, axis: i32, pointer: usize) -> f32;
    }

    /// Called instead of `AInputQueue_getEvent`.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn __wrap_AInputQueue_getEvent(queue: *mut c_void, event: *mut *mut c_void) -> i32 {
        loop {
            // SAFETY: the caller's pointers go on as they are, and an event
            // that is kept here is finished here, once.
            unsafe {
                let found = __real_AInputQueue_getEvent(queue, event);
                if found < 0 || !take(*event) {
                    return found;
                }
                AInputQueue_finishEvent(queue, *event, 1);
            }
        }
    }

    /// Whether it came from a controller.
    unsafe fn take(event: *const c_void) -> bool {
        // SAFETY: the event is valid until it is finished, and each function
        // is asked only about the type it is for.
        unsafe {
            let source = AInputEvent_getSource(event) as u32;
            let from = |kind: u32| source & kind == kind;
            let id = AInputEvent_getDeviceId(event);
            match AInputEvent_getType(event) {
                KEY if from(GAMEPAD) || from(JOYSTICK) => {
                    let (code, down) = (AKeyEvent_getKeyCode(event), AKeyEvent_getAction(event) == DOWN);
                    devices().0.entry(id).or_default().press(code, down)
                }
                MOTION if from(JOYSTICK) => {
                    let at = |axis| AMotionEvent_getAxisValue(event, axis, 0);
                    devices().0.entry(id).or_default().shift(at);
                    true
                }
                _ => false,
            }
        }
    }

    /// Looks now and then what is connected, and tells what everybody does.
    pub(in crate::pad) fn each() -> Vec<(String, Option<u16>, One)> {
        let mut looked = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
        if looked.is_none_or(|then| then.elapsed() > LOOKS) {
            *looked = Some(Instant::now());
            let known: Vec<i32> =
                devices().0.iter().filter(|(_, device)| device.facts.is_some()).map(|(id, _)| *id).collect();
            match crate::android::controllers(&known) {
                Ok((there, new)) => {
                    let mut devices = devices();
                    devices.keep(&there);
                    for (id, facts) in new {
                        devices.0.entry(id).or_default().facts = Some(facts);
                    }
                }
                Err(error) => warn!("cannot look for controllers: {error}"),
            }
        }
        devices().each()
    }

    /// The game was away, and does not know what has been let go meanwhile.
    pub(in crate::pad) fn forget() {
        for device in devices().0.values_mut() {
            *device = Device { facts: device.facts.take(), ..default() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::SONY;

    fn device(vendor: u16, has_rx: bool, has_triggers: bool) -> Device {
        Device { facts: Some(Facts { name: "Pad".into(), vendor, has_rx, has_triggers }), ..default() }
    }

    fn at(values: &'static [(i32, f32)]) -> impl Fn(i32) -> f32 {
        move |axis| values.iter().find(|(one, _)| *one == axis).map_or(0.0, |(_, value)| *value)
    }

    #[test]
    fn sticks_point_right_and_up() {
        let mut pad = device(0x045e, false, true);
        pad.shift(at(&[(axis::X, 1.0), (axis::Y, -1.0), (axis::Z, -0.5), (axis::RZ, 0.5)]));
        assert_eq!((pad.state().left, pad.state().right), (Vec2::ONE, Vec2::splat(-0.5)));
        assert_eq!(pad.state().held, 0);
    }

    #[test]
    fn triggers_work_as_axis_and_as_button() {
        let mut pad = device(SONY, true, true);
        for name in [axis::GAS, axis::RIGHT_TRIGGER] {
            pad.shift(|axis| if axis == name { 0.9 } else { 0.0 });
            assert_eq!(pad.state().held, PadButton::RightTrigger.bit());
        }
        pad.shift(at(&[(axis::BRAKE, 0.9)]));
        assert_eq!(pad.state().held, PadButton::LeftTrigger.bit());
        // The button alone: a moving stick does not let go of it.
        assert!(pad.press(104, true));
        pad.shift(at(&[(axis::X, 0.7)]));
        assert_eq!(pad.state().held, PadButton::LeftTrigger.bit());
        assert!(pad.press(104, false));
        assert_eq!(pad.state().held, 0);
    }

    #[test]
    fn an_unlisted_controller_has_its_triggers_on_z() {
        let mut pad = device(0x2dc8, true, false);
        pad.shift(at(&[(axis::Z, -1.0), (axis::RZ, 1.0), (axis::RX, 1.0)]));
        assert_eq!((pad.state().held, pad.state().right), (PadButton::RightTrigger.bit(), Vec2::X));
        // Until a trigger has been moved the system says that it is halfway.
        let mut fresh = device(SONY, true, false);
        fresh.shift(at(&[(axis::X, 1.0)]));
        assert_eq!(fresh.state().held, 0);
    }

    #[test]
    fn the_cross_is_an_axis_or_buttons() {
        let mut pad = device(0x045e, false, true);
        pad.shift(at(&[(axis::HAT_X, -1.0), (axis::HAT_Y, 1.0)]));
        assert_eq!(pad.state().held, PadButton::Left.bit() | PadButton::Down.bit());
        pad.shift(at(&[]));
        pad.press(19, true);
        assert_eq!(pad.state().held, PadButton::Up.bit());
        assert!(!pad.press(24, true), "the volume is the phone's");
    }

    #[test]
    fn whoever_goes_lets_go() {
        let mut all = Devices::default();
        all.0.insert(3, device(SONY, true, true));
        all.0.insert(5, Device::default());
        all.0.get_mut(&3).unwrap().press(96, true);
        assert_eq!(all.each().len(), 1, "not before the system has told its name");
        assert_eq!(all.each()[0].2.held, PadButton::South.bit());
        all.keep(&[5]);
        assert!(all.each().is_empty() && all.0.len() == 1);
    }
}
