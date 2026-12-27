//! The screen of Torina City's cinema. A marker in front of it offers the
//! player's own videos and a box for a link; while one plays, the hall goes
//! dark, the player sits in the middle of it and the sound comes through the
//! mixer. `film.rs` does the decoding and the fetching.

use std::path::PathBuf;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::audio::{GameAudio, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::buildings::HALLS;
use crate::crime::Crime;
use crate::dialog::{close, Choice, Dialogs, Menu, MenuKind, Row};
use crate::film::{self, Download, Film, Source};
use crate::hud::Notices;
use crate::interiors::{corner, Place, TORINA_ROOMS};
use crate::library::Library;
use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy};
use crate::player::{blocked_at, CameraRig, FollowCamera, Player, PlayerState};
use crate::steps::Stepped;
use crate::world::CollisionWorld;

/// Where `object2394` draws the screen, in the room: from x 258 to 638 at
/// y 102, from 10 to 120 above the floor.
const SCREEN: [f32; 5] = [258.0, 638.0, 102.0, 10.0, 120.0];
/// The marker, in front of the first row.
const MARKER: Vec2 = Vec2::new(448.0, 200.0);
/// The eye of the one who watches: far enough back to see all of the screen,
/// as high as somebody seated.
const EYE: Vec3 = Vec3::new(448.0, 442.0, 56.0);
/// Where the player is kept, out of sight, while watching.
const SEAT: Vec2 = Vec2::new(448.0, 460.0);
/// How far behind the marker one stands if no better place is found.
const STAND_BACK: f32 = 60.0;
/// How close one has to be to be offered the screen.
const NEAR: f32 = 60.0;
/// How dark the hall gets, 0 to 1, and how fast, per second.
const DARKEST: f32 = 0.9;
const DIMMING: f32 = 1.2;
/// The sound of a film is as loud as music.
const LOUDNESS: f32 = 1.0;

fn room() -> usize {
    TORINA_ROOMS + HALLS.iter().position(|name| *name == "cinema").unwrap_or(0)
}

/// A spot of the cinema, in the coordinates of the world.
fn spot(at: Vec2) -> Vec2 {
    corner(room()) + at
}

/// The four corners of the picture, top left first, clockwise as seen from
/// the seats, in the coordinates of the world.
fn screen_corners() -> [Vec3; 4] {
    let [left, right, y, low, high] = SCREEN;
    let room = corner(room());
    // A hair in front of the white wall.
    let y = room.y + y + 0.5;
    let at = |x: f32, z: f32| gm_to_bevy([room.x + x, y, z]);
    [at(left, high), at(right, high), at(right, low), at(left, low)]
}

/// What the screen shows.
#[derive(Default)]
enum Show {
    #[default]
    Off,
    /// A link being downloaded first.
    Fetching(Download),
    Playing {
        film: Film,
        /// Kept only to be dropped with the film, which deletes the file.
        _download: Option<Download>,
        title: String,
    },
}

#[derive(Resource, Default)]
pub struct Cinema {
    show: Show,
    /// Paused by the player; menus and dialogs pause it too.
    held: bool,
    /// The player has been sat down.
    seated: bool,
    /// How dark the hall is, 0 to 1.
    dim: f32,
    /// The fog as it was before the lights went down.
    fog: Option<FogFalloff>,
    screen: Option<(Entity, Handle<Image>)>,
    /// What the list of videos shows, in its order.
    videos: Vec<PathBuf>,
}

impl Cinema {
    pub fn playing(&self) -> bool {
        matches!(self.show, Show::Playing { .. })
    }

    fn stop(&mut self) {
        // Dropping them ends `ffmpeg` and deletes a download.
        self.show = Show::Off;
        self.held = false;
    }
}

/// Where the videos of the menu are looked for: the player's own folder and
/// `videos/` beside the game.
fn folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(PathBuf::from(home).join("Videos"));
    }
    let root = asset_root();
    folders.push(root.parent().unwrap_or(&root).join("videos"));
    folders
}

/// Downloads wait here until they have been seen.
fn cache() -> Option<PathBuf> {
    crate::progress::data_file("videos")
}

fn choices() -> Menu {
    let row = |title: &str, detail: &str| Row { picture: None, title: title.into(), detail: detail.into() };
    Menu {
        kind: MenuKind::Cinema,
        title: "CINEMA".into(),
        rows: vec![
            row("MY VIDEOS", "Videos in your Videos folder"),
            row("PASTE A LINK", "YouTube, or a link to a video file"),
            row("CANCEL", ""),
        ],
        cursor: 0,
    }
}

fn megabytes(path: &std::path::Path) -> String {
    let size = std::fs::metadata(path).map_or(0, |data| data.len());
    format!("{:.1} MB", size as f64 / 1_048_576.0)
}

fn title_of(path: &std::path::Path) -> String {
    path.file_stem().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// The marker, what it offers, and where the player is while watching.
/// Runs with the other rooms of Torina City.
#[allow(clippy::too_many_arguments)]
pub fn visit(
    mut cinema: ResMut<Cinema>,
    place: Res<Place>,
    crime: Res<Crime>,
    world: Res<CollisionWorld>,
    mut beacons: ResMut<Beacons>,
    mut dialogs: ResMut<Dialogs>,
    mut notices: ResMut<Notices>,
    (mut player, mut camera): (ResMut<PlayerState>, ResMut<CameraRig>),
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let here = place.inside() == Some(room());
    if !here || !crime.alive() {
        // Somebody left by other means, or died.
        cinema.stop();
    }
    if cinema.playing() {
        player.hold(spot(SEAT), 90.0);
        if let Ok((mut stepped, mut visibility)) = body.single_mut() {
            stepped.jump(player.root());
            *visibility = Visibility::Hidden;
        }
        cinema.seated = true;
        notices.hint = if cinema.held {
            "PAUSED\n{ok}  Play    {leave}  Stop".into()
        } else {
            "{ok}  Pause    {leave}  Stop".into()
        };
        if let Show::Playing { title, .. } = &cinema.show {
            notices.status = title.clone();
        }
        return;
    }
    if std::mem::take(&mut cinema.seated) && here {
        player.place(stand_up(&world), 90.0);
        (camera.yaw, camera.pitch) = (90.0, -4.0);
        if let Ok((mut stepped, mut visibility)) = body.single_mut() {
            stepped.jump(player.root());
            *visibility = Visibility::Inherited;
        }
    }
    if !here {
        return;
    }
    if let Show::Fetching(download) = &cinema.show {
        notices.status = match download.percent() {
            // `yt-dlp` first finds out where the video is.
            0.0 => "LOOKING UP THE VIDEO...".into(),
            percent => format!("DOWNLOADING THE VIDEO  {percent:.0}%"),
        };
        notices.hint = "The video plays as soon as it is here.".into();
    }
    let marker = spot(MARKER);
    if player.position().distance(marker) < NEAR {
        notices.offer = "CINEMA SCREEN".into();
    }
    if beacons.entered(marker, Glow::Indoors) {
        if crime.rampage() {
            notices.answer("YOU HAVE NO TIME FOR THAT".into());
            return;
        }
        if let Show::Fetching(_) = cinema.show {
            dialogs.say("The video is still being downloaded.");
        } else {
            dialogs.open(choices());
        }
    }
}

/// Nothing plays when the game starts, so no download is needed any more.
pub fn clear_downloads() {
    if let Some(dir) = cache() {
        film::clear_leftovers(&dir);
    }
}

/// Where the player stands after a film: near the marker, but not on it, or it
/// would open again at once.
fn stand_up(world: &CollisionWorld) -> Vec2 {
    let marker = spot(MARKER);
    let free = |at: &Vec2| !blocked_at(world, at.x, at.y, 7.0);
    (3..12)
        .flat_map(|far| {
            // Behind the marker first, then to its sides, then in front.
            [90.0f32, 60.0, 120.0, 30.0, 150.0, 0.0, 180.0, 210.0, 330.0, 240.0, 300.0, 270.0]
                .map(|angle| marker + Vec2::from_angle(angle.to_radians()) * far as f32 * 20.0)
        })
        .find(free)
        .unwrap_or(marker + Vec2::Y * STAND_BACK)
}

/// Starts what was picked in the menus. Runs also while they are open.
pub fn use_menus(mut cinema: ResMut<Cinema>, mut dialogs: ResMut<Dialogs>) {
    while let Some(choice) = dialogs.choice(MenuKind::Cinema) {
        match choice {
            Choice::Picked(0) => {
                cinema.videos = film::videos(&folders());
                if cinema.videos.is_empty() {
                    close(&mut dialogs);
                    dialogs.say("There are no videos in your Videos folder.");
                    continue;
                }
                let rows = cinema
                    .videos
                    .iter()
                    .map(|path| Row { picture: None, title: title_of(path), detail: megabytes(path) })
                    .collect();
                dialogs.open(Menu { kind: MenuKind::Videos, title: "MY VIDEOS".into(), rows, cursor: 0 });
            }
            Choice::Picked(1) => {
                dialogs.entry.clear();
                let row = Row { picture: None, title: "_".into(), detail: "Type or paste a link".into() };
                dialogs.open(Menu { kind: MenuKind::Link, title: "PASTE A LINK".into(), rows: vec![row], cursor: 0 });
            }
            Choice::Picked(_) => close(&mut dialogs),
            _ => {}
        }
    }
    while let Some(choice) = dialogs.choice(MenuKind::Videos) {
        match choice {
            Choice::Picked(number) => {
                if let Some(path) = cinema.videos.get(number).cloned() {
                    close(&mut dialogs);
                    start(&mut cinema, &mut dialogs, Source::File(path));
                }
            }
            Choice::Closed => dialogs.open(choices()),
            Choice::Turned(..) => {}
        }
    }
    while let Some(choice) = dialogs.choice(MenuKind::Link) {
        match choice {
            Choice::Picked(_) => match Source::from_text(&dialogs.entry) {
                Ok(source) => {
                    close(&mut dialogs);
                    start(&mut cinema, &mut dialogs, source);
                }
                // The box stays open, to put it right.
                Err(why) => dialogs.say(why),
            },
            Choice::Closed => {
                dialogs.open(Menu { cursor: 1, ..choices() });
            }
            Choice::Turned(..) => {}
        }
    }
}

fn start(cinema: &mut Cinema, dialogs: &mut Dialogs, source: Source) {
    cinema.stop();
    match source {
        Source::Download(link) => {
            let Some(dir) = cache() else {
                dialogs.say("There is no folder to download the video to.");
                return;
            };
            match Download::start(&link, &dir) {
                Ok(download) => cinema.show = Show::Fetching(download),
                Err(why) => dialogs.say(why),
            }
        }
        Source::File(ref path) => {
            let title = title_of(path);
            play(cinema, dialogs, &source, None, title);
        }
        Source::Stream(ref link) => {
            let title = link.rsplit('/').next().unwrap_or_default().split(['?', '#']).next().unwrap_or_default();
            play(cinema, dialogs, &source, None, title.to_string());
        }
    }
}

fn play(cinema: &mut Cinema, dialogs: &mut Dialogs, source: &Source, download: Option<Download>, title: String) {
    match Film::open(source) {
        Ok(film) => {
            cinema.show = Show::Playing { film, _download: download, title: title.to_uppercase() };
            cinema.held = false;
        }
        Err(why) => dialogs.say(why),
    }
}

/// Downloads, pictures, sound, and the keys of the one who watches.
#[allow(clippy::too_many_arguments)]
pub fn play_films(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    audio: Res<GameAudio>,
    mut cinema: ResMut<Cinema>,
    mut dialogs: ResMut<Dialogs>,
    mut library: Library,
    mut images: ResMut<Assets<Image>>,
) {
    let cinema = &mut *cinema;
    if let Show::Fetching(download) = &mut cinema.show {
        match download.poll() {
            None => {}
            Some(Ok(path)) => {
                let Show::Fetching(download) = std::mem::take(&mut cinema.show) else { unreachable!() };
                let title = download.title().unwrap_or_else(|| "VIDEO FROM THE LINK".into());
                play(cinema, &mut dialogs, &Source::File(path), Some(download), title);
            }
            Some(Err(why)) => {
                cinema.stop();
                dialogs.say(why);
            }
        }
    }

    let busy = dialogs.busy();
    if cinema.playing() && !busy {
        if keys.just_pressed(KeyCode::KeyF) {
            audio.play(Sfx::MenuLeave);
            cinema.stop();
        } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
            audio.play(Sfx::MenuPick);
            cinema.held = !cinema.held;
        }
    }
    let held = cinema.held || busy;
    let mut ended = None;
    let mut frame = None;
    let mut fresh = false;
    if let Show::Playing { film, .. } = &mut cinema.show {
        film.set_paused(held);
        frame = film.next_frame(time.delta_secs_f64());
        if let Some(why) = film.error() {
            ended = Some(Some(why));
        } else if film.finished() {
            ended = Some(None);
        }
        fresh = film.seconds() == 0.0;
    }
    if let Some(why) = ended {
        cinema.stop();
        if let Some(why) = why {
            dialogs.say(why);
        }
    }
    let song = match &cinema.show {
        Show::Playing { film, .. } => film.song(),
        _ => None,
    };
    audio.film(song, LOUDNESS);

    if !cinema.playing() {
        return;
    }
    let (_, image) = cinema.screen.get_or_insert_with(|| spawn_screen(&mut commands, &mut library, &mut images));
    if let Some(mut picture) = images.get_mut(&*image) {
        if let Some(frame) = frame {
            picture.data = Some(frame);
        } else if fresh && picture.data.as_ref().is_some_and(|data| data.iter().step_by(4).any(|value| *value != 0)) {
            // Not the last picture of the film before.
            picture.data = Some(black());
        }
    }
}

fn black() -> Vec<u8> {
    [0, 0, 0, 255].repeat((film::WIDTH * film::HEIGHT) as usize)
}

fn spawn_screen(commands: &mut Commands, library: &mut Library, images: &mut Assets<Image>) -> (Entity, Handle<Image>) {
    let image = Image::new(
        Extent3d { width: film::WIDTH, height: film::HEIGHT, depth_or_array_layers: 1 },
        TextureDimension::D2,
        black(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let image = images.add(image);
    let corners = screen_corners().map(|corner| corner.to_array());
    let mesh = build_mesh(corners.to_vec(), vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], vec![0, 1, 2, 0, 2, 3]);
    let material = StandardMaterial {
        base_color_texture: Some(image.clone()),
        unlit: true,
        // It shines through the dark of the hall.
        fog_enabled: false,
        cull_mode: None,
        ..default()
    };
    let entity = commands
        .spawn((
            Mesh3d(library.meshes.add(mesh)),
            MeshMaterial3d(library.materials.add(material)),
            Transform::IDENTITY,
            Visibility::Hidden,
        ))
        .id();
    (entity, image)
}

/// The lights of the hall, the screen, and the view from the seat. Runs after
/// the sky has set the fog.
pub fn show_cinema(
    time: Res<Time>,
    mut cinema: ResMut<Cinema>,
    mut camera: Query<(&mut Transform, &mut DistanceFog), With<FollowCamera>>,
    mut screens: Query<&mut Visibility>,
) {
    let playing = cinema.playing();
    let goal = if playing { DARKEST } else { 0.0 };
    let step = DIMMING * time.delta_secs();
    cinema.dim = (cinema.dim + (goal - cinema.dim).clamp(-step, step)).clamp(0.0, 1.0);
    if let Some((screen, _)) = cinema.screen {
        if let Ok(mut visibility) = screens.get_mut(screen) {
            visibility.set_if_neq(if playing { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
    let Ok((mut transform, mut fog)) = camera.single_mut() else { return };
    if cinema.dim > 0.0 {
        // Everything but the screen sinks into black.
        if cinema.fog.is_none() {
            cinema.fog = Some(fog.falloff.clone());
        }
        fog.falloff = FogFalloff::Linear { start: 0.0, end: 1.0 };
        fog.color = Color::srgba(0.0, 0.0, 0.0, cinema.dim);
    } else if let Some(falloff) = cinema.fog.take() {
        // `clock::show_sky` gives it its colour back.
        fog.falloff = falloff;
    }
    if playing {
        let [left, right, ..] = screen_corners();
        let middle = (left + right) / 2.0 + (screen_corners()[3] - left) / 2.0;
        let room = corner(room());
        let eye = gm_to_bevy([room.x + EYE.x, room.y + EYE.y, EYE.z]);
        *transform = Transform::from_translation(eye).looking_at(middle, Vec3::Y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::Hall;

    fn hall() -> Hall {
        let text = std::fs::read_to_string(asset_root().join("torina/rooms/cinema.tsv")).unwrap();
        Hall::parse(&text, corner(room())).unwrap()
    }

    #[test]
    fn the_screen_lies_on_the_wall_of_the_hall() {
        let hall = hall();
        let mut world = CollisionWorld::default();
        world.add_room(hall.plan(corner(room())));
        let corners = screen_corners();
        // Upright, facing the seats, as wide as the picture is.
        let width = corners[0].distance(corners[1]);
        let height = corners[0].distance(corners[3]);
        assert!((width / height - film::WIDTH as f32 / film::HEIGHT as f32).abs() < 0.01);
        assert!(corners.iter().all(|corner| (corner.z - corners[0].z).abs() < 1e-3));
        // The wall is right behind it, and the hall in front of it.
        let wall = Vec2::new(corners[0].x + width / 2.0, corners[0].z - 3.0);
        assert!(blocked_at(&world, wall.x, wall.y, 1.0), "the wall behind the screen");
        // The eye is above the seats; one stands at the marker.
        for at in [MARKER, SEAT] {
            let at = spot(at);
            assert!(!blocked_at(&world, at.x, at.y, 7.0), "{at} is free");
        }
        // One stands up near the marker, where one can walk, and out of its reach.
        let up = stand_up(&world);
        assert!(!blocked_at(&world, up.x, up.y, 7.0));
        assert!((40.0..=240.0).contains(&up.distance(spot(MARKER))), "{up}");
        // and one gets there from the door.
        let step = 4.0;
        let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
        let mut open = vec![IVec2::ZERO];
        let mut reached = false;
        while let Some(cell) = open.pop() {
            reached |= (hall.start + cell.as_vec2() * step).distance(up) < step;
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = cell + way;
                let at = hall.start + next.as_vec2() * step;
                if !blocked_at(&world, at.x, at.y, 7.0) && seen.insert(next) {
                    open.push(next);
                }
            }
        }
        assert!(reached, "{up} lies where one can walk");
        // From the eye, the whole picture is in view of a 4:3 window.
        let eye = gm_to_bevy([spot(Vec2::ZERO).x + EYE.x, spot(Vec2::ZERO).y + EYE.y, EYE.z]);
        let half_width = (50.0f32 / 2.0).to_radians().tan() * 4.0 / 3.0;
        let away = (corners[0].z - eye.z).abs();
        assert!(width / 2.0 < away * half_width, "{width} wide at {away}");
    }
}
