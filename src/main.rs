mod audio;
mod missions;
mod modelfmt;
mod npcs;
mod player;
mod vehicles;
mod weapons;
mod world;

use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::WindowResolution;

fn main() {
    let models = modelfmt::load_model_cache();

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.68, 0.73, 0.70)))
        .insert_resource(GlobalAmbientLight::NONE)
        .insert_resource(models)
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default())
                .set(AssetPlugin {
                    file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").to_string(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Crimelife 3".to_string(),
                        resolution: WindowResolution::new(960, 720),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_systems(
            Startup,
            (
                world::setup_world,
                player::setup_player,
                vehicles::setup_vehicles,
                npcs::setup_pedestrians,
                weapons::setup_weapons,
                missions::setup_story_mission,
                vehicles::setup_hud,
                audio::setup_audio,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                vehicles::vehicle_control,
                audio::play_door_on_vehicle_change,
                audio::update_vehicle_audio,
                audio::play_vehicle_effects,
                player::player_input,
                weapons::update_weapons,
                weapons::update_held_weapons,
                weapons::animate_pickups,
                player::update_player_animation,
                missions::update_story_mission,
                player::camera_follow,
                world::follow_sky_dome,
                npcs::hit_pedestrians_by_vehicles,
                npcs::move_pedestrians,
                vehicles::update_hud,
                world::configure_sea_sampler,
                debug_screenshot,
                quit_on_escape,
            )
                .chain(),
        )
        .run();
}

fn quit_on_escape(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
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
    let auto_due = auto.is_some() && *frames == 180;
    if keys.just_pressed(KeyCode::F12) || auto_due {
        if let (Some(state), Some(rig)) = (&state, &rig) {
            info!(
                "shot at pos=({:.1},{:.1}) dir={} yaw={} pitch={}",
                state.x, state.y, state.dir, rig.yaw, rig.pitch
            );
        }
        let path = auto.unwrap_or_else(|| format!("screenshot-{}.png", *frames));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
}
