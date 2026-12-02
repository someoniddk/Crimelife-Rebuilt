use bevy::prelude::*;

use crate::audio::{play_sound, GameSounds};
use crate::modelfmt::gm_to_bevy;
use crate::npcs::MissionFranky;
use crate::player::PlayerState;
use crate::vehicles::DrivingState;

const FATHER_RAM_NAME: &str = "Father's old Ram";
const FATHER_RAM: [f32; 2] = [4816.0, 4736.0];
const HOSPITAL: [f32; 2] = [7568.0, 5136.0];
const FRANKY_HOME: [f32; 2] = [3960.0, 6400.0];
const ARRIVAL_RADIUS: f32 = 110.0;

#[derive(Resource)]
pub struct StoryMission {
    stage: MissionStage,
    elapsed: f32,
}

impl Default for StoryMission {
    fn default() -> Self {
        Self {
            stage: MissionStage::FindRam,
            elapsed: 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MissionStage {
    FindRam,
    GoToHospital,
    TakeFrankyHome,
    Complete,
}

#[derive(Component)]
pub(crate) struct MissionMarker;

#[derive(Component)]
pub(crate) struct MissionHud;

pub fn setup_story_mission(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let marker_mesh = meshes.add(make_marker_mesh());
    let marker_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.78, 0.16, 0.88, 0.62),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    commands.spawn((
        MissionMarker,
        Mesh3d(marker_mesh),
        MeshMaterial3d(marker_material),
        Transform::from_translation(gm_to_bevy([FATHER_RAM[0], FATHER_RAM[1], 0.0])),
        Visibility::Visible,
    ));
    commands.spawn((
        MissionHud,
        Text::new("MISSION 1: FRANKY'S RIDE\nGet into your father's old car"),
        TextFont {
            font_size: FontSize::Px(22.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.87, 0.55)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(24.0),
            top: Val::Px(20.0),
            ..default()
        },
        ZIndex(10),
    ));
    commands.insert_resource(StoryMission::default());
}

pub fn update_story_mission(
    mut commands: Commands,
    time: Res<Time>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    sounds: Res<GameSounds>,
    mut mission: ResMut<StoryMission>,
    mut marker: Query<
        (&mut Transform, &mut Visibility),
        (With<MissionMarker>, Without<MissionFranky>),
    >,
    mut franky: Query<&mut Visibility, (With<MissionFranky>, Without<MissionMarker>)>,
    mut hud: Query<&mut Text, With<MissionHud>>,
) {
    let was_complete = mission.stage == MissionStage::Complete;
    mission.elapsed += time.delta_secs();
    let player_position = Vec2::new(player.x, player.y);
    let in_vehicle = driving.active.is_some();

    match mission.stage {
        MissionStage::FindRam if driving.active_name == Some(FATHER_RAM_NAME) => {
            mission.stage = MissionStage::GoToHospital;
        }
        MissionStage::GoToHospital
            if in_vehicle
                && player_position.distance(Vec2::from_array(HOSPITAL)) <= ARRIVAL_RADIUS =>
        {
            mission.stage = MissionStage::TakeFrankyHome;
        }
        MissionStage::TakeFrankyHome
            if in_vehicle
                && player_position.distance(Vec2::from_array(FRANKY_HOME)) <= ARRIVAL_RADIUS =>
        {
            mission.stage = MissionStage::Complete;
        }
        _ => {}
    }

    if !was_complete && mission.stage == MissionStage::Complete {
        play_sound(&mut commands, sounds.mission_complete.clone(), 0.9);
    }

    let (target, objective) = match mission.stage {
        MissionStage::FindRam => (FATHER_RAM, "Get into your father's old car"),
        MissionStage::GoToHospital => (HOSPITAL, "Go to the hospital and pick up Franky"),
        MissionStage::TakeFrankyHome => (FRANKY_HOME, "Take Franky back to his house"),
        MissionStage::Complete => (FRANKY_HOME, "Mission complete"),
    };

    if let Ok((mut transform, mut visibility)) = marker.single_mut() {
        if mission.stage == MissionStage::Complete {
            *visibility = Visibility::Hidden;
        } else {
            *visibility = Visibility::Visible;
            transform.translation =
                gm_to_bevy([target[0], target[1], 8.0 + mission.elapsed.sin() * 5.0]);
            transform.rotation = Quat::from_rotation_y(mission.elapsed * 0.7);
        }
    }
    if let Ok(mut visibility) = franky.single_mut() {
        *visibility = if mission.stage == MissionStage::GoToHospital {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if let Ok(mut text) = hud.single_mut() {
        **text = format!("MISSION 1: FRANKY'S RIDE\n{objective}");
    }
}

fn make_marker_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    use std::f32::consts::TAU;

    let segments = 20u32;
    let radius = 25.0;
    let height = 125.0;
    let mut positions = Vec::with_capacity(((segments + 1) * 2) as usize);
    let mut uvs = Vec::with_capacity(positions.capacity());
    for ring in 0..=1 {
        let y = height * ring as f32;
        for segment in 0..=segments {
            let angle = TAU * segment as f32 / segments as f32;
            positions.push([radius * angle.cos(), y, radius * angle.sin()]);
            uvs.push([segment as f32 / segments as f32, ring as f32]);
        }
    }

    let mut indices = Vec::with_capacity((segments * 6) as usize);
    for segment in 0..segments {
        let lower = segment;
        let upper = segment + segments + 1;
        indices.extend([lower, upper, lower + 1, lower + 1, upper, upper + 1]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}
