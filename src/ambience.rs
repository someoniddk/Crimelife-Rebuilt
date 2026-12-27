//! The sounds of the town itself: birds, the sea, night, the hospital,
//! machines, and the rooms one can enter.
//!
//! The original is silent here. The recordings in `assets/audio/ambience` are
//! free to use, see the `LICENSE.txt` there.

use bevy::prelude::*;

use crate::audio::{GameAudio, Track};
use crate::cinema::Cinema;
use crate::cities::City;
use crate::clock::Clock;
use crate::holdup::Holdup;
use crate::interiors::{Place, Room};
use crate::island;
use crate::modelfmt::asset;
use crate::player::PlayerState;
use crate::roads::distance_to_street;
use crate::thrown::Blaze;
use crate::vehicles::DrivingState;
use crate::world::CollisionWorld;

const TRACKS: usize = 11;
/// In the order of `loudness`.
const FILES: [&str; TRACKS] = [
    "places/night",
    "ambience/winter-night",
    "ambience/creepy",
    "ambience/hospital",
    "ambience/campfire",
    "places/beach",
    "places/day",
    "places/industry",
    "places/restaurant",
    "places/room",
    "places/rock",
];
/// The music in a shop; the rest are noises.
const SHOP_MUSIC: usize = 10;
const VOLUME: f32 = 1.0;
/// The ones in `ambience` take most of a minute to reach their full loudness.
const FADED_IN: f32 = 60.0;
/// Through closed car windows.
const IN_VEHICLE: f32 = 0.45;
/// Change of loudness per second.
const FADE: f32 = 0.4;

const HOSPITAL: Vec2 = Vec2::new(8300.0, 4700.0);
/// The railway yard and its sheds in the north-west.
const YARD: Vec2 = Vec2::new(1600.0, 1500.0);

/// Where the beach meets the sea, all around the island.
const SHORE: [Vec2; 14] = [
    Vec2::new(0.0, -350.0),
    Vec2::new(10500.0, -350.0),
    Vec2::new(10870.0, -50.0),
    Vec2::new(10870.0, 4700.0),
    Vec2::new(11150.0, 5350.0),
    Vec2::new(12050.0, 5900.0),
    Vec2::new(12050.0, 8600.0),
    Vec2::new(11650.0, 9690.0),
    Vec2::new(1690.0, 9690.0),
    Vec2::new(855.0, 9100.0),
    Vec2::new(845.0, 3300.0),
    Vec2::new(430.0, 2650.0),
    Vec2::new(-290.0, 2500.0),
    Vec2::new(-290.0, 300.0),
];

fn distance_to_shore(at: Vec2) -> f32 {
    (0..SHORE.len())
        .map(|index| {
            let (from, to) = (SHORE[index], SHORE[(index + 1) % SHORE.len()]);
            let side = to - from;
            let along = ((at - from).dot(side) / side.length_squared()).clamp(0.0, 1.0);
            at.distance(from + side * along)
        })
        .fold(f32::INFINITY, f32::min)
}

/// What there is to hear around the player.
struct Surroundings {
    at: Vec2,
    room: Option<Room>,
    night: bool,
    snow: bool,
    rain: bool,
    /// Distance to the sea.
    shore: f32,
    /// Distance to the nearest flames.
    fire: f32,
}

/// 1 within `near`, 0 beyond `far`.
fn nearness(distance: f32, near: f32, far: f32) -> f32 {
    ((far - distance) / (far - near)).clamp(0.0, 1.0)
}

fn loudness(around: &Surroundings) -> [f32; TRACKS] {
    let when = |on: bool, loud: f32| if on { loud } else { 0.0 };
    if let Some(room) = around.room {
        let mut inside = [0.0; TRACKS];
        match room {
            Room::Online => inside[7] = 0.5,
            Room::Burgers => inside[8] = 0.6,
            Room::House => inside[9] = 0.35,
            // The radio behind the counter is on, but not loud.
            Room::GunShop => (inside[9], inside[10]) = (0.35, 0.7),
        }
        return inside;
    }
    let from_street = distance_to_street(around.at);
    let woods = 1.0 - nearness(from_street, 350.0, 700.0);
    let lawns = 1.0 - nearness(from_street, 80.0, 400.0);
    let shore = nearness(around.shore, 350.0, 1500.0);
    let hospital = nearness(around.at.distance(HOSPITAL), 450.0, 1100.0);
    let yard = nearness(around.at.distance(YARD), 500.0, 1300.0);
    // A lonely place in the dark drowns out the crickets a little.
    let creepy = when(around.night, woods);
    [
        when(around.night && !around.snow && !around.rain, 0.7 - 0.3 * creepy),
        when(around.snow, if around.night { 0.8 } else { 0.4 }),
        creepy * 0.7,
        hospital * 0.6,
        nearness(around.fire, 60.0, 500.0) * 0.9,
        shore * 0.6,
        // Birds sing by day and in good weather, and more of them in the green.
        when(!around.night && !around.rain && !around.snow, 0.35 + 0.3 * lawns),
        yard * 0.5,
        0.0,
        0.0,
        0.0,
    ]
}

#[derive(Default)]
pub(crate) struct Playing {
    track: Track,
    gain: f32,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn surround_player(
    time: Res<Time>,
    clock: Res<Clock>,
    place: Res<Place>,
    (player, collision): (Res<PlayerState>, Res<CollisionWorld>),
    driving: Res<DrivingState>,
    audio: Res<GameAudio>,
    (cinema, holdup): (Res<Cinema>, Res<Holdup>),
    fires: Query<&Blaze>,
    mut playing: Local<[Playing; TRACKS]>,
) {
    let at = player.position();
    let around = Surroundings {
        at,
        room: place.room(),
        night: clock.is_night(),
        snow: clock.snowing() && !island::is_warm(at),
        rain: clock.raining(),
        shore: match &collision.torina {
            Some(torina) if City::at(at) == City::Torina => torina.distance_to_sea(at),
            _ => distance_to_shore(at).min(island::distance_to_shore(at)),
        },
        fire: fires
            .iter()
            .map(|fire| fire.at.distance(at))
            .fold(f32::INFINITY, f32::min),
    };
    let cabin = if driving.active.is_some() { IN_VEHICLE } else { 1.0 };
    // Nothing but the film is heard in the cinema.
    let cabin = if cinema.playing() { 0.0 } else { cabin };
    let wanted = loudness(&around);
    let step = FADE * time.delta_secs();
    for (number, (now, wanted)) in playing.iter_mut().zip(wanted).enumerate() {
        // It dies with the dealer, and is cut off in the end.
        let (pitch, left) = if number == SHOP_MUSIC { holdup.music() } else { (1.0, 1.0) };
        let goal = wanted * VOLUME * cabin * left;
        if left == 0.0 {
            now.gain = 0.0;
        }
        if goal > 0.0 && now.track.is_off() {
            let file = format!("audio/{}.ogg", FILES[number]);
            let start = if FILES[number].starts_with("ambience") { FADED_IN } else { 0.0 };
            now.track = Track::load(asset(&file), start);
        }
        let Some(clip) = now.track.clip() else {
            continue;
        };
        now.gain += (goal - now.gain).clamp(-step, step);
        let heard = (now.gain > 0.0).then_some(clip);
        if number == SHOP_MUSIC {
            audio.shop_music(heard, now.gain, pitch);
        } else {
            audio.surround(number, heard, now.gain);
        }
        if goal == 0.0 && now.gain <= 0.0 {
            now.track = Track::Off;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;

    const NIGHT: usize = 0;
    const WINTER: usize = 1;
    const CREEPY: usize = 2;
    const SICK: usize = 3;
    const FIRE: usize = 4;
    const BEACH: usize = 5;
    const BIRDS: usize = 6;
    const INDUSTRY: usize = 7;
    const GUESTS: usize = 8;
    const ROOM: usize = 9;
    const ROCK: usize = 10;

    fn street() -> Surroundings {
        Surroundings {
            at: Vec2::new(3881.0, 6352.0),
            room: None,
            night: false,
            snow: false,
            rain: false,
            shore: f32::INFINITY,
            fire: f32::INFINITY,
        }
    }

    #[test]
    fn every_place_has_its_own_sound() {
        let day = loudness(&street());
        assert!(day[BIRDS] > 0.0);
        assert!((0..TRACKS).filter(|track| *track != BIRDS).all(|track| day[track] == 0.0), "{day:?}");

        let night = loudness(&Surroundings { night: true, ..street() });
        assert!(night[NIGHT] > 0.5 && night[CREEPY] == 0.0 && night[BIRDS] == 0.0);
        let woods = Vec2::new(2300.0, 5200.0);
        assert!(loudness(&Surroundings { night: true, at: woods, ..street() })[CREEPY] > 0.5);
        assert_eq!(loudness(&Surroundings { at: woods, ..street() })[CREEPY], 0.0);

        let winter = loudness(&Surroundings { night: true, snow: true, ..street() });
        assert!(winter[WINTER] > 0.5 && winter[NIGHT] == 0.0);
        assert!(loudness(&Surroundings { fire: 50.0, ..street() })[FIRE] > 0.8);
        let door = Vec2::new(8144.0, 4672.0);
        assert!(loudness(&Surroundings { at: door, ..street() })[SICK] > 0.5);

        let park = loudness(&Surroundings { at: woods, ..street() });
        assert!(park[BIRDS] > day[BIRDS]);
        assert_eq!(loudness(&Surroundings { rain: true, ..street() })[BIRDS], 0.0);
        let sand = Vec2::new(6000.0, 9500.0);
        let shore = distance_to_shore(sand);
        assert!(loudness(&Surroundings { at: sand, shore, ..street() })[BEACH] > 0.5);
        assert!(loudness(&Surroundings { at: YARD, ..street() })[INDUSTRY] > 0.4);

        for (room, heard) in [
            (Room::Burgers, vec![GUESTS]),
            (Room::Online, vec![INDUSTRY]),
            (Room::House, vec![ROOM]),
            (Room::GunShop, vec![ROOM, ROCK]),
        ] {
            let inside = loudness(&Surroundings { room: Some(room), night: true, ..street() });
            let playing: Vec<usize> = (0..TRACKS).filter(|track| inside[*track] > 0.0).collect();
            assert_eq!(playing, heard, "{room:?}");
        }
    }

    #[test]
    fn every_recording_is_there() {
        for file in FILES {
            let path = asset_root().join(format!("audio/{file}.ogg"));
            assert!(crate::audio::read_ogg(&path).is_ok(), "{file}");
        }
    }
}
