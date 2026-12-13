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
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;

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
        std::array::from_fn(|i| {
            let c1 = 0.5 * (c[i] - a[i]);
            let c2 = a[i] - 2.5 * b[i] + 2.0 * c[i] - 0.5 * d[i];
            let c3 = 0.5 * (d[i] - a[i]) + 1.5 * (b[i] - c[i]);
            ((c3 * t + c2) * t + c1) * t + b[i]
        })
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
    Radio,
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
}

impl Slot {
    fn bus(self) -> Bus {
        match self {
            Self::Radio | Self::Music | Self::Theme | Self::Shop => Bus::Music,
            Self::Engine | Self::Skid | Self::Phone | Self::Taxi => Bus::Effects,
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
    /// Fade out all clear sounds.
    Hush,
    /// 0 for normal hearing, 1 for hardly any.
    Muffle(f32),
    /// The complete wanted state of a slot. It is resent every frame, so a
    /// message lost while the sound card is stalled corrects itself.
    Loop {
        slot: Slot,
        clip: Option<Arc<Clip>>,
        gain: f32,
        pitch: f32,
    },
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

    pub fn hush(&self) {
        let _ = self.commands.try_send(Command::Hush);
    }

    /// Call every frame.
    pub fn muffle(&self, amount: f32) {
        let _ = self.commands.try_send(Command::Muffle(amount));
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

/// Audio-thread side: an endless iterator of interleaved stereo samples.
pub struct Mixer {
    commands: Receiver<Command>,
    one_shots: Vec<Voice>,
    loops: HashMap<Slot, Voice>,
    /// Loops that were stopped or replaced and are fading out.
    fading: Vec<Voice>,
    envelope: f32,
    muffled: f32,
    muffled_goal: f32,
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
        envelope: 0.0,
        muffled: 0.0,
        muffled_goal: 0.0,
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
                Command::Hush => self.release(Kind::Clear),
                Command::Muffle(amount) => self.muffled_goal = amount.clamp(0.0, 1.0),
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
        if kind == Kind::Speech {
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
        let world = self.muffle(world);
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
        handle.set_loop(Slot::Radio, Some(&a), 0.5, 1.0);
        render(&mut mixer, 0.2);
        handle.set_loop(Slot::Radio, Some(&b), 0.5, 1.0);
        render(&mut mixer, 0.2);
        assert!((frequency(&render(&mut mixer, 0.5)) - 300.0).abs() < 4.0);
        assert_eq!(mixer.loops.len(), 1);
    }

    #[test]
    fn stereo_and_empty_clips_are_handled() {
        let (handle, mut mixer) = mixer();
        handle.play(&Arc::new(Clip::new(&[], 1, 44_100)), 1.0, Kind::Effect, Bus::Effects);
        handle.set_loop(
            Slot::Radio,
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
        handle.hush();
        render(&mut mixer, 0.1);
        assert_eq!(mixer.one_shots.len(), 2, "the clear sound has stopped");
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
