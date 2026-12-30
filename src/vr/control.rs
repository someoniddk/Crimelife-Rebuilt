//! What the buttons of the two controllers do, and what the player likes
//! about being in there.

use bevy::prelude::*;
use bevy_mod_openxr::openxr_session_running;
use bevy_mod_openxr::session::OxrSession;

use super::hands::{Acts, HandsDone};
use super::input::{Hands, LEFT, RIGHT};
use super::rules::{self, pressed, SnapTurn, GRIP, TRIGGER};
use super::{Body, Scene};
use crate::controls::Action;
use crate::dialog::Dialogs;
use crate::grapple::Grapple;
use crate::menu::MainMenu;
use crate::pad::{Given, One, Pad, PadButton};
use crate::settings::Settings;

/// Degrees of a turn, and what is written for it.
const TURNS: [(&str, f32); 4] = [("30 degrees", 30.0), ("45 degrees", 45.0), ("90 degrees", 90.0), ("Smooth", 0.0)];
const SMOOTH: f32 = 120.0;
/// Pictures a second.
const RATES: [f32; 3] = [72.0, 90.0, 120.0];
/// A button that is held this long does something else than a short press.
const LONG: f32 = 0.4;

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Comfort {
    /// Number in `TURNS`.
    turn: usize,
    pub left_handed: bool,
    /// Magazines are changed by hand, not with a button.
    pub by_hand: bool,
    /// The car is seen from behind, not out of it.
    pub drives_behind: bool,
    /// The HUD is over the wrist.
    pub wrist: bool,
    /// Number in `RATES`.
    rate: usize,
}

impl Default for Comfort {
    fn default() -> Self {
        Self { turn: 1, left_handed: false, by_hand: true, drives_behind: false, wrist: false, rate: 0 }
    }
}

impl Comfort {
    pub const ROWS: usize = 6;

    pub fn gun_hand(&self) -> usize {
        if self.left_handed { LEFT } else { RIGHT }
    }

    /// A line of the settings page: what it is about, and what is chosen.
    pub fn row(&self, number: usize) -> (&'static str, String) {
        let either = |on: bool, [yes, no]: [&str; 2]| if on { yes } else { no }.to_string();
        match number {
            0 => ("Turning", TURNS[self.turn].0.into()),
            1 => ("Gun hand", either(self.left_handed, ["Left", "Right"])),
            2 => ("Reloading", either(self.by_hand, ["By hand", "One button"])),
            3 => ("Driving", either(self.drives_behind, ["From behind", "From the seat"])),
            4 => ("Money, health, map", either(self.wrist, ["On the wrist", "In front of you"])),
            _ => ("Pictures a second", format!("{}", RATES[self.rate])),
        }
    }

    /// The next choice of a line, or the one before.
    pub fn change(&mut self, number: usize, by: i32) {
        let next = |now: usize, count: usize| (now as i32 + by).rem_euclid(count as i32) as usize;
        match number {
            0 => self.turn = next(self.turn, TURNS.len()),
            1 => self.left_handed ^= true,
            2 => self.by_hand ^= true,
            3 => self.drives_behind ^= true,
            4 => self.wrist ^= true,
            _ => self.rate = next(self.rate, RATES.len()),
        }
    }

    /// For the file with the settings.
    pub fn rows(&self) -> [(&'static str, usize); Self::ROWS] {
        [
            ("headset.turn", self.turn),
            ("headset.left_handed", self.left_handed as usize),
            ("headset.by_hand", self.by_hand as usize),
            ("headset.drives_behind", self.drives_behind as usize),
            ("headset.wrist", self.wrist as usize),
            ("headset.rate", self.rate),
        ]
    }

    pub fn from_rows(number: impl Fn(&str) -> Option<i32>) -> Self {
        let usual = Self::default();
        let [turn, left_handed, by_hand, drives_behind, wrist, rate] = usual
            .rows()
            .map(|(name, usual)| number(name).and_then(|value| usize::try_from(value).ok()).unwrap_or(usual));
        Self {
            turn: turn.min(TURNS.len() - 1),
            left_handed: left_handed != 0,
            by_hand: by_hand != 0,
            drives_behind: drives_behind != 0,
            wrist: wrist != 0,
            rate: rate.min(RATES.len() - 1),
        }
    }
}

/// What is on the button for something that is done on foot.
pub fn name(action: Action) -> Option<&'static str> {
    Some(match action {
        Action::Enter => "Y",
        Action::Pay => "B",
        Action::Phone => "HOLD X",
        Action::Job => "CLICK RIGHT STICK",
        Action::Map => "HOLD MENU",
        Action::Jump => "RIGHT STICK UP",
        Action::Run => "CLICK LEFT STICK",
        Action::Fire => "TRIGGER",
        _ => return None,
    })
}

/// What the page of controllers tells.
pub fn layout() -> Vec<(&'static str, String)> {
    [
        ("Walk / Run", "LEFT STICK / CLICK IT"),
        ("Turn", "RIGHT STICK"),
        ("Jump / Crouch", "RIGHT STICK UP / DOWN"),
        ("Draw a gun", "GRIP AT HIP OR SHOULDER"),
        ("Grenades", "GRIP AT THE CHEST"),
        ("Next weapon", "X"),
        ("Drop the magazine", "A"),
        ("New magazine", "GRIP AT THE BELT"),
        ("Punch", "PUNCH"),
        ("Fetch a gun", "POINT, GRIP, FLICK"),
        ("Buy / Get in", "B / Y"),
        ("Phone / Map", "HOLD X / HOLD MENU"),
    ]
    .map(|(what, how)| (what, how.to_string()))
    .to_vec()
}

pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, decide.after(HandsDone).before(crate::pad::read_pad))
            .add_systems(Update, (learn, set_rate.run_if(openxr_session_running)));
    }
}

/// The menu changes the settings.
fn learn(settings: Res<Settings>, mut comfort: ResMut<Comfort>) {
    if *comfort != settings.headset {
        *comfort = settings.headset.clone();
    }
}

fn set_rate(comfort: Res<Comfort>, session: Res<OxrSession>, mut asked: Local<Option<usize>>) {
    if *asked == Some(comfort.rate) || session.instance().exts().fb_display_refresh_rate.is_none() {
        return;
    }
    *asked = Some(comfort.rate);
    let wanted = RATES[comfort.rate];
    let can = session.enumerate_display_refresh_rates().unwrap_or_default();
    if can.contains(&wanted) {
        if let Err(error) = session.request_display_refresh_rate(wanted) {
            warn!("the headset does not draw {wanted} pictures a second: {error}");
        }
    }
}

/// What was held in the last frame, and for how long.
#[derive(Default)]
struct Before {
    snap: SnapTurn,
    up: bool,
    down: bool,
    running: bool,
    crouching: bool,
    ducking: bool,
    low: Option<f32>,
    menu: Option<f32>,
    menu_down: bool,
    /// The menu button has done its work.
    spent: bool,
    grips: [bool; 2],
    triggers: [bool; 2],
}

/// A button that does one thing when tapped and another when held.
fn tap(since: &mut Option<f32>, down: bool, seconds: f32) -> (bool, bool) {
    if down {
        let held = since.map_or(0.0, |held| held + seconds);
        *since = Some(held);
        return (false, held >= LONG);
    }
    (since.take().is_some_and(|held| held < LONG), false)
}

#[allow(clippy::too_many_arguments)]
fn decide(
    time: Res<Time<Real>>,
    scene: Res<Scene>,
    hands: Res<Hands>,
    comfort: Res<Comfort>,
    acts: Res<Acts>,
    (menu, dialogs, grapple): (Res<MainMenu>, Res<Dialogs>, Res<Grapple>),
    mut body: ResMut<Body>,
    mut pad: ResMut<Pad>,
    mut before: Local<Before>,
) {
    let before = &mut *before;
    let seconds = time.delta_secs().min(0.1);
    let [left, right] = &hands.each;
    let mut held = 0;
    let mut hold = |button: PadButton, on: bool| held |= if on { button.bit() } else { 0 };
    hold(PadButton::South, right.low);
    hold(PadButton::East, right.high);
    hold(PadButton::West, left.low);
    hold(PadButton::North, left.high);
    for (side, button) in [(LEFT, PadButton::LeftTrigger), (RIGHT, PadButton::RightTrigger)] {
        before.triggers[side] = pressed(before.triggers[side], hands.each[side].trigger, TRIGGER);
        hold(button, before.triggers[side]);
    }
    let menus = menu.is_open() || dialogs.busy();
    let on_foot = *scene == Scene::Eyes && !menus;
    // The press that closes a menu does not open the next one.
    let menu_hit = hands.menu && !std::mem::replace(&mut before.menu_down, hands.menu);
    before.spent = hands.menu && (before.spent || menus);
    if menus {
        before.menu = None;
    }
    let (tapped, long) = tap(&mut before.menu, hands.menu && !before.spent, seconds);
    // In a menu there is no map to wait for, but the press that opened the map
    // does not close it.
    let playing = matches!(*scene, Scene::Eyes | Scene::Wheel) && !menus;
    hold(PadButton::Start, if playing { tapped } else { menu_hit });
    let (next, phones) = tap(&mut before.low, left.low, seconds);
    let mut one = One { left: left.stick, right: right.stick, ..default() };

    // Both sticks pressed: this is ahead, and this is how tall I am.
    body.recentre |= left.stick_click && right.stick_click;

    let mut does = None;
    let mut next_weapon = 0;
    if on_foot {
        let mut doing = Vec::new();
        let mut act = |action: Action, on: bool| {
            if on {
                doing.push(action);
            }
        };
        let turning = right.stick.x.abs() > right.stick.y.abs() * 1.3;
        let stick = if turning || dialogs.phone { 0.0 } else { right.stick.y };
        let was = (before.up, before.down);
        before.up = pressed(before.up, stick, [0.75, 0.4]);
        before.down = pressed(before.down, -stick, [0.75, 0.4]);
        if before.down && !was.1 {
            before.crouching ^= true;
        }
        before.running = (before.running || left.stick_click && !right.stick_click) && left.stick.length() > 0.3;
        if before.running {
            before.crouching = false;
        }
        if let Some((head, _)) = hands.head {
            before.ducking = rules::ducks(before.ducking, head.y, body.upright);
            let x = if turning && !dialogs.phone { right.stick.x } else { 0.0 };
            let degrees = match TURNS[comfort.turn].1 {
                0.0 if x.abs() > 0.2 => -x * SMOOTH * seconds,
                0.0 => 0.0,
                degrees => before.snap.turn(x, degrees),
            };
            if degrees != 0.0 {
                body.turn_about(head, degrees);
            }
        }
        act(Action::Run, before.running);
        if dialogs.phone {
            // The right stick goes through the phone.
            hold(PadButton::Up, right.stick.y > 0.6);
            hold(PadButton::Down, right.stick.y < -0.6);
            hold(PadButton::Left, right.stick.x < -0.6);
            hold(PadButton::Right, right.stick.x > 0.6);
        } else {
            act(Action::Jump, before.up && !was.0 || right.low && !acts.busy_low);
            act(Action::Crouch, before.crouching || before.ducking);
            act(Action::Enter, left.high);
            act(Action::Pay, right.high);
            act(Action::Phone, phones);
            act(Action::Job, right.stick_click && !left.stick_click);
            act(Action::Map, long);
            // A second pull of the trigger lets go of the rope.
            act(Action::Fire, acts.fire || grapple.towing() && before.triggers[comfort.gun_hand()]);
            act(Action::Aim, acts.aim);
            next_weapon = next as i32;
        }
        one.right = Vec2::ZERO;
        does = Some(doing);
    } else {
        (before.crouching, before.running) = (false, false);
        for (side, button) in [(LEFT, PadButton::LeftShoulder), (RIGHT, PadButton::RightShoulder)] {
            before.grips[side] = pressed(before.grips[side], hands.each[side].squeeze, GRIP);
            hold(button, before.grips[side]);
        }
        hold(PadButton::LeftStick, left.stick_click && !right.stick_click);
        if *scene == Scene::Wheel || menus {
            hold(PadButton::Up, right.stick.y > 0.7);
            hold(PadButton::Down, right.stick.y < -0.7);
            hold(PadButton::Left, right.stick.x < -0.7);
            hold(PadButton::Right, right.stick.x > 0.7);
            hold(PadButton::Select, long);
            one.right = Vec2::ZERO;
        }
    }
    one.held = held;
    pad.given = Some(Given { one, does, next_weapon });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_come_back_unchanged() {
        let again = |comfort: &Comfort| {
            let rows = comfort.rows();
            Comfort::from_rows(|name| rows.iter().find(|row| row.0 == name).map(|row| row.1 as i32))
        };
        let mut comfort = Comfort::default();
        for row in 0..Comfort::ROWS {
            let before = comfort.row(row);
            comfort.change(row, 1);
            assert_ne!(comfort.row(row), before);
            assert_eq!(again(&comfort), comfort);
        }
        for row in 0..Comfort::ROWS {
            comfort.change(row, -1);
        }
        assert_eq!(comfort, Comfort::default());
        // A file that somebody wrote by hand does no harm.
        assert!(Comfort::from_rows(|_| Some(99)).turn < TURNS.len());
        assert_eq!(Comfort::from_rows(|_| Some(-3)), Comfort::default());
    }

    #[test]
    fn a_short_press_is_not_a_long_one() {
        let mut since = None;
        assert_eq!(tap(&mut since, true, 0.1), (false, false));
        assert_eq!(tap(&mut since, true, 0.1), (false, false));
        assert_eq!(tap(&mut since, false, 0.1), (true, false));
        assert_eq!(tap(&mut since, false, 0.1), (false, false));
        for _ in 0..4 {
            tap(&mut since, true, 0.1);
        }
        assert_eq!(tap(&mut since, true, 0.1), (false, true));
        assert_eq!(tap(&mut since, false, 0.1), (false, false));
    }
}
