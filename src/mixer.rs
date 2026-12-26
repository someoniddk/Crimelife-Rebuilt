//! Software mixer that renders every game sound into one 48 kHz stereo stream.
//!
//! The stock Bevy/rodio playback path could not reproduce the original audio:
//! * `set_speed` never reaches a playing WAV's resampler, so the engine note
//!   stayed at one pitch forever;
//! * voices are summed without a limiter, so overlapping gunshots clipped;
//! * sounds start, loop and stop on raw sample edges, which clicks.
//!
//! This file knows nothing about the game, so it can be tested without a
//! sound card. `audio.rs` decides what to play.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};

pub const RATE: u32 = 48_000;

/// Copies of one clip that may overlap before the oldest is faded out.
const MAX_SAME_CLIP: usize = 3;
const MAX_ONE_SHOTS: usize = 24;
const CEILING: f32 = 0.95;
const RELEASE_SECONDS: f32 = 0.008;
const END_FADE_SECONDS: f32 = 0.003;
const LOOP_FADE_SECONDS: f32 = 0.02;
/// What is left of the world while it is muffled: deep notes, a little quieter.
const MUFFLED_HZ: f32 = 320.0;
const MUFFLED_GAIN: f32 = 0.7;

/// Decoded audio, always held as stereo frames.
pub struct Clip {
    frames: Vec<[i16; 2]>,
    rate: u32,
}

impl Clip {
    pub fn new(samples: &[i16], channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        let frames = samples
            .chunks_exact(channels)
            .map(|frame| [frame[0], frame[channels.min(2) - 1]])
            .collect();
        Self { frames, rate }
    }

    /// Blend the tail into the head so the wrap point is continuous.
    pub fn into_loop(mut self) -> Self {
        let fade = ((self.rate as f32 * LOOP_FADE_SECONDS) as usize).min(self.frames.len() / 4);
        let body = self.frames.len() - fade;
        for i in 0..fade {
            let t = i as f32 / fade as f32;
            for channel in 0..2 {
                let head = self.frames[i][channel] as f32;
                let tail = self.frames[body + i][channel] as f32;
                self.frames[i][channel] = (head * t + tail * (1.0 - t)) as i16;
            }
        }
        self.frames.truncate(body);
        self
    }

    pub fn seconds(&self) -> f32 {
        self.frames.len() as f32 / self.rate as f32
    }

    /// Let a loop begin this far into the recording.
    pub fn starting_at(mut self, seconds: f32) -> Self {
        let frames = (self.rate as f32 * seconds) as usize;
        if !self.frames.is_empty() {
            let start = frames % self.frames.len();
            self.frames.rotate_left(start);
        }
        self
    }

    fn frame(&self, index: isize, looping: bool) -> [f32; 2] {
        let len = self.frames.len() as isize;
        let index = if looping {
            index.rem_euclid(len)
        } else {
            index.clamp(0, len - 1)
        };
        let [left, right] = self.frames[index as usize];
        [left as f32 / 32768.0, right as f32 / 32768.0]
    }

    /// Four-point Hermite interpolation.
    fn sample(&self, position: f64, looping: bool) -> [f32; 2] {
        let index = position.floor() as isize;
        let t = (position - position.floor()) as f32;
        let a = self.frame(index - 1, looping);
        let b = self.frame(index, looping);
        let c = self.frame(index + 1, looping);
        let d = self.frame(index + 2, looping);
        hermite([a, b, c, d], t)
    }

    /// Short pieces of the recording, one after the other, without those that
    /// are nearly silent. Each begins and ends softly.
    pub fn pieces(&self, seconds: f32) -> Vec<Self> {
        let length = (self.rate as f32 * seconds) as usize;
        let fade = length as f32 * 0.12;
        let loudness = |frames: &[[i16; 2]]| {
            let sum: f32 = frames.iter().flatten().map(|value| (*value as f32).powi(2)).sum();
            (sum / (frames.len().max(1) * 2) as f32).sqrt()
        };
        let usual = loudness(&self.frames);
        self.frames
            .chunks_exact(length.max(1))
            .filter(|piece| loudness(piece) > usual * 0.5)
            .map(|piece| {
                let soft = |(number, frame): (usize, &[i16; 2])| {
                    let edge = number.min(length - 1 - number) as f32;
                    frame.map(|value| (value as f32 * (edge / fade).min(1.0)) as i16)
                };
                Self { frames: piece.iter().enumerate().map(soft).collect(), rate: self.rate }
            })
            .collect()
    }
}

/// The value between the second and the third of four frames.
fn hermite([a, b, c, d]: [[f32; 2]; 4], t: f32) -> [f32; 2] {
    std::array::from_fn(|i| {
        let c1 = 0.5 * (c[i] - a[i]);
        let c2 = a[i] - 2.5 * b[i] + 2.0 * c[i] - 0.5 * d[i];
        let c3 = 0.5 * (d[i] - a[i]) + 1.5 * (b[i] - c[i]);
        ((c3 * t + c2) * t + c1) * t + b[i]
    })
}

/// Turns a stream of any rate into one of `RATE`, a little at a time.
#[derive(Default)]
pub struct Resampler {
    last: [[f32; 2]; 4],
    /// How far behind the second of them the next value lies.
    at: f64,
}

impl Resampler {
    pub fn push(&mut self, frame: [f32; 2], rate: u32, out: &mut Vec<[f32; 2]>) {
        self.last.rotate_left(1);
        self.last[3] = frame;
        while self.at < 1.0 {
            out.push(hermite(self.last, self.at as f32));
            self.at += rate as f64 / RATE as f64;
        }
        self.at -= 1.0;
    }
}

/// A recording of any length that is decoded while it plays, on a thread of its
/// own: see `radio.rs`.
pub struct Song {
    /// Frames at `RATE`. Only the mixer takes them.
    parts: Mutex<Receiver<Vec<[f32; 2]>>>,
    over: AtomicBool,
    /// Frames the mixer has taken so far: the clock of a film.
    played: AtomicU64,
}

impl Song {
    pub fn new(parts: Receiver<Vec<[f32; 2]>>) -> Self {
        Self { parts: Mutex::new(parts), over: AtomicBool::new(false), played: AtomicU64::new(0) }
    }

    /// How many frames, at `RATE`, have been played.
    pub fn played_frames(&self) -> u64 {
        self.played.load(Ordering::Relaxed)
    }

    /// All of it has been played.
    pub fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
}

/// Groups of sounds with a volume of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Music,
    Effects,
    Voices,
    Ambience,
}

pub const BUSES: usize = 4;

impl Bus {
    pub const ALL: [Self; BUSES] = [Self::Music, Self::Effects, Self::Voices, Self::Ambience];
}

/// Channels that hold at most one looping sound each.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Engine,
    Skid,
    Rain,
    Phone,
    /// The music of the intro.
    Music,
    /// The taxi of the intro.
    Taxi,
    /// The music of the main menu.
    Theme,
    /// The music in a shop.
    Shop,
    /// One of the recordings that play around the player.
    Ambience(usize),
    /// The roar of the flamethrower while it is fired.
    Flamethrower,
    /// The crackle of the nearest person on fire.
    Fire,
}

impl Slot {
    fn bus(self) -> Bus {
        match self {
            Self::Music | Self::Theme | Self::Shop => Bus::Music,
            Self::Engine | Self::Skid | Self::Phone | Self::Taxi | Self::Flamethrower | Self::Fire => {
                Bus::Effects
            }
            Self::Rain | Self::Ambience(_) => Bus::Ambience,
        }
    }
}

/// How a one-shot behaves among the others.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Effect,
    /// Only one person speaks at a time.
    Speech,
    /// The same for passers-by.
    Remark,
    /// Between two stations of the radio. The next one ends it.
    Tuning,
    /// Stays clear while everything else is muffled.
    Clear,
}

enum Command {
    Play {
        clip: Arc<Clip>,
        gain: f32,
        kind: Kind,
        bus: Bus,
    },
    /// How loud each group is, in the order of `Bus`.
    Volumes([f32; BUSES]),
    /// Fade out all sounds of a kind.
    Hush(Kind),
    /// How loud all sounds of a kind are from now on.
    Level(Kind, f32),
    /// 0 for normal hearing, 1 for hardly any.
    Muffle(f32),
    /// How much quieter everything but `Kind::Clear` is, 0 to 1.
    Duck(f32),
    /// The complete wanted state of a slot. It is resent every frame, so a
    /// message lost while the sound card is stalled corrects itself.
    Loop {
        slot: Slot,
        clip: Option<Arc<Clip>>,
        gain: f32,
        pitch: f32,
    },
    /// The same for what is on the radio.
    Radio { song: Option<Arc<Song>>, gain: f32 },
    /// The same for the sound of the film in the cinema.
    Film { song: Option<Arc<Song>>, gain: f32 },
}

/// Game-side handle. Never blocks.
pub struct MixerHandle {
    commands: SyncSender<Command>,
}

impl MixerHandle {
    pub fn play(&self, clip: &Arc<Clip>, gain: f32, kind: Kind, bus: Bus) {
        let _ = self.commands.try_send(Command::Play {
            clip: clip.clone(),
            gain,
            kind,
            bus,
        });
    }

    /// Call every frame.
    pub fn volumes(&self, volumes: [f32; BUSES]) {
        let _ = self.commands.try_send(Command::Volumes(volumes));
    }

    pub fn hush(&self, kind: Kind) {
        let _ = self.commands.try_send(Command::Hush(kind));
    }

    pub fn level(&self, kind: Kind, gain: f32) {
        let _ = self.commands.try_send(Command::Level(kind, gain));
    }

    /// Call every frame. A song that comes back goes on where it stopped.
    pub fn radio(&self, song: Option<&Arc<Song>>, gain: f32) {
        let _ = self.commands.try_send(Command::Radio { song: song.cloned(), gain });
    }

    /// Call every frame. Without a film, or while it pauses, `None`.
    pub fn film(&self, song: Option<&Arc<Song>>, gain: f32) {
        let _ = self.commands.try_send(Command::Film { song: song.cloned(), gain });
    }

    /// Call every frame.
    pub fn muffle(&self, amount: f32) {
        let _ = self.commands.try_send(Command::Muffle(amount));
    }

    /// Call every frame.
    pub fn duck(&self, amount: f32) {
        let _ = self.commands.try_send(Command::Duck(amount));
    }

    pub fn set_loop(&self, slot: Slot, clip: Option<&Arc<Clip>>, gain: f32, pitch: f32) {
        let _ = self.commands.try_send(Command::Loop {
            slot,
            clip: clip.cloned(),
            gain,
            pitch,
        });
    }
}

struct Voice {
    clip: Arc<Clip>,
    kind: Kind,
    bus: Bus,
    looping: bool,
    position: f64,
    gain: f32,
    target_gain: f32,
    pitch: f32,
    target_pitch: f32,
    releasing: bool,
}

impl Voice {
    fn one_shot(clip: Arc<Clip>, gain: f32, kind: Kind, bus: Bus) -> Self {
        Self {
            clip,
            kind,
            bus,
            looping: false,
            position: 0.0,
            gain,
            target_gain: gain,
            pitch: 1.0,
            target_pitch: 1.0,
            releasing: false,
        }
    }

    /// Returns `None` once the voice is finished.
    fn next(&mut self) -> Option<[f32; 2]> {
        let len = self.clip.frames.len() as f64;
        let end_fade = if self.looping {
            self.position %= len;
            1.0
        } else {
            let seconds_left = (len - self.position) / self.clip.rate as f64;
            if seconds_left <= 0.0 {
                return None;
            }
            (seconds_left as f32 / END_FADE_SECONDS).min(1.0)
        };

        if self.releasing {
            self.gain -= self.target_gain.max(0.05) / (RELEASE_SECONDS * RATE as f32);
            if self.gain <= 0.0 {
                return None;
            }
        } else {
            self.gain += (self.target_gain - self.gain) * 0.002;
        }
        self.pitch += (self.target_pitch - self.pitch) * 0.001;

        let gain = self.gain * end_fade;
        let frame = self.clip.sample(self.position, self.looping);
        self.position += self.pitch as f64 * self.clip.rate as f64 / RATE as f64;
        Some(frame.map(|value| value * gain))
    }
}

/// A song that is being played.
struct Broadcast {
    song: Arc<Song>,
    part: std::vec::IntoIter<[f32; 2]>,
    last: [f32; 2],
    gain: f32,
    target_gain: f32,
    releasing: bool,
}

impl Broadcast {
    fn new(song: Arc<Song>, gain: f32) -> Self {
        Self {
            song,
            part: Vec::new().into_iter(),
            last: [0.0; 2],
            gain: 0.0,
            target_gain: gain,
            releasing: false,
        }
    }

    /// The next frame, if it is there in time.
    fn frame(&mut self) -> Option<[f32; 2]> {
        if let Some(frame) = self.part.next() {
            self.song.played.fetch_add(1, Ordering::Relaxed);
            return Some(frame);
        }
        // Nobody else ever holds this lock.
        let part = self.song.parts.try_lock().ok()?.try_recv();
        match part {
            Ok(part) => self.part = part.into_iter(),
            Err(TryRecvError::Disconnected) => self.song.over.store(true, Ordering::Relaxed),
            Err(TryRecvError::Empty) => {}
        }
        let frame = self.part.next();
        if frame.is_some() {
            self.song.played.fetch_add(1, Ordering::Relaxed);
        }
        frame
    }

    /// Returns `None` once it has faded out.
    fn next(&mut self) -> Option<[f32; 2]> {
        if self.releasing {
            self.gain -= self.target_gain.max(0.05) / (RELEASE_SECONDS * RATE as f32);
            if self.gain <= 0.0 {
                return None;
            }
        } else {
            self.gain += (self.target_gain - self.gain) * 0.002;
        }
        // A gap, or the end, sinks to silence instead of breaking off.
        self.last = self.frame().unwrap_or(self.last.map(|value| value * 0.995));
        let gain = self.gain;
        Some(self.last.map(|value| value * gain))
    }
}

/// Audio-thread side: an endless iterator of interleaved stereo samples.
pub struct Mixer {
    commands: Receiver<Command>,
    one_shots: Vec<Voice>,
    loops: HashMap<Slot, Voice>,
    /// Loops that were stopped or replaced and are fading out.
    fading: Vec<Voice>,
    /// What is on the radio comes last; the others are fading out.
    radio: Vec<Broadcast>,
    /// The same for the film in the cinema, which is never muffled.
    film: Vec<Broadcast>,
    envelope: f32,
    muffled: f32,
    muffled_goal: f32,
    ducked: f32,
    ducked_goal: f32,
    volumes: [f32; BUSES],
    volumes_goal: [f32; BUSES],
    /// Two low-pass filters in a row, for each ear.
    deep: [[f32; 2]; 2],
    pending_right: Option<f32>,
    frames_until_poll: u32,
}

pub fn mixer() -> (MixerHandle, Mixer) {
    let (sender, receiver) = sync_channel(1024);
    let mixer = Mixer {
        commands: receiver,
        one_shots: Vec::with_capacity(MAX_ONE_SHOTS * 2),
        loops: HashMap::new(),
        fading: Vec::new(),
        radio: Vec::new(),
        film: Vec::new(),
        envelope: 0.0,
        muffled: 0.0,
        muffled_goal: 0.0,
        ducked: 0.0,
        ducked_goal: 0.0,
        volumes: [1.0; BUSES],
        volumes_goal: [1.0; BUSES],
        deep: [[0.0; 2]; 2],
        pending_right: None,
        frames_until_poll: 0,
    };
    (MixerHandle { commands: sender }, mixer)
}

impl Mixer {
    fn poll_commands(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Play { clip, gain, kind, bus } => {
                    self.start_one_shot(clip, gain, kind, bus);
                }
                Command::Volumes(volumes) => self.volumes_goal = volumes,
                Command::Hush(kind) => self.release(kind),
                Command::Level(kind, gain) => {
                    for voice in self.one_shots.iter_mut().filter(|voice| voice.kind == kind) {
                        voice.target_gain = gain;
                    }
                }
                Command::Radio { song, gain } => tune(&mut self.radio, song, gain),
                Command::Film { song, gain } => tune(&mut self.film, song, gain),
                Command::Muffle(amount) => self.muffled_goal = amount.clamp(0.0, 1.0),
                Command::Duck(amount) => self.ducked_goal = amount.clamp(0.0, 1.0),
                Command::Loop {
                    slot,
                    clip,
                    gain,
                    pitch,
                } => self.set_loop(slot, clip, gain, pitch),
            }
        }
    }

    fn release(&mut self, kind: Kind) {
        for voice in self.one_shots.iter_mut().filter(|voice| voice.kind == kind) {
            voice.releasing = true;
        }
    }

    fn start_one_shot(&mut self, clip: Arc<Clip>, gain: f32, kind: Kind, bus: Bus) {
        if clip.frames.is_empty() {
            return;
        }
        if matches!(kind, Kind::Speech | Kind::Remark | Kind::Tuning) {
            self.release(kind);
        }
        let live = |voice: &&mut Voice| !voice.releasing;
        let same = |voice: &Voice| Arc::ptr_eq(&voice.clip, &clip);
        let same_count = self
            .one_shots
            .iter()
            .filter(|voice| !voice.releasing && same(voice))
            .count();
        // Voices are stored oldest first.
        if same_count >= MAX_SAME_CLIP {
            if let Some(oldest) = self.one_shots.iter_mut().filter(live).find(|v| same(v)) {
                oldest.releasing = true;
            }
        } else if self.one_shots.iter().filter(|v| !v.releasing).count() >= MAX_ONE_SHOTS {
            if let Some(oldest) = self.one_shots.iter_mut().find(live) {
                oldest.releasing = true;
            }
        }
        self.one_shots.push(Voice::one_shot(clip, gain, kind, bus));
    }

    fn set_loop(&mut self, slot: Slot, clip: Option<Arc<Clip>>, gain: f32, pitch: f32) {
        let clip = clip.filter(|clip| !clip.frames.is_empty());
        if let (Some(voice), Some(clip)) = (self.loops.get_mut(&slot), &clip) {
            if Arc::ptr_eq(&voice.clip, clip) {
                voice.target_gain = gain;
                voice.target_pitch = pitch;
                return;
            }
        }
        if let Some(mut old) = self.loops.remove(&slot) {
            old.releasing = true;
            self.fading.push(old);
        }
        if let Some(clip) = clip {
            self.loops.insert(
                slot,
                Voice {
                    clip,
                    kind: Kind::Effect,
                    bus: slot.bus(),
                    looping: true,
                    position: 0.0,
                    gain: 0.0,
                    target_gain: gain,
                    pitch,
                    target_pitch: pitch,
                    releasing: false,
                },
            );
        }
    }

    fn next_frame(&mut self) -> [f32; 2] {
        // Roughly every 1.3 ms; far finer than the game's frame rate.
        if self.frames_until_poll == 0 {
            self.poll_commands();
            self.frames_until_poll = 64;
        }
        self.frames_until_poll -= 1;

        for (volume, goal) in self.volumes.iter_mut().zip(self.volumes_goal) {
            *volume += (goal - *volume) * 0.002;
        }
        let volumes = self.volumes;

        let mut world = [0.0f32; 2];
        let mut clear = [0.0f32; 2];
        let mut mix = |voice: &mut Voice| match voice.next() {
            Some([left, right]) => {
                let sum = if voice.kind == Kind::Clear { &mut clear } else { &mut world };
                let volume = volumes[voice.bus as usize];
                sum[0] += left * volume;
                sum[1] += right * volume;
                true
            }
            None => false,
        };
        self.one_shots.retain_mut(&mut mix);
        self.fading.retain_mut(&mut mix);
        for voice in self.loops.values_mut() {
            mix(voice);
        }
        let volume = volumes[Bus::Music as usize];
        self.radio.retain_mut(|song| match song.next() {
            Some([left, right]) => {
                world[0] += left * volume;
                world[1] += right * volume;
                true
            }
            None => false,
        });
        self.film.retain_mut(|song| match song.next() {
            Some([left, right]) => {
                clear[0] += left * volume;
                clear[1] += right * volume;
                true
            }
            None => false,
        });
        // Within a tenth of a second.
        self.ducked += (self.ducked_goal - self.ducked) * 0.0008;
        let world = self.muffle(world).map(|value| value * (1.0 - self.ducked));
        let sum = [world[0] + clear[0], world[1] + clear[1]];

        // Peak limiter: turns the whole mix down instead of flattening peaks.
        let peak = sum[0].abs().max(sum[1].abs());
        self.envelope = peak.max(self.envelope * 0.9998);
        let gain = if self.envelope > CEILING {
            CEILING / self.envelope
        } else {
            1.0
        };
        sum.map(|value| value * gain)
    }
}

/// Puts `song` on, fading out whatever was on before.
fn tune(on_air: &mut Vec<Broadcast>, song: Option<Arc<Song>>, gain: f32) {
    if let Some(on) = on_air.last_mut().filter(|on| !on.releasing) {
        if song.as_ref().is_some_and(|song| Arc::ptr_eq(song, &on.song)) {
            on.target_gain = gain;
            return;
        }
        on.releasing = true;
    }
    if let Some(song) = song {
        on_air.push(Broadcast::new(song, gain));
    }
}

impl Mixer {
    /// Blend the sounds of the world with what a thick wall would let through.
    fn muffle(&mut self, world: [f32; 2]) -> [f32; 2] {
        self.muffled += (self.muffled_goal - self.muffled) * 0.0002;
        let follow = 1.0 - (-std::f32::consts::TAU * MUFFLED_HZ / RATE as f32).exp();
        std::array::from_fn(|ear| {
            let [first, second] = &mut self.deep[ear];
            *first += (world[ear] - *first) * follow;
            *second += (*first - *second) * follow;
            world[ear] + (*second * MUFFLED_GAIN - world[ear]) * self.muffled
        })
    }
}

impl Iterator for Mixer {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.pending_right.take() {
            return Some(right);
        }
        let [left, right] = self.next_frame();
        self.pending_right = Some(right);
        Some(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(hz: f32, seconds: f32, rate: u32, amplitude: f32) -> Clip {
        let samples: Vec<i16> = (0..(seconds * rate as f32) as usize)
            .map(|i| ((i as f32 * hz * TAU / rate as f32).sin() * amplitude * 32767.0) as i16)
            .collect();
        Clip::new(&samples, 1, rate)
    }

    /// Left channel of the next `seconds` of output.
    fn render(mixer: &mut Mixer, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|_| {
                let left = mixer.next().unwrap();
                mixer.next().unwrap();
                left
            })
            .collect()
    }

    fn frequency(samples: &[f32]) -> f32 {
        let crossings = samples
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        crossings as f32 * RATE as f32 / samples.len() as f32
    }

    fn largest_step(samples: &[f32]) -> f32 {
        samples
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn pitch_changes_reach_a_playing_loop() {
        let (handle, mut mixer) = mixer();
        let engine = Arc::new(sine(200.0, 1.0, 44_100, 0.5).into_loop());
        handle.set_loop(Slot::Engine, Some(&engine), 0.5, 0.6);
        render(&mut mixer, 0.5);
        assert!((frequency(&render(&mut mixer, 0.5)) - 120.0).abs() < 4.0);
        handle.set_loop(Slot::Engine, Some(&engine), 0.5, 1.2);
        render(&mut mixer, 0.5);
        assert!((frequency(&render(&mut mixer, 0.5)) - 240.0).abs() < 4.0);
    }

    #[test]
    fn rapid_fire_never_clips_and_voices_stay_bounded() {
        let (handle, mut mixer) = mixer();
        let shot = Arc::new(sine(90.0, 1.18, 44_100, 1.0));
        for _ in 0..40 {
            handle.play(&shot, 0.72, Kind::Effect, Bus::Effects);
            let out = render(&mut mixer, 0.12);
            assert!(out.iter().all(|value| value.abs() <= CEILING + 1e-4));
            assert!(mixer.one_shots.len() <= MAX_SAME_CLIP + 1);
        }
    }

    #[test]
    fn film_frames_are_counted_and_heard() {
        let (sender, receiver) = std::sync::mpsc::sync_channel(4);
        let frames: Vec<[f32; 2]> = (0..4800).map(|i| [(i as f32 * 0.05).sin() * 0.5; 2]).collect();
        sender.send(frames).unwrap();
        drop(sender);
        let song = Arc::new(Song::new(receiver));
        let (handle, mut mixer) = mixer();
        handle.film(Some(&song), 1.0);
        let out = render(&mut mixer, 0.2);
        assert_eq!(song.played_frames(), 4800);
        assert!(out.iter().any(|value| value.abs() > 0.1));
        // The radio is not the film.
        assert!(mixer.radio.is_empty());
    }

    #[test]
    fn loop_seam_does_not_click() {
        // 100.5 cycles: the raw wrap would jump, here by a phase reversal.
        let raw = sine(100.5, 1.0, 48_000, 0.8);
        let (handle, mut mixer) = mixer();
        let clip = Arc::new(raw.into_loop());
        handle.set_loop(Slot::Skid, Some(&clip), 1.0, 1.0);
        let out = render(&mut mixer, 3.5);
        let smooth = 0.8 * 100.5 * TAU / RATE as f32;
        assert!(largest_step(&out) < smooth * 2.5, "{}", largest_step(&out));
    }

    #[test]
    fn a_loop_can_begin_in_the_middle() {
        let clip = |start| Clip::new(&[1, 2, 3, 4], 1, 1).starting_at(start).frames;
        assert_eq!(clip(1.0), [[2, 2], [3, 3], [4, 4], [1, 1]]);
        assert_eq!(clip(5.0), clip(1.0));
        assert!(Clip::new(&[], 1, 44_100).starting_at(60.0).frames.is_empty());
    }

    #[test]
    fn stopping_mid_wave_fades_out() {
        let (handle, mut mixer) = mixer();
        let engine = Arc::new(sine(100.0, 1.0, 48_000, 1.0).into_loop());
        handle.set_loop(Slot::Engine, Some(&engine), 0.9, 1.0);
        render(&mut mixer, 0.5025);
        handle.set_loop(Slot::Engine, None, 0.0, 1.0);
        let out = render(&mut mixer, 0.1);
        assert!(largest_step(&out) < 0.03, "{}", largest_step(&out));
        assert!(out[out.len() / 2..].iter().all(|value| *value == 0.0));
        assert!(mixer.fading.is_empty() && mixer.loops.is_empty());
    }

    #[test]
    fn one_shot_that_ends_abruptly_is_faded() {
        let (handle, mut mixer) = mixer();
        let clip = Arc::new(Clip::new(&[20_000; 4_800], 1, 48_000));
        handle.play(&clip, 0.5, Kind::Effect, Bus::Effects);
        let out = render(&mut mixer, 0.2);
        assert!(largest_step(&out[10..]) < 0.01);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(mixer.one_shots.is_empty());
    }

    #[test]
    fn switching_clip_in_a_slot_replaces_it() {
        let (handle, mut mixer) = mixer();
        let a = Arc::new(sine(100.0, 1.0, 48_000, 0.5).into_loop());
        let b = Arc::new(sine(300.0, 1.0, 48_000, 0.5).into_loop());
        handle.set_loop(Slot::Shop, Some(&a), 0.5, 1.0);
        render(&mut mixer, 0.2);
        handle.set_loop(Slot::Shop, Some(&b), 0.5, 1.0);
        render(&mut mixer, 0.2);
        assert!((frequency(&render(&mut mixer, 0.5)) - 300.0).abs() < 4.0);
        assert_eq!(mixer.loops.len(), 1);
    }

    #[test]
    fn stereo_and_empty_clips_are_handled() {
        let (handle, mut mixer) = mixer();
        handle.play(&Arc::new(Clip::new(&[], 1, 44_100)), 1.0, Kind::Effect, Bus::Effects);
        handle.set_loop(
            Slot::Shop,
            Some(&Arc::new(Clip::new(&[], 2, 44_100).into_loop())),
            1.0,
            1.0,
        );
        handle.play(
            &Arc::new(Clip::new(&[16_384, -16_384].repeat(1_000), 2, 48_000)),
            1.0,
            Kind::Effect,
            Bus::Effects,
        );
        assert!(mixer.next().unwrap() > 0.4);
        assert!(mixer.next().unwrap() < -0.4);
    }

    #[test]
    fn only_the_world_is_muffled() {
        let level = |kind, muffled| {
            let (handle, mut mixer) = mixer();
            handle.muffle(muffled);
            render(&mut mixer, 1.0);
            handle.play(&Arc::new(sine(3_000.0, 1.0, 48_000, 0.5)), 1.0, kind, Bus::Effects);
            render(&mut mixer, 0.5).iter().fold(0.0f32, |most, value| most.max(value.abs()))
        };
        assert!(level(Kind::Effect, 0.0) > 0.45);
        assert!(level(Kind::Effect, 1.0) < 0.05);
        assert!(level(Kind::Clear, 1.0) > 0.45);
    }

    #[test]
    fn the_world_makes_room_for_a_jingle() {
        let level = |kind, ducked| {
            let (handle, mut mixer) = mixer();
            handle.duck(ducked);
            render(&mut mixer, 0.5);
            handle.play(&Arc::new(sine(440.0, 1.0, 48_000, 0.5)), 1.0, kind, Bus::Effects);
            render(&mut mixer, 0.5).iter().fold(0.0f32, |most, value| most.max(value.abs()))
        };
        assert!(level(Kind::Effect, 0.0) > 0.45);
        assert!((0.17..0.23).contains(&level(Kind::Effect, 0.6)), "quieter, not silent");
        assert!(level(Kind::Clear, 0.6) > 0.45);
    }

    #[test]
    fn people_do_not_speak_over_themselves() {
        let (handle, mut mixer) = mixer();
        let line = |hz| Arc::new(sine(hz, 2.0, 48_000, 0.5));
        handle.play(&line(200.0), 1.0, Kind::Speech, Bus::Effects);
        handle.play(&line(90.0), 1.0, Kind::Effect, Bus::Effects);
        render(&mut mixer, 0.1);
        handle.play(&line(300.0), 1.0, Kind::Speech, Bus::Effects);
        render(&mut mixer, 0.1);
        assert_eq!(mixer.one_shots.len(), 2, "the first line has stopped");
        handle.play(&line(50.0), 1.0, Kind::Clear, Bus::Effects);
        handle.hush(Kind::Clear);
        render(&mut mixer, 0.1);
        assert_eq!(mixer.one_shots.len(), 2, "the clear sound has stopped");
    }

    #[test]
    fn a_remark_grows_faint_as_it_is_left_behind() {
        let (handle, mut mixer) = mixer();
        let tone = Arc::new(sine(200.0, 3.0, 48_000, 0.5));
        handle.play(&tone, 0.8, Kind::Remark, Bus::Voices);
        handle.play(&tone, 0.4, Kind::Effect, Bus::Voices);
        let loudest = |out: Vec<f32>| out.into_iter().fold(0.0, f32::max);
        assert!((loudest(render(&mut mixer, 0.5)) - 0.6).abs() < 0.02);
        handle.level(Kind::Remark, 0.2);
        render(&mut mixer, 0.2);
        assert!((loudest(render(&mut mixer, 0.5)) - 0.3).abs() < 0.02, "only the remark");
    }

    /// A song of one tone, in parts as the decoder sends them.
    fn song(hz: f32, seconds: f32) -> Arc<Song> {
        let (sender, parts) = sync_channel(10_000);
        let mut resampler = Resampler::default();
        for part in 0..(seconds * 10.0) as usize {
            let mut out = Vec::new();
            for frame in part * 4_410..(part + 1) * 4_410 {
                let value = (frame as f32 * hz * TAU / 44_100.0).sin() * 0.5;
                resampler.push([value; 2], 44_100, &mut out);
            }
            sender.send(out).unwrap();
        }
        Arc::new(Song::new(parts))
    }

    #[test]
    fn a_song_keeps_its_pitch_and_its_length() {
        let (handle, mut mixer) = mixer();
        let song = song(440.0, 2.0);
        handle.radio(Some(&song), 1.0);
        render(&mut mixer, 0.5);
        let out = render(&mut mixer, 1.0);
        assert!((frequency(&out) - 440.0).abs() < 2.0);
        assert!(largest_step(&out) < 0.5 * 440.0 * TAU / RATE as f32 * 1.1);
        assert!(!song.is_over());
        render(&mut mixer, 0.49);
        assert!(!song.is_over());
        let end = render(&mut mixer, 0.2);
        assert!(song.is_over() && largest_step(&end) < 0.04);
        assert!(end.last().unwrap().abs() < 0.001);
    }

    #[test]
    fn changing_the_station_does_not_click_and_leaves_nothing_behind() {
        let (handle, mut mixer) = mixer();
        let [a, b] = [song(100.0, 3.0), song(300.0, 3.0)];
        handle.radio(Some(&a), 0.8);
        render(&mut mixer, 0.5025);
        handle.radio(Some(&b), 0.8);
        assert!(largest_step(&render(&mut mixer, 0.2)) < 0.04);
        assert!((frequency(&render(&mut mixer, 0.5)) - 300.0).abs() < 4.0);
        assert_eq!(mixer.radio.len(), 1);
        handle.radio(None, 0.0);
        render(&mut mixer, 0.1);
        assert!(mixer.radio.is_empty());
        // The decoder notices that nobody listens any more.
        assert_eq!(Arc::strong_count(&b), 1);
    }

    #[test]
    fn a_song_that_comes_late_is_silent_but_not_over() {
        let (handle, mut mixer) = mixer();
        let (sender, parts) = sync_channel(4);
        let song = Arc::new(Song::new(parts));
        handle.radio(Some(&song), 1.0);
        assert!(render(&mut mixer, 0.2).iter().all(|value| *value == 0.0));
        assert!(!song.is_over());
        sender.send(vec![[0.4; 2]; 4_800]).unwrap();
        assert!(render(&mut mixer, 0.05).last().unwrap() > &0.35);
        drop(sender);
        render(&mut mixer, 0.1);
        assert!(song.is_over());
    }

    #[test]
    fn the_sound_of_tuning_is_cut_into_pieces() {
        let mut samples = vec![8_000i16; 48_000];
        samples.extend([0; 48_000]);
        samples.extend([8_000; 60_000]);
        let pieces = Clip::new(&samples, 1, 48_000).pieces(1.0);
        assert_eq!(pieces.len(), 2, "silence is left out, and so is the rest");
        for piece in pieces {
            assert_eq!(piece.frames.len(), 48_000);
            assert_eq!((piece.frames[0], piece.frames[47_999]), ([0; 2], [0; 2]));
            assert_eq!(piece.frames[24_000], [8_000; 2]);
        }
    }

    #[test]
    fn a_stalled_sound_card_never_blocks_the_game() {
        let (handle, mut mixer) = mixer();
        let engine = Arc::new(sine(100.0, 1.0, 48_000, 0.5).into_loop());
        for _ in 0..5_000 {
            handle.set_loop(Slot::Engine, Some(&engine), 0.5, 1.0);
        }
        render(&mut mixer, 0.1);
        handle.set_loop(Slot::Engine, None, 0.0, 1.0);
        let out = render(&mut mixer, 0.1);
        assert_eq!(*out.last().unwrap(), 0.0);
    }

    #[test]
    fn every_group_has_its_own_volume() {
        let loud = |volumes: [f32; BUSES]| {
            let (handle, mut mixer) = mixer();
            handle.volumes(volumes);
            let tone = Arc::new(sine(400.0, 1.0, 48_000, 0.5).into_loop());
            handle.set_loop(Slot::Theme, Some(&tone), 1.0, 1.0);
            // Long enough for the volume to settle.
            let heard: Vec<f32> = mixer.by_ref().take(RATE as usize).collect();
            heard[RATE as usize / 2..].iter().fold(0.0f32, |peak, value| peak.max(value.abs()))
        };
        assert!(loud([1.0; BUSES]) > 0.45);
        assert!(loud([0.0, 1.0, 1.0, 1.0]) < 0.001);
        assert!((loud([0.5, 0.0, 0.0, 0.0]) - 0.25).abs() < 0.02);
    }
}
