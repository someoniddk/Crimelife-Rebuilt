//! Buildings to walk into: the gun shops, Burgers World, @NLINEspot and the
//! three houses, all built from what the original draws in their rooms. They
//! lie far east of the town, and the town stands still while one is inside.

use bevy::prelude::*;
use std::collections::HashMap;

use crate::achievements::{self, Achievement};
use crate::actors::{roam, spawn_actor, Role};
use crate::audio::{GameAudio, Line, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::clock::Clock;
use crate::crime::{Crime, FULL_HEALTH};
use crate::dialog::{close, Choice, Dialogs, Menu, MenuKind, Question, Row};
use crate::hud::Notices;
use crate::library::Library;
use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy, ModelCache};
use crate::physics::direction_vector;
use crate::player::{CameraRig, Player, PlayerState};
use crate::menu::MainMenu;
use crate::progress::{Progress, SaveGame, HOUSES};
use crate::steps::{Presses, Stepped};
use crate::textures::Tiles;
use crate::vehicles::{self, spawn_vehicle, DrivingState, VehicleSpec};
use crate::weapons::{WeaponKind, WeaponState};
use crate::world::{CollisionWorld, RoomPlan, INDOORS};

struct Plan {
    /// Number of the room in the original, and name of its file here.
    number: u32,
    start: [f32; 2],
    exit: [f32; 2],
}

const fn room(number: u32, start: [f32; 2], exit: [f32; 2]) -> Plan {
    Plan {
        number,
        start,
        exit,
    }
}

const GUN_SHOP: usize = 3;
const BURGERS: usize = 4;
const ONLINE: usize = 5;
/// The houses come first, in the order of `Progress::houses`.
const ROOMS: [Plan; 6] = [
    room(790, [336.0, 64.0], [336.0, 40.0]),
    room(944, [336.0, 64.0], [336.0, 40.0]),
    room(947, [352.0, 128.0], [352.0, 104.0]),
    room(943, [400.0, 64.0], [400.0, 40.0]),
    room(946, [320.0, 56.0], [320.0, 40.0]),
    room(950, [320.0, 56.0], [320.0, 40.0]),
];

struct House {
    price: u32,
    save: [f32; 2],
    wardrobe: [f32; 2],
}

const HOUSE: [House; HOUSES] = [
    House {
        price: 9700,
        save: [256.0, 384.0],
        wardrobe: [416.0, 256.0],
    },
    House {
        price: 10_100,
        save: [256.0, 272.0],
        wardrobe: [212.0, 132.0],
    },
    House {
        price: 0,
        save: [384.0, 336.0],
        wardrobe: [544.0, 272.0],
    },
];

struct Door {
    room: usize,
    at: Vec2,
    /// Where one comes out, relative to the marker, and facing which way.
    out: Vec2,
    facing: f32,
}

const fn door(room: usize, x: f32, y: f32, out: [f32; 2], facing: f32) -> Door {
    Door {
        room,
        at: Vec2::new(x, y),
        out: Vec2::new(out[0], out[1]),
        facing,
    }
}

const DOORS: [Door; 8] = [
    door(0, 4560.0, 8128.0, [0.0, 32.0], 270.0),
    door(1, 3536.0, 3056.0, [-32.0, 0.0], 180.0),
    door(2, 3872.0, 6464.0, [0.0, -32.0], 90.0),
    door(GUN_SHOP, 5760.0, 6632.0, [0.0, 32.0], 270.0),
    door(GUN_SHOP, 5856.0, 3176.0, [0.0, 32.0], 270.0),
    door(BURGERS, 5968.0, 1456.0, [32.0, 0.0], 0.0),
    door(BURGERS, 7376.0, 6256.0, [-32.0, 0.0], 180.0),
    door(ONLINE, 3504.0, 1536.0, [-32.0, 0.0], 180.0),
];

/// Lies under the furniture.
const SHADOW: &str = "s_spr_carshadow_0";

const COUNTER: [f32; 2] = [320.0, 216.0];
const BURGER_PRICE: u32 = 5;
const COMPUTER: [f32; 2] = [360.0, 128.0];

struct Ware {
    name: &'static str,
    at: [f32; 2],
    price: u32,
    /// `None` is the body armour.
    kind: Option<WeaponKind>,
    ammo: u16,
}

const fn ware(
    name: &'static str,
    at: [f32; 2],
    price: u32,
    kind: Option<WeaponKind>,
    ammo: u16,
) -> Ware {
    Ware {
        name,
        at,
        price,
        kind,
        ammo,
    }
}

const WARES: [Ware; 10] = [
    ware("PISTOL", [344.0, 112.0], 200, Some(WeaponKind::Pistol), 50),
    ware("PISTOL WITH SILENCER", [376.0, 112.0], 245, Some(WeaponKind::Mk23), 50),
    ware("UZI", [344.0, 136.0], 600, Some(WeaponKind::Uzi), 100),
    ware("SHOTGUN", [280.0, 128.0], 1300, Some(WeaponKind::Shotgun), 20),
    ware("AK-47", [280.0, 148.0], 4500, Some(WeaponKind::Ak47), 90),
    ware("SNIPER RIFLE", [280.0, 108.0], 6000, Some(WeaponKind::Sniper), 20),
    ware("RPG-7", [280.0, 174.0], 5000, Some(WeaponKind::Rpg), 10),
    ware("GRENADES (+6)", [424.0, 112.0], 220, Some(WeaponKind::Grenade), 6),
    ware("MOLOTOV (+6)", [424.0, 144.0], 200, Some(WeaponKind::Molotov), 6),
    ware("BODY ARMOR", [424.0, 176.0], 240, None, 0),
];
const ARM_LENGTH: f32 = 44.0;

const CAR_SHOP: Vec2 = Vec2::new(2576.0, 2264.0);
/// Bought cars wait here.
const DELIVERY: Vec2 = Vec2::new(2336.0, 2348.0);
const CARS: [(&str, u32, &VehicleSpec); 13] = [
    ("Impala", 6000, &vehicles::LOWRIDER),
    ("Mustang", 6800, &vehicles::MUSTANG),
    ("Mercury", 2000, &vehicles::MERCURY),
    ("Gallardo", 9900, &vehicles::GALLARDO),
    ("R8", 9000, &vehicles::R8),
    ("Golf GTI", 4500, &vehicles::GOLF),
    ("Van", 3500, &vehicles::VAN),
    ("Vespa", 800, &vehicles::VESPA),
    ("MCB-250", 3900, &vehicles::CROSSBIKE),
    ("Hummer H2", 7000, &vehicles::H2),
    ("Smart", 5800, &vehicles::SMART),
    ("SBM-600", 7500, &vehicles::STREET_BIKE),
    ("Dodge Ram 1600", 1600, &vehicles::RAM),
];

/// How many of each piece of clothing there are: torso, legs, headgear.
const CLOTHES: [usize; 3] = [9, 6, 5];
const HEADGEAR: [&str; 5] = ["None", "Cap", "Hat", "Glasses", "Spikes"];

/// The kinds of buildings one can enter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    House,
    GunShop,
    Burgers,
    Online,
}

/// Which building the player is in.
#[derive(Resource, Default)]
pub struct Place {
    inside: Option<Inside>,
    /// 1 right after walking through a door; the picture comes back from black.
    pub fade: f32,
}

#[derive(Clone, Copy)]
struct Inside {
    room: usize,
    back: Vec2,
    facing: f32,
}

impl Place {
    pub fn indoors(&self) -> bool {
        self.inside.is_some()
    }

    pub fn room(&self) -> Option<Room> {
        self.inside.as_ref().map(|inside| match inside.room {
            GUN_SHOP => Room::GunShop,
            BURGERS => Room::Burgers,
            ONLINE => Room::Online,
            _ => Room::House,
        })
    }
}

/// Run condition for everything that only happens outdoors.
pub fn in_town(place: Res<Place>) -> bool {
    !place.indoors()
}

/// North-west corner of a room.
fn corner(room: usize) -> Vec2 {
    Vec2::new(INDOORS + 1500.0 + room as f32 * 4000.0, 4000.0)
}

fn spot(room: usize, at: [f32; 2]) -> Vec2 {
    corner(room) + Vec2::from_array(at)
}

type Batch = (String, [u8; 3], Vec<[f32; 3]>, Vec<[f32; 2]>);

/// Triangles of a room, by texture and colour.
fn read_room(text: &str) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if let ["texture", name, colour, ..] = fields[..] {
            let colour = u32::from_str_radix(colour, 16).unwrap_or(0xff_ff_ff);
            let [_, r, g, b] = colour.to_be_bytes();
            batches.push((name.to_string(), [r, g, b], Vec::new(), Vec::new()));
            continue;
        }
        let Some((_, _, positions, uvs)) = batches.last_mut() else {
            continue;
        };
        for corner in fields {
            let values: Vec<f32> = corner.split(' ').filter_map(|v| v.parse().ok()).collect();
            if let [x, y, z, u, v] = values[..] {
                positions.push(gm_to_bevy([x, y, z]).to_array());
                uvs.push([u, v]);
            }
        }
    }
    batches
}

fn read_plan(room: usize) -> Option<RoomPlan> {
    let path = asset_root().join(format!("interiors/{}.png", ROOMS[room].number));
    match image::open(&path) {
        Ok(image) => {
            let image = image.to_luma8();
            Some(RoomPlan {
                corner: corner(room),
                width: image.width(),
                heights: image.into_raw(),
            })
        }
        Err(error) => {
            warn!("cannot load the floor plan {}: {error}", path.display());
            None
        }
    }
}

pub fn setup_interiors(
    mut commands: Commands,
    mut library: Library,
    mut world: ResMut<CollisionWorld>,
    mut tiles: ResMut<Tiles>,
) {
    for (index, room) in ROOMS.iter().enumerate() {
        let path = asset_root().join(format!("interiors/{}.tsv", room.number));
        let Ok(text) = std::fs::read_to_string(&path) else {
            warn!("cannot load the room {}", path.display());
            continue;
        };
        let at = corner(index);
        for (texture, colour, positions, uvs) in read_room(&text) {
            let indices = (0..positions.len() as u32).collect();
            if uvs.iter().flatten().any(|uv| !(-0.02..1.02).contains(uv)) {
                tiles.0.insert(texture.clone());
            }
            let mesh = library.meshes.add(build_mesh(positions, uvs, indices));
            let material = if texture == SHADOW {
                library.blended(&texture)
            } else {
                library.coloured(&texture, colour)
            };
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_translation(gm_to_bevy([at.x, at.y, 0.0])),
            ));
        }
        if let Some(plan) = read_plan(index) {
            world.add_room(plan);
        }
    }

    for (room, role, at, direction) in [
        (GUN_SHOP, Role::GunDealer, [292.0, 212.0], 50.0),
        (BURGERS, Role::Waitress, [320.0, 248.0], 90.0),
        (ONLINE, Role::WebDealer, [432.0, 64.0], 190.0),
    ] {
        spawn_actor(&mut commands, &mut library, role, spot(room, at), direction);
    }
    for (room, look, at) in [
        (BURGERS, 0, [216.0, 200.0]),
        (BURGERS, 3, [352.0, 200.0]),
        (ONLINE, 1, [224.0, 192.0]),
        (ONLINE, 4, [352.0, 200.0]),
    ] {
        let at = spot(room, at);
        let guest = spawn_actor(&mut commands, &mut library, Role::Guest(look), at, 270.0);
        roam(&mut commands, guest, at, 60.0);
    }
}

/// Walking through doors.
#[allow(clippy::too_many_arguments)]
pub fn use_doors(
    mut place: ResMut<Place>,
    mut beacons: ResMut<Beacons>,
    mut dialogs: ResMut<Dialogs>,
    mut notices: ResMut<Notices>,
    mut progress: ResMut<Progress>,
    mut crime: ResMut<Crime>,
    mut weapons: ResMut<WeaponState>,
    mut camera: ResMut<CameraRig>,
    mut player: ResMut<PlayerState>,
    driving: Res<DrivingState>,
    audio: Res<GameAudio>,
    mut figure: Query<&mut Stepped, With<Player>>,
) {
    place.fade = (place.fade - 0.08).max(0.0);
    let Ok(mut figure) = figure.single_mut() else {
        return;
    };
    let mut go = |player: &mut PlayerState, to: Vec2, facing: f32| {
        player.place(to, facing);
        figure.jump(player.root());
        camera.yaw = facing;
        camera.pitch = -10.0;
        audio.play(Sfx::Door);
    };

    if let Some(inside) = place.inside {
        // Waking up in hospital also ends a visit.
        if player.x < INDOORS {
            place.inside = None;
        } else if beacons.entered(spot(inside.room, ROOMS[inside.room].exit), Glow::Indoors) {
            go(&mut player, inside.back, inside.facing);
            match inside.room {
                GUN_SHOP => audio.say(Line::WeaponsGoodbye),
                BURGERS => audio.say(Line::BurgersGoodbye),
                ONLINE => audio.say(Line::OnlineGoodbye),
                _ => {}
            }
            *place = Place {
                inside: None,
                fade: 1.0,
            };
        }
        return;
    }

    let mut enter = None;
    if let Some((house, yes)) = dialogs.answer_to(|question| match question {
        Question::BuyHouse(house) => Some(house),
        _ => None,
    }) {
        let price = HOUSE[house].price;
        if yes && crime.money < price {
            dialogs.say("Not enough money.");
        } else if yes {
            crime.money -= price;
            progress.houses[house] = true;
            audio.play(Sfx::Money);
            enter = DOORS.iter().find(|door| door.room == house);
        }
    }
    let on_foot = driving.active.is_none() && crime.alive();
    for door in &DOORS {
        if !on_foot {
            beacons.show(door.at, Glow::Yellow);
            continue;
        }
        if player.position().distance(door.at) < 70.0 {
            notices.offer = match door.room {
                GUN_SHOP => "WEAPON-NATION".into(),
                BURGERS => "BURGERS WORLD".into(),
                ONLINE => "@NLINESPOT".into(),
                house if progress.houses[house] => "YOUR HOUSE".into(),
                house => format!("HOUSE FOR SALE, ${}", HOUSE[house].price),
            };
        }
        if !beacons.entered(door.at, Glow::Yellow) {
            continue;
        }
        if progress.houses.get(door.room).is_some_and(|owned| !owned) {
            let price = HOUSE[door.room].price;
            dialogs.ask(
                Question::BuyHouse(door.room),
                format!("Purchase this house for {price}$?"),
            );
        } else {
            enter = Some(door);
        }
    }
    if let Some(door) = enter {
        weapons.put_away();
        place.inside = Some(Inside {
            room: door.room,
            back: door.at + door.out,
            facing: door.facing,
        });
        place.fade = 1.0;
        go(&mut player, spot(door.room, ROOMS[door.room].start), 270.0);
        match door.room {
            GUN_SHOP => audio.say(Line::WeaponsWelcome),
            BURGERS => audio.say(Line::BurgersWelcome),
            ONLINE => audio.say(Line::OnlineWelcome),
            _ => {}
        }
    }
}

/// What there is to do in the rooms.
#[allow(clippy::too_many_arguments)]
pub fn use_rooms(
    place: Res<Place>,
    world: Res<CollisionWorld>,
    mut player: ResMut<PlayerState>,
    mut presses: ResMut<Presses>,
    mut beacons: ResMut<Beacons>,
    mut dialogs: ResMut<Dialogs>,
    mut notices: ResMut<Notices>,
    mut crime: ResMut<Crime>,
    mut weapons: ResMut<WeaponState>,
    mut clock: ResMut<Clock>,
    mut camera: ResMut<CameraRig>,
    (mut menu, mut saves): (ResMut<MainMenu>, MessageWriter<SaveGame>),
    mut achieved: MessageWriter<Achievement>,
    audio: Res<GameAudio>,
) {
    let Some(Inside { room, .. }) = place.inside else {
        return;
    };
    let pays = std::mem::take(&mut presses.pay);
    let here = player.position();
    let near = |at: [f32; 2]| here.distance(spot(room, at)) < 60.0;

    if let Some(house) = HOUSE.get(room) {
        if near(house.save) {
            notices.offer = "SAVE THE GAME".into();
        } else if near(house.wardrobe) {
            notices.offer = "WARDROBE".into();
        }
        if beacons.entered(spot(room, house.save), Glow::Indoors) {
            dialogs.ask(Question::Save, "Save your progress?\nSix hours will pass.");
        }
        if beacons.entered(spot(room, house.wardrobe), Glow::Indoors) {
            dialogs.ask(Question::Dress, "Change your clothes?");
        }
        if dialogs.answer(Question::Save) == Some(true) {
            menu.choose_slot();
        }
        if let Some(slot) = menu.chosen_slot() {
            clock.skip_hours(6);
            crime.health = FULL_HEALTH;
            saves.write(SaveGame { slot: Some(slot) });
        }
        if dialogs.answer(Question::Dress) == Some(true) {
            // Look at the player from the side with the most room.
            let room_towards = |yaw: f32| {
                let way = direction_vector(yaw);
                (1..=10)
                    .map(|step| here - way * step as f32 * 7.0)
                    .take_while(|point| !world.hides(point.extend(30.0)))
                    .count()
            };
            let yaw = (0..16)
                .map(|step| step as f32 * 22.5)
                .max_by_key(|yaw| room_towards(*yaw))
                .unwrap_or(0.0);
            player.place(here, yaw + 180.0);
            camera.yaw = yaw;
            camera.pitch = -12.0;
            dialogs.open(wardrobe(&Progress::default()));
        }
    }

    if room == BURGERS {
        if beacons.entered(spot(room, COUNTER), Glow::Indoors) {
            audio.say(Line::BurgersOrder);
            dialogs.ask(
                Question::BuyBurger,
                format!("Would you like a burger? {BURGER_PRICE}$"),
            );
        }
        if dialogs.answer(Question::BuyBurger) == Some(true) {
            if crime.money < BURGER_PRICE {
                audio.say(Line::BurgersBroke);
                dialogs.say("Not enough money.");
            } else {
                crime.money -= BURGER_PRICE;
                crime.health = (crime.health + 50.0).min(FULL_HEALTH);
                audio.play(Sfx::Money);
                audio.say(Line::BurgersSold);
                dialogs.say("Burger purchased. Health+50%");
                achieved.write(Achievement::StillHungry);
            }
        }
    }

    if room == ONLINE {
        if near(COMPUTER) {
            notices.offer = "COMPUTER".into();
        }
        if beacons.entered(spot(room, COMPUTER), Glow::Indoors) {
            dialogs.open(computer(&clock));
        }
    }

    if room == GUN_SHOP {
        let ware = WARES
            .iter()
            .enumerate()
            .map(|(index, ware)| (index, ware, here.distance(spot(room, ware.at))))
            .filter(|(_, _, distance)| *distance < ARM_LENGTH)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((index, ware, _)) = ware {
            notices.offer = format!("{{pay}}  {}, ${}", ware.name, ware.price);
            if pays {
                let text = format!("{}\nBUY THIS FOR {}$ ?", ware.name, ware.price);
                dialogs.ask(Question::BuyWeapon(index), text);
            }
        }
        if let Some((index, true)) = dialogs.answer_to(|question| match question {
            Question::BuyWeapon(index) => Some(index),
            _ => None,
        }) {
            let ware = &WARES[index];
            if crime.money < ware.price {
                dialogs.say("Not enough money.");
            } else {
                crime.money -= ware.price;
                match ware.kind {
                    Some(kind) => weapons.buy(kind, ware.ammo),
                    None => crime.armor = FULL_HEALTH,
                }
                audio.play(Sfx::Money);
                match ware.kind {
                    Some(WeaponKind::Pistol | WeaponKind::Mk23) => {
                        audio.say(Line::WeaponsSoldPistol);
                    }
                    Some(_) => audio.say(Line::WeaponsSoldBig),
                    None => {}
                }
                achieved.write(Achievement::ForSafety);
            }
        }
    }
}

fn computer(clock: &Clock) -> Menu {
    let row = |title: &str, detail: String| Row {
        picture: None,
        title: title.into(),
        detail,
    };
    Menu {
        kind: MenuKind::Computer,
        title: "@NLINEspot".into(),
        rows: vec![
            row("Achievements", "What you have done so far".into()),
            row(
                "Weather report",
                format!(
                    "{:02}:{:02}, {}",
                    clock.hours,
                    clock.minutes,
                    match (clock.raining(), clock.is_night()) {
                        (true, _) => "rain and thunderstorms",
                        (false, true) => "a clear night",
                        (false, false) => "sunny",
                    }
                ),
            ),
            row("Log out", String::new()),
        ],
        cursor: 0,
    }
}

fn clothes_rows(progress: &Progress) -> Vec<Row> {
    let row = |title: &str, detail: String| Row {
        picture: None,
        title: title.into(),
        detail,
    };
    let [torso, legs, head] = progress.clothes;
    vec![
        row("Jacket", format!("<  {} of {}  >", torso + 1, CLOTHES[0])),
        row("Trousers", format!("<  {} of {}  >", legs + 1, CLOTHES[1])),
        row("Headgear", format!("<  {}  >", HEADGEAR[head.min(HEADGEAR.len() - 1)])),
    ]
}

fn wardrobe(progress: &Progress) -> Menu {
    Menu {
        kind: MenuKind::Wardrobe,
        title: "WARDROBE".into(),
        rows: clothes_rows(progress),
        cursor: 0,
    }
}

/// Runs also while a menu is open.
pub fn use_menus(
    mut dialogs: ResMut<Dialogs>,
    mut progress: ResMut<Progress>,
) {
    if let Some(choice) = dialogs.choice(MenuKind::Computer) {
        match choice {
            Choice::Picked(0) => dialogs.open(achievements::page(&progress)),
            Choice::Picked(2) => close(&mut dialogs),
            _ => {}
        }
    }
    while let Some(choice) = dialogs.choice(MenuKind::CarShop) {
        let Choice::Picked(car) = choice else { continue };
        let Some((name, price, _)) = CARS.get(car) else { continue };
        close(&mut dialogs);
        dialogs.ask(Question::BuyCar(car), format!("Buy the {name} for {price}$?"));
    }
    // Nothing happens to somebody who reads the list of achievements.
    while dialogs.choice(MenuKind::Achievements).is_some() {}

    while let Some(choice) = dialogs.choice(MenuKind::Wardrobe) {
        let (piece, way) = match choice {
            Choice::Turned(piece, way) => (piece, way),
            Choice::Picked(piece) => (piece, 1),
            Choice::Closed => continue,
        };
        if let Some(worn) = progress.clothes.get_mut(piece) {
            let count = CLOTHES[piece] as i32;
            *worn = (*worn as i32 + way).rem_euclid(count) as usize;
        }
    }
    if dialogs.showing(MenuKind::Wardrobe) {
        let rows = clothes_rows(&progress);
        if let Some(menu) = dialogs.bypass_change_detection().menu(MenuKind::Wardrobe) {
            let stale = menu.rows.iter().zip(&rows).any(|(old, new)| old.detail != new.detail);
            if stale {
                menu.rows = rows;
                dialogs.set_changed();
            }
        }
    }
}

fn car_shop(cursor: usize) -> Menu {
    Menu {
        kind: MenuKind::CarShop,
        title: "CAR SHOP".into(),
        rows: CARS
            .iter()
            .map(|(name, price, _)| Row {
                picture: None,
                title: name.to_string(),
                detail: format!("${price}"),
            })
            .collect(),
        cursor,
    }
}

/// The car dealer at the edge of the town.
#[allow(clippy::too_many_arguments)]
pub fn buy_cars(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    place: Res<Place>,
    driving: Res<DrivingState>,
    audio: Res<GameAudio>,
    mut crime: ResMut<Crime>,
    mut beacons: ResMut<Beacons>,
    mut notices: ResMut<Notices>,
    mut dialogs: ResMut<Dialogs>,
    player: Res<PlayerState>,
    parked: Query<&vehicles::Vehicle>,
) {
    let bought = dialogs.answer_to(|question| match question {
        Question::BuyCar(car) => Some(car),
        _ => None,
    });
    if let Some((car, false)) = bought {
        dialogs.open(car_shop(car));
        return;
    }
    if let Some((car, true)) = bought {
        let (name, price, spec) = CARS[car];
        if crime.money < price {
            dialogs.say("Not enough money.");
        } else {
            // Earlier purchases that were left standing make room.
            let mut at = DELIVERY;
            while parked.iter().any(|vehicle| vehicle.covers(at, 30.0)) && at.y < 2800.0 {
                at.y += 90.0;
            }
            crime.money -= price;
            audio.play(Sfx::Money);
            let paint = rand::random::<u32>() as usize % spec.paints();
            spawn_vehicle(&mut commands, &mut library, &cache, spec, at, 270.0, paint);
            dialogs.say(format!("Your new {name} is waiting beside the shop."));
        }
    }
    if place.indoors() || dialogs.busy() {
        return;
    }
    if driving.active.is_some() || !crime.alive() {
        beacons.show(CAR_SHOP, Glow::Yellow);
        return;
    }
    if player.position().distance(CAR_SHOP) < 70.0 {
        notices.offer = "CAR SHOP".into();
    }
    if beacons.entered(CAR_SHOP, Glow::Yellow) {
        dialogs.open(car_shop(0));
    }
}

/// Dress the player in what is in the wardrobe. Every part of the figure that
/// shows a jacket or trousers gets the chosen ones.
pub fn wear_clothes(
    progress: Res<Progress>,
    mut library: Library,
    mut worn: Local<HashMap<Entity, usize>>,
    mut shown: Local<Option<[usize; 3]>>,
    mut pieces: Query<(Entity, &crate::player::Cloth, &mut MeshMaterial3d<StandardMaterial>)>,
    mut hats: Query<(&crate::player::Headgear, &mut Visibility)>,
) {
    for (entity, cloth, mut material) in &mut pieces {
        let piece = *cloth as usize;
        let choice = progress.clothes[piece].min(CLOTHES[piece] - 1);
        // Everything starts out in the first set of clothes.
        if worn.get(&entity).copied().unwrap_or(0) == choice {
            continue;
        }
        let name = ["plbody", "pllegs"][piece];
        material.0 = library.solid(&format!("s_tex_{name}_{choice}"));
        worn.insert(entity, choice);
    }
    if *shown != Some(progress.clothes) {
        *shown = Some(progress.clothes);
        for (hat, mut visibility) in &mut hats {
            visibility.set_if_neq(if hat.0 == progress.clothes[2] {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::blocked_at;
    use crate::world::town_collision;

    fn world() -> CollisionWorld {
        let mut world = town_collision();
        for room in 0..ROOMS.len() {
            world.add_room(read_plan(room).expect("a floor plan"));
        }
        world
    }

    /// Flood fill in steps of eight pixels.
    fn walkable(world: &CollisionWorld, from: Vec2, to: Vec2, reach: f32) -> bool {
        let mut open = vec![from];
        let mut seen = std::collections::HashSet::from([[0, 0]]);
        while let Some(here) = open.pop() {
            if here.distance(to) < reach {
                return true;
            }
            for way in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let next = here + way * 8.0;
                let cell = (next - from).as_ivec2().to_array();
                if next.distance(from) < 900.0
                    && !blocked_at(world, next.x, next.y, 5.0)
                    && seen.insert(cell)
                {
                    open.push(next);
                }
            }
        }
        false
    }

    #[test]
    fn everything_indoors_can_be_reached() {
        let world = world();
        for (index, room) in ROOMS.iter().enumerate() {
            let start = spot(index, room.start);
            assert!(!blocked_at(&world, start.x, start.y, 5.0), "room {}", room.number);
            let mut goals = vec![(room.exit, 18.0)];
            match index {
                GUN_SHOP => goals.extend(WARES.iter().map(|ware| (ware.at, ARM_LENGTH - 2.0))),
                BURGERS => goals.push((COUNTER, 18.0)),
                ONLINE => goals.push((COMPUTER, 18.0)),
                house => {
                    goals.push((HOUSE[house].save, 18.0));
                    goals.push((HOUSE[house].wardrobe, 18.0));
                }
            }
            for (goal, reach) in goals {
                assert!(
                    walkable(&world, start, spot(index, goal), reach),
                    "room {}: {goal:?} is out of reach",
                    room.number
                );
            }
        }
    }

    #[test]
    fn every_door_leads_back_to_the_street() {
        let world = town_collision();
        for door in &DOORS {
            let back = door.at + door.out;
            assert!(!blocked_at(&world, back.x, back.y, 5.0), "{}", door.at);
            assert!(walkable(&world, back, door.at, 18.0), "{}", door.at);
        }
        assert!(!blocked_at(&world, DELIVERY.x, DELIVERY.y, 20.0));
    }

    #[test]
    fn rooms_use_textures_that_exist() {
        for room in &ROOMS {
            let path = asset_root().join(format!("interiors/{}.tsv", room.number));
            let batches = read_room(&std::fs::read_to_string(path).unwrap());
            assert!(batches.len() > 10);
            for (texture, _, positions, uvs) in batches {
                assert!(positions.len() % 3 == 0 && positions.len() == uvs.len());
                let path = asset_root().join(format!("textures/{texture}.png"));
                assert!(path.exists(), "{texture}");
            }
        }
    }
}
