use bevy::audio::{
    AudioPlayer, AudioSinkPlayback, AudioSource, PlaybackSettings, SpatialAudioSink, Volume,
};
use bevy::prelude::*;

use crate::vehicles::DrivingState;

#[derive(Resource)]
pub struct GameSounds {
    pub car_engine: Handle<AudioSource>,
    pub bike_engine: Handle<AudioSource>,
    pub vespa_engine: Handle<AudioSource>,
    pub tank_engine: Handle<AudioSource>,
    pub car_door: Handle<AudioSource>,
    pub horn: Handle<AudioSource>,
    pub skid: Handle<AudioSource>,
    pub collision: Handle<AudioSource>,
    pub mission_complete: Handle<AudioSource>,
    pub weapon_pickup: Handle<AudioSource>,
    pub pistol_fire: Handle<AudioSource>,
    pub shotgun_fire: Handle<AudioSource>,
    pub rifle_fire: Handle<AudioSource>,
    pub pedestrian_hit: Handle<AudioSource>,
}

#[derive(Component)]
pub(crate) struct VehicleEngineLoop;

#[derive(Resource, Default)]
pub(crate) struct VehicleAudioState {
    vehicle: Option<Entity>,
    loop_entity: Option<Entity>,
}

pub fn setup_audio(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(GameSounds {
        car_engine: assets.load("audio/0253_sndEngine.wav"),
        bike_engine: assets.load("audio/0503_sndSBbikeidle.wav"),
        vespa_engine: assets.load("audio/0256_sndVespa.wav"),
        tank_engine: assets.load("audio/0670_sndTank.wav"),
        car_door: assets.load("audio/0004_car_door.wav"),
        horn: assets.load("audio/0500_snd_horn.wav"),
        skid: assets.load("audio/0002_sndSkid.wav"),
        collision: assets.load("audio/0003_sndSmallHit.wav"),
        mission_complete: assets.load("audio/0655_mis_complete.wav"),
        weapon_pickup: assets.load("audio/0238_weapon_pick.wav"),
        pistol_fire: assets.load("audio/0239_mk23fire.wav"),
        shotgun_fire: assets.load("audio/0241_shotgunsnd.wav"),
        rifle_fire: assets.load("audio/0639_ak_shot.wav"),
        pedestrian_hit: assets.load("audio/0251_hitfat.wav"),
    });
    commands.insert_resource(VehicleAudioState::default());
}

pub fn play_sound(commands: &mut Commands, sound: Handle<AudioSource>, volume: f32) {
    commands.spawn((
        AudioPlayer::new(sound),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume.clamp(0.0, 1.0))),
    ));
}

pub(crate) fn update_vehicle_audio(
    mut commands: Commands,
    driving: Res<DrivingState>,
    sounds: Res<GameSounds>,
    mut state: ResMut<VehicleAudioState>,
    mut sinks: Query<&mut SpatialAudioSink, With<VehicleEngineLoop>>,
) {
    if state.vehicle != driving.active {
        if let Some(loop_entity) = state.loop_entity.take() {
            commands.entity(loop_entity).despawn();
        }

        state.vehicle = driving.active;
        if let (Some(vehicle), Some(name)) = (driving.active, driving.active_name) {
            let sound = if name == "Tank" {
                sounds.tank_engine.clone()
            } else if name == "Vespa" {
                sounds.vespa_engine.clone()
            } else if name.contains("bike") || name.contains("Bike") {
                sounds.bike_engine.clone()
            } else {
                sounds.car_engine.clone()
            };
            let mut loop_entity = None;
            commands.entity(vehicle).with_children(|children| {
                loop_entity = Some(
                    children
                        .spawn((
                            VehicleEngineLoop,
                            AudioPlayer::new(sound),
                            PlaybackSettings::LOOP
                                .with_volume(Volume::Linear(0.24))
                                .with_speed(0.78)
                                .with_spatial(true),
                            Transform::default(),
                            GlobalTransform::default(),
                        ))
                        .id(),
                );
            });
            state.loop_entity = loop_entity;
        }
    }

    let speed_fraction = (driving.speed.abs() / 150.0).clamp(0.0, 1.0);
    let pitch = 0.78 + speed_fraction * 0.48;
    let volume = 0.18 + speed_fraction * 0.20;
    for mut sink in &mut sinks {
        sink.set_speed(pitch);
        sink.set_volume(Volume::Linear(volume));
    }
}

pub fn play_door_on_vehicle_change(
    mut commands: Commands,
    driving: Res<DrivingState>,
    sounds: Res<GameSounds>,
    mut previous_vehicle: Local<Option<Entity>>,
) {
    if *previous_vehicle != driving.active {
        if previous_vehicle.is_some() || driving.active.is_some() {
            play_sound(&mut commands, sounds.car_door.clone(), 0.75);
        }
        *previous_vehicle = driving.active;
    }
}

pub fn play_vehicle_effects(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<DrivingState>,
    sounds: Res<GameSounds>,
    mut previous_speed: Local<f32>,
) {
    if driving.active.is_none() {
        *previous_speed = 0.0;
        return;
    }
    let current_speed = driving.speed.abs();
    if *previous_speed > 24.0 && current_speed < *previous_speed * 0.25 {
        play_sound(&mut commands, sounds.collision.clone(), 0.7);
    }
    *previous_speed = current_speed;
    if keys.just_pressed(KeyCode::KeyH) {
        play_sound(&mut commands, sounds.horn.clone(), 0.8);
    }
    if keys.just_pressed(KeyCode::Space) && driving.speed.abs() > 24.0 {
        play_sound(&mut commands, sounds.skid.clone(), 0.55);
    }
}
