use bevy::audio::SpatialListener;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use std::f32::consts::PI;

use crate::modelfmt::{asset_root, build_parts_mesh, gm_to_bevy, ModelCache, Part};
use crate::vehicles::DrivingState;
use crate::world::CollisionWorld;

const ORIGINAL_ROOM_FPS: f32 = 30.0;
const ON_FOOT_CAMERA_DISTANCE: f32 = 74.0;

pub const SPAWN_X: f32 = 3881.0;
pub const SPAWN_Y: f32 = 6352.0;

#[derive(Resource)]
pub struct PlayerState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub dir: f32,
    pub vel: Vec2,
    pub on_ground: bool,
    pub vertical_vel: f32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            x: SPAWN_X,
            y: SPAWN_Y,
            z: 0.0,
            // The source game's new character starts with global.chardir = 0.
            dir: 0.0,
            vel: Vec2::ZERO,
            on_ground: true,
            vertical_vel: 0.0,
        }
    }
}

#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub struct FollowCamera;

#[derive(Component)]
pub(crate) struct PlayerWeaponSocket;

#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Component)]
pub(crate) struct PlayerLimb {
    joint: PlayerJoint,
}

#[derive(Clone, Copy)]
enum PlayerJoint {
    Torso,
    RightThigh,
    RightShin,
    LeftThigh,
    LeftShin,
    RightUpperArm,
    RightForearm,
    LeftUpperArm,
    LeftForearm,
}

#[derive(Resource)]
pub(crate) struct PlayerAnimation {
    phase: f32,
    joints: [f32; 8],
    torso: f32,
    waist: f32,
}

impl Default for PlayerAnimation {
    fn default() -> Self {
        Self {
            phase: 0.0,
            joints: [0.0; 8],
            torso: 0.0,
            waist: 14.0,
        }
    }
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            // The original GameMaker camera starts at 20 degrees.
            yaw: 20.0,
            pitch: -4.0,
        }
    }
}

pub fn setup_player(
    mut commands: Commands,
    cache: Res<ModelCache>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(CameraRig::default());

    let body_tex: Handle<Image> = asset_server.load("textures/skinfix/s_tex_plbody_0.png");
    let legs_tex: Handle<Image> = asset_server.load("textures/s_tex_pllegs_0.png");

    let body_mat = materials.add(StandardMaterial {
        base_color_texture: Some(body_tex),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.4),
        perceptual_roughness: 1.0,
        ..default()
    });
    let legs_mat = materials.add(StandardMaterial {
        base_color_texture: Some(legs_tex),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.4),
        perceptual_roughness: 1.0,
        ..default()
    });

    let body_parts = [
        Part {
            model: "body0",
            scale: [6.4, 6.4, 6.4],
            translation: [0.1, 0.0, 0.0],
            rot_y: 0.0,
        },
        Part {
            model: "body1",
            scale: [6.4, 6.4, 6.4],
            translation: [0.1, 0.0, 0.0],
            rot_y: 0.0,
        },
        Part {
            model: "body2",
            scale: [6.4, 6.4, 6.4],
            translation: [0.1, 0.0, 0.0],
            rot_y: 0.0,
        },
    ];
    let pelvis_part = [Part {
        model: "lowbody",
        scale: [6.4, 6.4, 6.4],
        translation: [0.1, 0.0, -0.04],
        rot_y: 0.0,
    }];
    let body_mesh = build_parts_mesh(&cache, &body_parts).map(|mesh| meshes.add(mesh));
    let pelvis_mesh = build_parts_mesh(&cache, &pelvis_part).map(|mesh| meshes.add(mesh));
    let mut make_part = |model, scale, translation| {
        build_parts_mesh(
            &cache,
            &[Part {
                model,
                scale,
                translation,
                rot_y: 0.0,
            }],
        )
        .map(|mesh| meshes.add(mesh))
    };
    let right_upper_arm = make_part("ruparm", [6.4, 6.4, 6.6], [0.0, 0.7, 0.0]);
    let left_upper_arm = make_part("luparm", [6.4, 6.4, 6.6], [0.0, -0.7, 0.0]);
    let right_forearm = make_part("rlowarm", [6.4, 6.4, 5.6], [-0.04, 0.81, 0.05]);
    let left_forearm = make_part("llowarm", [6.4, 6.4, 5.6], [-0.04, -0.81, 0.05]);
    let right_thigh = make_part("rupleg", [6.4, 6.4, 6.0], [0.05, 0.27, 0.0]);
    let left_thigh = make_part("lupleg", [6.4, 6.4, 6.0], [0.05, -0.27, 0.0]);
    let right_shin = make_part("rlowleg", [6.4, 6.4, 5.5], [0.0, 0.4, 0.0]);
    let left_shin = make_part("llowleg", [6.4, 6.4, 5.5], [0.0, -0.4, 0.0]);

    let mut state = PlayerState::default();
    if let Ok(d) = std::env::var("CL3_DIR") {
        if let Ok(d) = d.parse::<f32>() {
            state.dir = d;
        }
    }
    commands.insert_resource(PlayerState {
        dir: state.dir,
        ..PlayerState::default()
    });
    commands.insert_resource(PlayerAnimation::default());
    let mut parent = commands.spawn((
        Player,
        Transform::from_translation(gm_to_bevy([state.x, state.y, state.z]))
            .with_rotation(Quat::from_rotation_y(state.dir.to_radians())),
        GlobalTransform::default(),
        Visibility::default(),
    ));
    parent.with_children(|children| {
        children
            .spawn((
                PlayerLimb {
                    joint: PlayerJoint::Torso,
                },
                Transform::from_translation(gm_to_bevy([0.0, 0.0, 17.8])),
                GlobalTransform::default(),
                Visibility::default(),
            ))
            .with_children(|torso| {
                if let Some(mesh) = body_mesh {
                    torso.spawn((Mesh3d(mesh), MeshMaterial3d(body_mat.clone())));
                }
                if let Some(mesh) = pelvis_mesh {
                    torso.spawn((Mesh3d(mesh), MeshMaterial3d(legs_mat.clone())));
                }
                spawn_limb_chain(
                    torso,
                    right_upper_arm,
                    right_forearm,
                    body_mat.clone(),
                    [0.0, 0.0, 7.4],
                    [0.0, 0.0, -7.0],
                    PlayerJoint::RightUpperArm,
                    PlayerJoint::RightForearm,
                );
                spawn_limb_chain(
                    torso,
                    left_upper_arm,
                    left_forearm,
                    body_mat.clone(),
                    [0.0, 0.0, 7.4],
                    [0.0, 0.0, -7.0],
                    PlayerJoint::LeftUpperArm,
                    PlayerJoint::LeftForearm,
                );
            });
        spawn_limb_chain(
            children,
            right_thigh,
            right_shin,
            legs_mat.clone(),
            [0.0, 0.0, 15.0],
            [0.0, 0.0, -7.0],
            PlayerJoint::RightThigh,
            PlayerJoint::RightShin,
        );
        spawn_limb_chain(
            children,
            left_thigh,
            left_shin,
            legs_mat.clone(),
            [0.0, 0.0, 15.0],
            [0.0, 0.0, -7.0],
            PlayerJoint::LeftThigh,
            PlayerJoint::LeftShin,
        );
    });
    // Simple shadow quad under the player.
    let shadow_tex: Handle<Image> = asset_server.load("textures/b_pl_shadow.png");
    let shadow_mat = materials.add(StandardMaterial {
        base_color_texture: Some(shadow_tex),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let shadow_mesh = meshes.add(make_shadow_mesh());
    parent.with_children(|p| {
        p.spawn((
            Mesh3d(shadow_mesh),
            MeshMaterial3d(shadow_mat),
            Transform::from_xyz(0.0, 0.06, 0.0),
        ));
    });

    // Camera.
    let cam_state = CameraRig::default();
    let eye = camera_eye(&state, &cam_state, ON_FOOT_CAMERA_DISTANCE);
    let target = camera_target(&state, &cam_state);
    commands.spawn((
        FollowCamera,
        Camera3d::default(),
        SpatialListener::default(),
        Tonemapping::None,
        Projection::Perspective(PerspectiveProjection {
            fov: 50.0f32.to_radians(),
            near: 1.0,
            far: 6000.0,
            ..default()
        }),
        DistanceFog {
            color: Color::srgb(160.0 / 255.0, 160.0 / 255.0, 165.0 / 255.0),
            falloff: FogFalloff::Linear {
                start: 1500.0,
                end: 3000.0,
            },
            ..default()
        },
        Transform::from_translation(gm_to_bevy(eye)).looking_at(gm_to_bevy(target), Vec3::Y),
    ));

    let _ = asset_root();
}

fn spawn_limb_chain(
    parent: &mut ChildSpawnerCommands,
    upper_mesh: Option<Handle<Mesh>>,
    lower_mesh: Option<Handle<Mesh>>,
    material: Handle<StandardMaterial>,
    upper_offset: [f32; 3],
    lower_offset: [f32; 3],
    upper_joint: PlayerJoint,
    lower_joint: PlayerJoint,
) {
    let (Some(upper_mesh), Some(lower_mesh)) = (upper_mesh, lower_mesh) else {
        return;
    };
    parent
        .spawn((
            PlayerLimb { joint: upper_joint },
            Transform::from_translation(gm_to_bevy(upper_offset)),
            GlobalTransform::default(),
            Visibility::default(),
        ))
        .with_children(|upper| {
            upper.spawn((Mesh3d(upper_mesh), MeshMaterial3d(material.clone())));
            let mut lower_joint_entity = upper.spawn((
                PlayerLimb { joint: lower_joint },
                Transform::from_translation(gm_to_bevy(lower_offset)),
                GlobalTransform::default(),
                Visibility::default(),
            ));
            if matches!(lower_joint, PlayerJoint::RightForearm) {
                lower_joint_entity.insert(PlayerWeaponSocket);
            }
            lower_joint_entity.with_children(|lower| {
                lower.spawn((Mesh3d(lower_mesh), MeshMaterial3d(material)));
            });
        });
}

pub(crate) fn update_player_animation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    mut animation: ResMut<PlayerAnimation>,
    mut limbs: Query<(&mut Transform, &PlayerLimb), Without<Player>>,
) {
    if driving.active.is_some() {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.05);
    let speed_per_room_step = player.vel.length() / ORIGINAL_ROOM_FPS;
    let moving = speed_per_room_step > 0.08;
    let running = moving && (keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight));
    if moving {
        let divisor = if running { 17.0 } else { 10.0 };
        animation.phase += speed_per_room_step / divisor * ORIGINAL_ROOM_FPS * dt;
    } else {
        animation.phase = 0.0;
    }

    let swing = animation.phase.sin();
    let mut target = [0.0; 8];
    if running {
        target = [
            swing * 50.0,
            swing * 40.0 - 38.0,
            -swing * 50.0,
            -swing * 40.0 - 38.0,
            -swing * 40.0,
            -swing * 25.0 + 25.0,
            swing * 40.0,
            swing * 25.0 + 25.0,
        ];
    } else if moving {
        target = [
            swing * 20.0 + 5.0,
            swing * 20.0 - 20.0,
            -swing * 20.0 + 5.0,
            -swing * 20.0 - 20.0,
            -swing * 25.0,
            -swing * 10.0 + 20.0,
            swing * 25.0,
            swing * 10.0 + 20.0,
        ];
    }
    if !player.on_ground {
        target = [40.0, -70.0, 0.0, -50.0, 10.0, 60.0, 55.0, 40.0];
    }

    // The GameMaker scripts ease each joint toward its target by at most five
    // degrees per 30 Hz room step. This keeps starts and stops from snapping.
    let joint_step = 5.0 * ORIGINAL_ROOM_FPS * dt;
    for (angle, goal) in animation.joints.iter_mut().zip(target) {
        *angle = approach_angle(*angle, goal, joint_step);
    }
    let right_foot_height = animation.joints[0].to_radians().cos() * 7.0
        + (animation.joints[0] + animation.joints[1])
            .to_radians()
            .cos()
            * 7.0;
    let left_foot_height = animation.joints[2].to_radians().cos() * 7.0
        + (animation.joints[2] + animation.joints[3])
            .to_radians()
            .cos()
            * 7.0;
    let target_waist = right_foot_height.max(left_foot_height);
    animation.waist = approach_angle(animation.waist, target_waist, 0.5 * ORIGINAL_ROOM_FPS * dt);
    let torso_target = if moving { -speed_per_room_step } else { 0.0 };
    animation.torso = approach_angle(animation.torso, torso_target, joint_step * 0.25);

    for (mut transform, limb) in &mut limbs {
        let (joint_index, extra_x_rotation) = match limb.joint {
            PlayerJoint::Torso => {
                transform.translation = gm_to_bevy([0.0, 0.0, animation.waist + 3.8]);
                transform.rotation = Quat::from_rotation_z(animation.torso.to_radians());
                continue;
            }
            PlayerJoint::RightThigh => {
                transform.translation = gm_to_bevy([0.0, 0.0, animation.waist + 1.0]);
                (0, 0.0)
            }
            PlayerJoint::RightShin => (1, 0.0),
            PlayerJoint::LeftThigh => {
                transform.translation = gm_to_bevy([0.0, 0.0, animation.waist + 1.0]);
                (2, 0.0)
            }
            PlayerJoint::LeftShin => (3, 0.0),
            PlayerJoint::RightUpperArm => (4, 0.0),
            PlayerJoint::RightForearm => (5, -animation.torso * 1.25),
            PlayerJoint::LeftUpperArm => (6, 0.0),
            PlayerJoint::LeftForearm => (7, animation.torso * 1.25),
        };
        let swing = Quat::from_rotation_z(animation.joints[joint_index].to_radians());
        transform.rotation = if extra_x_rotation.abs() > f32::EPSILON {
            Quat::from_rotation_x(extra_x_rotation.to_radians()) * swing
        } else {
            swing
        };
    }
}

fn approach_angle(current: f32, target: f32, max_step: f32) -> f32 {
    current + (target - current).clamp(-max_step, max_step)
}

fn make_shadow_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let s = 12.0;
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-s, 0.0, -s], [s, 0.0, -s], [s, 0.0, s], [-s, 0.0, s]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

fn camera_eye(state: &PlayerState, rig: &CameraRig, distance: f32) -> [f32; 3] {
    let d = rig.yaw.to_radians();
    let p = rig.pitch.to_radians();
    [
        state.x - d.cos() * distance,
        state.y + d.sin() * distance,
        state.z + 32.0 - p.sin() * distance,
    ]
}

fn camera_target(state: &PlayerState, rig: &CameraRig) -> [f32; 3] {
    let d = rig.yaw.to_radians();
    let p = rig.pitch.to_radians();
    [
        state.x + d.cos() * 128.0,
        state.y - d.sin() * 128.0,
        state.z + 32.0 + p.sin() * 128.0,
    ]
}

pub fn player_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mut rig: ResMut<CameraRig>,
    mut state: ResMut<PlayerState>,
    driving: Res<DrivingState>,
    collision: Res<CollisionWorld>,
    mut player: Query<&mut Transform, With<Player>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);

    // Camera rotation: hold right mouse button and drag, or use arrow keys.
    if mouse_buttons.pressed(MouseButton::Right) {
        rig.yaw -= mouse_motion.delta.x * 0.25;
        rig.pitch -= mouse_motion.delta.y * 0.25;
    }
    if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyQ) {
        rig.yaw += 90.0 * dt;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        rig.yaw -= 90.0 * dt;
    }
    if keys.pressed(KeyCode::ArrowUp) {
        rig.pitch += 60.0 * dt;
    }
    if keys.pressed(KeyCode::ArrowDown) {
        rig.pitch -= 60.0 * dt;
    }
    rig.pitch = rig.pitch.clamp(-60.0, 45.0);
    rig.yaw = rig.yaw.rem_euclid(360.0);

    if driving.active.is_some() {
        return;
    }

    let yaw = rig.yaw.to_radians();
    let forward = Vec2::new(yaw.cos(), -yaw.sin());
    let right = Vec2::new(yaw.sin(), yaw.cos());
    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        input += forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        input -= forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        input += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        input -= right;
    }
    let has_input = input.length_squared() > 0.0001;
    if has_input {
        input = input.normalize();
    }

    let running = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    // The original GameMaker project ran at 30 steps per second and capped walking
    // at 3 units per step (6 while running). Convert those speeds to Bevy's units/sec.
    let max_speed = if running { 6.0 } else { 3.0 } * ORIGINAL_ROOM_FPS;

    if has_input {
        // GameMaker's motion_add(..., 1) adds one unit of speed each room step.
        state.vel += input * ORIGINAL_ROOM_FPS * ORIGINAL_ROOM_FPS * dt;
    }
    let damping = if has_input { 0.97f32 } else { 0.80f32 };
    state.vel *= damping.powf(dt * ORIGINAL_ROOM_FPS);
    if state.vel.length() > max_speed {
        state.vel = state.vel.normalize() * max_speed;
    }
    if state.vel.length() < 0.02 {
        state.vel = Vec2::ZERO;
    }

    // Jumping.
    if keys.just_pressed(KeyCode::Space) && state.on_ground {
        state.vertical_vel = 7.0;
        state.on_ground = false;
    }
    if !state.on_ground {
        state.vertical_vel -= 25.0 * dt;
        state.z += state.vertical_vel * dt;
        if state.z <= 0.0 {
            state.z = 0.0;
            state.vertical_vel = 0.0;
            state.on_ground = true;
        }
    }

    if state.vel.length_squared() > 0.01 {
        state.dir = (-state.vel.y)
            .atan2(state.vel.x)
            .to_degrees()
            .rem_euclid(360.0);
    }

    // Move with simple circle-vs-collision checks.
    let dx = state.vel.x * dt;
    let dy = state.vel.y * dt;
    let radius = 5.0;
    if !blocked_at(&collision, state.x + dx, state.y + dy, radius) {
        state.x += dx;
        state.y += dy;
    } else if !blocked_at(&collision, state.x + dx, state.y, radius) {
        state.x += dx;
        state.vel.y = 0.0;
    } else if !blocked_at(&collision, state.x, state.y + dy, radius) {
        state.y += dy;
        state.vel.x = 0.0;
    } else {
        state.vel = Vec2::ZERO;
    }
    state.x = state.x.clamp(80.0, 12220.0);
    state.y = state.y.clamp(80.0, 9920.0);

    if let Ok(mut transform) = player.single_mut() {
        transform.translation = gm_to_bevy([state.x, state.y, state.z]);
        transform.rotation = Quat::from_rotation_y(state.dir.to_radians());
    }
}

pub(crate) fn blocked_at(collision: &CollisionWorld, x: f32, y: f32, radius: f32) -> bool {
    if collision.blocked(x, y) {
        return true;
    }
    for i in 0..8 {
        let a = i as f32 / 8.0 * PI * 2.0;
        if collision.blocked(x + a.cos() * radius, y + a.sin() * radius) {
            return true;
        }
    }
    false
}

pub fn camera_follow(
    state: Res<PlayerState>,
    rig: Res<CameraRig>,
    driving: Res<DrivingState>,
    mut camera: Query<&mut Transform, (With<FollowCamera>, Without<Player>)>,
) {
    let distance = if driving.active.is_some() {
        180.0
    } else {
        ON_FOOT_CAMERA_DISTANCE
    };
    let eye = camera_eye(&state, &rig, distance);
    let target = camera_target(&state, &rig);
    if let Ok(mut transform) = camera.single_mut() {
        transform.translation = gm_to_bevy(eye);
        transform.look_at(gm_to_bevy(target), Vec3::Y);
    }
}
