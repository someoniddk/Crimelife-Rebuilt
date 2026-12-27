//! Decides what the game sounds like; `mixer.rs` produces the samples.
//!
//! Sound choices follow the decompiled original. Engines there are pitched by a
//! doppler trick in `SoundUpdateDistanceOnly`. The radio is in `radio.rs`.

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use rand::Rng;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::chatter::Remark;
use crate::companions::Says;
use crate::controls::{Action, Doing};
use crate::dialog::Dialogs;
use crate::mixer::{mixer, Bus, Clip, Kind, Mixer, MixerHandle, Slot, Song, BUSES, RATE};
use crate::modelfmt::asset;
use crate::radio::TUNING_SECONDS;
use crate::vehicles::DrivingState;

const ENGINE_GAIN: f32 = 0.35;
const SKID_GAIN: f32 = 0.45;
const TUNING_GAIN: f32 = 0.5;
const RAIN_GAIN: f32 = 0.4;
const PHONE_GAIN: f32 = 0.6;
const MUSIC_GAIN: f32 = 0.3;
const THEME_GAIN: f32 = 0.7;
const SPEECH_GAIN: f32 = 0.85;
/// As loud as the original's cries.
const CRY_GAIN: f32 = 0.8;
/// The cries of men and of women in `audio/voices/peds`, `man_cry_1` and on.
const CRIES: [(&str, usize); 2] = [("man_cry", 23), ("woman_cry", 6)];
/// How far a sound of the town carries, in room pixels.
pub const HEARING: f32 = 1000.0;
const FLAMETHROWER_GAIN: f32 = 0.55;
const FIRE_GAIN: f32 = 0.8;
const DIAL: &str = "audio/radio/tuning.ogg";

#[derive(Clone, Copy)]
pub enum Sfx {
    CarDoor,
    Horn,
    SmallHit,
    WallHit,
    BikeCrash,
    MissionComplete,
    WeaponPickup,
    PistolFire,
    Mk23Fire,
    ShotgunFire,
    UziFire,
    Ak47Fire,
    RpgFire,
    PedestrianRunOver,
    PedestrianShot,
    StreetBikeStart,
    StreetBikeIdle,
    CrossBikeStart,
    CrossBikeIdle,
    VespaStart,
    VespaOut,
    Scream1,
    Scream2,
    Scream3,
    Scream4,
    WomanScream1,
    WomanScream2,
    WomanScream3,
    CarHit,
    Explosion,
    BulletInCar,
    Money,
    Achievement,
    Door,
    Thunder,
    Grapple,
    Molotov,
    SniperFire,
    WaterShot,
    MenuMove,
    MenuPick,
    MenuLeave,
    MenuBlip,
    /// The moment of death: a tone that rises and drops.
    Drop,
    Rumble,
    Ringing,
    Heartbeat,
    /// A wreck under the tracks of a tank.
    Crush,
    PoleHit,
    BoothHit,
    /// The bus of Torina City's intro stops, waits and drives off.
    BusStop,
    /// The flamethrower catches as the trigger is pulled, and dies away after.
    FlameIgnite,
    FlameRelease,
    /// A health pack or a star of Torina City is taken (Crimelife 2's sound 10).
    Pickup,
    /// A car goes under in the sea, `hit_water`.
    HitWater,
    /// Sheepway 3D, the arcade machine of the cinema: the sheep is run over
    /// (`hitped9`), its blood lands (`horn2`), an extra life or the next level
    /// (`holy6`), the end of the last level (`dark2`) and a sheep in its pen
    /// (`Holy2`).
    SheepHit,
    SheepBlood,
    SheepLife,
    SheepOver,
    SheepPen,
    /// Bare hands: the air, a punch and a kick that land.
    Swing,
    Punch,
    Kick,
    /// The banner of a completed mission hits the screen, its reward counts up
    /// and is all there.
    Impact,
    Tick,
    Chime,
    /// The camera of the phone.
    Snap,
    /// What one hears until the other side answers, and as the call ends.
    Calling,
    CallEnded,
}

impl Sfx {
    /// One of the original's cries: `hitpedsndgirl` has three, `hitpedsndman` four.
    pub fn scream(woman: bool, rng: &mut impl Rng) -> Self {
        let all = Self::screams(woman);
        all[rng.gen_range(0..all.len())]
    }

    fn screams(woman: bool) -> &'static [Self] {
        if woman {
            &[Self::WomanScream1, Self::WomanScream2, Self::WomanScream3]
        } else {
            &[Self::Scream1, Self::Scream2, Self::Scream3, Self::Scream4]
        }
    }

    fn bus(self) -> Bus {
        match self {
            Self::Scream1
            | Self::Scream2
            | Self::Scream3
            | Self::Scream4
            | Self::WomanScream1
            | Self::WomanScream2
            | Self::WomanScream3 => Bus::Voices,
            _ => Bus::Effects,
        }
    }

    /// In declaration order: source file and playback gain.
    const TABLE: [(&'static str, f32); 69] = [
        ("0004_car_door", 0.6),
        ("0500_snd_horn", 0.7),
        ("0003_sndSmallHit", 0.4),
        ("0261_sound261", 0.6),
        ("0240_bike_crash", 0.5),
        ("0655_mis_complete", 0.9),
        ("0238_weapon_pick", 0.8),
        ("0000_sound0", 0.6),
        ("0239_mk23fire", 0.6),
        ("0241_shotgunsnd", 0.6),
        ("0242_sound242", 0.5),
        ("0639_ak_shot", 0.5),
        ("0653_sndRpg", 0.7),
        ("0251_hitfat", 0.7),
        ("0250_sound250", 0.8),
        ("0504_sndSBbikestart", 0.5),
        ("0503_sndSBbikeidle", 0.4),
        ("0660_sndDirtBikeStart", 0.5),
        ("0659_sndDirtBikeIdle", 0.5),
        ("0257_sndVespastart", 0.5),
        ("0258_sndVespaout", 0.5),
        ("0243_sound243", 0.8),
        ("0244_sound244", 0.8),
        ("0245_sound245", 0.8),
        ("0246_sound246", 0.8),
        ("0247_sound247", 0.8),
        ("0248_sound248", 0.8),
        ("0249_sound249", 0.8),
        ("0262_sound262", 0.6),
        ("0263_explode", 0.9),
        ("0264_shothitcar", 0.5),
        ("0265_sound265", 0.7),
        ("0509_snd_achevement", 0.9),
        ("0642_dooropen", 0.8),
        ("0656_sndThunder", 0.9),
        ("0507_sound507", 0.7),
        ("0508_molotovbreak", 0.8),
        ("0664_sndSnipr", 0.6),
        ("0669_snd_watershot", 0.5),
        ("ui/move", 0.35),
        ("ui/pick", 0.6),
        ("ui/leave", 0.3),
        ("ui/blip", 0.25),
        ("wasted/drop", 0.4),
        ("wasted/rumble", 0.6),
        ("wasted/ringing", 0.35),
        ("wasted/heartbeat", 0.95),
        ("0671_sndCarsmsh", 0.9),
        ("0252_kolonahit", 0.9),
        ("0260_sound260", 0.9),
        ("bus/stop", 0.7),
        ("fire/ignite", 0.6),
        ("fire/release", 0.6),
        ("pickups/take", 0.7),
        ("0638_hit_water", 0.8),
        ("sheepway/hit", 0.8),
        ("sheepway/horn", 0.7),
        ("sheepway/life", 0.8),
        ("sheepway/over", 0.8),
        ("sheepway/pen", 0.8),
        ("fists/swing", 0.35),
        ("fists/punch", 0.7),
        ("fists/kick", 0.8),
        ("reward/impact", 0.32),
        ("reward/tick", 0.12),
        ("reward/chime", 0.3),
        ("0668_snd_snap", 0.8),
        ("phone/calling", 0.6),
        ("phone/ended", 0.6),
    ];
}

/// What the people behind the counters say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    BurgersWelcome,
    BurgersOrder,
    BurgersSold,
    BurgersBroke,
    BurgersGoodbye,
    OnlineWelcome,
    OnlineGoodbye,
    WeaponsWelcome,
    WeaponsSoldPistol,
    WeaponsSoldBig,
    WeaponsGoodbye,
    /// Talking to the dealer at his counter.
    WeaponsTalk,
    WeaponsSoldShotgun,
    WeaponsSoldRocket,
    WeaponsSoldFlamethrower,
    WeaponsSoldArmor,
    WeaponsBroke,
    /// With six stars, `holdup.rs`: the dealer turns on the player, and
    /// curses while he shoots.
    WeaponsBetrayal,
    WeaponsFight,
    /// Take the money! And after they did.
    BurgersRobbed,
    BurgersMercy,
    OnlineRobbed,
    OnlineGivesIn,
    OnlineMercy,
    /// Asked for more.
    OnlineBroke,
    /// The dealer about the friends the player brings along: a cheetah, the
    /// other hero, and how many they are.
    WeaponsCatboy,
    WeaponsEric,
    WeaponsFranky,
    WeaponsThree,
    WeaponsFour,
}

impl Line {
    /// In declaration order: every way to say it, as files in `audio/voices`.
    const FILES: [&'static [&'static str]; 30] = [
        &["burgers_welcome"],
        &["burgers_order_1", "burgers_order_2"],
        &["burgers_sold_1", "burgers_sold_2", "burgers_sold_3", "burgers_sold_4"],
        &["burgers_broke_1", "burgers_broke_2"],
        &["burgers_goodbye"],
        &["online_welcome"],
        &["online_goodbye"],
        &["weapons_welcome"],
        &["weapons_sold_pistol"],
        &["weapons_sold_big"],
        &["weapons_goodbye"],
        &["weapons_talk"],
        &["weapons_sold_shotgun"],
        &["weapons_sold_rocket"],
        &["weapons_sold_flamethrower"],
        &["weapons_sold_armor"],
        &["weapons_broke_1", "weapons_broke_2"],
        &["weapons_betrayal"],
        &["weapons_fight_1", "weapons_fight_2", "weapons_fight_3", "weapons_fight_4"],
        &["burgers_robbed"],
        &["burgers_mercy"],
        &["online_robbed"],
        &["online_gives_in"],
        &["online_mercy"],
        &["online_broke"],
        &["weapons_catboy"],
        &["weapons_eric"],
        &["weapons_franky"],
        &["weapons_three"],
        &["weapons_four"],
    ];
}

/// What happens to a body, in the user's recordings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wet {
    /// Limbs come off.
    Burst,
    /// Bones break.
    Crack,
    /// A bullet goes in.
    Squish,
    /// A man's last breaths.
    Choke,
}

impl Wet {
    /// In declaration order: files in `audio/gore`, and gain.
    const FILES: [(&'static [&'static str], f32); 4] = [
        (&["burst"], 0.8),
        (&["crack_1", "crack_2", "crack_3"], 0.7),
        (&["squish_1", "squish_2", "squish_3", "squish_4", "squish_5", "squish_6"], 0.6),
        (&["choke_1", "choke_2", "choke_3"], 0.7),
    ];
}

#[derive(Clone, Copy)]
enum Engine {
    Car,
    Heavy,
    StreetBike,
    CrossBike,
    Vespa,
    Tank,
    Helicopter,
}

impl Engine {
    /// In declaration order.
    const FILES: [&'static str; 7] = [
        "0253_sndEngine",
        "0657_sndEngine2",
        "0506_sndSBbike",
        "0658_sndDirtBike",
        "0256_sndVespa",
        "0670_sndTank",
        "0666_helicopter_loop",
    ];

    fn for_vehicle(name: &str) -> Self {
        match name {
            "Van" | "Ambulance" | "Fire truck" | "FBI truck" | "Box truck" | "School bus" => {
                Self::Heavy
            }
            "Street bike" | "Chopper" => Self::StreetBike,
            "Cross bike" => Self::CrossBike,
            "Vespa" => Self::Vespa,
            "Tank" => Self::Tank,
            "Helicopter" => Self::Helicopter,
            _ => Self::Car,
        }
    }

    /// One-shot played when the throttle is pressed, up to a speed limit.
    fn pull_away(self) -> Option<Sfx> {
        match self {
            Self::StreetBike => Some(Sfx::StreetBikeStart),
            Self::CrossBike => Some(Sfx::CrossBikeStart),
            Self::Vespa => Some(Sfx::VespaStart),
            _ => None,
        }
    }

    /// One-shot played when the throttle is released at `speed`.
    fn roll_off(self, speed: f32) -> Option<Sfx> {
        match self {
            Self::StreetBike if speed > 9.0 => Some(Sfx::StreetBikeIdle),
            Self::CrossBike if speed > 3.0 && speed < 15.0 => Some(Sfx::CrossBikeIdle),
            Self::Vespa if speed > 3.0 && speed < 15.0 => Some(Sfx::VespaOut),
            _ => None,
        }
    }

    fn is_two_wheeler(self) -> bool {
        matches!(self, Self::StreetBike | Self::CrossBike | Self::Vespa)
    }
}

/// `SoundUpdateDistanceOnly` gives the engine a velocity of `220 - speed*10`
/// away from the listener, and DirectSound's doppler turns that into pitch.
fn engine_pitch(original_speed: f32) -> f32 {
    const SPEED_OF_SOUND: f32 = 343.0;
    SPEED_OF_SOUND / (SPEED_OF_SOUND + 220.0 - original_speed * 10.0)
}

#[derive(Resource)]
pub struct GameAudio {
    mixer: MixerHandle,
    effects: Vec<Arc<Clip>>,
    engines: Vec<Arc<Clip>>,
    skid: Arc<Clip>,
    rain: Arc<Clip>,
    phone: Arc<Clip>,
    /// Of the bus in Torina City's intro.
    bus_engine: Arc<Clip>,
    flamethrower: Arc<Clip>,
    burning: Arc<Clip>,
    /// Every way to say each line, and how often it was said already, so that
    /// they take turns.
    lines: Vec<(Vec<Arc<Clip>>, AtomicUsize)>,
    /// What passers-by say, in the order of `Remark`.
    remarks: Vec<Arc<Clip>>,
    friends: Vec<Arc<Clip>>,
    /// In the order of `Wet`.
    wet: Vec<Vec<Arc<Clip>>>,
    /// The cries of men and of women, besides the original's.
    cries: [Vec<Arc<Clip>>; 2],
    /// The way along the dial of the radio, and how far it was turned already.
    dial: (Vec<Arc<Clip>>, AtomicUsize),
}

impl GameAudio {
    /// With the mixer that it speaks to.
    pub(crate) fn load() -> (Self, Mixer) {
        let (handle, mixer) = mixer();
        let audio = Self {
            mixer: handle,
            effects: Sfx::TABLE
                .iter()
                .map(|(name, _)| Arc::new(load_clip(name)))
                .collect(),
            engines: Engine::FILES
                .iter()
                .map(|name| Arc::new(load_clip(name).into_loop()))
                .collect(),
            skid: Arc::new(load_clip("0002_sndSkid").into_loop()),
            rain: Arc::new(load_clip("0637_snd_Rain").into_loop()),
            phone: Arc::new(load_clip("0654_phone_ringtone").into_loop()),
            bus_engine: Arc::new(load_clip("bus/engine").into_loop()),
            flamethrower: Arc::new(load_clip("fire/flamethrower").into_loop()),
            burning: Arc::new(load_clip("fire/burning").into_loop()),
            lines: Line::FILES
                .iter()
                .map(|ways| {
                    let clips = ways.iter().map(|name| Arc::new(load_voice(name))).collect();
                    (clips, AtomicUsize::new(rand::thread_rng().gen_range(0..ways.len())))
                })
                .collect(),
            remarks: Remark::FILES
                .iter()
                .map(|name| Arc::new(load_voice(&format!("peds/{name}"))))
                .collect(),
            friends: Says::FILES
                .iter()
                .map(|name| Arc::new(load_voice(&format!("friends/{name}"))))
                .collect(),
            wet: Wet::FILES
                .iter()
                .map(|(ways, _)| {
                    ways.iter().map(|name| Arc::new(load_wet(name))).collect()
                })
                .collect(),
            cries: CRIES.map(|cries| {
                cry_names(cries).map(|name| Arc::new(load_voice(&name))).collect()
            }),
            dial: (load_dial(), AtomicUsize::new(0)),
        };
        (audio, mixer)
    }

    /// Every sound there is, without a sample in it.
    #[cfg(test)]
    pub(crate) fn silent() -> Self {
        let clip = || Arc::new(Clip::new(&[], 1, RATE));
        let clips = |count: usize| (0..count).map(|_| clip()).collect::<Vec<_>>();
        Self {
            mixer: mixer().0,
            effects: clips(Sfx::TABLE.len()),
            engines: clips(Engine::FILES.len()),
            skid: clip(),
            rain: clip(),
            phone: clip(),
            bus_engine: clip(),
            flamethrower: clip(),
            burning: clip(),
            lines: Line::FILES.iter().map(|ways| (clips(ways.len()), AtomicUsize::new(0))).collect(),
            remarks: clips(Remark::FILES.len()),
            friends: clips(Says::FILES.len()),
            wet: Wet::FILES.iter().map(|(ways, _)| clips(ways.len())).collect(),
            cries: CRIES.map(|(_, count)| clips(count)),
            dial: (clips(1), AtomicUsize::new(0)),
        }
    }

    /// Somebody behind a counter speaks, after they have stopped saying
    /// anything else.
    pub fn say(&self, line: Line) {
        let (ways, said) = &self.lines[line as usize];
        let turn = said.fetch_add(1, Ordering::Relaxed);
        if let Some(clip) = ways.get(turn % ways.len().max(1)) {
            self.mixer.play(clip, SPEECH_GAIN, Kind::Speech, Bus::Voices);
        }
    }

    /// A passer-by speaks, this far away. Returns for how many seconds.
    pub fn remark(&self, remark: Remark, distance: f32) -> f32 {
        let clip = &self.remarks[remark as usize];
        self.mixer.play(clip, remark_gain(distance), Kind::Remark, Bus::Voices);
        clip.seconds()
    }

    /// One of the friends speaks, on the phone or this far away. Returns for how
    /// many seconds.
    pub fn friend(&self, line: Says, distance: f32) -> f32 {
        let clip = &self.friends[line as usize];
        self.mixer.play(clip, remark_gain(distance), Kind::Speech, Bus::Voices);
        clip.seconds()
    }

    /// Call every frame with how far away the passer-by is who speaks.
    pub fn remark_from(&self, distance: f32) {
        self.mixer.level(Kind::Remark, remark_gain(distance));
    }

    pub fn end_remark(&self) {
        self.mixer.hush(Kind::Remark);
    }

    /// Somebody cries out in pain: one of the original's cries or a later one.
    pub fn cry_at(&self, woman: bool, distance: f32) {
        let mut rng = rand::thread_rng();
        let later = &self.cries[usize::from(woman)];
        let number = rng.gen_range(0..later.len() + Sfx::screams(woman).len());
        match later.get(number) {
            Some(clip) => {
                let nearness = (1.0 - distance / HEARING).max(0.0);
                if nearness > 0.0 {
                    let gain = CRY_GAIN * nearness * nearness;
                    self.mixer.play(clip, gain, Kind::Effect, Bus::Voices);
                }
            }
            None => self.play_at(Sfx::scream(woman, &mut rng), distance),
        }
    }

    /// Something happens to a body, this far away.
    pub fn wet(&self, sound: Wet, distance: f32) {
        let ways = &self.wet[sound as usize];
        let clip = &ways[rand::thread_rng().gen_range(0..ways.len())];
        let nearness = (1.0 - distance / HEARING).max(0.0);
        if nearness > 0.0 {
            let gain = Wet::FILES[sound as usize].1 * nearness * nearness;
            let bus = if sound == Wet::Choke { Bus::Voices } else { Bus::Effects };
            self.mixer.play(clip, gain, Kind::Effect, bus);
        }
    }

    /// A sound that is heard inside the player's head.
    pub fn play_clear(&self, sound: Sfx) {
        let index = sound as usize;
        self.mixer.play(&self.effects[index], Sfx::TABLE[index].1, Kind::Clear, sound.bus());
    }

    /// Ends all that `play_clear` has started.
    pub fn hush(&self) {
        self.mixer.hush(Kind::Clear);
    }

    /// The noise between two stations of the radio.
    pub fn tune(&self) {
        let (pieces, turned) = &self.dial;
        let turn = turned.fetch_add(1, Ordering::Relaxed);
        if let Some(piece) = pieces.get(turn % pieces.len().max(1)) {
            self.mixer.play(piece, TUNING_GAIN, Kind::Tuning, Bus::Music);
        }
    }

    pub fn end_tuning(&self) {
        self.mixer.hush(Kind::Tuning);
    }

    /// Call every frame with what is on the radio.
    pub fn radio(&self, song: Option<&Arc<Song>>, gain: f32) {
        self.mixer.radio(song, gain);
    }

    /// The sound of the film in the cinema; call every frame.
    pub fn film(&self, song: Option<&Arc<Song>>, gain: f32) {
        self.mixer.film(song, gain);
    }

    /// Call every frame with how little the player hears of the world, 0 to 1.
    pub fn muffle(&self, amount: f32) {
        self.mixer.muffle(amount);
    }

    /// Call every frame with how much of the world's sound is taken away for
    /// what `play_clear` plays, 0 to 1.
    pub fn duck(&self, amount: f32) {
        self.mixer.duck(amount);
    }

    /// Call every frame with how hard it rains, 0 to 1.
    pub fn rain(&self, strength: f32) {
        let clip = (strength > 0.0).then_some(&self.rain);
        self.mixer.set_loop(Slot::Rain, clip, RAIN_GAIN * strength, 1.0);
    }

    /// Call every frame with how loud each group of sounds is, in the order of
    /// `Bus`.
    pub fn volumes(&self, volumes: [f32; BUSES]) {
        self.mixer.volumes(volumes);
    }

    /// Call every frame while the music of the main menu can be heard, and once
    /// with `None` afterwards.
    pub fn theme(&self, clip: Option<&Arc<Clip>>, loud: f32) {
        self.mixer.set_loop(Slot::Theme, clip, THEME_GAIN * loud, 1.0);
    }

    /// Call every frame with the music that is on in a shop.
    pub fn shop_music(&self, clip: Option<&Arc<Clip>>, gain: f32, pitch: f32) {
        self.mixer.set_loop(Slot::Shop, clip, gain, pitch);
    }

    /// Call every frame for each track that can be heard around the player.
    pub fn surround(&self, track: usize, clip: Option<&Arc<Clip>>, gain: f32) {
        self.mixer.set_loop(Slot::Ambience(track), clip, gain, 1.0);
    }

    /// Call every frame.
    pub fn ring(&self, ringing: bool) {
        let clip = ringing.then_some(&self.phone);
        self.mixer.set_loop(Slot::Phone, clip, PHONE_GAIN, 1.0);
    }

    /// Call every frame while the intro's music can be heard, and once with
    /// `None` afterwards.
    pub fn music(&self, clip: Option<&Arc<Clip>>, loud: f32) {
        self.mixer.set_loop(Slot::Music, clip, MUSIC_GAIN * loud, 1.0);
    }

    /// Call every frame with the speed of the intro's taxi and how far away it
    /// is, and once with `None` afterwards.
    pub fn taxi(&self, heard: Option<(f32, f32)>) {
        let (speed, distance) = heard.unwrap_or((0.0, HEARING));
        let nearness = (1.0 - distance / HEARING).max(0.0);
        self.mixer.set_loop(
            Slot::Taxi,
            heard.map(|_| &self.engines[Engine::Car as usize]),
            ENGINE_GAIN * nearness * nearness,
            engine_pitch(speed),
        );
    }

    /// The same for the bus that brings the player to Torina City.
    pub fn bus(&self, distance: Option<f32>) {
        let nearness = (1.0 - distance.unwrap_or(HEARING) / HEARING).max(0.0);
        let clip = distance.map(|_| &self.bus_engine);
        self.mixer.set_loop(Slot::Taxi, clip, ENGINE_GAIN * nearness, 1.0);
    }

    /// Call every frame: whether the flamethrower is being fired.
    pub fn flamethrower(&self, firing: bool) {
        let clip = firing.then_some(&self.flamethrower);
        self.mixer.set_loop(Slot::Flamethrower, clip, FLAMETHROWER_GAIN, 1.0);
    }

    /// Call every frame: how far away the nearest person on fire is, if
    /// anybody burns, in room pixels.
    pub fn fire(&self, distance: Option<f32>) {
        let nearness = (1.0 - distance.unwrap_or(HEARING) / HEARING).max(0.0);
        let clip = distance.filter(|_| nearness > 0.0).map(|_| &self.burning);
        self.mixer.set_loop(Slot::Fire, clip, FIRE_GAIN * nearness * nearness, 1.0);
    }

    pub fn play(&self, sound: Sfx) {
        let index = sound as usize;
        self.mixer.play(&self.effects[index], Sfx::TABLE[index].1, Kind::Effect, sound.bus());
    }

    /// Quieter the further away it happens, in room pixels.
    pub fn play_at(&self, sound: Sfx, distance: f32) {
        let nearness = 1.0 - distance / HEARING;
        if nearness > 0.0 {
            let index = sound as usize;
            let gain = Sfx::TABLE[index].1 * nearness * nearness;
            self.mixer.play(&self.effects[index], gain, Kind::Effect, sound.bus());
        }
    }
}

/// A long recording. It is decoded when it is needed, and forgotten afterwards.
#[derive(Default)]
pub(crate) enum Track {
    #[default]
    Off,
    Loading(Mutex<Receiver<Clip>>),
    Playing(Arc<Clip>),
}

impl Track {
    /// Decode a file on its own thread so the game never stutters. It begins
    /// to play `start` seconds into the recording.
    pub fn load(path: PathBuf, start: f32) -> Self {
        let (sender, receiver) = channel();
        std::thread::spawn(move || match read_ogg(&path) {
            Ok(clip) => drop(sender.send(clip.into_loop().starting_at(start))),
            Err(error) => warn!("cannot load {}: {error}", path.display()),
        });
        Self::Loading(Mutex::new(receiver))
    }

    pub fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    /// The recording, once it is decoded.
    pub fn clip(&mut self) -> Option<&Arc<Clip>> {
        if let Self::Loading(receiver) = self {
            if let Some(clip) = receiver.get_mut().ok().and_then(|r| r.try_recv().ok()) {
                *self = Self::Playing(Arc::new(clip));
            }
        }
        match self {
            Self::Playing(clip) => Some(clip),
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct VehicleAudioState {
    vehicle: Option<Entity>,
}

/// Hands the mixer to Bevy's audio output, which takes it exactly once.
#[derive(Asset, TypePath)]
pub(crate) struct MixerSource(Mutex<Option<Mixer>>);

impl Decodable for MixerSource {
    type Decoder = Mixer;

    fn decoder(&self) -> Mixer {
        let taken = self.0.lock().ok().and_then(|mut slot| slot.take());
        taken.unwrap_or_else(|| mixer().1)
    }
}

impl Source for Mixer {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        const { ChannelCount::new(2).unwrap() }
    }

    fn sample_rate(&self) -> SampleRate {
        const { SampleRate::new(RATE).unwrap() }
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<MixerSource>()
            .init_resource::<VehicleAudioState>();
    }
}

fn read_wav(path: &Path) -> Result<Clip, hound::Error> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let samples = reader.samples::<i16>().collect::<Result<Vec<_>, _>>()?;
    Ok(Clip::new(
        &samples,
        spec.channels as usize,
        spec.sample_rate,
    ))
}

/// A missing or broken file costs that one sound, not the whole game.
fn load_clip(name: &str) -> Clip {
    let path = asset(&format!("audio/{name}.wav"));
    read_wav(&path).unwrap_or_else(|error| {
        warn!("cannot load sound {}: {error}", path.display());
        Clip::new(&[], 1, RATE)
    })
}

fn voice_path(name: &str) -> PathBuf {
    asset(&format!("audio/voices/{name}.ogg"))
}

fn load_voice(name: &str) -> Clip {
    read_ogg(&voice_path(name)).unwrap_or_else(|error| {
        warn!("cannot load the voice {name}: {error}");
        Clip::new(&[], 1, RATE)
    })
}

/// A sound of a body.
fn load_wet(name: &str) -> Clip {
    read_ogg(&asset(&format!("audio/gore/{name}.ogg"))).unwrap_or_else(|error| {
        warn!("cannot load the sound {name}: {error}");
        Clip::new(&[], 1, RATE)
    })
}

fn remark_gain(distance: f32) -> f32 {
    let nearness = (1.0 - distance / HEARING).max(0.0);
    SPEECH_GAIN * nearness * nearness
}

fn cry_names((name, count): (&'static str, usize)) -> impl Iterator<Item = String> {
    (1..=count).map(move |number| format!("peds/{name}_{number}"))
}

fn load_dial() -> Vec<Arc<Clip>> {
    match read_ogg(&asset(DIAL)) {
        // A little longer than the silence it fills.
        Ok(clip) => clip.pieces(TUNING_SECONDS + 0.15).into_iter().map(Arc::new).collect(),
        Err(error) => {
            warn!("cannot load the sound of tuning: {error}");
            Vec::new()
        }
    }
}

pub(crate) fn read_ogg(path: &Path) -> Result<Clip, Box<dyn std::error::Error>> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(File::open(path)?)?;
    let channels = reader.ident_hdr.audio_channels as usize;
    let rate = reader.ident_hdr.audio_sample_rate;
    let mut samples = Vec::new();
    while let Some(packet) = reader.read_dec_packet_itl()? {
        samples.extend(packet);
    }
    Ok(Clip::new(&samples, channels, rate))
}

pub fn setup_audio(mut commands: Commands, mut sources: ResMut<Assets<MixerSource>>) {
    let (audio, mixer) = GameAudio::load();
    commands.insert_resource(audio);
    commands.spawn(AudioPlayer(
        sources.add(MixerSource(Mutex::new(Some(mixer)))),
    ));
}

pub(crate) fn update_vehicle_audio(
    doing: Res<Doing>,
    dialogs: Res<Dialogs>,
    driving: Res<DrivingState>,
    audio: Res<GameAudio>,
    mut state: ResMut<VehicleAudioState>,
) {
    let engine = driving
        .active
        .and(driving.active_name)
        .map(Engine::for_vehicle);

    if state.vehicle != driving.active {
        state.vehicle = driving.active;
        if engine.is_some_and(|engine| !engine.is_two_wheeler()) {
            audio.play(Sfx::CarDoor);
        }
    }

    // Engines rest behind the menu. The radio plays on.
    let Some(engine) = engine.filter(|_| !dialogs.menu_open()) else {
        audio.mixer.set_loop(Slot::Engine, None, 0.0, 1.0);
        audio.mixer.set_loop(Slot::Skid, None, 0.0, 1.0);
        return;
    };

    audio.mixer.set_loop(
        Slot::Engine,
        Some(&audio.engines[engine as usize]),
        ENGINE_GAIN,
        // The rotor does not change its note.
        if matches!(engine, Engine::Helicopter) { 1.0 } else { engine_pitch(driving.speed) },
    );

    let skidding = driving.skid > 0.05 && !matches!(engine, Engine::Tank);
    audio.mixer.set_loop(
        Slot::Skid,
        skidding.then_some(&audio.skid),
        SKID_GAIN * driving.skid * (driving.speed / 8.0).min(1.0),
        1.0,
    );

    if doing.just_pressed(Action::Accelerate) && driving.speed < 4.0 {
        if let Some(sound) = engine.pull_away() {
            audio.play(sound);
        }
    }
    if doing.just_released(Action::Accelerate) {
        if let Some(sound) = engine.roll_off(driving.speed) {
            audio.play(sound);
        }
    }
    if doing.just_pressed(Action::Horn) {
        audio.play(Sfx::Horn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;

    #[test]
    fn every_sound_file_decodes() {
        let names = Sfx::TABLE
            .iter()
            .map(|(name, _)| *name)
            .chain(Engine::FILES)
            .chain(["0002_sndSkid", "0637_snd_Rain", "0654_phone_ringtone", "bus/engine"])
            .chain(["fire/flamethrower", "fire/burning"]);
        for name in names {
            let path = asset_root().join("audio").join(format!("{name}.wav"));
            assert!(read_wav(&path).is_ok(), "{name}");
        }
        assert_eq!(Sfx::CallEnded as usize + 1, Sfx::TABLE.len());
        assert_eq!(Engine::Helicopter as usize + 1, Engine::FILES.len());
    }

    #[test]
    fn everything_the_staff_says_decodes() {
        for name in Line::FILES.into_iter().flatten() {
            assert!(read_ogg(&voice_path(name)).is_ok(), "{name}");
        }
        let remarks = Remark::FILES.map(|name| format!("peds/{name}"));
        let friends = Says::FILES.map(|name| format!("friends/{name}"));
        for name in CRIES.into_iter().flat_map(cry_names).chain(remarks).chain(friends) {
            let clip = read_ogg(&voice_path(&name));
            assert!(clip.is_ok_and(|clip| (0.3..8.5).contains(&clip.seconds())), "{name}");
        }
        assert_eq!(Remark::GangCrimeLife as usize + 1, Remark::FILES.len());
        assert_eq!(Line::WeaponsFour as usize + 1, Line::FILES.len());
    }

    #[test]
    fn the_dial_of_the_radio_is_long_enough_to_turn() {
        assert!(load_dial().len() > 10);
    }

    #[test]
    fn the_music_of_the_intro_decodes() {
        assert!(read_ogg(&asset_root().join(crate::intro::MUSIC)).is_ok());
        assert!(read_ogg(&asset_root().join(crate::arrival::MUSIC)).is_ok());
    }

    #[test]
    fn the_theme_of_the_menu_decodes() {
        assert!(read_ogg(&asset_root().join(crate::menu::THEME)).is_ok());
    }

    #[test]
    fn engine_pitch_matches_the_original_doppler() {
        assert!((engine_pitch(0.0) - 343.0 / 563.0).abs() < 1e-6);
        assert!((engine_pitch(22.0) - 1.0).abs() < 1e-6);
        assert!(engine_pitch(14.9) > engine_pitch(5.0));
    }
}
