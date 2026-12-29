//! The car radio: the stations of the original, music of the player's own, or
//! both, and the folder that music comes from.
//!
//! As in the original, a new station is picked at random in every vehicle, and
//! one time in eleven the radio is off. New are changing stations, that a song
//! is followed by another one, and that it is already well under way when the
//! player gets in. Songs are decoded while they play, each on a thread of its
//! own, so that a recording of two hours needs no more memory than one of two
//! minutes.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, RawHandleWrapper};
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{SeekMode, SeekTo, Track, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::{Time as Moment, Timestamp};

use crate::arcade::Arcade;
use crate::audio::GameAudio;
use crate::cinema::Cinema;
use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::intro::Intro;
use crate::interiors::{Place, Room};
use crate::menu::{not_at_title, MainMenu};
use crate::mixer::{Resampler, Song};
use crate::modelfmt::asset;
use crate::progress::bare_run;
use crate::settings::Settings;
use crate::vehicles::DrivingState;

pub const STATIONS: usize = 10;
/// What is looked for in the player's folder.
const KINDS: [&str; 5] = ["m4a", "mp3", "ogg", "flac", "wav"];
/// Folders within folders, and how many songs are enough.
const DEEPEST: usize = 8;
const MOST_FOLDERS: usize = 5_000;
const MOST_SONGS: usize = 20_000;

const CLASSIC_GAIN: f32 = 0.5;
/// Music of today is made much louder than that of the original.
const OWN_GAIN: f32 = 0.3;
/// What plays while the whole town is after the player, louder than a radio
/// (the user's wish).
const COMBAT: usize = 3;
const COMBAT_GAIN: f32 = 0.6;
/// The sound of tuning is heard this long before the new station.
pub const TUNING_SECONDS: f32 = 0.9;
/// How long the name of a song can be read, and how long it fades.
const LABEL_SECONDS: f32 = 5.0;
const LABEL_FADE: f32 = 0.8;
const LONGEST_NAME: usize = 52;

/// Seconds of a song that count as its intro, and how much of it is left at
/// least when the player gets in.
const INTRO: f64 = 20.0;
const REST: f64 = 45.0;
/// Seconds in which a song fades in that does not begin at its beginning.
const FADE_IN: f32 = 0.4;

/// Frames in one part of a song, and how many parts wait to be played: about
/// two seconds.
const PART: usize = 4_096;
const PARTS: usize = 24;

/// What the radio plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Classic,
    Own,
    Mixed,
}

impl Source {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Own, Self::Mixed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Crimelife 3 music",
            Self::Own => "My music",
            Self::Mixed => "Mixed (both)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Station {
    /// From 1, as in the original.
    Classic(usize),
    Own(PathBuf),
}

impl Station {
    fn path(&self) -> PathBuf {
        match self {
            Self::Classic(number) => classic_path(*number),
            Self::Own(path) => path.clone(),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Classic(number) => format!("CRIMELIFE: REBUILT RADIO  {number}"),
            Self::Own(path) => {
                let name = path.file_stem().map(|name| name.to_string_lossy()).unwrap_or_default();
                let name = readable(&name, LONGEST_NAME);
                if name.is_empty() { "MY MUSIC".into() } else { name }
            }
        }
    }

    fn gain(&self) -> f32 {
        if matches!(self, Self::Classic(_)) { CLASSIC_GAIN } else { OWN_GAIN }
    }
}

pub fn classic_path(number: usize) -> PathBuf {
    asset(&format!("audio/radio/track{number:02}.ogg"))
}

/// The stations in the order in which one gets to them.
fn arrange(source: Source, songs: &[PathBuf], rng: &mut impl Rng) -> Vec<Station> {
    let mut classic: Vec<_> = (1..=STATIONS).map(Station::Classic).collect();
    let mut own: Vec<_> = songs.iter().cloned().map(Station::Own).collect();
    own.shuffle(rng);
    match source {
        Source::Classic => classic,
        Source::Own => own,
        Source::Mixed if own.is_empty() => classic,
        Source::Mixed => {
            // They take turns, however many of the player's own there are.
            classic.shuffle(rng);
            (0..classic.len().max(own.len()))
                .flat_map(|turn| {
                    [classic[turn % classic.len()].clone(), own[turn % own.len()].clone()]
                })
                .collect()
        }
    }
}

/// What the fonts of the game can show of a name.
fn readable(name: &str, longest: usize) -> String {
    let shown = name.chars().filter_map(|letter| match letter {
        // Wide letters and spaces, as Japanese titles have them.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(letter as u32 - 0xfee0),
        '\u{3000}' | '_' => Some(' '),
        ' '..='~' | '\u{a1}'..='\u{17f}' | '\u{370}'..='\u{3ff}' | '\u{400}'..='\u{4ff}' => {
            Some(letter)
        }
        '\u{2010}'..='\u{2015}' => Some('-'),
        '\u{2018}' | '\u{2019}' => Some('\''),
        '\u{201c}' | '\u{201d}' => Some('"'),
        _ => None,
    });
    let shown = shown.collect::<String>().replace("()", "").replace("[]", "");
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown = shown.trim_matches(|letter: char| letter == '-' || letter == ' ');
    if shown.chars().count() <= longest {
        return shown.to_string();
    }
    let short: String = shown.chars().take(longest - 3).collect();
    format!("{}...", short.trim_end())
}

/// A folder as the settings show it: its end says more than its beginning.
pub fn folder_name(folder: &str, longest: usize) -> String {
    let count = folder.chars().count();
    if count <= longest {
        return folder.to_string();
    }
    let end: String = folder.chars().skip(count - (longest - 3)).collect();
    format!("...{end}")
}

/// All songs in a folder and in those within it.
fn find_songs(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut songs = Vec::new();
    let mut waiting = vec![(folder.to_path_buf(), 0)];
    let mut seen = 0;
    // Only the folder itself has to be there.
    fs::read_dir(folder)?;
    while let Some((folder, depth)) = waiting.pop() {
        seen += 1;
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            // Links to folders could lead round in circles.
            let within = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if within && depth < DEEPEST && seen + waiting.len() < MOST_FOLDERS {
                waiting.push((path, depth + 1));
            } else if is_song(&path) && path.is_file() {
                songs.push(path);
            }
        }
        if songs.len() >= MOST_SONGS {
            break;
        }
    }
    songs.sort();
    songs.truncate(MOST_SONGS);
    Ok(songs)
}

/// Instead of a folder, on a phone: all music that is on it.
#[cfg(any(target_os = "android", test))]
const WHOLE_PHONE: &str = "Music and Download";

/// All songs in the folder of the settings.
fn songs_of(folder: &str) -> std::io::Result<Vec<PathBuf>> {
    #[cfg(target_os = "android")]
    if folder == WHOLE_PHONE {
        let folders = crate::android::music_folders();
        let mut songs: Vec<_> = folders.iter().filter_map(|folder| find_songs(folder).ok()).flatten().collect();
        songs.sort();
        songs.truncate(MOST_SONGS);
        return Ok(songs);
    }
    find_songs(Path::new(folder))
}

/// A phone shows no window for choosing. Instead each press goes on: first all
/// of its music, then each folder that songs are in.
#[cfg(any(target_os = "android", test))]
fn next_folder(now: Option<&str>, songs: &[PathBuf]) -> PathBuf {
    let mut folders: Vec<_> = songs.iter().filter_map(|song| song.parent()).collect();
    folders.sort();
    folders.dedup();
    folders.insert(0, Path::new(WHOLE_PHONE));
    let place = now.and_then(|now| folders.iter().position(|folder| *folder == Path::new(now)));
    folders[place.map_or(0, |place| (place + 1) % folders.len())].to_path_buf()
}

fn is_song(path: &Path) -> bool {
    path.extension()
        .and_then(|kind| kind.to_str())
        .is_some_and(|kind| KINDS.iter().any(|known| kind.eq_ignore_ascii_case(known)))
}

/// Why a song stopped before its end.
enum Stop {
    /// Nobody listens any more.
    Alone,
    Broken(String),
}

/// What two speakers play of a frame with any number of channels, in the order
/// that surround sound has in files: left, right, middle, bass, then those at
/// the back and the sides in pairs.
fn both_ears(frame: &[f32]) -> [f32; 2] {
    const LESS: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let (middle, rest) = match frame {
        [one] => return [*one; 2],
        [left, right] => return [*left, *right],
        [_, _, middle] => (*middle, &[][..]),
        [_, _, _, _] => (0.0, &frame[2..]),
        [_, _, middle, _, _] => (*middle, &frame[3..]),
        [_, _, middle, _, rest @ ..] => (*middle, rest),
        [] => return [0.0; 2],
    };
    std::array::from_fn(|ear| {
        let behind: f32 = rest.iter().skip(ear).step_by(2).sum();
        // Together they would be too loud.
        (frame[ear] + (middle + behind) * LESS) * 0.6
    })
}

/// Seconds in a track, if the file tells.
fn length(track: &Track) -> Option<f64> {
    let rate = track.codec_params.as_ref()?.audio()?.sample_rate.filter(|rate| *rate > 0);
    let counted = track.num_frames.zip(rate).map(|(frames, rate)| frames as f64 / rate as f64);
    counted.or_else(|| {
        let end = Timestamp::new(i64::try_from(track.duration?.get()).ok()?);
        Some(track.time_base?.calc_time(end)?.as_secs_f64())
    })
}

/// Where to come in, for a `part` from 0 to 1: after the intro and well before
/// the end. Short songs are played from the beginning.
fn entrance(length: Option<f64>, part: f64) -> f64 {
    // Most songs are longer than this.
    let last = length.map_or(INTRO + 60.0, |length| (length * 0.75).min(length - REST));
    if last <= INTRO { 0.0 } else { INTRO + (last - INTRO) * part }
}

/// Decodes a file and passes it on, from the beginning or from a later `part`.
fn decode(path: &Path, part: Option<f64>, sender: &SyncSender<Vec<[f32; 2]>>) -> Result<(), Stop> {
    if part.is_some() && decode_from(path, part, sender)? > 0 {
        return Ok(());
    }
    // Some files do not let one jump to a place in them.
    match decode_from(path, None, sender)? {
        0 => Err(Stop::Broken("there is no sound in it".into())),
        _ => Ok(()),
    }
}

/// Returns how many frames there were.
fn decode_from(
    path: &Path,
    place: Option<f64>,
    sender: &SyncSender<Vec<[f32; 2]>>,
) -> Result<u64, Stop> {
    let broken = |error: Error| Stop::Broken(error.to_string());
    let file = File::open(path).map_err(|error| Stop::Broken(error.to_string()))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(kind) = path.extension().and_then(|kind| kind.to_str()) {
        hint.with_extension(&kind.to_ascii_lowercase());
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(broken)?;
    let nothing = || Stop::Broken("there is no sound in it".into());
    let track = format.default_track(TrackType::Audio).ok_or_else(nothing)?;
    let number = track.id;
    let start = place.map_or(0.0, |place| entrance(length(track), place));
    let kind = track.codec_params.as_ref().and_then(|kind| kind.audio()).ok_or_else(nothing)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(kind, &Default::default())
        .map_err(broken)?;

    if start > 0.0 {
        let time = Moment::try_from_secs_f64(start).unwrap_or_default();
        let to = SeekTo::Time { time, track_id: Some(number) };
        if format.seek(SeekMode::Accurate, to).is_err() {
            return Ok(0);
        }
        decoder.reset();
    }

    let mut resampler = Resampler::default();
    let mut samples: Vec<f32> = Vec::new();
    let mut part = Vec::with_capacity(PART * 2);
    let mut frames = 0;
    // An error ends the song like its end does; files are often cut short.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != number {
            continue;
        }
        let sound = match decoder.decode(&packet) {
            Ok(sound) => sound,
            // One bad moment is only skipped.
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count());
        if rate == 0 || channels == 0 {
            continue;
        }
        sound.copy_to_vec_interleaved(&mut samples);
        for frame in samples.chunks_exact(channels) {
            let pair = both_ears(frame);
            // A damaged file must not become a bang.
            let pair = pair.map(|value| if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 });
            let heard = if start > 0.0 { frames as f32 / (rate as f32 * FADE_IN) } else { 1.0 };
            let pair = pair.map(|value| value * heard.min(1.0));
            resampler.push(pair, rate, &mut part);
            frames += 1;
        }
        if part.len() >= PART {
            let full = std::mem::replace(&mut part, Vec::with_capacity(PART * 2));
            sender.send(full).map_err(|_| Stop::Alone)?;
        }
    }
    if !part.is_empty() {
        sender.send(part).map_err(|_| Stop::Alone)?;
    }
    Ok(frames)
}

/// A station that has been tuned in.
struct OnAir {
    station: Station,
    song: Arc<Song>,
    broken: Arc<AtomicBool>,
}

impl OnAir {
    /// `midway`, the song has been playing for a while.
    fn new(station: Station, midway: bool) -> Self {
        let (sender, parts) = sync_channel(PARTS);
        let on_air = Self {
            song: Arc::new(Song::new(parts)),
            broken: Arc::default(),
            station,
        };
        let path = on_air.station.path();
        let broken = on_air.broken.clone();
        let part = midway.then(|| rand::thread_rng().gen_range(0.0..1.0));
        std::thread::spawn(move || {
            if let Err(Stop::Broken(error)) = decode(&path, part, &sender) {
                warn!("the radio cannot play {}: {error}", path.display());
                broken.store(true, Ordering::Relaxed);
            }
        });
        on_air
    }
}

/// The folder that was chosen, if any was, or what went wrong.
type Choice = Result<Option<PathBuf>, &'static str>;

/// What has been found in the player's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    NoFolder,
    Looking,
    /// The folder is gone or may not be read.
    Missing,
    Songs(usize),
}

#[derive(Resource, Default)]
pub struct Radio {
    songs: Vec<PathBuf>,
    /// The folder they come from.
    folder: Option<String>,
    pub shelf: Shelf,
    search: Option<Mutex<Receiver<std::io::Result<Vec<PathBuf>>>>>,
    /// The window in which the player chooses a folder.
    window: Option<Mutex<Receiver<Choice>>>,
    /// Something went wrong with the folder that was chosen.
    pub trouble: &'static str,

    /// What `order` was made for.
    source: Option<Source>,
    order: Vec<Station>,
    place: usize,
    broken: HashSet<Station>,

    vehicle: Option<Entity>,
    /// The player has turned it off, in this vehicle and all others.
    muted: bool,
    /// It happened to be off in this one.
    quiet: bool,
    /// The player has just got in: songs do not start at their beginning.
    midway: bool,
    on_air: Option<OnAir>,
    /// The music of six stars, instead of any station.
    combat: Option<OnAir>,
    /// Seconds until the new station can be heard.
    tuning: f32,
    /// What is written on the screen, and for how long.
    label: String,
    label_left: f32,
}

impl Radio {
    /// The window for choosing a folder is open.
    pub fn choosing(&self) -> bool {
        self.window.is_some()
    }

    fn say(&mut self, text: impl Into<String>) {
        (self.label, self.label_left) = (text.into(), LABEL_SECONDS);
    }

    /// Follows the folder of the settings.
    fn look_for_songs(&mut self, folder: &Option<String>) {
        if self.folder != *folder {
            self.folder.clone_from(folder);
            self.songs.clear();
            self.broken.clear();
            self.source = None;
            (self.search, self.shelf) = (None, Shelf::NoFolder);
            if let Some(folder) = folder {
                let (sender, receiver) = channel();
                let folder = folder.clone();
                std::thread::spawn(move || drop(sender.send(songs_of(&folder))));
                (self.search, self.shelf) = (Some(Mutex::new(receiver)), Shelf::Looking);
            }
        }
        let Some(search) = self.search.as_mut().and_then(|search| search.get_mut().ok()) else {
            return;
        };
        let found = match search.try_recv() {
            Err(TryRecvError::Empty) => return,
            found => found.ok().and_then(Result::ok),
        };
        self.search = None;
        self.source = None;
        self.shelf = match found {
            Some(songs) => {
                self.songs = songs;
                Shelf::Songs(self.songs.len())
            }
            None => Shelf::Missing,
        };
    }

    /// Puts the stations in order after a change in the settings. What is on
    /// stays on, if it is still there.
    fn rearrange(&mut self, source: Source) -> Option<usize> {
        if self.source == Some(source) {
            return None;
        }
        self.source = Some(source);
        self.order = arrange(source, &self.songs, &mut rand::thread_rng());
        let on = self.on_air.as_ref()?;
        let place = self.order.iter().position(|station| *station == on.station);
        if place.is_none() {
            self.on_air = None;
        }
        place
    }

    fn off(&self) -> bool {
        self.vehicle.is_none() || self.muted || self.quiet
    }

    /// Turns to the first station from `place` on that can be played.
    fn tune(&mut self, place: usize, way: isize) {
        self.on_air = None;
        let count = self.order.len();
        let mut place = place;
        for _ in 0..count {
            let station = &self.order[place];
            if !self.broken.contains(station) {
                let station = station.clone();
                self.say(station.name());
                self.on_air = Some(OnAir::new(station, self.midway));
                self.place = place;
                return;
            }
            place = step(place, way, count);
        }
        // While the folder is searched there is nothing to say yet.
        if self.search.is_none() {
            let what = if count == 0 { "NO SONGS FOUND" } else { "NONE OF YOUR SONGS CAN BE PLAYED" };
            self.say(format!("{what} - SEE SETTINGS > AUDIO"));
        }
    }

    /// The combat music starts, or begins again once it is over.
    fn fight(&mut self) {
        let again = match &self.combat {
            None => true,
            Some(on) => on.song.is_over() && !on.broken.load(Ordering::Relaxed),
        };
        if again {
            self.combat = Some(OnAir::new(Station::Classic(COMBAT), false));
        }
    }

    fn anywhere(&self) -> usize {
        rand::thread_rng().gen_range(0..self.order.len().max(1))
    }
}

fn step(place: usize, way: isize, count: usize) -> usize {
    (place as isize + way).rem_euclid(count.max(1) as isize) as usize
}

/// Everything that happens to the radio. Runs in every frame.
#[allow(clippy::too_many_arguments)]
pub fn play_radio(
    time: Res<Time<Real>>,
    doing: Res<Doing>,
    driving: Res<DrivingState>,
    settings: Res<Settings>,
    audio: Res<GameAudio>,
    (crime, menu): (Res<Crime>, Res<MainMenu>),
    (cinema, arcade, inside): (Res<Cinema>, Res<Arcade>, Res<Place>),
    mut radio: ResMut<Radio>,
) {
    let radio = &mut *radio;
    let seconds = time.delta_secs().min(0.1);
    radio.label_left = (radio.label_left - seconds).max(0.0);
    radio.tuning = (radio.tuning - seconds).max(0.0);
    radio.look_for_songs(&settings.music);

    let was_on = radio.on_air.is_some();
    if let Some(place) = radio.rearrange(settings.radio) {
        radio.place = place;
    }
    if crime.rampage() && not_at_title(menu) {
        // All stations are off the air until it is over.
        radio.vehicle = driving.active;
        if radio.on_air.take().is_some() || radio.combat.is_none() {
            (radio.tuning, radio.label_left) = (0.0, 0.0);
            audio.end_tuning();
        }
        let pressed = [Action::NextSong, Action::LastSong, Action::RadioSwitch];
        if radio.vehicle.is_some() && pressed.into_iter().any(|action| doing.just_pressed(action)) {
            radio.say("NO RADIO AT SIX STARS");
        }
        radio.fight();
        // A film, the arcade and Weapon-Nation have music of their own, the last
        // until it dies with the dealer.
        let own = cinema.playing() || arcade.game().is_some() || inside.room() == Some(Room::GunShop);
        let heard = radio.combat.as_ref().filter(|_| !own);
        audio.radio(heard.map(|on| &on.song), COMBAT_GAIN);
        return;
    }
    if radio.combat.take().is_some() {
        // The radio comes back on by itself, if it was on.
        radio.midway = true;
        radio.label_left = 0.0;
    }
    // The station went away with the choice that was made.
    let lost = was_on && radio.on_air.is_none();

    if radio.vehicle != driving.active {
        radio.vehicle = driving.active;
        radio.on_air = None;
        (radio.tuning, radio.label_left) = (0.0, 0.0);
        audio.end_tuning();
        // `floor(random(11))`: station 0 means the radio is off.
        radio.quiet = settings.radio == Source::Classic
            && rand::thread_rng().gen_range(0..=STATIONS) == 0;
        radio.midway = true;
        if !radio.off() {
            radio.tune(radio.anywhere(), 1);
        }
    } else if lost && !radio.off() {
        radio.tuning = TUNING_SECONDS;
        audio.tune();
        radio.midway = false;
        radio.tune(radio.anywhere(), 1);
    }

    if radio.vehicle.is_some() {
        let way = doing.just_pressed(Action::NextSong) as isize
            - doing.just_pressed(Action::LastSong) as isize;
        let switch = doing.just_pressed(Action::RadioSwitch);
        if switch && !radio.off() {
            (radio.muted, radio.quiet) = (true, false);
            (radio.on_air, radio.tuning) = (None, 0.0);
            audio.end_tuning();
            radio.say("RADIO OFF");
        } else if switch || way != 0 {
            // Any of these buttons turns it on.
            radio.midway = false;
            (radio.muted, radio.quiet) = (false, false);
            let place = step(radio.place, way, radio.order.len());
            radio.tune(place, if way < 0 { -1 } else { 1 });
            if radio.on_air.is_some() {
                radio.tuning = TUNING_SECONDS;
                audio.tune();
            }
        }
    }

    // The songs have been found meanwhile.
    if !radio.off() && radio.on_air.is_none() && radio.label_left == 0.0 && !radio.order.is_empty()
    {
        let playable = radio.order.iter().any(|station| !radio.broken.contains(station));
        if playable {
            radio.tune(radio.anywhere(), 1);
        }
    }

    if let Some(on) = &radio.on_air {
        let broken = on.broken.load(Ordering::Relaxed);
        if broken {
            radio.broken.insert(on.station.clone());
        }
        if broken || on.song.is_over() {
            // The next song begins at its beginning.
            radio.midway &= broken;
            let place = step(radio.place, 1, radio.order.len());
            radio.tune(place, 1);
        }
    }
    let heard = radio.on_air.as_ref().filter(|_| radio.tuning == 0.0);
    audio.radio(heard.map(|on| &on.song), heard.map_or(0.0, |on| on.station.gain()));
}

/// Opens the window of the system in which a folder can be chosen, and takes
/// what comes back from it.
pub fn import_folder(
    _main_thread: NonSendMarker,
    windows: Query<&RawHandleWrapper, With<PrimaryWindow>>,
    mut menu: ResMut<MainMenu>,
    mut settings: ResMut<Settings>,
    mut radio: ResMut<Radio>,
) {
    if menu.take_import() && !radio.choosing() && !bare_run() {
        radio.trouble = "";
        #[cfg(target_os = "android")]
        {
            let _ = &windows;
            let now = settings.music.clone();
            let (sender, receiver) = channel();
            std::thread::spawn(move || {
                let choice = match crate::android::may_read_music() {
                    Ok(true) => songs_of(WHOLE_PHONE)
                        .map(|songs| Some(next_folder(now.as_deref(), &songs)))
                        .map_err(|_| "The music of this phone cannot be read."),
                    Ok(false) => Err("Allow music for this app in the phone's settings."),
                    Err(error) => {
                        warn!("cannot ask for the music: {error}");
                        Err("The music of this phone cannot be read.")
                    }
                };
                drop(sender.send(choice));
            });
            radio.window = Some(Mutex::new(receiver));
        }
        #[cfg(not(target_os = "android"))]
        {
            let mut dialog = rfd::AsyncFileDialog::new().set_title("Choose a folder with music");
            if let Some(folder) = settings.music.as_ref().filter(|folder| Path::new(folder).is_dir()) {
                dialog = dialog.set_directory(folder);
            }
            if let Ok(handle) = windows.single() {
                // SAFETY: this system runs on the main thread, where windows live.
                dialog = dialog.set_parent(&unsafe { handle.get_handle() });
            }
            let choice = dialog.pick_folder();
            let (sender, receiver) = channel();
            std::thread::spawn(move || {
                let folder = bevy::tasks::block_on(choice);
                drop(sender.send(Ok(folder.map(|folder| folder.path().to_path_buf()))));
            });
            radio.window = Some(Mutex::new(receiver));
        }
    }

    let Some(window) = &radio.window else { return };
    let answer = match window.lock().map(|window| window.try_recv()) {
        Ok(Err(TryRecvError::Empty)) => return,
        Ok(Ok(answer)) => answer,
        _ => Ok(None),
    };
    radio.window = None;
    let folder = match answer {
        Ok(Some(folder)) => folder,
        Ok(None) => return,
        Err(trouble) => {
            radio.trouble = trouble;
            return;
        }
    };
    let Some(folder) = folder.to_str().filter(|name| !name.chars().any(char::is_control)) else {
        radio.trouble = "The name of that folder cannot be used.";
        return;
    };
    // Chosen again, it is searched again.
    radio.folder = None;
    settings.music = Some(folder.to_string());
    // Whoever picks music wants to hear it.
    if settings.radio == Source::Classic {
        settings.radio = Source::Mixed;
    }
}

/// The lines in the corner that tell what is on.
#[derive(Component)]
pub(crate) enum Label {
    Song,
    Keys,
}

pub fn setup_label(
    mut commands: Commands,
    assets: Res<AssetServer>,
    touch: Res<crate::pad::touch::Touch>,
) {
    let lines = [
        (Label::Song, "fonts/LiberationSans-Bold.ttf", 14.0, 34.0),
        (Label::Keys, "fonts/LiberationSans-Regular.ttf", 10.0, 20.0),
    ];
    for (label, font, size, bottom) in lines {
        // On a phone the buttons are down there.
        let bottom = if touch.on { bottom + 326.0 } else { bottom };
        commands.spawn((
            label,
            Text::default(),
            TextFont {
                font: assets.load(font).into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(Color::NONE),
            TextShadow { offset: Vec2::splat(1.0), color: Color::NONE },
            TextLayout::no_wrap(),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(18.0),
                bottom: Val::Px(bottom),
                ..default()
            },
        ));
    }
}

pub(crate) fn show_label(
    radio: Res<Radio>,
    settings: Res<Settings>,
    (crime, intro): (Res<Crime>, Res<Intro>),
    mut lines: Query<(&Label, &mut Text, &mut TextColor, &mut TextShadow, &mut Visibility)>,
) {
    let shown = radio.label_left > 0.0
        && radio.vehicle.is_some()
        && crime.alive()
        && intro.is_over();
    let alpha = (radio.label_left / LABEL_FADE).min(1.0);
    for (line, mut text, mut colour, mut shadow, mut visibility) in &mut lines {
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let (words, shade) = match line {
            Label::Song => (radio.label.clone(), Color::srgb(1.0, 0.96, 0.80)),
            Label::Keys => (
                if radio.combat.is_some() {
                    String::new()
                } else {
                    settings.fill("{next_song} next     {last_song} back     {radio} radio on / off")
                },
                Color::srgb(0.8, 0.8, 0.8),
            ),
        };
        if **text != words {
            **text = words;
        }
        colour.set_if_neq(TextColor(shade.with_alpha(alpha)));
        shadow.color = Color::BLACK.with_alpha(alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::{mixer, RATE};

    fn own(count: usize) -> Vec<PathBuf> {
        (0..count).map(|number| PathBuf::from(format!("/music/{number}.mp3"))).collect()
    }

    /// A folder of its own for each test.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("cl3-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A tone of one second.
    fn write_wav(path: &Path, rate: u32, channels: u16) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut file = hound::WavWriter::create(path, spec).unwrap();
        for frame in 0..rate {
            let value = (frame as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
            for _ in 0..channels {
                file.write_sample((value * 16_000.0) as i16).unwrap();
            }
        }
        file.finalize().unwrap();
    }

    fn decoded(path: &Path) -> Result<Vec<[f32; 2]>, String> {
        let (sender, parts) = sync_channel(10_000);
        match decode(path, None, &sender) {
            Ok(_) => {
                drop(sender);
                Ok(parts.iter().flatten().collect())
            }
            Err(Stop::Broken(error)) => Err(error),
            Err(Stop::Alone) => Err("alone".into()),
        }
    }

    #[test]
    fn each_choice_plays_what_it_says() {
        let mut rng = rand::thread_rng();
        let classic = |station: &Station| matches!(station, Station::Classic(_));
        let order = arrange(Source::Classic, &own(3), &mut rng);
        assert_eq!(order, (1..=STATIONS).map(Station::Classic).collect::<Vec<_>>());
        let order = arrange(Source::Own, &own(30), &mut rng);
        assert!(order.len() == 30 && !order.iter().any(classic));
        assert!(arrange(Source::Own, &[], &mut rng).is_empty());
        for count in [1, 3, 10, 400] {
            let order = arrange(Source::Mixed, &own(count), &mut rng);
            assert!(order.iter().enumerate().all(|(place, station)| classic(station) == (place % 2 == 0)));
            for number in 1..=STATIONS {
                assert!(order.contains(&Station::Classic(number)));
            }
            for song in own(count) {
                assert!(order.contains(&Station::Own(song)));
            }
        }
        assert!(arrange(Source::Mixed, &[], &mut rng).iter().all(classic));
    }

    #[test]
    fn the_combat_music_is_the_third_track_and_begins_again() {
        let mut radio = Radio::default();
        radio.fight();
        let on = radio.combat.as_ref().unwrap();
        assert_eq!(on.station, Station::Classic(3));
        let song = on.song.clone();
        radio.fight();
        assert!(Arc::ptr_eq(&song, &radio.combat.as_ref().unwrap().song), "it goes on");

        // One that is over.
        let (handle, mut mixer) = mixer();
        let (sender, parts) = sync_channel(1);
        drop(sender);
        let over = Arc::new(Song::new(parts));
        radio.combat.as_mut().unwrap().song = over.clone();
        handle.radio(Some(&over), 1.0);
        for _ in 0..200 {
            mixer.by_ref().take(RATE as usize / 50).for_each(drop);
        }
        assert!(over.is_over());
        radio.fight();
        assert!(!radio.combat.as_ref().unwrap().song.is_over());
    }

    #[test]
    fn going_on_and_back_leads_to_the_same_station() {
        assert_eq!(step(9, 1, 10), 0);
        assert_eq!(step(0, -1, 10), 9);
        assert_eq!(step(step(4, 1, 7), -1, 7), 4);
        assert_eq!(step(0, 1, 0), 0);
    }

    #[test]
    fn broken_songs_are_passed_over() {
        let order: Vec<_> = own(4).into_iter().map(Station::Own).collect();
        let mut radio = Radio { source: Some(Source::Own), order: order.clone(), ..default() };
        radio.broken.extend([order[1].clone(), order[2].clone()]);
        radio.tune(1, 1);
        assert_eq!(radio.place, 3);
        radio.tune(2, -1);
        assert_eq!(radio.place, 0);
        radio.broken.extend(order);
        radio.tune(2, 1);
        assert!(radio.on_air.is_none() && radio.label.starts_with("NONE OF YOUR SONGS"));
        radio.order.clear();
        radio.tune(0, 1);
        assert!(radio.label.starts_with("NO SONGS FOUND"));
    }

    #[test]
    fn a_change_in_the_settings_keeps_what_is_on_if_it_can() {
        let mut radio = Radio { songs: own(5), ..default() };
        radio.rearrange(Source::Classic);
        radio.tune(3, 1);
        let place = radio.rearrange(Source::Mixed).unwrap();
        assert_eq!(radio.order[place], Station::Classic(4));
        assert_eq!(radio.rearrange(Source::Mixed), None);
        assert!(radio.on_air.is_some());
        assert_eq!(radio.rearrange(Source::Own), None);
        assert!(radio.on_air.is_none());
    }

    #[test]
    fn songs_are_found_in_all_folders() {
        let root = folder("find");
        let deep = root.join("Album/Disc 2");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(root.join("not a song.mp3")).unwrap();
        for name in ["b.MP3", "a.m4a", "c.Ogg", "cover.jpg", "._b.mp3", "list.m3u"] {
            fs::write(root.join(name), "x").unwrap();
        }
        fs::write(deep.join("d.flac"), "x").unwrap();
        fs::write(deep.join("e.wav"), "x").unwrap();
        let found = find_songs(&root).unwrap();
        let names: Vec<_> =
            found.iter().map(|path| path.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["d.flac", "e.wav", "a.m4a", "b.MP3", "c.Ogg"]);
        assert!(find_songs(&root.join("nowhere")).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_phone_goes_through_its_folders() {
        let songs = ["/a/Music/one.mp3", "/a/Music/two.mp3", "/a/Music/Rock/three.ogg", "/b/Download/four.flac"];
        let songs = songs.map(PathBuf::from);
        let mut now = None;
        for wanted in [WHOLE_PHONE, "/a/Music", "/a/Music/Rock", "/b/Download", WHOLE_PHONE] {
            let next = next_folder(now.as_deref(), &songs);
            assert_eq!(next, Path::new(wanted));
            now = Some(next.to_str().unwrap().to_string());
        }
        // The folder of the settings is gone, or there is no music at all.
        assert_eq!(next_folder(Some("/c"), &songs), Path::new(WHOLE_PHONE));
        assert_eq!(next_folder(Some(WHOLE_PHONE), &[]), Path::new(WHOLE_PHONE));
    }

    #[test]
    fn a_song_keeps_its_length_at_any_rate() {
        let root = folder("rate");
        for (rate, channels) in [(8_000, 1), (44_100, 2), (48_000, 2), (96_000, 2), (44_100, 6)] {
            let path = root.join(format!("{rate}-{channels}.wav"));
            write_wav(&path, rate, channels);
            let frames = decoded(&path).unwrap();
            assert!(frames.len().abs_diff(RATE as usize) < 8, "{rate} {}", frames.len());
            let loudest = frames.iter().flatten().fold(0.0f32, |most, value| most.max(value.abs()));
            assert!((0.45..0.75).contains(&loudest), "{rate} {loudest}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn surround_sound_loses_no_voice() {
        assert_eq!(both_ears(&[0.5]), [0.5; 2]);
        assert_eq!(both_ears(&[0.5, -0.5]), [0.5, -0.5]);
        // Songs are sung from the middle.
        for count in [3, 5, 6, 8] {
            let mut frame = vec![0.0; count];
            frame[2] = 1.0;
            let [left, right] = both_ears(&frame);
            assert!(left == right && left > 0.4, "{count}");
        }
        for (frame, ear) in [(&[0.0, 0.0, 0.0, 1.0][..], 1), (&[0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0)] {
            let heard = both_ears(frame);
            assert!(heard[ear] > 0.4 && heard[1 - ear] == 0.0);
        }
    }

    #[test]
    fn what_is_no_music_is_broken_and_does_no_harm() {
        let root = folder("broken");
        for kind in KINDS {
            for (name, content) in [("empty", vec![]), ("noise", vec![0x5a; 40_000])] {
                let path = root.join(format!("{name}.{kind}"));
                fs::write(&path, content).unwrap();
                assert!(decoded(&path).is_err(), "{path:?}");
            }
        }
        assert!(decoded(&root.join("gone.mp3")).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_classic_station_decodes() {
        for number in 1..=STATIONS {
            let frames = decoded(&classic_path(number)).unwrap();
            assert!(frames.len() > 60 * RATE as usize, "station {number}");
        }
    }

    #[test]
    fn a_song_that_has_been_played_is_over() {
        let root = folder("over");
        let path = root.join("short.wav");
        write_wav(&path, 48_000, 2);
        for midway in [true, false] {
            let (handle, mut mixer) = mixer();
            let on = OnAir::new(Station::Own(path.clone()), midway);
            handle.radio(Some(&on.song), 1.0);
            let (mut loudest, mut heard) = (0.0f32, false);
            // Four seconds of a song of one, with time for its thread.
            for _ in 0..400 {
                heard |= loudest > 0.3;
                loudest = mixer.by_ref().take(RATE as usize / 50).fold(0.0, |most, value| most.max(value.abs()));
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(heard && on.song.is_over() && loudest < 0.001, "{heard} {loudest}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn songs_are_entered_after_the_intro_and_before_the_end() {
        for part in [0.0, 0.5, 0.999] {
            for length in [67.0, 90.0, 200.0, 7_200.0] {
                let start = entrance(Some(length), part);
                assert!((INTRO..=length - REST).contains(&start), "{length} {start}");
            }
            for short in [0.0, 1.0, 30.0, 65.0] {
                assert_eq!(entrance(Some(short), part), 0.0);
            }
            assert!(entrance(None, part) >= INTRO);
        }
    }

    #[test]
    fn getting_in_skips_the_beginning_of_every_classic_station() {
        for number in 1..=STATIONS {
            let path = classic_path(number);
            let whole = decoded(&path).unwrap();
            let seconds = |frames: usize| frames as f64 / RATE as f64;
            for part in [0.0, 0.6, 1.0] {
                let (sender, parts) = sync_channel(10_000);
                assert!(decode(&path, Some(part), &sender).is_ok());
                drop(sender);
                let rest: Vec<_> = parts.iter().flatten().collect();
                let start = entrance(Some(seconds(whole.len())), part);
                let skipped = seconds(whole.len()) - seconds(rest.len());
                assert!((skipped - start).abs() < 0.5, "station {number}: {skipped} {start}");
                // It is that place of the song, and it fades in.
                let (a, b) = (&whole[whole.len() - RATE as usize..], &rest[rest.len() - RATE as usize..]);
                // Between two samples it may be off by a part of one.
                let product = |a: &dyn Fn(usize) -> f32, b: &dyn Fn(usize) -> f32| {
                    (0..RATE as usize).map(|at| a(at) * b(at)).sum::<f32>()
                };
                let (a, b) = (|at: usize| a[at][0], |at: usize| b[at][0]);
                let alike = product(&a, &b) / (product(&a, &a) * product(&b, &b)).sqrt();
                assert!(alike > 0.95 && rest[0] == [0.0; 2], "station {number}: {alike}");
            }
        }
    }

    #[test]
    fn names_are_written_so_that_the_font_can_show_them() {
        assert_eq!(readable("STARSET - Monster", 52), "STARSET - Monster");
        let name = "kasidid2 - \u{3010}\u{6771}\u{65b9}\u{3011}Bad Apple!! \u{ff30}\u{ff36}\u{3010}\u{5f71}\u{7d75}\u{3011}";
        assert_eq!(readable(name, 52), "kasidid2 - Bad Apple!! PV");
        assert_eq!(readable("Beyonc\u{e9} \u{2013} Halo", 52), "Beyonc\u{e9} - Halo");
        assert_eq!(readable("\u{6771}\u{65b9}", 52), "");
        let long = readable(&"word ".repeat(40), 52);
        assert!(long.chars().count() <= 52 && long.ends_with("..."));
        assert_eq!(folder_name("/home/me/Music", 30), "/home/me/Music");
        let short = folder_name("/home/someone/Music/Collection/Rock", 20);
        assert!(short.chars().count() == 20 && short.ends_with("Collection/Rock"));
    }
}
