// No black text window behind the game.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod achievements;
mod actors;
mod aim;
#[cfg(target_os = "android")]
mod android;
mod ambience;
mod arrival;
mod audio;
mod backup;
mod balls;
mod beacons;
mod blood;
mod arcade;
mod bowling;
mod brand;
mod buildings;
mod cities;
mod clock;
mod companions;
mod controls;
mod crime;
mod torina;
mod dialog;
mod effects;
mod escape;
mod chatter;
mod cinema;
mod film;
mod fists;
mod flames;
mod grapple;
mod ground;
mod heroes;
mod holdup;
mod hud;
mod interiors;
mod intro;
mod island;
mod jobs;
mod layers;
mod library;
mod mayhem;
mod menu;
mod missions;
mod mixer;
mod modelfmt;
mod npcs;
mod pad;
mod paint;
mod paths;
mod phone;
mod physics;
mod pickups;
mod player;
mod progress;
mod radio;
mod quality;
mod ragdoll;
mod rig;
mod roads;
mod scene;
mod settings;
mod steps;
mod squads;
mod street;
mod tactics;
mod tanks;
mod textures;
mod thrown;
mod townmap;
mod traffic;
mod tyres;
mod vehicles;
#[cfg(feature = "vr")]
mod vr;
mod flight;
mod gore;
mod mods;
mod scripting;
mod trainer;
mod triumph;
mod wardrobe;
mod wasted;
mod water;
mod wrecks;
mod weapons;
mod winter;
mod world;

use bevy::asset::io::{AssetSourceBuilder, AssetSourceId};
use bevy::asset::AssetPlugin;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::WindowResolution;
use std::io::Write;

/// Leaves what went wrong in `crash.txt` beside the saves, because a game that
/// was started with a click has nowhere else to say it.
fn report_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        if let Some(path) = progress::data_file("crash.txt") {
            let _ = path.parent().map(std::fs::create_dir_all);
            let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
            let _ = file.and_then(|mut file| writeln!(file, "{crash}"));
        }
        usual(crash);
    }));
}

/// Whether the game is seen through a headset. Known once the plugins are there.
#[cfg(feature = "vr")]
fn in_headset() -> bool {
    vr::active()
}

#[cfg(not(feature = "vr"))]
fn in_headset() -> bool {
    false
}

/// The whole game; `main.rs` starts it, and on a phone `android.rs`.
pub fn run() {
    report_crashes();
    let models = modelfmt::load_model_cache();
    let settings = settings::load_settings();
    let [width, height] = settings::SIZES[settings.size];

    let mut app = App::new();
    // Mods' files before the game's: registered before the asset server.
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(|| Box::new(mods::ModReader::for_game())),
    );
    let plugins = DefaultPlugins
        .set(ImagePlugin::default_nearest())
        .set(AssetPlugin {
            file_path: modelfmt::asset_root().to_string_lossy().into_owned(),
            ..default()
        });
    // The plugins of a headset bring a window of their own.
    #[cfg(feature = "vr")]
    let plugins = vr::plugins(&mut app, plugins);
    app.add_plugins(plugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: brand::NAME.to_string(),
            name: Some(brand::PROGRAM.to_string()),
            resolution: WindowResolution::new(width, height),
            mode: settings::window_mode(&settings),
            present_mode: settings::present_mode(&settings),
            ..default()
        }),
        ..default()
    }));

    app.insert_resource(mods::tuned_vehicles())
        .insert_resource(ClearColor(Color::srgb(0.68, 0.73, 0.70)))
        .insert_resource(GlobalAmbientLight::NONE)
        .insert_resource(models)
        .add_plugins((audio::GameAudioPlugin, paint::PaintPlugin))
        .insert_resource(Time::<Fixed>::from_hz(physics::STEPS_PER_SECOND as f64))
        .insert_resource(settings)
        .init_resource::<library::LibraryStore>()
        .init_resource::<controls::Doing>()
        .init_resource::<steps::Presses>()
        .init_resource::<fists::Fists>()
        .init_resource::<crime::Crime>()
        .init_resource::<crime::PaintShop>()
        .init_resource::<escape::Escape>()
        .add_message::<effects::Effect>()
        .add_message::<npcs::Harm>()
        .add_message::<gore::Slain>()
        .add_message::<npcs::NewPed>()
        .add_message::<chatter::Provoked>()
        .init_resource::<chatter::Chatter>()
        .init_resource::<npcs::Rampage>()
        .add_message::<weapons::Shot>()
        .add_message::<street::Struck>()
        .add_message::<thrown::Throw>()
        .add_message::<flames::Spray>()
        .init_resource::<flames::Roar>()
        .init_resource::<pickups::StarMakers>()
        .add_message::<vehicles::Spill>()
        .add_message::<vehicles::Theft>()
        .init_resource::<squads::Squads>()
        .add_message::<water::Splash>()
        .init_resource::<water::Waves>()
        .add_message::<progress::SaveGame>()
        .add_message::<achievements::Achievement>()
        .init_resource::<beacons::Beacons>()
        .init_resource::<arcade::Arcade>()
        .init_resource::<backup::Backup>()
        .init_resource::<bowling::Bowling>()
        .init_resource::<cinema::Cinema>()
        .init_resource::<trainer::Trainer>()
        .init_resource::<phone::Phone>()
        .init_resource::<companions::Companions>()
        .init_resource::<clock::Clock>()
        .init_resource::<dialog::Dialogs>()
        .init_resource::<grapple::Grapple>()
        .init_resource::<hud::Notices>()
        .init_resource::<holdup::Holdup>()
        .init_resource::<interiors::Place>()
        .init_resource::<intro::Intro>()
        .init_resource::<jobs::Jobs>()
        .init_resource::<mayhem::Mayhem>()
        .init_resource::<menu::MainMenu>()
        .init_resource::<missions::Story>()
        .init_resource::<pad::Pads>()
        .init_resource::<pad::Pad>()
        .init_resource::<pad::touch::Touch>()
        .init_resource::<progress::Beginning>()
        .init_resource::<progress::Began>()
        .insert_resource(scripting::Scripts::from_mods())
        .init_resource::<scripting::ScriptState>()
        .insert_resource(progress::first_progress())
        .init_resource::<radio::Radio>()
        .init_resource::<textures::Tiles>()
        .init_resource::<townmap::MapView>()
        .init_resource::<wardrobe::Wardrobe>()
        .init_resource::<wasted::Film>()
        .init_resource::<triumph::Triumph>()
        .init_resource::<ragdoll::Arena>()
        .add_systems(
            Startup,
            (
                (
                    world::setup_world,
                    island::setup_island,
                    player::setup_player,
                    vehicles::setup_vehicles,
                    (npcs::setup_people, companions::setup_companions),
                    weapons::setup_weapons,
                    pickups::setup_seaside,
                    (effects::setup_effects, tyres::setup_tyres, gore::setup_gore),
                    flames::setup_flames,
                    balls::setup_balls,
                    street::setup_street,
                    grapple::setup_grapple,
                    (interiors::setup_interiors, mayhem::setup_walls).chain(),
                    missions::setup_missions,
                )
                    .chain(),
                (
                    clock::setup_clock,
                    hud::setup_hud,
                    radio::setup_label,
                    dialog::setup_dialogs,
                    (phone::setup_phone, townmap::setup_map),
                    (wardrobe::setup_wardrobe, wasted::setup_film).chain(),
                    triumph::setup_triumph,
                    intro::setup_intro,
                    (menu::setup_menu, pad::touch::setup_touch),
                    audio::setup_audio,
                    cinema::clear_downloads,
                    pad::find_pads,
                )
                    .chain(),
            )
                .chain(),
        )
        .add_systems(
            PreUpdate,
            (
                pad::touch::feel_fingers,
                pad::read_pad,
                menu::use_menu,
                player::lock_mouse,
                controls::read_controls,
                phone::use_phone,
                townmap::use_map,
                steps::collect_presses,
                dialog::read_keys,
            )
                .chain()
                .after(InputSystems),
        )
        .add_systems(FixedFirst, steps::begin_step)
        .add_systems(Update, (trainer::open_trainer, trainer::use_trainer).chain())
        .add_systems(Update, (brand::set_icon, pad::touch::show_touch))
        .add_systems(Last, quality::limit_frames)
        .add_systems(Update, scripting::collect_keys)
        // One room step of the original.
        .add_systems(
            FixedUpdate,
            (
                (
                    hud::begin_notices,
                    progress::begin_game,
                    intro::direct,
                    arrival::ride,
                    scripting::run_scripts,
                )
                    .chain(),
                (
                    beacons::begin_beacons,
                    (
                        interiors::use_doors,
                        interiors::use_rooms,
                        interiors::buy_cars,
                        missions::play_story,
                        missions::offer_retry,
                    )
                        .chain()
                        .run_if(cities::in_seaside),
                    // Weapon-Nation is in both towns.
                    (buildings::visit, interiors::use_rooms, bowling::play, cinema::visit, arcade::play)
                        .chain()
                        .run_if(buildings::in_torina),
                    holdup::hold_up,
                    jobs::work,
                    mayhem::run,
                )
                    .chain()
                    .run_if(intro::is_over),
                (
                    grapple::swing,
                    (companions::help_up, companions::give_gun, vehicles::enter_and_leave).chain(),
                    (player::walk, player::feel_landing).chain(),
                    fists::fight,
                )
                    .chain()
                    .run_if(intro::is_over),
                (
                    traffic::renew_traffic,
                    traffic::steer_traffic,
                    (
                        mods::tune_vehicles,
                        vehicles::move_vehicles,
                        vehicles::sink_vehicles,
                        (player::ride_along, player::run_down).chain(),
                        tyres::kick_up,
                        tyres::wear_off,
                    )
                        .chain(),
                    street::tumble,
                    tanks::fire_at_player,
                    balls::roll_balls,
                    crime::visit_paint_shop,
                    jobs::spray_water,
                )
                    .chain()
                    .run_if(interiors::in_town),
                (
                    weapons::use_weapon.run_if(intro::is_over),
                    weapons::launch_bullets,
                    weapons::fly_bullets,
                    weapons::collect_weapons.run_if(intro::is_over),
                    pickups::use_pickups.run_if(intro::is_over),
                    thrown::throw_things,
                    thrown::fly_thrown,
                    thrown::burn,
                    flames::spray,
                    flames::burn_on,
                )
                    .chain()
                    .run_if(holdup::open_season),
                (
                    (npcs::populate, island::welcome_guests).chain().run_if(interiors::in_town),
                    npcs::spawn_arrivals,
                    (npcs::hear_shots, npcs::watch_out).chain(),
                    npcs::run_over,
                    vehicles::spill_rider,
                    achievements::keep_count,
                    (gore::wound, npcs::suffer, gore::dismember).chain(),
                    npcs::fear_guns,
                    (npcs::see_lights_break, npcs::see_thefts).chain(),
                    npcs::run_riot,
                    chatter::speak,
                    (backup::call_backup, npcs::live).chain(),
                    (
                        (npcs::char_figures, gore::keep_wounds, gore::move_pieces, gore::tidy).chain(),
                        ragdoll::go_limp,
                    )
                        .chain(),
                    actors::run_actors_over,
                    (blood::bleed, vehicles::burn_and_explode.run_if(interiors::in_town)).chain(),
                    effects::show_effects,
                    effects::move_effects,
                    (
                        vehicles::moor_vehicles,
                        water::stir_water,
                        water::race_jet_skis,
                        water::splash_about,
                        water::roll_waves,
                    )
                        .chain()
                        .run_if(interiors::in_town),
                    wrecks::move_wrecks.run_if(interiors::in_town),
                    effects::collect_money,
                )
                    .chain()
                    .run_if(holdup::open_season),
                (
                    // Also indoors, so that it dies away behind a door.
                    flames::roar,
                    // Indoors they still answer the phone.
                    companions::accompany,
                    mayhem::show_walls,
                    actors::act,
                    escape::watch,
                    crime::keep_score,
                    clock::tick,
                    achievements::award,
                    progress::save_game,
                )
                    .chain(),
                // Also in quiet rooms, so that nobody hangs in the air there.
                (
                    (player::go_limp, companions::go_limp),
                    ragdoll::let_fall,
                    ragdoll::fall_limp,
                    ragdoll::get_up,
                    (player::follow_body, companions::follow_bodies),
                )
                    .chain(),
                (
                    vehicles::tilt_vehicles,
                    weapons::hold_weapon,
                    player::roll_over,
                    (npcs::swap_bodies, companions::dress_friends, heroes::wag_tail),
                    rig::pose_joints,
                    ragdoll::hang_limbs,
                )
                    .chain(),
            )
                .chain()
                .run_if(not_frozen)
                .run_if(dialog::playing),
        )
        .add_systems(
            Update,
            (
                (
                    (settings::apply_settings, quality::shrink_picture, torina::open_city).chain(),
                    menu::play_theme,
                    (wasted::play, triumph::play).chain(),
                    intro::accompany,
                    (
                        wardrobe::dress_up,
                        weapons::hold_weapon.run_if(wardrobe::is_open),
                        steps::show_steps,
                    )
                        .chain(),
                    weapons::choose_weapon
                        .run_if(holdup::open_season)
                        .run_if(dialog::playing)
                        .run_if(intro::is_over),
                    (
                        interiors::use_menus,
                        cinema::use_menus,
                        cinema::play_films,
                        arcade::collect_keys,
                        arcade::use_menus,
                        arcade::play_music,
                    )
                        .chain(),
                    (
                        heroes::show_hero,
                        heroes::mark_clothes,
                        heroes::wear_clothes,
                        water::dress_swimmer,
                    )
                        .chain(),
                    vehicles::dress_riders,
                    ring_phone,
                    (audio::update_vehicle_audio, radio::import_folder, radio::play_radio).chain(),
                    ambience::surround_player.run_if(menu::not_at_title),
                    (player::look_around, vehicles::aim_turrets, bowling::show).chain(),
                    player::camera_follow,
                    (wasted::film_view, wardrobe::wardrobe_view).chain(),
                    intro::watch,
                    arrival::show_bag,
                    grapple::show_grapple,
                    (
                        effects::face_camera,
                        water::face_spray,
                        flames::face_flames,
                        flames::sound_flames,
                        chatter::listen,
                    )
                        .chain(),
                    (world::follow_sky_dome, quality::hide_far_scenery).chain(),
                )
                    .chain(),
                (
                    beacons::draw_beacons,
                    beacons::draw_letters,
                    (clock::show_sky, cinema::show_cinema, arcade::show_arcade).chain(),
                    clock::switch_headlights,
                    hud::scale_hud,
                    (hud::update_hud, radio::show_label).chain(),
                    (phone::show_phone, dialog::show_dialogs),
                    townmap::show_map,
                    (wasted::show_film, triumph::show, wardrobe::show_wardrobe).chain(),
                    intro::show_intro,
                    hud::show_fps,
                    pad::fill_hints,
                    menu::show_menu,
                    menu::move_pictures,
                    world::move_garage_doors,
                    (textures::add_mipmaps, paint::find_solid).chain(),
                    debug_screenshot,
                )
                    .chain(),
            )
                .chain(),
        );
    #[cfg(feature = "vr")]
    vr::add_systems(&mut app);
    app.run();
}

/// `CL3_FREEZE` holds everything still for comparable screenshots.
fn not_frozen() -> bool {
    std::env::var_os("CL3_FREEZE").is_none()
}

fn ring_phone(
    story: Res<missions::Story>,
    dialogs: Res<dialog::Dialogs>,
    audio: Res<audio::GameAudio>,
) {
    audio.ring(story.ringing && !dialogs.busy());
}

fn debug_screenshot(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut frames: Local<u32>,
    state: Option<Res<player::PlayerState>>,
    rig: Option<Res<player::CameraRig>>,
) {
    *frames += 1;
    let auto = std::env::var("CL3_SHOT").ok();
    // `CL3_SHOT_AGAIN` takes it again and again, for computers that need longer
    // until there is something to see.
    let again = std::env::var_os("CL3_SHOT_AGAIN").is_some() && frames.is_multiple_of(180);
    let auto_due = auto.is_some() && (*frames == 180 || again);
    if keys.just_pressed(KeyCode::F12) || auto_due {
        if let (Some(state), Some(rig)) = (&state, &rig) {
            info!(
                "shot at pos=({:.1},{:.1}) dir={} yaw={} pitch={}",
                state.x, state.y, state.dir, rig.yaw, rig.pitch
            );
        }
        let path = auto.unwrap_or_else(|| format!("screenshot-{}.png", *frames));
        #[cfg(feature = "vr")]
        if in_headset() {
            commands.spawn(vr::screenshot(0)).observe(save_to_disk(path));
            return;
        }
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
}
