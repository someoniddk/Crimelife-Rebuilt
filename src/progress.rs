//! What the player has achieved, and the file that remembers it.

use bevy::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::clock::Clock;
use crate::companions::Arms;
use crate::cities::City;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::heroes::Hero;
use crate::intro::Intro;
use crate::weapons::WeaponState;

pub const HOUSES: usize = 3;

/// The numbers the original keeps in its `global` variables.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Progress {
    pub missions: usize,
    pub races: usize,
    /// Next vehicle wanted by the garage.
    pub thefts: usize,
    pub houses: [bool; HOUSES],
    /// Torina City's second house, `SafeHouse2`, once bought; the first one,
    /// where the bus stops, is the player's from the start.
    pub second_house: bool,
    /// Stages of Gang Mayhem survived, and the most waves without an end.
    pub mayhem: usize,
    pub best_wave: u32,
    /// One bit for each achievement.
    pub achievements: u32,
    /// `global.playersteps`
    pub walked: f32,
    pub run_over: u32,
    pub blown_up: u32,
    /// Who is played, and where.
    pub hero: Hero,
    pub city: City,
    /// Torso, legs, and headgear or shoes; see `Hero::wardrobe`.
    pub clothes: [usize; 3],
    /// The guns of the friends, in the order of `Friend::ALL`.
    pub arms: [Arms; 4],
}

impl Progress {
    pub fn new(hero: Hero, city: City) -> Self {
        Self { hero, city, clothes: hero.first_clothes(), ..default() }
    }
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            missions: 0,
            races: 0,
            thefts: 0,
            // The third house has been Eric's all along.
            houses: [false, false, true],
            second_house: false,
            mayhem: 0,
            best_wave: 0,
            achievements: 0,
            walked: 0.0,
            run_over: 0,
            blown_up: 0,
            hero: Hero::default(),
            city: City::default(),
            clothes: Hero::default().first_clothes(),
            arms: default(),
        }
    }
}

/// Everything in a save file.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    progress: Progress,
    money: u32,
    health: f32,
    armor: f32,
    hours: u32,
    minutes: u32,
    ammo: Vec<u16>,
}

impl Saved {
    fn take(progress: &Progress, crime: &Crime, clock: &Clock, weapons: &WeaponState) -> Self {
        Self {
            progress: progress.clone(),
            money: crime.money,
            health: crime.health,
            armor: crime.armor,
            hours: clock.hours,
            minutes: clock.minutes,
            ammo: weapons.ammo().to_vec(),
        }
    }

    fn apply(
        self,
        progress: &mut Progress,
        crime: &mut Crime,
        clock: &mut Clock,
        weapons: &mut WeaponState,
    ) {
        *progress = self.progress;
        crime.money = self.money;
        crime.health = self.health.clamp(1.0, 100.0);
        crime.armor = self.armor.clamp(0.0, 100.0);
        clock.set(self.hours, self.minutes);
        weapons.restore(&self.ammo);
    }

    fn write(&self) -> String {
        let p = &self.progress;
        let list = |values: Vec<String>| values.join(" ");
        let rows = [
            ("missions", p.missions.to_string()),
            ("races", p.races.to_string()),
            ("thefts", p.thefts.to_string()),
            ("houses", list(p.houses.iter().map(|own| (*own as u8).to_string()).collect())),
            ("second_house", (p.second_house as u8).to_string()),
            ("mayhem", p.mayhem.to_string()),
            ("best_wave", p.best_wave.to_string()),
            ("achievements", p.achievements.to_string()),
            ("walked", p.walked.to_string()),
            ("run_over", p.run_over.to_string()),
            ("blown_up", p.blown_up.to_string()),
            ("hero", p.hero.name().into()),
            ("city", p.city.name().into()),
            ("clothes", list(p.clothes.iter().map(usize::to_string).collect())),
            ("friend_guns", Arms::write(&p.arms)),
            ("money", self.money.to_string()),
            ("health", self.health.to_string()),
            ("armor", self.armor.to_string()),
            ("hours", self.hours.to_string()),
            ("minutes", self.minutes.to_string()),
            ("ammo", list(self.ammo.iter().map(u16::to_string).collect())),
        ];
        let mut text = String::from("# Crimelife: Rebuilt saved game\n");
        for (name, value) in rows {
            text += &format!("{name} {value}\n");
        }
        text
    }

    /// `None` if this is not a saved game. Unknown rows are ignored.
    fn read(text: &str) -> Option<Self> {
        let rows: HashMap<&str, &str> = text
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once(' '))
            .collect();
        fn number<T: std::str::FromStr>(rows: &HashMap<&str, &str>, name: &str) -> Option<T> {
            rows.get(name)?.trim().parse().ok()
        }
        fn numbers<T: std::str::FromStr>(rows: &HashMap<&str, &str>, name: &str) -> Vec<T> {
            rows.get(name)
                .map(|value| value.split_whitespace().filter_map(|n| n.parse().ok()).collect())
                .unwrap_or_default()
        }
        let owned: Vec<u8> = numbers(&rows, "houses");
        let worn: Vec<usize> = numbers(&rows, "clothes");
        // Games from before there was a choice.
        let hero = rows.get("hero").and_then(|name| Hero::named(name.trim())).unwrap_or_default();
        let city = rows.get("city").and_then(|name| City::named(name.trim())).unwrap_or_default();
        let first = Progress::new(hero, city);
        Some(Self {
            progress: Progress {
                missions: number(&rows, "missions")?,
                races: number(&rows, "races").unwrap_or(0),
                thefts: number(&rows, "thefts").unwrap_or(0),
                houses: std::array::from_fn(|house| {
                    owned.get(house).map_or(first.houses[house], |own| *own == 1)
                }),
                second_house: number::<u8>(&rows, "second_house") == Some(1),
                mayhem: number(&rows, "mayhem").unwrap_or(0),
                best_wave: number(&rows, "best_wave").unwrap_or(0),
                achievements: number(&rows, "achievements").unwrap_or(0),
                walked: number(&rows, "walked").unwrap_or(0.0),
                run_over: number(&rows, "run_over").unwrap_or(0),
                blown_up: number(&rows, "blown_up").unwrap_or(0),
                hero,
                city,
                clothes: std::array::from_fn(|piece| {
                    let most = hero.wardrobe()[piece] - 1;
                    worn.get(piece).map_or(first.clothes[piece], |number| (*number).min(most))
                }),
                arms: Arms::read(&numbers::<u16>(&rows, "friend_guns")),
            },
            money: number(&rows, "money")?,
            health: number(&rows, "health").unwrap_or(100.0),
            armor: number(&rows, "armor").unwrap_or(0.0),
            hours: number(&rows, "hours").unwrap_or(8),
            minutes: number(&rows, "minutes").unwrap_or(30),
            ammo: numbers(&rows, "ammo"),
        })
    }
}

/// `CL3_SAVE` names another file, for tests.
fn file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CL3_SAVE") {
        return Some(path.into());
    }
    let data = std::env::var_os(if cfg!(windows) { "APPDATA" } else { "XDG_DATA_HOME" })
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
    // The name from before "Crimelife: Rebuilt", so that nobody loses a game.
    Some(data.join("crimelife3/save.txt"))
}

/// Another file beside the saved game. Tests that name a file of their own
/// also get their own of these.
pub fn data_file(name: &str) -> Option<PathBuf> {
    let path = file()?;
    Some(if std::env::var_os("CL3_SAVE").is_some() {
        path.with_extension(name)
    } else {
        path.with_file_name(name)
    })
}

/// Never leaves half a file behind.
pub fn replace_file(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension("new");
    fs::write(&draft, text)?;
    fs::rename(draft, path)
}

/// The original has five.
pub const SLOTS: usize = 5;

/// Where a game can be saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The game being played. Every finished mission is written there.
    Auto,
    /// The game that was played before it.
    Previous,
    /// Chosen by the player, from 0.
    Slot(usize),
}

impl Place {
    pub const ALL: [Self; SLOTS + 2] = [
        Self::Auto,
        Self::Previous,
        Self::Slot(0),
        Self::Slot(1),
        Self::Slot(2),
        Self::Slot(3),
        Self::Slot(4),
    ];

    pub fn label(self) -> String {
        match self {
            Self::Auto => "AUTOSAVE".into(),
            Self::Previous => "PREVIOUS".into(),
            Self::Slot(number) => format!("SLOT {}", number + 1),
        }
    }

    /// Its file, beside that of the autosave.
    fn path(self, auto: &Path) -> PathBuf {
        match self {
            Self::Auto => auto.to_path_buf(),
            Self::Previous => auto.with_extension("old.txt"),
            Self::Slot(number) => {
                let stem = auto.file_stem().unwrap_or_default().to_string_lossy();
                auto.with_file_name(format!("{stem}{}.txt", number + 1))
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Found {
    #[default]
    Nothing,
    /// There is a file, but it cannot be read.
    Damaged,
    Game(Saved),
}

/// Everything there is to load, in the order of `Place::ALL`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf([Found; SLOTS + 2]);

impl Shelf {
    pub fn look() -> Self {
        file().map_or_else(Self::default, |auto| Self::look_at(&auto))
    }

    fn look_at(auto: &Path) -> Self {
        Self(Place::ALL.map(|place| match fs::read(place.path(auto)) {
            Ok(text) => Saved::read(&String::from_utf8_lossy(&text))
                .map_or(Found::Damaged, Found::Game),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Found::Nothing,
            Err(_) => Found::Damaged,
        }))
    }

    pub fn at(&self, place: Place) -> &Found {
        let number = Place::ALL.iter().position(|other| *other == place);
        &self.0[number.unwrap_or(0)]
    }

    /// Whether the player has put this game into a slot of its own.
    fn in_a_slot(&self, found: &Found) -> bool {
        self.0[2..].contains(found)
    }

    /// Whether the autosave has to move before another game is played.
    fn auto_moves(&self, next: Option<&Saved>) -> bool {
        let auto = self.at(Place::Auto);
        let goes_on = matches!((auto, next), (Found::Game(game), Some(next)) if game == next);
        *auto != Found::Nothing && !goes_on && !self.in_a_slot(auto)
    }

    /// Whether playing this game, or a new one, would cost the player a game
    /// that is nowhere else.
    pub fn would_lose(&self, next: Option<&Saved>) -> bool {
        let previous = self.at(Place::Previous);
        let goes_on = matches!((previous, next), (Found::Game(game), Some(next)) if game == next);
        self.auto_moves(next)
            && *previous != Found::Nothing
            && previous != self.at(Place::Auto)
            && !goes_on
            && !self.in_a_slot(previous)
    }
}

/// Puts the autosave aside for the game that is played next, and makes that
/// game the autosave.
fn make_way(auto: &Path, next: Option<&Saved>) -> std::io::Result<()> {
    if Shelf::look_at(auto).auto_moves(next) {
        fs::rename(auto, Place::Previous.path(auto))?;
    }
    match next {
        Some(next) => replace_file(auto, &next.write()),
        None => Ok(()),
    }
}

impl Saved {
    pub fn summary(&self) -> String {
        let houses = self.progress.houses.iter().filter(|owned| **owned).count();
        let hero = self.progress.hero.name();
        if self.progress.city == City::Torina {
            let city = self.progress.city.name();
            return format!(
                "{hero}, {city}    ${}    {:02}:{:02}",
                self.money, self.hours, self.minutes
            );
        }
        format!(
            "{hero}    Missions {}/{}    ${}    Houses {}/{}    {:02}:{:02}",
            self.progress.missions,
            crate::missions::MISSIONS,
            self.money,
            houses,
            HOUSES,
            self.hours,
            self.minutes,
        )
    }
}

/// Ask for the game to be saved.
#[derive(Message)]
pub struct SaveGame {
    /// The slot the player has chosen, who then hears how it went. Otherwise
    /// only the autosave is written.
    pub slot: Option<usize>,
}

/// What the player has chosen in the main menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Begin {
    New(Hero, City),
    Load(Saved),
}

#[derive(Resource, Default)]
pub struct Beginning(pub Option<Begin>);

/// Counts the games begun since the program started, and tells whether the
/// last one is new. A run without the main menu begins with a new game.
#[derive(Resource)]
pub struct Began {
    pub count: u64,
    pub new: bool,
}

impl Default for Began {
    fn default() -> Self {
        Self { count: 1, new: true }
    }
}

/// What a run without the main menu begins with: `CL3_HERO` and `CL3_CITY` name
/// who and where.
pub fn first_progress() -> Progress {
    let named = |name| std::env::var(name).unwrap_or_default();
    Progress::new(
        Hero::named(&named("CL3_HERO")).unwrap_or_default(),
        City::named(&named("CL3_CITY")).unwrap_or_default(),
    )
}

/// Screenshot and test runs start from scratch and leave no files.
pub fn bare_run() -> bool {
    ["CL3_SHOT", "CL3_FREEZE"].iter().any(|name| std::env::var_os(name).is_some())
}

/// Runs in the first step after the main menu.
pub fn begin_game(
    mut beginning: ResMut<Beginning>,
    mut began: ResMut<Began>,
    mut progress: ResMut<Progress>,
    mut crime: ResMut<Crime>,
    mut clock: ResMut<Clock>,
    mut weapons: ResMut<WeaponState>,
    mut intro: ResMut<Intro>,
) {
    if beginning.0.is_none() {
        return;
    }
    began.count += 1;
    began.new = matches!(beginning.0, Some(Begin::New(..)));
    let next = match beginning.0.take() {
        Some(Begin::Load(saved)) => Some(saved),
        Some(Begin::New(hero, city)) => {
            *progress = Progress::new(hero, city);
            None
        }
        None => None,
    };
    if let Some(auto) = file() {
        if let Err(error) = make_way(&auto, next.as_ref()) {
            warn!("cannot put the last game aside: {error}");
        }
    }
    if let Some(saved) = next {
        saved.apply(&mut progress, &mut crime, &mut clock, &mut weapons);
        // `CL3_INTRO` shows it without starting a new game.
        if std::env::var_os("CL3_INTRO").is_none() {
            intro.cancel();
        }
    }
}

pub fn save_game(
    mut requests: MessageReader<SaveGame>,
    mut dialogs: ResMut<Dialogs>,
    progress: Res<Progress>,
    crime: Res<Crime>,
    clock: Res<Clock>,
    weapons: Res<WeaponState>,
) {
    let mut places = Vec::new();
    for request in requests.read() {
        places.push(Place::Auto);
        places.extend(request.slot.map(Place::Slot));
    }
    if places.is_empty() || bare_run() {
        return;
    }
    let text = Saved::take(&progress, &crime, &clock, &weapons).write();
    let store = |place: Place| {
        let auto = file().ok_or_else(|| std::io::Error::other("no home directory"))?;
        replace_file(&place.path(&auto), &text)
    };
    for place in places {
        let result = store(place);
        if let Err(error) = &result {
            warn!("cannot save the game: {error}");
        }
        if let Place::Slot(_) = place {
            dialogs.say(match result {
                Ok(()) => format!("Progress saved to {}.", place.label()),
                Err(error) => format!("The game could not be saved: {error}"),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_game_comes_back_unchanged() {
        let saved = Saved {
            progress: Progress {
                missions: 5,
                races: 2,
                thefts: 7,
                houses: [true, false, true],
                second_house: true,
                mayhem: 3,
                best_wave: 17,
                achievements: 0b101,
                walked: 12.5,
                run_over: 31,
                blown_up: 4,
                hero: Hero::Franky,
                city: City::Torina,
                clothes: [12, 2, 4],
                arms: Arms::read(&[5, 3, 12, 0, 0, 0, 0, 2, 9, 1, 0, 0]),
            },
            money: 12_345,
            health: 64.0,
            armor: 20.0,
            hours: 23,
            minutes: 59,
            ammo: vec![0, 45, 0, 12, 0, 6, 1, 0, 90, 0, 20],
        };
        assert_eq!(Saved::read(&saved.write()), Some(saved));
    }

    #[test]
    fn damaged_files_are_refused_and_old_ones_filled_up() {
        assert_eq!(Saved::read(""), None);
        assert_eq!(Saved::read("missions x\nmoney 3\n"), None);
        let old = Saved::read("missions 2\nmoney 50\n").unwrap();
        assert_eq!((old.progress.houses, old.hours), ([false, false, true], 8));
        assert!(!old.progress.second_house);
        assert_eq!((old.progress.hero, old.progress.city), (Hero::Eric, City::Seaside));
        // Nobody wears what he does not have.
        let odd = "missions 2\nmoney 50\nhero Eric\nclothes 12 2 4\n";
        assert_eq!(Saved::read(odd).unwrap().progress.clothes, [10, 2, 4]);
        // And those from Miami are found again.
        let gomez = Saved { progress: Progress::new(Hero::Gomez, City::Torina), ..Saved::read(odd).unwrap() };
        assert_eq!(Saved::read(&gomez.write()), Some(gomez));
    }

    fn game(missions: usize) -> Saved {
        Saved::read(&format!("missions {missions}\nmoney 50\n")).unwrap()
    }

    /// An empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("cl3-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder.join("save.txt")
    }

    #[test]
    fn another_game_pushes_the_autosave_aside() {
        let auto = folder("aside");
        let put = |place: Place, missions| {
            replace_file(&place.path(&auto), &game(missions).write()).unwrap();
        };
        let look = || Shelf::look_at(&auto);
        // Nothing there yet.
        assert!(!look().would_lose(None));
        make_way(&auto, None).unwrap();
        assert_eq!(look(), Shelf::default());

        put(Place::Auto, 1);
        assert!(!look().would_lose(None));
        make_way(&auto, None).unwrap();
        assert_eq!(*look().at(Place::Auto), Found::Nothing);
        assert_eq!(*look().at(Place::Previous), Found::Game(game(1)));

        // Going on with the autosave changes nothing.
        put(Place::Auto, 2);
        assert!(!look().would_lose(Some(&game(2))));
        make_way(&auto, Some(&game(2))).unwrap();
        assert_eq!(*look().at(Place::Previous), Found::Game(game(1)));
        // The two change places.
        assert!(!look().would_lose(Some(&game(1))));
        make_way(&auto, Some(&game(1))).unwrap();
        assert_eq!(*look().at(Place::Auto), Found::Game(game(1)));
        assert_eq!(*look().at(Place::Previous), Found::Game(game(2)));

        // Now something would be lost, until it is in a slot.
        assert!(look().would_lose(None));
        put(Place::Slot(3), 2);
        assert!(!look().would_lose(None));
        assert!(look().auto_moves(None));
        put(Place::Slot(0), 1);
        assert!(!look().auto_moves(None));
        fs::remove_dir_all(auto.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_damaged_file_is_not_an_empty_one() {
        let auto = folder("damaged");
        fs::write(Place::Slot(1).path(&auto), [0xff, 0xfe, 0x00]).unwrap();
        fs::write(&auto, "").unwrap();
        let shelf = Shelf::look_at(&auto);
        assert_eq!(*shelf.at(Place::Slot(1)), Found::Damaged);
        assert_eq!(*shelf.at(Place::Auto), Found::Damaged);
        assert_eq!(*shelf.at(Place::Slot(0)), Found::Nothing);
        fs::remove_dir_all(auto.parent().unwrap()).unwrap();
    }
}
