//! The big map of the town on the M key: the original's room `mapmakerfake`.
//! The picture is put together from its tiles, one pixel for 9 room pixels.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::ui::UiTransform;

use crate::audio::{GameAudio, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::cities::{City, TORINA_CORNER};
use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::interiors::{in_town, Place};
use crate::intro::Intro;
use crate::island;
use crate::jobs;
use crate::pad::Pad;
use crate::player::PlayerState;
use crate::progress::{Progress, HOUSES};
use crate::settings::Settings;
use crate::steps::Presses;
use crate::vehicles::{DrivingState, Vehicle};

const PICTURE: Vec2 = Vec2::new(1500.0, 1300.0);
const SCALE: f32 = 9.0;
/// Where the room's corner is on the picture. The original says 105, 105,
/// which puts everybody next to the road.
const CORNER: Vec2 = Vec2::new(100.0, 105.0);
const ICON: f32 = 13.0;
/// How far west of the picture the map goes on, over the sea to the vacation
/// island; and where a sign on the coast points to it.
const OPEN_SEA: f32 = 950.0;
const ISLAND_SIGN: Vec2 = Vec2::new(20.0, 805.0);
const MOUSE_SPEED: f32 = 0.6;
const KEY_SPEED: f32 = 320.0;

/// Sprite and place on the picture, as in the original's room.
const ICONS: [(&str, f32, f32); 14] = [
    ("s_sprite6505_0", 752.0, 448.0),
    ("s_sprite6505_0", 744.0, 832.0),
    ("s_sprite6509_0", 1008.0, 624.0),
    ("s_sprite6519_0", 448.0, 840.0),
    ("s_sprite6519_0", 880.0, 312.0),
    ("s_sprite6524_0", 800.0, 256.0),
    ("s_sprite6524_0", 928.0, 800.0),
    ("s_sprite6551_0", 584.0, 360.0),
    ("s_sprite6572_0", 384.0, 364.0),
    ("s_sprite6590_0", 496.0, 272.0),
    ("s_sprite6601_0", 880.0, 872.0),
    // Not in the original: Gang Mayhem, `mayhem.rs`.
    (MAYHEM, 255.6, 249.4),
    (MAYHEM, 738.9, 527.2),
    (MAYHEM, 626.2, 640.1),
];
/// In the order of `Progress::houses`.
const HOUSE_ICONS: [Vec2; HOUSES] = [
    Vec2::new(608.0, 1008.0),
    Vec2::new(496.0, 448.0),
    Vec2::new(528.0, 824.0),
];
/// Torina City's doors in its room, as `places.tsv` has them: the house where
/// the bus stops, the second house, and Weapon-Nation.
const TORINA_HOME: Vec2 = Vec2::new(7912.0, 3312.0);
const TORINA_HOUSE: Vec2 = Vec2::new(3000.0, 3088.0);
const TORINA_SHOP: Vec2 = Vec2::new(6904.0, 1336.0);
const GUN_SHOP: &str = "s_sprite6505_0";
const LOCKED: &str = "s_sprite6510_0";
const OWNED: &str = "s_sprite6511_0";
const MISSION: &str = "s_sprite6539_0";
const RACE: &str = "s_sprite6551_0";
const THEFT: &str = "s_sprite6601_0";
const MAYHEM: &str = "mayhem_sign";
const LEGEND: [(&str, &str); 14] = [
    ("s_sprite6502_0", "Player position"),
    (OWNED, "Safehouse"),
    (LOCKED, "Locked safehouse"),
    ("s_sprite6524_0", "Burgers World"),
    ("s_sprite6505_0", "Weapon-Nation"),
    ("s_sprite6519_0", "PaintJobs"),
    ("s_sprite6509_0", "Hospital"),
    (MISSION, "Mission"),
    (RACE, "Race"),
    ("s_sprite6572_0", "Car Shop"),
    ("s_sprite6590_0", "@NLINEspot"),
    (THEFT, "Car Theft Job"),
    (MAYHEM, "Gang Mayhem"),
    (island::MAP_PICTURE, "Island, far west"),
];

const TORINA_LEGEND: [(&str, &str); 6] = [
    ("s_sprite6502_0", "Player position"),
    (OWNED, "Safehouse"),
    (LOCKED, "Locked safehouse"),
    (GUN_SHOP, "Weapon-Nation"),
    (RACE, "Race"),
    (THEFT, "Car Theft Job"),
];

/// The picture of Torina City shows its whole room and nothing else.
const TORINA_PICTURE: Vec2 = Vec2::new(1609.0, 1309.0);
const TORINA_SCALE: f32 = 11.0;

fn on_picture(position: Vec2) -> Vec2 {
    match City::at(position) {
        City::Seaside => position / SCALE + CORNER,
        City::Torina => (position - TORINA_CORNER) / TORINA_SCALE,
    }
}

#[derive(Component)]
pub(crate) enum MapPart {
    Screen,
    Picture,
    Player,
    Mission,
    House(usize),
    /// What there is in Seaside City, and what the signs mean.
    Seaside,
    /// Torina City's second house, which is locked until bought.
    SecondHouse,
    /// What there is in Torina City, and what the signs mean.
    Torina,
    Keys,
}

/// Centre of the view, in pixels of the picture.
#[derive(Resource, Default)]
pub struct MapView(Vec2);

impl MapView {
    pub fn look_at(&mut self, position: Vec2) {
        self.0 = on_picture(position);
    }
}

/// The map opens wherever the player is outdoors and free to look at it.
#[allow(clippy::too_many_arguments)]
pub fn use_map(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (doing, pad): (Res<Doing>, Res<Pad>),
    motion: Res<AccumulatedMouseMotion>,
    time: Res<Time>,
    place: Res<Place>,
    (crime, intro): (Res<Crime>, Res<Intro>),
    player: Res<PlayerState>,
    mut presses: ResMut<Presses>,
    mut dialogs: ResMut<Dialogs>,
    mut view: ResMut<MapView>,
    audio: Res<GameAudio>,
) {
    let pressed = doing.just_pressed(Action::Map);
    if !dialogs.map {
        if pressed && !dialogs.busy() && crime.alive() && intro.is_over() && in_town(place) {
            audio.play(Sfx::MenuPick);
            dialogs.map = true;
            view.look_at(player.position());
        }
        return;
    }
    if pressed || keys.just_pressed(KeyCode::Escape) {
        audio.play(Sfx::MenuLeave);
        dialogs.map = false;
        // This Escape does not open the menu.
        keys.clear_just_pressed(KeyCode::Escape);
        *presses = Presses::default();
        return;
    }
    let held = |a, b| keys.any_pressed([a, b]) as i32 as f32;
    let way = Vec2::new(
        held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft),
        held(KeyCode::KeyS, KeyCode::ArrowDown) - held(KeyCode::KeyW, KeyCode::ArrowUp),
    );
    let stick = (pad.left + pad.right).clamp_length_max(1.0) * Vec2::new(1.0, -1.0);
    let moved = motion.delta * MOUSE_SPEED + (way + stick) * KEY_SPEED * time.delta_secs();
    let (low, high) = match City::at(player.position()) {
        City::Seaside => (Vec2::new(-OPEN_SEA, 0.0), PICTURE),
        City::Torina => (Vec2::ZERO, TORINA_PICTURE),
    };
    view.0 = (view.0 + moved).clamp(low, high);
}

pub fn setup_map(mut commands: Commands, assets: Res<AssetServer>) {
    let picture = |name: &str| ImageNode::new(assets.load(format!("textures/{name}.png")));
    let spot = |left: f32, top: f32, width: f32, height: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    };
    let icon = |at: Vec2| spot(at.x - ICON / 2.0, at.y - ICON / 2.0, ICON, ICON);
    let words = |text: &str| {
        (
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::WHITE),
            TextLayout::no_wrap(),
        )
    };
    let shade = BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5));

    commands
        .spawn((
            MapPart::Screen,
            Visibility::Hidden,
            ZIndex(16),
            BackgroundColor(Color::BLACK),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|screen| {
            // A point in the middle of the screen that the picture hangs on.
            screen
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    ..default()
                })
                .with_children(|middle| {
                    middle
                        .spawn((
                            MapPart::Picture,
                            picture("town_map"),
                            spot(0.0, 0.0, PICTURE.x, PICTURE.y),
                        ))
                        .with_children(|map| {
                            let [low, high] = island::ON_THE_MAP.map(|at| on_picture(island::MIDDLE + at));
                            map.spawn((
                                MapPart::Seaside,
                                picture(island::MAP_PICTURE),
                                spot(low.x, low.y, high.x - low.x, high.y - low.y),
                            ));
                            for (at, text) in [
                                (Vec2::new(low.x + 45.0, high.y + 4.0), "Vacation island"),
                                (ISLAND_SIGN, "<  Vacation island"),
                            ] {
                                map.spawn((MapPart::Seaside, words(text), spot(at.x, at.y, 120.0, 16.0)));
                            }
                            for (name, x, y) in ICONS {
                                map.spawn((MapPart::Seaside, picture(name), icon(Vec2::new(x, y))));
                            }
                            for (house, at) in HOUSE_ICONS.into_iter().enumerate() {
                                map.spawn((MapPart::House(house), picture(LOCKED), icon(at)));
                            }
                            let torina = |at: Vec2| icon(at / TORINA_SCALE);
                            map.spawn((MapPart::Torina, picture(OWNED), torina(TORINA_HOME)));
                            map.spawn((MapPart::Torina, picture(GUN_SHOP), torina(TORINA_SHOP)));
                            let [race, garage] = jobs::torina_s_markers();
                            for (name, at) in [(RACE, race), (THEFT, garage)] {
                                map.spawn((MapPart::Torina, picture(name), torina(at - TORINA_CORNER)));
                            }
                            map.spawn((
                                MapPart::SecondHouse,
                                picture(LOCKED),
                                torina(TORINA_HOUSE),
                            ));
                            map.spawn((MapPart::Mission, picture(MISSION), icon(Vec2::ZERO)));
                            map.spawn((
                                MapPart::Player,
                                picture("s_sprite6502_0"),
                                icon(Vec2::ZERO),
                            ));
                        });
                });
            screen
                .spawn((
                    MapPart::Seaside,
                    shade,
                    spot(0.0, 0.0, 138.0, LEGEND.len() as f32 * 20.0 + 4.0),
                ))
                .with_children(|legend| {
                    for (number, (name, text)) in LEGEND.into_iter().enumerate() {
                        let top = number as f32 * 20.0;
                        legend.spawn((picture(name), icon(Vec2::new(12.0, top + 12.0))));
                        legend.spawn((words(text), spot(25.0, top + 5.0, 110.0, 16.0)));
                    }
                });
            screen
                .spawn((
                    MapPart::Torina,
                    shade,
                    spot(0.0, 0.0, 138.0, TORINA_LEGEND.len() as f32 * 20.0 + 4.0),
                ))
                .with_children(|legend| {
                    for (number, (name, text)) in TORINA_LEGEND.into_iter().enumerate() {
                        let top = number as f32 * 20.0;
                        legend.spawn((picture(name), icon(Vec2::new(12.0, top + 12.0))));
                        legend.spawn((words(text), spot(25.0, top + 5.0, 110.0, 16.0)));
                    }
                });
            screen.spawn((
                shade,
                MapPart::Keys,
                words(""),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(0.0),
                    top: Val::Px(0.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                    ..default()
                },
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_map(
    dialogs: Res<Dialogs>,
    settings: Res<Settings>,
    view: Res<MapView>,
    time: Res<Time>,
    assets: Res<AssetServer>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    vehicles: Query<&Vehicle>,
    beacons: Res<Beacons>,
    progress: Res<Progress>,
    mut parts: Query<(
        &MapPart,
        &mut Node,
        &mut Visibility,
        Option<&mut ImageNode>,
        Option<&mut UiTransform>,
        Option<&mut Text>,
    )>,
) {
    // Where a mission begins, or where the one being played leads.
    let mission = beacons.target.or_else(|| {
        let begins = |glow| matches!(glow, Glow::Purple(_));
        beacons.list().iter().find(|beacon| begins(beacon.glow)).map(|beacon| beacon.at)
    });
    let torina = City::at(player.position()) == City::Torina;
    for (part, mut node, mut visibility, image, turn, text) in &mut parts {
        let mut visible = true;
        let mut put = |at: Vec2| {
            let (left, top) = (Val::Px(at.x), Val::Px(at.y));
            if (node.left, node.top) != (left, top) {
                (node.left, node.top) = (left, top);
            }
        };
        match part {
            MapPart::Screen => {
                visibility.set_if_neq(if dialogs.map {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                });
                continue;
            }
            _ if !dialogs.map => continue,
            MapPart::Keys => {
                let keys = settings.fill("{look} : NAVIGATE        '{map}' : CLOSE MAP");
                if let Some(mut text) = text.filter(|text| ***text != keys) {
                    **text = keys;
                }
            }
            MapPart::Picture => {
                put(-view.0.round());
                if torina && node.width != Val::Px(TORINA_PICTURE.x) {
                    (node.width, node.height) =
                        (Val::Px(TORINA_PICTURE.x), Val::Px(TORINA_PICTURE.y));
                    if let Some(mut image) = image {
                        image.image = assets.load("textures/torina_map.png");
                    }
                }
            }
            MapPart::Seaside => visible = !torina,
            MapPart::Torina => visible = torina,
            MapPart::SecondHouse => {
                visible = torina;
                let name = if progress.second_house { OWNED } else { LOCKED };
                let picture = assets.load(format!("textures/{name}.png"));
                if let Some(mut image) = image {
                    if image.image != picture {
                        image.image = picture;
                    }
                }
            }
            MapPart::Player => {
                put(on_picture(player.position()) - ICON / 2.0);
                let heading = heading(&player, &driving, &vehicles);
                if let Some(mut turn) = turn {
                    turn.rotation = Rot2::degrees(-heading);
                }
            }
            MapPart::Mission => match mission {
                Some(at) => {
                    put(on_picture(at) - ICON / 2.0);
                    // The original's sprite changes pictures twice a second.
                    visible = time.elapsed_secs().fract() < 0.7;
                }
                None => visible = false,
            },
            MapPart::House(_) if torina => visible = false,
            MapPart::House(house) => {
                let name = if progress.houses[*house] { OWNED } else { LOCKED };
                let picture = assets.load(format!("textures/{name}.png"));
                if let Some(mut image) = image {
                    if image.image != picture {
                        image.image = picture;
                    }
                }
            }
        }
        visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Where the player, or what they drive, is facing.
pub fn heading(player: &PlayerState, driving: &DrivingState, vehicles: &Query<&Vehicle>) -> f32 {
    driving
        .active
        .and_then(|active| vehicles.get(active).ok())
        .map_or(player.dir, |vehicle| vehicle.motion.heading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streets_of_the_map_are_the_streets_of_the_town() {
        let file = crate::modelfmt::asset_root().join("textures/town_map.png");
        let picture = image::open(file).unwrap().to_rgb8();
        assert_eq!(PICTURE, Vec2::new(picture.width() as f32, picture.height() as f32));
        // Asphalt is a grey of medium brightness.
        let share = crate::roads::share_on_asphalt(City::Seaside, |position| {
            let at = on_picture(position);
            let [r, g, b] = picture.get_pixel(at.x as u32, at.y as u32).0.map(i32::from);
            let (low, high) = (r.min(g).min(b), r.max(g).max(b));
            high - low < 25 && (80..140).contains(&((r + g + b) / 3))
        });
        assert!(share > 0.9, "{share}");

        let file = crate::modelfmt::asset_root().join("textures/torina_map.png");
        let size = image::image_dimensions(file).unwrap();
        assert_eq!(TORINA_PICTURE, Vec2::new(size.0 as f32, size.1 as f32));
    }

    #[test]
    fn gang_mayhem_is_where_its_markers_are() {
        let signs = ICONS.iter().filter(|(name, ..)| *name == MAYHEM);
        let mut count = 0;
        for ((_, x, y), at) in signs.zip(crate::mayhem::markers()) {
            assert!(Vec2::new(*x, *y).distance(on_picture(at)) < 1.0, "{}", on_picture(at));
            count += 1;
        }
        assert_eq!(count, 3);
        for name in [RACE, THEFT, MAYHEM] {
            assert!(crate::modelfmt::asset_root().join(format!("textures/{name}.png")).is_file());
        }
    }

    #[test]
    fn the_signs_of_torina_stand_at_its_doors() {
        let town = crate::torina::Town::read().unwrap();
        let door = |room: &str| {
            town.doors.iter().find(|door| door.room == room).unwrap().at - TORINA_CORNER
        };
        assert_eq!(door("home"), TORINA_HOME);
        assert_eq!(door("house2"), TORINA_HOUSE);
        assert_eq!(door("weapons"), TORINA_SHOP);
        for name in [GUN_SHOP, OWNED, LOCKED] {
            let file = crate::modelfmt::asset_root().join(format!("textures/{name}.png"));
            assert!(file.is_file(), "{name}");
        }
    }
}
