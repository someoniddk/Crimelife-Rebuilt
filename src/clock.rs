//! The time of day and the weather.
//!
//! Minutes, hours and the one-in-six chance of rain at every full hour are the
//! original's. Its light changes with a jump on the hour; here it glides.

use bevy::prelude::*;
use rand::Rng;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::audio::{GameAudio, Sfx};
use crate::interiors::Place;
use crate::island;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::player::{FollowCamera, PlayerState};
use crate::settings::Settings;
use crate::textures::Tiles;
use crate::vehicles::{Driver, Headlights, Vehicle};
use crate::world::{SkyDome, SkyLayer};

const SECONDS_PER_STEP: f32 = 0.7;
const SECONDS_PER_MINUTE: f32 = 40.0;
const RAIN_CHANCE: u32 = 6;
const RAIN_WALLS: usize = 7;
const SNOWFLAKES: usize = 260;

#[derive(Resource)]
pub struct Clock {
    pub hours: u32,
    pub minutes: u32,
    seconds: f32,
    raining: bool,
    /// How overcast the sky is, 0 to 1.
    clouds: f32,
    /// Brightness of the last lightning.
    flash: f32,
    /// Steps until the next thunder.
    thunder: u32,
    snowing: bool,
    /// The trainer has stopped the time.
    pub stopped: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            hours: 8,
            minutes: 30,
            seconds: 0.0,
            raining: false,
            clouds: 0.0,
            flash: 0.0,
            thunder: 0,
            snowing: is_snow_season(days_since_1970()),
            stopped: false,
        }
    }
}

impl Clock {
    pub fn set(&mut self, hours: u32, minutes: u32) {
        (self.hours, self.minutes) = (hours % 24, minutes % 60);
        self.seconds = 0.0;
    }

    /// Time that passes while the player sleeps, is in hospital or waits.
    pub fn skip_hours(&mut self, hours: u32) {
        self.hours = (self.hours + hours) % 24;
        self.raining = false;
    }

    pub fn snowing(&self) -> bool {
        self.snowing
    }

    pub fn raining(&self) -> bool {
        self.raining
    }

    pub fn rain(&mut self, raining: bool) {
        self.raining = raining;
        self.thunder = rand::thread_rng().gen_range(40..190);
    }

    /// `global.night`
    pub fn is_night(&self) -> bool {
        self.hours > 20 || self.hours < 7
    }

    fn step(&mut self) {
        if self.stopped {
            return;
        }
        self.seconds += SECONDS_PER_STEP;
        if self.seconds <= SECONDS_PER_MINUTE {
            return;
        }
        self.seconds = 0.0;
        self.minutes += 1;
        if self.minutes < 60 {
            return;
        }
        self.minutes = 0;
        self.hours = (self.hours + 1) % 24;
        let raining = rand::thread_rng().gen_range(0..RAIN_CHANCE) == 3;
        if raining != self.raining {
            self.rain(raining);
        }
    }

    /// A value given for every hour, at this moment.
    fn through_the_day<T>(&self, at: fn(u32) -> T, mix: fn(T, T, f32) -> T) -> T {
        let part = (self.minutes as f32 + self.seconds / SECONDS_PER_MINUTE) / 60.0;
        mix(at(self.hours), at((self.hours + 1) % 24), part)
    }

    /// How much of the night lies over the picture.
    pub fn darkness(&self) -> f32 {
        self.through_the_day(darkness_at, |a, b, part| a + (b - a) * part)
    }

    /// Colour of the sky.
    fn sky(&self) -> Vec3 {
        self.through_the_day(sky_at, |a, b, part| a.lerp(b, part))
    }
}

/// The alpha of the dark rectangle that `ortho_drawer` puts over the screen.
fn darkness_at(hour: u32) -> f32 {
    let hour = hour as f32;
    let alpha = match hour as u32 {
        21.. => hour / 45.0,
        0..=2 => 0.55 + hour / 12.0,
        3..=6 => 0.7 - hour / 6.0,
        _ => 0.0,
    };
    alpha.max(0.0)
}

/// `obj_SkySea` draws the sky in these colours.
fn sky_at(hour: u32) -> Vec3 {
    let colour = match hour {
        21.. => Vec3::splat(128.0),
        0..=4 => Vec3::splat(64.0),
        5 => Vec3::new(255.0, 219.0, 159.0),
        6 => Vec3::new(255.0, 227.0, 170.0),
        _ => Vec3::splat(255.0),
    };
    colour / 255.0
}

fn days_since_1970() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() / 86_400)
}

/// The original snows from the 25th to the 29th of December, by the calendar
/// of the computer it runs on. `CL3_SNOW` makes it snow on any day, and
/// `CL3_SNOW=0` on none.
fn is_snow_season(days: u64) -> bool {
    if let Some(wanted) = std::env::var_os("CL3_SNOW") {
        return wanted != "0";
    }
    // Civil date from a day number, after Howard Hinnant; years start in March.
    let day_of_era = (days + 719_468) % 146_097;
    let year = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    month == 9 && (25..30).contains(&day)
}

/// A rectangle over the whole picture, under the HUD.
#[derive(Component)]
pub(crate) enum Veil {
    Night,
    Lightning,
}

/// One of the tall pictures of falling rain around the camera.
#[derive(Component)]
pub(crate) struct RainWall {
    place: Vec2,
    picture: usize,
    left: f32,
}

#[derive(Component)]
pub(crate) struct Snowflake {
    at: Vec3,
    drift: Vec2,
}

#[derive(Component)]
pub(crate) struct Moon;

#[derive(Resource)]
pub(crate) struct RainPictures([Handle<StandardMaterial>; 3]);

pub fn setup_clock(
    mut commands: Commands,
    mut library: Library,
    mut tiles: ResMut<Tiles>,
    clock: Res<Clock>,
) {
    for veil in [Veil::Night, Veil::Lightning] {
        let order = if matches!(veil, Veil::Night) { -3 } else { -2 };
        commands.spawn((
            veil,
            ZIndex(order),
            BackgroundColor(Color::NONE),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ));
    }

    tiles.0.extend([0, 1, 2].map(|frame| format!("s_tex_rain_{frame}")));
    let pictures = [0, 1, 2].map(|frame| library.weather(&format!("s_tex_rain_{frame}"), 1.0));
    let wall = library.repeated_picture([800.0, 800.0], [10.0, 35.0]);
    for picture in 0..RAIN_WALLS {
        commands.spawn((
            RainWall {
                place: Vec2::ZERO,
                picture,
                left: 0.0,
            },
            Mesh3d(wall.clone()),
            MeshMaterial3d(pictures[0].clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(RainPictures(pictures));

    if clock.snowing {
        let flake = library.repeated_picture([4.0, 4.0], [1.0, 1.0]);
        let material = library.shining("b_texture_snowflake", [150; 3]);
        let mut rng = rand::thread_rng();
        for _ in 0..SNOWFLAKES {
            commands.spawn((
                Snowflake {
                    // Far away, so that they all find a place at first.
                    at: Vec3::new(-9000.0, 0.0, rng.gen_range(0.0..130.0)),
                    drift: Vec2::new(rng.gen_range(-0.3..0.3), rng.gen_range(-0.3..0.3)),
                },
                Mesh3d(flake.clone()),
                MeshMaterial3d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }

    commands.spawn((
        Moon,
        Mesh3d(library.repeated_picture([520.0, 520.0], [1.0, 1.0])),
        MeshMaterial3d(library.weather("b_tex_moon", 1.0)),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// One step of time.
pub fn tick(
    mut clock: ResMut<Clock>,
    audio: Res<GameAudio>,
    place: Res<Place>,
    player: Res<PlayerState>,
    mut rain: Query<&mut RainWall>,
    mut snow: Query<&mut Snowflake>,
) {
    clock.step();
    let clock = &mut *clock;
    let mut rng = rand::thread_rng();
    clock.clouds = if clock.raining {
        (clock.clouds + 0.01).min(1.0)
    } else {
        (clock.clouds - 0.05).max(0.0)
    };
    clock.flash = (clock.flash - 0.1).max(0.0);
    if clock.raining {
        clock.thunder = clock.thunder.saturating_sub(1);
        if clock.thunder == 0 {
            clock.thunder = rng.gen_range(80..460);
            if !place.indoors() {
                clock.flash = 1.0;
                audio.play(Sfx::Thunder);
            }
        }
    }

    let around = |rng: &mut rand::rngs::ThreadRng, reach: f32| {
        player.position() + Vec2::new(rng.gen_range(-reach..reach), rng.gen_range(-reach..reach))
    };
    for mut wall in &mut rain {
        wall.left -= 1.0;
        if wall.left < 0.0 {
            wall.left = rng.gen_range(2.0..5.0);
            wall.place = around(&mut rng, 400.0);
            wall.picture = rng.gen_range(0..3);
        }
    }
    for mut flake in &mut snow {
        let drift = flake.drift;
        flake.at += drift.extend(-0.5);
        let far = flake.at.truncate().distance(player.position()) > 900.0;
        if flake.at.z < 0.0 || far {
            let height = if far { flake.at.z } else { rng.gen_range(120.0..130.0) };
            flake.at = around(&mut rng, 600.0).extend(height);
        }
    }
}

/// Everything time and weather do to the picture.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn show_sky(
    (clock, settings): (Res<Clock>, Res<Settings>),
    place: Res<Place>,
    audio: Res<GameAudio>,
    pictures: Res<RainPictures>,
    mut camera: Query<(&Transform, &mut DistanceFog), With<FollowCamera>>,
    domes: Query<(&SkyDome, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut veils: Query<(&Veil, &mut BackgroundColor)>,
    mut rain: Query<
        (&RainWall, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>),
        (Without<FollowCamera>, Without<SkyDome>),
    >,
    mut snow: Query<
        (&Snowflake, &mut Transform, &mut Visibility),
        (Without<FollowCamera>, Without<RainWall>),
    >,
    mut moon: Query<
        (&mut Transform, &mut Visibility),
        (With<Moon>, Without<FollowCamera>, Without<RainWall>, Without<Snowflake>),
    >,
) {
    let Ok((eye, mut fog)) = camera.single_mut() else {
        return;
    };
    let outdoors = !place.indoors();
    let show = |visible| {
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (veil, mut background) in &mut veils {
        let colour = match veil {
            _ if !outdoors => Color::NONE,
            Veil::Night => Color::srgba(0.0, 0.0, 64.0 / 255.0, clock.darkness()),
            Veil::Lightning => Color::srgba(0.95, 0.95, 1.0, clock.flash * 0.8),
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }

    let sky = clock.sky();
    let haze = Vec3::new(160.0, 160.0, 165.0) / 255.0 * sky;
    let haze = Color::srgb(haze.x, haze.y, haze.z);
    if fog.color != haze {
        fog.color = haze;
    }
    for (dome, material) in &domes {
        let alpha = match dome.0 {
            SkyLayer::Clear => 1.0,
            // `obj_SkySea` draws the snowy sky alone, also when it rains.
            SkyLayer::Rain if clock.snowing => 0.0,
            SkyLayer::Rain => clock.clouds,
        };
        let colour = Color::srgba(sky.x, sky.y, sky.z, alpha);
        if materials.get(&material.0).is_some_and(|material| material.base_color != colour) {
            if let Some(mut material) = materials.get_mut(&material.0) {
                material.base_color = colour;
            }
        }
    }

    let towards_eye = |at: Vec3| {
        let away = eye.translation - at;
        Quat::from_rotation_y(away.x.atan2(away.z))
    };
    let raining = outdoors && clock.raining;
    let walls = settings.weather(RAIN_WALLS);
    for (number, (wall, mut transform, mut visibility, mut material)) in rain.iter_mut().enumerate() {
        let raining = raining && number < walls;
        visibility.set_if_neq(show(raining));
        if raining {
            let at = gm_to_bevy([wall.place.x, wall.place.y, 400.0]);
            *transform = Transform::from_translation(at).with_rotation(towards_eye(at));
            if material.0 != pictures.0[wall.picture] {
                material.0 = pictures.0[wall.picture].clone();
            }
        }
    }
    let strength = if clock.raining { 0.3 + 0.7 * clock.clouds } else { 0.0 };
    audio.rain(if outdoors { strength } else { strength * 0.25 });

    let flakes = settings.weather(SNOWFLAKES);
    for (number, (flake, mut transform, mut visibility)) in snow.iter_mut().enumerate() {
        // Nobody goes on holiday to where it snows.
        visibility.set_if_neq(show(outdoors && number < flakes && !island::is_warm(flake.at.truncate())));
        let at = gm_to_bevy(flake.at.to_array());
        *transform = Transform::from_translation(at).with_rotation(towards_eye(at));
    }
    if let Ok((mut transform, mut visibility)) = moon.single_mut() {
        visibility.set_if_neq(show(outdoors && clock.is_night() && clock.clouds < 0.5));
        let at = eye.translation + Vec3::new(3300.0, 2300.0, -3300.0);
        *transform = Transform::from_translation(at).looking_at(eye.translation, Vec3::Y);
        transform.rotate_local_y(std::f32::consts::PI);
    }
}

/// Everybody at the wheel turns on the lights at night.
pub fn switch_headlights(
    clock: Res<Clock>,
    vehicles: Query<&Vehicle>,
    mut lights: Query<(&Headlights, &mut Visibility)>,
) {
    for (light, mut visibility) in &mut lights {
        let driven = vehicles
            .get(light.0)
            .is_ok_and(|vehicle| vehicle.driver != Driver::Nobody);
        visibility.set_if_neq(if driven && clock.is_night() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_clock_stands_still() {
        let mut clock = Clock { stopped: true, ..default() };
        for _ in 0..10_000 {
            clock.step();
        }
        assert_eq!((clock.hours, clock.minutes), (8, 30));
        clock.stopped = false;
        for _ in 0..58 {
            clock.step();
        }
        assert_eq!((clock.hours, clock.minutes), (8, 31));
    }

    #[test]
    fn a_minute_takes_as_long_as_in_the_original() {
        let mut clock = Clock::default();
        let steps = (0..)
            .take_while(|_| {
                clock.step();
                clock.minutes == 30
            })
            .count();
        assert!((56..60).contains(&steps), "{steps}");
        for _ in 0..24 * 60 * 60 {
            clock.step();
            assert!(clock.hours < 24 && clock.minutes < 60);
        }
    }

    #[test]
    fn light_follows_the_hours_without_jumps() {
        let mut clock = Clock::default();
        assert_eq!((clock.darkness(), clock.is_night()), (0.0, false));
        clock.set(0, 0);
        assert!((clock.darkness() - 0.55).abs() < 0.01 && clock.is_night());
        clock.set(12, 0);
        let mut before = clock.darkness();
        for minute in 0..24 * 60 {
            clock.set(12 + minute / 60, minute % 60);
            let now = clock.darkness();
            assert!((0.0..0.75).contains(&now) && (now - before).abs() < 0.02, "{minute}");
            before = now;
        }
    }

    #[test]
    fn snow_falls_after_christmas() {
        // 2024-12-24 is day 20081.
        let season: Vec<bool> = (20_081..20_088).map(is_snow_season).collect();
        assert_eq!(season, [false, true, true, true, true, true, false]);
        assert!(!is_snow_season(20_000));
    }
}
