//! What the headset and the two controllers do, by OpenXR.

use bevy::prelude::*;
use bevy_mod_openxr::action_binding::{OxrSendActionBindings, OxrSuggestActionBinding};
use bevy_mod_openxr::action_set_attaching::OxrAttachActionSet;
use bevy_mod_openxr::action_set_syncing::{OxrActionSetSyncSet, OxrSyncActionSet};
use bevy_mod_openxr::openxr_session_running;
use bevy_mod_openxr::resources::OxrInstance;
use bevy_mod_openxr::session::OxrSession;
use bevy_mod_xr::session::{session_available, XrPreDestroySession, XrSessionCreated};
use bevy_mod_xr::spaces::{XrSpace, XrSpaceLocationFlags, XrSpaceSyncSet, XrVelocity};
use openxr::{Action, Haptic, HapticVibration, Path, Posef, ReferenceSpaceType, Vector2f};
use std::ops::Deref;

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// One controller. Metres, in the space that the player's room is measured in.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    /// The headset knows where it is.
    pub seen: bool,
    pub at: Vec3,
    /// It points along -z.
    pub turn: Quat,
    pub speed: Vec3,
    /// Radians a second.
    pub spin: Vec3,
    pub trigger: f32,
    pub squeeze: f32,
    pub stick: Vec2,
    pub stick_click: bool,
    /// X or A, the button nearer to the player.
    pub low: bool,
    /// Y or B.
    pub high: bool,
}

#[derive(Resource, Default, Debug)]
pub struct Hands {
    pub head: Option<(Vec3, Quat)>,
    pub each: [Hand; 2],
    pub menu: bool,
    /// How strongly each hand is to feel something, and for how many seconds.
    buzz: [Option<(f32, f32)>; 2],
}

impl Hands {
    pub fn buzz(&mut self, hand: usize, strength: f32, seconds: f32) {
        // The stronger one of two at the same time.
        if self.buzz[hand].is_none_or(|(before, _)| before < strength) {
            self.buzz[hand] = Some((strength, seconds));
        }
    }
}

/// The spaces that the runtime keeps up to date.
#[derive(Component, Clone, Copy)]
enum Tracked {
    Head,
    Grip(usize),
    Aim(usize),
}

struct OneHand {
    grip: Action<Posef>,
    aim: Action<Posef>,
    trigger: Action<f32>,
    squeeze: Action<f32>,
    stick: Action<Vector2f>,
    stick_click: Action<bool>,
    low: Action<bool>,
    high: Action<bool>,
    buzz: Action<Haptic>,
}

#[derive(Resource)]
struct Actions {
    set: openxr::ActionSet,
    each: [OneHand; 2],
    menu: Action<bool>,
}

pub struct InputPlugin;

/// `Hands` are up to date after this.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HandsRead;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hands>()
            .add_systems(Startup, create_actions.run_if(session_available))
            .add_systems(OxrSendActionBindings, suggest)
            .add_systems(XrSessionCreated, (attach, spawn_spaces))
            .add_systems(XrPreDestroySession, forget_spaces)
            .add_systems(
                PreUpdate,
                (
                    sync.before(OxrActionSetSyncSet).run_if(openxr_session_running),
                    read_hands
                        .after(OxrActionSetSyncSet)
                        .after(XrSpaceSyncSet)
                        .in_set(HandsRead),
                ),
            )
            .add_systems(Last, shake.run_if(openxr_session_running));
    }
}

fn create_actions(instance: Res<OxrInstance>, mut commands: Commands) {
    let made = || -> openxr::Result<Actions> {
        let set = instance.create_action_set("play", "Play", 0)?;
        let hand = |side: &str, name: &str| -> openxr::Result<OneHand> {
            let (id, says) = (|what: &str| format!("{side}_{what}"), |what: &str| format!("{name} {what}"));
            Ok(OneHand {
                grip: set.create_action(&id("grip"), &says("hand"), &[])?,
                aim: set.create_action(&id("aim"), &says("hand points"), &[])?,
                trigger: set.create_action(&id("trigger"), &says("trigger"), &[])?,
                squeeze: set.create_action(&id("squeeze"), &says("hand closes"), &[])?,
                stick: set.create_action(&id("stick"), &says("stick"), &[])?,
                stick_click: set.create_action(&id("stick_click"), &says("stick pressed"), &[])?,
                low: set.create_action(&id("low"), &says("lower button"), &[])?,
                high: set.create_action(&id("high"), &says("upper button"), &[])?,
                buzz: set.create_action(&id("buzz"), &says("feels"), &[])?,
            })
        };
        let each = [hand("left", "Left")?, hand("right", "Right")?];
        let menu = set.create_action("menu", "Menu", &[])?;
        Ok(Actions { set, each, menu })
    }();
    match made {
        Ok(actions) => commands.insert_resource(actions),
        Err(error) => error!("no controllers in the headset: {error}"),
    }
}

/// Which button of a controller does what, by the controller's own paths.
fn suggest(actions: Option<Res<Actions>>, mut bindings: MessageWriter<OxrSuggestActionBinding>) {
    let Some(actions) = actions else { return };
    let mut bind = |profile: &'static str, action: openxr::sys::Action, path: String| {
        bindings.write(OxrSuggestActionBinding {
            action,
            interaction_profile: profile.into(),
            bindings: vec![path.into()],
        });
    };
    const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";
    const INDEX: &str = "/interaction_profiles/valve/index_controller";
    const SIMPLE: &str = "/interaction_profiles/khr/simple_controller";
    for (side, hand) in actions.each.iter().enumerate() {
        let user = ["/user/hand/left", "/user/hand/right"][side];
        for profile in [TOUCH, INDEX, SIMPLE] {
            bind(profile, hand.grip.as_raw(), format!("{user}/input/grip/pose"));
            bind(profile, hand.aim.as_raw(), format!("{user}/input/aim/pose"));
            bind(profile, hand.buzz.as_raw(), format!("{user}/output/haptic"));
        }
        for profile in [TOUCH, INDEX] {
            bind(profile, hand.trigger.as_raw(), format!("{user}/input/trigger/value"));
            bind(profile, hand.squeeze.as_raw(), format!("{user}/input/squeeze/value"));
            bind(profile, hand.stick.as_raw(), format!("{user}/input/thumbstick"));
            bind(profile, hand.stick_click.as_raw(), format!("{user}/input/thumbstick/click"));
        }
        let [low, high] = [["x", "y"], ["a", "b"]][side];
        bind(TOUCH, hand.low.as_raw(), format!("{user}/input/{low}/click"));
        bind(TOUCH, hand.high.as_raw(), format!("{user}/input/{high}/click"));
        bind(INDEX, hand.low.as_raw(), format!("{user}/input/a/click"));
        bind(INDEX, hand.high.as_raw(), format!("{user}/input/b/click"));
        bind(SIMPLE, hand.trigger.as_raw(), format!("{user}/input/select/click"));
    }
    for (profile, path) in [
        (TOUCH, "/user/hand/left/input/menu/click"),
        // It has no menu button for games.
        (INDEX, "/user/hand/left/input/trackpad/force"),
        (SIMPLE, "/user/hand/left/input/menu/click"),
    ] {
        bind(profile, actions.menu.as_raw(), path.to_string());
    }
}

fn attach(actions: Option<Res<Actions>>, mut attach: MessageWriter<OxrAttachActionSet>) {
    if let Some(actions) = actions {
        attach.write(OxrAttachActionSet(actions.set.clone()));
    }
}

fn sync(actions: Option<Res<Actions>>, mut sync: MessageWriter<OxrSyncActionSet>) {
    if let Some(actions) = actions {
        sync.write(OxrSyncActionSet(actions.set.clone()));
    }
}

fn spawn_spaces(mut commands: Commands, actions: Option<Res<Actions>>, session: Res<OxrSession>) {
    match session.create_reference_space(ReferenceSpaceType::VIEW, Isometry3d::IDENTITY) {
        // The component for reference spaces would make it measure itself.
        Ok(space) => {
            commands.spawn((Tracked::Head, space.0));
        }
        Err(error) => error!("the headset does not say where it is: {error}"),
    }
    let Some(actions) = actions else { return };
    for (side, hand) in actions.each.iter().enumerate() {
        for (what, action) in [(Tracked::Grip(side), &hand.grip), (Tracked::Aim(side), &hand.aim)] {
            match session.create_action_space(action, Path::NULL, Isometry3d::IDENTITY) {
                Ok(space) => {
                    commands.spawn((what, space, XrVelocity::new()));
                }
                Err(error) => error!("a controller does not say where it is: {error}"),
            }
        }
    }
}

/// They are worth nothing in the next session.
fn forget_spaces(mut commands: Commands, spaces: Query<Entity, With<Tracked>>) {
    for space in &spaces {
        commands.entity(space).despawn();
    }
}

fn read_hands(
    actions: Option<Res<Actions>>,
    session: Option<Res<OxrSession>>,
    running: Option<Res<bevy_mod_xr::session::XrState>>,
    spaces: Query<(&Tracked, &Transform, &XrSpaceLocationFlags, Option<&XrVelocity>), With<XrSpace>>,
    mut hands: ResMut<Hands>,
) {
    let live = running.is_some_and(|state| *state == bevy_mod_xr::session::XrState::Running);
    let (Some(actions), Some(session)) = (actions, session.filter(|_| live)) else {
        // Nobody holds on to a trigger when the headset is taken off.
        hands.each = default();
        hands.menu = false;
        return;
    };
    let session: &openxr::Session<openxr::AnyGraphics> = session.deref().deref();
    let bool = |action: &Action<bool>| action.state(session, Path::NULL).is_ok_and(|state| state.is_active && state.current_state);
    let float = |action: &Action<f32>| {
        action.state(session, Path::NULL).ok().filter(|state| state.is_active).map_or(0.0, |state| state.current_state)
    };
    hands.menu = bool(&actions.menu);
    for (hand, does) in hands.each.iter_mut().zip(&actions.each) {
        hand.trigger = float(&does.trigger);
        hand.squeeze = float(&does.squeeze);
        let stick = does.stick.state(session, Path::NULL).ok().filter(|state| state.is_active);
        hand.stick = stick.map_or(Vec2::ZERO, |state| Vec2::new(state.current_state.x, state.current_state.y));
        hand.stick_click = bool(&does.stick_click);
        (hand.low, hand.high) = (bool(&does.low), bool(&does.high));
        hand.seen = does.grip.is_active(session, Path::NULL).unwrap_or(false);
    }
    for (what, at, flags, velocity) in &spaces {
        let there = flags.position_tracked || flags.rotation_tracked;
        match *what {
            Tracked::Head if flags.rotation_tracked => hands.head = Some((at.translation, at.rotation)),
            Tracked::Head => {}
            Tracked::Grip(side) => {
                let hand = &mut hands.each[side];
                hand.seen &= there;
                hand.at = at.translation;
                if let Some(velocity) = velocity {
                    (hand.speed, hand.spin) = (velocity.linear, velocity.angular);
                }
            }
            Tracked::Aim(side) => hands.each[side].turn = at.rotation,
        }
    }
}

fn shake(actions: Option<Res<Actions>>, session: Option<Res<OxrSession>>, mut hands: ResMut<Hands>) {
    let (Some(actions), Some(session)) = (actions, session) else { return };
    if hands.buzz == [None; 2] {
        return;
    }
    let session: &openxr::Session<openxr::AnyGraphics> = session.deref().deref();
    for (wanted, hand) in hands.buzz.iter_mut().zip(&actions.each) {
        let Some((strength, seconds)) = wanted.take() else { continue };
        let feels = HapticVibration::new()
            .amplitude(strength.clamp(0.0, 1.0))
            .frequency(openxr::FREQUENCY_UNSPECIFIED)
            .duration(openxr::Duration::from_nanos((seconds * 1e9) as i64));
        let _ = hand.buzz.apply_feedback(session, Path::NULL, &feels);
    }
}
