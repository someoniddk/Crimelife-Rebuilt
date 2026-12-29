//! Videos for the screen of Torina City's cinema. The `ffmpeg` program decodes
//! them, one process for the picture and one for the sound, and `yt-dlp`
//! fetches what a link points to. This file knows nothing of the game, so it
//! can be tested without a window or a sound card; `cinema.rs` shows it.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::mixer::{Song, RATE};

/// Every frame of a film, black bars and all, in the shape of the screen:
/// 380 by 110 pixels of the room, four times over.
pub const WIDTH: u32 = 1520;
pub const HEIGHT: u32 = 440;
pub const FPS: f64 = 30.0;
/// No more downloads than this are ever kept.
pub const CACHE_LIMIT: usize = 10;
const EXTENSIONS: [&str; 13] =
    ["mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "ogv", "3gp", "ts"];
/// What `yt-dlp` fetches: small enough to play smoothly.
const FORMAT: &str = "b[height<=480][ext=mp4]/b[height<=480]/bv*[height<=480]+ba/b";
/// What `yt-dlp` writes in front of the percentage it has fetched, and in
/// front of the title of the video.
const PROGRESS: &str = "CL3 ";
const TITLE: &str = "CL3-TITLE ";
/// Sound is handed to the mixer in pieces of this many frames.
const PIECE: usize = 1024;

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// The videos in these folders, not in those below them, by name.
pub fn videos(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_video(path))
        .collect();
    let name = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().to_lowercase());
    found.sort_by(|a, b| name(a).cmp(&name(b)).then_with(|| a.cmp(b)));
    found.dedup();
    found
}

/// Makes room in `dir` for one more file: the oldest go until fewer than
/// `limit` are left.
pub fn cache_room(dir: &Path, limit: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| {
            let modified = entry.metadata().and_then(|data| data.modified());
            (modified.unwrap_or(std::time::UNIX_EPOCH), entry.path())
        })
        .collect();
    files.sort();
    let extra = (files.len() + 1).saturating_sub(limit.max(1));
    for (_, path) in files.into_iter().take(extra) {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Deletes what downloads left behind when the game was ended without
/// cleaning up after itself, such as by a crash.
pub fn clear_leftovers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(|entry| entry.ok()) {
        if entry.file_name().to_string_lossy().starts_with("film-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// What a pasted line points to.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A video on this computer.
    File(PathBuf),
    /// A video file on the web, which `ffmpeg` reads as it plays.
    Stream(String),
    /// A page with a video, such as YouTube's, for `yt-dlp` to fetch first.
    Download(String),
}

impl Source {
    pub fn from_text(text: &str) -> Result<Self, String> {
        let text = text.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if text.is_empty() {
            return Err("Paste a link first.".into());
        }
        let lower = text.to_ascii_lowercase();
        if let Some(path) = lower.strip_prefix("file://") {
            let path = &text[text.len() - path.len()..];
            return Self::file(PathBuf::from(path));
        }
        let link = if lower.starts_with("http://") || lower.starts_with("https://") {
            Some(text.to_string())
        } else if ["www.", "youtube.com/", "youtu.be/", "m.youtube.com/", "music.youtube.com/"]
            .iter()
            .any(|start| lower.starts_with(start))
        {
            Some(format!("https://{text}"))
        } else {
            None
        };
        if let Some(link) = link {
            if link.chars().any(char::is_whitespace) {
                return Err("A link cannot have spaces in it.".into());
            }
            let path = link.split(['?', '#']).next().unwrap_or_default();
            return Ok(if is_video(Path::new(path)) { Self::Stream(link) } else { Self::Download(link) });
        }
        let path = match text.strip_prefix("~/") {
            Some(rest) => std::env::var_os("HOME").map_or_else(|| PathBuf::from(text), |home| PathBuf::from(home).join(rest)),
            None => PathBuf::from(text),
        };
        Self::file(path)
    }

    fn file(path: PathBuf) -> Result<Self, String> {
        if path.is_file() {
            Ok(Self::File(path))
        } else {
            Err(format!("There is no video at {}.", path.display()))
        }
    }

    /// What `ffmpeg` is told to open.
    pub fn input(&self) -> String {
        match self {
            // `file:` keeps a name with a colon or a dash in front a file.
            Self::File(path) => format!("file:{}", path.display()),
            Self::Stream(link) | Self::Download(link) => link.clone(),
        }
    }
}

/// A fetch by `yt-dlp` into a folder of its own. Whatever it has written there
/// is deleted when it is dropped: after the film, or when it is called off.
pub struct Download {
    child: Option<Child>,
    dir: PathBuf,
    stem: String,
    percent: Arc<AtomicU32>,
    path: Arc<Mutex<Option<PathBuf>>>,
    title: Arc<Mutex<Option<String>>>,
    error: Arc<Mutex<Option<String>>>,
    readers: Vec<JoinHandle<()>>,
    done: Option<Result<PathBuf, String>>,
}

impl Download {
    pub fn start(link: &str, dir: &Path) -> Result<Self, String> {
        cache_room(dir, CACHE_LIMIT).map_err(|error| format!("Cannot make room for the video: {error}"))?;
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_millis());
        let stem = format!("film-{millis}");
        let mut command = Command::new("yt-dlp");
        command
            .args(["--no-playlist", "--newline", "--progress", "--no-colors"])
            .args(["--progress-template", &format!("download:{PROGRESS}%(progress._percent_str)s")])
            .args(["-f", FORMAT, "--merge-output-format", "mp4"])
            .args(["--print", &format!("before_dl:{TITLE}%(title)s")])
            .args(["--print", "after_move:filepath", "-o"])
            .arg(dir.join(format!("{stem}.%(ext)s")))
            .arg("--")
            .arg(link);
        Self::run(command, dir, &stem)
    }

    /// Runs `command`, which writes `<dir>/<stem>.*`, its progress and, last,
    /// the path of what it wrote.
    fn run(mut command: Command, dir: &Path, stem: &str) -> Result<Self, String> {
        without_window(&mut command).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "yt-dlp is not installed, so links cannot be played.".to_string(),
            _ => format!("yt-dlp cannot be started: {error}"),
        })?;
        let percent = Arc::new(AtomicU32::new(0));
        let path = Arc::new(Mutex::new(None));
        let title = Arc::new(Mutex::new(None));
        let error = Arc::new(Mutex::new(None));
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            let (percent, path, title) = (percent.clone(), path.clone(), title.clone());
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let line = line.trim();
                    if let Some(number) = line.strip_prefix(PROGRESS) {
                        if let Ok(number) = number.trim().trim_end_matches('%').parse::<f32>() {
                            percent.store(number.clamp(0.0, 100.0).to_bits(), Ordering::Relaxed);
                        }
                    } else if let Some(name) = line.strip_prefix(TITLE.trim_end()) {
                        *title.lock().unwrap() = Some(name.trim().to_string());
                    } else if !line.is_empty() {
                        *path.lock().unwrap() = Some(PathBuf::from(line));
                    }
                }
            }));
        }
        if let Some(err) = child.stderr.take() {
            let error = error.clone();
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if let Some(message) = line.strip_prefix("ERROR:") {
                        *error.lock().unwrap() = Some(message.trim().to_string());
                    }
                }
            }));
        }
        Ok(Self {
            child: Some(child),
            dir: dir.to_path_buf(),
            stem: stem.to_string(),
            percent,
            path,
            title,
            error,
            readers,
            done: None,
        })
    }

    /// How much has been fetched, 0 to 100.
    pub fn percent(&self) -> f32 {
        f32::from_bits(self.percent.load(Ordering::Relaxed))
    }

    /// The title of the video, once `yt-dlp` has found it.
    pub fn title(&self) -> Option<String> {
        self.title.lock().unwrap().clone().filter(|title| !title.is_empty())
    }

    /// The file once it is all there, or why there is none.
    pub fn poll(&mut self) -> Option<Result<PathBuf, String>> {
        if self.done.is_none() {
            let child = self.child.as_mut()?;
            let status = match child.try_wait() {
                Ok(Some(status)) => status,
                Ok(None) => return None,
                Err(error) => {
                    self.done = Some(Err(format!("yt-dlp stopped: {error}")));
                    return self.done.clone();
                }
            };
            self.child = None;
            // Both pipes are closed now; the readers end at once.
            for reader in self.readers.drain(..) {
                let _ = reader.join();
            }
            let path = self.path.lock().unwrap().take();
            let mine = path.filter(|path| path.is_file() && self.owns(path));
            self.done = Some(match mine {
                Some(path) if status.success() => Ok(path),
                _ => Err(match self.error.lock().unwrap().take() {
                    Some(message) => format!("The video could not be downloaded: {message}"),
                    None => "The video could not be downloaded.".into(),
                }),
            });
        }
        self.done.clone()
    }

    fn owns(&self, path: &Path) -> bool {
        path.parent() == Some(self.dir.as_path())
            && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(&self.stem))
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            stop(&mut child);
        }
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        for entry in entries.filter_map(|entry| entry.ok()) {
            if self.owns(&entry.path()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Keeps a program started by the game from opening a console window of its
/// own on Windows, where the game itself has none.
pub fn without_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
    command
}

/// Ends a process and whatever it started itself, such as the `ffmpeg` that
/// `yt-dlp` joins picture and sound with.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Where the sound of a film stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// Being decoded or played: the picture follows it.
    Playing,
    /// There is none, or all of it has been heard: the picture goes on alone.
    Gone,
}

/// The time of the picture: that of the sound the mixer has played, or, with
/// no sound to follow, of the clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct FilmClock {
    pub seconds: f64,
}

impl FilmClock {
    pub fn advance(&mut self, delta: f64, sound: Sound, played_frames: u64) {
        let heard = played_frames as f64 / RATE as f64;
        self.seconds = match sound {
            Sound::Playing => heard.max(self.seconds),
            Sound::Gone => self.seconds.max(heard) + delta,
        };
    }
}

const READING: u8 = 0;
const HEARD_NOTHING: u8 = 1;
const ALL_DECODED: u8 = 2;

/// A video being played.
pub struct Film {
    picture: Child,
    sound: Child,
    /// Only ever locked by its owner, so that the film can be a resource.
    frames: Mutex<Receiver<Vec<u8>>>,
    song: Arc<Song>,
    decoding: Arc<AtomicU8>,
    error: Arc<Mutex<Option<String>>>,
    clock: FilmClock,
    /// Frames taken from `frames`.
    taken: u64,
    pictures_over: bool,
    paused: bool,
}

impl Film {
    pub fn open(source: &Source) -> Result<Self, String> {
        let input = source.input();
        let ffmpeg = || {
            let mut command = Command::new("ffmpeg");
            without_window(&mut command)
                .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i", &input])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            command
        };
        let start = |mut command: Command| {
            command.spawn().map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => "ffmpeg is not installed, so videos cannot be played.".to_string(),
                _ => format!("ffmpeg cannot be started: {error}"),
            })
        };
        let filter = format!(
            "fps={FPS},scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease,\
             pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2:black,format=rgba"
        );
        let mut picture = ffmpeg();
        picture.args(["-map", "0:v:0", "-an", "-sn", "-vf", &filter, "-f", "rawvideo", "pipe:1"]);
        let mut picture = start(picture)?;
        let mut sound = ffmpeg();
        sound.args(["-map", "0:a:0", "-vn", "-sn", "-ac", "2", "-ar", &RATE.to_string()]);
        sound.args(["-f", "s16le", "pipe:1"]);
        let mut sound = match start(sound) {
            Ok(sound) => sound,
            Err(error) => {
                stop(&mut picture);
                return Err(error);
            }
        };

        let error = Arc::new(Mutex::new(None));
        if let Some(err) = picture.stderr.take() {
            let error = error.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    let mut error = error.lock().unwrap();
                    if error.is_none() && !line.trim().is_empty() {
                        *error = Some(line.trim().to_string());
                    }
                }
            });
        }
        if let Some(err) = sound.stderr.take() {
            // Read and forgotten: a film without sound is no error.
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut BufReader::new(err), &mut std::io::sink());
            });
        }

        let (frame_sender, frames) = sync_channel::<Vec<u8>>(4);
        if let Some(mut out) = picture.stdout.take() {
            std::thread::spawn(move || loop {
                let mut frame = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
                if out.read_exact(&mut frame).is_err() || frame_sender.send(frame).is_err() {
                    break;
                }
            });
        }
        let (piece_sender, pieces) = sync_channel::<Vec<[f32; 2]>>(32);
        let song = Arc::new(Song::new(pieces));
        let decoding = Arc::new(AtomicU8::new(READING));
        if let Some(mut out) = sound.stdout.take() {
            let decoding = decoding.clone();
            std::thread::spawn(move || {
                let mut heard = false;
                let mut bytes = vec![0u8; PIECE * 4];
                loop {
                    let mut filled = 0;
                    while filled < bytes.len() {
                        match out.read(&mut bytes[filled..]) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => filled += read,
                        }
                    }
                    let piece: Vec<[f32; 2]> = bytes[..filled - filled % 4]
                        .chunks_exact(4)
                        .map(|frame| {
                            let sample = |at: usize| i16::from_le_bytes([frame[at], frame[at + 1]]) as f32 / 32768.0;
                            [sample(0), sample(2)]
                        })
                        .collect();
                    let last = filled < bytes.len();
                    heard |= !piece.is_empty();
                    if !piece.is_empty() && piece_sender.send(piece).is_err() {
                        break;
                    }
                    if last {
                        break;
                    }
                }
                decoding.store(if heard { ALL_DECODED } else { HEARD_NOTHING }, Ordering::Relaxed);
            });
        } else {
            decoding.store(HEARD_NOTHING, Ordering::Relaxed);
        }

        Ok(Self {
            picture,
            sound,
            frames: Mutex::new(frames),
            song,
            decoding,
            error,
            clock: FilmClock::default(),
            taken: 0,
            pictures_over: false,
            paused: false,
        })
    }

    /// What the mixer plays; `None` while the film pauses.
    pub fn song(&self) -> Option<&Arc<Song>> {
        (!self.paused).then_some(&self.song)
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn seconds(&self) -> f64 {
        self.clock.seconds
    }

    fn sound(&self) -> Sound {
        match self.decoding.load(Ordering::Relaxed) {
            HEARD_NOTHING => Sound::Gone,
            ALL_DECODED if self.song.is_over() => Sound::Gone,
            _ => Sound::Playing,
        }
    }

    /// The picture that is due after `delta` more seconds, if it is a new one.
    pub fn next_frame(&mut self, delta: f64) -> Option<Vec<u8>> {
        if !self.paused {
            self.clock.advance(delta, self.sound(), self.song.played_frames());
        }
        let due = (self.clock.seconds * FPS) as u64;
        let mut latest = None;
        while self.taken <= due && !self.pictures_over {
            let next = self.frames.get_mut().map_or(Err(TryRecvError::Disconnected), |frames| frames.try_recv());
            match next {
                Ok(frame) => {
                    latest = Some(frame);
                    self.taken += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.pictures_over = true,
            }
        }
        latest
    }

    /// All of it has been seen and heard.
    pub fn finished(&self) -> bool {
        self.pictures_over && self.sound() == Sound::Gone
    }

    /// Why nothing at all can be played.
    pub fn error(&self) -> Option<String> {
        let nothing = self.pictures_over && self.taken == 0 && self.decoding.load(Ordering::Relaxed) == HEARD_NOTHING;
        nothing.then(|| {
            let why = self.error.lock().unwrap().clone();
            match why {
                Some(why) => format!("This video cannot be played: {why}"),
                None => "This video cannot be played.".into(),
            }
        })
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        stop(&mut self.picture);
        stop(&mut self.sound);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cl3-film-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn videos_are_listed_by_name_and_only_videos() {
        let dir = folder("list");
        for name in ["b.MP4", "a.mkv", "notes.srt", "c.webm"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.join("deeper.mp4")).unwrap();
        let names: Vec<String> = videos(&[dir.clone(), dir.join("missing")])
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.mkv", "b.MP4", "c.webm"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cache_keeps_room_for_one_more() {
        let dir = folder("cache");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
        for number in 0..12u64 {
            let path = dir.join(format!("film-{number:02}.mp4"));
            std::fs::write(&path, b"x").unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(old + std::time::Duration::from_secs(number)).unwrap();
        }
        cache_room(&dir, CACHE_LIMIT).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), CACHE_LIMIT - 1);
        // The three oldest are gone.
        assert_eq!(left[0], "film-03.mp4");
        cache_room(&dir.join("new"), CACHE_LIMIT).unwrap();
        assert!(dir.join("new").is_dir());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn leftovers_are_cleared_and_nothing_else() {
        let dir = folder("leftovers");
        for name in ["film-1.mp4", "film-2.webm.part", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        clear_leftovers(&dir);
        clear_leftovers(&dir.join("missing"));
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["notes.txt"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn links_are_told_apart() {
        let youtube = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        assert_eq!(Source::from_text(&format!("  {youtube}\n")), Ok(Source::Download(youtube.into())));
        assert_eq!(
            Source::from_text("youtu.be/jNQXAC9IVRw"),
            Ok(Source::Download("https://youtu.be/jNQXAC9IVRw".into()))
        );
        assert_eq!(
            Source::from_text("https://example.com/clip.MP4?token=1"),
            Ok(Source::Stream("https://example.com/clip.MP4?token=1".into()))
        );
        assert!(Source::from_text("   ").is_err());
        assert!(Source::from_text("https://example.com/a b").is_err());
        assert!(Source::from_text("/no/such/video.mp4").is_err());
        let dir = folder("source");
        let file = dir.join("my film.mp4");
        std::fs::write(&file, b"x").unwrap();
        let quoted = format!("'{}'", file.display());
        assert_eq!(Source::from_text(&quoted), Ok(Source::File(file.clone())));
        assert_eq!(Source::from_text(&format!("file://{}", file.display())), Ok(Source::File(file.clone())));
        assert_eq!(Source::File(file.clone()).input(), format!("file:{}", file.display()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn clock_follows_the_sound() {
        let mut clock = FilmClock::default();
        // Nothing heard yet: the picture waits.
        clock.advance(0.5, Sound::Playing, 0);
        assert_eq!(clock.seconds, 0.0);
        clock.advance(0.1, Sound::Playing, RATE as u64 * 2);
        assert_eq!(clock.seconds, 2.0);
        // The sound is over before the picture: the clock goes on from there.
        clock.advance(0.5, Sound::Gone, RATE as u64 * 2);
        assert_eq!(clock.seconds, 2.5);
    }

    #[test]
    fn clock_runs_on_without_sound() {
        let mut clock = FilmClock::default();
        for _ in 0..30 {
            clock.advance(1.0 / 30.0, Sound::Gone, 0);
        }
        assert!((clock.seconds - 1.0).abs() < 1e-9);
    }

    #[cfg(unix)]
    fn fake(dir: &Path, script: &str) -> Download {
        let mut command = Command::new("sh");
        command.arg("-c").arg(script).current_dir(dir);
        Download::run(command, dir, "film-1").unwrap()
    }

    #[cfg(unix)]
    fn wait(download: &mut Download) -> Result<PathBuf, String> {
        for _ in 0..500 {
            if let Some(done) = download.poll() {
                return done;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the download never ended");
    }

    // `sh` stands in for yt-dlp.
    #[cfg(unix)]
    #[test]
    fn dropping_a_download_deletes_it() {
        let dir = folder("done");
        std::fs::write(dir.join("film-0.mp4"), b"someone else's").unwrap();
        let script = format!("echo 'CL3  50.0%'; echo 'CL3-TITLE Me at the zoo'; echo data > film-1.mp4; echo '{}'", dir.join("film-1.mp4").display());
        let mut download = fake(&dir, &script);
        let path = wait(&mut download).unwrap();
        assert_eq!(path, dir.join("film-1.mp4"));
        assert_eq!(download.percent(), 50.0);
        assert_eq!(download.title().as_deref(), Some("Me at the zoo"));
        assert!(path.is_file());
        drop(download);
        assert!(!path.exists());
        assert!(dir.join("film-0.mp4").exists(), "only its own file");
        std::fs::remove_dir_all(dir).unwrap();
    }

    // `sh` stands in for yt-dlp.
    #[cfg(unix)]
    #[test]
    fn a_failed_download_says_why() {
        let dir = folder("failed");
        let mut download = fake(&dir, "echo 'ERROR: [youtube] Video unavailable' >&2; exit 1");
        let why = wait(&mut download).unwrap_err();
        assert!(why.contains("Video unavailable"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    // `sh` stands in for yt-dlp.
    #[cfg(unix)]
    #[test]
    fn cancel_removes_partial_files() {
        let dir = folder("cancel");
        let mut download = fake(&dir, "echo data > film-1.mp4.part; sleep 30");
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(download.poll().is_none());
        assert!(dir.join("film-1.mp4.part").exists());
        let started = std::time::Instant::now();
        drop(download);
        assert!(started.elapsed().as_secs() < 5, "it is not waited for");
        assert!(!dir.join("film-1.mp4.part").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Decodes a short film that `ffmpeg` makes itself, when it is installed.
    #[test]
    fn a_film_plays_in_pictures_of_the_screen() {
        let dir = folder("play");
        let file = dir.join("test.mp4");
        let made = Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=d=1:s=320x240:r=30"])
            .args(["-f", "lavfi", "-i", "sine=d=1", "-shortest"])
            .arg(&file)
            .status();
        if !made.is_ok_and(|status| status.success()) {
            eprintln!("no ffmpeg; skipped");
            return;
        }
        let mut film = Film::open(&Source::File(file)).unwrap();
        let song = film.song().unwrap().clone();
        // Play the sound as the mixer would, all of it.
        let (handle, mut mixer) = crate::mixer::mixer();
        handle.film(Some(&song), 1.0);
        let mut frames = 0;
        for _ in 0..400 {
            for _ in 0..RATE / 30 * 2 {
                mixer.next();
            }
            if let Some(frame) = film.next_frame(1.0 / 30.0) {
                assert_eq!(frame.len(), (WIDTH * HEIGHT * 4) as usize);
                frames += 1;
            }
            if film.finished() {
                break;
            }
            // As fast as in the game: a busy computer cannot decode any faster.
            std::thread::sleep(std::time::Duration::from_millis(33));
        }
        assert!(film.finished());
        assert!(film.error().is_none());
        assert!(frames >= 20, "{frames} pictures");
        // All of the sound was heard; a busy computer may show the last
        // pictures later.
        assert!(film.seconds() >= 0.95, "{}", film.seconds());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_not_a_film_says_so() {
        let dir = folder("broken");
        let file = dir.join("broken.mp4");
        std::fs::write(&file, b"this is no video").unwrap();
        let Ok(mut film) = Film::open(&Source::File(file)) else { return };
        for _ in 0..300 {
            film.next_frame(0.01);
            if film.error().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(film.error().is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
