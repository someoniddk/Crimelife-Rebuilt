//! Mods: folders in `mods` beside the saved games. Each one can replace the
//! game's files (`assets/`), tune its vehicles (`tuning.toml`) and run a Rhai
//! script (`main.rhai`, see `scripting.rs`). `MODDING.md` tells modders how.
//!
//! The mods are read once, when the game starts, before Bevy's asset server:
//! turning one on or off takes effect at the next start.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use bevy::asset::io::file::FileAssetReader;
use bevy::asset::io::{AssetReader, AssetReaderError, PathStream, Reader};
use bevy::prelude::*;

use crate::physics::Handling;
use crate::vehicles::{self, Vehicle, VehicleSpec};

pub const INFO_FILE: &str = "mod.toml";
pub const TUNING_FILE: &str = "tuning.toml";
pub const SCRIPT_FILE: &str = "main.rhai";
pub const ASSETS_FOLDER: &str = "assets";
/// Folder names of the mods that are turned off, one a line.
pub const DISABLED_FILE: &str = "disabled.txt";
/// Tuning multiplies by no less and no more than this.
pub const TUNING_RANGE: [f32; 2] = [0.25, 4.0];
/// A script larger than this is not read.
const LARGEST_SCRIPT: u64 = 1024 * 1024;

const README: &str = "Crimelife: Rebuilt mods\n\
\n\
Put each mod in a folder of its own here. A mod can hold:\n\
  mod.toml     its name, author, version and description\n\
  assets/      files that replace the game's, at the same paths\n\
  tuning.toml  vehicle speed, acceleration, turning and brakes\n\
  main.rhai    a script\n\
\n\
Turn mods on and off under Settings > Mods, then start the game again.\n\
MODDING.md, beside the game, tells all about it.\n";

/// How much a mod changes a vehicle: each a multiple of the game's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Top speed.
    pub speed: f32,
    /// How quickly it gets up to speed.
    pub acceleration: f32,
    pub turning: f32,
    pub brakes: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { speed: 1.0, acceleration: 1.0, turning: 1.0, brakes: 1.0 }
    }
}

/// One mod, as found in its folder.
#[derive(Clone, Default)]
pub struct ModInfo {
    /// The name of its folder, which tells mods apart.
    pub folder: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub root: PathBuf,
    pub enabled: bool,
    /// It has an `assets` folder.
    pub has_assets: bool,
    /// The vehicles it tunes, by the name the trainer gives them.
    pub tuning: Vec<(&'static VehicleSpec, Tuning)>,
    /// The source of its script.
    pub script: Option<String>,
    /// What is wrong with its files, to show on the Mods page.
    pub problems: Vec<String>,
}

impl ModInfo {
    /// What it has, for the Mods page: "FILES, TUNING, SCRIPT".
    pub fn contents(&self) -> String {
        let mut parts = Vec::new();
        if self.has_assets {
            parts.push("FILES");
        }
        if !self.tuning.is_empty() {
            parts.push("TUNING");
        }
        if self.script.is_some() {
            parts.push("SCRIPT");
        }
        if parts.is_empty() {
            "NOTHING YET".into()
        } else {
            parts.join(", ")
        }
    }
}

/// Where the mods are: `mods` beside the saved games.
pub fn folder() -> Option<PathBuf> {
    crate::progress::data_file("mods")
}

/// The mods that were there when the game started. Tests see none, so that
/// what is installed on the computer changes nothing.
pub fn installed() -> &'static [ModInfo] {
    static INSTALLED: OnceLock<Vec<ModInfo>> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        if cfg!(test) {
            return Vec::new();
        }
        let Some(dir) = folder() else {
            return Vec::new();
        };
        if !dir.is_dir() {
            if let Err(error) = std::fs::create_dir_all(&dir) {
                warn!("cannot make the mods folder {}: {error}", dir.display());
                return Vec::new();
            }
            let _ = std::fs::write(dir.join("README.txt"), README);
        }
        let mods = scan(&dir);
        for found in &mods {
            let state = if found.enabled { "on" } else { "off" };
            info!("mod {} ({}): {state}, {}", found.name, found.folder, found.contents());
            for problem in &found.problems {
                warn!("mod {}: {problem}", found.name);
            }
        }
        mods
    })
}

/// The mods that are turned on, first to last.
pub fn active() -> impl Iterator<Item = &'static ModInfo> {
    installed().iter().filter(|found| found.enabled)
}

/// The folders that are turned off.
pub fn read_disabled(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(DISABLED_FILE))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(String::from)
        .collect()
}

/// Turns a mod on or off for the next start.
pub fn set_enabled(dir: &Path, folder: &str, on: bool) -> std::io::Result<()> {
    let mut off = read_disabled(dir);
    off.retain(|name| name != folder);
    if !on {
        off.push(folder.to_string());
    }
    off.sort();
    let mut text = String::from("# Mods that are turned off, one folder name a line.\n");
    for name in off {
        text.push_str(&name);
        text.push('\n');
    }
    std::fs::write(dir.join(DISABLED_FILE), text)
}

/// Every mod in a folder, in the order of their folder names.
pub fn scan(dir: &Path) -> Vec<ModInfo> {
    let off = read_disabled(dir);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    folders.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.0.cmp(&b.0)));
    folders
        .into_iter()
        .map(|(name, root)| {
            let enabled = !off.contains(&name);
            read_mod(&root, &name, enabled)
        })
        .collect()
}

fn read_mod(root: &Path, folder: &str, enabled: bool) -> ModInfo {
    let mut found = ModInfo {
        folder: folder.to_string(),
        name: folder.to_string(),
        root: root.to_path_buf(),
        enabled,
        has_assets: root.join(ASSETS_FOLDER).is_dir(),
        ..default()
    };
    if let Ok(text) = std::fs::read_to_string(root.join(INFO_FILE)) {
        match text.parse::<toml::Table>() {
            Ok(table) => {
                for (key, value) in table {
                    let Some(text) = value.as_str() else {
                        found.problems.push(format!("{INFO_FILE}: {key} should be text in quotes"));
                        continue;
                    };
                    let text = text.trim().to_string();
                    match key.as_str() {
                        "name" if !text.is_empty() => found.name = text,
                        "name" => {}
                        "author" => found.author = text,
                        "version" => found.version = text,
                        "description" => found.description = text,
                        _ => found.problems.push(format!("{INFO_FILE}: unknown setting {key}")),
                    }
                }
            }
            Err(error) => found.problems.push(format!("{INFO_FILE}: {}", first_line(&error.to_string()))),
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join(TUNING_FILE)) {
        let (tuning, problems) = parse_tuning(&text);
        found.tuning = tuning;
        found.problems.extend(problems.into_iter().map(|problem| format!("{TUNING_FILE}: {problem}")));
    }
    let script = root.join(SCRIPT_FILE);
    if script.is_file() {
        let size = std::fs::metadata(&script).map(|meta| meta.len()).unwrap_or(0);
        if size > LARGEST_SCRIPT {
            found.problems.push(format!("{SCRIPT_FILE} is larger than 1 MB"));
        } else {
            match std::fs::read_to_string(&script) {
                Ok(source) => found.script = Some(source),
                Err(error) => found.problems.push(format!("{SCRIPT_FILE}: {error}")),
            }
        }
    }
    found
}

fn first_line(text: &str) -> String {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or(text).trim().to_string()
}

/// Reads `[vehicle."Name"]` tables of multipliers.
pub fn parse_tuning(text: &str) -> (Vec<(&'static VehicleSpec, Tuning)>, Vec<String>) {
    let mut tuning = Vec::new();
    let mut problems = Vec::new();
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(error) => return (tuning, vec![first_line(&error.to_string())]),
    };
    for (key, value) in table {
        if key != "vehicle" {
            problems.push(format!("unknown table {key}; vehicles go under [vehicle.\"Name\"]"));
            continue;
        }
        let Some(vehicles) = value.as_table() else {
            problems.push("vehicle should be a table".into());
            continue;
        };
        for (name, settings) in vehicles {
            let Some(spec) = vehicles::spec_named(name) else {
                problems.push(format!("no vehicle called \"{name}\""));
                continue;
            };
            let Some(settings) = settings.as_table() else {
                problems.push(format!("\"{name}\" should be a table"));
                continue;
            };
            let mut tuned = Tuning::default();
            for (setting, value) in settings {
                let number = value.as_float().or_else(|| value.as_integer().map(|number| number as f64));
                let Some(number) = number.map(|number| number as f32) else {
                    problems.push(format!("\"{name}\".{setting} should be a number"));
                    continue;
                };
                let clamped = number.clamp(TUNING_RANGE[0], TUNING_RANGE[1]);
                if !number.is_finite() || clamped != number {
                    problems.push(format!(
                        "\"{name}\".{setting} = {number} is outside {} to {}, so it is {clamped}",
                        TUNING_RANGE[0], TUNING_RANGE[1]
                    ));
                }
                let clamped = if number.is_finite() { clamped } else { 1.0 };
                match setting.as_str() {
                    "speed" => tuned.speed = clamped,
                    "acceleration" => tuned.acceleration = clamped,
                    "turning" => tuned.turning = clamped,
                    "brakes" => tuned.brakes = clamped,
                    _ => problems.push(format!("\"{name}\": unknown setting {setting}")),
                }
            }
            if tuning.iter().any(|(other, _): &(&VehicleSpec, Tuning)| other.is(spec)) {
                problems.push(format!("\"{name}\" is tuned twice; the first counts"));
                continue;
            }
            tuning.push((spec, tuned));
        }
    }
    (tuning, problems)
}

/// The file at `path` under the game's assets, or the copy of the first mod
/// that is turned on and has one.
pub fn find_file(mods: &[ModInfo], game: &Path, path: &str) -> PathBuf {
    mods.iter()
        .filter(|found| found.enabled && found.has_assets)
        .map(|found| found.root.join(ASSETS_FOLDER).join(path))
        .find(|file| file.is_file())
        .unwrap_or_else(|| game.join(path))
}

/// The vehicles that the mods tune, made once for the whole game: the same
/// vehicles, with other numbers. `VehicleSpec::is` still knows them.
#[derive(Resource, Default)]
pub struct TunedVehicles(pub Vec<&'static VehicleSpec>);

impl TunedVehicles {
    pub fn from_mods<'a>(mods: impl Iterator<Item = &'a ModInfo>) -> Self {
        let mut tuned: Vec<&'static VehicleSpec> = Vec::new();
        for found in mods {
            for (spec, tuning) in &found.tuning {
                if tuned.iter().any(|other| other.is(spec)) {
                    continue;
                }
                let handling: &'static Handling = Box::leak(Box::new(spec.handling().tuned(tuning)));
                tuned.push(Box::leak(Box::new(spec.with_handling(handling))));
            }
        }
        Self(tuned)
    }

    pub fn get(&self, spec: &VehicleSpec) -> Option<&'static VehicleSpec> {
        self.0.iter().copied().find(|tuned| tuned.is(spec))
    }
}

pub fn tuned_vehicles() -> TunedVehicles {
    TunedVehicles::from_mods(active())
}

/// New vehicles of a tuned kind drive with the mod's numbers.
pub fn tune_vehicles(tuned: Res<TunedVehicles>, mut vehicles: Query<&mut Vehicle, Added<Vehicle>>) {
    if tuned.0.is_empty() {
        return;
    }
    for mut vehicle in &mut vehicles {
        if let Some(spec) = tuned.get(vehicle.spec) {
            if !std::ptr::eq(vehicle.spec, spec) {
                vehicle.spec = spec;
            }
        }
    }
}

/// Bevy's asset reader, which looks in the `assets` folders of the mods that
/// are turned on before the game's own.
pub struct ModReader {
    /// The mods' folders first, the game's last.
    roots: Vec<FileAssetReader>,
}

impl ModReader {
    pub fn new(mod_roots: Vec<PathBuf>, game: PathBuf) -> Self {
        let roots = mod_roots.into_iter().chain([game]).map(FileAssetReader::new).collect();
        Self { roots }
    }

    pub fn for_game() -> Self {
        let mods = active()
            .filter(|found| found.has_assets)
            .map(|found| found.root.join(ASSETS_FOLDER))
            .collect();
        Self::new(mods, crate::modelfmt::asset_root())
    }

    fn game(&self) -> &FileAssetReader {
        self.roots.last().expect("the game's own folder")
    }

    /// The first folder that has the file.
    fn pick(&self, path: &Path) -> &FileAssetReader {
        let (mods, _) = self.roots.split_at(self.roots.len() - 1);
        mods.iter()
            .find(|root| root.root_path().join(path).is_file())
            .unwrap_or_else(|| self.game())
    }
}

impl AssetReader for ModReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.pick(path).read(path).await
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.pick(path).read_meta(path).await
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        self.game().read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.game().is_directory(path).await
    }
}

/// Opens the mods folder in the file manager.
pub fn open_folder() -> Result<(), String> {
    let dir = folder().ok_or("no folder for the saved games")?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    open_outside(dir.as_os_str())
}

/// Opens a folder or an address with whatever the system has for it.
pub fn open_outside(what: &std::ffi::OsStr) -> Result<(), String> {
    #[cfg(target_os = "android")]
    if let Some(site) = what.to_str() {
        return if site.starts_with("https://") {
            crate::android::open_site(site)
        } else {
            Err(format!("a phone cannot show {site}"))
        };
    }
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(what).spawn().map(|_| ()).map_err(|error| error.to_string())
}

/// What went wrong with mods while playing, by folder: scripts that were
/// turned off. The Mods page shows it.
static TROUBLES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

pub fn report_trouble(folder: &str, text: &str) {
    let mut troubles = TROUBLES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    troubles.retain(|(other, _)| other != folder);
    troubles.push((folder.to_string(), text.to_string()));
}

pub fn trouble(folder: &str) -> Option<String> {
    let troubles = TROUBLES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    troubles.iter().find(|(other, _)| other == folder).map(|(_, text)| text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cl3-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn mods_are_found_in_order() {
        let dir = scratch("order");
        write(dir.join("b-second/mod.toml"), "name = \"Second\"\nauthor = \"Someone\"\nversion = \"1.0\"");
        write(dir.join("A-first/main.rhai"), "fn on_start() {}");
        write(dir.join(".hidden/mod.toml"), "");
        write(dir.join("README.txt"), README);
        let mods = scan(&dir);
        let folders: Vec<&str> = mods.iter().map(|found| found.folder.as_str()).collect();
        assert_eq!(folders, ["A-first", "b-second"]);
        assert_eq!((mods[0].name.as_str(), mods[0].contents().as_str()), ("A-first", "SCRIPT"));
        assert_eq!((mods[1].name.as_str(), mods[1].author.as_str()), ("Second", "Someone"));
        assert_eq!(mods[1].contents(), "NOTHING YET");
        assert!(mods.iter().all(|found| found.enabled && found.problems.is_empty()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_mod_toml_still_lists() {
        let dir = scratch("broken");
        write(dir.join("oops/mod.toml"), "name = \"Unclosed\nauthor = 5");
        write(dir.join("odd/mod.toml"), "author = 5\ncolour = \"red\"");
        let mods = scan(&dir);
        assert_eq!(mods.len(), 2);
        let oops = mods.iter().find(|found| found.folder == "oops").unwrap();
        assert_eq!(oops.name, "oops");
        assert_eq!(oops.problems.len(), 1);
        assert!(oops.problems[0].starts_with("mod.toml: "), "{:?}", oops.problems);
        let odd = mods.iter().find(|found| found.folder == "odd").unwrap();
        assert_eq!(odd.problems.len(), 2, "{:?}", odd.problems);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_disabled_mod_replaces_nothing() {
        let dir = scratch("disabled");
        write(dir.join("first/assets/textures/a.png"), "first");
        write(dir.join("second/assets/textures/a.png"), "second");
        write(dir.join("second/assets/audio/b.wav"), "second");
        let game = dir.join("game");
        set_enabled(&dir, "first", false).unwrap();
        let mods = scan(&dir);
        assert!(!mods[0].enabled && mods[1].enabled);
        assert_eq!(find_file(&mods, &game, "textures/a.png"), dir.join("second/assets/textures/a.png"));
        set_enabled(&dir, "second", false).unwrap();
        set_enabled(&dir, "first", true).unwrap();
        assert_eq!(read_disabled(&dir), ["second"]);
        let mods = scan(&dir);
        assert_eq!(find_file(&mods, &game, "textures/a.png"), dir.join("first/assets/textures/a.png"));
        assert_eq!(find_file(&mods, &game, "audio/b.wav"), game.join("audio/b.wav"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_mod_file_wins() {
        let dir = scratch("wins");
        write(dir.join("zz/assets/textures/a.png"), "later");
        write(dir.join("aa/assets/textures/a.png"), "first");
        let game = dir.join("game");
        write(game.join("textures/a.png"), "game");
        write(game.join("textures/c.png"), "game");
        let mods = scan(&dir);
        assert_eq!(find_file(&mods, &game, "textures/a.png"), dir.join("aa/assets/textures/a.png"));
        assert_eq!(find_file(&mods, &game, "textures/c.png"), game.join("textures/c.png"));
        // The asset server's reader picks the same files.
        let reader = ModReader::new(
            mods.iter().map(|found| found.root.join(ASSETS_FOLDER)).collect(),
            game.clone(),
        );
        assert_eq!(reader.pick(Path::new("textures/a.png")).root_path(), &dir.join("aa/assets"));
        assert_eq!(reader.pick(Path::new("textures/c.png")).root_path(), &game);
        assert_eq!(reader.pick(Path::new("textures/none.png")).root_path(), &game);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tuning_names_vehicles_and_clamps() {
        let (tuning, problems) = parse_tuning(
            "[vehicle.\"Mustang (CL3)\"]\nspeed = 1.5\nturning = 2\n\
             [vehicle.Lowrider]\nbrakes = 10\nacceleration = 0.1\nwings = 1\n\
             [vehicle.\"Flying Saucer\"]\nspeed = 2\n\
             [vehicle.lowrider]\nspeed = 2\n\
             [game]\nmoney = 5",
        );
        assert_eq!(tuning.len(), 2, "{problems:?}");
        assert!(tuning[0].0.is(&vehicles::MUSTANG));
        assert_eq!(tuning[0].1, Tuning { speed: 1.5, turning: 2.0, ..default() });
        assert!(tuning[1].0.is(&vehicles::LOWRIDER));
        assert_eq!(tuning[1].1, Tuning { brakes: 4.0, acceleration: 0.25, ..default() });
        assert_eq!(problems.len(), 6, "{problems:?}");
        let (none, problems) = parse_tuning("speed = ");
        assert!(none.is_empty() && problems.len() == 1);
    }

    #[test]
    fn tuning_makes_a_car_faster() {
        use crate::physics::{CarMotion, Controls};
        let found = ModInfo {
            enabled: true,
            tuning: vec![(&vehicles::MUSTANG, Tuning { speed: 1.5, acceleration: 2.0, ..default() })],
            ..default()
        };
        let tuned = TunedVehicles::from_mods([&found].into_iter());
        let fast = tuned.get(&vehicles::MUSTANG).expect("the Mustang is tuned");
        assert!(fast.is(&vehicles::MUSTANG) && tuned.get(&vehicles::LOWRIDER).is_none());
        let gas = Controls { throttle: true, ..default() };
        let drive = |handling: &Handling, steps: usize| {
            let mut motion = CarMotion::default();
            for _ in 0..steps {
                motion.step(handling, gas);
            }
            motion.speed()
        };
        let (old, new) = (vehicles::MUSTANG.handling(), fast.handling());
        let top = drive(old, 1500);
        let tuned_top = drive(new, 1500);
        assert!((tuned_top / top - 1.5).abs() < 0.08, "{top} → {tuned_top}");
        assert!((new.top_speed / old.top_speed - 1.5).abs() < 1e-4);
        // Twice the acceleration: further up to speed in the same time.
        assert!(drive(new, 30) > drive(old, 30) * 1.5);
    }
}
