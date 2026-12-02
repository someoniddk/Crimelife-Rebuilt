use bevy::prelude::*;
use std::collections::HashMap;

use crate::modelfmt::{build_mesh, gm_to_bevy, ModelCache};
use crate::player::{blocked_at, CameraRig, Player, PlayerState, SPAWN_X, SPAWN_Y};
use crate::world::CollisionWorld;

const ENTER_DISTANCE: f32 = 76.0;
const STANDARD_WHEELS: [[f32; 3]; 4] = [
    [17.0, -28.0, 7.0],
    [-13.0, -28.0, 7.0],
    [17.0, 25.0, 7.0],
    [-13.0, 25.0, 7.0],
];
const LOWRIDER_WHEELS: [[f32; 3]; 4] = [
    [20.0, -28.0, 7.0],
    [-15.5, -28.0, 7.0],
    [18.0, 25.0, 7.0],
    [-14.0, 25.0, 7.0],
];
const H2_WHEELS: [[f32; 3]; 4] = [
    [19.0, -30.0, 9.0],
    [-13.0, -30.0, 9.0],
    [19.0, 28.0, 9.0],
    [-13.0, 28.0, 9.0],
];
const AMBULANCE_WHEELS: [[f32; 3]; 4] = [
    [17.0, -26.0, 7.0],
    [-12.0, -26.0, 7.0],
    [17.0, 28.0, 7.0],
    [-12.0, 28.0, 7.0],
];
const BIKE_WHEELS: [[f32; 3]; 4] = [
    [14.0, 0.0, 6.0],
    [-14.0, 0.0, 6.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
];
const NO_WHEELS: [[f32; 3]; 4] = [[0.0; 3]; 4];

#[derive(Clone, Copy)]
struct VehicleSpec {
    name: &'static str,
    model: &'static str,
    second_model: Option<&'static str>,
    texture: &'static str,
    scale: f32,
    model_rotation: f32,
    body_height: f32,
    wheel_model: Option<&'static str>,
    wheel_texture: Option<&'static str>,
    wheel_scale: f32,
    wheel_offsets: [[f32; 3]; 4],
    wheel_count: usize,
    collision_radius: f32,
    max_forward_speed: f32,
    max_reverse_speed: f32,
    acceleration: f32,
    braking: f32,
    turn_rate: f32,
}

const fn car(
    name: &'static str,
    model: &'static str,
    texture: &'static str,
    scale: f32,
    model_rotation: f32,
    body_height: f32,
    wheel_offsets: [[f32; 3]; 4],
    wheel_scale: f32,
    collision_radius: f32,
    max_forward_speed: f32,
    max_reverse_speed: f32,
    acceleration: f32,
    braking: f32,
    turn_rate: f32,
) -> VehicleSpec {
    VehicleSpec {
        name,
        model,
        second_model: None,
        texture,
        scale,
        model_rotation,
        body_height,
        wheel_model: Some("wheel"),
        wheel_texture: Some("s_tx_wheel_0"),
        wheel_scale,
        wheel_offsets,
        wheel_count: 4,
        collision_radius,
        max_forward_speed,
        max_reverse_speed,
        acceleration,
        braking,
        turn_rate,
    }
}

const fn bike(
    name: &'static str,
    model: &'static str,
    texture: &'static str,
    wheel_texture: &'static str,
    scale: f32,
    wheel_scale: f32,
    body_height: f32,
    max_forward_speed: f32,
    max_reverse_speed: f32,
    acceleration: f32,
    braking: f32,
    turn_rate: f32,
) -> VehicleSpec {
    VehicleSpec {
        name,
        model,
        second_model: None,
        texture,
        scale,
        model_rotation: 0.0,
        body_height,
        wheel_model: Some("bkwheel"),
        wheel_texture: Some(wheel_texture),
        wheel_scale,
        wheel_offsets: BIKE_WHEELS,
        wheel_count: 2,
        collision_radius: 10.0,
        max_forward_speed,
        max_reverse_speed,
        acceleration,
        braking,
        turn_rate,
    }
}

const MUSTANG: VehicleSpec = VehicleSpec {
    name: "Mustang",
    model: "mustng",
    second_model: None,
    texture: "s_tex_mustang_0",
    scale: 3.6,
    model_rotation: 0.0,
    body_height: 9.0,
    wheel_model: Some("wheel"),
    wheel_texture: Some("s_tx_wheel_0"),
    wheel_scale: 1.4,
    wheel_offsets: STANDARD_WHEELS,
    wheel_count: 4,
    collision_radius: 16.0,
    max_forward_speed: 150.0,
    max_reverse_speed: 42.0,
    acceleration: 62.0,
    braking: 100.0,
    turn_rate: 86.0,
};

const LOWRIDER: VehicleSpec = car(
    "Lowrider",
    "low",
    "s_tex_lowrider_0",
    11.0,
    0.0,
    8.0,
    LOWRIDER_WHEELS,
    1.4,
    15.0,
    112.0,
    34.0,
    50.0,
    88.0,
    80.0,
);
const GOLF: VehicleSpec = car(
    "Golf",
    "golf",
    "s_tex_golf_0",
    11.0,
    0.0,
    8.0,
    STANDARD_WHEELS,
    1.4,
    14.0,
    98.0,
    30.0,
    48.0,
    86.0,
    78.0,
);
const PROBE: VehicleSpec = car(
    "Probe",
    "probe",
    "s_tex_probe_0",
    3.6,
    0.0,
    9.0,
    STANDARD_WHEELS,
    1.4,
    16.0,
    138.0,
    38.0,
    58.0,
    100.0,
    84.0,
);
const MERCURY: VehicleSpec = car(
    "Mercury",
    "mercury",
    "s_tex_mercury_0",
    3.6,
    0.0,
    9.0,
    STANDARD_WHEELS,
    1.4,
    16.0,
    120.0,
    36.0,
    54.0,
    96.0,
    78.0,
);
const RAM: VehicleSpec = car(
    "Ram",
    "ram",
    "s_tex_ram_0",
    3.7,
    0.0,
    10.0,
    H2_WHEELS,
    1.8,
    20.0,
    100.0,
    32.0,
    42.0,
    105.0,
    60.0,
);
const FATHER_RAM: VehicleSpec = VehicleSpec {
    name: "Father's old Ram",
    texture: "s_tex_ram_2",
    ..RAM
};
const SMART: VehicleSpec = car(
    "Smart",
    "smart",
    "s_tex_smart_0",
    3.6,
    -90.0,
    8.0,
    STANDARD_WHEELS,
    1.4,
    12.0,
    108.0,
    30.0,
    52.0,
    90.0,
    82.0,
);
const H2: VehicleSpec = car(
    "H2",
    "h2",
    "s_tex_h2_0",
    3.6,
    -90.0,
    10.0,
    H2_WHEELS,
    1.8,
    21.0,
    118.0,
    34.0,
    48.0,
    108.0,
    60.0,
);
const VAN: VehicleSpec = car(
    "Van",
    "van",
    "s_tex_van_0",
    3.6,
    0.0,
    9.0,
    AMBULANCE_WHEELS,
    1.4,
    18.0,
    98.0,
    32.0,
    44.0,
    90.0,
    62.0,
);
const FIRE_TRUCK: VehicleSpec = car(
    "Fire truck",
    "frtruck",
    "s_tex_frtruck_0",
    11.0,
    0.0,
    10.0,
    AMBULANCE_WHEELS,
    1.8,
    28.0,
    88.0,
    28.0,
    34.0,
    85.0,
    52.0,
);
const AMBULANCE: VehicleSpec = car(
    "Ambulance",
    "ambul",
    "s_tex_ambul_0",
    3.6,
    0.0,
    9.0,
    AMBULANCE_WHEELS,
    1.4,
    20.0,
    112.0,
    32.0,
    42.0,
    92.0,
    60.0,
);
const CROSSBIKE: VehicleSpec = bike(
    "Cross bike",
    "crossbike",
    "s_tex_crossbike_0",
    "s_tx_crosswheel_0",
    6.5,
    6.0,
    12.0,
    132.0,
    22.0,
    70.0,
    125.0,
    112.0,
);
const STREET_BIKE: VehicleSpec = bike(
    "Street bike",
    "sbbike",
    "s_tex_sbbike_0",
    "s_tx_bikewheel_0",
    6.5,
    6.0,
    11.0,
    145.0,
    24.0,
    72.0,
    128.0,
    118.0,
);
const VESPA: VehicleSpec = VehicleSpec {
    name: "Vespa",
    model: "vespa",
    second_model: None,
    texture: "s_tex_vespa_0",
    scale: 6.5,
    model_rotation: 0.0,
    body_height: 7.0,
    wheel_model: Some("wheel"),
    wheel_texture: Some("s_tx_wheel_0"),
    wheel_scale: 0.9,
    wheel_offsets: [[12.0, -3.0, 3.0], [-12.0, -3.0, 3.0], [0.0; 3], [0.0; 3]],
    wheel_count: 2,
    collision_radius: 11.0,
    max_forward_speed: 92.0,
    max_reverse_speed: 18.0,
    acceleration: 52.0,
    braking: 110.0,
    turn_rate: 108.0,
};
const JETSKI: VehicleSpec = VehicleSpec {
    name: "Jet ski",
    model: "jetski",
    second_model: None,
    texture: "s_tex_jetski_0",
    scale: 6.5,
    model_rotation: 0.0,
    body_height: 5.0,
    wheel_model: None,
    wheel_texture: None,
    wheel_scale: 1.0,
    wheel_offsets: NO_WHEELS,
    wheel_count: 0,
    collision_radius: 12.0,
    max_forward_speed: 90.0,
    max_reverse_speed: 18.0,
    acceleration: 45.0,
    braking: 82.0,
    turn_rate: 68.0,
};

const TANK: VehicleSpec = VehicleSpec {
    name: "Tank",
    model: "tank1",
    second_model: Some("tank2"),
    texture: "s_tex_tank_0",
    scale: 4.0,
    model_rotation: 0.0,
    body_height: 25.0,
    wheel_model: None,
    wheel_texture: None,
    wheel_scale: 1.0,
    wheel_offsets: NO_WHEELS,
    wheel_count: 0,
    collision_radius: 42.0,
    max_forward_speed: 52.0,
    max_reverse_speed: 18.0,
    acceleration: 22.0,
    braking: 72.0,
    turn_rate: 36.0,
};

#[derive(Component)]
pub struct DrivableVehicle {
    name: &'static str,
    max_forward_speed: f32,
    max_reverse_speed: f32,
    acceleration: f32,
    braking: f32,
    turn_rate: f32,
    collision_radius: f32,
    enter_distance: f32,
}

#[derive(Component)]
pub(crate) struct VehicleDynamics {
    pub(crate) direction: f32,
    pub(crate) speed: f32,
}

#[derive(Resource, Default)]
pub struct DrivingState {
    pub(crate) active: Option<Entity>,
    nearby_name: Option<&'static str>,
    pub(crate) speed: f32,
    pub(crate) active_name: Option<&'static str>,
}

#[derive(Component)]
pub(crate) struct VehicleHud;

#[derive(Component)]
pub(crate) struct MiniMapImage;

#[derive(Clone, Copy)]
struct VehicleSpawn {
    object_name: &'static str,
    spec: VehicleSpec,
}

const TRAFFIC_GENERATORS: &[&str] = &["object7458", "object7459", "object7460", "object7461"];
const TRAFFIC_ROSTER: &[VehicleSpec] = &[
    MUSTANG,
    H2,
    GOLF,
    LOWRIDER,
    STREET_BIKE,
    VESPA,
    CROSSBIKE,
    PROBE,
    SMART,
    VAN,
    MERCURY,
    RAM,
];
const FIXED_VEHICLES: &[VehicleSpawn] = &[
    VehicleSpawn {
        object_name: "object7462crossbk",
        spec: CROSSBIKE,
    },
    VehicleSpawn {
        object_name: "object7471firetruck",
        spec: FIRE_TRUCK,
    },
    VehicleSpawn {
        object_name: "object7472ambul",
        spec: AMBULANCE,
    },
    VehicleSpawn {
        object_name: "object5580jetski",
        spec: JETSKI,
    },
];

pub fn setup_vehicles(
    mut commands: Commands,
    cache: Res<ModelCache>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut mesh_cache: HashMap<&'static str, Option<Handle<Mesh>>> = HashMap::new();
    let mut wheel_mesh_cache: HashMap<(&'static str, u32), Option<Handle<Mesh>>> = HashMap::new();
    let mut material_cache: HashMap<&'static str, Handle<StandardMaterial>> = HashMap::new();

    // Keep a starter car close, but out of the camera's immediate foreground.
    spawn_vehicle(
        &mut commands,
        &cache,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut mesh_cache,
        &mut wheel_mesh_cache,
        &mut material_cache,
        MUSTANG,
        SPAWN_X + 140.0,
        SPAWN_Y - 50.0,
        0.0,
    );

    let room = include_str!("../assets/room399.tsv");
    let mut spawned = 1;
    let mut traffic_count = 0;
    for line in room.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            continue;
        }
        let vehicle_spec = if TRAFFIC_GENERATORS.contains(&fields[0]) {
            let spec = TRAFFIC_ROSTER[traffic_count % TRAFFIC_ROSTER.len()];
            traffic_count += 1;
            Some(spec)
        } else {
            FIXED_VEHICLES
                .iter()
                .find(|spawn| spawn.object_name == fields[0])
                .map(|spawn| spawn.spec)
        };
        let Some(spec) = vehicle_spec else { continue };
        let (Ok(x), Ok(y)) = (fields[1].parse::<f32>(), fields[2].parse::<f32>()) else {
            continue;
        };
        let direction = if TRAFFIC_GENERATORS.contains(&fields[0]) {
            (traffic_count as f32 * 90.0).rem_euclid(360.0)
        } else {
            0.0
        };
        spawn_vehicle(
            &mut commands,
            &cache,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut mesh_cache,
            &mut wheel_mesh_cache,
            &mut material_cache,
            spec,
            x,
            y,
            direction,
        );
        spawned += 1;
    }

    // Mission 1 places the father's Dodge Ram at this exact GameMaker room location.
    spawn_vehicle(
        &mut commands,
        &cache,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut mesh_cache,
        &mut wheel_mesh_cache,
        &mut material_cache,
        FATHER_RAM,
        4816.0,
        4736.0,
        270.0,
    );
    spawned += 1;

    // The tank model is part of the supplied vehicle set. Park it at the far edge of town
    // near the weapon pickup so it is available for play without crowding the starting block.
    spawn_vehicle(
        &mut commands,
        &cache,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut mesh_cache,
        &mut wheel_mesh_cache,
        &mut material_cache,
        TANK,
        9744.0,
        1120.0,
        180.0,
    );

    info!("spawned {} driveable vehicles", spawned + 1);
}

fn spawn_vehicle(
    commands: &mut Commands,
    cache: &ModelCache,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    mesh_cache: &mut HashMap<&'static str, Option<Handle<Mesh>>>,
    wheel_mesh_cache: &mut HashMap<(&'static str, u32), Option<Handle<Mesh>>>,
    material_cache: &mut HashMap<&'static str, Handle<StandardMaterial>>,
    spec: VehicleSpec,
    x: f32,
    y: f32,
    direction: f32,
) {
    let Some(mesh) = mesh_cache
        .entry(spec.model)
        .or_insert_with(|| build_vehicle_mesh(cache, spec, spec.model, meshes))
        .clone()
    else {
        return;
    };
    let material = material_cache
        .entry(spec.texture)
        .or_insert_with(|| {
            let image = asset_server.load(format!("textures/{}.png", spec.texture));
            materials.add(StandardMaterial {
                base_color_texture: Some(image),
                unlit: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Mask(0.25),
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .clone();

    let extra_mesh = spec.second_model.and_then(|model| {
        mesh_cache
            .entry(model)
            .or_insert_with(|| build_vehicle_mesh(cache, spec, model, meshes))
            .clone()
    });

    let wheel_parts = match (spec.wheel_model, spec.wheel_texture) {
        (Some(model), Some(texture)) => {
            let key = (model, spec.wheel_scale.to_bits());
            let mesh = wheel_mesh_cache
                .entry(key)
                .or_insert_with(|| build_wheel_mesh(cache, model, spec.wheel_scale, meshes))
                .clone();
            let material = material_cache
                .entry(texture)
                .or_insert_with(|| {
                    let image = asset_server.load(format!("textures/{}.png", texture));
                    materials.add(StandardMaterial {
                        base_color_texture: Some(image),
                        unlit: true,
                        cull_mode: None,
                        alpha_mode: AlphaMode::Mask(0.25),
                        perceptual_roughness: 1.0,
                        ..default()
                    })
                })
                .clone();
            mesh.map(|mesh| (mesh, material))
        }
        _ => None,
    };

    let entity = commands
        .spawn((
            DrivableVehicle {
                name: spec.name,
                max_forward_speed: spec.max_forward_speed,
                max_reverse_speed: spec.max_reverse_speed,
                acceleration: spec.acceleration,
                braking: spec.braking,
                turn_rate: spec.turn_rate,
                collision_radius: spec.collision_radius,
                enter_distance: ENTER_DISTANCE,
            },
            VehicleDynamics {
                direction,
                speed: 0.0,
            },
            Transform::from_translation(gm_to_bevy([x, y, 0.0]))
                .with_rotation(Quat::from_rotation_y(direction.to_radians())),
            Visibility::default(),
        ))
        .id();
    commands.entity(entity).with_children(|children| {
        children.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone())));
        if let Some(mesh) = extra_mesh {
            children.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone())));
        }
        if let Some((wheel_mesh, wheel_material)) = wheel_parts {
            for offset in spec.wheel_offsets.iter().take(spec.wheel_count) {
                children.spawn((
                    Mesh3d(wheel_mesh.clone()),
                    MeshMaterial3d(wheel_material.clone()),
                    Transform::from_translation(gm_to_bevy(*offset)),
                ));
            }
        }
    });
}

fn build_vehicle_mesh(
    cache: &ModelCache,
    spec: VehicleSpec,
    model_name: &'static str,
    meshes: &mut Assets<Mesh>,
) -> Option<Handle<Mesh>> {
    let Some(model) = cache.models.get(model_name) else {
        warn!("missing vehicle model {}", model_name);
        return None;
    };
    if model.verts.is_empty() {
        warn!("vehicle model {} has no vertices", model_name);
        return None;
    }

    let (sin, cos) = spec.model_rotation.to_radians().sin_cos();
    let positions = model
        .verts
        .iter()
        .map(|vertex| {
            let x = vertex[0] * spec.scale;
            let y = vertex[1] * spec.scale;
            let z = vertex[2] * spec.scale + spec.body_height;
            gm_to_bevy([x * cos - y * sin, x * sin + y * cos, z]).to_array()
        })
        .collect();
    let mut indices = Vec::with_capacity(model.verts.len());
    for base in (0..model.verts.len() as u32).step_by(3) {
        if base + 2 < model.verts.len() as u32 {
            indices.extend([base, base + 1, base + 2]);
        }
    }

    Some(meshes.add(build_mesh(positions, model.uvs.clone(), indices)))
}

fn build_wheel_mesh(
    cache: &ModelCache,
    model_name: &'static str,
    scale: f32,
    meshes: &mut Assets<Mesh>,
) -> Option<Handle<Mesh>> {
    let Some(model) = cache.models.get(model_name) else {
        warn!("missing wheel model {}", model_name);
        return None;
    };
    let mut positions = Vec::with_capacity(model.verts.len());
    for vertex in &model.verts {
        let mut point = [vertex[0] * scale, vertex[1] * scale, vertex[2] * scale];
        point = rotate_x(point, 90.0);
        point = rotate_y(point, 180.0);
        point = rotate_z(point, 90.0);
        positions.push(gm_to_bevy(point).to_array());
    }
    let mut indices = Vec::with_capacity(model.verts.len());
    for base in (0..model.verts.len() as u32).step_by(3) {
        if base + 2 < model.verts.len() as u32 {
            indices.extend([base, base + 1, base + 2]);
        }
    }
    let uvs = if model.uvs.iter().all(|uv| uv[0] == 0.0 && uv[1] == 0.0) {
        model
            .verts
            .iter()
            .map(|vertex| {
                let radial_y = vertex[1] / 4.5;
                let radial_z = vertex[2] / 4.5;
                [0.34 + radial_y * 0.17, 0.66 + radial_z * 0.17]
            })
            .collect()
    } else {
        model.uvs.clone()
    };
    Some(meshes.add(build_mesh(positions, uvs, indices)))
}

fn rotate_x(point: [f32; 3], degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [
        point[0],
        point[1] * cos - point[2] * sin,
        point[1] * sin + point[2] * cos,
    ]
}

fn rotate_y(point: [f32; 3], degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [
        point[0] * cos + point[2] * sin,
        point[1],
        -point[0] * sin + point[2] * cos,
    ]
}

fn rotate_z(point: [f32; 3], degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [
        point[0] * cos - point[1] * sin,
        point[0] * sin + point[1] * cos,
        point[2],
    ]
}

pub fn setup_hud(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        VehicleHud,
        Text::new(
            "HEALTH 100      $0      ☆☆☆☆☆\nWASD MOVE   SHIFT RUN   SPACE JUMP   E ENTER VEHICLE",
        ),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.96, 0.80)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(24.0),
            bottom: Val::Px(20.0),
            ..default()
        },
        ZIndex(10),
    ));

    let map_texture = asset_server.load("textures/s_sprMinimap_0.png");
    let mut map_image = ImageNode::new(map_texture);
    map_image.rect = Some(Rect::new(0.0, 0.0, 110.0, 110.0));
    let map_panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(22.0),
                bottom: Val::Px(22.0),
                width: Val::Px(170.0),
                height: Val::Px(170.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.06, 0.08, 0.09)),
            ZIndex(10),
        ))
        .id();
    commands.entity(map_panel).with_children(|children| {
        children.spawn((
            MiniMapImage,
            map_image,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(5.0),
                top: Val::Px(5.0),
                width: Val::Px(160.0),
                height: Val::Px(160.0),
                ..default()
            },
        ));
        children.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(82.0),
                top: Val::Px(82.0),
                width: Val::Px(6.0),
                height: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.95, 0.95, 0.80)),
        ));
    });
    commands.insert_resource(DrivingState::default());
}

pub fn vehicle_control(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    collision: Res<CollisionWorld>,
    mut driving: ResMut<DrivingState>,
    mut player_state: ResMut<PlayerState>,
    mut camera_rig: ResMut<CameraRig>,
    mut vehicles: Query<(
        Entity,
        &mut Transform,
        &DrivableVehicle,
        &mut VehicleDynamics,
    )>,
    mut player_transform: Query<&mut Transform, (With<Player>, Without<DrivableVehicle>)>,
    mut player_visibility: Query<&mut Visibility, With<Player>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);

    if let Some(active) = driving.active {
        let Ok((_, mut transform, vehicle, mut dynamics)) = vehicles.get_mut(active) else {
            driving.active = None;
            driving.active_name = None;
            driving.speed = 0.0;
            return;
        };

        driving.nearby_name = None;
        if keys.just_pressed(KeyCode::KeyE) {
            let (sin, cos) = dynamics.direction.to_radians().sin_cos();
            let candidates = [
                (
                    transform.translation.x + sin * 28.0,
                    transform.translation.z - cos * 28.0,
                ),
                (
                    transform.translation.x - sin * 28.0,
                    transform.translation.z + cos * 28.0,
                ),
                (
                    transform.translation.x - cos * 38.0,
                    transform.translation.z - sin * 38.0,
                ),
            ];
            if let Some((x, y)) = candidates
                .into_iter()
                .find(|(x, y)| !blocked_at(&collision, *x, *y, 7.0))
            {
                player_state.x = x;
                player_state.y = y;
                player_state.z = 0.0;
                player_state.dir = dynamics.direction;
                player_state.vel = Vec2::ZERO;
                player_state.vertical_vel = 0.0;
                player_state.on_ground = true;
                if let Ok(mut player) = player_transform.single_mut() {
                    player.translation = gm_to_bevy([x, y, 0.0]);
                    player.rotation = Quat::from_rotation_y(dynamics.direction.to_radians());
                }
                if let Ok(mut visibility) = player_visibility.single_mut() {
                    *visibility = Visibility::Visible;
                }
                transform.translation.y = 0.0;
                driving.active = None;
                driving.active_name = None;
                driving.speed = 0.0;
                return;
            }
        }

        let throttle = keys.pressed(KeyCode::KeyW);
        let reverse = keys.pressed(KeyCode::KeyS);
        if throttle && !reverse {
            dynamics.speed += vehicle.acceleration * dt;
        } else if reverse && !throttle {
            if dynamics.speed > 0.0 {
                dynamics.speed = (dynamics.speed - vehicle.braking * dt).max(0.0);
            } else {
                dynamics.speed -= vehicle.acceleration * 0.75 * dt;
            }
        } else {
            dynamics.speed *= (-1.4 * dt).exp();
        }
        dynamics.speed = dynamics
            .speed
            .clamp(-vehicle.max_reverse_speed, vehicle.max_forward_speed);

        let steer = (if keys.pressed(KeyCode::KeyA) {
            1.0
        } else {
            0.0
        }) - (if keys.pressed(KeyCode::KeyD) {
            1.0
        } else {
            0.0
        });
        if steer != 0.0 && dynamics.speed.abs() > 0.5 {
            let speed_factor = (dynamics.speed.abs() / 18.0).clamp(0.24, 1.0);
            let reverse_factor = dynamics.speed.signum();
            dynamics.direction = (dynamics.direction
                + steer * vehicle.turn_rate * speed_factor * reverse_factor * dt)
                .rem_euclid(360.0);
        }

        if keys.pressed(KeyCode::Space) {
            dynamics.speed *= (-5.0 * dt).exp();
        }

        let angle = dynamics.direction.to_radians();
        let next_x = transform.translation.x + angle.cos() * dynamics.speed * dt;
        let next_y = transform.translation.z - angle.sin() * dynamics.speed * dt;
        if !blocked_at(&collision, next_x, next_y, vehicle.collision_radius) {
            transform.translation.x = next_x;
            transform.translation.z = next_y;
        } else {
            dynamics.speed *= -0.12;
        }
        transform.rotation = Quat::from_rotation_y(dynamics.direction.to_radians());

        player_state.x = transform.translation.x;
        player_state.y = transform.translation.z;
        player_state.z = 0.0;
        player_state.dir = dynamics.direction;
        player_state.vel = Vec2::new(angle.cos(), -angle.sin()) * dynamics.speed;
        driving.speed = dynamics.speed;
        driving.active_name = Some(vehicle.name);
        return;
    }

    driving.speed = 0.0;
    driving.active_name = None;
    let nearest = vehicles
        .iter_mut()
        .map(|(entity, transform, vehicle, _)| {
            let delta = Vec2::new(
                transform.translation.x - player_state.x,
                transform.translation.z - player_state.y,
            );
            (entity, vehicle.name, delta.length(), vehicle.enter_distance)
        })
        .filter(|(_, _, distance, limit)| *distance <= *limit)
        .min_by(|a, b| a.2.total_cmp(&b.2));

    if let Some((entity, name, _, _)) = nearest {
        driving.nearby_name = Some(name);
        if keys.just_pressed(KeyCode::KeyE) {
            if let Ok((_, mut transform, _, mut dynamics)) = vehicles.get_mut(entity) {
                dynamics.speed = 0.0;
                player_state.x = transform.translation.x;
                player_state.y = transform.translation.z;
                player_state.z = 0.0;
                player_state.dir = dynamics.direction;
                player_state.vel = Vec2::ZERO;
                player_state.vertical_vel = 0.0;
                player_state.on_ground = true;
                camera_rig.yaw = dynamics.direction;
                transform.translation.y = 0.0;
                if let Ok(mut player) = player_transform.single_mut() {
                    player.translation = gm_to_bevy([player_state.x, player_state.y, 0.0]);
                    player.rotation = Quat::from_rotation_y(dynamics.direction.to_radians());
                }
                if let Ok(mut visibility) = player_visibility.single_mut() {
                    *visibility = Visibility::Hidden;
                }
                driving.active = Some(entity);
                driving.active_name = Some(name);
                driving.nearby_name = None;
            }
        }
    } else {
        driving.nearby_name = None;
    }
}

pub fn update_hud(
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    mut hud: Query<&mut Text, With<VehicleHud>>,
    mut minimap: Query<&mut ImageNode, With<MiniMapImage>>,
) {
    let map_left = (player.x / 22.0 - 37.0).clamp(0.0, 456.0);
    let map_top = (player.y / 22.0 - 37.0).clamp(0.0, 352.0);
    if let Ok(mut image) = minimap.single_mut() {
        image.rect = Some(Rect::new(
            map_left,
            map_top,
            map_left + 110.0,
            map_top + 110.0,
        ));
    }

    let Ok(mut text) = hud.single_mut() else {
        return;
    };
    let message = if let Some(name) = driving.active_name {
        format!(
            "HEALTH 100      $0      ☆☆☆☆☆\n{}   {:03} KM/H\nW/S DRIVE   A/D STEER   SPACE BRAKE   H HORN   E EXIT",
            name.to_ascii_uppercase(),
            (driving.speed.abs() * 1.8).round() as u32,
        )
    } else if let Some(name) = driving.nearby_name {
        format!(
            "HEALTH 100      $0      ☆☆☆☆☆\nWASD MOVE   SHIFT RUN   SPACE JUMP\nE ENTER {}",
            name.to_ascii_uppercase(),
        )
    } else {
        "HEALTH 100      $0      ☆☆☆☆☆\nWASD MOVE   SHIFT RUN   SPACE JUMP   E ENTER VEHICLE"
            .to_string()
    };
    **text = message;
}
