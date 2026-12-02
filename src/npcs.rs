use bevy::prelude::*;
use std::collections::HashMap;

use crate::audio::{play_sound, GameSounds};
use crate::modelfmt::{build_mesh, gm_to_bevy, ModelCache};
use crate::player::{blocked_at, PlayerState};
use crate::vehicles::{DrivableVehicle, VehicleDynamics};
use crate::world::CollisionWorld;

const PED_SCALE: f32 = 6.4;
const PED_MODELS: &[&str] = &[
    "lowbody",
    "ped1",
    "pedarml",
    "pedarmr",
    "peduplegl",
    "peduplegr",
    "pedlegr",
    "pedlegl",
];
const ROAD_HUBS: &[[f32; 2]] = &[
    [3184.0, 6736.0],
    [3280.0, 7200.0],
    [4880.0, 7872.0],
    [5168.0, 8416.0],
    [5792.0, 4160.0],
    [4576.0, 4768.0],
    [4576.0, 5024.0],
    [6448.0, 2080.0],
    [7168.0, 2464.0],
    [5920.0, 6576.0],
    [5552.0, 6832.0],
    [2416.0, 1520.0],
    [2080.0, 1392.0],
    [6352.0, 4304.0],
    [4816.0, 4656.0],
    [4880.0, 5008.0],
];

#[derive(Component)]
pub(crate) struct Pedestrian {
    direction: f32,
    speed: f32,
    remaining: f32,
    turn: f32,
    health: f32,
    downed: f32,
    knock_velocity: Vec2,
    home: Vec2,
}

impl Pedestrian {
    pub(crate) fn apply_weapon_hit(&mut self, direction: Vec2, damage: f32, force: f32) -> bool {
        self.take_hit(direction, damage, force)
    }

    fn apply_vehicle_hit(&mut self, direction: Vec2, speed: f32) -> bool {
        let damage = if speed >= 62.0 { 120.0 } else { 55.0 };
        self.take_hit(direction, damage, speed * 0.72)
    }

    fn take_hit(&mut self, direction: Vec2, damage: f32, force: f32) -> bool {
        if self.downed > 0.0 || self.health <= 0.0 {
            return false;
        }
        self.health = (self.health - damage).max(0.0);
        self.downed = if self.health <= 0.0 { 8.0 } else { 3.5 };
        self.knock_velocity = direction.normalize_or_zero() * force;
        if direction.length_squared() > 0.001 {
            self.direction = (-direction.y)
                .atan2(direction.x)
                .to_degrees()
                .rem_euclid(360.0);
        }
        true
    }
}

#[derive(Component)]
pub(crate) struct WalkingLimb {
    phase: f32,
}

#[derive(Component)]
pub(crate) struct MissionFranky;

pub fn setup_pedestrians(
    mut commands: Commands,
    cache: Res<ModelCache>,
    collision: Res<CollisionWorld>,
    player: Res<PlayerState>,
    vehicles: Query<&Transform, With<DrivableVehicle>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut model_meshes = HashMap::new();
    for &name in PED_MODELS {
        let Some(model) = cache.models.get(name) else {
            warn!("missing pedestrian model {name}");
            continue;
        };
        let positions: Vec<[f32; 3]> = model
            .verts
            .iter()
            .map(|vertex| gm_to_bevy(*vertex).to_array())
            .collect();
        let mut indices = Vec::with_capacity(model.verts.len());
        for base in (0..model.verts.len() as u32).step_by(3) {
            if base + 2 < model.verts.len() as u32 {
                indices.extend([base, base + 1, base + 2]);
            }
        }
        model_meshes.insert(
            name,
            meshes.add(build_mesh(positions, model.uvs.clone(), indices)),
        );
    }

    let mut legs_materials = Vec::new();
    for frame in 0..5 {
        let image = asset_server.load(format!("textures/s_tex_pllegs_{frame}.png"));
        legs_materials.push(materials.add(StandardMaterial {
            base_color_texture: Some(image),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Mask(0.25),
            perceptual_roughness: 1.0,
            ..default()
        }));
    }
    let mut body_materials = Vec::new();
    for frame in 0..5 {
        let image = asset_server.load(format!("textures/skinfix/s_tex_peds_{frame}.png"));
        body_materials.push(materials.add(StandardMaterial {
            base_color_texture: Some(image),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Mask(0.25),
            perceptual_roughness: 1.0,
            ..default()
        }));
    }
    let shadow_image = asset_server.load("textures/b_pl_shadow.png");
    let shadow_material = materials.add(StandardMaterial {
        base_color_texture: Some(shadow_image),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let shadow_mesh = meshes.add(make_shadow_mesh());

    let vehicle_positions: Vec<Vec2> = vehicles
        .iter()
        .map(|transform| Vec2::new(transform.translation.x, transform.translation.z))
        .collect();
    let mut chosen = Vec::<Vec2>::new();
    let target_count = 24;
    for (hub_index, hub) in ROAD_HUBS.iter().enumerate() {
        for radius in [46.0, 74.0, 102.0] {
            for spoke in 0..12 {
                let angle = (spoke as f32 * 30.0 + hub_index as f32 * 11.0).to_radians();
                let candidate =
                    Vec2::new(hub[0] + angle.cos() * radius, hub[1] + angle.sin() * radius);
                if blocked_at(&collision, candidate.x, candidate.y, 6.0)
                    || candidate.distance(Vec2::new(player.x, player.y)) < 110.0
                    || chosen.iter().any(|other| candidate.distance(*other) < 54.0)
                    || vehicle_positions
                        .iter()
                        .any(|other| candidate.distance(*other) < 48.0)
                {
                    continue;
                }
                chosen.push(candidate);
                if chosen.len() >= target_count {
                    break;
                }
            }
            if chosen.len() >= target_count {
                break;
            }
        }
        if chosen.len() >= target_count {
            break;
        }
    }

    let mut spawned = 0;
    for (index, position) in chosen.into_iter().enumerate() {
        let Some(body_mesh) = model_meshes.get("ped1").cloned() else {
            break;
        };
        let Some(waist_mesh) = model_meshes.get("lowbody").cloned() else {
            break;
        };
        let direction = ((index * 47 + 23) % 360) as f32;
        let phase = index as f32 * 1.79;
        let body_material = body_materials[index % body_materials.len()].clone();
        let legs_material = legs_materials[index % legs_materials.len()].clone();
        let entity = commands
            .spawn((
                Pedestrian {
                    direction,
                    speed: 6.0 + (index % 4) as f32 * 0.7,
                    remaining: 74.0 + (index % 6) as f32 * 19.0,
                    turn: if index % 2 == 0 { 93.0 } else { -87.0 },
                    health: 100.0,
                    downed: 0.0,
                    knock_velocity: Vec2::ZERO,
                    home: position,
                },
                Transform::from_translation(gm_to_bevy([position.x, position.y, 0.0]))
                    .with_rotation(Quat::from_rotation_y(direction.to_radians())),
                Visibility::default(),
            ))
            .id();
        commands.entity(entity).with_children(|children| {
            children.spawn((
                Mesh3d(shadow_mesh.clone()),
                MeshMaterial3d(shadow_material.clone()),
                Transform::from_xyz(0.0, 0.06, 0.0),
            ));
            children.spawn((
                Mesh3d(waist_mesh),
                MeshMaterial3d(legs_material.clone()),
                Transform::from_translation(gm_to_bevy([0.1, 0.0, 17.76]))
                    .with_scale(Vec3::splat(PED_SCALE)),
            ));
            children.spawn((
                Mesh3d(body_mesh),
                MeshMaterial3d(body_material.clone()),
                Transform::from_translation(gm_to_bevy([0.1, 0.0, 19.0]))
                    .with_scale(Vec3::splat(PED_SCALE)),
            ));

            spawn_limb(
                children,
                model_meshes.get("pedarml"),
                body_material.clone(),
                [0.0, 0.7, 28.3],
                [PED_SCALE, PED_SCALE, 6.0],
                phase,
            );
            spawn_limb(
                children,
                model_meshes.get("pedarmr"),
                body_material,
                [0.0, -0.7, 28.3],
                [PED_SCALE, PED_SCALE, 6.0],
                phase + std::f32::consts::PI,
            );
            spawn_limb(
                children,
                model_meshes.get("peduplegl"),
                legs_material.clone(),
                [0.05, 0.27, 18.0],
                [PED_SCALE, PED_SCALE, 6.0],
                phase + std::f32::consts::PI,
            );
            spawn_limb(
                children,
                model_meshes.get("peduplegr"),
                legs_material.clone(),
                [0.05, -0.27, 18.0],
                [PED_SCALE, PED_SCALE, 6.0],
                phase,
            );
            spawn_limb(
                children,
                model_meshes.get("pedlegr"),
                legs_material.clone(),
                [0.0, 0.35, 8.0],
                [PED_SCALE, PED_SCALE, 5.5],
                phase,
            );
            spawn_limb(
                children,
                model_meshes.get("pedlegl"),
                legs_material.clone(),
                [0.0, -0.35, 8.0],
                [PED_SCALE, PED_SCALE, 5.5],
                phase + std::f32::consts::PI,
            );
        });
        spawned += 1;
    }

    // Mission 1 creates Franky outside the hospital with bodytex=3 and feettex=1.
    if let (Some(body_mesh), Some(waist_mesh)) = (
        model_meshes.get("ped1").cloned(),
        model_meshes.get("lowbody").cloned(),
    ) {
        let direction = 270.0f32;
        let body_material = body_materials[3].clone();
        let legs_material = legs_materials[1].clone();
        let friend = commands
            .spawn((
                MissionFranky,
                Transform::from_translation(gm_to_bevy([7568.0, 5136.0, 0.0]))
                    .with_rotation(Quat::from_rotation_y(direction.to_radians())),
                Visibility::Hidden,
            ))
            .id();
        commands.entity(friend).with_children(|children| {
            children.spawn((
                Mesh3d(shadow_mesh.clone()),
                MeshMaterial3d(shadow_material.clone()),
                Transform::from_xyz(0.0, 0.06, 0.0),
            ));
            children.spawn((
                Mesh3d(waist_mesh),
                MeshMaterial3d(legs_material.clone()),
                Transform::from_translation(gm_to_bevy([0.1, 0.0, 17.76]))
                    .with_scale(Vec3::splat(PED_SCALE)),
            ));
            children.spawn((
                Mesh3d(body_mesh),
                MeshMaterial3d(body_material.clone()),
                Transform::from_translation(gm_to_bevy([0.1, 0.0, 19.0]))
                    .with_scale(Vec3::splat(PED_SCALE)),
            ));
            spawn_limb(
                children,
                model_meshes.get("pedarml"),
                body_material.clone(),
                [0.0, 0.7, 28.3],
                [PED_SCALE, PED_SCALE, 6.0],
                0.0,
            );
            spawn_limb(
                children,
                model_meshes.get("pedarmr"),
                body_material,
                [0.0, -0.7, 28.3],
                [PED_SCALE, PED_SCALE, 6.0],
                std::f32::consts::PI,
            );
            spawn_limb(
                children,
                model_meshes.get("peduplegl"),
                legs_material.clone(),
                [0.05, 0.27, 18.0],
                [PED_SCALE, PED_SCALE, 6.0],
                std::f32::consts::PI,
            );
            spawn_limb(
                children,
                model_meshes.get("peduplegr"),
                legs_material.clone(),
                [0.05, -0.27, 18.0],
                [PED_SCALE, PED_SCALE, 6.0],
                0.0,
            );
            spawn_limb(
                children,
                model_meshes.get("pedlegr"),
                legs_material.clone(),
                [0.0, 0.35, 8.0],
                [PED_SCALE, PED_SCALE, 5.5],
                0.0,
            );
            spawn_limb(
                children,
                model_meshes.get("pedlegl"),
                legs_material,
                [0.0, -0.35, 8.0],
                [PED_SCALE, PED_SCALE, 5.5],
                std::f32::consts::PI,
            );
        });
    }
    info!("spawned {spawned} pedestrians");
}

fn spawn_limb(
    children: &mut ChildSpawnerCommands,
    mesh: Option<&Handle<Mesh>>,
    material: Handle<StandardMaterial>,
    offset: [f32; 3],
    scale: [f32; 3],
    phase: f32,
) {
    let Some(mesh) = mesh else { return };
    children.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        Transform::from_translation(gm_to_bevy(offset)).with_scale(Vec3::from_array(scale)),
        WalkingLimb { phase },
    ));
}

pub fn move_pedestrians(
    time: Res<Time>,
    collision: Res<CollisionWorld>,
    mut pedestrians: Query<(&mut Transform, &mut Pedestrian), Without<WalkingLimb>>,
    mut limbs: Query<(&mut Transform, &mut WalkingLimb), Without<Pedestrian>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.08);
    for (mut transform, mut pedestrian) in &mut pedestrians {
        if pedestrian.downed > 0.0 {
            let next_x = transform.translation.x + pedestrian.knock_velocity.x * dt;
            let next_y = transform.translation.z + pedestrian.knock_velocity.y * dt;
            if !blocked_at(&collision, next_x, next_y, 5.0) {
                transform.translation.x = next_x;
                transform.translation.z = next_y;
            } else {
                pedestrian.knock_velocity = Vec2::ZERO;
            }
            pedestrian.knock_velocity *= (-3.2 * dt).exp();
            pedestrian.downed = (pedestrian.downed - dt).max(0.0);
            transform.rotation = Quat::from_rotation_y(pedestrian.direction.to_radians())
                * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            if pedestrian.downed == 0.0 {
                if pedestrian.health <= 0.0 {
                    transform.translation = gm_to_bevy([pedestrian.home.x, pedestrian.home.y, 0.0]);
                    pedestrian.health = 100.0;
                }
                pedestrian.knock_velocity = Vec2::ZERO;
                pedestrian.remaining = 70.0;
                transform.rotation = Quat::from_rotation_y(pedestrian.direction.to_radians());
            }
            continue;
        }

        pedestrian.remaining -= pedestrian.speed * dt;
        if pedestrian.remaining <= 0.0 {
            pedestrian.direction = (pedestrian.direction + pedestrian.turn).rem_euclid(360.0);
            pedestrian.turn = -pedestrian.turn;
            pedestrian.remaining = 72.0 + (pedestrian.direction as u32 % 90) as f32;
        }

        let angle = pedestrian.direction.to_radians();
        let next_x = transform.translation.x + angle.cos() * pedestrian.speed * dt;
        let next_y = transform.translation.z - angle.sin() * pedestrian.speed * dt;
        if !blocked_at(&collision, next_x, next_y, 5.0) {
            transform.translation.x = next_x;
            transform.translation.z = next_y;
            transform.rotation = Quat::from_rotation_y(pedestrian.direction.to_radians());
        } else {
            pedestrian.direction = (pedestrian.direction + pedestrian.turn).rem_euclid(360.0);
            pedestrian.turn = -pedestrian.turn;
            pedestrian.remaining = 70.0;
        }
    }

    let phase_step = dt * 8.0;
    for (mut transform, mut limb) in &mut limbs {
        limb.phase += phase_step;
        let angle = limb.phase.sin() * 0.32;
        transform.rotation = Quat::from_rotation_z(angle);
    }
}

pub(crate) fn hit_pedestrians_by_vehicles(
    mut commands: Commands,
    sounds: Res<GameSounds>,
    mut vehicles: Query<(&Transform, &mut VehicleDynamics), With<DrivableVehicle>>,
    mut pedestrians: Query<(&Transform, &mut Pedestrian)>,
) {
    for (vehicle_transform, mut dynamics) in &mut vehicles {
        let speed = dynamics.speed.abs();
        if speed < 28.0 {
            continue;
        }
        let direction =
            (dynamics.direction + if dynamics.speed < 0.0 { 180.0 } else { 0.0 }).to_radians();
        let forward = Vec2::new(direction.cos(), -direction.sin());
        let vehicle_position = Vec2::new(
            vehicle_transform.translation.x,
            vehicle_transform.translation.z,
        );

        for (ped_transform, mut pedestrian) in &mut pedestrians {
            let ped_position = Vec2::new(ped_transform.translation.x, ped_transform.translation.z);
            let relative = ped_position - vehicle_position;
            let along = relative.dot(forward);
            let across = relative.perp_dot(forward).abs();
            if !(-14.0..=24.0).contains(&along) || across > 15.0 {
                continue;
            }
            if pedestrian.apply_vehicle_hit(forward, speed) {
                dynamics.speed *= 0.82;
                play_sound(&mut commands, sounds.pedestrian_hit.clone(), 0.7);
                break;
            }
        }
    }
}

fn make_shadow_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let size = 10.0;
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-size, 0.0, -size],
            [size, 0.0, -size],
            [size, 0.0, size],
            [-size, 0.0, size],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
