//! Glowing cylinders to step into, as in the original. Whoever needs one asks
//! for it again every step; those nobody asks for are gone.

use bevy::prelude::*;

use crate::heroes::Hero;
use crate::library::Library;
use crate::modelfmt::{build_mesh, gm_to_bevy};
use crate::player::PlayerState;
use crate::vehicles::DrivingState;

const RADIUS: f32 = 16.0;
const SIDES: u32 = 16;
/// How near the middle somebody must be, on foot and in a vehicle.
const REACH: f32 = 20.0;
const VEHICLE_REACH: f32 = 46.0;
/// The plates with letters: width and height, how high up, degrees per second.
const PLATE: f32 = 20.0;
const PLATE_HEIGHT: f32 = 30.0;
const PLATE_TURN: f32 = 120.0;

/// The plate that turns in a mission's marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letter {
    Friend(Hero),
    Bruno,
}

impl Letter {
    fn texture(self) -> &'static str {
        match self {
            Self::Friend(Hero::Franky) => "b_background1981",
            // Crimelife 3 has no E; this one is made of its F.
            Self::Friend(Hero::Eric) => "letter_e",
            Self::Bruno => "b_background1987",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glow {
    /// Doors and places to go to.
    Yellow,
    /// The same inside buildings, low enough to look over.
    Indoors,
    /// Missions, with the initial of who gives them.
    Purple(Letter),
    /// Races.
    Aqua,
    /// The garage that pays for stolen cars.
    Red,
}

impl Glow {
    pub fn colour(self) -> [u8; 3] {
        match self {
            Self::Yellow | Self::Indoors => [255, 255, 0],
            Self::Purple(_) => [190, 30, 190],
            Self::Aqua => [0, 255, 255],
            Self::Red => [255, 30, 30],
        }
    }
}

#[derive(Clone, Copy)]
pub struct Beacon {
    pub at: Vec2,
    pub glow: Glow,
    radius: f32,
    height: f32,
}

#[derive(Resource, Default)]
pub struct Beacons {
    list: Vec<Beacon>,
    /// Beacons of the last step, and whether the player stood in them.
    known: Vec<(Vec2, bool)>,
    fresh: Vec<(Vec2, bool)>,
    /// What the arrow on screen points at.
    pub target: Option<Vec2>,
    here: Vec2,
    in_vehicle: bool,
}

impl Beacons {
    fn begin(&mut self, here: Vec2, in_vehicle: bool) {
        self.known = std::mem::take(&mut self.fresh);
        self.list.clear();
        self.target = None;
        (self.here, self.in_vehicle) = (here, in_vehicle);
    }

    pub fn list(&self) -> &[Beacon] {
        &self.list
    }

    pub fn show(&mut self, at: Vec2, glow: Glow) {
        let (radius, height) = match glow {
            Glow::Indoors => (RADIUS, 9.0),
            Glow::Red => (RADIUS, 20.0),
            Glow::Aqua => (RADIUS * 2.0, 70.0),
            _ => (RADIUS, 40.0),
        };
        self.list.push(Beacon {
            at,
            glow,
            radius,
            height,
        });
    }

    /// Show a beacon; true in the step the player comes into it from outside.
    pub fn entered(&mut self, at: Vec2, glow: Glow) -> bool {
        self.show(at, glow);
        let reach = if self.in_vehicle { VEHICLE_REACH } else { REACH };
        let inside = at.distance(self.here) < reach;
        // One that appears around the player waits until they come back to it.
        let outside_before = self
            .known
            .iter()
            .any(|(spot, inside)| *spot == at && !inside);
        self.fresh.push((at, inside));
        inside && outside_before
    }

    /// Show where a mission leads; true while the player is there.
    pub fn reached(&mut self, at: Vec2, glow: Glow) -> bool {
        self.show(at, glow);
        self.target = Some(at);
        let reach = if self.in_vehicle { VEHICLE_REACH } else { REACH };
        at.distance(self.here) < reach
    }
}

pub fn begin_beacons(
    mut beacons: ResMut<Beacons>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
) {
    beacons.begin(player.position(), driving.active.is_some());
}

#[derive(Component)]
pub(crate) struct Cylinder;

fn cylinder() -> Mesh {
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for side in 0..=SIDES {
        let part = side as f32 / SIDES as f32;
        let way = Vec2::from_angle(part * std::f32::consts::TAU);
        positions.extend([[way.x, 1.0, way.y], [way.x, 0.0, way.y]]);
        uvs.extend([[part, 0.0], [part, 1.0]]);
    }
    for side in 0..SIDES {
        let first = side * 2;
        indices.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
    }
    build_mesh(positions, uvs, indices)
}

#[allow(clippy::type_complexity)]
pub fn draw_beacons(
    mut commands: Commands,
    mut library: Library,
    beacons: Res<Beacons>,
    mut mesh: Local<Option<Handle<Mesh>>>,
    mut pool: Query<
        (&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>),
        With<Cylinder>,
    >,
) {
    let mesh = mesh.get_or_insert_with(|| library.meshes.add(cylinder())).clone();
    let place = |beacon: &Beacon| {
        Transform::from_translation(gm_to_bevy([beacon.at.x, beacon.at.y, 0.5]))
            .with_scale(Vec3::new(beacon.radius, beacon.height, beacon.radius))
    };
    let mut wanted = beacons.list.iter();
    for (mut transform, mut visibility, mut material) in &mut pool {
        let Some(beacon) = wanted.next() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        transform.set_if_neq(place(beacon));
        let shine = library.shining("b_background1436", beacon.glow.colour());
        if material.0 != shine {
            material.0 = shine;
        }
    }
    for beacon in wanted {
        commands.spawn((
            Cylinder,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(library.shining("b_background1436", beacon.glow.colour())),
            place(beacon),
        ));
    }
}

#[derive(Component)]
pub(crate) struct Plate;

/// Letters that turn above the missions, as the original draws them.
pub fn draw_letters(
    mut commands: Commands,
    mut library: Library,
    time: Res<Time>,
    beacons: Res<Beacons>,
    mut plates: Query<
        (&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>),
        With<Plate>,
    >,
) {
    let turn = Quat::from_rotation_y((time.elapsed_secs() * PLATE_TURN).to_radians());
    let place = |at: Vec2| {
        Transform::from_translation(gm_to_bevy([at.x, at.y, PLATE_HEIGHT]))
            .with_rotation(turn)
            .with_scale(Vec3::splat(PLATE))
    };
    let mut wanted = beacons.list.iter().filter_map(|beacon| match beacon.glow {
        Glow::Purple(letter) => Some((beacon.at, letter)),
        _ => None,
    });
    for (mut transform, mut visibility, mut material) in &mut plates {
        let Some((at, letter)) = wanted.next() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        *transform = place(at);
        let picture = library.solid(letter.texture());
        if material.0 != picture {
            material.0 = picture;
        }
    }
    for (at, letter) in wanted {
        commands.spawn((
            Plate,
            Mesh3d(library.picture()),
            MeshMaterial3d(library.solid(letter.texture())),
            place(at),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOT: Vec2 = Vec2::new(100.0, 100.0);

    fn step(beacons: &mut Beacons, here: Vec2) -> bool {
        beacons.begin(here, false);
        beacons.entered(SPOT, Glow::Purple(Letter::Friend(Hero::Franky)))
    }

    #[test]
    fn beacons_work_once_for_everybody_who_comes_from_outside() {
        let mut beacons = Beacons::default();
        let away = Vec2::ZERO;
        assert!(!step(&mut beacons, SPOT), "appeared around the player");
        assert!(!step(&mut beacons, SPOT));
        assert!(!step(&mut beacons, away));
        assert!(step(&mut beacons, SPOT));
        assert!(!step(&mut beacons, SPOT), "only once");
        assert!(!step(&mut beacons, away));
        assert!(step(&mut beacons, SPOT));
    }
}
