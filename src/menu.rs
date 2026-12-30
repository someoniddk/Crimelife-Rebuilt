//! The main menu, which is also the menu behind Escape.
//!
//! The splash screen, the spotlight that wanders over the name of the game, the
//! skyline in its round window, the buttons and the five slots are those of the
//! original's rooms `_Intro`, `MainMenu`, `LoadRoom1` and `SaveRoom1`, at their
//! places on its screen of 640 by 480. Settings and credits are new, and so is the
//! choice of who to play and where.

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::audio::{GameAudio, Sfx, Track};
use crate::controls::{Action, Input};
use crate::cities::City;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::heroes::Hero;
use crate::intro::Route;
use crate::mixer::Bus;
use crate::modelfmt::asset;
use crate::pad::{layout, Pad};
use crate::progress::{bare_run, Begin, Beginning, Found, Place, Shelf, SLOTS};
use crate::radio::{folder_name, Radio, Shelf as Music, Source};
use crate::settings::{Settings, CROWDS, DISTANCES, GORE, LIMITS, MOUSE_RANGE, NEAR_TO_FAR, PRESETS, RAGDOLLS, RESOLUTIONS, SIZES, SMOOTHING, STEP, WEATHER};

/// "Livin' the Crime Life"
pub const THEME: &str = "audio/theme.ogg";
pub const SIZE: Vec2 = Vec2::new(640.0, 480.0);

/// Steps of the original's rooms: 30 a second for the splash screen, 60 for the
/// menu.
const SPLASH_SECONDS: f32 = 170.0 / 30.0;
/// `path_start(path176, 6)`
const SPOT_SPEED: f32 = 6.0 * 60.0;
const SPOT_ROUTE: [[f32; 2]; 21] = [
    [480.0, 256.0],
    [352.0, 224.0],
    [256.0, 160.0],
    [176.0, 16.0],
    [112.0, -112.0],
    [64.0, -128.0],
    [32.0, -96.0],
    [80.0, 160.0],
    [192.0, 288.0],
    [288.0, 288.0],
    [400.0, 128.0],
    [368.0, 48.0],
    [320.0, 0.0],
    [256.0, 0.0],
    [128.0, 80.0],
    [32.0, 208.0],
    [-80.0, 208.0],
    [-144.0, 128.0],
    [-128.0, 48.0],
    [0.0, 32.0],
    [560.0, 48.0],
];
const SPOT_SIZE: f32 = 128.0;
const LOGO: [f32; 4] = [8.0, 4.0, 300.0, 89.6];
const LOGO_PICTURE: &str = "logo";
/// The hidden button of the page of heroes: a dark corner, right of the way
/// back, but too far from the cards to get there by accident.
const SECRET: [f32; 4] = [586.0, 442.0, 28.0, 28.0];
/// The middle of the round window, and the skyline that passes behind it at
/// `background_hspeed = 0.4`.
const WINDOW: Vec2 = Vec2::new(528.0, 64.0);
const SKYLINE: Vec2 = Vec2::new(333.0, 100.0);
const SKYLINE_SPEED: f32 = 0.4 * 60.0;

/// The pages of the settings.
const TABS: [(&str, Page); 6] = [
    ("CONTROLS", Page::Controls),
    ("CONTROLLER", Page::Controller),
    ("GRAPHICS", Page::Graphics),
    ("PERFORMANCE", Page::Performance),
    ("AUDIO", Page::Audio),
    ("MODS", Page::Mods),
];
const TAB_GAP: f32 = 4.0;

/// Whoever wears a headset has no keys to choose.
fn tabs() -> [(&'static str, Page); 6] {
    #[cfg_attr(not(feature = "vr"), allow(unused_mut))]
    let mut tabs = TABS;
    #[cfg(feature = "vr")]
    if crate::in_headset() {
        tabs[0] = ("HEADSET", Page::Headset);
    }
    tabs
}

/// Where a tab begins and how wide it is. Long words get more of the 520 there
/// are.
fn tab(number: usize) -> (f32, f32) {
    let letters = |tabs: &[(&str, Page)]| tabs.iter().map(|(label, _)| label.len() + 4).sum::<usize>() as f32;
    let share = (520.0 + TAB_GAP) / letters(&tabs());
    let (before, own) = (letters(&tabs()[..number]) * share, letters(&tabs()[number..=number]) * share);
    (60.0 + before, own - TAB_GAP)
}
/// The page of mods shows this many at once.
const MOD_ROWS: usize = 5;
const MOD_TOP: f32 = 148.0;
const MOD_ROW: f32 = 52.0;
/// Where the page about the controller lists its buttons.
const LAYOUT_TOP: f32 = 232.0;
const LAYOUT_LINE: f32 = 17.0;

/// Where the page of keys shows its lines.
const LIST_TOP: f32 = 132.0;
const LIST_LINE: f32 = 19.0;
const LIST_LINES: usize = 15;

const CREDITS_TOP: f32 = 104.0;
const CREDITS_HEIGHT: f32 = 336.0;
const CREDITS_SPEED: f32 = 26.0;

const FADE_SECONDS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Splash,
    Spotlight,
    Main,
    /// Who to play, and then where.
    Hero,
    City,
    Pause,
    Load,
    Save,
    Controls,
    #[cfg(feature = "vr")]
    Headset,
    Controller,
    Graphics,
    Performance,
    Audio,
    Mods,
    Credits,
}

impl Page {
    fn settings(self) -> bool {
        tabs().iter().any(|(_, page)| *page == self)
    }
}

/// A mod as the page of mods shows it.
#[derive(Clone, Debug, PartialEq)]
struct ModLine {
    folder: String,
    name: String,
    /// "1.0 by Someone".
    byline: String,
    /// What it is about, or what is wrong with its files.
    detail: String,
    trouble: bool,
    contents: String,
    /// Chosen on the page, and as it was when the game started.
    on: bool,
    was_on: bool,
}

impl ModLine {
    fn of(found: &crate::mods::ModInfo) -> Self {
        let byline = match (found.version.is_empty(), found.author.is_empty()) {
            (true, true) => String::new(),
            (false, true) => found.version.clone(),
            (true, false) => format!("by {}", found.author),
            (false, false) => format!("{} by {}", found.version, found.author),
        };
        let (detail, trouble) = match found.problems.first() {
            Some(problem) => (problem.clone(), true),
            None => (found.description.clone(), false),
        };
        Self {
            folder: found.folder.clone(),
            name: found.name.clone(),
            byline,
            detail,
            trouble,
            contents: found.contents(),
            on: found.enabled,
            was_on: found.enabled,
        }
    }
}

/// Something to make sure of.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Quit,
    /// Back to the main menu from the pause.
    Leave,
    New,
    Load(Place),
    Overwrite(usize),
    ResetKeys,
}

#[derive(Clone, Debug, PartialEq)]
enum Deed {
    New,
    Play(Hero),
    /// Between the heroes of Crimelife and those of Miami Traffic 3.
    Miami,
    Go(City),
    Open(Page),
    Back,
    Resume,
    /// Choose the folder with the player's music.
    Import,
    /// Open the mods folder in the file manager.
    OpenMods,
    Ask(Ask),
    Yes,
    No,
}

/// Settings with a few choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Fullscreen,
    Size,
    Preset,
    Resolution,
    Distance,
    Smoothing,
    Weather,
    Falling,
    Limit,
    Gore,
    Crowd,
    Ragdolls,
    Vsync,
    Fps,
    UpsideDown,
    StickUpsideDown,
    /// A line of `vr::control::Comfort`.
    #[cfg(feature = "vr")]
    Headset(usize),
    Radio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slide {
    Master,
    Volume(Bus),
    Mouse,
    Stick,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Button(String, Deed),
    /// The page that is open, and the ones beside it.
    Tab(&'static str, Page),
    File(Place),
    /// A picture of somebody, and one of a town.
    Hero(Hero),
    /// Nothing is to be seen of it until it is chosen.
    Secret,
    City(City),
    Choice(Choice),
    Slide(Slide),
    Key(Action, usize),
    Scroll(i32),
    /// One of `MainMenu::mods`.
    Mod(usize),
}

/// Something to click on: left, top, width and height.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    area: [f32; 4],
    what: What,
    /// Line of the list of keys.
    line: Option<usize>,
}

impl Item {
    fn middle(&self) -> Vec2 {
        let [left, top, width, height] = self.area;
        Vec2::new(left + width / 2.0, top + height / 2.0)
    }

    /// Its place for those who use the keys: the lines of a list that are out of
    /// sight still come before the buttons below it.
    fn order(&self) -> Vec2 {
        let Vec2 { x, y } = self.middle();
        match self.line {
            Some(line) => Vec2::new(x, LIST_TOP + (line as f32 + 0.5) * LIST_LINE),
            None if y > LIST_TOP + LIST_LINES as f32 * LIST_LINE => Vec2::new(x, y + 1000.0),
            None => Vec2::new(x, y),
        }
    }

    fn holds(&self, at: Vec2) -> bool {
        let [left, top, width, height] = self.area;
        (left..left + width).contains(&at.x) && (top..top + height).contains(&at.y)
    }
}

/// Lines of the page of keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Heading(&'static str),
    Mouse,
    UpsideDown,
    Key(Action),
}

fn lines() -> Vec<Line> {
    let mut lines = vec![Line::Heading("MOUSE"), Line::Mouse, Line::UpsideDown];
    for action in Action::ALL {
        match action {
            Action::Forward => lines.push(Line::Heading("ON FOOT")),
            Action::Accelerate => lines.push(Line::Heading("IN A VEHICLE")),
            Action::Enter => lines.push(Line::Heading("EVERYWHERE")),
            Action::PutAway => lines.push(Line::Heading("WEAPONS")),
            _ => {}
        }
        lines.push(Line::Key(action));
    }
    lines
}

#[derive(Resource)]
pub struct MainMenu {
    page: Option<Page>,
    /// The game has begun; this is a pause.
    in_game: bool,
    /// Number of the chosen item.
    cursor: usize,
    /// First line on the page of keys.
    scroll: usize,
    ask: Option<Ask>,
    /// The place of a key that waits for its new button.
    waiting: Option<(Action, usize)>,
    dragging: Option<Slide>,
    note: String,
    shelf: Shelf,
    slot: Option<usize>,
    /// Who has been chosen for the new game.
    hero: Hero,
    /// The hidden button has been found: the two from Miami can be chosen.
    miami: bool,
    /// Seconds since the page was opened.
    clock: f32,
    skyline: f32,
    pointer: Option<Vec2>,
    /// A click has changed the page, so something else is under the mouse now.
    look_again: bool,
    route: Route,
    theme: Track,
    loud: f32,
    /// The player wants to choose a folder.
    import: bool,
    /// The player has left the game for the main menu.
    restart: bool,
    /// The mods that were there when the game started.
    mods: Vec<ModLine>,
}

impl Default for MainMenu {
    fn default() -> Self {
        let title = !bare_run();
        // Coming back from a game that was left goes straight to the menu.
        let again = std::env::var_os(BACK_TO_MENU).is_some();
        Self {
            page: title.then_some(if again { Page::Main } else { Page::Splash }),
            in_game: !title,
            cursor: 0,
            scroll: 0,
            ask: None,
            waiting: None,
            dragging: None,
            note: String::new(),
            shelf: Shelf::default(),
            slot: None,
            hero: Hero::default(),
            miami: false,
            clock: 0.0,
            skyline: 0.0,
            pointer: None,
            look_again: false,
            route: Route::new(&SPOT_ROUTE),
            theme: Track::Off,
            loud: 0.0,
            import: false,
            restart: false,
            mods: crate::mods::installed().iter().map(ModLine::of).collect(),
        }
    }
}

/// Set for a game that starts again because the last one was left.
pub const BACK_TO_MENU: &str = "CL3_MAIN_MENU";

/// Everything of a game lives in this process, so a fresh one is the only clean
/// way back to the main menu. It begins there, without the title.
fn start_again() -> std::io::Result<()> {
    #[cfg(target_os = "android")]
    return crate::android::start_again();
    #[cfg(not(target_os = "android"))]
    std::process::Command::new(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .env(BACK_TO_MENU, "1")
        // Whoever leaves for the main menu wants to see it, also in a test run.
        .env_remove("CL3_SHOT")
        .env_remove("CL3_FREEZE")
        .spawn()
        .map(|_| ())
}

/// Run condition: the game has begun.
pub fn not_at_title(menu: Res<MainMenu>) -> bool {
    menu.in_game
}

impl MainMenu {
    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }

    /// Opened from within the game.
    pub fn is_pause(&self) -> bool {
        self.in_game
    }

    /// Before the main menu, where any key goes on.
    pub fn at_title(&self) -> bool {
        matches!(self.page, Some(Page::Splash | Page::Spotlight))
    }

    pub fn waits_for_key(&self) -> bool {
        self.waiting.is_some()
    }

    /// Let the player choose where to save.
    pub fn choose_slot(&mut self) {
        self.slot = None;
        self.open(Page::Save);
    }

    /// The slot that was chosen, once.
    pub fn chosen_slot(&mut self) -> Option<usize> {
        self.slot.take_if(|_| self.page.is_none())
    }

    /// Whether the player wants to choose a folder, once.
    pub fn take_import(&mut self) -> bool {
        std::mem::take(&mut self.import)
    }

    fn open(&mut self, page: Page) {
        if matches!(page, Page::Load | Page::Save | Page::Main) {
            self.shelf = Shelf::look();
        }
        self.page = Some(page);
        (self.cursor, self.scroll, self.clock) = (0, 0, 0.0);
        (self.ask, self.waiting, self.dragging) = (None, None, None);
        self.note.clear();
    }

    fn close(&mut self) {
        self.page = None;
        self.in_game = true;
        (self.ask, self.waiting, self.dragging) = (None, None, None);
    }

    /// Whom one can choose from right now.
    fn heroes(&self) -> [Hero; 2] {
        if self.miami { Hero::MIAMI } else { Hero::CRIMELIFE }
    }

    /// The page this one was opened from.
    fn back(&mut self) {
        let home = if self.in_game { Page::Pause } else { Page::Main };
        match self.page {
            Some(Page::Pause | Page::Save) => self.close(),
            Some(Page::City) => {
                self.open(Page::Hero);
                self.cursor = self.heroes().iter().position(|hero| *hero == self.hero).unwrap_or(0);
            }
            // Back to the others first.
            Some(Page::Hero) if self.miami => {
                self.miami = false;
                self.open(Page::Hero);
            }
            Some(page) => {
                self.open(home);
                // The cursor stays on the button that led there.
                let items = self.items();
                self.cursor = items
                    .iter()
                    .position(|item| match item.what {
                        What::Button(_, Deed::Open(to)) => {
                            to == page || (to.settings() && page.settings())
                        }
                        _ => false,
                    })
                    .unwrap_or(0);
            }
            None => {}
        }
    }

    /// Everything on the page that can be chosen.
    fn items(&self) -> Vec<Item> {
        let item = |area, what| Item { area, what, line: None };
        // Like `sprite6437`, which is drawn around its middle.
        let button = |x: f32, y: f32, width: f32, label: &str, deed| {
            let area = [x - width / 2.0, y - 14.0, width, 28.0];
            item(area, What::Button(label.to_string(), deed))
        };
        let leave = |label| button(320.0, 456.0, 116.0, label, Deed::Back);
        let Some(page) = self.page else { return Vec::new() };
        if self.ask.is_some() {
            return vec![
                button(250.0, 290.0, 85.0, "YES", Deed::Yes),
                button(390.0, 290.0, 85.0, "NO", Deed::No),
            ];
        }
        let quit = |y| button(112.0, y, 85.0, "QUIT", Deed::Ask(Ask::Quit));
        let mut items = Vec::new();
        if page.settings() {
            for (number, (label, page)) in tabs().into_iter().enumerate() {
                let (left, width) = tab(number);
                let area = [left, 98.0, width, 24.0];
                items.push(item(area, What::Tab(label, page)));
            }
        }
        let card = |number: usize| [60.0 + number as f32 * 270.0, 104.0, 250.0, 322.0];
        let row = |number: usize| [60.0, 146.0 + number as f32 * 36.0, 520.0, 28.0];
        match page {
            Page::Splash | Page::Spotlight => {}
            Page::Main => items.extend([
                button(112.0, 160.0, 150.0, "NEW GAME", Deed::New),
                button(112.0, 208.0, 150.0, "LOAD GAME", Deed::Open(Page::Load)),
                button(112.0, 256.0, 150.0, "SETTINGS", Deed::Open(tabs()[0].1)),
                button(112.0, 304.0, 150.0, "CREDITS", Deed::Open(Page::Credits)),
                quit(348.0),
            ]),
            Page::Hero => {
                for (number, hero) in self.heroes().into_iter().enumerate() {
                    items.push(item(card(number), What::Hero(hero)));
                }
                items.push(leave("RETURN"));
                items.push(item(SECRET, What::Secret));
            }
            Page::City => {
                for (number, city) in City::ALL.into_iter().enumerate() {
                    items.push(item(card(number), What::City(city)));
                }
                items.push(leave("RETURN"));
            }
            Page::Pause => items.extend([
                button(112.0, 160.0, 150.0, "RESUME", Deed::Resume),
                button(112.0, 208.0, 150.0, "SETTINGS", Deed::Open(tabs()[0].1)),
                button(112.0, 256.0, 150.0, "CREDITS", Deed::Open(Page::Credits)),
                button(112.0, 304.0, 150.0, "MAIN MENU", Deed::Ask(Ask::Leave)),
                quit(348.0),
            ]),
            Page::Load => {
                for (number, place) in Place::ALL.into_iter().enumerate() {
                    let area = [60.0, 98.0 + number as f32 * 47.0, 520.0, 40.0];
                    items.push(item(area, What::File(place)));
                }
                items.push(leave("RETURN"));
            }
            Page::Save => {
                for number in 0..SLOTS {
                    let area = [60.0, 104.0 + number as f32 * 66.0, 520.0, 48.0];
                    items.push(item(area, What::File(Place::Slot(number))));
                }
                items.push(leave("RETURN"));
            }
            Page::Controls => {
                for (number, line) in lines().into_iter().enumerate() {
                    let top = LIST_TOP + (number as f32 - self.scroll as f32) * LIST_LINE;
                    let mut add = |area, what| {
                        items.push(Item { area, what, line: Some(number) });
                    };
                    let whole = [60.0, top, 500.0, LIST_LINE - 1.0];
                    match line {
                        Line::Heading(_) => {}
                        Line::Mouse => add(whole, What::Slide(Slide::Mouse)),
                        Line::UpsideDown => add(whole, What::Choice(Choice::UpsideDown)),
                        Line::Key(action) => {
                            for place in 0..2 {
                                let left = 290.0 + place as f32 * 138.0;
                                add([left, top, 132.0, LIST_LINE - 1.0], What::Key(action, place));
                            }
                        }
                    }
                }
                items.push(item([566.0, LIST_TOP, 20.0, 20.0], What::Scroll(-1)));
                let bottom = LIST_TOP + LIST_LINES as f32 * LIST_LINE - 21.0;
                items.push(item([566.0, bottom, 20.0, 20.0], What::Scroll(1)));
                items.push(button(232.0, 456.0, 150.0, "RESET KEYS", Deed::Ask(Ask::ResetKeys)));
                items.push(button(408.0, 456.0, 116.0, "RETURN", Deed::Back));
            }
            #[cfg(feature = "vr")]
            Page::Headset => {
                for line in 0..crate::vr::control::Comfort::ROWS {
                    items.push(item(row(line), What::Choice(Choice::Headset(line))));
                }
                items.push(leave("RETURN"));
            }
            Page::Controller => {
                items.push(item(row(0), What::Slide(Slide::Stick)));
                items.push(item([60.0, 176.0, 520.0, 28.0], What::Choice(Choice::StickUpsideDown)));
                items.push(leave("RETURN"));
            }
            Page::Graphics => {
                let choices = [
                    Choice::Fullscreen,
                    Choice::Size,
                    Choice::Gore,
                    Choice::Crowd,
                    Choice::Ragdolls,
                    Choice::Fps,
                ];
                // A phone has no window, only its whole screen.
                let first = if cfg!(target_os = "android") || crate::in_headset() { 2 } else { 0 };
                for (number, choice) in choices.into_iter().skip(first).enumerate() {
                    items.push(item(row(number), What::Choice(choice)));
                }
                items.push(leave("RETURN"));
            }
            Page::Performance => {
                let choices = [
                    Choice::Preset,
                    Choice::Resolution,
                    Choice::Distance,
                    Choice::Smoothing,
                    Choice::Weather,
                    Choice::Falling,
                    Choice::Limit,
                    Choice::Vsync,
                ];
                // A headset has its own size of the picture and its own beat.
                let fits = |choice: &Choice| {
                    !crate::in_headset() || !matches!(choice, Choice::Resolution | Choice::Limit | Choice::Vsync)
                };
                for (number, choice) in choices.into_iter().filter(fits).enumerate() {
                    items.push(item(row(number), What::Choice(choice)));
                }
                items.push(leave("RETURN"));
            }
            Page::Audio => {
                let slides =
                    std::iter::once(Slide::Master).chain(Bus::ALL.into_iter().map(Slide::Volume));
                for (number, slide) in slides.enumerate() {
                    items.push(item(row(number), What::Slide(slide)));
                }
                items.push(item(row(5), What::Choice(Choice::Radio)));
                items.push(button(145.0, 376.0, 170.0, IMPORT, Deed::Import));
                items.push(leave("RETURN"));
            }
            Page::Mods => {
                let shown = self.mods.len().min(MOD_ROWS);
                for row in 0..shown {
                    let area = [60.0, MOD_TOP + row as f32 * MOD_ROW, 500.0, MOD_ROW - 6.0];
                    items.push(item(area, What::Mod(self.scroll + row)));
                }
                if self.mods.len() > MOD_ROWS {
                    items.push(item([566.0, MOD_TOP, 20.0, 20.0], What::Scroll(-1)));
                    let bottom = MOD_TOP + MOD_ROWS as f32 * MOD_ROW - 26.0;
                    items.push(item([566.0, bottom, 20.0, 20.0], What::Scroll(1)));
                }
                items.push(button(232.0, 456.0, 170.0, "OPEN FOLDER", Deed::OpenMods));
                items.push(button(408.0, 456.0, 116.0, "RETURN", Deed::Back));
            }
            Page::Credits => items.push(leave("RETURN")),
        }
        items
    }

    /// Turns a mod on or off for the next start.
    fn toggle_mod(&mut self, number: usize) {
        let Some(line) = self.mods.get_mut(number) else { return };
        line.on = !line.on;
        let (folder, on) = (line.folder.clone(), line.on);
        let saved = crate::mods::folder()
            .ok_or_else(|| "There is no folder for the saved games".to_string())
            .and_then(|dir| crate::mods::set_enabled(&dir, &folder, on).map_err(|error| error.to_string()));
        if let Err(error) = saved {
            self.note = format!("Cannot save the choice: {error}");
        }
    }

    fn shown(&self, item: &Item) -> bool {
        item.line.is_none_or(|line| (self.scroll..self.scroll + LIST_LINES).contains(&line))
    }

    fn last_scroll(&self) -> usize {
        if self.page == Some(Page::Mods) {
            return self.mods.len().saturating_sub(MOD_ROWS);
        }
        lines().len().saturating_sub(LIST_LINES)
    }

    fn scroll_by(&mut self, lines: i32) {
        self.scroll = self.scroll.saturating_add_signed(lines as isize).min(self.last_scroll());
    }

    /// Keeps the chosen line on the page, and the heading above it.
    fn follow_cursor(&mut self, items: &[Item]) {
        if let Some(line) = items.get(self.cursor).and_then(|item| item.line) {
            let top = line.saturating_sub(1);
            self.scroll = self.scroll.clamp((line + 1).saturating_sub(LIST_LINES), top);
        }
    }

    /// Next item in a direction, for those who use the keys.
    fn neighbour(&self, items: &[Item], way: IVec2) -> usize {
        let Some(from) = items.get(self.cursor) else { return 0 };
        let here = from.order();
        let usable = |item: &Item| !matches!(item.what, What::Scroll(_));
        let others = || {
            items
                .iter()
                .enumerate()
                .filter(|(number, item)| *number != self.cursor && usable(item))
        };
        if way.x != 0 {
            return others()
                .map(|(number, item)| (number, item.order() - here))
                .filter(|(_, off)| off.y.abs() < 8.0 && off.x * way.x as f32 > 1.0)
                .min_by(|a, b| a.1.x.abs().total_cmp(&b.1.x.abs()))
                .map_or(self.cursor, |(number, _)| number);
        }
        let way = way.y as f32;
        let cost = |off: Vec2| off.y.abs() * 4.0 + off.x.abs();
        others()
            .map(|(number, item)| (number, item.order() - here))
            .filter(|(_, off)| off.y * way > 4.0)
            .min_by(|a, b| cost(a.1).total_cmp(&cost(b.1)))
            .or_else(|| {
                // Around to the other end.
                others()
                    .map(|(number, item)| (number, item.order() - here))
                    .max_by(|a, b| {
                        let far = |off: Vec2| -off.y * way * 4.0 - off.x.abs();
                        far(a.1).total_cmp(&far(b.1))
                    })
            })
            .map_or(self.cursor, |(number, _)| number)
    }
}

fn turn(choice: Choice, way: i32, settings: &mut Settings) {
    let round = |number: usize, count: usize| {
        (number as i32 + way).rem_euclid(count as i32) as usize
    };
    match choice {
        Choice::Fullscreen => settings.fullscreen ^= true,
        Choice::Size => settings.size = round(settings.size, SIZES.len()),
        Choice::Distance => {
            let place = NEAR_TO_FAR.iter().position(|number| *number == settings.distance).unwrap_or(0);
            settings.distance = NEAR_TO_FAR[round(place, NEAR_TO_FAR.len())];
        }
        Choice::Preset => {
            // From a mixture of one's own to the lowest or the highest.
            let last = PRESETS.len() - 1;
            let from = settings.preset().unwrap_or(if way > 0 { last } else { 0 });
            settings.use_preset(round(from, PRESETS.len()));
        }
        Choice::Resolution => settings.resolution = round(settings.resolution, RESOLUTIONS.len()),
        Choice::Limit => settings.limit = round(settings.limit, LIMITS.len()),
        Choice::Weather => settings.weather = round(settings.weather, WEATHER.len()),
        Choice::Falling => settings.falling = round(settings.falling, RAGDOLLS.len()),
        Choice::Smoothing => settings.smoothing = round(settings.smoothing, SMOOTHING.len()),
        Choice::Gore => settings.gore = round(settings.gore, GORE.len()),
        Choice::Crowd => settings.crowd = round(settings.crowd, CROWDS.len()),
        Choice::Ragdolls => settings.ragdolls ^= true,
        Choice::Vsync => settings.vsync ^= true,
        Choice::Fps => settings.show_fps ^= true,
        Choice::UpsideDown => settings.upside_down ^= true,
        Choice::StickUpsideDown => settings.stick_upside_down ^= true,
        #[cfg(feature = "vr")]
        Choice::Headset(line) => settings.headset.change(line, way),
        Choice::Radio => {
            settings.radio = Source::ALL[round(settings.radio as usize, Source::ALL.len())];
        }
    }
}

impl Choice {
    fn words(self, settings: &Settings) -> (&'static str, String) {
        let on = |yes: bool| if yes { "On" } else { "Off" }.to_string();
        match self {
            Self::Fullscreen => {
                let whole = if settings.fullscreen { "Full screen" } else { "Window" };
                ("Display", whole.into())
            }
            Self::Size => {
                let [width, height] = SIZES[settings.size];
                ("Window size", format!("{width} x {height}"))
            }
            Self::Distance => ("View distance", DISTANCES[settings.distance].0.into()),
            Self::Smoothing => ("Smooth edges", SMOOTHING[settings.smoothing].0.into()),
            Self::Preset => {
                ("Preset", settings.preset().map_or("Custom", |preset| PRESETS[preset].0).into())
            }
            Self::Resolution => ("3D resolution", format!("{}%", settings.resolution())),
            Self::Limit => {
                ("FPS limit", settings.frame_limit().map_or("Off".into(), |frames| frames.to_string()))
            }
            Self::Weather => ("Rain and snow", WEATHER[settings.weather].0.into()),
            Self::Falling => ("Moving ragdolls at once", settings.most_falling().to_string()),
            Self::Gore => ("Gore and blood", GORE[settings.gore].0.into()),
            Self::Crowd => ("People and cops on foot", CROWDS[settings.crowd].0.into()),
            Self::Ragdolls => ("Ragdolls", on(settings.ragdolls)),
            Self::Vsync => ("Vertical sync", on(settings.vsync)),
            Self::Fps => ("Show FPS", on(settings.show_fps)),
            Self::Radio => ("Car radio plays", settings.radio.label().into()),
            Self::UpsideDown => ("Turn the mouse upside down", on(settings.upside_down)),
            Self::StickUpsideDown => ("Turn the stick upside down", on(settings.stick_upside_down)),
            #[cfg(feature = "vr")]
            Self::Headset(line) => settings.headset.row(line),
        }
    }
}

impl Slide {
    fn label(self) -> &'static str {
        match self {
            Self::Master => "Everything",
            Self::Volume(Bus::Music) => "Music and radio",
            Self::Volume(Bus::Effects) => "Effects and engines",
            Self::Volume(Bus::Voices) => "Voices",
            Self::Volume(Bus::Ambience) => "Ambience and weather",
            Self::Mouse => "Mouse speed",
            Self::Stick => "Look speed",
        }
    }

    fn range(self) -> [i32; 2] {
        if matches!(self, Self::Mouse | Self::Stick) { MOUSE_RANGE } else { [0, 100] }
    }

    fn value(self, settings: &Settings) -> i32 {
        match self {
            Self::Master => settings.master,
            Self::Volume(bus) => settings.volumes[bus as usize],
            Self::Mouse => settings.mouse,
            Self::Stick => settings.stick,
        }
    }

    fn set(self, settings: &mut Settings, value: i32) {
        let [low, high] = self.range();
        let value = value.clamp(low, high);
        if value != self.value(settings) {
            match self {
                Self::Master => settings.master = value,
                Self::Volume(bus) => settings.volumes[bus as usize] = value,
                Self::Mouse => settings.mouse = value,
                Self::Stick => settings.stick = value,
            }
        }
    }

    /// The bar within its row: where it begins and how long it is.
    fn bar(row: [f32; 4]) -> [f32; 2] {
        [row[0] + 232.0, row[2] - 300.0]
    }

    fn value_at(self, row: [f32; 4], x: f32) -> i32 {
        let [low, high] = self.range();
        let [left, width] = Self::bar(row);
        let part = ((x - left) / width).clamp(0.0, 1.0);
        let value = low as f32 + part * (high - low) as f32;
        (value / STEP as f32).round() as i32 * STEP
    }
}

/// Reads keys and mouse while the menu is open, and Escape while it is not.
#[allow(clippy::too_many_arguments)]
pub fn use_menu(
    time: Res<Time<Real>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    (windows, touch): (Query<&Window, With<PrimaryWindow>>, Res<crate::pad::touch::Touch>),
    scale: Res<UiScale>,
    crime: Res<Crime>,
    audio: Res<GameAudio>,
    mut settings: ResMut<Settings>,
    mut menu: ResMut<MainMenu>,
    mut dialogs: ResMut<Dialogs>,
    mut beginning: ResMut<Beginning>,
    mut exit: MessageWriter<AppExit>,
) {
    let turned: f32 = wheel.read().map(|event| event.y).sum();
    let was_open = menu.page.is_some();
    if was_open {
        let mut heard = None;
        work(
            time.delta_secs().min(0.1),
            turned,
            &keys,
            &mouse,
            windows.single().ok().and_then(|window| {
                let fingers = touch.on || crate::in_headset();
                let at = if fingers { touch.pointer } else { window.cursor_position() }? / scale.0;
                Some(at - Vec2::new((crate::hud::screen(window).x / scale.0 - SIZE.x) / 2.0, 0.0))
            }),
            &mut settings,
            &mut menu,
            &mut beginning,
            &mut heard,
            &mut exit,
        );
        if let Some(sound) = heard {
            audio.play(sound);
        }
        if std::mem::take(&mut menu.restart) {
            match start_again() {
                Ok(()) => {
                    exit.write(AppExit::Success);
                }
                Err(error) => {
                    warn!("cannot go back to the main menu: {error}");
                    menu.open(Page::Pause);
                    menu.note = format!("The main menu could not be opened: {error}");
                }
            }
        }
    } else if keys.just_pressed(KeyCode::Escape) && !dialogs.map && !dialogs.phone && !dialogs.typing() && (crime.alive() || crime.is_down()) {
        menu.open(Page::Pause);
        audio.play(Sfx::MenuPick);
    }
    let open = menu.page.is_some();
    if was_open && !open {
        // Nobody shoots or jumps because of what closed the menu.
        keys.clear();
        mouse.reset_all();
    }
    // One frame longer, so that everything else knows that too.
    if dialogs.menu_open() != (open || was_open) {
        dialogs.set_menu_open(open || was_open);
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    seconds: f32,
    turned: f32,
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    pointer: Option<Vec2>,
    settings: &mut ResMut<Settings>,
    menu: &mut MainMenu,
    beginning: &mut Beginning,
    heard: &mut Option<Sfx>,
    exit: &mut MessageWriter<AppExit>,
) {
    menu.clock += seconds;
    menu.skyline = (menu.skyline + seconds * SKYLINE_SPEED) % SKYLINE.x;
    let looks_again = std::mem::take(&mut menu.look_again);
    let moved = pointer != menu.pointer || looks_again;
    menu.pointer = pointer;
    let clicked = mouse.just_pressed(MouseButton::Left);

    let pressed = |choices: &[KeyCode]| choices.iter().any(|key| keys.just_pressed(*key));
    if matches!(menu.page, Some(Page::Splash | Page::Spotlight)) {
        let splash = menu.page == Some(Page::Splash);
        let length = if splash { SPLASH_SECONDS } else { menu.route.length() / SPOT_SPEED };
        let any = keys.get_just_pressed().len() > 0 || mouse.get_just_pressed().len() > 0;
        if any || menu.clock > length {
            menu.open(if splash { Page::Spotlight } else { Page::Main });
        }
        return;
    }
    if let Some((action, place)) = menu.waiting {
        if keys.just_pressed(KeyCode::Escape) {
            (menu.waiting, *heard) = (None, Some(Sfx::MenuLeave));
        } else if let Some(button) = Input::any_hit(keys, mouse) {
            menu.waiting = None;
            *heard = Some(Sfx::MenuPick);
            menu.note = match settings.bind(action, place, button) {
                Some(other) if settings.keys(other)[0].is_none() => {
                    format!("{} was '{}', which needs a new key now.", button.label(), other.label())
                }
                Some(other) => format!(
                    "{} was '{}', which is now {}.",
                    button.label(),
                    other.label(),
                    settings.key_label(other),
                ),
                None => String::new(),
            };
        }
        return;
    }

    if turned != 0.0 && matches!(menu.page, Some(Page::Controls | Page::Mods)) && menu.ask.is_none() {
        let lines = if menu.page == Some(Page::Mods) { 1 } else { 3 };
        menu.scroll_by(-turned.signum() as i32 * lines);
    }
    let mut items = menu.items();
    menu.cursor = menu.cursor.min(items.len().saturating_sub(1));

    // The mouse chooses what it points at, once it moves.
    let under = pointer
        .and_then(|at| items.iter().position(|item| menu.shown(item) && item.holds(at)));
    if let Some(under) = under.filter(|_| (moved || clicked || turned != 0.0) && menu.dragging.is_none()) {
        if under != menu.cursor {
            menu.cursor = under;
            if !looks_again {
                *heard = Some(Sfx::MenuMove);
            }
        }
    }

    let axis = |plus: &[KeyCode], minus: &[KeyCode]| pressed(plus) as i32 - pressed(minus) as i32;
    let down = axis(&[KeyCode::ArrowDown, KeyCode::KeyS], &[KeyCode::ArrowUp, KeyCode::KeyW]);
    let mut right = axis(&[KeyCode::ArrowRight, KeyCode::KeyD], &[KeyCode::ArrowLeft, KeyCode::KeyA]);
    if right != 0 {
        match items.get(menu.cursor).map(|item| &item.what) {
            Some(What::Choice(choice)) => {
                turn(*choice, right, settings);
                (right, *heard) = (0, Some(Sfx::MenuBlip));
            }
            Some(What::Slide(slide)) => {
                let value = slide.value(settings) + right * STEP;
                slide.set(settings, value);
                (right, *heard) = (0, Some(Sfx::MenuBlip));
            }
            Some(What::Mod(number)) => {
                menu.toggle_mod(*number);
                (right, *heard) = (0, Some(Sfx::MenuBlip));
            }
            _ => {}
        }
    }
    // The list of mods moves along under the keys past its first or last row.
    if let (Some(What::Mod(number)), 0) = (items.get(menu.cursor).map(|item| item.what.clone()), right) {
        let row = number - menu.scroll;
        let further = (down > 0 && row + 1 == MOD_ROWS && number + 1 < menu.mods.len())
            || (down < 0 && row == 0 && menu.scroll > 0);
        if further {
            menu.scroll_by(down);
            *heard = Some(Sfx::MenuMove);
            return;
        }
    }
    if down != 0 || right != 0 {
        let way = if down != 0 { IVec2::new(0, down) } else { IVec2::new(right, 0) };
        let next = menu.neighbour(&items, way);
        if next != menu.cursor {
            menu.cursor = next;
            menu.follow_cursor(&items);
            items = menu.items();
            *heard = Some(Sfx::MenuMove);
        }
    }

    // A bar follows the mouse until the button is let go.
    if !mouse.pressed(MouseButton::Left) {
        if menu.dragging.take().is_some() {
            *heard = Some(Sfx::MenuBlip);
        }
    } else if let (Some(slide), Some(at)) = (menu.dragging, pointer) {
        if let Some(item) = items.iter().find(|item| item.what == What::Slide(slide)) {
            let value = slide.value_at(item.area, at.x);
            slide.set(settings, value);
        }
    }

    let chosen = items.get(menu.cursor).map(|item| item.what.clone());
    if pressed(&[KeyCode::Backspace, KeyCode::Delete]) {
        if let Some(What::Key(action, _)) = chosen {
            settings.unbind(action);
            *heard = Some(Sfx::MenuLeave);
        }
        return;
    }
    // The shoulder buttons of a controller turn the pages.
    let leaf = axis(&[KeyCode::PageDown], &[KeyCode::PageUp]);
    let open = tabs().iter().position(|tab| Some(tab.1) == menu.page);
    let deed = if let (Some(open), true) = (open, leaf != 0 && menu.ask.is_none()) {
        Some(Deed::Open(tabs()[(open as i32 + leaf).rem_euclid(TABS.len() as i32) as usize].1))
    } else if pressed(&[KeyCode::Escape]) {
        match (&menu.ask, menu.page) {
            (Some(_), _) => Some(Deed::No),
            (None, Some(Page::Main)) => Some(Deed::Ask(Ask::Quit)),
            _ => Some(Deed::Back),
        }
    } else if menu.ask.is_some() && pressed(&[KeyCode::KeyY]) {
        Some(Deed::Yes)
    } else if menu.ask.is_some() && pressed(&[KeyCode::KeyN]) {
        Some(Deed::No)
    } else if pressed(&[KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space])
        || (clicked && under.is_some())
    {
        match chosen {
            Some(What::Button(_, deed)) => Some(deed),
            Some(What::Tab(_, page)) => Some(Deed::Open(page)),
            Some(What::File(place)) => choose_file(menu, place, heard),
            Some(What::Hero(hero)) => Some(Deed::Play(hero)),
            Some(What::Secret) => Some(Deed::Miami),
            Some(What::City(city)) => Some(Deed::Go(city)),
            Some(What::Choice(choice)) => {
                turn(choice, 1, settings);
                *heard = Some(Sfx::MenuBlip);
                None
            }
            Some(What::Slide(slide)) => {
                if let (true, Some(at), Some(item)) = (clicked, pointer, items.get(menu.cursor)) {
                    // The words beside the bar are not a part of it.
                    if at.x > Slide::bar(item.area)[0] - 8.0 {
                        let value = slide.value_at(item.area, at.x);
                        slide.set(settings, value);
                        menu.dragging = Some(slide);
                    }
                }
                None
            }
            Some(What::Key(action, place)) => {
                menu.note.clear();
                (menu.waiting, *heard) = (Some((action, place)), Some(Sfx::MenuPick));
                None
            }
            Some(What::Scroll(way)) => {
                let lines = if menu.page == Some(Page::Mods) { 1 } else { 3 };
                menu.scroll_by(way * lines);
                *heard = Some(Sfx::MenuMove);
                None
            }
            Some(What::Mod(number)) => {
                menu.toggle_mod(number);
                *heard = Some(Sfx::MenuBlip);
                None
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(deed) = deed {
        *heard = Some(match deed {
            Deed::Back | Deed::No => Sfx::MenuLeave,
            _ => Sfx::MenuPick,
        });
        perform(deed, settings, menu, beginning, exit);
        menu.look_again = clicked;
    }
}

fn choose_file(menu: &MainMenu, place: Place, heard: &mut Option<Sfx>) -> Option<Deed> {
    let found = menu.shelf.at(place);
    if let (Some(Page::Save), Place::Slot(number)) = (menu.page, place) {
        // Asked in any case, as in the original; here it says what is there.
        return Some(Deed::Ask(Ask::Overwrite(number)));
    }
    if !matches!(found, Found::Game(_)) {
        *heard = Some(Sfx::MenuLeave);
        return None;
    }
    Some(Deed::Ask(Ask::Load(place)))
}

fn perform(
    deed: Deed,
    settings: &mut Settings,
    menu: &mut MainMenu,
    beginning: &mut Beginning,
    exit: &mut MessageWriter<AppExit>,
) {
    match deed {
        Deed::New if menu.shelf.would_lose(None) => {
            perform(Deed::Ask(Ask::New), settings, menu, beginning, exit);
        }
        Deed::New => {
            menu.miami = false;
            menu.open(Page::Hero);
        }
        Deed::Miami => {
            menu.miami ^= true;
            menu.open(Page::Hero);
        }
        Deed::Play(hero) => {
            menu.hero = hero;
            menu.open(Page::City);
        }
        Deed::Go(city) => {
            beginning.0 = Some(Begin::New(menu.hero, city));
            menu.close();
        }
        Deed::Open(page) => {
            let tab = menu.page.is_some_and(Page::settings) && page.settings();
            menu.open(page);
            if tab {
                let at = |item: &Item| matches!(item.what, What::Tab(_, other) if other == page);
                menu.cursor = menu.items().iter().position(at).unwrap_or(0);
            } else if page.settings() {
                // The first thing below the tabs.
                menu.cursor = TABS.len();
            }
        }
        Deed::Back => menu.back(),
        Deed::Resume => menu.close(),
        Deed::Import => menu.import = true,
        Deed::OpenMods => {
            if let Err(error) = crate::mods::open_folder() {
                menu.note = format!("Cannot open the folder: {error}");
            }
        }
        Deed::Ask(ask) => {
            // A key that was pressed once too often changes nothing.
            let safe = matches!(ask, Ask::Load(_) | Ask::Overwrite(_));
            menu.cursor = if safe { 0 } else { 1 };
            menu.ask = Some(ask);
        }
        Deed::No => {
            let ask = menu.ask.take();
            let items = menu.items();
            menu.cursor = items
                .iter()
                .position(|item| match (&item.what, &ask) {
                    (What::File(place), Some(Ask::Load(asked))) => place == asked,
                    (What::File(Place::Slot(slot)), Some(Ask::Overwrite(asked))) => slot == asked,
                    (What::Button(_, Deed::Ask(other)), Some(asked)) => other == asked,
                    _ => false,
                })
                .unwrap_or(0);
        }
        Deed::Yes => match menu.ask.take() {
            Some(Ask::Quit) => {
                exit.write(AppExit::Success);
            }
            Some(Ask::Leave) => menu.restart = true,
            Some(Ask::New) => {
                menu.miami = false;
                menu.open(Page::Hero);
            }
            Some(Ask::Load(place)) => {
                if let Found::Game(saved) = menu.shelf.at(place).clone() {
                    beginning.0 = Some(Begin::Load(saved));
                    menu.close();
                }
            }
            Some(Ask::Overwrite(slot)) => {
                menu.slot = Some(slot);
                menu.close();
            }
            Some(Ask::ResetKeys) => {
                settings.reset_keys();
                menu.open(Page::Controls);
                menu.cursor = TABS.len();
            }
            None => {}
        },
    }
}

impl Ask {
    /// The question, and what there is to know about it.
    fn words(&self, menu: &MainMenu) -> (String, String) {
        let detail = |place| match menu.shelf.at(place) {
            Found::Game(saved) => saved.summary(),
            Found::Damaged => "The file that is there now cannot be read.".into(),
            Found::Nothing => "This slot is empty.".into(),
        };
        match self {
            Self::Leave => (
                "GO BACK TO THE MAIN MENU?".into(),
                "(Any unsaved progress will be lost)".into(),
            ),
            Self::Quit => (
                "ARE YOU SURE YOU WANT TO LEAVE THE CRIME LIFE?".into(),
                if menu.in_game { "(Any unsaved progress will be lost)" } else { "" }.into(),
            ),
            Self::New => (
                "START A NEW GAME?".into(),
                "The game in PREVIOUS will be lost. It is not in any slot.".into(),
            ),
            Self::Load(place) => {
                let loses = match menu.shelf.at(*place) {
                    Found::Game(saved) => menu.shelf.would_lose(Some(saved)),
                    _ => false,
                };
                let detail = if loses {
                    "The game in PREVIOUS will be lost. It is not in any slot.".into()
                } else {
                    detail(*place)
                };
                (format!("LOAD THE GAME FROM {}?", place.label()), detail)
            }
            Self::Overwrite(slot) => {
                let place = Place::Slot(*slot);
                let detail = match menu.shelf.at(place) {
                    Found::Game(saved) => format!("Replaces: {}", saved.summary()),
                    _ => detail(place),
                };
                (format!("SAVE THE CURRENT GAME TO {}?", place.label()), detail)
            }
            Self::ResetKeys => ("GIVE ALL ACTIONS THEIR FIRST KEYS AGAIN?".into(), String::new()),
        }
    }
}

/// The theme plays from the splash screen on and fades once a game begins.
pub fn play_theme(time: Res<Time<Real>>, audio: Res<GameAudio>, mut menu: ResMut<MainMenu>) {
    let menu = &mut *menu;
    if !menu.in_game {
        if menu.theme.is_off() {
            menu.theme = Track::load(asset(THEME), 0.0);
        }
        menu.loud = 1.0;
    } else if menu.theme.is_off() {
        return;
    } else {
        menu.loud = (menu.loud - time.delta_secs() / FADE_SECONDS).max(0.0);
    }
    let loud = menu.loud;
    if loud > 0.0 {
        audio.theme(menu.theme.clip(), loud);
    } else {
        audio.theme(None, 0.0);
        menu.theme = Track::Off;
    }
}

const PALE: [u8; 4] = [255, 255, 255, 255];
/// The grey of the original's buttons, and of the line inside their frame.
const GREY: [u8; 4] = [180, 180, 180, 255];
const DIM: [u8; 4] = [87, 87, 87, 255];
const FAINT: [u8; 4] = [128, 128, 128, 255];
const ORANGE: [u8; 4] = [255, 140, 30, 255];
const RED: [u8; 4] = [236, 65, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Middle,
    Right,
}

/// What a page is drawn with. It is only built again when it changes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    Block { area: [f32; 4], fill: [u8; 4], line: [u8; 4] },
    /// Within the width of the area, and in the middle of its height.
    Words { area: [f32; 4], side: Side, size: f32, bold: bool, colour: [u8; 4], text: String },
    Picture { area: [f32; 4], name: &'static str },
}

fn words(area: [f32; 4], side: Side, size: f32, colour: [u8; 4], text: impl Into<String>) -> Shape {
    Shape::Words { area, side, size, bold: false, colour, text: text.into() }
}

/// A phone has no window for choosing a folder, see `radio::import_folder`.
const ON_PHONE: bool = cfg!(target_os = "android");
const IMPORT: &str = if ON_PHONE { "FIND MUSIC" } else { "IMPORT FOLDER" };

/// The folder with the player's music, and what is to be said about it.
fn music(settings: &Settings, radio: &Radio) -> (String, String, [u8; 4]) {
    let Some(folder) = &settings.music else {
        let shade = if settings.radio == Source::Classic { FAINT } else { RED };
        let kinds = if ON_PHONE {
            "Plays m4a, mp3, ogg, flac and wav files of your phone"
        } else {
            "Choose a folder with m4a, mp3, ogg, flac or wav files"
        };
        return if radio.choosing() && ON_PHONE {
            ("No music yet".into(), "Looking for songs...".into(), ORANGE)
        } else if radio.choosing() {
            ("No folder yet".into(), "Choose it in the other window".into(), ORANGE)
        } else if !radio.trouble.is_empty() {
            ("No folder yet".into(), radio.trouble.into(), RED)
        } else {
            ("No folder yet".into(), kinds.into(), shade)
        };
    };
    let (found, shade) = match &radio.shelf {
        _ if radio.choosing() && ON_PHONE => ("Looking for songs...".into(), ORANGE),
        _ if radio.choosing() => ("Choose a folder in the other window".into(), ORANGE),
        _ if !radio.trouble.is_empty() => (radio.trouble.into(), RED),
        Music::NoFolder | Music::Looking => ("Looking for songs...".into(), FAINT),
        Music::Missing => ("This folder cannot be opened".into(), RED),
        Music::Songs(0) => ("No m4a, mp3, ogg, flac or wav files in it".into(), RED),
        Music::Songs(1) => ("1 song".into(), ORANGE),
        Music::Songs(count) if ON_PHONE => (format!("{count} songs. Press again for another folder"), ORANGE),
        Music::Songs(count) => (format!("{count} songs"), ORANGE),
    };
    (folder_name(folder, 48), found, shade)
}

fn draw(menu: &MainMenu, settings: &Settings, pad: &Pad, radio: &Radio) -> Vec<Shape> {
    let Some(page) = menu.page else { return Vec::new() };
    if matches!(page, Page::Splash | Page::Spotlight) {
        return Vec::new();
    }
    let mut shapes = vec![Shape::Picture { area: LOGO, name: LOGO_PICTURE }];
    let title = match page {
        Page::Hero if menu.miami => "MIAMI TRAFFIC 3",
        Page::Hero => "CHOOSE YOUR CHARACTER",
        Page::City => "CHOOSE YOUR CITY",
        Page::Load => "SELECT A FILE TO LOAD YOUR PROGRESS",
        Page::Save => "SELECT A FILE TO SAVE YOUR PROGRESS",
        _ => "",
    };
    if !title.is_empty() {
        shapes.push(words([325.0, 20.0, 290.0, 50.0], Side::Middle, 16.0, PALE, title));
    }
    if page == Page::Main {
        let owner = "Crimelife: Rebuilt is a fan project. Crimelife 3 (c) 2008-2013 Sakis25 Games. All Rights Reserved.";
        shapes.push(words([110.0, 458.0, 520.0, 16.0], Side::Right, 9.0, PALE, owner));
    }
    if page == Page::Pause && !menu.note.is_empty() {
        shapes.push(words([20.0, 400.0, 600.0, 20.0], Side::Middle, 10.5, ORANGE, menu.note.clone()));
    }
    if page == Page::Controls {
        for (number, line) in lines().into_iter().enumerate().skip(menu.scroll).take(LIST_LINES) {
            let top = LIST_TOP + (number - menu.scroll) as f32 * LIST_LINE;
            match line {
                Line::Heading(text) => shapes.push(Shape::Words {
                    area: [60.0, top, 220.0, LIST_LINE],
                    side: Side::Left,
                    size: 11.0,
                    bold: true,
                    colour: ORANGE,
                    text: text.into(),
                }),
                Line::Key(action) => {
                    let area = [70.0, top, 215.0, LIST_LINE - 1.0];
                    shapes.push(words(area, Side::Left, 12.0, GREY, action.label()));
                }
                _ => {}
            }
        }
        // How far down the list this is.
        let all = lines().len() as f32;
        let track = [574.0, LIST_TOP + 23.0, 4.0, LIST_LINES as f32 * LIST_LINE - 47.0];
        shapes.push(Shape::Block { area: track, fill: [40, 40, 40, 255], line: CLEAR });
        let top = track[1] + track[3] * menu.scroll as f32 / all;
        let part = track[3] * LIST_LINES as f32 / all;
        let thumb = [track[0], top, track[2], part];
        shapes.push(Shape::Block { area: thumb, fill: GREY, line: CLEAR });
        let hint = match menu.waiting {
            Some((action, _)) => {
                format!("Press a key or a mouse button for '{}'    {}  Cancel", action.label(), settings.fill("{back}"))
            }
            None if !menu.note.is_empty() => menu.note.clone(),
            None if settings.pad.is_some() => {
                settings.fill("{ok}  Change a key of the keyboard      {back}  Return")
            }
            None => "ENTER / CLICK  Change a key      DELETE  Remove the second key".into(),
        };
        let colour = if menu.waiting.is_some() || !menu.note.is_empty() { ORANGE } else { FAINT };
        shapes.push(words([20.0, 420.0, 600.0, 20.0], Side::Middle, 10.5, colour, hint));
    }

    if page == Page::Mods {
        let folder = crate::mods::folder().map_or("-".into(), |dir| folder_name(&dir.to_string_lossy(), 60));
        shapes.push(words([60.0, 124.0, 520.0, 20.0], Side::Left, 10.5, FAINT, format!("Folder: {folder}")));
        if menu.mods.is_empty() {
            let area = [60.0, 200.0, 520.0, 24.0];
            shapes.push(words(area, Side::Middle, 15.0, GREY, "No mods yet".to_string()));
            let how = "Put each mod in a folder of its own in the mods folder, then start the game again";
            shapes.push(words([60.0, 228.0, 520.0, 20.0], Side::Middle, 10.5, FAINT, how.to_string()));
        }
        let changed = menu.mods.iter().any(|line| line.on != line.was_on);
        let (colour, hint) = match () {
            _ if !menu.note.is_empty() => (RED, menu.note.clone()),
            _ if changed => (ORANGE, "Start the game again for the changes to take effect".to_string()),
            _ => (FAINT, "ENTER / CLICK  Turn a mod on or off.  Changes take effect when the game is started again".to_string()),
        };
        shapes.push(words([20.0, 420.0, 600.0, 20.0], Side::Middle, 10.5, colour, hint));
    }

    if page == Page::Audio {
        let (folder, found, shade) = music(settings, radio);
        shapes.push(words([242.0, 361.0, 338.0, 16.0], Side::Left, 12.0, GREY, folder));
        shapes.push(words([242.0, 377.0, 338.0, 14.0], Side::Left, 10.5, shade, found));
        let keys = "In a vehicle:  {next_song}  next song,  {last_song}  previous song,  {radio}  radio on / off";
        let area = [20.0, 404.0, 600.0, 20.0];
        shapes.push(words(area, Side::Middle, 10.5, FAINT, settings.fill(keys)));
    }

    if page == Page::Controller {
        let connected = match &pad.names[..] {
            [] => "No controller is connected".to_string(),
            names => format!("Connected: {}", names.join(" + ")),
        };
        let shade = if pad.names.is_empty() { FAINT } else { ORANGE };
        shapes.push(words([60.0, 124.0, 520.0, 20.0], Side::Middle, 11.0, shade, connected));
        for (column, (title, lines)) in
            ["ON FOOT", "IN A VEHICLE"].into_iter().zip(layout(pad.brand)).enumerate()
        {
            let left = 60.0 + column as f32 * 264.0;
            shapes.push(Shape::Words {
                area: [left + 10.0, LAYOUT_TOP - 20.0, 236.0, LAYOUT_LINE],
                side: Side::Left,
                size: 11.0,
                bold: true,
                colour: ORANGE,
                text: title.into(),
            });
            for (number, (what, button)) in lines.into_iter().enumerate() {
                let top = LAYOUT_TOP + number as f32 * LAYOUT_LINE;
                let area = [left + 10.0, top, 236.0, LAYOUT_LINE];
                shapes.push(words(area, Side::Left, 12.0, GREY, what));
                shapes.push(words(area, Side::Right, 11.0, PALE, button));
            }
        }
    }

    let items = if menu.ask.is_some() {
        MainMenu::items(&MainMenu { ask: None, ..blank(menu) })
    } else {
        menu.items()
    };
    for (number, item) in items.iter().enumerate().filter(|(_, item)| menu.shown(item)) {
        let chosen = number == menu.cursor && menu.ask.is_none();
        draw_item(&mut shapes, menu, settings, page, item, chosen);
    }

    if let Some(ask) = &menu.ask {
        let (question, detail) = ask.words(menu);
        let whole = [-2000.0, 0.0, 4640.0, SIZE.y];
        shapes.push(Shape::Block { area: whole, fill: [0, 0, 0, 190], line: CLEAR });
        let area = [80.0, 180.0, 480.0, 140.0];
        shapes.push(Shape::Block { area, fill: BLACK, line: GREY });
        shapes.push(words([90.0, 200.0, 460.0, 24.0], Side::Middle, 16.0, PALE, question));
        shapes.push(words([90.0, 232.0, 460.0, 20.0], Side::Middle, 12.0, GREY, detail));
        for (number, item) in menu.items().iter().enumerate() {
            draw_item(&mut shapes, menu, settings, page, item, number == menu.cursor);
        }
    }
    shapes
}

/// As much of the menu as `items` looks at.
fn blank(menu: &MainMenu) -> MainMenu {
    MainMenu {
        page: menu.page,
        hero: menu.hero,
        miami: menu.miami,
        in_game: menu.in_game,
        scroll: menu.scroll,
        route: Route::new(&[[0.0; 2], [1.0; 2]]),
        ..MainMenu::default()
    }
}

fn draw_item(
    shapes: &mut Vec<Shape>,
    menu: &MainMenu,
    settings: &Settings,
    page: Page,
    item: &Item,
    chosen: bool,
) {
    let area = item.area;
    let [left, top, width, height] = area;
    let colour = if chosen { PALE } else { GREY };
    let row = |shapes: &mut Vec<Shape>| {
        if chosen {
            shapes.push(Shape::Block { area, fill: [236, 65, 0, 70], line: CLEAR });
        }
    };
    let name = [left + 10.0, top, 220.0, height];
    // Lines of the list are closer together than those of the other pages.
    let size = if item.line.is_some() { 12.0 } else { 15.0 };
    match &item.what {
        What::Button(label, _) => {
            let inside = [left + 1.0, top + 1.0, width - 2.0, height - 2.0];
            let line = if chosen { FAINT } else { DIM };
            shapes.push(Shape::Block { area, fill: BLACK, line: colour });
            shapes.push(Shape::Block { area: inside, fill: CLEAR, line });
            shapes.push(words(area, Side::Middle, 17.0, colour, label.clone()));
        }
        What::Tab(label, to) => {
            let open = *to == page;
            let fill = if open { [236, 65, 0, 150] } else { BLACK };
            let line = if chosen { PALE } else { DIM };
            shapes.push(Shape::Block { area, fill, line });
            let colour = if open || chosen { PALE } else { GREY };
            shapes.push(words(area, Side::Middle, 13.0, colour, *label));
        }
        What::File(place) => {
            let found = menu.shelf.at(*place);
            shapes.push(Shape::Block { area, fill: BLACK, line: if chosen { PALE } else { DIM } });
            row(shapes);
            if *found != Found::Nothing {
                let icon = [left + 8.0, top + height / 2.0 - 8.0, 16.0, 16.0];
                shapes.push(Shape::Picture { area: icon, name: "s_sprite1181_0" });
            }
            let label = [left + 34.0, top, 120.0, height];
            shapes.push(words(label, Side::Left, 16.0, colour, place.label()));
            let detail = [left + 150.0, top, width - 162.0, height];
            let (colour, text) = match found {
                Found::Game(saved) => (colour, saved.summary()),
                Found::Damaged => (RED, "This file cannot be read".into()),
                Found::Nothing => (FAINT, "Empty".into()),
            };
            shapes.push(words(detail, Side::Right, 12.0, colour, text));
        }
        What::Hero(hero) => {
            let (name, size) = hero.portrait();
            let (name_of, detail) = match hero {
                Hero::Binnibon => ("Dominic Binnibon", "Miami Traffic 3"),
                Hero::Gomez => ("Jango Gomez", "Miami Traffic 3"),
                _ => (hero.name(), ""),
            };
            draw_card(shapes, area, chosen, name_of, detail);
            let size = size * (262.0 / size.y);
            let area = [left + (width - size.x) / 2.0, top + 10.0, size.x, size.y];
            shapes.push(Shape::Picture { area, name });
        }
        What::Secret => {
            if chosen {
                shapes.push(Shape::Block { area, fill: BLACK, line: PALE });
                let name = if menu.miami { "friend_eric_photo" } else { "friend_gomez_photo" };
                let inside = [left + 1.0, top + 1.0, width - 2.0, height - 2.0];
                shapes.push(Shape::Picture { area: inside, name });
            }
        }
        What::City(city) => {
            let (name, detail) = match city {
                City::Seaside => ("city_seaside", "The town of Crimelife 3"),
                City::Torina => ("city_torina", "The town of Crimelife 2 (work in progress)"),
            };
            draw_card(shapes, area, chosen, city.name(), detail);
            let area = [left + 10.0, top + 10.0, width - 20.0, 250.0];
            shapes.push(Shape::Picture { area, name });
        }
        What::Choice(choice) => {
            row(shapes);
            let (label, value) = choice.words(settings);
            shapes.push(words(name, Side::Left, size, colour, label));
            let value = if chosen { format!("<  {value}  >") } else { value };
            let area = [left + 232.0, top, width - 242.0, height];
            shapes.push(words(area, Side::Middle, size, colour, value));
        }
        What::Slide(slide) => {
            row(shapes);
            shapes.push(words(name, Side::Left, size, colour, slide.label()));
            let [low, high] = slide.range();
            let value = slide.value(settings);
            let [start, length] = Slide::bar(area);
            let part = (value - low) as f32 / (high - low) as f32;
            let middle = top + height / 2.0;
            let groove = [start, middle - 2.0, length, 4.0];
            shapes.push(Shape::Block { area: groove, fill: [70, 70, 70, 255], line: CLEAR });
            let full = [start, middle - 2.0, length * part, 4.0];
            shapes.push(Shape::Block { area: full, fill: RED, line: CLEAR });
            let knob = [start + length * part - 3.0, middle - 7.0, 6.0, 14.0];
            shapes.push(Shape::Block { area: knob, fill: colour, line: CLEAR });
            let number = [left + width - 60.0, top, 50.0, height];
            shapes.push(words(number, Side::Right, size, colour, format!("{value}%")));
        }
        What::Key(action, place) => {
            let waits = menu.waiting == Some((*action, *place));
            let button = settings.keys(*action)[*place];
            let fill = if waits { [236, 65, 0, 150] } else { [16, 16, 16, 255] };
            shapes.push(Shape::Block { area, fill, line: if chosen { PALE } else { DIM } });
            let (colour, text) = match button {
                _ if waits => (PALE, "PRESS A KEY"),
                Some(button) => (colour, button.label()),
                None if *place == 0 => (RED, "NO KEY"),
                None => (DIM, "-"),
            };
            shapes.push(words(area, Side::Middle, 11.0, colour, text));
        }
        What::Scroll(way) => {
            shapes.push(Shape::Block { area, fill: BLACK, line: if chosen { PALE } else { DIM } });
            let text = if *way > 0 { "\u{25bc}" } else { "\u{25b2}" };
            shapes.push(words(area, Side::Middle, 11.0, colour, text));
        }
        What::Mod(number) => {
            let Some(line) = menu.mods.get(*number) else { return };
            shapes.push(Shape::Block { area, fill: BLACK, line: if chosen { PALE } else { DIM } });
            row(shapes);
            let half = height / 2.0;
            let title = [left + 10.0, top + 2.0, width - 140.0, half];
            let name = if line.byline.is_empty() {
                line.name.clone()
            } else {
                format!("{}   {}", line.name, line.byline)
            };
            shapes.push(words(title, Side::Left, 14.0, colour, name));
            // A script that broke while playing says so before anything else.
            let broken = crate::mods::trouble(&line.folder);
            let (shade, detail) = match broken {
                Some(error) => (RED, format!("Script turned off: {error}")),
                None if line.trouble => (RED, line.detail.clone()),
                None => (FAINT, line.detail.clone()),
            };
            let detail = shorten(&detail, 72);
            let below = [left + 10.0, top + half, width - 140.0, half - 2.0];
            shapes.push(words(below, Side::Left, 10.5, shade, detail));
            let (shade, state) = if line.on { ([120, 220, 90, 255], "ON") } else { (RED, "OFF") };
            let switch = [left + width - 120.0, top + 2.0, 110.0, half];
            shapes.push(words(switch, Side::Right, 15.0, shade, state.to_string()));
            let has = [left + width - 200.0, top + half, 190.0, half - 2.0];
            shapes.push(words(has, Side::Right, 10.0, GREY, line.contents.clone()));
        }
    }
}

/// The start of a text, with "..." for the rest when it is too long.
fn shorten(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_string();
    }
    let start: String = text.chars().take(longest.saturating_sub(3)).collect();
    format!("{}...", start.trim_end())
}

/// The frame around a picture, with what it shows below.
fn draw_card(shapes: &mut Vec<Shape>, area: [f32; 4], chosen: bool, name: &str, detail: &str) {
    let [left, top, width, height] = area;
    let fill = if chosen { [70, 26, 8, 255] } else { [14, 14, 14, 255] };
    shapes.push(Shape::Block { area, fill, line: if chosen { PALE } else { DIM } });
    let middle = if detail.is_empty() { 297.0 } else { 285.0 };
    let label = [left, top + middle - 14.0, width, 28.0];
    let colour = if chosen { PALE } else { GREY };
    shapes.push(words(label, Side::Middle, 20.0, colour, name.to_uppercase()));
    if !detail.is_empty() {
        let line = [left, top + height - 22.0, width, 14.0];
        shapes.push(words(line, Side::Middle, 10.5, if chosen { ORANGE } else { FAINT }, detail));
    }
}

/// Size, colour and text of each line; an empty one is a gap.
const CREDITS: [(f32, [u8; 4], &str); 58] = [
    (24.0, PALE, "CRIMELIFE: REBUILT"),
    (12.0, GREY, "A fan project that rebuilds Crimelife 3 and Crimelife 2"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "THE ORIGINAL GAMES"),
    (17.0, PALE, "Sakis25 Games"),
    (12.0, GREY, "Crimelife 3 (c) 2008-2013"),
    (12.0, GREY, "sakis25games.blogspot.com"),
    (12.0, GREY, "crimelife3.blogspot.com"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "CREDITS OF THE ORIGINAL"),
    (15.0, PALE, "Justin Jorgensen"),
    (12.0, GREY, "soundcloud.com/slagar"),
    (15.0, PALE, "programmmer5"),
    (15.0, PALE, "monkey dude"),
    (0.0, CLEAR, ""),
    (0.0, CLEAR, ""),
    (20.0, PALE, "THE REVIVAL"),
    (12.0, GREY, "Rebuilt so that the game can be played and studied again"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "MAIN MENU THEME"),
    (17.0, PALE, "Livin' the Crime Life"),
    (12.0, GREY, "by igogogo, made with Suno"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "BEHIND THE COUNTERS"),
    (12.0, GREY, "Burgers World"),
    (15.0, PALE, "Aerisita"),
    (12.0, GREY, "Weapon-Nation"),
    (15.0, PALE, "Pablo Marshal"),
    (12.0, GREY, "@NLINEspot"),
    (15.0, PALE, "Starchild Yeezo"),
    (12.0, GREY, "Voices made with ElevenLabs"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "AMBIENCE"),
    (15.0, PALE, "Free tracks from 'The Inverted Tower'"),
    (15.0, PALE, "and free recordings of day, night, beach and rooms"),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "BUILT WITH"),
    (15.0, PALE, "Rust"),
    (15.0, PALE, "Bevy"),
    (15.0, PALE, "OpenGMK"),
    (12.0, GREY, "which reads the files of old GameMaker games"),
    (15.0, PALE, "Liberation Sans"),
    (12.0, GREY, "SIL Open Font License"),
    (0.0, CLEAR, ""),
    (0.0, CLEAR, ""),
    (12.0, ORANGE, "STARRING"),
    (17.0, PALE, "Eric"),
    (17.0, PALE, "Franky"),
    (17.0, PALE, "Bruno Rastelli"),
    (17.0, PALE, "Louis"),
    (0.0, CLEAR, ""),
    (0.0, CLEAR, ""),
    (12.0, GREY, "Crimelife 3 and all that belongs to it are the property"),
    (12.0, GREY, "of Sakis25 Games. All Rights Reserved."),
    (0.0, CLEAR, ""),
    (0.0, CLEAR, ""),
    (20.0, PALE, "THANK YOU FOR PLAYING"),
    (0.0, CLEAR, ""),
];

fn line_height(size: f32) -> f32 {
    if size == 0.0 { 22.0 } else { size * 1.35 + 3.0 }
}

#[derive(Component, Clone, Copy)]
pub(crate) enum MenuPart {
    Screen,
    /// The buttons and all else that `draw` describes.
    Canvas,
    Splash,
    /// "PRESS ANY KEY"
    Press,
    /// The hole in the dark, and the name of the game behind it.
    Spot,
    SpotLogo,
    /// The round window in the corner, and the two pictures that pass by.
    Window,
    Skyline(usize),
    Credits,
    Roll,
    Pointer,
}

#[derive(Resource)]
pub(crate) struct MenuFonts {
    plain: Handle<Font>,
    bold: Handle<Font>,
}

fn place([left, top, width, height]: [f32; 4]) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}

fn colour([r, g, b, a]: [u8; 4]) -> Color {
    Color::srgba_u8(r, g, b, a)
}

fn font(font: &Handle<Font>, size: f32) -> TextFont {
    TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    }
}

pub fn setup_menu(mut commands: Commands, assets: Res<AssetServer>) {
    let picture = |name: &str| ImageNode::new(assets.load(format!("textures/{name}.png")));
    let fonts = MenuFonts {
        plain: assets.load("fonts/LiberationSans-Regular.ttf"),
        bold: assets.load("fonts/LiberationSans-Bold.ttf"),
    };
    let disc = [0.0, 0.0, SPOT_SIZE, SPOT_SIZE];
    let hidden = Visibility::Hidden;
    let clipped = |area| Node { overflow: Overflow::clip(), ..place(area) };

    let screen = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        overflow: Overflow::clip(),
        ..default()
    };
    commands
        .spawn((MenuPart::Screen, hidden, GlobalZIndex(50), BackgroundColor(Color::BLACK), screen))
        .with_children(|screen| {
            screen
                .spawn(Node {
                    width: Val::Px(SIZE.x),
                    height: Val::Px(SIZE.y),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|stage| {
                    // `sprite6573` stands around 304, 224.
                    let area = [135.0, 155.0, 338.0, 138.0];
                    stage.spawn((MenuPart::Splash, hidden, picture("s_sprite6573_0"), place(area)));
                    let area = [500.0, 440.0, 89.0, 16.0];
                    stage.spawn((MenuPart::Press, hidden, picture("s_sprite6496_1"), place(area)));
                    stage.spawn((MenuPart::Spot, hidden, clipped(disc))).with_children(|spot| {
                        spot.spawn((MenuPart::SpotLogo, picture(LOGO_PICTURE), place(LOGO)));
                        spot.spawn((picture("menu_spot"), place(disc)));
                    });
                    let corner = WINDOW - SPOT_SIZE / 2.0;
                    let area = [corner.x, corner.y, SPOT_SIZE, SPOT_SIZE];
                    stage.spawn((MenuPart::Window, hidden, clipped(area))).with_children(|window| {
                        for number in 0..2 {
                            window.spawn((
                                MenuPart::Skyline(number),
                                picture("b_background0555"),
                                place([0.0, 0.0, SKYLINE.x, SKYLINE.y]),
                            ));
                        }
                        window.spawn((picture("menu_spot"), place(disc)));
                    });
                    let area = [0.0, 0.0, SIZE.x, SIZE.y];
                    stage.spawn((MenuPart::Canvas, place(area)));
                    let area = [0.0, CREDITS_TOP, SIZE.x, CREDITS_HEIGHT];
                    stage.spawn((MenuPart::Credits, hidden, clipped(area))).with_children(|film| {
                        film.spawn((MenuPart::Roll, place([0.0, 0.0, SIZE.x, 0.0]))).with_children(
                            |roll| {
                                let mut top = 0.0;
                                for (size, shade, text) in CREDITS {
                                    let height = line_height(size);
                                    if size > 0.0 {
                                        roll.spawn(Node {
                                            justify_content: JustifyContent::Center,
                                            ..place([0.0, top, SIZE.x, height])
                                        })
                                        .with_child((
                                            Text::new(text),
                                            font(&fonts.plain, size),
                                            TextColor(colour(shade)),
                                            TextLayout::no_wrap(),
                                        ));
                                    }
                                    top += height;
                                }
                            },
                        );
                    });
                    stage.spawn((
                        MenuPart::Pointer,
                        hidden,
                        picture("s_sprite5140_0"),
                        place([0.0, 0.0, 24.0, 24.0]),
                        ZIndex(2),
                    ));
                });
        });
    commands.insert_resource(fonts);
}

/// Builds the page again whenever something on it has changed.
pub(crate) fn show_menu(
    mut commands: Commands,
    menu: Res<MainMenu>,
    settings: Res<Settings>,
    pad: Res<Pad>,
    radio: Res<Radio>,
    fonts: Res<MenuFonts>,
    assets: Res<AssetServer>,
    parts: Query<(Entity, &MenuPart)>,
    mut shown: Local<Vec<Shape>>,
) {
    let shapes = draw(&menu, &settings, &pad, &radio);
    if shapes == *shown {
        return;
    }
    let Some((canvas, _)) = parts.iter().find(|(_, part)| matches!(part, MenuPart::Canvas)) else {
        return;
    };
    commands.entity(canvas).despawn_children().with_children(|canvas| {
        for shape in &shapes {
            match shape {
                Shape::Block { area, fill, line } => {
                    canvas.spawn((
                        Node { border: UiRect::all(Val::Px(1.0)), ..place(*area) },
                        BackgroundColor(colour(*fill)),
                        BorderColor::all(colour(*line)),
                    ));
                }
                Shape::Picture { area, name } => {
                    let picture = assets.load(format!("textures/{name}.png"));
                    canvas.spawn((ImageNode::new(picture), place(*area)));
                }
                Shape::Words { area, side, size, bold, colour: shade, text } => {
                    let node = Node {
                        align_items: AlignItems::Center,
                        justify_content: match side {
                            Side::Left => JustifyContent::Start,
                            Side::Middle => JustifyContent::Center,
                            Side::Right => JustifyContent::End,
                        },
                        ..place(*area)
                    };
                    let justify = match side {
                        Side::Left => Justify::Left,
                        Side::Middle => Justify::Center,
                        Side::Right => Justify::Right,
                    };
                    canvas.spawn(node).with_child((
                        Text::new(text),
                        font(if *bold { &fonts.bold } else { &fonts.plain }, *size),
                        TextColor(colour(*shade)),
                        TextLayout::justify(justify),
                    ));
                }
            }
        }
    });
    *shown = shapes;
}

/// How visible the splash screen is, `alpha` in `object0`.
fn splash_alpha(seconds: f32) -> f32 {
    let steps = seconds * 30.0;
    // From -0.5 up to 2 in steps of 0.04, and down again.
    let rising = 2.5 / 0.04;
    if steps < rising { steps * 0.04 - 0.5 } else { 2.0 - (steps - rising) * 0.04 }.clamp(0.0, 1.0)
}

/// Everything in the menu that moves by itself.
pub(crate) fn move_pictures(
    menu: Res<MainMenu>,
    settings: Res<Settings>,
    mut parts: Query<(
        &MenuPart,
        &mut Node,
        &mut Visibility,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
    )>,
) {
    let spot = menu.route.point(menu.clock * SPOT_SPEED) - SPOT_SIZE / 2.0;
    for (part, mut node, mut visibility, image, background) in &mut parts {
        let mut put = |left: f32, top: f32| {
            let (left, top) = (Val::Px(left), Val::Px(top));
            if (node.left, node.top) != (left, top) {
                (node.left, node.top) = (left, top);
            }
        };
        let page = menu.page;
        let visible = match *part {
            MenuPart::Screen => {
                if let Some(mut background) = background {
                    // Behind a pause one can still see the town; the other
                    // pages are black, like the original's rooms.
                    let dark = if page == Some(Page::Pause) { 0.78 } else { 1.0 };
                    background.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(dark)));
                }
                // The screen itself decides about everything on it.
                let wanted = if page.is_some() { Visibility::Visible } else { Visibility::Hidden };
                visibility.set_if_neq(wanted);
                continue;
            }
            MenuPart::Canvas | MenuPart::SpotLogo if page != Some(Page::Spotlight) => true,
            MenuPart::Canvas => true,
            MenuPart::SpotLogo => {
                put(LOGO[0] - spot.x, LOGO[1] - spot.y);
                true
            }
            MenuPart::Splash => {
                if let Some(mut image) = image {
                    image.color = Color::WHITE.with_alpha(splash_alpha(menu.clock));
                }
                page == Some(Page::Splash)
            }
            // `image_speed = 0.05`, two pictures, one of them empty.
            MenuPart::Press => {
                page == Some(Page::Spotlight) && (menu.clock * 60.0 * 0.05) as u32 % 2 == 1
            }
            MenuPart::Spot => {
                put(spot.x, spot.y);
                page == Some(Page::Spotlight)
            }
            MenuPart::Window => !menu.in_game && page == Some(Page::Main),
            MenuPart::Skyline(number) => {
                // The window is cut out of a picture that fills the room.
                let corner = WINDOW.x - SPOT_SIZE / 2.0;
                let left = (menu.skyline - corner).rem_euclid(SKYLINE.x);
                put(left - SKYLINE.x * number as f32, -(WINDOW.y - SPOT_SIZE / 2.0));
                true
            }
            MenuPart::Credits => page == Some(Page::Credits) && menu.ask.is_none(),
            MenuPart::Roll => {
                let length: f32 = CREDITS.iter().map(|line| line_height(line.0)).sum();
                // The first lines are there at once.
                let way = CREDITS_HEIGHT - 60.0 + menu.clock * CREDITS_SPEED;
                put(0.0, CREDITS_HEIGHT - way % (length + CREDITS_HEIGHT));
                true
            }
            MenuPart::Pointer => match menu.pointer {
                // It has no use for those who hold a controller.
                Some(at) if !menu.at_title() && settings.pad.is_none() => {
                    put(at.x - 1.0, at.y - 1.0);
                    true
                }
                _ => false,
            },
        };
        visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;

    fn at(page: Page) -> MainMenu {
        let mods = if page == Page::Mods { some_mods(7) } else { Vec::new() };
        MainMenu { page: Some(page), in_game: false, mods, ..MainMenu::default() }
    }

    fn some_mods(count: usize) -> Vec<ModLine> {
        (0..count)
            .map(|number| ModLine {
                folder: format!("mod{number}"),
                name: format!("Mod number {number}"),
                byline: "1.0 by Someone".into(),
                detail: "A mod with a rather long description that goes on and on and on, longer than a row".into(),
                trouble: number == 2,
                contents: "FILES, TUNING, SCRIPT".into(),
                on: number % 2 == 0,
                was_on: number % 2 == 0,
            })
            .collect()
    }

    #[test]
    fn the_page_of_mods_lists_five_at_a_time() {
        let mut menu = at(Page::Mods);
        let rows = |menu: &MainMenu| -> Vec<usize> {
            menu.items().iter().filter_map(|item| match item.what { What::Mod(number) => Some(number), _ => None }).collect()
        };
        assert_eq!(rows(&menu), [0, 1, 2, 3, 4]);
        assert_eq!(menu.last_scroll(), 2);
        menu.scroll_by(5);
        assert_eq!(rows(&menu), [2, 3, 4, 5, 6]);
        assert_eq!(menu.items().iter().filter(|item| matches!(item.what, What::Scroll(_))).count(), 2);
        // Few mods need no scrolling; none show a word about it instead.
        menu.mods = some_mods(3);
        menu.scroll = 0;
        assert_eq!(rows(&menu), [0, 1, 2]);
        assert!(!menu.items().iter().any(|item| matches!(item.what, What::Scroll(_))));
        menu.mods.clear();
        assert!(rows(&menu).is_empty() && !draw(&menu, &Settings::default(), &Pad::default(), &Radio::default()).is_empty());
        // The mods page is one of the tabs.
        assert!(TABS.iter().any(|tab| tab.1 == Page::Mods) && Page::Mods.settings());
        let last = tab(TABS.len() - 1);
        assert!(last.0 + last.1 <= 580.01);
    }

    const PAGES: [Page; 13] = [
        Page::Main,
        Page::Hero,
        Page::City,
        Page::Pause,
        Page::Load,
        Page::Save,
        Page::Controls,
        Page::Controller,
        Page::Graphics,
        Page::Performance,
        Page::Audio,
        Page::Mods,
        Page::Credits,
    ];

    #[test]
    fn a_preset_changes_all_and_a_change_makes_it_custom() {
        let mut settings = Settings::default();
        let words = |settings: &Settings| Choice::Preset.words(settings).1;
        settings.use_preset(2);
        assert_eq!(words(&settings), "High");
        turn(Choice::Preset, 1, &mut settings);
        assert_eq!((words(&settings).as_str(), settings.resolution()), ("Low", 67));
        turn(Choice::Weather, 1, &mut settings);
        assert_eq!(words(&settings), "Custom");
        turn(Choice::Preset, 1, &mut settings);
        assert_eq!(words(&settings), "Low");
        turn(Choice::Preset, -1, &mut settings);
        assert_eq!(words(&settings), "High");
        // From near to far, whatever their numbers.
        settings.distance = 3;
        let seen = [(); 4].map(|_| {
            let name = DISTANCES[settings.distance].0;
            turn(Choice::Distance, 1, &mut settings);
            name
        });
        assert_eq!(seen, ["Very low", "Low", "Normal", "High"]);
    }

    #[test]
    fn nothing_overlaps_and_everything_is_on_the_screen() {
        for page in PAGES {
            let mut menu = at(page);
            for scroll in 0..=menu.last_scroll() {
                menu.scroll = scroll;
                let items: Vec<Item> =
                    menu.items().into_iter().filter(|item| menu.shown(item)).collect();
                for (number, item) in items.iter().enumerate() {
                    let [left, top, width, height] = item.area;
                    assert!(left >= 0.0 && left + width <= SIZE.x, "{page:?} {item:?}");
                    assert!(top >= 90.0 && top + height <= SIZE.y, "{page:?} {item:?}");
                    for other in &items[number + 1..] {
                        let [l, t, w, h] = other.area;
                        let apart =
                            l >= left + width || left >= l + w || t >= top + height || top >= t + h;
                        assert!(apart, "{page:?} {item:?} {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_game_asks_who_and_where() {
        let (mut settings, mut menu, mut beginning) =
            (Settings::default(), at(Page::Main), Beginning::default());
        let mut world = World::new();
        world.init_resource::<Messages<AppExit>>();
        let mut state = bevy::ecs::system::SystemState::<MessageWriter<AppExit>>::new(&mut world);
        let mut exit = state.get_mut(&mut world).unwrap();
        let mut press = |menu: &mut MainMenu, deed| {
            perform(deed, &mut settings, menu, &mut beginning, &mut exit);
            (menu.page, beginning.0.clone())
        };
        assert_eq!(press(&mut menu, Deed::New), (Some(Page::Hero), None));
        assert_eq!(press(&mut menu, Deed::Play(Hero::Franky)), (Some(Page::City), None));
        assert_eq!(press(&mut menu, Deed::Back), (Some(Page::Hero), None));
        assert_eq!(menu.cursor, Hero::Franky as usize);
        press(&mut menu, Deed::Play(Hero::Franky));
        let begun = Begin::New(Hero::Franky, City::Torina);
        assert_eq!(press(&mut menu, Deed::Go(City::Torina)), (None, Some(begun)));
        assert!(menu.in_game);
    }

    #[test]
    fn a_hidden_button_brings_the_two_from_miami() {
        let (mut settings, mut menu, mut beginning) =
            (Settings::default(), at(Page::Main), Beginning::default());
        let mut world = World::new();
        world.init_resource::<Messages<AppExit>>();
        let mut state = bevy::ecs::system::SystemState::<MessageWriter<AppExit>>::new(&mut world);
        let mut exit = state.get_mut(&mut world).unwrap();
        let mut press = |menu: &mut MainMenu, deed| {
            // Whoever runs this may have a game that a new one would replace.
            menu.shelf = Shelf::default();
            perform(deed, &mut settings, menu, &mut beginning, &mut exit);
            (menu.page, beginning.0.clone())
        };
        let offered = |menu: &MainMenu| -> Vec<Hero> {
            let hero = |item: Item| match item.what {
                What::Hero(hero) => Some(hero),
                _ => None,
            };
            menu.items().into_iter().filter_map(hero).collect()
        };
        press(&mut menu, Deed::New);
        assert_eq!(offered(&menu), Hero::CRIMELIFE);

        // Nothing is drawn of it until it is chosen.
        let items = menu.items();
        let secret = items.iter().position(|item| item.what == What::Secret).unwrap();
        let drawn = |menu: &MainMenu, chosen| {
            let mut shapes = Vec::new();
            draw_item(&mut shapes, menu, &Settings::default(), Page::Hero, &items[secret], chosen);
            shapes.len()
        };
        assert_eq!(drawn(&menu, false), 0);
        assert!(drawn(&menu, true) > 0);

        // Keys and controllers get there from the way back, and not from the
        // cards or around the ends of the page.
        for card in 0..2 {
            menu.cursor = card;
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                assert_ne!(menu.neighbour(&items, way), secret, "{card} {way}");
            }
        }
        menu.cursor = 2;
        assert_eq!(items[2].what, What::Button("RETURN".into(), Deed::Back));
        assert_eq!(menu.neighbour(&items, IVec2::X), secret);
        menu.cursor = secret;
        assert_eq!(menu.neighbour(&items, IVec2::NEG_X), 2);

        press(&mut menu, Deed::Miami);
        assert_eq!(offered(&menu), Hero::MIAMI);
        press(&mut menu, Deed::Play(Hero::Gomez));
        // From the page of towns one comes back to them, and then to the others.
        assert_eq!(press(&mut menu, Deed::Back).0, Some(Page::Hero));
        assert_eq!((offered(&menu), menu.cursor), (Hero::MIAMI.to_vec(), 1));
        assert_eq!(press(&mut menu, Deed::Back).0, Some(Page::Hero));
        assert_eq!(offered(&menu), Hero::CRIMELIFE);
        assert_eq!(press(&mut menu, Deed::Back).0, Some(Page::Main));

        press(&mut menu, Deed::New);
        press(&mut menu, Deed::Miami);
        press(&mut menu, Deed::Play(Hero::Binnibon));
        let begun = Begin::New(Hero::Binnibon, City::Seaside);
        assert_eq!(press(&mut menu, Deed::Go(City::Seaside)), (None, Some(begun)));
        // The next new game begins with the others again.
        press(&mut menu, Deed::New);
        assert_eq!(offered(&menu), Hero::CRIMELIFE);
    }

    #[test]
    fn leaving_asks_first_and_then_starts_again() {
        let (mut settings, mut menu, mut beginning) =
            (Settings::default(), at(Page::Pause), Beginning::default());
        menu.in_game = true;
        let mut world = World::new();
        world.init_resource::<Messages<AppExit>>();
        let mut state = bevy::ecs::system::SystemState::<MessageWriter<AppExit>>::new(&mut world);
        let mut exit = state.get_mut(&mut world).unwrap();
        let leave = menu.items().into_iter().position(|item| {
            matches!(&item.what, What::Button(label, Deed::Ask(Ask::Leave)) if label == "MAIN MENU")
        });
        assert_eq!(leave, Some(3), "right above QUIT");
        perform(Deed::Ask(Ask::Leave), &mut settings, &mut menu, &mut beginning, &mut exit);
        assert_eq!(menu.cursor, 1, "NO is chosen first");
        perform(Deed::No, &mut settings, &mut menu, &mut beginning, &mut exit);
        assert!(!menu.restart && menu.page == Some(Page::Pause) && menu.cursor == 3);
        perform(Deed::Ask(Ask::Leave), &mut settings, &mut menu, &mut beginning, &mut exit);
        perform(Deed::Yes, &mut settings, &mut menu, &mut beginning, &mut exit);
        assert!(menu.restart && beginning.0.is_none());
    }

    #[test]
    fn the_keys_reach_every_item() {
        for page in PAGES {
            let mut menu = at(page);
            let items = menu.items();
            let mut seen = vec![false; items.len()];
            let mut next = vec![0];
            while let Some(number) = next.pop() {
                if std::mem::replace(&mut seen[number], true) {
                    continue;
                }
                menu.cursor = number;
                for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    // Left and right change these instead of going on.
                    let turns =
                        matches!(items[number].what, What::Choice(_) | What::Slide(_));
                    if way.x == 0 || !turns {
                        next.push(menu.neighbour(&items, way));
                    }
                }
            }
            for (item, seen) in items.iter().zip(seen) {
                assert!(seen || matches!(item.what, What::Scroll(_)), "{page:?} {item:?}");
            }
        }
    }

    #[test]
    fn the_chosen_line_is_always_on_the_page() {
        let mut menu = at(Page::Controls);
        let items = menu.items();
        for way in [IVec2::Y, IVec2::NEG_Y] {
            for _ in 0..80 {
                menu.cursor = menu.neighbour(&items, way);
                menu.follow_cursor(&items);
                assert!(menu.shown(&items[menu.cursor]));
                assert!(menu.scroll <= menu.last_scroll());
            }
        }
    }

    #[test]
    fn a_bar_reaches_both_ends() {
        let row = [60.0, 146.0, 520.0, 28.0];
        for slide in [Slide::Master, Slide::Mouse] {
            let [low, high] = slide.range();
            assert_eq!(slide.value_at(row, 0.0), low);
            assert_eq!(slide.value_at(row, 640.0), high);
            let [left, width] = Slide::bar(row);
            assert!(left + width <= row[0] + row[2] - 60.0);
        }
    }

    #[test]
    fn the_splash_screen_comes_and_goes() {
        assert_eq!(splash_alpha(0.0), 0.0);
        assert_eq!(splash_alpha(2.0), 1.0);
        assert_eq!(splash_alpha(SPLASH_SECONDS), 0.0);
    }

    #[test]
    fn every_picture_and_font_is_there() {
        for name in [
            LOGO_PICTURE,
            "s_sprite1181_0",
            "s_sprite5140_0",
            "s_sprite6496_1",
            "s_sprite6573_0",
            "b_background0555",
            "menu_spot",
            "hero_eric",
            "hero_franky",
            "city_seaside",
            "city_torina",
        ] {
            assert!(asset_root().join(format!("textures/{name}.png")).is_file(), "{name}");
        }
        for name in ["Regular", "Bold"] {
            let file = format!("fonts/LiberationSans-{name}.ttf");
            assert!(asset_root().join(&file).is_file(), "{file}");
        }
    }
}
