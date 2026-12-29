//! The Horizon, Crimelife 3's phone: `global.mobileshow`. It comes up in the
//! corner on the key that also answers a call, and the town goes on meanwhile.
//!
//! The original's icons are all there but OPTIONS, as the game has settings of
//! its own by now. THEMES is in its place, and FRIENDS where there was nothing.
//! The pictures come out of `tools/make_phone.py`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;

use crate::achievements;
use crate::arcade::Arcade;
use crate::audio::{GameAudio, Sfx};
use crate::bowling::Bowling;
use crate::cinema::Cinema;
use crate::companions::{Companions, Friend, Status};
use crate::controls::{Action, Doing, Input};
use crate::crime::Crime;
use crate::dialog::{Dialogs, Question};
use crate::heroes::Hero;
use crate::hud::Notices;
use crate::interiors::Place;
use crate::intro::Intro;
use crate::missions::{Story, MISSIONS};
use crate::player::PlayerState;
use crate::progress::{data_file, Progress};
use crate::settings::Settings;
use crate::townmap::MapView;
use crate::trainer::{self, Trainer};
use crate::vehicles::DrivingState;

/// Where the WEB icon leads: a joke, instead of the original's old site. The
/// short address, as Explorer on Windows can stumble over `?` and `=`.
const SITE: &str = "https://youtu.be/dQw4w9WgXcQ";
/// Sprites `mobphn` and `navbtns` as the original draws them on its screen.
const BODY: Vec2 = Vec2::new(127.0, 255.0);
const BEYOND: Vec2 = Vec2::new(7.0, 19.0);
const SCREEN: Vec2 = Vec2::new(107.0, 142.0);
const SCREEN_AT: Vec2 = Vec2::new(10.0, 26.0);
/// The mark around an icon: the first place, and the way to the next.
const MARK: Vec2 = Vec2::new(31.0, 35.0);
const MARK_AT: Vec2 = Vec2::new(6.0, 14.0);
const NEXT: Vec2 = Vec2::new(32.0, 34.0);
const LOCK_AT: Vec2 = Vec2::new(9.0, 51.0);
/// Seconds until it is up, until somebody answers, and until they hang up.
const RISES: f32 = 0.18;
const ANSWERS: f32 = 2.2;
const TALKS: f32 = 4.6;
const NO_ANSWER: f32 = 1.6;
/// Frames until the phone is off the picture it takes.
const SHUTTER: u32 = 3;

/// The wallpapers: the original's five, one of Miami Traffic 3, and the last
/// photo.
pub const WALLPAPERS: [&str; 7] =
    ["AURORA", "SUNSET", "PASSION", "DISCO", "CARBON", "MIAMI TRAFFIC", "MY PHOTO"];
const OWN_PHOTO: usize = WALLPAPERS.len() - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum App {
    Map,
    Trophies,
    Camera,
    Trainer,
    Themes,
    Web,
    Help,
    Quit,
    Friends,
}

/// In rows of three, as they are on the picture.
const APPS: [App; 9] = [
    App::Map,
    App::Trophies,
    App::Camera,
    App::Trainer,
    App::Themes,
    App::Web,
    App::Help,
    App::Quit,
    App::Friends,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Screen {
    #[default]
    Home,
    Themes,
    Trainer,
    Friends,
    /// For so many seconds, and whether they have answered: not known yet at
    /// first.
    Call { friend: Friend, seconds: f32, answered: Option<bool> },
}

#[derive(Resource, Default)]
pub struct Phone {
    screen: Screen,
    cursor: usize,
    contact: usize,
    /// The row of the trainer.
    line: usize,
    /// How far it has come up, 0 to 1.
    up: f32,
    /// Its keys do nothing else until they are let go of.
    keeps_keys: bool,
    shutter: Option<u32>,
    /// What the last thing chosen answers.
    note: String,
    photo: Option<Handle<Image>>,
    developing: Option<Mutex<Receiver<Option<Image>>>>,
}

impl Phone {
    /// Comes up with the trainer on it.
    pub fn open_trainer(&mut self) {
        self.screen = Screen::Trainer;
        self.keeps_keys = true;
        self.cursor = APPS.iter().position(|app| *app == App::Trainer).unwrap_or(0);
        self.note.clear();
        develop_last(self);
    }

    pub fn shows_trainer(&self) -> bool {
        self.screen == Screen::Trainer
    }
}

/// What else the player may have in their hands.
#[derive(SystemParam)]
pub struct Hands<'w> {
    driving: Res<'w, DrivingState>,
    bowling: Res<'w, Bowling>,
    cinema: Res<'w, Cinema>,
    arcade: Res<'w, Arcade>,
}

impl Hands<'_> {
    pub fn free(&self) -> bool {
        self.driving.active.is_none() && self.may_have_trainer()
    }

    /// The trainer also comes up at the wheel and while the player lies on the
    /// ground, but not in front of a film or a game.
    pub fn may_have_trainer(&self) -> bool {
        !(self.bowling.on_the_lane() || self.cinema.playing() || self.arcade.open())
    }
}

/// What the keys want from the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wish {
    way: IVec2,
    yes: bool,
    back: bool,
}

const YES: [KeyCode; 4] = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space, KeyCode::KeyE];
const BACK: [KeyCode; 3] = [KeyCode::KeyF, KeyCode::Backspace, KeyCode::Escape];
const ARROWS: [KeyCode; 4] =
    [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight];

fn is_mine(key: KeyCode) -> bool {
    YES.contains(&key) || BACK.contains(&key) || ARROWS.contains(&key)
}

fn wish(keys: &ButtonInput<KeyCode>) -> Wish {
    let hit = |key| keys.just_pressed(key) as i32;
    Wish {
        way: IVec2::new(
            hit(KeyCode::ArrowRight) - hit(KeyCode::ArrowLeft),
            hit(KeyCode::ArrowDown) - hit(KeyCode::ArrowUp),
        ),
        yes: keys.any_just_pressed(YES),
        back: keys.any_just_pressed(BACK),
    }
}

/// The icon beside this one. Over the edge it goes on at the other side.
fn beside(cursor: usize, way: IVec2) -> usize {
    let place = IVec2::new((cursor % 3) as i32, (cursor / 3) as i32) + way;
    (place.y.rem_euclid(3) * 3 + place.x.rem_euclid(3)) as usize
}

fn turned(number: usize, way: i32, count: usize) -> usize {
    (number as i32 + way).rem_euclid(count as i32) as usize
}

fn photo_folder() -> Option<PathBuf> {
    data_file("photos")
}

/// The first number that is not taken yet.
fn next_photo(folder: &Path) -> PathBuf {
    (1..)
        .map(|number| folder.join(format!("photo-{number:03}.png")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join("photo.png"))
}

fn last_photo(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end.eq_ignore_ascii_case("png")))
        .max_by_key(|path| std::fs::metadata(path).and_then(|data| data.modified()).ok())
}

/// The middle of a photo, in the shape of the phone's screen.
fn develop(path: &Path) -> Option<Image> {
    use bevy::asset::RenderAssetUsages;
    let photo = image::open(path).ok()?;
    let (width, height) = ((SCREEN.x * 3.0) as u32, (SCREEN.y * 3.0) as u32);
    let small = photo.resize_to_fill(width, height, image::imageops::FilterType::Triangle);
    Some(Image::from_dynamic(small, true, RenderAssetUsages::RENDER_WORLD))
}

/// In a thread, as a big picture takes a while.
fn develop_last(phone: &mut Phone) {
    let Some(path) = photo_folder().and_then(|folder| last_photo(&folder)) else {
        phone.photo = None;
        return;
    };
    let (sender, receiver) = channel();
    std::thread::spawn(move || sender.send(develop(&path)));
    phone.developing = Some(Mutex::new(receiver));
}

fn help(settings: &Settings) -> [String; 4] {
    [
        "HORIZON PHONE\nThe arrow keys choose, ENTER or SPACE opens, F goes back.\n\
         You can walk on while you hold it, but not drive."
            .to_string(),
        settings.fill(
            "Get in and out with {enter}, pay with {pay}, start a side job with {job} \
             and look at the map with {map}. {phone} opens this phone, and answers it.\n\
             {crouch} makes you harder to hit, and {dodge} rolls out of the way of bullets.",
        ),
        settings.fill(
            "FRIENDS come when you call them: they follow you, ride with you, go into \
             buildings with you and shoot at whoever is after you. Look at one and press \
             {pay} to give them the gun you hold.\n\
             If one of you goes down, the others help. Friends must come soon, or you die.",
        ),
        "THEMES change the wallpaper.\n\
         The TRAINER opens in Torina City, and in Seaside City once all missions are done."
            .to_string(),
    ]
}

/// Opens, works and closes the phone. Runs before the keys mean anything else.
#[allow(clippy::too_many_arguments)]
pub fn use_phone(
    mut commands: Commands,
    time: Res<Time>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (mut doing, mut settings): (ResMut<Doing>, ResMut<Settings>),
    (mut phone, mut dialogs, mut notices): (ResMut<Phone>, ResMut<Dialogs>, ResMut<Notices>),
    (mut companions, mut trainer, mut view): (
        ResMut<Companions>,
        ResMut<Trainer>,
        ResMut<MapView>,
    ),
    (audio, crime, player, progress): (
        Res<GameAudio>,
        Res<Crime>,
        Res<PlayerState>,
        Res<Progress>,
    ),
    (intro, hands, story, place): (Res<Intro>, Hands, Res<Story>, Res<Place>),
    mut exit: MessageWriter<AppExit>,
) {
    let phone = &mut *phone;
    take_photo(phone, &mut commands, &mut notices, &audio);
    if dialogs.answer(Question::QuitGame) == Some(true) {
        exit.write(AppExit::Success);
    }
    if dialogs.answer(Question::OpenSite) == Some(true) {
        if let Err(error) = crate::mods::open_outside(SITE.as_ref()) {
            warn!("cannot open the browser: {error}");
            phone.note = "NO BROWSER FOUND".into();
        }
    }
    if dialogs.busy() {
        // Behind a question it stays as it is, but not behind a new game.
        if !intro.is_over() || !crime.alive() {
            dialogs.phone = false;
        }
        return;
    }
    // For all of the phone, and for the trainer on it.
    let free = crime.alive() && intro.is_over() && hands.free() && !player.down();
    let trainer_only = !free && crime.alive() && intro.is_over() && hands.may_have_trainer();
    if !dialogs.phone {
        phone.up = 0.0;
        if free && !story.ringing && phone.shutter.is_none() && doing.just_pressed(Action::Phone) {
            dialogs.phone = true;
            phone.keeps_keys = true;
            phone.screen = Screen::Home;
            phone.cursor = 0;
            phone.note.clear();
            develop_last(phone);
            audio.play(Sfx::MenuPick);
        }
        keep_keys(phone, false, &keys, &settings, &mut doing);
        return;
    }
    phone.up = (phone.up + time.delta_secs() / RISES).min(1.0);
    let stays = free || trainer_only && phone.shows_trainer();
    if !stays || doing.pressed(Action::Fire) || doing.pressed(Action::Aim) {
        // Both hands are needed for something else.
        if let Screen::Call { answered: None, .. } = phone.screen {
            audio.play(Sfx::CallEnded);
        }
        dialogs.phone = false;
        keep_keys(phone, false, &keys, &settings, &mut doing);
        return;
    }

    let wish = wish(&keys);
    let mut heard = (wish.way != IVec2::ZERO).then_some(Sfx::MenuMove);
    let mut closes = false;
    match phone.screen {
        Screen::Home => {
            if wish.way != IVec2::ZERO {
                phone.cursor = beside(phone.cursor, wish.way);
                phone.note.clear();
            }
            if wish.back {
                closes = true;
            } else if wish.yes {
                heard = Some(Sfx::MenuPick);
                phone.note.clear();
                match APPS[phone.cursor] {
                    App::Map if place.indoors() => phone.note = "NO SIGNAL IN HERE".into(),
                    App::Map => {
                        view.look_at(player.position());
                        dialogs.map = true;
                        dialogs.phone = false;
                    }
                    App::Trophies => {
                        dialogs.open(achievements::page(&progress));
                        dialogs.phone = false;
                    }
                    App::Camera => {
                        phone.shutter = Some(SHUTTER);
                        dialogs.phone = false;
                        heard = None;
                    }
                    App::Trainer if trainer::unlocked(&progress) => {
                        trainer.forget_note();
                        phone.screen = Screen::Trainer;
                    }
                    App::Trainer => {
                        phone.note = format!("MISSIONS DONE: {} OF {MISSIONS}", progress.missions);
                        heard = Some(Sfx::MenuLeave);
                    }
                    App::Themes => phone.screen = Screen::Themes,
                    App::Web => dialogs.ask(Question::OpenSite, "Launch web browser?"),
                    App::Help => {
                        for page in help(&settings) {
                            dialogs.say(page);
                        }
                    }
                    App::Quit => dialogs.ask(
                        Question::QuitGame,
                        "Exit game, are you sure?\n(Any unsaved progress will be lost)",
                    ),
                    App::Friends => phone.screen = Screen::Friends,
                }
            }
        }
        Screen::Themes => {
            let way = if wish.way.x != 0 { wish.way.x } else { wish.way.y };
            if way != 0 {
                settings.wallpaper = turned(settings.wallpaper, way, WALLPAPERS.len());
            }
            if wish.yes || wish.back {
                heard = Some(if wish.yes { Sfx::MenuPick } else { Sfx::MenuLeave });
                phone.screen = Screen::Home;
            }
        }
        Screen::Trainer => {
            phone.line = turned(phone.line, wish.way.y, Trainer::count());
            if wish.back && trainer_only {
                closes = true;
            } else if wish.back {
                heard = Some(Sfx::MenuLeave);
                phone.screen = Screen::Home;
            } else if wish.yes {
                heard = Some(Sfx::MenuPick);
                trainer.ask(phone.line, 0);
            } else if wish.way.x != 0 {
                trainer.ask(phone.line, wish.way.x);
            }
        }
        Screen::Friends => {
            let way = if wish.way.y != 0 { wish.way.y } else { wish.way.x };
            let contacts = Friend::contacts(progress.hero);
            phone.contact = turned(phone.contact.min(contacts.len() - 1), way, contacts.len());
            let friend = contacts[phone.contact];
            if wish.back {
                heard = Some(Sfx::MenuLeave);
                phone.screen = Screen::Home;
            } else if wish.yes && friend.hero() == progress.hero {
                heard = Some(Sfx::MenuLeave);
            } else if wish.yes {
                heard = Some(Sfx::MenuPick);
                match companions.status(friend) {
                    Status::Here | Status::Comes(_) => companions.send_home(friend),
                    Status::Home | Status::Rests(_) => {
                        heard = Some(Sfx::Calling);
                        phone.screen = Screen::Call { friend, seconds: 0.0, answered: None };
                    }
                }
            }
        }
        Screen::Call { friend, seconds, answered } => {
            let mut answered = answered;
            let seconds = seconds + time.delta_secs();
            if answered.is_none() && seconds > ANSWERS {
                let picks_up = companions.status(friend) == Status::Home;
                answered = Some(picks_up);
                if picks_up {
                    companions.invite(friend, progress.hero);
                } else {
                    audio.play(Sfx::CallEnded);
                }
            }
            let ends = match answered {
                None => f32::MAX,
                Some(true) => ANSWERS + TALKS,
                Some(false) => ANSWERS + NO_ANSWER,
            };
            heard = None;
            phone.screen = Screen::Call { friend, seconds, answered };
            if wish.back || seconds > ends {
                if answered != Some(false) {
                    heard = Some(Sfx::CallEnded);
                }
                phone.screen = Screen::Friends;
            }
        }
    }
    if closes {
        dialogs.phone = false;
        heard = Some(Sfx::MenuLeave);
    }
    if let Some(sound) = heard {
        audio.play(sound);
    }
    keep_keys(phone, dialogs.phone, &keys, &settings, &mut doing);
    // No other part of the game hears of them.
    for key in YES.into_iter().chain(BACK).chain(ARROWS) {
        keys.clear_just_pressed(key);
    }
}

/// While the phone is open, and until its keys have been let go of, nobody
/// jumps or gets into a car because of them.
fn keep_keys(
    phone: &mut Phone,
    open: bool,
    keys: &ButtonInput<KeyCode>,
    settings: &Settings,
    doing: &mut Doing,
) {
    let held = keys.get_pressed().any(|key| is_mine(*key));
    phone.keeps_keys &= open || held || phone.shutter.is_some();
    if !phone.keeps_keys {
        return;
    }
    for action in Action::ALL {
        // Whoever walks with the arrow keys has to stand still for once, but
        // the W of an action that also has an arrow key goes on working.
        let bound = settings.keys(action);
        let down = |mine: bool| {
            bound.iter().flatten().any(|button| {
                matches!(button, Input::Key(key) if is_mine(*key) == mine
                    && (keys.pressed(*key) || keys.just_pressed(*key)))
            })
        };
        if down(true) && !down(false) {
            doing.reset(action);
        }
    }
}

fn take_photo(phone: &mut Phone, commands: &mut Commands, notices: &mut Notices, audio: &GameAudio) {
    let Some(frames) = phone.shutter else { return };
    if frames > 0 {
        phone.shutter = Some(frames - 1);
        return;
    }
    phone.shutter = None;
    audio.play(Sfx::Snap);
    let folder = photo_folder().ok_or_else(|| std::io::Error::other("no home directory"));
    match folder.and_then(|folder| std::fs::create_dir_all(&folder).map(|()| folder)) {
        Ok(folder) => {
            let path = next_photo(&folder);
            info!("photo {}", path.display());
            notices.answer("PHOTO SAVED".into());
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        }
        Err(error) => {
            warn!("cannot keep the photo: {error}");
            notices.answer("THE PHOTO COULD NOT BE SAVED".into());
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum PhonePart {
    Body,
    Wallpaper,
    Home,
    /// The lines at the top and the bottom, over any other page.
    Page,
    Mark,
    Lock,
    Title,
    Foot,
    /// A row of the trainer on the screen, what it is called and is set to.
    Row(usize),
    RowTitle(usize),
    RowValue(usize),
    /// What the row that is chosen does.
    RowDetail,
    /// How far down the list it is.
    Scroll,
    Contact(Friend),
    ContactState(Friend),
    ContactLock(Friend),
    Caller(Friend),
    CallerName,
    CallState,
}

#[derive(Resource)]
pub struct Wallpapers(Vec<Handle<Image>>);

pub fn setup_phone(mut commands: Commands, assets: Res<AssetServer>) {
    let load = |name: &str| -> Handle<Image> { assets.load(format!("textures/{name}.png")) };
    let picture = |name: &str| ImageNode::new(load(name));
    let papers = (0..5).map(|number| load(&format!("s_phnWalls_{number}")));
    commands.insert_resource(Wallpapers(papers.chain([load("phone_miami")]).collect()));
    let spot = |at: Vec2, size: Vec2| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(at.x),
        top: Val::Px(at.y),
        width: Val::Px(size.x),
        height: Val::Px(size.y),
        ..default()
    };
    let words = |text: String, size: f32| {
        (
            Text::new(text),
            TextFont { font_size: FontSize::Px(size), ..default() },
            TextColor(Color::WHITE),
            TextShadow { offset: Vec2::splat(0.6), color: Color::BLACK },
        )
    };
    let middle = TextLayout::justify(Justify::Center);
    let line = |top: f32| spot(Vec2::new(0.0, top), Vec2::new(SCREEN.x, 10.0));
    commands
        .spawn((
            PhonePart::Body,
            picture("phone_body"),
            Visibility::Hidden,
            ZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(-BEYOND.x),
                bottom: Val::Px(-BODY.y),
                width: Val::Px(BODY.x),
                height: Val::Px(BODY.y),
                ..default()
            },
        ))
        .with_children(|body| {
            let whole = spot(Vec2::ZERO, SCREEN);
            body.spawn(Node { overflow: Overflow::clip(), ..spot(SCREEN_AT, SCREEN) }).with_children(|screen| {
                screen.spawn((PhonePart::Wallpaper, picture("s_phnWalls_0"), whole.clone()));
                // Behind the icon, which it frames.
                screen.spawn((
                    PhonePart::Mark,
                    Node {
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..spot(MARK_AT, MARK)
                    },
                    BorderColor::all(Color::srgb(1.0, 0.85, 0.25)),
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.35)),
                ));
                screen.spawn((PhonePart::Home, picture("phone_home"), whole.clone()));
                screen.spawn((PhonePart::Lock, picture("phone_locked"), spot(LOCK_AT, Vec2::splat(25.0))));
                for slot in 0..ROWS {
                    let top = FIRST_ROW + slot as f32 * (ROW + 1.0);
                    screen
                        .spawn((
                            PhonePart::Row(slot),
                            spot(Vec2::new(4.0, top), Vec2::new(96.0, ROW)),
                            BackgroundColor(Color::BLACK),
                        ))
                        .with_children(|row| {
                            row.spawn((
                                PhonePart::RowTitle(slot),
                                words(String::new(), 5.5),
                                TextLayout::no_wrap(),
                                spot(Vec2::new(4.0, 0.8), Vec2::new(90.0, 7.0)),
                            ));
                            row.spawn((
                                PhonePart::RowValue(slot),
                                words(String::new(), 7.0),
                                TextLayout::no_wrap(),
                                spot(Vec2::new(4.0, 7.6), Vec2::new(90.0, 9.0)),
                            ));
                        });
                }
                screen.spawn((
                    PhonePart::RowDetail,
                    words(String::new(), 6.0),
                    middle,
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                    spot(Vec2::new(0.0, 117.5), Vec2::new(SCREEN.x, 15.5)),
                ));
                screen.spawn((
                    PhonePart::Scroll,
                    spot(Vec2::new(102.0, FIRST_ROW), Vec2::new(1.6, 10.0)),
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.7)),
                ));
                for friend in Friend::ALL {
                    screen
                        .spawn((
                            PhonePart::Contact(friend),
                            spot(Vec2::new(5.0, FIRST_CARD), Vec2::new(97.0, CARD)),
                            BackgroundColor(Color::BLACK),
                        ))
                        .with_children(|card| {
                            let middle = CARD / 2.0;
                            card.spawn((
                                picture(&friend.photo()),
                                spot(Vec2::splat(2.0), Vec2::splat(CARD - 4.0)),
                            ));
                            let name = friend.short();
                            card.spawn((
                                words(name.into(), 8.0),
                                spot(Vec2::new(33.0, middle - 11.0), Vec2::new(63.0, 11.0)),
                            ));
                            card.spawn((
                                PhonePart::ContactState(friend),
                                words(String::new(), 6.5),
                                spot(Vec2::new(33.0, middle + 1.0), Vec2::new(63.0, 9.0)),
                            ));
                            card.spawn((
                                PhonePart::ContactLock(friend),
                                picture("phone_locked"),
                                spot(Vec2::new(79.0, middle - 7.0), Vec2::splat(14.0)),
                            ));
                        });
                    screen.spawn((
                        PhonePart::Caller(friend),
                        picture(&friend.photo()),
                        spot(Vec2::new(23.5, 26.0), Vec2::splat(60.0)),
                    ));
                }
                screen.spawn((PhonePart::Title, words(String::new(), 8.0), middle, line(12.0)));
                screen.spawn((PhonePart::CallerName, words(String::new(), 8.5), middle, line(91.0)));
                screen.spawn((PhonePart::CallState, words(String::new(), 7.5), middle, line(106.0)));
                screen.spawn((PhonePart::Foot, words(String::new(), 7.0), middle, line(120.0)));
                screen.spawn((PhonePart::Page, picture("phone_page"), whole));
            });
        });
}

/// The cards of the friends: where the first one begins, and how high they
/// are. A gap follows each.
const FIRST_CARD: f32 = 25.0;
const CARD_GAP: f32 = 1.5;
const CARD: f32 = 22.0;
/// The rows of the trainer: how many fit on the screen, where the first one
/// begins, and how high they are.
const ROWS: usize = 5;
const FIRST_ROW: f32 = 24.0;
const ROW: f32 = 17.5;

/// The first row on the screen, with the chosen one in the middle if there are
/// enough before and after it.
fn first_row(line: usize, count: usize) -> usize {
    line.saturating_sub(ROWS / 2).min(count.saturating_sub(ROWS))
}

const CHOSEN: Color = Color::srgba(0.1, 0.45, 0.8, 0.85);
const NOT_CHOSEN: Color = Color::srgba(0.0, 0.0, 0.0, 0.55);

fn state_line(status: Status) -> &'static str {
    match status {
        Status::Home => "AT HOME",
        Status::Rests(_) => "IN HOSPITAL",
        Status::Comes(_) => "ON THE WAY",
        Status::Here => "WITH YOU",
    }
}

fn foot(phone: &Phone, wallpaper: usize, companions: &Companions, hero: Hero) -> String {
    match phone.screen {
        Screen::Home => phone.note.clone(),
        Screen::Themes if wallpaper == OWN_PHOTO && phone.photo.is_none() => {
            "TAKE A PHOTO FIRST".into()
        }
        Screen::Themes => format!("<  {}  >", WALLPAPERS[wallpaper]),
        Screen::Friends => match Friend::contacts(hero).get(phone.contact) {
            Some(friend) if friend.hero() == hero => "THAT IS YOU".into(),
            Some(friend) if matches!(companions.status(*friend), Status::Here | Status::Comes(_)) => {
                "SEND HOME".into()
            }
            _ => "CALL".into(),
        },
        Screen::Trainer | Screen::Call { .. } => String::new(),
    }
}

#[allow(clippy::type_complexity)]
pub fn show_phone(
    (mut phone, dialogs, settings): (ResMut<Phone>, Res<Dialogs>, Res<Settings>),
    (progress, companions, papers): (Res<Progress>, Res<Companions>, Res<Wallpapers>),
    trainer: Res<Trainer>,
    mut images: ResMut<Assets<Image>>,
    mut parts: Query<(
        &PhonePart,
        &mut Node,
        &mut Visibility,
        Option<&mut Text>,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
    )>,
) {
    let developed = phone.developing.as_ref().and_then(|developing| {
        developing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).try_recv().ok()
    });
    if let Some(photo) = developed {
        phone.developing = None;
        phone.photo = photo.map(|photo| images.add(photo));
    }
    // Under the map or the main menu there is no place for it.
    let open = dialogs.phone && !dialogs.map && !dialogs.menu_open();
    let caller = match phone.screen {
        Screen::Call { friend, seconds, answered } => Some((friend, seconds, answered)),
        _ => None,
    };
    let home = phone.screen == Screen::Home;
    let lines = phone.screen == Screen::Trainer;
    let first = first_row(phone.line, trainer.entries.len());
    for (part, mut node, mut visibility, text, image, background) in &mut parts {
        let mut visible = true;
        let mut say = None;
        match *part {
            PhonePart::Body => {
                visible = open;
                let eased = 1.0 - (1.0 - phone.up).powi(2);
                let bottom = Val::Px(-BODY.y + (BODY.y - BEYOND.y) * eased);
                if node.bottom != bottom {
                    node.bottom = bottom;
                }
            }
            PhonePart::Wallpaper => {
                let paper = papers.0.get(settings.wallpaper).or(phone.photo.as_ref());
                let paper = paper.unwrap_or(&papers.0[0]);
                if let Some(mut image) = image.filter(|image| image.image != *paper) {
                    image.image = paper.clone();
                }
            }
            PhonePart::Home => visible = home,
            PhonePart::Page => visible = !home,
            PhonePart::Mark => {
                visible = home;
                let place = Vec2::new((phone.cursor % 3) as f32, (phone.cursor / 3) as f32);
                let at = MARK_AT + place * NEXT;
                let (left, top) = (Val::Px(at.x), Val::Px(at.y));
                if (node.left, node.top) != (left, top) {
                    (node.left, node.top) = (left, top);
                }
            }
            PhonePart::Lock => visible = home && !trainer::unlocked(&progress),
            PhonePart::Title => {
                say = Some(match phone.screen {
                    Screen::Home => String::new(),
                    Screen::Themes => "THEMES".into(),
                    Screen::Trainer => "TRAINER".into(),
                    Screen::Friends => "FRIENDS".into(),
                    Screen::Call { .. } => "CALL".into(),
                })
            }
            PhonePart::Foot => say = Some(foot(&phone, settings.wallpaper, &companions, progress.hero)),
            PhonePart::Row(slot) => {
                visible = lines && first + slot < trainer.entries.len();
                let chosen = first + slot == phone.line;
                let colour = if chosen { CHOSEN } else { NOT_CHOSEN };
                if let Some(mut background) = background {
                    background.set_if_neq(BackgroundColor(colour));
                }
            }
            PhonePart::RowTitle(slot) if lines => {
                say = trainer.entries.get(first + slot).map(|entry| entry.title.to_string());
            }
            PhonePart::RowValue(slot) if lines => {
                say = trainer.entries.get(first + slot).map(|entry| match entry.turns {
                    true => format!("< {} >", entry.value),
                    false => entry.value.clone(),
                });
            }
            PhonePart::RowTitle(_) | PhonePart::RowValue(_) => {}
            PhonePart::RowDetail => {
                visible = lines;
                say = trainer.entries.get(phone.line).map(|entry| entry.detail.clone());
            }
            PhonePart::Scroll => {
                visible = lines;
                let whole = ROWS as f32 * (ROW + 1.0) - 1.0;
                let count = trainer.entries.len().max(ROWS) as f32;
                let (top, high) = (
                    Val::Px(FIRST_ROW + whole * first as f32 / count),
                    Val::Px(whole * ROWS as f32 / count),
                );
                if (node.top, node.height) != (top, high) {
                    (node.top, node.height) = (top, high);
                }
            }
            PhonePart::Contact(friend) => {
                let contacts = Friend::contacts(progress.hero);
                let row = contacts.iter().position(|other| *other == friend);
                visible = phone.screen == Screen::Friends && row.is_some();
                let top = FIRST_CARD + row.unwrap_or(0) as f32 * (CARD + CARD_GAP);
                if node.top != Val::Px(top) {
                    node.top = Val::Px(top);
                }
                let colour = if row == Some(phone.contact) { CHOSEN } else { NOT_CHOSEN };
                if let Some(mut background) = background {
                    background.set_if_neq(BackgroundColor(colour));
                }
            }
            PhonePart::ContactState(friend) => {
                let me = friend.hero() == progress.hero;
                say = Some(if me { "LOCKED" } else { state_line(companions.status(friend)) }.into());
            }
            PhonePart::ContactLock(friend) => visible = friend.hero() == progress.hero,
            PhonePart::Caller(friend) => {
                visible = caller.is_some_and(|(calls, ..)| calls == friend);
            }
            PhonePart::CallerName => {
                visible = caller.is_some();
                say = caller.map(|(friend, ..)| friend.name().to_uppercase());
            }
            PhonePart::CallState => {
                visible = caller.is_some();
                say = caller.map(|(_, seconds, answered)| match answered {
                    None => format!("CALLING{}", ".".repeat((seconds * 2.5) as usize % 4)),
                    Some(true) => format!("0:{:02}", (seconds - ANSWERS) as u32),
                    Some(false) => "NO ANSWER".into(),
                });
            }
        }
        if let (Some(mut text), Some(say)) = (text, say) {
            if **text != say {
                **text = say;
            }
        }
        let wanted = match (visible, *part) {
            (true, PhonePart::Body) => Visibility::Visible,
            (true, _) => Visibility::Inherited,
            (false, _) => Visibility::Hidden,
        };
        visibility.set_if_neq(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cities::City;
    use crate::heroes::Hero;

    #[test]
    fn every_icon_can_be_reached_and_left() {
        assert_eq!(APPS.len(), 9);
        for cursor in 0..9 {
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = beside(cursor, way);
                assert!(next < 9 && next != cursor);
                assert_eq!(beside(next, -way), cursor);
            }
        }
        assert_eq!(beside(0, IVec2::Y), 3);
        assert_eq!(beside(2, IVec2::X), 0);
        assert_eq!(APPS[beside(beside(0, IVec2::NEG_X), IVec2::NEG_Y)], App::Friends);
    }

    #[test]
    fn the_wallpapers_go_round() {
        assert_eq!(turned(0, -1, WALLPAPERS.len()), OWN_PHOTO);
        assert_eq!(turned(OWN_PHOTO, 1, WALLPAPERS.len()), 0);
    }

    #[test]
    fn its_pictures_are_there() {
        let textures = crate::modelfmt::asset_root().join("textures");
        let own = ["body", "home", "page", "locked", "miami"].map(|name| format!("phone_{name}"));
        let papers = (0..5).map(|number| format!("s_phnWalls_{number}"));
        for name in own.into_iter().chain(papers).chain(Friend::ALL.map(Friend::photo)) {
            assert!(image::open(textures.join(format!("{name}.png"))).is_ok(), "{name}");
        }
    }

    #[test]
    fn the_trainer_has_to_be_earned_in_seaside_only() {
        let mut progress = Progress::new(Hero::Eric, City::Seaside);
        assert!(!trainer::unlocked(&progress));
        progress.missions = MISSIONS - 1;
        assert!(!trainer::unlocked(&progress));
        progress.missions = MISSIONS;
        assert!(trainer::unlocked(&progress));
        assert!(trainer::unlocked(&Progress::new(Hero::Franky, City::Torina)));
    }

    #[test]
    fn every_row_of_the_trainer_comes_on_the_screen() {
        let count = Trainer::count();
        for line in 0..count {
            let first = first_row(line, count);
            assert!((first..first + ROWS).contains(&line) && first + ROWS <= count, "{line}");
        }
        assert_eq!((first_row(0, count), first_row(count - 1, count)), (0, count - ROWS));
        let mut phone = Phone::default();
        phone.open_trainer();
        assert!(phone.shows_trainer() && APPS[phone.cursor] == App::Trainer);
        // The rows end above what is said about them, and the cards above the foot.
        assert!(FIRST_ROW + ROWS as f32 * (ROW + 1.0) <= 117.5);
        assert!(FIRST_CARD + 4.0 * (CARD + CARD_GAP) <= 120.0);
    }

    #[test]
    fn its_keys_do_nothing_else() {
        let settings = Settings::default();
        let mut phone = Phone { keeps_keys: true, ..default() };
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut doing = Doing::default();
        let press = |doing: &mut Doing| {
            for action in [Action::Jump, Action::Phone, Action::Forward] {
                doing.release(action);
                doing.press(action);
            }
        };
        keys.press(KeyCode::Space);
        press(&mut doing);
        keep_keys(&mut phone, true, &keys, &settings, &mut doing);
        assert!(!doing.pressed(Action::Jump));
        assert!(doing.pressed(Action::Forward), "one can walk on");
        keys.press(KeyCode::ArrowUp);
        press(&mut doing);
        keep_keys(&mut phone, true, &keys, &settings, &mut doing);
        assert!(!doing.just_pressed(Action::Phone));
        // W drives on, though the arrow key does the same.
        keys.press(KeyCode::KeyW);
        doing.press(Action::Accelerate);
        keep_keys(&mut phone, true, &keys, &settings, &mut doing);
        assert!(doing.pressed(Action::Accelerate));
        keys.release(KeyCode::KeyW);
        keys.release(KeyCode::ArrowUp);
        keys.clear();
        // Closed, but the key is still down.
        press(&mut doing);
        keep_keys(&mut phone, false, &keys, &settings, &mut doing);
        assert!(!doing.pressed(Action::Jump));
        keys.release(KeyCode::Space);
        press(&mut doing);
        keep_keys(&mut phone, false, &keys, &settings, &mut doing);
        assert!(doing.pressed(Action::Jump));
    }

    #[test]
    fn photos_do_not_replace_each_other() {
        let folder = std::env::temp_dir().join(format!("crimelife3-photos-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(last_photo(&folder), None);
        let first = next_photo(&folder);
        image::RgbImage::from_pixel(640, 360, image::Rgb([9, 90, 200])).save(&first).unwrap();
        assert_ne!(next_photo(&folder), first);
        assert_eq!(last_photo(&folder), Some(first.clone()));
        let paper = develop(&first).unwrap();
        assert_eq!((paper.width(), paper.height()), (321, 426));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
