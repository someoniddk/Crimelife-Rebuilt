//! What the player has chosen in the settings, and the file that remembers it.

use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapter;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::audio::GameAudio;
use crate::controls::{Action, Input, Pair};
use crate::mixer::{Bus, BUSES};
use crate::pad::{self, Brand};
use crate::player::FollowCamera;
use crate::progress::{bare_run, data_file, replace_file};
use crate::radio::Source;

/// Sizes of the window, if it does not fill the screen.
pub const SIZES: [[u32; 2]; 7] = [
    [640, 480],
    [960, 720],
    [1280, 720],
    [1280, 960],
    [1600, 900],
    [1600, 1200],
    [1920, 1080],
];
const FIRST_SIZE: usize = 1;
/// In the file, for an action that has lost its key to another.
const NO_KEY: &str = "none";
/// Samples per pixel.
pub const SMOOTHING: [(&str, Msaa); 3] =
    [("Off", Msaa::Off), ("2x", Msaa::Sample2), ("4x", Msaa::Sample4)];
/// Where the haze begins and where it hides everything. The last one is the
/// original's `d3d_set_fog`; the others have its proportions of 800, 1200 and
/// 1600 for `global.viewdist`.
/// The nearest one came later, and the numbers are in the players' files.
pub const DISTANCES: [(&str, [f32; 2]); 4] = [
    ("Low", [750.0, 1500.0]),
    ("Normal", [1125.0, 2250.0]),
    ("High", [1500.0, 3000.0]),
    ("Very low", [450.0, 900.0]),
];
/// The distances from near to far.
pub const NEAR_TO_FAR: [usize; 4] = [3, 0, 1, 2];
/// Of the 3D picture, in percent of the window. HUD and menus stay sharp.
pub const RESOLUTIONS: [u32; 4] = [50, 67, 75, 100];
/// Frames per second at most.
pub const LIMITS: [Option<u32>; 5] = [None, Some(30), Some(60), Some(120), Some(144)];
/// Rain and snow, in percent.
pub const WEATHER: [(&str, usize); 2] = [("Less", 34), ("Full", 100)];
/// So many people fall limp at the same time.
pub const RAGDOLLS: [usize; 3] = [6, 12, 36];
/// Resolution, distance, smoothing, weather and ragdolls at once, each a
/// number in its list.
pub const PRESETS: [(&str, [usize; 5]); 3] = [
    ("Low", [1, 0, 0, 0, 0]),
    ("Medium", [3, 1, 1, 1, 1]),
    ("High", [3, 2, 2, 1, 2]),
];
/// How much violence is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gore {
    /// Limbs come off, wounds and bruises are seen on the skin, and blood
    /// stays on the ground.
    Full,
    /// As much blood as in the original.
    Classic,
    Off,
}

pub const GORE: [(&str, Gore); 3] =
    [("Full", Gore::Full), ("Classic", Gore::Classic), ("No blood", Gore::Off)];
/// How many people are about, in percent of the original's number.
pub const CROWDS: [(&str, usize); 5] = [
    ("Few", 50),
    ("Original", 100),
    ("Double", 200),
    ("Busy (3x)", 300),
    ("Packed (5x)", 500),
];
const FIRST_CROWD: usize = 1;
/// Volumes and the speed of the mouse go in steps of this many percent.
pub const STEP: i32 = 5;
pub const MOUSE_RANGE: [i32; 2] = [20, 300];

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    keys: HashMap<Action, Pair>,
    /// Percent.
    pub mouse: i32,
    pub upside_down: bool,
    /// Speed of the right stick of a controller, in percent.
    pub stick: i32,
    pub stick_upside_down: bool,
    /// The controller the player holds right now, if that is not the keyboard.
    /// Not in the file.
    pub pad: Option<Brand>,
    pub fullscreen: bool,
    /// Number in `SIZES`.
    pub size: usize,
    /// Number in `DISTANCES`.
    pub distance: usize,
    /// Number in `SMOOTHING`.
    pub smoothing: usize,
    /// Number in `RESOLUTIONS`.
    pub resolution: usize,
    /// Number in `LIMITS`.
    pub limit: usize,
    /// Number in `WEATHER`.
    pub weather: usize,
    /// Number in `RAGDOLLS`.
    pub falling: usize,
    /// Number in `GORE`.
    pub gore: usize,
    /// Number in `CROWDS`.
    pub crowd: usize,
    /// The dead fall by the laws of physics, not as in the original.
    pub ragdolls: bool,
    /// Of the phone, a number in `phone::WALLPAPERS`.
    pub wallpaper: usize,
    pub vsync: bool,
    /// `global.showfps`
    pub show_fps: bool,
    /// Percent.
    pub master: i32,
    /// Percent, in the order of `Bus`.
    pub volumes: [i32; BUSES],
    /// What the car radio plays.
    pub radio: Source,
    /// The folder with the player's own music.
    pub music: Option<String>,
    /// What the player likes in a headset.
    #[cfg(feature = "vr")]
    pub headset: crate::vr::control::Comfort,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keys: Action::ALL.into_iter().map(|action| (action, action.first_keys())).collect(),
            mouse: 100,
            upside_down: false,
            stick: 100,
            stick_upside_down: false,
            pad: None,
            fullscreen: false,
            size: FIRST_SIZE,
            // A phone has less to give.
            distance: if cfg!(target_os = "android") { 1 } else { 2 },
            smoothing: if cfg!(all(target_os = "android", not(feature = "vr"))) { 0 } else { SMOOTHING.len() - 1 },
            resolution: RESOLUTIONS.len() - 1,
            limit: 0,
            weather: 1,
            falling: RAGDOLLS.len() - 1,
            gore: 0,
            crowd: FIRST_CROWD,
            ragdolls: true,
            wallpaper: 0,
            vsync: true,
            show_fps: false,
            master: 100,
            volumes: [100; BUSES],
            radio: Source::default(),
            music: None,
            #[cfg(feature = "vr")]
            headset: default(),
        }
    }
}

impl Settings {
    pub fn keys(&self, action: Action) -> Pair {
        self.keys.get(&action).copied().unwrap_or([None, None])
    }

    fn chosen(&mut self) -> [&mut usize; 5] {
        [
            &mut self.resolution,
            &mut self.distance,
            &mut self.smoothing,
            &mut self.weather,
            &mut self.falling,
        ]
    }

    /// Number in `PRESETS`, if everything is as one of them has it.
    pub fn preset(&self) -> Option<usize> {
        let mut own = self.clone();
        let chosen = own.chosen().map(|number| *number);
        PRESETS.iter().position(|(_, numbers)| *numbers == chosen)
    }

    pub fn use_preset(&mut self, preset: usize) {
        for (number, to) in self.chosen().into_iter().zip(PRESETS[preset].1) {
            *number = to;
        }
    }

    /// Percent.
    pub fn resolution(&self) -> u32 {
        RESOLUTIONS[self.resolution]
    }

    pub fn frame_limit(&self) -> Option<u32> {
        LIMITS[self.limit]
    }

    /// The haze hides nothing that would not be missed.
    pub fn sees_all(&self) -> bool {
        self.distance == 2
    }

    /// So many drops or flakes instead of `count`.
    pub fn weather(&self, count: usize) -> usize {
        (count * WEATHER[self.weather].1).div_ceil(100)
    }

    pub fn most_falling(&self) -> usize {
        RAGDOLLS[self.falling]
    }

    pub fn gore(&self) -> Gore {
        GORE[self.gore].1
    }

    /// So many people instead of `count` of the original.
    pub fn crowd(&self, count: usize) -> usize {
        (count * CROWDS[self.crowd].1).div_ceil(100)
    }

    /// What to press for an action, as it is written on the screen.
    pub fn key_label(&self, action: Action) -> &'static str {
        self.keys(action).into_iter().flatten().next().map_or("(NO KEY)", Input::label)
    }

    /// Gives a button to an action. Whatever it competes with gets the old one
    /// instead, if there is one to give. Returns that action.
    pub fn bind(&mut self, action: Action, place: usize, button: Input) -> Option<Action> {
        let old = self.keys(action)[place];
        let mut changed = None;
        for other in Action::ALL {
            let mut pair = self.keys(other);
            if other == action {
                // The same button twice would be a waste.
                if pair[1 - place] == Some(button) {
                    pair[1 - place] = old;
                }
                pair[place] = Some(button);
            } else if !action.may_share(other) && pair.contains(&Some(button)) {
                let at = if pair[0] == Some(button) { 0 } else { 1 };
                // Unless that takes away what a third one needs.
                pair[at] = old.filter(|old| {
                    pair[1 - at] != Some(*old)
                        && Action::ALL.into_iter().all(|third| {
                            third == action
                                || third.may_share(other)
                                || !self.keys(third).contains(&Some(*old))
                        })
                });
                if pair[0].is_none() {
                    pair.swap(0, 1);
                }
                changed = Some(other);
            } else {
                continue;
            }
            self.keys.insert(other, pair);
        }
        changed
    }

    /// Takes the second key away. The first one always stays.
    pub fn unbind(&mut self, action: Action) {
        if let Some(pair) = self.keys.get_mut(&action) {
            if pair[0].is_some() {
                pair[1] = None;
            }
        }
    }

    pub fn reset_keys(&mut self) {
        let first = Self::default();
        (self.keys, self.mouse, self.upside_down) = (first.keys, first.mouse, first.upside_down);
    }

    /// Puts the player's keys into a text: `{pay}` becomes `F`.
    pub fn fill(&self, text: &str) -> String {
        if !text.contains('{') {
            return text.to_string();
        }
        if let Some(brand) = self.pad {
            let name = |action, driving| pad::name(action, driving, brand);
            #[cfg(feature = "vr")]
            let text = &match brand {
                Brand::Quest => text
                    .replace("{crouch}", "Ducking, or pulling the RIGHT STICK down,")
                    .replace("{dodge}", "pushing it up while you are down"),
                _ => text.to_string(),
            };
            let (yes, no) = (brand.yes().label(brand), brand.no().label(brand));
            return text
                .replace("{enter}", name(Action::Enter, false))
                .replace("{pay}", name(Action::Pay, false))
                .replace("{job}", name(Action::Job, false))
                .replace("{map}", name(Action::Map, false))
                .replace("{phone}", &format!("'{}'", name(Action::Phone, false)))
                // Only the fire engine tells how to use it.
                .replace("{fire}", name(Action::Fire, true))
                .replace("{crouch}", "Clicking the RIGHT STICK")
                .replace(
                    "{dodge}",
                    &format!("{} + {}", name(Action::Aim, false), name(Action::Jump, false)),
                )
                .replace("{next_song}", name(Action::NextSong, true))
                .replace("{last_song}", name(Action::LastSong, true))
                .replace("{radio}", name(Action::RadioSwitch, true))
                .replace("{yes}", yes)
                .replace("{ok}", yes)
                .replace("{no}", no)
                .replace("{leave}", no)
                .replace("{back}", no)
                .replace("{look}", "LEFT STICK")
                .replace("{turn}", "RIGHT STICK")
                .replace("{paste}", pad::PadButton::West.label(brand));
        }
        let phone = match self.keys(Action::Phone)[0] {
            Some(Input::Key(KeyCode::ArrowUp)) => "the 'UP' arrowkey".to_string(),
            _ => format!("'{}'", self.key_label(Action::Phone)),
        };
        let fire = match self.keys(Action::Fire)[0] {
            Some(Input::Mouse(MouseButton::Left)) => "the left mouse button".to_string(),
            _ => format!("'{}'", self.key_label(Action::Fire)),
        };
        text.replace("{enter}", self.key_label(Action::Enter))
            .replace("{pay}", self.key_label(Action::Pay))
            .replace("{job}", self.key_label(Action::Job))
            .replace("{map}", self.key_label(Action::Map))
            .replace("{next_song}", self.key_label(Action::NextSong))
            .replace("{last_song}", self.key_label(Action::LastSong))
            .replace("{radio}", self.key_label(Action::RadioSwitch))
            .replace("{phone}", &phone)
            .replace("{crouch}", &format!("Holding {}", self.key_label(Action::Crouch)))
            .replace("{dodge}", self.key_label(Action::Dodge))
            .replace("{fire}", &fire)
            .replace("{yes}", "Y / ENTER")
            .replace("{ok}", "ENTER")
            .replace("{no}", "N")
            .replace("{leave}", "F")
            .replace("{back}", "ESC")
            .replace("{look}", "MOVE MOUSE")
            .replace("{turn}", "Q / E or MOUSE")
            .replace("{paste}", "CTRL+V")
    }

    fn write(&self) -> String {
        let mut text = String::from("# Crimelife: Rebuilt settings\n");
        let mut row = |name: &str, value: String| text += &format!("{name} {value}\n");
        row("mouse", self.mouse.to_string());
        row("upside_down", (self.upside_down as u8).to_string());
        row("stick", self.stick.to_string());
        row("stick_upside_down", (self.stick_upside_down as u8).to_string());
        row("fullscreen", (self.fullscreen as u8).to_string());
        row("window", format!("{} {}", SIZES[self.size][0], SIZES[self.size][1]));
        row("distance", self.distance.to_string());
        row("smoothing", self.smoothing.to_string());
        row("resolution", self.resolution.to_string());
        row("fps_limit", self.limit.to_string());
        row("weather", self.weather.to_string());
        row("falling", self.falling.to_string());
        row("gore", self.gore.to_string());
        row("crowd", self.crowd.to_string());
        row("ragdolls", (self.ragdolls as u8).to_string());
        row("wallpaper", self.wallpaper.to_string());
        row("vsync", (self.vsync as u8).to_string());
        row("show_fps", (self.show_fps as u8).to_string());
        row("master", self.master.to_string());
        for bus in Bus::ALL {
            row(&format!("volume.{bus:?}"), self.volumes[bus as usize].to_string());
        }
        row("radio", format!("{:?}", self.radio));
        #[cfg(feature = "vr")]
        for (name, value) in self.headset.rows() {
            row(name, value.to_string());
        }
        if let Some(folder) = &self.music {
            // Names may begin or end with a space.
            row("music", format!("\"{folder}\""));
        }
        for action in Action::ALL {
            let names = self.keys(action).into_iter().flatten().map(Input::name);
            let names = names.collect::<Vec<_>>().join(" ");
            let names = if names.is_empty() { NO_KEY.to_string() } else { names };
            row(&format!("key.{action:?}"), names);
        }
        text
    }

    /// Whatever is missing or wrong keeps its first value.
    fn read(text: &str) -> Self {
        let rows: HashMap<&str, &str> =
            text.lines().filter_map(|line| line.trim().split_once(' ')).collect();
        let number = |name: &str| rows.get(name).and_then(|value| value.trim().parse::<i32>().ok());
        let mut settings = Self::default();
        let percent = |name: &str, [low, high]: [i32; 2], to: &mut i32| {
            if let Some(value) = number(name) {
                *to = value.clamp(low, high);
            }
        };
        #[cfg(feature = "vr")]
        {
            settings.headset = crate::vr::control::Comfort::from_rows(number);
        }
        percent("mouse", MOUSE_RANGE, &mut settings.mouse);
        percent("stick", MOUSE_RANGE, &mut settings.stick);
        percent("master", [0, 100], &mut settings.master);
        for bus in Bus::ALL {
            let name = format!("volume.{bus:?}");
            percent(&name, [0, 100], &mut settings.volumes[bus as usize]);
        }
        for (name, to) in [
            ("upside_down", &mut settings.upside_down),
            ("stick_upside_down", &mut settings.stick_upside_down),
            ("fullscreen", &mut settings.fullscreen),
            ("ragdolls", &mut settings.ragdolls),
            ("vsync", &mut settings.vsync),
            ("show_fps", &mut settings.show_fps),
        ] {
            if let Some(value) = number(name) {
                *to = value == 1;
            }
        }
        for (name, to, count) in [
            ("distance", &mut settings.distance, DISTANCES.len()),
            ("smoothing", &mut settings.smoothing, SMOOTHING.len()),
            ("resolution", &mut settings.resolution, RESOLUTIONS.len()),
            ("fps_limit", &mut settings.limit, LIMITS.len()),
            ("weather", &mut settings.weather, WEATHER.len()),
            ("falling", &mut settings.falling, RAGDOLLS.len()),
            ("gore", &mut settings.gore, GORE.len()),
            ("crowd", &mut settings.crowd, CROWDS.len()),
            ("wallpaper", &mut settings.wallpaper, crate::phone::WALLPAPERS.len()),
        ] {
            if let Some(value) = number(name).filter(|value| (0..count as i32).contains(value)) {
                *to = value as usize;
            }
        }
        if let Some(size) = rows.get("window") {
            let size: Vec<u32> = size.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if let Some(number) = SIZES.iter().position(|known| known[..] == size[..]) {
                settings.size = number;
            }
        }
        if let Some(radio) = rows.get("radio") {
            let chosen = |source: &Source| format!("{source:?}") == radio.trim();
            settings.radio = Source::ALL.into_iter().find(chosen).unwrap_or_default();
        }
        settings.music = rows
            .get("music")
            .and_then(|folder| folder.trim().strip_prefix('"')?.strip_suffix('"'))
            .filter(|folder| !folder.is_empty())
            .map(String::from);
        for action in Action::ALL {
            let Some(names) = rows.get(format!("key.{action:?}").as_str()) else { continue };
            if names.trim() == NO_KEY {
                settings.keys.insert(action, [None, None]);
                continue;
            }
            let mut buttons = names.split_whitespace().filter_map(Input::named);
            if let Some(first) = buttons.next() {
                settings.keys.insert(action, [Some(first), buttons.next()]);
            }
        }
        // Actions that are newer than the file leave the player's keys alone.
        let chosen = |action: &Action| rows.contains_key(format!("key.{action:?}").as_str());
        for new in Action::ALL.into_iter().filter(|action| !chosen(action)) {
            let taken = |button: &Input| {
                Action::ALL.into_iter().filter(chosen).any(|other| {
                    !new.may_share(other) && settings.keys(other).contains(&Some(*button))
                })
            };
            let mut pair = settings.keys(new).map(|button| button.filter(|button| !taken(button)));
            if pair[0].is_none() {
                pair.swap(0, 1);
            }
            settings.keys.insert(new, pair);
        }
        settings
    }
}

fn file() -> Option<PathBuf> {
    data_file("settings.txt")
}

pub fn load_settings() -> Settings {
    if bare_run() {
        return Settings::default();
    }
    file()
        .and_then(|path| fs::read_to_string(path).ok())
        .map_or_else(Settings::default, |text| Settings::read(&text))
}

pub fn window_mode(settings: &Settings) -> WindowMode {
    if settings.fullscreen || cfg!(target_os = "android") {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    }
}

pub fn present_mode(settings: &Settings) -> PresentMode {
    if settings.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    }
}

/// Every card draws with one or four samples; some lack two.
fn smoothing(wanted: Msaa, can: impl Fn(u32) -> bool) -> Msaa {
    if wanted == Msaa::Off || can(wanted.samples()) { wanted } else { Msaa::Sample4 }
}

fn can_smooth(adapter: &RenderAdapter, count: u32) -> bool {
    [TextureFormat::Rgba8UnormSrgb, TextureFormat::Depth32Float]
        .into_iter()
        .all(|format| adapter.get_texture_format_features(format).flags.sample_count_supported(count))
}

/// Makes the choices come true, and writes them down once the mouse lets go.
#[allow(clippy::type_complexity)]
pub fn apply_settings(
    settings: Res<Settings>,
    mouse: Res<ButtonInput<MouseButton>>,
    audio: Res<GameAudio>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut DistanceFog, &mut Msaa), With<FollowCamera>>,
    adapter: Option<Res<RenderAdapter>>,
    mut applied: Local<Option<Settings>>,
    mut written: Local<Option<String>>,
    mut unsaved: Local<bool>,
) {
    // Sent in every frame, like everything the mixer has to know.
    let share = |percent: i32| (percent as f32 / 100.0).powi(2);
    audio.volumes(settings.volumes.map(|volume| share(volume) * share(settings.master)));

    if written.is_none() {
        *written = Some(settings.write());
    }
    if applied.as_ref() != Some(&*settings) {
        if let Ok(mut window) = windows.single_mut() {
            let mode = window_mode(&settings);
            if window.mode != mode {
                window.mode = mode;
            }
            // The headset has a beat of its own, which the window must not slow down.
            let present = if crate::in_headset() { PresentMode::AutoNoVsync } else { present_mode(&settings) };
            if window.present_mode != present {
                window.present_mode = present;
            }
            // Only a new choice changes the size, so that the player can still
            // pull the window to any other.
            let before = applied.as_ref().map(|old| (old.size, old.fullscreen));
            if before.is_some_and(|old| old != (settings.size, settings.fullscreen))
                && !settings.fullscreen
                && !cfg!(target_os = "android")
            {
                let [width, height] = SIZES[settings.size];
                window.resolution.set(width as f32, height as f32);
            }
        }
        if let Ok((mut fog, mut msaa)) = cameras.single_mut() {
            let [start, end] = DISTANCES[settings.distance].1;
            fog.falloff = FogFalloff::Linear { start, end };
            msaa.set_if_neq(smoothing(SMOOTHING[settings.smoothing].1, |count| {
                adapter.as_ref().is_none_or(|adapter| can_smooth(adapter, count))
            }));
        }
        *applied = Some(settings.clone());
        *unsaved = true;
    }
    if !*unsaved || mouse.pressed(MouseButton::Left) || bare_run() {
        return;
    }
    *unsaved = false;
    let text = settings.write();
    if written.as_ref() != Some(&text) {
        let stored = file()
            .ok_or_else(|| std::io::Error::other("no home directory"))
            .and_then(|path| replace_file(&path, &text));
        *written = Some(text);
        if let Err(error) = stored {
            warn!("cannot keep the settings: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const J: Input = Input::Key(KeyCode::KeyJ);
    const W: Input = Input::Key(KeyCode::KeyW);
    const E: Input = Input::Key(KeyCode::KeyE);

    #[test]
    fn settings_come_back_unchanged() {
        let mut settings = Settings {
            mouse: 140,
            upside_down: true,
            stick: 140,
            stick_upside_down: true,
            fullscreen: true,
            size: 4,
            distance: 0,
            smoothing: 1,
            gore: 2,
            crowd: 4,
            ragdolls: false,
            vsync: false,
            show_fps: true,
            master: 35,
            volumes: [0, 20, 45, 100],
            radio: Source::Mixed,
            music: Some(" /home/me/My \"best\" music # 1 ".into()),
            ..default()
        };
        settings.bind(Action::Horn, 0, Input::Mouse(MouseButton::Middle));
        settings.bind(Action::Run, 1, J);
        settings.unbind(Action::Pistol);
        // This takes W away from walking and has nothing to give back.
        assert_eq!(settings.bind(Action::Map, 1, W), Some(Action::Accelerate));
        assert_eq!(settings.keys(Action::Forward), [None, None]);
        assert_eq!(Settings::read(&settings.write()), settings);
    }

    #[test]
    fn nonsense_in_the_file_does_no_harm() {
        assert_eq!(Settings::read(""), Settings::default());
        let text = "mouse x\nmaster 900\ndistance 7\ngore 3\ncrowd -1\nwindow 3 4 5\nkey.Horn Banana\nkey.Jump\n";
        assert_eq!(Settings::read(text), Settings::default());
    }

    #[test]
    fn the_town_is_as_full_as_the_original_unless_told_otherwise() {
        let mut settings = Settings::default();
        assert_eq!((settings.gore(), settings.crowd(8)), (Gore::Full, 8));
        settings.crowd = 0;
        assert_eq!((settings.crowd(8), settings.crowd(3)), (4, 2));
        settings.crowd = CROWDS.len() - 1;
        assert_eq!(settings.crowd(8), 40);
    }

    #[test]
    fn a_card_that_lacks_a_smoothing_gets_the_next_better_one() {
        for (_, wanted) in SMOOTHING {
            assert_eq!(smoothing(wanted, |_| true), wanted);
        }
        assert_eq!(smoothing(Msaa::Sample2, |count| count != 2), Msaa::Sample4);
        assert_eq!(smoothing(Msaa::Off, |count| count == 4), Msaa::Off);
    }

    #[test]
    fn choices_about_performance_are_kept_and_old_files_mean_the_same() {
        let old = Settings::read("distance 0\nsmoothing 1\nvsync 0\n");
        assert_eq!(DISTANCES[old.distance].0, "Low");
        assert_eq!((old.resolution(), old.frame_limit(), old.vsync), (100, None, false));
        assert_eq!((old.weather(260), old.most_falling()), (260, 36));
        for preset in 0..PRESETS.len() {
            let mut settings = Settings { limit: 2, ..default() };
            settings.use_preset(preset);
            let read = Settings::read(&settings.write());
            assert_eq!((read.preset(), read.frame_limit()), (Some(preset), Some(60)));
            assert_eq!(read, settings);
        }
        let mut few = Settings::default();
        few.use_preset(0);
        assert_eq!((few.weather(7), few.most_falling()), (3, 6));
        // Nonsense is left alone.
        assert_eq!(Settings::read("resolution 9\nfps_limit -1\n"), Settings::default());
        let mut order = NEAR_TO_FAR.map(|number| DISTANCES[number].1[1]);
        order.sort_by(f32::total_cmp);
        assert_eq!(order, NEAR_TO_FAR.map(|number| DISTANCES[number].1[1]));
    }

    #[test]
    fn new_actions_do_not_take_keys_the_player_has_chosen() {
        // A file from before the radio could be tuned.
        let old = "key.Horn KeyR\nkey.Pay KeyF KeyG\nkey.Run KeyT\n";
        let settings = Settings::read(old);
        assert_eq!(settings.keys(Action::Horn)[0], Some(Input::Key(KeyCode::KeyR)));
        assert_eq!(settings.keys(Action::NextSong), [None, None]);
        assert_eq!(settings.keys(Action::RadioSwitch), [None, None]);
        // Nobody runs at the wheel.
        assert_eq!(settings.keys(Action::LastSong), Action::LastSong.first_keys());
        assert_eq!((settings.radio, settings.music), (Source::Classic, None));
    }

    #[test]
    fn a_taken_key_is_swapped() {
        let mut settings = Settings::default();
        assert_eq!(settings.bind(Action::Jump, 0, J), None);
        assert_eq!(settings.keys(Action::Jump)[0], Some(J));
        // Walking and driving never happen at once, so both may use W.
        assert!(settings.bind(Action::Enter, 0, W).is_some());
        assert_eq!(settings.keys(Action::Enter)[0], Some(W));
        assert_eq!(settings.keys(Action::Forward)[0], Some(E));
        assert_eq!(settings.keys(Action::Accelerate)[0], Some(E));
    }

    #[test]
    fn no_choice_leaves_an_action_without_a_key_or_two_with_the_same() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let buttons: Vec<Input> =
            Action::ALL.iter().flat_map(|action| action.first_keys()).flatten().collect();
        let mut settings = Settings::default();
        for _ in 0..4000 {
            let action = Action::ALL[rng.gen_range(0..Action::ALL.len())];
            let button = buttons[rng.gen_range(0..buttons.len())];
            let place = rng.gen_range(0..2);
            settings.bind(action, place, button);
            assert_eq!(settings.keys(action)[place], Some(button));
            for a in Action::ALL {
                let keys = settings.keys(a);
                assert!(keys[0].is_none() || keys[0] != keys[1], "{a:?}");
                for b in Action::ALL.into_iter().filter(|b| !a.may_share(*b)) {
                    for button in keys.into_iter().flatten() {
                        assert!(!settings.keys(b).contains(&Some(button)), "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn texts_name_the_keys_that_were_chosen() {
        let mut settings = Settings::default();
        assert_eq!(settings.fill("{pay}  UZI, $400"), "F  UZI, $400");
        assert_eq!(settings.fill("Press {phone} to"), "Press the 'UP' arrowkey to");
        settings.bind(Action::Phone, 0, J);
        assert_eq!(settings.fill("Press {phone} to"), "Press 'J' to");
    }
}
