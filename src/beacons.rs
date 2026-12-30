//! Glowing cylinders to step into, as in the original. Whoever needs one asks
//! for it again every step; those nobody asks for are gone.

use bevy::prelude::*;

use crate::heroes::Hero;
use crate::library::Library;
use crate::modelfmt::{build_mesh, gm_to_bevy};
use crate::paint::Paint;
use crate::player::PlayerState;
use crate::vehicles::DrivingState;
use crate::wardrobe::Wardrobe;

const RADIUS: f32 = 16.0;
const SIDES: u32 = 16;
/// How near the middle somebody must be, on foot and in a vehicle.
const REACH: f32 = 20.0;
const VEHICLE_REACH: f32 = 46.0;
/// The plates with letters: width and height, how high up, degrees per second.
const PLATE: f32 = 20.0;
const PLATE_HEIGHT: f32 = 30.0;
const PLATE_TURN: f32 = 120.0;
/// The sign of `BUYhouse1` and `BUYhouse2`: a wall 32 wide from 15 to 47 up,
/// turned 4 degrees a step like the letters.
const SIGN: f32 = 32.0;
const SIGN_HEIGHT: f32 = 31.0;
const SIGN_TEXTURE: &str = "b_forsale";
/// `Save_icon`: a floppy disk 16 wide at four fifths of its size, from 8 to
/// 20.8 up, its top row at the bottom. And the chequered flag in the marker of
/// a race, 28 wide and from 20 to 40 up.
const FLOPPY: (&str, Vec2, f32, bool) = ("b_background1468", Vec2::splat(12.8), 14.4, true);
const FLAG: (&str, Vec2, f32, bool) = ("b_background1983", Vec2::new(28.0, 20.0), 30.0, false);
/// Not in the original: Gang Mayhem has a skull, and the garage the car that
/// stands for it on the map.
const SKULL: (&str, Vec2, f32, bool) = ("mayhem_skull", Vec2::splat(20.0), 30.0, false);
const CAR: (&str, Vec2, f32, bool) = ("s_sprite6601_0", Vec2::splat(18.0), 26.0, false);
/// The glow of every beacon, light below and dark above.
const GLOW_TEXTURE: &str = "b_background1436";

/// The plate that turns in a mission's marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letter {
    Friend(Hero),
    Bruno,
}

impl Letter {
    fn texture(self) -> &'static str {
        match self {
            // Crimelife 3 has no E; this one is made of its F.
            Self::Friend(Hero::Eric) => "letter_e",
            // Nobody else has missions.
            Self::Friend(_) => "b_background1981",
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
    /// The same, where the game can be saved.
    Save,
    /// Missions, with the initial of who gives them.
    Purple(Letter),
    /// Where a race begins.
    Race,
    /// What a race leads past.
    Aqua,
    /// The garage that pays for stolen cars.
    Red,
    /// Gang Mayhem.
    Orange,
    /// A house that can be bought, with a sign that turns in it.
    ForSale,
}

impl Glow {
    pub fn colour(self) -> [u8; 3] {
        match self {
            Self::Yellow | Self::Indoors | Self::Save => [255, 255, 0],
            Self::Purple(_) => [190, 30, 190],
            Self::Aqua | Self::Race => [0, 255, 255],
            Self::Red => [255, 30, 30],
            Self::Orange => [255, 120, 0],
            Self::ForSale => [255, 255, 255],
        }
    }

    /// What turns in the middle: a picture, its size, how high up, and
    /// whether it is kept upside down as Game Maker's walls want it.
    fn plate(self) -> Option<(&'static str, Vec2, f32, bool)> {
        match self {
            Self::Purple(letter) => {
                Some((letter.texture(), Vec2::splat(PLATE), PLATE_HEIGHT, false))
            }
            Self::ForSale => Some((SIGN_TEXTURE, Vec2::splat(SIGN), SIGN_HEIGHT, true)),
            Self::Save => Some(FLOPPY),
            Self::Race => Some(FLAG),
            Self::Orange => Some(SKULL),
            Self::Red => Some(CAR),
            _ => None,
        }
    }

    /// The sign of a side mission on the maps.
    pub fn sign(self) -> Option<&'static str> {
        match self {
            Self::Race => Some("s_sprite6551_0"),
            Self::Red => Some("s_sprite6601_0"),
            Self::Orange => Some("mayhem_sign"),
            _ => None,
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
            Glow::Indoors | Glow::Save => (RADIUS, 9.0),
            Glow::Red => (RADIUS, 20.0),
            Glow::Aqua => (RADIUS * 2.0, 70.0),
            Glow::ForSale => (RADIUS, 50.0),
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

/// `d3d_draw_cylinder` puts the top row of the picture at the bottom.
fn cylinder() -> Mesh {
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for side in 0..=SIDES {
        let part = side as f32 / SIDES as f32;
        let way = Vec2::from_angle(part * std::f32::consts::TAU);
        positions.extend([[way.x, 1.0, way.y], [way.x, 0.0, way.y]]);
        uvs.extend([[part, 1.0], [part, 0.0]]);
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
    (beacons, wardrobe): (Res<Beacons>, Res<Wardrobe>),
    mut mesh: Local<Option<Handle<Mesh>>>,
    mut pool: Query<
        (&mut Transform, &mut Visibility, &mut MeshMaterial3d<Paint>),
        With<Cylinder>,
    >,
) {
    let mesh = mesh.get_or_insert_with(|| library.meshes.add(cylinder())).clone();
    let place = |beacon: &Beacon| {
        Transform::from_translation(gm_to_bevy([beacon.at.x, beacon.at.y, 0.5]))
            .with_scale(Vec3::new(beacon.radius, beacon.height, beacon.radius))
    };
    // The player stands in one of them to change clothes.
    let list = if wardrobe.open() { &[][..] } else { &beacons.list[..] };
    let mut wanted = list.iter();
    for (mut transform, mut visibility, mut material) in &mut pool {
        let Some(beacon) = wanted.next() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        transform.set_if_neq(place(beacon));
        let shine = library.shining(GLOW_TEXTURE, beacon.glow.colour());
        if material.0 != shine {
            material.0 = shine;
        }
    }
    for beacon in wanted {
        commands.spawn((
            Cylinder,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(library.shining(GLOW_TEXTURE, beacon.glow.colour())),
            place(beacon),
        ));
    }
}

#[derive(Component)]
pub(crate) struct Plate;

/// Letters that turn above the missions, signs in houses for sale and what else
/// `Glow::plate` has, as the original draws them.
pub fn draw_letters(
    mut commands: Commands,
    mut library: Library,
    time: Res<Time>,
    beacons: Res<Beacons>,
    mut plates: Query<
        (&mut Transform, &mut Visibility, &mut MeshMaterial3d<Paint>),
        With<Plate>,
    >,
) {
    let turn = Quat::from_rotation_y((time.elapsed_secs() * PLATE_TURN).to_radians());
    let place = |at: Vec2, (_, size, height, flipped): (&str, Vec2, f32, bool)| {
        let tall = if flipped { -size.y } else { size.y };
        Transform::from_translation(gm_to_bevy([at.x, at.y, height]))
            .with_rotation(turn)
            .with_scale(Vec3::new(size.x, tall, 1.0))
    };
    let mut wanted = beacons
        .list
        .iter()
        .filter_map(|beacon| Some((beacon.at, beacon.glow.plate()?)));
    for (mut transform, mut visibility, mut material) in &mut plates {
        let Some((at, plate)) = wanted.next() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        *transform = place(at, plate);
        let picture = library.solid(plate.0);
        if material.0 != picture {
            material.0 = picture;
        }
    }
    for (at, plate) in wanted {
        commands.spawn((
            Plate,
            Mesh3d(library.picture()),
            MeshMaterial3d(library.solid(plate.0)),
            place(at, plate),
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
    fn every_sign_has_its_picture() {
        use Glow::*;
        let textures = crate::modelfmt::asset_root().join("textures");
        for glow in [Save, Race, Red, Orange, ForSale, Purple(Letter::Bruno)] {
            let (name, size, height, _) = glow.plate().unwrap();
            assert!(image::open(textures.join(format!("{name}.png"))).is_ok(), "{name}");
            assert!(height - size.y / 2.0 > 5.0, "{glow:?} stands in the ground");
        }
        for name in [Race, Red, Orange].map(|glow| glow.sign().unwrap()) {
            assert!(image::open(textures.join(format!("{name}.png"))).is_ok(), "{name}");
        }
        assert!(Aqua.plate().is_none() && Aqua.sign().is_none(), "only where it begins");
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
