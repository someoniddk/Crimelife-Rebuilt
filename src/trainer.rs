//! The trainer: a page of the phone, which the key under Escape and the
//! numpad's `*` open as well. At the wheel they open the same as a panel. In
//! Seaside City it has to be earned with the whole story: vehicles, people,
//! flying, the time, money, health, the police, weapons and places.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::cities::City;
use crate::clock::Clock;
use crate::controls::{Action, Input};
use crate::crime::Crime;
use crate::dialog::{self, Choice, Dialogs, Menu, MenuKind, Row};
use crate::interiors::Place;
use crate::intro::Intro;
use crate::hud::Notices;
use crate::library::Library;
use crate::missions::{Story, MISSIONS};
use crate::modelfmt::ModelCache;
use crate::npcs::{Crew, Mind, NewPed, Ped, PedKind};
use crate::phone::{Hands, Phone};
use crate::physics::direction_vector;
use crate::player::{solid_at, CameraRig, Player, PlayerState, BODIES, SPAWN_X, SPAWN_Y};
use crate::progress::Progress;
use crate::settings::Settings;
use crate::steps::Stepped;
use crate::vehicles::{
    half_size, spawn_vehicle, way_out, DrivingState, Summoned, Vehicle, VehicleSpec, HELICOPTER,
    SPAWNABLE,
};
use crate::weapons::WeaponState;
use crate::world::CollisionWorld;

/// The keys that open and close it.
const KEYS: [KeyCode; 2] = [KeyCode::Backquote, KeyCode::NumpadMultiply];
/// More spawned vehicles than this, and the oldest one goes.
pub const MOST_SUMMONED: usize = 10;
/// The same for people, those who lie there dead among them.
const MOST_PEOPLE: usize = 16;
const PEOPLE: [&str; 7] = ["TOWNSPERSON", "MAN", "WOMAN", "COP", "FBI AGENT", "SOLDIER", "WEST GANG"];
const MONEY: [u32; 2] = [1_000, 10_000];
const PLACES: [&str; 3] = ["HOME", "HOSPITAL", "HELICOPTER"];
/// How far around the player the jet ski looks for water.
const WATER_SEARCH: f32 = 700.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Spawn,
    Ped,
    Mind,
    Clear,
    Fly,
    Time,
    StopClock,
    Money,
    Health,
    Wanted,
    Weapons,
    God,
    Teleport,
}

const LINES: [Line; 13] = [
    Line::Spawn,
    Line::Ped,
    Line::Mind,
    Line::Clear,
    Line::Fly,
    Line::Time,
    Line::StopClock,
    Line::Money,
    Line::Health,
    Line::Wanted,
    Line::Weapons,
    Line::God,
    Line::Teleport,
];

/// What the rows of the trainer are set to.
#[derive(Resource, Default)]
pub struct Trainer {
    vehicle: usize,
    person: usize,
    mind: usize,
    money: usize,
    place: usize,
    /// Spawned so far, to tell the oldest.
    summoned: u64,
    /// People who come as soon as the town goes on, and where.
    coming: Vec<(NewPed, Vec2)>,
    /// What was chosen on the phone: rows, and left, right or neither.
    asked: Vec<(usize, i32)>,
    /// What the phone shows.
    pub entries: Vec<Entry>,
    /// What the last thing done says, on its row.
    note: Option<(Line, String)>,
}

impl Trainer {
    pub fn count() -> usize {
        LINES.len()
    }

    /// Chosen on the phone. `way` is 0 to do what the row says.
    pub fn ask(&mut self, row: usize, way: i32) {
        self.asked.push((row, way));
    }

    /// The page is opened anew.
    pub fn forget_note(&mut self) {
        self.note = None;
    }
}

/// Whether one of the trainer's keys was pressed, unless the player has given
/// it to an action.
fn trainer_key(keys: &ButtonInput<KeyCode>, settings: &Settings) -> bool {
    KEYS.into_iter().any(|key| {
        let taken = Action::ALL
            .into_iter()
            .any(|action| settings.keys(action).contains(&Some(Input::Key(key))));
        keys.just_pressed(key) && !taken
    })
}

fn on_off(on: bool) -> &'static str {
    if on { "ON" } else { "OFF" }
}

fn stars(wanted: u8) -> String {
    match wanted {
        0 => "NONE".into(),
        1 => "1 STAR".into(),
        count => format!("{count} STARS"),
    }
}

/// Everything the rows show.
struct Shown<'a> {
    trainer: &'a Trainer,
    clock: &'a Clock,
    crime: &'a Crime,
    settings: &'a Settings,
    flying: bool,
    /// Of the people spawned so far, those who live.
    people: usize,
}

/// A row, as the phone and the panel show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub title: &'static str,
    pub value: String,
    /// Left and right change the value.
    pub turns: bool,
    pub detail: String,
}

fn entries(shown: &Shown) -> Vec<Entry> {
    let Shown { trainer, clock, crime, settings, flying, people } = shown;
    LINES
        .iter()
        .map(|line| {
            let set = |title, value: String, detail: &str| Entry { title, value, turns: true, detail: detail.into() };
            let does = |title, value: &str, detail: &str| Entry {
                title,
                value: value.into(),
                turns: false,
                detail: detail.into(),
            };
            let entry = match line {
                Line::Spawn => {
                    set("SPAWN", SPAWNABLE[trainer.vehicle].label().to_uppercase(), "Puts it beside you")
                }
                Line::Ped => set("SPAWN PED", PEOPLE[trainer.person].into(), "Puts them in front of you"),
                Line::Mind => match Mind::ALL[trainer.mind] {
                    Mind::Companion => {
                        set("PED IS", "COMPANION".into(), "Follows you and fights whoever is after you")
                    }
                    Mind::Own => set("PED IS", "NORMAL".into(), "Lives like everybody else in town"),
                    Mind::Blank => set("PED IS", "NO BRAIN".into(), "Just stands there. Nobody minds what you do"),
                },
                Line::Clear => does("REMOVE PEDS", &people.to_string(), "Everybody you spawned goes"),
                Line::Fly => does("FLY", on_off(*flying), &how_to_fly(settings)),
                Line::Time => {
                    set("TIME", format!("{:02}:{:02}", clock.hours, clock.minutes), "An hour back or on")
                }
                Line::StopClock => does("STOP THE CLOCK", on_off(clock.stopped), "The time stands still"),
                Line::Money => {
                    let has = format!("You have ${}", thousands(crime.money));
                    set("MONEY", format!("+${}", thousands(MONEY[trainer.money])), &has)
                }
                Line::Health => does("HEALTH AND ARMOR", "FILL UP", "Both full"),
                Line::Wanted => set("WANTED LEVEL", stars(crime.wanted), "Left / right to change"),
                Line::Weapons => does("ALL WEAPONS", "GET THEM", "Every weapon, with plenty of ammo"),
                Line::God => does("GOD MODE", on_off(crime.god), "Nothing hurts you"),
                Line::Teleport => set("TELEPORT", PLACES[trainer.place].into(), "On foot and outdoors"),
            };
            match &trainer.note {
                Some((noted, note)) if noted == line => Entry { detail: note.clone(), ..entry },
                _ => entry,
            }
        })
        .collect()
}

fn how_to_fly(settings: &Settings) -> String {
    match settings.pad {
        Some(brand) => {
            let name = |action| crate::pad::buttons(action, false).first().map_or("?", |button| button.label(brand));
            format!("{} up, click RIGHT STICK down, {} faster", name(Action::Jump), name(Action::Run))
        }
        None => {
            let name = |action| settings.key_label(action);
            format!("{} up, {} down, {} faster", name(Action::Jump), name(Action::Descend), name(Action::Run))
        }
    }
}

/// The rows of the panel.
fn rows(entries: &[Entry]) -> Vec<Row> {
    let title = |entry: &Entry| match entry.turns {
        true => format!("{}  < {} >", entry.title, entry.value),
        false => format!("{}  {}", entry.title, entry.value),
    };
    entries.iter().map(|entry| Row { picture: None, title: title(entry), detail: entry.detail.clone() }).collect()
}

fn thousands(amount: u32) -> String {
    let digits = amount.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Torina City has it from the start, Seaside City after its last mission.
pub fn unlocked(progress: &Progress) -> bool {
    progress.city == City::Torina || progress.missions >= MISSIONS
}

/// Opens and closes the trainer with its keys: in the phone, or as a panel
/// where nobody has a hand free for that.
#[allow(clippy::too_many_arguments)]
pub fn open_trainer(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    audio: Res<GameAudio>,
    (intro, story, hands): (Res<Intro>, Res<Story>, Hands),
    crime: Res<Crime>,
    (player, progress): (Res<PlayerState>, Res<Progress>),
    (mut trainer, mut phone): (ResMut<Trainer>, ResMut<Phone>),
    (mut dialogs, mut notices): (ResMut<Dialogs>, ResMut<Notices>),
) {
    if !trainer_key(&keys, &settings) {
        return;
    }
    if dialogs.showing(MenuKind::Trainer) {
        dialog::close(&mut dialogs);
        audio.play(Sfx::MenuLeave);
        return;
    }
    if dialogs.busy() || !crime.alive() || !intro.is_over() {
        return;
    }
    if !unlocked(&progress) {
        notices.answer(format!("TRAINER LOCKED: FINISH ALL {MISSIONS} MISSIONS"));
        audio.play(Sfx::MenuLeave);
        return;
    }
    if dialogs.phone && phone.shows_trainer() {
        dialogs.phone = false;
        audio.play(Sfx::MenuLeave);
        return;
    }
    trainer.note = None;
    if hands.free() && !player.down() && !story.ringing {
        phone.open_trainer();
        dialogs.phone = true;
    } else {
        // `use_trainer` fills it.
        dialogs.open(Menu { kind: MenuKind::Trainer, title: "TRAINER".into(), rows: Vec::new(), cursor: 0 });
        dialogs.phone = false;
    }
    audio.play(Sfx::MenuPick);
}

/// Open ground for somebody in front of the player, who looks `facing`, or
/// around them.
fn standing_room(
    world: &CollisionWorld,
    here: Vec2,
    facing: f32,
    nearest: f32,
    taken: impl Fn(Vec2) -> bool,
) -> Option<Vec2> {
    (0..5)
        .flat_map(|ring| (0..16).map(move |turn| (ring, turn)))
        .map(|(ring, turn)| {
            // To the left and the right in turn, from the front to the back.
            let aside = (turn + 1) / 2 * if turn % 2 == 0 { 1 } else { -1 };
            here + direction_vector(facing + aside as f32 * 22.5) * (nearest + ring as f32 * 24.0)
        })
        .find(|at| {
            !solid_at(world, at.x, at.y, 7.0) && !world.in_sea(*at) && world.sees(here, *at) && !taken(*at)
        })
}

/// A place for a vehicle near `around`, facing `facing`: on open ground, or on
/// open water for what floats, clear of other vehicles and of the player.
pub fn spawn_spot(
    world: &CollisionWorld,
    spec: &VehicleSpec,
    half: Vec2,
    around: Vec2,
    facing: f32,
    taken: impl Fn(Vec2) -> bool,
) -> Option<Vec2> {
    let ahead = direction_vector(facing);
    let side = ahead.perp();
    let fits = |at: Vec2| {
        let corners = [-1.0, -0.5, 0.0, 0.5, 1.0]
            .into_iter()
            .flat_map(|x| [-1.0, 0.0, 1.0].map(move |y| at + ahead * half.x * x + side * half.y * y));
        let mut points = corners.collect::<Vec<_>>();
        points.push(at);
        points.iter().all(|point| {
            let ground = if spec.floats() {
                world.in_sea(*point) && !world.blocked(point.x, point.y)
            } else {
                !world.in_sea(*point) && !solid_at(world, point.x, point.y, 4.0)
            };
            ground && !taken(*point)
        }) && City::at(at) == City::at(around)
    };
    let reach = half.x.max(half.y) + 30.0;
    if spec.floats() {
        // Out on the water, the nearest free spot.
        let mut best: Option<Vec2> = None;
        for ring in 1..=(WATER_SEARCH / 40.0) as i32 {
            for step in 0..ring * 8 {
                let angle = step as f32 * 360.0 / (ring * 8) as f32;
                let at = around + direction_vector(angle) * ring as f32 * 40.0;
                if at.distance(around) >= reach && fits(at) {
                    best = Some(at);
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        return best;
    }
    // Ahead, to either side, behind, and a little further each time.
    let ways = [ahead, side, -side, -ahead];
    (0..4)
        .flat_map(|further| ways.map(move |way| around + way * (reach + further as f32 * 30.0)))
        .find(|at| fits(*at))
}

/// Does what was chosen in the trainer.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn use_trainer(
    mut commands: Commands,
    (mut library, cache): (Library, Res<ModelCache>),
    (collision, place, progress): (Res<CollisionWorld>, Res<Place>, Res<Progress>),
    audio: Res<GameAudio>,
    (mut clock, mut crime, mut weapons): (ResMut<Clock>, ResMut<Crime>, ResMut<WeaponState>),
    (mut player, mut camera, driving): (ResMut<PlayerState>, ResMut<CameraRig>, Res<DrivingState>),
    mut trainer: ResMut<Trainer>,
    (mut dialogs, settings): (ResMut<Dialogs>, Res<Settings>),
    vehicles: Query<(Entity, &Vehicle, Option<&Summoned>)>,
    (peds, mut arrivals): (Query<(Entity, &Ped)>, MessageWriter<NewPed>),
    mut body: Query<&mut Stepped, With<Player>>,
) {
    let mut asked = std::mem::take(&mut trainer.asked);
    while let Some(choice) = dialogs.choice(MenuKind::Trainer) {
        match choice {
            Choice::Picked(row) => asked.push((row, 0)),
            Choice::Turned(row, way) => asked.push((row, way)),
            Choice::Closed => {}
        }
    }
    for (row, way) in asked {
        let Some(&line) = LINES.get(row) else { continue };
        trainer.note = None;
        let turn = |value: usize, count: usize| (value as i32 + way).rem_euclid(count as i32) as usize;
        let said = match (line, way) {
            (Line::Spawn, 0) => {
                let spec = SPAWNABLE[trainer.vehicle];
                let near = Near { collision: &collision, indoors: place.indoors(), player: &player, driving: &driving };
                match summon(&mut commands, (&mut library, &cache), &mut trainer, spec, near, &vehicles) {
                    Err(why) => trainer_note(line, why),
                    Ok(()) => {
                        audio.play(Sfx::Money);
                        trainer_note(line, &format!("{} is here", spec.label()))
                    }
                }
            }
            (Line::Spawn, _) => {
                trainer.vehicle = turn(trainer.vehicle, SPAWNABLE.len());
                None
            }
            (Line::Ped, 0) | (Line::Mind, 0) => {
                let near = Near { collision: &collision, indoors: place.indoors(), player: &player, driving: &driving };
                match call_somebody(&mut commands, &mut trainer, near, &vehicles, &peds) {
                    Err(why) => trainer_note(line, why),
                    Ok(()) => {
                        audio.play(Sfx::Pickup);
                        trainer_note(line, "Done")
                    }
                }
            }
            (Line::Ped, _) => {
                trainer.person = turn(trainer.person, PEOPLE.len());
                None
            }
            (Line::Mind, _) => {
                trainer.mind = turn(trainer.mind, Mind::ALL.len());
                None
            }
            (Line::Clear, 0) => {
                trainer.coming.clear();
                for (entity, _) in peds.iter().filter(|(_, ped)| ped.trained().is_some()) {
                    commands.entity(entity).despawn();
                }
                trainer_note(line, "Done")
            }
            (Line::Fly, 0) => {
                player.flying = !player.flying;
                None
            }
            (Line::Time, 0) => None,
            (Line::Time, _) => {
                let hours = (clock.hours as i32 + way).rem_euclid(24) as u32;
                let minutes = clock.minutes;
                clock.set(hours, minutes);
                None
            }
            (Line::StopClock, 0) => {
                clock.stopped = !clock.stopped;
                None
            }
            (Line::Money, 0) => {
                crime.money = crime.money.saturating_add(MONEY[trainer.money]);
                audio.play(Sfx::Money);
                None
            }
            (Line::Money, _) => {
                trainer.money = turn(trainer.money, MONEY.len());
                None
            }
            (Line::Health, 0) => {
                crime.health = crate::crime::FULL_HEALTH;
                crime.armor = crate::crime::FULL_HEALTH;
                trainer_note(line, "Done")
            }
            (Line::Wanted, 0) => None,
            (Line::Wanted, _) => {
                let wanted = (crime.wanted as i32 + way).clamp(0, crate::crime::MAYHEM as i32) as u8;
                crime.set_wanted(wanted);
                None
            }
            (Line::Weapons, 0) => {
                weapons.arm_fully();
                audio.play(Sfx::WeaponPickup);
                trainer_note(line, "Done")
            }
            (Line::God, 0) => {
                crime.god = !crime.god;
                None
            }
            (Line::Teleport, 0) => {
                let spot = match PLACES[trainer.place] {
                    _ if driving.active.is_some() => Err("Get out first"),
                    _ if place.indoors() => Err("Only outdoors"),
                    "HOME" => Ok(home(progress.city)),
                    "HOSPITAL" => Ok(progress.city.hospital_door()),
                    _ => vehicles
                        .iter()
                        .filter(|(_, vehicle, _)| vehicle.spec.is(&HELICOPTER))
                        .filter(|(_, vehicle, _)| City::at(vehicle.position) == progress.city)
                        .min_by(|a, b| {
                            let away = |vehicle: &Vehicle| vehicle.position.distance(player.position());
                            away(a.1).total_cmp(&away(b.1))
                        })
                        .and_then(|(_, vehicle, _)| {
                            way_out(vehicle, &collision).map(|at| (at, vehicle.motion.heading))
                        })
                        .ok_or("No helicopter in town"),
                };
                match spot {
                    Ok((at, facing)) => {
                        put_player(&mut player, &mut camera, &mut body, at, facing);
                        trainer_note(line, "Done")
                    }
                    Err(why) => trainer_note(line, why),
                }
            }
            (Line::Teleport, _) => {
                trainer.place = turn(trainer.place, PLACES.len());
                None
            }
            (_, _) => None,
        };
        trainer.note = said;
    }
    if !dialogs.busy() {
        // While it stands still nobody would hear of them.
        arrivals.write_batch(trainer.coming.drain(..).map(|(new, _)| new));
    }
    let panel = dialogs.showing(MenuKind::Trainer);
    if panel || dialogs.phone {
        let people = peds.iter().filter(|(_, ped)| ped.alive() && ped.trained().is_some()).count();
        let people = people + trainer.coming.len();
        let flying = player.flying;
        let fresh = entries(&Shown { trainer: &trainer, clock: &clock, crime: &crime, settings: &settings, flying, people });
        if trainer.entries != fresh {
            trainer.entries = fresh;
        }
    }
    if panel {
        let fresh = rows(&trainer.entries);
        if let Some(menu) = dialogs.bypass_change_detection().menu(MenuKind::Trainer) {
            let stale = menu.rows.len() != fresh.len() || menu.rows.iter().zip(&fresh).any(|(old, new)| {
                old.title != new.title || old.detail != new.detail
            });
            if stale {
                menu.rows = fresh;
                dialogs.set_changed();
            }
        }
    }
}

/// Where the player is, for putting a vehicle beside them.
pub struct Near<'a> {
    pub collision: &'a CollisionWorld,
    pub indoors: bool,
    pub player: &'a PlayerState,
    pub driving: &'a DrivingState,
}

/// Puts a vehicle beside the player, or beside what they drive, as the trainer
/// and mods' scripts do, with a paint job of chance. Past `MOST_SUMMONED` the
/// oldest that nobody drives goes. Tells why not, when there is no room.
pub fn summon(
    commands: &mut Commands,
    (library, cache): (&mut Library, &ModelCache),
    trainer: &mut Trainer,
    spec: &'static VehicleSpec,
    near: Near,
    vehicles: &Query<(Entity, &Vehicle, Option<&Summoned>)>,
) -> Result<(), &'static str> {
    let Near { collision, indoors, player, driving } = near;
    if indoors {
        return Err("Only outdoors");
    }
    let mine = driving.active.and_then(|active| vehicles.get(active).ok());
    let (around, facing) = match mine {
        Some((_, vehicle, _)) => (vehicle.position, vehicle.motion.heading),
        None => (player.position(), player.dir),
    };
    let half = half_size(cache, spec);
    let taken = |at: Vec2| {
        vehicles.iter().any(|(_, vehicle, _)| vehicle.covers(at, 6.0)) || at.distance(player.position()) < 16.0
    };
    let Some(at) = spawn_spot(collision, spec, half, around, facing, taken) else {
        return Err(if spec.floats() { "No open water nearby" } else { "No room here" });
    };
    let paint = rand::thread_rng().gen_range(0..spec.paints());
    let entity = spawn_vehicle(commands, library, cache, spec, at, facing, paint);
    commands.entity(entity).insert(Summoned(trainer.summoned));
    trainer.summoned += 1;
    // Too many: the oldest that nobody drives goes.
    let spawned = vehicles.iter().filter_map(|(entity, _, summoned)| Some((summoned?.0, entity)));
    for old in too_many(spawned.collect(), driving.active) {
        commands.entity(old).despawn();
    }
    Ok(())
}

fn kind_of(person: usize, rng: &mut impl Rng) -> PedKind {
    match PEOPLE[person] {
        "MAN" if rng.gen_bool(0.4) => PedKind::TallMan(rng.gen_range(0..3)),
        "MAN" => PedKind::Man(rng.gen_range(0..5)),
        "WOMAN" if rng.gen_bool(0.3) => PedKind::FatWoman(rng.gen_range(0..4)),
        "WOMAN" => PedKind::Woman(rng.gen_range(0..4)),
        "COP" => PedKind::Law(Crew::Cop),
        "FBI AGENT" => PedKind::Law(Crew::Fbi),
        "SOLDIER" => PedKind::Law(Crew::Army),
        "WEST GANG" => PedKind::Gang(rng.gen_range(0..3)),
        _ => PedKind::civilian(rng),
    }
}

/// Somebody turns up in front of the player. Past `MOST_PEOPLE` the oldest of
/// them goes, the dead first.
fn call_somebody(
    commands: &mut Commands,
    trainer: &mut Trainer,
    near: Near,
    vehicles: &Query<(Entity, &Vehicle, Option<&Summoned>)>,
    peds: &Query<(Entity, &Ped)>,
) -> Result<(), &'static str> {
    let Near { collision, indoors, player, driving } = near;
    if indoors {
        return Err("Only outdoors");
    }
    let mut rng = rand::thread_rng();
    let mine = driving.active.and_then(|active| vehicles.get(active).ok());
    let (here, facing, nearest) = match mine {
        Some((_, car, _)) => (car.position, car.motion.heading, car.half.length() + 14.0),
        None => (player.position(), player.dir, 46.0),
    };
    let taken = |at: Vec2| {
        let room = BODIES + 6.0;
        vehicles.iter().any(|(_, vehicle, _)| vehicle.covers(at, 8.0))
            || peds.iter().any(|(_, ped)| ped.alive() && ped.position.distance(at) < room)
            || trainer.coming.iter().any(|(_, spot)| spot.distance(at) < room)
    };
    let at = standing_room(collision, here, facing, nearest, taken).ok_or("No room here")?;
    let kind = kind_of(trainer.person, &mut rng);
    let mind = Mind::ALL[trainer.mind];
    // Face to face.
    let new = NewPed::trained(kind, at, crate::physics::vector_direction(here - at), mind, trainer.summoned);
    trainer.summoned += 1;
    let mut all: Vec<(bool, u64, Entity)> = peds
        .iter()
        .filter_map(|(entity, ped)| Some((ped.alive(), ped.trained()?.number, entity)))
        .collect();
    all.sort();
    let over = (all.len() + trainer.coming.len() + 1).saturating_sub(MOST_PEOPLE);
    for (_, _, entity) in all.into_iter().take(over) {
        commands.entity(entity).despawn();
    }
    if trainer.coming.len() < MOST_PEOPLE {
        trainer.coming.push((new, at));
    }
    Ok(())
}

/// Puts the player down somewhere else at once, facing a way.
pub fn put_player(
    player: &mut PlayerState,
    camera: &mut CameraRig,
    body: &mut Query<&mut Stepped, With<Player>>,
    at: Vec2,
    facing: f32,
) {
    player.place(at, facing);
    if let Ok(mut stepped) = body.single_mut() {
        stepped.jump(player.root());
    }
    camera.yaw = facing;
}

/// Which of the vehicles spawned before go, now that one more has come: the
/// oldest, but never the one the player is in.
fn too_many(mut spawned: Vec<(u64, Entity)>, driven: Option<Entity>) -> Vec<Entity> {
    let over = (spawned.len() + 1).saturating_sub(MOST_SUMMONED);
    spawned.sort();
    spawned
        .into_iter()
        .filter(|(_, entity)| Some(*entity) != driven)
        .take(over)
        .map(|(_, entity)| entity)
        .collect()
}

fn trainer_note(line: Line, text: &str) -> Option<(Line, String)> {
    Some((line, text.to_uppercase()))
}

/// Where the player lives in a town.
fn home(city: City) -> (Vec2, f32) {
    match city {
        City::Seaside => (Vec2::new(SPAWN_X, SPAWN_Y), crate::intro::FACING_STREET),
        City::Torina => crate::arrival::home(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::{JETSKI, MOORING, MUSTANG};

    #[test]
    fn a_bound_key_does_not_open_the_trainer() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Backquote);
        let mut settings = Settings::default();
        assert!(trainer_key(&keys, &settings));
        settings.bind(Action::Horn, 1, Input::Key(KeyCode::Backquote));
        assert!(!trainer_key(&keys, &settings), "the horn has it now");
        keys.press(KeyCode::NumpadMultiply);
        assert!(trainer_key(&keys, &settings), "the other key still works");
        assert!(!trainer_key(&ButtonInput::default(), &Settings::default()));
    }

    #[test]
    fn spawned_vehicles_stand_free() {
        let world = crate::world::town_collision();
        let cache = crate::modelfmt::load_model_cache();
        let free = |_: Vec2| false;
        // Beside the player on open ground near home, and in front of a wall.
        let (pad, facing) = (Vec2::new(4200.0, 6500.0), 90.0);
        for spec in [&MUSTANG, &HELICOPTER, &crate::vehicles::BUS] {
            let half = half_size(&cache, spec);
            let at = spawn_spot(&world, spec, half, pad, facing, free).expect(spec.name);
            assert!(at.distance(pad) > half.x.max(half.y), "{}", spec.name);
            assert!(!world.in_sea(at) && !solid_at(&world, at.x, at.y, half.y), "{}", spec.name);
        }
        let start = Vec2::new(4200.0, 6500.0);
        let wall = (1..400).map(|step| start + Vec2::X * step as f32 * 10.0)
            .find(|at| world.solid(at.x, at.y)).unwrap();
        let near = wall - Vec2::X * 20.0;
        let half = half_size(&cache, &MUSTANG);
        let at = spawn_spot(&world, &MUSTANG, half, near, 0.0, free).expect("somewhere");
        assert!(!solid_at(&world, at.x, at.y, half.y), "{at} is in the wall");
        // The jet ski only on the water, near a beach; never in town.
        let beach = Vec2::new(6000.0, 9600.0);
        let half = half_size(&cache, &JETSKI);
        let at = spawn_spot(&world, &JETSKI, half, beach, 270.0, free).expect("water");
        assert!(world.in_sea(at) && at.distance(beach) < WATER_SEARCH + 1.0);
        assert!(spawn_spot(&world, &JETSKI, half, pad, facing, free).is_none());
        assert!(world.in_sea(MOORING));
        // Not on top of another car.
        let car = |at: Vec2| at.distance(pad + direction_vector(facing) * 100.0) < 60.0;
        let at = spawn_spot(&world, &MUSTANG, half_size(&cache, &MUSTANG), pad, facing, car).unwrap();
        assert!(!car(at));
    }

    #[test]
    fn people_are_put_where_there_is_room() {
        let world = crate::world::town_collision();
        let here = Vec2::new(4200.0, 6500.0);
        let at = standing_room(&world, here, 0.0, 46.0, |_| false).unwrap();
        assert!(at.distance(here + Vec2::X * 46.0) < 0.1, "right in front");
        // One after another, never two in one place, and none in a wall.
        let wall = (1..400).map(|step| here + Vec2::X * step as f32 * 10.0).find(|at| world.solid(at.x, at.y));
        for here in [here, wall.unwrap() - Vec2::X * 14.0] {
            let mut people: Vec<Vec2> = Vec::new();
            for _ in 0..MOST_PEOPLE {
                let taken = |at: Vec2| people.iter().any(|other| other.distance(at) < BODIES);
                let at = standing_room(&world, here, 0.0, 46.0, taken).expect("room for all");
                assert!(!solid_at(&world, at.x, at.y, 7.0) && !taken(at) && at.distance(here) > 40.0);
                people.push(at);
            }
        }
        let mut rng = rand::thread_rng();
        for person in 0..PEOPLE.len() {
            for _ in 0..40 {
                let kind = kind_of(person, &mut rng);
                assert_eq!(kind.crew().is_some(), (3..6).contains(&person), "{}", PEOPLE[person]);
                assert!(PEOPLE[person] != "WOMAN" || kind.is_woman());
            }
        }
    }

    #[test]
    fn at_most_ten_spawned_vehicles() {
        let entities: Vec<Entity> = (0..12).map(|index| Entity::from_raw_u32(index + 1).unwrap()).collect();
        let spawned = |count: usize| entities[..count].iter().enumerate().map(|(n, e)| (n as u64, *e)).collect();
        assert!(too_many(spawned(8), None).is_empty());
        assert_eq!(too_many(spawned(10), None), vec![entities[0]]);
        // The player sits in the oldest: the next one goes.
        assert_eq!(too_many(spawned(10), Some(entities[0])), vec![entities[1]]);
        assert_eq!(too_many(spawned(11), None), vec![entities[0], entities[1]]);
    }

    #[test]
    fn the_rows_tell_what_is_set() {
        let trainer = Trainer::default();
        let mut crime = Crime::default();
        crime.set_wanted(3);
        let clock = Clock::default();
        let settings = Settings::default();
        let shown =
            Shown { trainer: &trainer, clock: &clock, crime: &crime, settings: &settings, flying: true, people: 2 };
        let titles: Vec<String> = rows(&entries(&shown)).into_iter().map(|row| row.title).collect();
        assert_eq!(titles.len(), Trainer::count());
        let title = |line| titles[LINES.iter().position(|other| *other == line).unwrap()].as_str();
        assert_eq!(title(Line::Spawn), "SPAWN  < MUSTANG (CL3) >");
        assert_eq!(title(Line::Ped), "SPAWN PED  < TOWNSPERSON >");
        assert_eq!(title(Line::Mind), "PED IS  < COMPANION >");
        assert_eq!(title(Line::Clear), "REMOVE PEDS  2");
        assert_eq!(crate::vehicles::LOWRIDER.label(), "Lowrider");
        assert_eq!(crate::vehicles::FASTBACK.label(), "Mustang (CL2)");
        assert_eq!(crate::vehicles::CRUISER.label(), "Police car (CL2)");
        assert!(HELICOPTER.is(&HELICOPTER) && !HELICOPTER.is(&crate::vehicles::JETSKI));
        // Every vehicle one can choose tells which it is.
        for (number, spec) in SPAWNABLE.iter().enumerate() {
            for other in &SPAWNABLE[number + 1..] {
                assert!(!spec.is(other) && spec.label() != other.label(), "{}", spec.name);
            }
        }
        assert_eq!(title(Line::Fly), "FLY  ON");
        assert_eq!(title(Line::Time), "TIME  < 08:30 >");
        assert_eq!(title(Line::Money), "MONEY  < +$1,000 >");
        assert_eq!(title(Line::Wanted), "WANTED LEVEL  < 3 STARS >");
        assert_eq!(how_to_fly(&settings), "SPACE up, LEFT CTRL down, LEFT SHIFT faster");
        assert_eq!(thousands(1234567), "1,234,567");
        assert!(SPAWNABLE.iter().all(|spec| spec.name != "Father's old Ram"));
    }
}
