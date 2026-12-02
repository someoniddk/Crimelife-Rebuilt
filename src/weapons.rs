use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;

use crate::audio::{play_sound, GameSounds};
use crate::modelfmt::{build_parts_mesh, gm_to_bevy, ModelCache, Part};
use crate::npcs::Pedestrian;
use crate::player::{PlayerState, PlayerWeaponSocket};
use crate::vehicles::DrivingState;
use crate::world::CollisionWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeaponKind {
    Pistol = 1,
    Mk23 = 2,
    Shotgun = 3,
    Uzi = 4,
    Ak47 = 8,
    Rpg = 9,
}

impl WeaponKind {
    const ALL: [Self; 6] = [
        Self::Pistol,
        Self::Mk23,
        Self::Shotgun,
        Self::Uzi,
        Self::Ak47,
        Self::Rpg,
    ];

    fn id(self) -> usize {
        self as usize
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pistol => "Pistol",
            Self::Mk23 => "MK23",
            Self::Shotgun => "Shotgun",
            Self::Uzi => "Uzi",
            Self::Ak47 => "AK-47",
            Self::Rpg => "RPG-7",
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::Pistol => "guninhand",
            Self::Mk23 => "mk23inhand",
            Self::Shotgun => "shotguninhand",
            Self::Uzi => "uziinhand",
            Self::Ak47 => "ak47inhand",
            Self::Rpg => "rpg",
        }
    }

    fn texture_frame(self) -> usize {
        match self {
            Self::Pistol => 0,
            Self::Mk23 => 1,
            Self::Shotgun => 2,
            Self::Uzi => 3,
            Self::Ak47 => 7,
            Self::Rpg => 8,
        }
    }

    fn ammo_per_pickup(self) -> u16 {
        match self {
            Self::Pistol => 45,
            Self::Mk23 => 48,
            Self::Shotgun => 24,
            Self::Uzi | Self::Ak47 => 80,
            Self::Rpg => 8,
        }
    }

    fn fire_interval(self) -> f32 {
        match self {
            Self::Pistol => 0.34,
            Self::Mk23 => 0.40,
            Self::Shotgun => 0.78,
            Self::Uzi => 0.105,
            Self::Ak47 => 0.12,
            Self::Rpg => 1.1,
        }
    }

    fn damage(self) -> f32 {
        match self {
            Self::Pistol => 48.0,
            Self::Mk23 => 55.0,
            Self::Shotgun => 18.0,
            Self::Uzi => 22.0,
            Self::Ak47 => 28.0,
            Self::Rpg => 120.0,
        }
    }

    fn range(self) -> f32 {
        match self {
            Self::Shotgun => 250.0,
            Self::Pistol | Self::Mk23 => 480.0,
            Self::Uzi | Self::Ak47 => 620.0,
            Self::Rpg => 900.0,
        }
    }

    fn spread_degrees(self) -> f32 {
        match self {
            Self::Pistol => 2.0,
            Self::Mk23 => 1.5,
            Self::Shotgun => 14.0,
            Self::Uzi => 5.0,
            Self::Ak47 => 3.5,
            Self::Rpg => 0.7,
        }
    }

    fn pellets(self) -> usize {
        if self == Self::Shotgun {
            6
        } else {
            1
        }
    }

    fn automatic(self) -> bool {
        matches!(self, Self::Uzi | Self::Ak47)
    }
}

#[derive(Resource)]
pub(crate) struct WeaponState {
    selected: Option<WeaponKind>,
    ammo: [u16; 10],
    cooldown: f32,
    shot_counter: u32,
    notice: Option<(String, f32)>,
}

impl Default for WeaponState {
    fn default() -> Self {
        Self {
            selected: None,
            ammo: [0; 10],
            cooldown: 0.0,
            shot_counter: 0,
            notice: None,
        }
    }
}

#[derive(Component)]
pub(crate) struct WeaponPickup {
    kind: WeaponKind,
    phase: f32,
    base_height: f32,
}

#[derive(Component)]
pub(crate) struct HeldWeapon(WeaponKind);

#[derive(Component)]
pub(crate) struct WeaponHud;

const PICKUPS: &[(&str, WeaponKind)] = &[
    ("pick_gun", WeaponKind::Pistol),
    ("pick_mk23gun", WeaponKind::Mk23),
    ("pick_shotgun", WeaponKind::Shotgun),
    ("pick_uzi", WeaponKind::Uzi),
    ("pick_ak47", WeaponKind::Ak47),
    ("pick_ak47_2", WeaponKind::Ak47),
    ("pick_rpg", WeaponKind::Rpg),
];

pub(crate) fn setup_weapons(
    mut commands: Commands,
    cache: Res<ModelCache>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    weapon_socket: Query<Entity, With<PlayerWeaponSocket>>,
) {
    let mut models = Vec::new();
    for kind in WeaponKind::ALL {
        let Some(mesh) = build_weapon_mesh(&cache, &mut meshes, kind) else {
            warn!("missing weapon model {}", kind.model());
            continue;
        };
        let image = asset_server.load(format!(
            "textures/s_tex_weapons_{}.png",
            kind.texture_frame()
        ));
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(image),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Mask(0.25),
            perceptual_roughness: 1.0,
            ..default()
        });
        models.push((kind, mesh, material));
    }

    if let Ok(socket) = weapon_socket.single() {
        commands.entity(socket).with_children(|children| {
            for (kind, mesh, material) in &models {
                children.spawn((
                    HeldWeapon(*kind),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(gm_to_bevy([-0.04, 0.81, 0.05])),
                    Visibility::Hidden,
                ));
            }
        });
    }

    let room = include_str!("../assets/room399.tsv");
    for (index, line) in room.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            continue;
        }
        let Some((_, kind)) = PICKUPS.iter().find(|(name, _)| *name == fields[0]) else {
            continue;
        };
        let Some((_, mesh, material)) = models.iter().find(|(model_kind, _, _)| model_kind == kind)
        else {
            continue;
        };
        let x = fields[1].parse::<f32>().unwrap_or(0.0);
        let y = fields[2].parse::<f32>().unwrap_or(0.0);
        commands
            .spawn((
                WeaponPickup {
                    kind: *kind,
                    phase: index as f32 * 0.91,
                    base_height: 9.0,
                },
                Transform::from_translation(gm_to_bevy([x, y, 0.0])),
                Visibility::default(),
            ))
            .with_children(|children| {
                children.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(gm_to_bevy([0.0, 0.0, 1.0])),
                ));
            });
    }

    commands.spawn((
        WeaponHud,
        Text::new("WEAPON: NONE  |  1-4, 8-9 SELECT  |  WHEEL SWITCH  |  LMB FIRE"),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::srgb(0.93, 0.88, 0.72)),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(20.0),
            top: Val::Px(20.0),
            ..default()
        },
        ZIndex(10),
    ));
    commands.insert_resource(WeaponState::default());
}

fn build_weapon_mesh(
    cache: &ModelCache,
    meshes: &mut Assets<Mesh>,
    kind: WeaponKind,
) -> Option<Handle<Mesh>> {
    let part = Part {
        model: kind.model(),
        scale: [6.4, 6.4, 6.4],
        translation: [0.0, 0.0, 1.0],
        rot_y: if kind == WeaponKind::Rpg { 0.0 } else { 90.0 },
    };
    build_parts_mesh(cache, &[part]).map(|mesh| meshes.add(mesh))
}

pub(crate) fn update_weapons(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    collision: Res<CollisionWorld>,
    sounds: Res<GameSounds>,
    mut state: ResMut<WeaponState>,
    mut pickups: Query<(Entity, &Transform, &mut WeaponPickup)>,
    targets: Query<(Entity, &Transform), With<Pedestrian>>,
    mut target_states: Query<&mut Pedestrian>,
    mut hud: Query<&mut Text, With<WeaponHud>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    state.cooldown = (state.cooldown - dt).max(0.0);
    let wheel_steps: i32 = wheel.read().map(|event| event.y.round() as i32).sum();
    if let Some((_, remaining)) = &mut state.notice {
        *remaining = (*remaining - dt).max(0.0);
        if *remaining == 0.0 {
            state.notice = None;
        }
    }

    if driving.active.is_none() {
        for (entity, transform, mut pickup) in &mut pickups {
            let pickup_pos = Vec2::new(transform.translation.x, transform.translation.z);
            if pickup_pos.distance(Vec2::new(player.x, player.y)) <= 28.0 {
                let id = pickup.kind.id();
                state.ammo[id] = state.ammo[id].saturating_add(pickup.kind.ammo_per_pickup());
                state.selected = Some(pickup.kind);
                state.notice = None;
                play_sound(&mut commands, sounds.weapon_pickup.clone(), 0.8);
                commands.entity(entity).despawn();
                pickup.phase = -1.0;
            }
        }

        for kind in WeaponKind::ALL {
            let key = match kind {
                WeaponKind::Pistol => KeyCode::Digit1,
                WeaponKind::Mk23 => KeyCode::Digit2,
                WeaponKind::Shotgun => KeyCode::Digit3,
                WeaponKind::Uzi => KeyCode::Digit4,
                WeaponKind::Ak47 => KeyCode::Digit8,
                WeaponKind::Rpg => KeyCode::Digit9,
            };
            let numpad = match kind {
                WeaponKind::Pistol => KeyCode::Numpad1,
                WeaponKind::Mk23 => KeyCode::Numpad2,
                WeaponKind::Shotgun => KeyCode::Numpad3,
                WeaponKind::Uzi => KeyCode::Numpad4,
                WeaponKind::Ak47 => KeyCode::Numpad8,
                WeaponKind::Rpg => KeyCode::Numpad9,
            };
            if keys.just_pressed(key) || keys.just_pressed(numpad) {
                state.selected = Some(kind);
                state.notice = (state.ammo[kind.id()] == 0)
                    .then(|| (format!("{}: NO AMMO", kind.name()), 1.4));
            }
        }

        if wheel_steps != 0 {
            let owned: Vec<WeaponKind> = WeaponKind::ALL
                .into_iter()
                .filter(|kind| state.ammo[kind.id()] > 0)
                .collect();
            if !owned.is_empty() {
                let current = state
                    .selected
                    .and_then(|selected| owned.iter().position(|kind| *kind == selected));
                let start = current.unwrap_or(if wheel_steps > 0 { 0 } else { owned.len() - 1 });
                let direction = if wheel_steps > 0 { -1 } else { 1 };
                let next = (start as i32 + direction * wheel_steps.abs())
                    .rem_euclid(owned.len() as i32) as usize;
                state.selected = Some(owned[next]);
                state.notice = None;
            }
        }

        if let Some(kind) = state.selected {
            let firing = if kind.automatic() {
                mouse.pressed(MouseButton::Left)
            } else {
                mouse.just_pressed(MouseButton::Left)
            };
            if firing && state.ammo[kind.id()] == 0 {
                state.notice = Some(("OUT OF AMMO".to_string(), 1.2));
            } else if firing && state.cooldown <= 0.0 {
                fire_weapon(
                    kind,
                    &player,
                    &collision,
                    &mut state,
                    &targets,
                    &mut target_states,
                    &mut commands,
                    &sounds,
                );
            }
        }
    }

    if let Ok(mut text) = hud.single_mut() {
        let status = state.selected.map_or_else(
            || "WEAPON: NONE".to_string(),
            |kind| format!("WEAPON: {}  AMMO: {}", kind.name(), state.ammo[kind.id()]),
        );
        let notice = state
            .notice
            .as_ref()
            .map_or_else(String::new, |(text, _)| format!("  |  {text}"));
        *text = Text::new(format!(
            "{status}{notice}\n1-4, 8-9 SELECT  |  WHEEL SWITCH  |  LMB FIRE"
        ));
    }
}

fn fire_weapon(
    kind: WeaponKind,
    player: &PlayerState,
    collision: &CollisionWorld,
    state: &mut WeaponState,
    targets: &Query<(Entity, &Transform), With<Pedestrian>>,
    target_states: &mut Query<&mut Pedestrian>,
    commands: &mut Commands,
    sounds: &GameSounds,
) {
    state.cooldown = kind.fire_interval();
    state.ammo[kind.id()] -= 1;
    state.shot_counter = state.shot_counter.wrapping_add(1);

    let sound = match kind {
        WeaponKind::Shotgun => sounds.shotgun_fire.clone(),
        WeaponKind::Ak47 | WeaponKind::Uzi => sounds.rifle_fire.clone(),
        _ => sounds.pistol_fire.clone(),
    };
    play_sound(commands, sound, 0.72);

    let origin = Vec2::new(player.x, player.y);
    let base_angle = player.dir.to_radians();
    let pellets = kind.pellets();
    for pellet in 0..pellets {
        let spread_sample =
            ((state.shot_counter.wrapping_mul(37) + pellet as u32 * 67) % 1001) as f32 / 1000.0
                - 0.5;
        let angle = base_angle + spread_sample * kind.spread_degrees().to_radians();
        let direction = Vec2::new(angle.cos(), -angle.sin());
        let Some((target, distance)) =
            nearest_target(origin, direction, kind.range(), collision, targets)
        else {
            continue;
        };
        let force = match kind {
            WeaponKind::Shotgun | WeaponKind::Rpg => 34.0,
            _ => 18.0,
        };
        let distance_falloff = if kind == WeaponKind::Shotgun {
            (1.0 - distance / kind.range() * 0.55).max(0.45)
        } else {
            1.0
        };
        if let Ok(mut pedestrian) = target_states.get_mut(target) {
            let _ = pedestrian.apply_weapon_hit(direction, kind.damage() * distance_falloff, force);
        }
    }
}

fn nearest_target(
    origin: Vec2,
    direction: Vec2,
    range: f32,
    collision: &CollisionWorld,
    targets: &Query<(Entity, &Transform), With<Pedestrian>>,
) -> Option<(Entity, f32)> {
    let mut nearest: Option<(Entity, f32)> = None;
    for (entity, transform) in targets.iter() {
        let position = Vec2::new(transform.translation.x, transform.translation.z);
        let relative = position - origin;
        let along = relative.dot(direction);
        let across = relative.perp_dot(direction).abs();
        if !(12.0..=range).contains(&along) || across > 10.0 {
            continue;
        }
        if nearest.is_some_and(|(_, best)| best <= along) {
            continue;
        }
        let mut blocked = false;
        let mut distance = 24.0;
        while distance < along {
            let point = origin + direction * distance;
            if collision.blocked(point.x, point.y) {
                blocked = true;
                break;
            }
            distance += 24.0;
        }
        if !blocked {
            nearest = Some((entity, along));
        }
    }
    nearest
}

pub(crate) fn update_held_weapons(
    state: Res<WeaponState>,
    driving: Res<DrivingState>,
    mut weapons: Query<(&HeldWeapon, &mut Visibility)>,
) {
    for (weapon, mut visibility) in &mut weapons {
        *visibility = if driving.active.is_none() && state.selected == Some(weapon.0) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

pub(crate) fn animate_pickups(
    time: Res<Time>,
    mut pickups: Query<(&mut Transform, &mut WeaponPickup)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for (mut transform, mut pickup) in &mut pickups {
        if pickup.phase < 0.0 {
            continue;
        }
        pickup.phase += dt * 1.3;
        transform.translation.y = pickup.base_height + pickup.phase.sin() * 2.0;
        transform.rotation = Quat::from_rotation_y(pickup.phase * 0.75);
    }
}
