//! The original's heads-up display, laid out on its 640 by 480 screen.

use bevy::prelude::*;
use bevy::ui::UiTransform;
use bevy::window::PrimaryWindow;
use std::collections::VecDeque;

use crate::beacons::{Beacon, Beacons, Glow};
use crate::cities::{City, TORINA_CORNER};
use crate::clock::Clock;
use crate::crime::{Crime, PaintShop, FULL_HEALTH};
use crate::dialog::Dialogs;
use crate::interiors::Place;
use crate::intro::Intro;
use crate::island;
use crate::npcs::Ped;
use crate::physics::{turn_between, vector_direction};
use crate::player::{CameraRig, PlayerState};
use crate::settings::Settings;
use crate::steps::Stepped;
use crate::townmap::heading;
use crate::traffic::pursuers;
use crate::triumph::Triumph;
use crate::vehicles::{DrivingState, Vehicle, TANK};
use crate::weapons::{WeaponKind, WeaponState};

pub const SCREEN_HEIGHT: f32 = 480.0;
/// The map shows this much of its picture, and stands this far from the left
/// and the bottom of the screen.
const MAP_SIZE: f32 = 110.0;
const MAP_LEFT: f32 = 30.0;
const MAP_BOTTOM: f32 = 19.0;
/// On a phone the thumb that walks is there, so it moves up, below the hints.
const MAP_ABOVE_THUMB: Vec2 = Vec2::new(10.0, 56.0);
/// Room pixels per pixel of the map picture.
const MAP_SCALE: f32 = 22.0;
const MAP_PICTURE: Vec2 = Vec2::new(566.0, 462.0);
/// Where the corner of the room is on the picture. The original starts the
/// visible part at `x/22 - 37` with the player 55 further on, which makes 18;
/// the streets of the picture fit those of the town a little better like this.
const MAP_CORNER: Vec2 = Vec2::new(16.5, 18.5);
/// The same for Torina City.
const TORINA_PICTURE: Vec2 = Vec2::new(924.0, 774.0);
const TORINA_MAP_CORNER: Vec2 = Vec2::new(60.0, 60.0);
const TORINA_MAP: &str = "torina_minimap";
const MAP_DOTS: usize = 12;
const STARS: u8 = crate::crime::MAYHEM;
const BEACON_DOTS: usize = 24;
/// Signs of side missions, their size, and from how far they are shown at the
/// edge of the map.
const SIGNS: usize = 5;
const SIGN: f32 = 11.0;
const SIGNS_FROM: f32 = 2600.0;
/// Steps that an achievement stays on screen.
const POP_UP_STEPS: u32 = 120;
/// Steps that a mod's message stays on screen, and how many wait their turn.
const MESSAGE_STEPS: u32 = 120;
const WAITING_MESSAGES: usize = 6;

/// What missions and jobs have to say. Hints are repeated in every step; the
/// rest runs out by itself.
#[derive(Resource, Default)]
pub struct Notices {
    /// What to do next, in the top left corner.
    pub hint: String,
    /// Race, job and time at the top.
    pub status: String,
    /// What a key would do here, at the bottom.
    pub offer: String,
    /// 3, 2, 1, GO!
    pub countdown: Option<usize>,
    /// Distance to a followed car, as the original measures it.
    pub closeness: Option<f32>,
    /// Red dots on the map.
    pub enemies: Vec<Vec2>,
    /// The blue box of Gang Mayhem: its middle, and from there to its walls.
    pub zone: Option<(Vec2, f32)>,
    /// The reward of a mission that was completed just now, for `triumph.rs`.
    passed: Option<u32>,
    pop_ups: VecDeque<(u32, String)>,
    /// What mods have to say, one after another.
    messages: VecDeque<(u32, String)>,
}

impl Notices {
    pub fn pass(&mut self, reward: u32) {
        self.passed = Some(reward);
    }

    pub fn take_passed(&mut self) -> Option<u32> {
        self.passed.take()
    }

    /// A line from a mod, shown for a while below the top of the screen.
    pub fn message(&mut self, text: String) {
        if self.messages.len() < WAITING_MESSAGES {
            self.messages.push_back((MESSAGE_STEPS, text));
        }
    }

    /// An answer to what the player does right now, which cannot wait until the
    /// others have been read.
    pub fn answer(&mut self, text: String) {
        self.messages.clear();
        self.messages.push_back((MESSAGE_STEPS, text));
    }

    pub fn pop_up(&mut self, text: String) {
        self.pop_ups.push_back((POP_UP_STEPS, text));
    }

    fn step(&mut self) {
        self.hint.clear();
        self.status.clear();
        self.offer.clear();
        self.countdown = None;
        self.closeness = None;
        self.enemies.clear();
        self.zone = None;
        if let Some((steps, _)) = self.pop_ups.front_mut() {
            *steps = steps.saturating_sub(1);
            if *steps == 0 {
                self.pop_ups.pop_front();
            }
        }
        if let Some((steps, _)) = self.messages.front_mut() {
            *steps = steps.saturating_sub(1);
            if *steps == 0 {
                self.messages.pop_front();
            }
        }
    }
}

pub fn begin_notices(mut notices: ResMut<Notices>) {
    notices.step();
}

#[derive(Component)]
pub(crate) enum HudPart {
    Star(u8),
    Money,
    Health,
    HealthBox,
    Damage,
    Speedometer,
    CarName,
    WeaponIcon,
    Ammo,
    Crosshair,
    Prompt,
    Pain,
    Map,
    MapArrow,
    MapMission,
    MapDot(usize),
    MapBeacon(usize),
    MapSign(usize),
    MapZone,
    ArmorBox,
    Armor,
    Clock,
    HintBox,
    Hint,
    Status,
    PopUp,
    PopUpText,
    MessageBox,
    Message,
    Countdown,
    Follow,
    FollowMark,
    Arrow,
    Scope,
    Curtain,
    Town,
}

#[derive(Resource)]
pub(crate) struct HudPictures {
    lit: Handle<Image>,
    unlit: Handle<Image>,
    speed: Vec<Handle<Image>>,
    weapons: Vec<Handle<Image>>,
    pop_up: Vec<Handle<Image>>,
    countdown: Vec<Handle<Image>>,
}

fn at(right: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Val::Px(right),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}

pub fn setup_hud(mut commands: Commands, assets: Res<AssetServer>, touch: Res<crate::pad::touch::Touch>) {
    let picture = |name: String| -> Handle<Image> { assets.load(format!("textures/{name}.png")) };
    let pictures = HudPictures {
        lit: picture("s_sprite6464_0".into()),
        unlit: picture("s_sprite6465_0".into()),
        speed: (0..16).map(|i| picture(format!("s_sprite5117_{i}"))).collect(),
        // In the order of `WeaponKind::id`, the empty hand first.
        weapons: std::iter::once("s_HUD_Weapons_0".to_string())
            .chain(WeaponKind::ALL.map(WeaponKind::icon))
            .map(picture)
            .collect(),
        pop_up: (0..4).map(|i| picture(format!("s_sprite5141_{i}"))).collect(),
        countdown: (0..6).map(|i| picture(format!("s_spr_321go_{i}"))).collect(),
    };
    let text = |size: f32, colour: Color| {
        (
            Text::default(),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
            TextShadow {
                offset: Vec2::splat(1.0),
                color: Color::BLACK,
            },
        )
    };
    let edge = 18.0;
    let green = Color::srgb(0.45, 0.85, 0.45);
    let pale = Color::srgb(1.0, 0.96, 0.80);

    // Money, health, wanted level.
    commands.spawn((HudPart::Money, text(17.0, green), Node {
        width: Val::Auto,
        ..at(edge, 12.0, 0.0, 22.0)
    }));
    commands
        .spawn((HudPart::HealthBox, at(edge, 36.0, 102.0, 13.0), BackgroundColor(Color::BLACK)))
        .with_child((
            HudPart::Health,
            at(1.0, 1.0, 100.0, 11.0),
            BackgroundColor(Color::srgb(0.75, 0.10, 0.10)),
        ));
    commands
        .spawn((HudPart::ArmorBox, at(edge, 50.0, 102.0, 6.0), BackgroundColor(Color::BLACK)))
        .with_child((
            HudPart::Armor,
            at(1.0, 1.0, 100.0, 4.0),
            BackgroundColor(Color::srgb(0.25, 0.45, 0.95)),
        ));
    commands.spawn((HudPart::Clock, text(12.0, pale), Node {
        width: Val::Auto,
        ..at(edge + 72.0, 16.0, 0.0, 18.0)
    }));
    for star in 0..STARS {
        let right = edge + star as f32 * 18.5;
        commands.spawn((
            HudPart::Star(star),
            ImageNode::new(pictures.unlit.clone()),
            at(right, 59.0, 18.0, 18.0),
        ));
    }

    // Left of those: the gun, or the instruments of the car.
    let column = edge + 112.0;
    commands.spawn((
        HudPart::WeaponIcon,
        ImageNode::new(pictures.weapons[1].clone()),
        at(column, 8.0, 100.0, 60.0),
    ));
    commands.spawn((HudPart::Ammo, text(14.0, pale), Node {
        width: Val::Auto,
        ..at(column + 4.0, 62.0, 0.0, 18.0)
    }));
    commands.spawn((
        HudPart::Speedometer,
        ImageNode::new(pictures.speed[0].clone()),
        at(column, 10.0, 100.0, 40.0),
    ));
    commands
        .spawn((HudPart::CarName, at(column, 52.0, 102.0, 8.0), BackgroundColor(Color::BLACK)))
        .with_children(|car| {
            car.spawn((
                HudPart::Damage,
                at(1.0, 1.0, 100.0, 6.0),
                BackgroundColor(Color::srgb(0.85, 0.60, 0.15)),
            ));
        });

    commands.spawn((HudPart::Crosshair, ImageNode::new(picture("s_sprite13_0".into())), Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(50.0),
        top: Val::Percent(50.0),
        width: Val::Px(19.0),
        height: Val::Px(19.0),
        margin: UiRect {
            left: Val::Px(-9.5),
            top: Val::Px(-9.5),
            ..default()
        },
        ..default()
    }));
    // Buttons are at the bottom of a phone's screen.
    let [left, top, bottom] = if touch.on {
        let beside = MAP_ABOVE_THUMB.x + MAP_SIZE + 14.0;
        [Val::Px(beside), Val::Px(MAP_ABOVE_THUMB.y + MAP_SIZE - 18.0), Val::Auto]
    } else {
        [Val::Px(MAP_LEFT + MAP_SIZE + 14.0), Val::Auto, Val::Px(14.0)]
    };
    commands.spawn((HudPart::Prompt, text(13.0, pale), ZIndex(10), Node {
        position_type: PositionType::Absolute,
        left,
        top,
        bottom,
        ..default()
    }));
    commands.spawn((FpsText, text(12.0, Color::WHITE), Visibility::Hidden, Node {
        position_type: PositionType::Absolute,
        left: Val::Px(310.0),
        top: Val::Px(10.0),
        ..default()
    }));
    commands.spawn((HudPart::Pain, ZIndex(-1), BackgroundColor(Color::NONE), Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    }));
    setup_notices(&mut commands, &picture, &pictures);

    setup_minimap(&mut commands, &picture, touch.on);
    commands.insert_resource(pictures);
}

/// The map in the corner: a piece of the town's picture in a white frame, with
/// north at the top and the player in the middle.
fn setup_minimap(commands: &mut Commands, picture: &dyn Fn(String) -> Handle<Image>, on_phone: bool) {
    let spot = |left: f32, top: f32, width: f32, height: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    };
    let sprite = |name: &str| ImageNode::new(picture(name.into()));
    let middle = MAP_SIZE / 2.0;
    let frame = if on_phone {
        spot(MAP_ABOVE_THUMB.x, MAP_ABOVE_THUMB.y, MAP_SIZE, MAP_SIZE)
    } else {
        Node {
            top: Val::Auto,
            bottom: Val::Px(MAP_BOTTOM),
            ..spot(MAP_LEFT, 0.0, MAP_SIZE, MAP_SIZE)
        }
    };
    commands.spawn((HudPart::Town, frame)).with_children(|town| {
        town.spawn((
            BackgroundColor(Color::srgb(0.06, 0.08, 0.09)),
            Node {
                overflow: Overflow::clip(),
                ..spot(0.0, 0.0, MAP_SIZE, MAP_SIZE)
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                HudPart::Map,
                sprite("s_sprMinimap_0"),
                spot(0.0, 0.0, MAP_PICTURE.x, MAP_PICTURE.y),
            ))
            .with_children(|map| {
                // Far off to the left, where the town's picture has long ended.
                let [low, high] = island::ON_THE_MAP.map(|at| on_picture(island::MIDDLE + at));
                map.spawn((sprite(island::MAP_PICTURE), spot(low.x, low.y, high.x - low.x, high.y - low.y)));
            });
            panel.spawn((
                HudPart::MapZone,
                Node { border: UiRect::all(Val::Px(1.5)), ..spot(0.0, 0.0, 4.0, 4.0) },
                BorderColor::all(Color::srgb(0.3, 0.6, 1.0)),
                BackgroundColor(Color::srgba(0.1, 0.35, 1.0, 0.25)),
            ));
            for index in 0..BEACON_DOTS {
                panel.spawn((
                    HudPart::MapBeacon(index),
                    spot(0.0, 0.0, 4.0, 4.0),
                    BackgroundColor(Color::WHITE),
                ));
            }
            for index in 0..MAP_DOTS {
                panel.spawn((
                    HudPart::MapDot(index),
                    spot(0.0, 0.0, 4.0, 4.0),
                    BackgroundColor(Color::WHITE),
                ));
            }
            for index in 0..SIGNS {
                panel.spawn((
                    HudPart::MapSign(index),
                    sprite("s_sprite6551_0"),
                    spot(0.0, 0.0, SIGN, SIGN),
                ));
            }
            panel.spawn((HudPart::MapMission, sprite("s_sprite6589_0"), spot(0.0, 0.0, 9.0, 9.0)));
            panel.spawn((
                HudPart::MapArrow,
                sprite("s_sprite6586_0"),
                spot(middle - 4.0, middle - 3.5, 8.0, 7.0),
            ));
        });
        // Frame and N lie over all that moves.
        town.spawn((
            Node {
                border: UiRect::all(Val::Px(1.0)),
                ..spot(0.0, 0.0, MAP_SIZE, MAP_SIZE)
            },
            BorderColor::all(Color::WHITE),
        ));
        town.spawn((sprite("s_sprite6587_0"), spot(middle - 6.0, -2.0, 12.0, 12.0)));
    });
}

/// Everything missions, races and achievements put on the screen.
fn setup_notices(
    commands: &mut Commands,
    picture: &dyn Fn(String) -> Handle<Image>,
    pictures: &HudPictures,
) {
    let words = |size: f32, colour: Color| {
        (
            Text::default(),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
            TextShadow {
                offset: Vec2::splat(1.0),
                color: Color::BLACK,
            },
        )
    };
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    // A strip across the screen that keeps what is in it in the middle.
    let strip = |top: f32| Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        top: Val::Px(top),
        justify_content: JustifyContent::Center,
        ..default()
    };
    let sized = |width: f32, height: f32| Node {
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    };

    commands
        .spawn((
            HudPart::HintBox,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.0),
                top: Val::Px(8.0),
                max_width: Val::Px(290.0),
                padding: UiRect::all(Val::Px(7.0)),
                ..default()
            },
        ))
        .with_child((HudPart::Hint, words(12.5, Color::WHITE)));
    commands.spawn(strip(66.0)).with_child((
        HudPart::Status,
        words(13.0, Color::WHITE),
    ));
    commands.spawn(strip(118.0)).with_children(|strip| {
        strip
            .spawn((
                HudPart::MessageBox,
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                Node { max_width: Val::Px(440.0), padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)), ..default() },
            ))
            .with_child((HudPart::Message, words(13.0, Color::srgb(1.0, 0.85, 0.4))));
    });
    commands.spawn(strip(92.0)).with_children(|strip| {
        strip
            .spawn((
                HudPart::Follow,
                ImageNode::new(picture("s_sprite6556_0".into())),
                sized(202.0, 17.0),
            ))
            .with_child((
                HudPart::FollowMark,
                ImageNode::new(picture("s_sprite6557_0".into())),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(-6.0),
                    ..sized(13.0, 7.0)
                },
            ));
    });
    commands.spawn(strip(200.0)).with_child((
        HudPart::Countdown,
        ImageNode::new(pictures.countdown[1].clone()),
        sized(97.0, 63.0),
    ));
    commands.spawn(strip(318.0)).with_children(|strip| {
        strip
            .spawn((
                HudPart::PopUp,
                ImageNode::new(pictures.pop_up[0].clone()),
                sized(230.0, 48.0),
            ))
            .with_child((
                HudPart::PopUpText,
                words(11.0, Color::srgb(1.0, 1.0, 0.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(58.0),
                    top: Val::Px(24.0),
                    ..default()
                },
            ));
    });
    // The arrow sits at the right end of its picture and turns about the middle.
    commands.spawn((
        HudPart::Arrow,
        ImageNode::new(picture("s_sprite6521_0".into())).with_color(Color::srgb(1.0, 0.25, 0.2)),
        UiTransform::default(),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            margin: UiRect {
                left: Val::Px(-120.0),
                top: Val::Px(-16.0),
                ..default()
            },
            ..sized(240.0, 32.0)
        },
    ));
    commands
        .spawn((HudPart::Scope, ZIndex(-1), Node {
            justify_content: JustifyContent::Center,
            ..whole.clone()
        }))
        .with_children(|scope| {
            // The picture is as high as the screen; black fills the sides.
            let side = || {
                (
                    BackgroundColor(Color::BLACK),
                    Node {
                        flex_grow: 1.0,
                        height: Val::Percent(100.0),
                        ..default()
                    },
                )
            };
            scope.spawn(side());
            scope.spawn((
                ImageNode::new(picture("s_sprSnip_0".into())),
                Node {
                    flex_shrink: 0.0,
                    ..sized(640.0, 480.0)
                },
            ));
            scope.spawn(side());
        });
    commands.spawn((HudPart::Curtain, ZIndex(15), BackgroundColor(Color::NONE), whole));
}

/// How large the picture is that HUD and menus are drawn on.
pub fn screen(window: &Window) -> Vec2 {
    #[cfg(feature = "vr")]
    if crate::in_headset() {
        return crate::vr::panel::SIZE.as_vec2();
    }
    window.size()
}

/// The original's screen always fills the height of the window.
pub fn scale_hud(
    dialogs: Res<Dialogs>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
) {
    if let Ok(window) = windows.single() {
        let size = screen(window);
        let mut fit = size.y / SCREEN_HEIGHT;
        if dialogs.menu_open() {
            // All of the menu has to be there, in a narrow window too.
            fit = fit.min(size.x / crate::menu::SIZE.x);
        }
        let fit = fit.max(0.5);
        if scale.0 != fit {
            scale.0 = fit;
        }
    }
}

/// The pixel of the map picture that shows a place in the town.
fn on_picture(position: Vec2) -> Vec2 {
    match City::at(position) {
        City::Seaside => position / MAP_SCALE + MAP_CORNER,
        City::Torina => (position - TORINA_CORNER) / MAP_SCALE + TORINA_MAP_CORNER,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_hud(
    (crime, escape, shop, intro, settings): (
        Res<Crime>,
        Res<crate::escape::Escape>,
        Res<PaintShop>,
        Res<Intro>,
        Res<Settings>,
    ),
    (notices, beacons): (Res<Notices>, Res<Beacons>),
    (clock, place, camera): (Res<Clock>, Res<Place>, Res<CameraRig>),
    (assets, mut in_torina): (Res<AssetServer>, Local<bool>),
    (driving, arcade, triumph, wardrobe): (
        Res<DrivingState>,
        Res<crate::arcade::Arcade>,
        Res<Triumph>,
        Res<crate::wardrobe::Wardrobe>,
    ),
    player: Res<PlayerState>,
    weapons: Res<WeaponState>,
    pictures: Res<HudPictures>,
    vehicles: Query<&Vehicle>,
    (peds, friends): (Query<&Ped, With<Stepped>>, Query<&crate::companions::Companion>),
    mut parts: Query<(
        &HudPart,
        &mut Node,
        &mut Visibility,
        Option<&mut Text>,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
        Option<&mut UiTransform>,
    )>,
) {
    let in_car = driving.active.is_some();
    let gun = weapons.loaded().filter(|_| !in_car && crime.alive());
    let corner = on_picture(player.position()) - MAP_SIZE / 2.0;
    let on_map = |position: Vec2| on_picture(position) - corner;
    // Marks of what lies further away wait at the edge of the map.
    let edge = |position: Vec2, margin: f32| {
        on_map(position).clamp(Vec2::splat(margin), Vec2::splat(MAP_SIZE - margin))
    };
    let mut hunters: Vec<(Vec2, Color)> = Vec::new();
    let red = Color::srgb(1.0, 0.15, 0.1);
    hunters.extend(notices.enemies.iter().map(|at| (*at, red)));
    let angry = peds.iter().filter(|ped| ped.alive() && ped.has_grudge() && !ped.on_post());
    hunters.extend(angry.map(|ped| (ped.position, red)));
    let green = Color::srgb(0.25, 1.0, 0.35);
    let around = friends.iter().filter(|friend| friend.on_the_street());
    hunters.extend(around.map(|friend| (friend.position, green)));
    let guards = peds.iter().filter(|ped| ped.alive() && ped.is_companion() && !ped.indoors());
    hunters.extend(guards.map(|guard| (guard.position, green)));
    if crime.wanted > 0 {
        let blue = Color::srgb(0.2, 0.35, 1.0);
        hunters.extend(pursuers(vehicles.iter(), peds.iter()).into_iter().map(|at| (at, blue)));
    }

    let signs: Vec<(&str, Vec2)> = beacons
        .list()
        .iter()
        .filter_map(|beacon| Some((beacon.glow.sign()?, beacon.at)))
        .filter(|(_, at)| at.distance(player.position()) < SIGNS_FROM)
        .collect();

    for (part, mut laid_out, mut visibility, text, image, background, turn) in &mut parts {
        let mut visible = true;
        // Whatever is touched is laid out anew, and everything around it.
        let mut node = laid_out.clone();
        let say = |message: String| {
            if let Some(mut text) = text {
                if **text != message {
                    **text = message;
                }
            }
        };
        let show = |image: Option<Mut<ImageNode>>, picture: &Handle<Image>| {
            if let Some(mut image) = image {
                if image.image != *picture {
                    image.image = picture.clone();
                }
            }
        };
        match part {
            HudPart::Star(number) => {
                let lit = *number < crime.wanted && !escape.blinks();
                show(image, if lit { &pictures.lit } else { &pictures.unlit });
            }
            HudPart::Money => say(format!("${}", crime.money.saturating_sub(triumph.uncounted()))),
            HudPart::Health => {
                node.width = Val::Px(crime.health / FULL_HEALTH * 100.0);
            }
            HudPart::HealthBox => {}
            HudPart::Damage => node.width = Val::Px(driving.health.clamp(0.0, 100.0)),
            HudPart::CarName => visible = in_car,
            HudPart::Speedometer => {
                visible = in_car;
                let frame = (driving.speed / 1.5) as usize;
                show(image, &pictures.speed[frame.min(pictures.speed.len() - 1)]);
            }
            HudPart::WeaponIcon => match gun {
                Some((kind, _)) => show(image, &pictures.weapons[kind.id()]),
                None => visible = false,
            },
            HudPart::Ammo => {
                visible = gun.is_some();
                // The hook always comes back; there is nothing to count.
                say(match gun {
                    Some((kind, ammo)) if kind != WeaponKind::Grappler => ammo.to_string(),
                    _ => String::new(),
                });
            }
            HudPart::Crosshair => {
                let tank = driving.active_name == Some(TANK.name);
                visible = tank || gun.is_some() && weapons.aiming() && !camera.scoped && camera.hand.is_none();
                // `draw_sprite(13, 320, 190, -1)` for the gun of the tank.
                node.top = Val::Percent(if tank { 100.0 * 190.0 / SCREEN_HEIGHT } else { 50.0 });
            }
            HudPart::Prompt => say(settings.fill(&prompt(&driving, &shop, &notices))),
            HudPart::Pain => {
                if let Some(mut background) = background {
                    // Red all over while the player lies there, with a pulse.
                    let beat = (crime.steps_left() as f32 * 0.21).sin() * 0.08;
                    let alpha = if crime.is_down() { 0.3 + beat } else { crime.pain * 0.4 };
                    background.0 = Color::srgba(0.7, 0.0, 0.0, alpha);
                }
            }
            HudPart::Map => {
                (node.left, node.top) = (Val::Px(-corner.x), Val::Px(-corner.y));
                if City::at(player.position()) == City::Torina && !*in_torina {
                    *in_torina = true;
                    (node.width, node.height) =
                        (Val::Px(TORINA_PICTURE.x), Val::Px(TORINA_PICTURE.y));
                    if let Some(mut image) = image {
                        image.image = assets.load(format!("textures/{TORINA_MAP}.png"));
                    }
                }
            }
            HudPart::MapArrow => {
                if let Some(mut turn) = turn {
                    turn.rotation = Rot2::degrees(-heading(&player, &driving, &vehicles));
                }
            }
            HudPart::MapMission => {
                let begins = |beacon: &&Beacon| matches!(beacon.glow, Glow::Purple(_));
                match beacons.list().iter().find(begins) {
                    Some(beacon) => {
                        let spot = edge(beacon.at, 5.5) - 4.5;
                        (node.left, node.top) = (Val::Px(spot.x), Val::Px(spot.y));
                    }
                    None => visible = false,
                }
            }
            HudPart::MapDot(index) => match hunters.get(*index) {
                Some((position, colour)) => {
                    let spot = on_map(*position) - 2.0;
                    (node.left, node.top) = (Val::Px(spot.x), Val::Px(spot.y));
                    if let Some(mut background) = background {
                        background.set_if_neq(BackgroundColor(*colour));
                    }
                }
                None => visible = false,
            },
            HudPart::MapBeacon(index) => match beacons.list().get(*index) {
                Some(beacon) => {
                    let spot = edge(beacon.at, 3.0);
                    (node.left, node.top) = (Val::Px(spot.x - 2.0), Val::Px(spot.y - 2.0));
                    let aimed = beacons.target == Some(beacon.at);
                    // Doors and shops show only when they are near, and
                    // missions have a mark of their own.
                    visible = match beacon.glow {
                        Glow::Purple(_) => false,
                        glow if glow.sign().is_some() => false,
                        Glow::Yellow | Glow::ForSale => aimed || spot == on_map(beacon.at),
                        _ => true,
                    };
                    let [r, g, b] = beacon.glow.colour();
                    if let Some(mut background) = background {
                        background.set_if_neq(BackgroundColor(Color::srgb_u8(r, g, b)));
                    }
                }
                None => visible = false,
            },
            HudPart::MapSign(index) => match signs.get(*index) {
                Some((name, at)) => {
                    let spot = edge(*at, SIGN / 2.0 + 1.0) - SIGN / 2.0;
                    (node.left, node.top) = (Val::Px(spot.x), Val::Px(spot.y));
                    show(image, &assets.load(format!("textures/{name}.png")));
                }
                None => visible = false,
            },
            HudPart::MapZone => match notices.zone {
                Some((at, half)) => {
                    let (spot, wide) = (on_map(at - half), half * 2.0 / MAP_SCALE);
                    (node.left, node.top) = (Val::Px(spot.x), Val::Px(spot.y));
                    (node.width, node.height) = (Val::Px(wide), Val::Px(wide));
                }
                None => visible = false,
            },
            HudPart::Town => visible = !place.indoors(),
            HudPart::ArmorBox => visible = crime.armor > 0.0,
            HudPart::Armor => node.width = Val::Px(crime.armor / FULL_HEALTH * 100.0),
            HudPart::Clock => say(format!("{:02}:{:02}", clock.hours, clock.minutes)),
            HudPart::HintBox => visible = !notices.hint.is_empty(),
            HudPart::Hint => say(settings.fill(&notices.hint)),
            HudPart::Status => say(notices.status.clone()),
            HudPart::PopUp => match notices.pop_ups.front() {
                Some((steps, _)) => {
                    let frame = ((POP_UP_STEPS - steps) as f32 * 0.3) as usize;
                    show(image, &pictures.pop_up[frame % pictures.pop_up.len()]);
                }
                None => visible = false,
            },
            HudPart::MessageBox => visible = !notices.messages.is_empty(),
            HudPart::Message => {
                say(notices.messages.front().map_or(String::new(), |(_, text)| text.clone()));
            }
            HudPart::PopUpText => {
                say(notices.pop_ups.front().map_or(String::new(), |(_, text)| text.clone()));
            }
            HudPart::Countdown => match notices.countdown {
                Some(frame) => {
                    show(image, &pictures.countdown[frame.min(pictures.countdown.len() - 1)]);
                }
                None => visible = false,
            },
            HudPart::Follow => visible = notices.closeness.is_some(),
            HudPart::FollowMark => {
                // `sprite6557` is drawn at `closedist`, and the bar around 320.
                let mark = notices.closeness.unwrap_or(320.0).clamp(220.0, 415.0);
                node.left = Val::Px(mark - 320.0 + 101.0 - 6.5);
            }
            HudPart::Arrow => match beacons.target.filter(|_| !place.indoors()) {
                Some(target) if target.distance(player.position()) > 60.0 => {
                    let way = vector_direction(target - player.position());
                    // Up on the screen is where the camera looks.
                    let angle = turn_between(camera.yaw, way) + 90.0;
                    if let Some(mut turn) = turn {
                        turn.rotation = Rot2::degrees(-angle);
                    }
                }
                _ => visible = false,
            },
            HudPart::Scope => visible = camera.scoped,
            HudPart::Curtain => {
                if let Some(mut background) = background {
                    background.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(place.fade)));
                }
            }
        }
        laid_out.set_if_neq(node);
        // While the player is dead, the screen belongs to `wasted.rs`, and
        // while they play at the arcade machine to `arcade.rs`; so it does to
        // `wardrobe.rs` in front of the mirror.
        let there = crime.alive() || crime.is_down();
        visible &= (there && intro.is_over() && !arcade.open() && !wardrobe.open()) || matches!(part, HudPart::Curtain);
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// `global.showfps`
#[derive(Component)]
pub(crate) struct FpsText;

pub fn show_fps(
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    mut counted: Local<(f32, u32)>,
    mut texts: Query<(&mut Text, &mut Visibility), With<FpsText>>,
) {
    let Ok((mut text, mut visibility)) = texts.single_mut() else {
        return;
    };
    visibility.set_if_neq(if settings.show_fps {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    counted.0 += time.delta_secs();
    counted.1 += 1;
    if counted.0 >= 0.5 {
        **text = format!("FPS: {:.0}", counted.1 as f32 / counted.0);
        *counted = (0.0, 0);
    }
}

fn prompt(driving: &DrivingState, shop: &PaintShop, notices: &Notices) -> String {
    if !notices.offer.is_empty() {
        notices.offer.clone()
    } else if let Some(offer) = &shop.offer {
        offer.clone()
    } else if let Some(name) = driving.active_name {
        name.to_ascii_uppercase()
    } else if let Some(name) = driving.nearby_name {
        format!("{{enter}}  {}", name.to_ascii_uppercase())
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_messages_take_turns() {
        let mut notices = Notices::default();
        for n in 0..10 {
            notices.message(format!("line {n}"));
        }
        assert_eq!(notices.messages.len(), WAITING_MESSAGES, "a flood of messages is cut short");
        for _ in 0..MESSAGE_STEPS {
            notices.step();
        }
        assert_eq!(notices.messages.front().unwrap().1, "line 1");
        assert_eq!(notices.messages.front().unwrap().0, MESSAGE_STEPS, "the next waits its whole turn");
    }

    #[test]
    fn who_drives_on_a_street_is_on_a_street_of_the_map() {
        let file = crate::modelfmt::asset_root().join("textures/s_sprMinimap_0.png");
        let picture = image::open(file).unwrap().to_rgb8();
        assert_eq!(MAP_PICTURE, Vec2::new(picture.width() as f32, picture.height() as f32));
        let share = crate::roads::share_on_asphalt(City::Seaside, |position| {
            let at = on_picture(position);
            picture.get_pixel(at.x as u32, at.y as u32).0 == [115, 115, 107]
        });
        assert!(share > 0.9, "{share}");

        let file = crate::modelfmt::asset_root().join(format!("textures/{TORINA_MAP}.png"));
        let picture = image::open(file).unwrap().to_rgb8();
        assert_eq!(TORINA_PICTURE, Vec2::new(picture.width() as f32, picture.height() as f32));
        let share = crate::roads::share_on_asphalt(City::Torina, |position| {
            let at = on_picture(position);
            let [r, g, b] = picture.get_pixel(at.x as u32, at.y as u32).0.map(i32::from);
            r.max(g).max(b) - r.min(g).min(b) < 25 && (60..150).contains(&((r + g + b) / 3))
        });
        assert!(share > 0.9, "{share}");
    }
}
