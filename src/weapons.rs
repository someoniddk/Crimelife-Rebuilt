//! Guns: lying about, in the player's hands, and what comes out of them.

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;

use crate::backup::Backup;
use crate::companions::Companion;
use crate::audio::{GameAudio, Sfx};
use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::effects::Effect;
use crate::flames::Spray;
use crate::actors::Actor;
use crate::grapple::Grapple;
use crate::heroes::{Hero, TORSO};
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::gore::Hit;
use crate::npcs::{Cause, Crew, Harm, NewPed, Ped};
use crate::pad::Pad;
use crate::physics::{direction_vector, vector_direction};
use crate::player::{CameraRig, Head, PlayerBody, PlayerState};
use crate::rig::{BodyPart, BODY_HEIGHT, STANDING_WAIST};
use crate::steps::{Presses, Stepped};
use crate::thrown::Throw;
use crate::vehicles::{way_out, Driver, DrivingState, Vehicle};
use crate::world::{room_objects, CollisionWorld};

const SCALE: f32 = 6.4;
/// The arms stay up this long after a shot, `shooting`.
const SHOOTING_STEPS: u32 = 6;
const PICKUP_REACH: f32 = 22.0;
/// What a flamethrower holds, and what Weapon-Nation sells with one.
pub const FUEL: u16 = 300;
/// `object2683` leaves at 8, and half as fast again as the player runs.
const FLAME_SPEED: f32 = 8.0;

/// Steps between two shells of the tank: `shotdel` goes from 29 down to -1.
const CANNON_STEPS: u32 = 30;
/// `shot_tank` flies level at this height, at 28 and the speed of the tank.
const SHELL_HEIGHT: f32 = 23.0;
const SHELL_RANGE: f32 = 999.0;
/// From the middle of a tank to the end of its barrel.
const BARREL: f32 = 95.0;
/// Shells of the army, compared to the player's. A car survives the first.
const ARMY_POWER: f32 = 0.6;
/// Another tank takes this much from a direct hit, and nothing from the blast.
const ARMY_DENT: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponKind {
    Pistol = 1,
    Mk23 = 2,
    Shotgun = 3,
    Uzi = 4,
    Grenade = 5,
    Grappler = 6,
    Molotov = 7,
    Ak47 = 8,
    Rpg = 9,
    Sniper = 10,
    /// Crimelife 2's weapon 8, made by `tools/crimelife2/make_flamethrower.py`.
    Flamethrower = 11,
}

/// Weapon numbers of the original, 0 being the empty hand, and Crimelife 2's
/// flamethrower after them.
pub const KINDS: usize = 12;

impl WeaponKind {
    /// Enough to make anybody take cover.
    pub fn blows_up(self) -> bool {
        matches!(self, Self::Rpg | Self::Grenade)
    }

    pub(crate) const ALL: [Self; 11] = [
        Self::Pistol,
        Self::Mk23,
        Self::Shotgun,
        Self::Uzi,
        Self::Grenade,
        Self::Grappler,
        Self::Molotov,
        Self::Ak47,
        Self::Rpg,
        Self::Sniper,
        Self::Flamethrower,
    ];

    pub fn id(self) -> usize {
        self as usize
    }

    /// Its picture in the corner of the screen and in the dealer's list.
    pub fn icon(self) -> String {
        match self {
            Self::Flamethrower => "hud_flamethrower".into(),
            _ => format!("s_HUD_Weapons_{}", self.id()),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pistol => "PISTOL",
            Self::Mk23 => "MK23",
            Self::Shotgun => "SHOTGUN",
            Self::Uzi => "UZI",
            Self::Grenade => "GRENADES",
            Self::Grappler => "GRAPPLING HOOK",
            Self::Molotov => "MOLOTOVS",
            Self::Ak47 => "AK-47",
            Self::Rpg => "RPG-7",
            Self::Sniper => "SNIPER RIFLE",
            Self::Flamethrower => "FLAMETHROWER",
        }
    }

    /// What friends of the player can use beside them: nothing that explodes or
    /// burns everybody around.
    pub fn for_friends(self) -> bool {
        matches!(
            self,
            Self::Pistol | Self::Mk23 | Self::Shotgun | Self::Uzi | Self::Ak47 | Self::Sniper
        )
    }

    fn action(self) -> Action {
        match self {
            Self::Pistol => Action::Pistol,
            Self::Mk23 => Action::Mk23,
            Self::Shotgun => Action::Shotgun,
            Self::Uzi => Action::Uzi,
            Self::Grenade => Action::Grenade,
            Self::Grappler => Action::Grappler,
            Self::Molotov => Action::Molotov,
            Self::Ak47 => Action::Ak47,
            Self::Rpg => Action::Rpg,
            Self::Sniper => Action::Sniper,
            Self::Flamethrower => Action::Flamethrower,
        }
    }

    /// The gun alone, as it lies on the ground or hangs from the hand.
    pub fn model(self) -> &'static str {
        match self {
            Self::Pistol | Self::Grappler => "guninhand",
            Self::Mk23 => "mk23inhand",
            Self::Shotgun => "shotguninhand",
            Self::Uzi => "uziinhand",
            Self::Grenade => "grenadeinhand",
            Self::Molotov => "molotovinhand",
            Self::Sniper => "sniperinhand",
            Self::Ak47 => "ak47inhand",
            Self::Rpg => "rpg",
            Self::Flamethrower => "cl2_flamethrower",
        }
    }

    /// The gun where the aiming arms hold it.
    pub fn aimed_model(self) -> &'static str {
        match self {
            Self::Pistol | Self::Grappler => "gunaiming",
            Self::Mk23 => "mk23aiming",
            Self::Shotgun => "shotgunaiming",
            Self::Uzi => "uziaiming",
            Self::Grenade => "grenadeaiming",
            Self::Molotov => "molotovaiming",
            Self::Sniper => "sniperaiming",
            Self::Ak47 => "ak47aiming",
            Self::Rpg => "rpgaiming",
            Self::Flamethrower => "cl2_flamethroweraiming",
        }
    }

    /// Upper body with both arms on the gun.
    pub fn aiming_body(self) -> &'static [&'static str] {
        match self {
            Self::Pistol | Self::Mk23 | Self::Uzi | Self::Grappler => &[
                "pltargeting0",
                "pltargeting1",
                "pltargeting2",
                "pltargeting3",
            ],
            Self::Grenade | Self::Molotov => &[
                "pltargetinggrenade0",
                "pltargetinggrenade1",
                "pltargetinggrenade2",
                "pltargetinggrenade3",
            ],
            Self::Shotgun | Self::Ak47 | Self::Sniper | Self::Flamethrower => &[
                "pltargetingshotgun0",
                "pltargetingshotgun1",
                "pltargetingshotgun2",
                "pltargetingshotgun3",
            ],
            Self::Rpg => &["pltargetingrpg0", "pltargetingrpg1", "eric_aim_rocket_arms"],
        }
    }

    /// Where the head of that body is, compared to a standing player. Measured
    /// from the corners both models have in common.
    pub fn aiming_head(self) -> Transform {
        match self {
            Self::Pistol | Self::Mk23 | Self::Uzi | Self::Grappler => {
                Transform::from_xyz(0.0, -0.009 * SCALE, -0.145 * SCALE)
                    .with_rotation(Quat::from_rotation_x(4.9f32.to_radians()))
            }
            _ => Transform::default(),
        }
    }

    /// The same for Franky, in one piece.
    pub fn franky_s_body(self) -> &'static str {
        match self {
            Self::Pistol | Self::Mk23 | Self::Uzi | Self::Grappler => "fk_aim_pistol",
            Self::Grenade | Self::Molotov => "fk_aim_throw",
            Self::Shotgun | Self::Ak47 | Self::Sniper | Self::Flamethrower => "fk_aim_long",
            Self::Rpg => "fk_aim_rocket",
        }
    }

    /// Needs both hands all the time.
    pub fn two_handed(self) -> bool {
        matches!(
            self,
            Self::Shotgun | Self::Ak47 | Self::Rpg | Self::Sniper | Self::Flamethrower
        )
    }

    /// Sideways place of the gun in the hand, in model units.
    pub fn grip(self) -> f32 {
        match self {
            Self::Mk23 => 0.68,
            Self::Uzi => 0.77,
            Self::Grenade | Self::Molotov => 0.7,
            _ => 0.81,
        }
    }

    /// End of the barrel of the aimed model, in model units.
    fn muzzle(self) -> Vec3 {
        match self {
            Self::Pistol | Self::Uzi | Self::Grappler => Vec3::new(2.7, 0.72, 1.05),
            Self::Mk23 => Vec3::new(3.4, 0.72, 1.05),
            Self::Shotgun | Self::Ak47 => Vec3::new(3.1, 0.36, 0.6),
            Self::Rpg => Vec3::new(3.3, 0.46, 1.45),
            Self::Sniper => Vec3::new(4.1, 0.36, 0.7),
            Self::Grenade => Vec3::new(0.48, 0.97, 2.36),
            Self::Molotov => Vec3::new(0.74, 1.1, 2.15),
            // The nozzle, as `make_flamethrower.py` finds it, 0.1 further on.
            Self::Flamethrower => Vec3::new(2.87, 0.45, 0.7),
        }
    }

    pub fn texture(self) -> &'static str {
        match self {
            Self::Pistol | Self::Grappler => "s_tex_weapons_0",
            Self::Mk23 => "s_tex_weapons_1",
            Self::Shotgun => "s_tex_weapons_2",
            Self::Uzi => "s_tex_weapons_3",
            Self::Grenade => "s_tex_weapons_4",
            Self::Molotov => "s_tex_weapons_6",
            Self::Sniper => "s_tex_weapons_9",
            Self::Ak47 => "s_tex_weapons_7",
            Self::Rpg => "s_tex_weapons_8",
            Self::Flamethrower => "cl2_s208_8",
        }
    }

    pub fn ammo_per_pickup(self) -> u16 {
        match self {
            Self::Pistol => 45,
            Self::Mk23 => 48,
            Self::Shotgun => 24,
            Self::Uzi | Self::Ak47 => 80,
            Self::Grenade | Self::Molotov => 6,
            Self::Grappler => 1,
            Self::Sniper => 20,
            Self::Rpg => 8,
            Self::Flamethrower => FUEL,
        }
    }

    /// Steps before it can fire again, `canshoot`.
    fn reload_steps(self) -> u32 {
        match self {
            Self::Pistol | Self::Mk23 => 2,
            Self::Shotgun => 26,
            Self::Uzi | Self::Ak47 => 4,
            Self::Rpg => 21,
            Self::Grenade | Self::Grappler | Self::Molotov => 11,
            Self::Sniper => 41,
            // `canshoot` above 1: a flame every other step.
            Self::Flamethrower => 2,
        }
    }

    fn automatic(self) -> bool {
        matches!(self, Self::Uzi | Self::Ak47 | Self::Flamethrower)
    }

    /// Degrees the view jumps with each shot.
    pub fn recoil(self) -> f32 {
        match self {
            Self::Uzi | Self::Ak47 => 0.25,
            Self::Pistol | Self::Mk23 => 0.5,
            Self::Shotgun | Self::Rpg | Self::Sniper => 1.8,
            Self::Grenade | Self::Grappler | Self::Molotov | Self::Flamethrower => 0.0,
        }
    }

    /// Nothing is heard when something is thrown, nor, in Crimelife 2, from
    /// the flamethrower.
    fn sound(self) -> Option<Sfx> {
        Some(match self {
            Self::Grenade | Self::Molotov | Self::Flamethrower => return None,
            Self::Grappler => Sfx::Grapple,
            Self::Sniper => Sfx::SniperFire,
            Self::Pistol => Sfx::PistolFire,
            Self::Mk23 => Sfx::Mk23Fire,
            Self::Shotgun => Sfx::ShotgunFire,
            Self::Uzi => Sfx::UziFire,
            Self::Ak47 => Sfx::Ak47Fire,
            Self::Rpg => Sfx::RpgFire,
        })
    }
}

#[derive(Resource)]
pub struct WeaponState {
    pub selected: Option<WeaponKind>,
    ammo: [u16; KINDS],
    reload: u32,
    /// Steps the arms still stay up after the last shot.
    shooting: u32,
    /// The right mouse button is held with a gun in hand.
    targeting: bool,
    /// 1 right after a shot, back to 0 within a few steps.
    kick: f32,
    /// Steps until the tank can fire again.
    cannon: u32,
    /// What the player has fired in this step, for `companions.rs`.
    pub fired: Option<WeaponKind>,
    /// How a real hand throws what is in it, in pixels per step.
    pub swing: Option<Vec3>,
}

impl Default for WeaponState {
    fn default() -> Self {
        let mut ammo = [0; KINDS];
        // `global.grappler` is 1 from the start, and the hook always returns.
        ammo[WeaponKind::Grappler.id()] = 1;
        Self {
            selected: None,
            ammo,
            reload: 0,
            shooting: 0,
            targeting: false,
            kick: 0.0,
            cannon: 0,
            fired: None,
            swing: None,
        }
    }
}

impl WeaponState {
    pub fn ammo(&self) -> &[u16] {
        &self.ammo
    }

    pub fn restore(&mut self, ammo: &[u16]) {
        *self = Self::default();
        for (mine, saved) in self.ammo.iter_mut().zip(ammo) {
            *mine = (*mine).max(*saved);
        }
    }

    /// What a shop hands over.
    pub fn buy(&mut self, kind: WeaponKind, ammo: u16) {
        let mine = &mut self.ammo[kind.id()];
        *mine = mine.saturating_add(ammo);
    }

    /// Half of the ammunition for a friend, but as much as lies on the ground
    /// with a gun if there is that much.
    pub fn hand_over(&mut self, kind: WeaponKind, ammo: u16) -> u16 {
        let given = (ammo / 2).max(kind.ammo_per_pickup()).min(ammo);
        self.ammo[kind.id()] = ammo - given;
        if given == ammo {
            self.put_away();
        }
        given
    }

    pub fn put_away(&mut self) {
        self.selected = None;
        self.targeting = false;
        self.shooting = 0;
    }

    /// A loaded gun is pointed at whatever is in the middle of the screen. The
    /// hook and what is thrown scare nobody.
    pub fn threatening(&self) -> bool {
        self.targeting
            && self.selected.is_some_and(|kind| {
                let harmless = matches!(
                    kind,
                    WeaponKind::Grappler | WeaponKind::Grenade | WeaponKind::Molotov
                );
                !harmless && self.has(kind)
            })
    }

    /// Looking through the telescope of the rifle.
    pub fn scoped(&self) -> bool {
        self.targeting && self.selected == Some(WeaponKind::Sniper)
    }

    /// The player faces where the camera looks.
    pub fn aiming(&self) -> bool {
        self.targeting || self.shooting > 0
    }

    /// The camera looks over the shoulder.
    pub fn sighting(&self) -> bool {
        self.targeting
    }

    pub fn loaded(&self) -> Option<(WeaponKind, u16)> {
        self.selected.map(|kind| (kind, self.ammo[kind.id()]))
    }

    /// The trainer's gift: every weapon, with ammo for five pickups.
    pub fn arm_fully(&mut self) {
        for kind in WeaponKind::ALL {
            let full = kind.ammo_per_pickup().saturating_mul(5).max(1);
            let ammo = &mut self.ammo[kind.id()];
            *ammo = (*ammo).max(full);
        }
    }

    /// At least as much as lies on the ground with one.
    pub fn top_up(&mut self, kind: WeaponKind) {
        let ammo = &mut self.ammo[kind.id()];
        *ammo = (*ammo).max(kind.ammo_per_pickup());
    }

    /// A gun from the ground. One that is new is drawn at once; for one the
    /// player has already there is only more ammo, and what is in hand stays.
    pub fn take(&mut self, kind: WeaponKind) {
        let new = !self.has(kind);
        let ammo = &mut self.ammo[kind.id()];
        *ammo = ammo.saturating_add(kind.ammo_per_pickup());
        if new {
            self.selected = Some(kind);
        }
    }

    /// 1 right after a shot.
    #[cfg(feature = "vr")]
    pub fn kick(&self) -> f32 {
        self.kick
    }

    pub fn has(&self, kind: WeaponKind) -> bool {
        self.ammo[kind.id()] > 0
    }
}

/// Whoever stands this close to a car can shoot over it, if it is no higher.
const LEANS: f32 = 14.0;
const LEANS_OVER: f32 = 32.0;
/// A rocket that comes this close makes them jump aside.
const BLAST_NEAR: f32 = 60.0;
/// Bullets that pass this close make people feel shot at.
const NEAR_MISS: f32 = 20.0;

/// Somebody pulls a trigger. Room coordinates.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub from: Vec3,
    way: Vec3,
    speed: f32,
    range: f32,
    load: Load,
    shooter: Option<Entity>,
    /// What the West Gang fires sounds like the gun it comes from.
    gun: Option<WeaponKind>,
    /// Where somebody stands who shoots over the car right in front of them.
    leans: Option<Vec2>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Load {
    Bullet,
    /// Of the AK: tears limbs off.
    Rifle,
    Shell,
    Rocket,
    /// From a tank.
    Cannonball,
    /// From the police or a gang; takes this much health.
    Law(f32),
}

impl Shot {
    pub const SHELL_SPEED: f32 = 28.0;

    pub fn by_player(&self) -> bool {
        self.shooter.is_none()
    }

    /// What the player's tank fires, from where it stands towards `direction`.
    fn by_tank(position: Vec2, speed: f32, direction: f32) -> Self {
        Self {
            from: position.extend(SHELL_HEIGHT),
            way: direction_vector(direction).extend(0.0),
            speed: Self::SHELL_SPEED + speed,
            range: SHELL_RANGE,
            load: Load::Cannonball,
            shooter: None,
            gun: None,
            leans: None,
        }
    }

    /// What the army fires at the ground where the player is, at height `z`.
    pub fn by_army(tank: Entity, position: Vec2, target: Vec2, z: f32, distance: f32) -> Self {
        let way = (target - position).normalize_or(Vec2::X);
        let from = (position + way * BARREL.min(distance * 0.8)).extend(SHELL_HEIGHT);
        Self {
            from,
            way: (target.extend(z + 4.0) - from).normalize_or(Vec3::X),
            speed: Self::SHELL_SPEED,
            range: SHELL_RANGE,
            load: Load::Cannonball,
            shooter: Some(tank),
            gun: None,
            leans: None,
        }
    }

    /// What it does to whom it hits at a place.
    fn harms(&self, target: Entity, at: Vec3) -> Harm {
        let (cause, push) = match self.load {
            Load::Shell => (Cause::Shotgun, 4.0),
            _ => (Cause::Bullet, 0.0),
        };
        let tears = matches!(self.load, Load::Shell | Load::Rifle);
        Harm {
            target,
            cause,
            push: self.way.truncate().normalize_or_zero() * push,
            by_player: self.by_player(),
            hit: Some(Hit { at, way: self.way, tears }),
        }
    }

    /// Passes over a car right beside whoever fires from their feet at `goal`,
    /// unless it is too high.
    pub fn leaning_on(mut self, feet: Vec2, goal: Vec3, cars: &[&Vehicle]) -> Self {
        let muzzle = self.from.truncate();
        let top = cars
            .iter()
            .filter(|car| car.covers(feet, LEANS))
            .flat_map(|car| {
                let way = self.way.truncate();
                (0..8).map(move |step| muzzle + way * step as f32 * 6.0).map(|at| if car.covers(at, 0.0) { car.top(at) } else { 0.0 })
            })
            .fold(0.0, f32::max);
        if top > 0.0 && top <= LEANS_OVER {
            // The gun is held over the roof.
            self.from.z = self.from.z.max(top + 1.0);
            self.way = (goal - self.from).normalize_or(self.way);
        }
        self.leans = Some(feet);
        self
    }

    /// Whether the shot flies on over a vehicle.
    fn passes_over(&self, vehicle: &Vehicle, at: Vec2) -> bool {
        !vehicle.driven_by_player()
            && self.leans.is_some_and(|feet| {
                // On its roof, or beside it.
                vehicle.covers(feet, LEANS) && (vehicle.top(at) <= LEANS_OVER || self.from.z > vehicle.top(feet))
            })
    }

    #[cfg(test)]
    pub fn rocket_for_tests(from: Vec2, way: Vec2) -> Self {
        let shot = Self::by_tank(from, 0.0, crate::physics::vector_direction(way));
        Self { load: Load::Rocket, ..shot }
    }

    /// Which way it goes.
    pub fn towards(&self) -> Vec2 {
        self.way.truncate().normalize_or(Vec2::X)
    }

    /// Whether what blows up goes off or passes near somebody.
    pub fn comes_near(&self, position: Vec2) -> bool {
        let offset = position - self.from.truncate();
        (0.0..self.range.min(700.0)).contains(&offset.dot(self.towards()))
            && offset.perp_dot(self.towards()).abs() < BLAST_NEAR
    }

    pub fn explodes(&self) -> bool {
        matches!(self.load, Load::Rocket | Load::Cannonball)
    }

    pub fn by_enemy(
        shooter: Entity,
        crew: Option<Crew>,
        gun: WeaponKind,
        muzzle: Vec2,
        target: Vec3,
    ) -> Self {
        let from = muzzle.extend(23.0);
        let (speed, damage) = match (crew, gun) {
            (Some(Crew::Fbi | Crew::Army), _) => (25.0, 12.0),
            // The better guns of the West Gang, and of the dealer.
            (None, WeaponKind::Shotgun) => (25.0, 14.0),
            (None, WeaponKind::Ak47) => (28.0, 8.0),
            (None, WeaponKind::Uzi) => (28.0, 5.0),
            _ => (28.0, 7.0),
        };
        Self {
            from,
            way: (target - from).normalize_or(Vec3::X),
            speed,
            range: 400.0,
            load: Load::Law(damage),
            shooter: Some(shooter),
            gun: crew.is_none().then_some(gun),
            leans: None,
        }
    }

    /// What the friends of the player fire, see `companions.rs`.
    pub fn by_friend(shooter: Entity, gun: WeaponKind, muzzle: Vec2, target: Vec3) -> Self {
        let from = muzzle.extend(23.0);
        let load = match gun {
            WeaponKind::Ak47 => Load::Rifle,
            WeaponKind::Shotgun | WeaponKind::Sniper => Load::Shell,
            _ => Load::Bullet,
        };
        Self {
            from,
            way: (target - from).normalize_or(Vec3::X),
            speed: if gun == WeaponKind::Sniper { 60.0 } else { 28.0 },
            range: 450.0,
            load,
            shooter: Some(shooter),
            gun: Some(gun),
            leans: None,
        }
    }

    #[cfg(test)]
    pub fn shooter(&self) -> Option<Entity> {
        self.shooter
    }

    /// Meant for whoever is after the player, or for those the player shoots at
    /// (`backup.rs`), and hits nobody else.
    fn friendly(&self) -> bool {
        !self.by_player() && matches!(self.load, Load::Bullet | Load::Rifle | Load::Shell)
    }

    /// Whether the shot goes at somebody who stands there, hit or miss.
    pub fn threatens(&self, position: Vec2) -> bool {
        let way = self.way.truncate().normalize_or_zero();
        let offset = position - self.from.truncate();
        (0.0..self.range).contains(&offset.dot(way)) && offset.perp_dot(way).abs() < NEAR_MISS
    }

    fn sound(&self) -> Sfx {
        if let Some(sound) = self.gun.and_then(WeaponKind::sound) {
            return sound;
        }
        match self.load {
            Load::Cannonball => Sfx::RpgFire,
            Load::Law(damage) if damage < 10.0 => Sfx::PistolFire,
            Load::Law(_) if self.shooter.is_some() => Sfx::ShotgunFire,
            _ => Sfx::Ak47Fire,
        }
    }
}

#[derive(Component)]
pub(crate) struct Bullet {
    shot: Shot,
    at: Vec3,
    flown: f32,
}

#[derive(Component)]
pub(crate) struct WeaponPickup {
    kind: WeaponKind,
    turn: f32,
}

/// A gun, or the hand that grips it, hanging from the right arm.
#[derive(Component)]
pub(crate) struct HandGun(pub Option<WeaponKind>);

/// Upper body and gun of an aiming stance.
#[derive(Component)]
pub(crate) struct Stance(WeaponKind);

pub(crate) fn setup_weapons(mut commands: Commands, mut library: Library, body: Res<PlayerBody>) {
    commands.insert_resource(WeaponState::default());
    let forearm = [SCALE, SCALE, 5.6];
    for (hero, sockets) in Hero::ALL.into_iter().zip(&body.sockets) {
        let Some(hand) = sockets.hand else { continue };
        let grip = match hero {
            // He makes a fist anyway.
            Hero::Franky => library.part("fk_forearm_r", [1.0; 3], [0.0; 3]),
            _ => library.part("rlowarmgun", forearm, [-0.04, 0.81, 0.06]),
        };
        commands.spawn((
            HandGun(None),
            Mesh3d(grip),
            MeshMaterial3d(hero.first(&mut library, TORSO)),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(hand),
        ));
        for kind in WeaponKind::ALL.into_iter().filter(|kind| !kind.two_handed()) {
            commands.spawn((
                HandGun(Some(kind)),
                Mesh3d(library.part(kind.model(), forearm, [-0.04, kind.grip(), 0.05])),
                MeshMaterial3d(library.solid(kind.texture())),
                Transform::default(),
                Visibility::Hidden,
                ChildOf(hand),
            ));
        }
    }
    let stances = WeaponKind::ALL.into_iter().flat_map(|kind| Hero::ALL.map(|hero| (kind, hero)));
    for (kind, hero) in stances {
        let stance = commands
            .spawn((
                Stance(kind),
                Stepped::new(Transform::default()),
                ChildOf(body.sockets[hero as usize].body),
            ))
            .insert(Visibility::Hidden)
            .id();
        let mut shapes = vec![(
            library.part(kind.aimed_model(), [SCALE; 3], [0.1, 0.0, 0.0]),
            library.solid(kind.texture()),
        )];
        shapes.extend(hero.aiming(&mut library, kind));
        for (mesh, material) in shapes {
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::default(),
                ChildOf(stance),
            ));
        }
    }

    for (name, x, y) in room_objects(include_str!("../assets/room399.tsv")) {
        let kind = match name {
            "pick_gun" => WeaponKind::Pistol,
            "pick_mk23gun" => WeaponKind::Mk23,
            "pick_shotgun" => WeaponKind::Shotgun,
            "pick_uzi" => WeaponKind::Uzi,
            "pick_ak47" | "pick_ak47_2" => WeaponKind::Ak47,
            "pick_rpg" => WeaponKind::Rpg,
            "pick_grenade" => WeaponKind::Grenade,
            _ => continue,
        };
        spawn_pickup(&mut commands, &mut library, kind, Vec2::new(x, y));
    }
}

pub fn spawn_pickup(commands: &mut Commands, library: &mut Library, kind: WeaponKind, at: Vec2) {
    let start = Transform::from_translation(gm_to_bevy([at.x, at.y, 10.0]));
    // Guns hang upright in their models; lay them on their side.
    let lie = if matches!(kind, WeaponKind::Rpg | WeaponKind::Flamethrower) { 0.0 } else { 90f32 };
    let turn = Quat::from_rotation_z(lie.to_radians());
    let middle = library.middle(kind.model()) * SCALE;
    commands
        .spawn((WeaponPickup { kind, turn: 0.0 }, Stepped::new(start), start))
        .with_child((
            Mesh3d(library.part(kind.model(), [SCALE; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(kind.texture())),
            Transform::from_translation(-(turn * middle)).with_rotation(turn),
        ));
}

pub(crate) fn collect_weapons(
    mut commands: Commands,
    audio: Res<GameAudio>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    mut state: ResMut<WeaponState>,
    mut pickups: Query<(Entity, &mut WeaponPickup, &mut Stepped)>,
) {
    for (entity, mut pickup, mut stepped) in &mut pickups {
        pickup.turn += 4.0;
        let mut to = *stepped.target();
        to.rotation = Quat::from_rotation_y(pickup.turn.to_radians());
        stepped.set(to);
        let spot = Vec2::new(to.translation.x, to.translation.z);
        let close = spot.distance(player.position()) <= PICKUP_REACH;
        if close && driving.active.is_none() && crime.alive() {
            state.take(pickup.kind);
            audio.play(Sfx::WeaponPickup);
            commands.entity(entity).despawn();
        }
    }
}

/// Number keys and the mouse wheel choose a gun; 0 puts it away.
pub(crate) fn choose_weapon(
    doing: Res<Doing>,
    pad: Res<Pad>,
    mut wheel: MessageReader<MouseWheel>,
    mut state: ResMut<WeaponState>,
) {
    let mut turned: f32 = wheel.read().map(|event| event.y).sum();
    turned -= pad.next_weapon as f32;
    if doing.just_pressed(Action::PutAway) {
        state.selected = None;
    }
    for kind in WeaponKind::ALL {
        if doing.just_pressed(kind.action()) && state.has(kind) {
            state.selected = Some(kind);
        }
    }
    if turned == 0.0 {
        return;
    }
    // The empty hand is one of the choices.
    let choices: Vec<Option<WeaponKind>> = std::iter::once(None)
        .chain(
            WeaponKind::ALL
                .into_iter()
                .filter(|kind| state.has(*kind))
                .map(Some),
        )
        .collect();
    let current = choices
        .iter()
        .position(|choice| *choice == state.selected)
        .unwrap_or(0) as i32;
    let next = (current - turned.signum() as i32).rem_euclid(choices.len() as i32);
    state.selected = choices[next as usize];
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn use_weapon(
    mut presses: ResMut<Presses>,
    doing: Res<Doing>,
    audio: Res<GameAudio>,
    collision: Res<CollisionWorld>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut state: ResMut<WeaponState>,
    mut shots: MessageWriter<Shot>,
    (mut throws, mut sprays): (MessageWriter<Throw>, MessageWriter<Spray>),
    mut grapple: ResMut<Grapple>,
    mut effects: MessageWriter<Effect>,
    peds: Query<&Ped>,
    vehicles: Query<&Vehicle>,
) {
    // A click lets go of the rope; the fire engine sprays with the same button.
    if grapple.towing() {
        state.put_away();
        return;
    }
    let clicked = std::mem::take(&mut presses.fire);
    state.cannon = state.cannon.saturating_sub(1);
    // `global.weapon = 0` as the player goes into the water.
    if player.swimming() {
        state.put_away();
        return;
    }
    if let Some(active) = driving.active {
        state.targeting = false;
        state.shooting = 0;
        let tank = vehicles.get(active).ok().filter(|vehicle| vehicle.spec.has_cannon());
        if let Some(tank) = tank.filter(|_| clicked && state.cannon == 0 && crime.alive()) {
            state.cannon = CANNON_STEPS;
            audio.play(Sfx::RpgFire);
            shots.write(Shot::by_tank(tank.position, tank.motion.speed(), camera.yaw));
        }
        return;
    }
    state.reload = state.reload.saturating_sub(1);
    state.shooting = state.shooting.saturating_sub(1);
    state.kick = (state.kick - 0.25).max(0.0);
    let ready =
        driving.active.is_none() && crime.alive() && !player.down() && !player.rolling();
    let Some(kind) = state.selected.filter(|_| ready) else {
        state.targeting = false;
        state.shooting = 0;
        return;
    };
    state.targeting = doing.pressed(Action::Aim);
    let trigger = clicked || kind.automatic() && doing.pressed(Action::Fire);
    if !trigger || state.reload > 0 {
        return;
    }
    if !state.has(kind) {
        state.selected = None;
        return;
    }

    state.fired = Some(kind);
    state.reload = kind.reload_steps();
    state.shooting = SHOOTING_STEPS;
    state.kick = 1.0;
    player.dir = camera.yaw;
    // In a headset the gun is where the hand is.
    let from = camera.hand.map_or_else(|| muzzle(&player, camera.yaw, kind), |hand| hand.0);
    let target = aim_point(&player, &camera, &collision, &peds, &vehicles);
    camera.kick(kind.recoil());
    if let Some(sound) = kind.sound() {
        audio.play(sound);
    }
    let way = match camera.hand {
        Some((_, way)) => way,
        None => (target - from).normalize_or(direction_vector(camera.yaw).extend(0.0)),
    };
    let (yaw, pitch) = match camera.hand {
        Some(_) => (vector_direction(way.truncate()), way.z.clamp(-1.0, 1.0).asin().to_degrees()),
        None => (camera.yaw, camera.pitch),
    };
    // Over the car right in front of the player, unless that is what they aim
    // at, or they keep their head down behind it.
    let here = player.position();
    let at_car = vehicles.iter().any(|car| car.covers(here, LEANS) && car.covers(target.truncate(), 6.0));
    let leans = (player.on_deck() || !player.crouching() && !at_car).then_some(here);
    // A real hand has to be held over it.
    let leans = leans.filter(|_| camera.hand.is_none());
    match kind {
        WeaponKind::Grappler => {
            grapple.fire(from, way);
            return;
        }
        WeaponKind::Grenade | WeaponKind::Molotov => {
            state.ammo[kind.id()] -= 1;
            throws.write(Throw {
                from,
                direction: yaw,
                pitch,
                burns: kind == WeaponKind::Molotov,
                swing: state.swing.take(),
            });
            return;
        }
        WeaponKind::Flamethrower => {
            state.ammo[kind.id()] -= 1;
            // `object294` flashes at the nozzle, and `object2683` flies off.
            effects.write(Effect::Muzzle {
                at: from.truncate(),
                z: from.z,
            });
            sprays.write(Spray {
                from: from.truncate().extend(player.z),
                direction: yaw,
                speed: FLAME_SPEED + player.vel.length() * 1.5,
            });
            return;
        }
        _ => {}
    }
    effects.write(Effect::Muzzle {
        at: from.truncate(),
        z: from.z,
    });
    let (load, speed, range) = match kind {
        WeaponKind::Sniper => (Load::Shell, 90.0, 2600.0),
        WeaponKind::Shotgun => (Load::Shell, 54.0, 450.0),
        WeaponKind::Rpg => (Load::Rocket, 28.0, 1400.0),
        WeaponKind::Ak47 => (Load::Rifle, 54.0, 999.0),
        _ => (Load::Bullet, 54.0, 999.0),
    };
    // The AK fires two at a time.
    let count = if kind == WeaponKind::Ak47 { 2 } else { 1 };
    for number in 0..count {
        if !state.has(kind) {
            break;
        }
        state.ammo[kind.id()] -= 1;
        let side = direction_vector(yaw - 90.0).extend(0.0) * number as f32 * 1.5;
        shots.write(Shot {
            leans,
            from: from + side,
            way,
            speed,
            range,
            load,
            shooter: None,
            gun: None,
        });
    }
}

fn muzzle(player: &PlayerState, yaw: f32, kind: WeaponKind) -> Vec3 {
    let tip = kind.muzzle() * SCALE;
    let flat = player.position()
        + direction_vector(yaw) * tip.x
        + direction_vector(yaw - 90.0) * tip.y;
    flat.extend(player.z - player.lowered() + BODY_HEIGHT + STANDING_WAIST + tip.z)
}

/// What the middle of the screen points at.
fn aim_point(
    player: &PlayerState,
    camera: &CameraRig,
    world: &CollisionWorld,
    peds: &Query<&Ped>,
    vehicles: &Query<&Vehicle>,
) -> Vec3 {
    let at = player.position().extend(player.z);
    let (eye, way) = camera.sight(at);
    // Ignore everything between the eye and the player.
    let mut along = (at - eye).dot(way).max(0.0) + 24.0;
    let reach = if camera.scoped { 2600.0 } else { 1100.0 };
    while along < reach {
        let point = eye + way * along;
        let flat = point.truncate();
        let hit = point.z < 0.0
            || world.blocked(flat.x, flat.y) && point.z < world.height_at(flat)
            || peds.iter().any(|ped| !ped.is_companion() && ped.covers(flat, point.z))
            || vehicles.iter().any(|vehicle| {
                // The roof one stands on is not what one aims at.
                let below = player.on_deck() && vehicle.covers(player.position(), 1.0);
                !below && vehicle.blocks(flat, point.z)
            });
        if hit {
            return point;
        }
        along += 5.0;
    }
    eye + way * along
}

pub(crate) fn launch_bullets(
    mut commands: Commands,
    mut library: Library,
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut shots: MessageReader<Shot>,
) {
    for shot in shots.read() {
        if !shot.by_player() {
            let distance = shot.from.truncate().distance(player.position());
            audio.play_at(shot.sound(), distance);
            effects.write(Effect::Muzzle {
                at: shot.from.truncate(),
                z: shot.from.z,
            });
        }
        let start = flying(shot.from, shot.way);
        let (mesh, material) = match shot.load {
            Load::Rocket => (library.block([12.0, 2.0, 2.0]), library.solid("s_tex_weapons_8")),
            Load::Cannonball => (library.ball(), library.solid("b_background1423")),
            _ => (library.block([14.0, 0.35, 0.35]), library.glowing("s_sprite14_0")),
        };
        commands.spawn((
            Bullet {
                shot: *shot,
                at: shot.from,
                flown: 0.0,
            },
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Stepped::new(start),
            start,
        ));
    }
}

fn flying(at: Vec3, way: Vec3) -> Transform {
    Transform::from_translation(gm_to_bevy(at.to_array())).with_rotation(Quat::from_rotation_arc(
        Vec3::X,
        gm_to_bevy(way.to_array()).normalize_or(Vec3::X),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fly_bullets(
    mut commands: Commands,
    audio: Res<GameAudio>,
    collision: Res<CollisionWorld>,
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    mut crime: ResMut<Crime>,
    mut harm: MessageWriter<Harm>,
    mut effects: MessageWriter<Effect>,
    mut leavers: MessageWriter<NewPed>,
    mut bullets: Query<(Entity, &mut Bullet, &mut Stepped)>,
    peds: Query<(Entity, &Ped)>,
    mut actors: Query<(Entity, &mut Actor)>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut friends: Query<&mut Companion>,
    backup: Res<Backup>,
) {
    for (entity, mut bullet, mut stepped) in &mut bullets {
        let shot = bullet.shot;
        let by_player = shot.by_player();
        let friendly = shot.friendly();
        let rocket = shot.explodes();
        let pieces = (shot.speed / 4.0).ceil();
        let mut spent = false;
        // A car that the tank hits goes up by itself.
        let mut wrecked = false;
        for _ in 0..pieces as u32 {
            bullet.at += shot.way * shot.speed / pieces;
            let (flat, z) = (bullet.at.truncate(), bullet.at.z);

            // What misses the player must not end a mission.
            let actor = actors.iter_mut().find(|(_, actor)| by_player && actor.covers(flat, z));
            if let Some((who, mut actor)) = actor {
                spent = true;
                actor.harm();
                if !rocket {
                    harm.write(shot.harms(who, bullet.at));
                }
                effects.write(Effect::Blood { at: flat, z, drops: 9 });
            }
            if by_player && !spent {
                let hit = |ped: &Ped| !ped.is_companion() && ped.covers(flat, z);
                if let Some((target, _)) = peds.iter().find(|(_, ped)| hit(ped)) {
                    spent = true;
                    if !rocket {
                        harm.write(shot.harms(target, bullet.at));
                    }
                }
            } else if friendly {
                let foe = |who, ped: &Ped| ped.attacks(crime.wanted) || backup.wants(who, ped);
                if let Some((target, _)) = peds.iter().find(|(who, ped)| ped.covers(flat, z) && foe(*who, ped)) {
                    spent = true;
                    harm.write(shot.harms(target, bullet.at));
                }
            } else if driving.active.is_none()
                && !player.dodging()
                && flat.distance(player.position()) < 7.0
                && (player.z..player.z + player.height()).contains(&z)
            {
                spent = true;
                if let Load::Law(damage) = shot.load {
                    crime.hurt(damage);
                    effects.write(Effect::Blood { at: flat, z, drops: 9 });
                }
            }

            let friend = friends.iter_mut().find(|friend| friend.covers(flat, z));
            if let Some(mut friend) = friend.filter(|_| !spent && !by_player && !friendly) {
                spent = true;
                if let Load::Law(damage) = shot.load {
                    friend.hurt(damage);
                }
                effects.write(Effect::Blood { at: flat, z, drops: 9 });
            }

            // The companions of the trainer stand by the player as well.
            let guard = peds.iter().find(|(_, ped)| ped.is_companion() && ped.covers(flat, z));
            if let Some((guard, _)) = guard.filter(|_| !spent && !by_player && !friendly) {
                spent = true;
                if !rocket {
                    harm.write(shot.harms(guard, bullet.at));
                }
            }

            let struck = vehicles
                .iter_mut()
                // The shell starts inside of the player's own tank.
                .filter(|(other, _)| {
                    shot.shooter != Some(*other) && (!(by_player || friendly) || driving.active != Some(*other))
                })
                .find(|(_, vehicle)| {
                    // Whoever sits in a car is hit through the windows.
                    let hit = if vehicle.driven_by_player() { z < 30.0 && vehicle.covers(flat, 0.0) } else { vehicle.blocks(flat, z) };
                    hit && !shot.passes_over(vehicle, flat)
                });
            if let Some((_, mut vehicle)) = struck.filter(|_| !spent) {
                spent = true;
                vehicle.hit_by_player |= by_player;
                wrecked = by_player && shot.load == Load::Cannonball;
                vehicle.health -= match shot.load {
                    // The blast does the rest.
                    Load::Cannonball if !by_player => {
                        let tank = vehicle.driven_by_player() && vehicle.spec.has_cannon();
                        if tank { ARMY_DENT } else { 0.0 }
                    }
                    Load::Rocket | Load::Cannonball => vehicle.health,
                    Load::Shell => 10.0,
                    // Officers do not shoot their own cars to pieces.
                    Load::Law(_) if !vehicle.driven_by_player() => 0.0,
                    _ => 4.0,
                };
                audio.play_at(Sfx::BulletInCar, flat.distance(player.position()));
                // Now and then the driver has had enough.
                let flees = by_player && rand::random::<f32>() < 1.0 / 6.0;
                if flees && matches!(vehicle.driver, Driver::Autopilot(_)) {
                    let spot = way_out(&vehicle, &collision).unwrap_or(vehicle.position);
                    leavers.write(NewPed::driver_of(&vehicle, spot));
                    vehicle.driver = Driver::Nobody;
                }
            }
            let wall = collision.blocked(flat.x, flat.y) && z < collision.height_at(flat);
            if !spent && (z < 0.0 || wall) {
                spent = true;
                if !rocket {
                    effects.write(Effect::Smoke {
                        at: flat - shot.way.truncate() * 3.0,
                        z: z.max(1.0),
                        size: 2.0,
                    });
                }
            }
            if spent {
                break;
            }
        }
        bullet.flown += shot.speed;
        if spent && rocket && !wrecked {
            effects.write(Effect::Explosion {
                at: bullet.at.truncate(),
                z: bullet.at.z,
                by_player,
                power: if by_player { 1.0 } else { ARMY_POWER },
            });
        }
        if spent || bullet.flown > shot.range {
            commands.entity(entity).despawn();
            continue;
        }
        if rocket {
            effects.write(Effect::Smoke {
                at: bullet.at.truncate() - shot.way.truncate() * 14.0,
                z: bullet.at.z,
                size: 6.0,
            });
        }
        stepped.set(flying(bullet.at, shot.way));
    }
}

/// Arms, hands and guns of the player.
pub(crate) fn hold_weapon(
    state: Res<WeaponState>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    body: Res<PlayerBody>,
    camera: Res<CameraRig>,
    mut parts: Query<(&BodyPart, &mut Visibility), (Without<HandGun>, Without<Stance>)>,
    mut guns: Query<(&HandGun, &mut Visibility), Without<Stance>>,
    mut stances: Query<(&Stance, &mut Visibility, &mut Stepped), Without<HandGun>>,
    mut heads: Query<&mut Stepped, (With<Head>, Without<Stance>)>,
) {
    let mut head_at = Transform::default();
    let show = |visible| {
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let held = state
        .selected
        .filter(|_| driving.active.is_none() && crime.alive());
    let raised = held.filter(|kind| kind.two_handed() || state.aiming());
    for (part, mut visibility) in &mut parts {
        if part.owner == body.root {
            let replaced = raised.is_some() || part.gun_hand && held.is_some();
            visibility.set_if_neq(show(!replaced));
        }
    }
    for (gun, mut visibility) in &mut guns {
        let in_hand = held.is_some() && raised.is_none();
        let shown = in_hand && (gun.0.is_none() || gun.0 == held);
        visibility.set_if_neq(show(shown));
    }
    for (stance, mut visibility, mut stepped) in &mut stances {
        visibility.set_if_neq(show(raised == Some(stance.0)));
        // Long guns are held a little across the body.
        let across = match stance.0 {
            WeaponKind::Shotgun | WeaponKind::Ak47 => -5f32,
            _ => 0.0,
        };
        let up = if state.aiming() {
            camera.pitch.clamp(-30.0, 35.0) * 0.7
        } else {
            0.0
        };
        let up = up + state.kick * 5.0;
        let at = Transform::from_xyz(-state.kick * 1.2, 0.0, 0.0).with_rotation(
            Quat::from_rotation_y(across.to_radians()) * Quat::from_rotation_z(up.to_radians()),
        );
        stepped.set(at);
        if raised == Some(stance.0) {
            head_at = at * stance.0.aiming_head();
        }
    }
    // Hats and glasses stay on the head that is shown.
    for mut head in &mut heads {
        head.set(head_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gun_can_be_held_and_aimed() {
        let cache = crate::modelfmt::load_model_cache();
        for kind in WeaponKind::ALL {
            let models = [kind.model(), kind.aimed_model(), "rlowarmgun", kind.franky_s_body()];
            for model in models.iter().chain(kind.aiming_body()) {
                assert!(cache.models.contains_key(*model), "{kind:?}: {model}");
            }
            // The flash belongs at the end of the barrel.
            let gun = &cache.models[kind.aimed_model()];
            let front = gun.verts.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
            assert!((kind.muzzle().x - front).abs() < 0.4, "{kind:?}: {front}");
        }
    }

    #[test]
    fn sleeves_begin_at_the_shoulders() {
        let cache = crate::modelfmt::load_model_cache();
        for kind in WeaponKind::ALL {
            let friends = kind.franky_s_body().replace("fk_", "friend_");
            for models in [kind.aiming_body().to_vec(), vec![friends.as_str()]] {
                // How far from the neck the parts of the arm are whose place
                // in the picture is between these two.
                let far = |from: f32, to: f32| {
                    let places: Vec<f32> = models
                        .iter()
                        .flat_map(|model| {
                            let model = &cache.models[*model];
                            model.verts.iter().zip(&model.uvs)
                        })
                        .filter(|(_, uv)| uv[0] > from && uv[0] < to && uv[1] > 0.74)
                        .map(|(at, _)| Vec3::from(*at).distance(Vec3::new(0.0, 0.0, 1.2)))
                        .collect();
                    assert!(!places.is_empty(), "{kind:?}: {models:?}");
                    places.iter().sum::<f32>() / places.len() as f32
                };
                let (wrist, shoulder) = (far(0.655, 0.72), far(0.94, 1.0));
                assert!(shoulder < wrist, "{kind:?}, {models:?}: {shoulder} and {wrist}");
            }
        }
    }

    #[test]
    fn picking_up_a_gun_loads_and_draws_it() {
        let mut state = WeaponState::default();
        assert!(state.loaded().is_none() && !state.aiming());
        state.take(WeaponKind::Uzi);
        state.take(WeaponKind::Uzi);
        assert_eq!(state.loaded(), Some((WeaponKind::Uzi, 160)));
        assert!(!state.has(WeaponKind::Pistol));
    }

    #[test]
    fn every_weapon_has_its_picture_in_the_order_of_the_numbers() {
        for (index, kind) in WeaponKind::ALL.into_iter().enumerate() {
            assert_eq!(kind.id(), index + 1);
            let path = crate::modelfmt::asset_root().join(format!("textures/{}.png", kind.icon()));
            assert!(path.is_file(), "{kind:?}");
        }
    }

    #[test]
    fn a_gun_one_has_already_only_adds_ammo() {
        let mut state = WeaponState::default();
        state.take(WeaponKind::Uzi);
        state.take(WeaponKind::Pistol);
        assert_eq!(state.loaded().map(|(kind, _)| kind), Some(WeaponKind::Pistol));
        // An Uzi dropped by somebody: more bullets, and the pistol stays in hand.
        state.take(WeaponKind::Uzi);
        assert_eq!(state.loaded().map(|(kind, _)| kind), Some(WeaponKind::Pistol));
        assert_eq!(state.ammo()[WeaponKind::Uzi.id()], 160);
        // Nor does one with an empty hand draw it.
        state.selected = None;
        state.take(WeaponKind::Pistol);
        assert!(state.loaded().is_none());
    }

    #[test]
    fn the_tank_fires_as_in_the_original() {
        let shot = Shot::by_tank(Vec2::new(500.0, 500.0), 5.0, 90.0);
        assert!(shot.by_player() && shot.explodes());
        assert_eq!((shot.from.z, shot.speed, shot.range), (23.0, 33.0, 999.0));
        assert!(shot.way.z == 0.0 && shot.way.truncate().dot(direction_vector(90.0)) > 0.999);
    }

    #[test]
    fn the_army_hits_the_ground_where_the_player_stands() {
        let (tank, target) = (Vec2::new(100.0, 100.0), Vec2::new(100.0, 600.0));
        let shot = Shot::by_army(Entity::PLACEHOLDER, tank, target, 0.0, 500.0);
        assert!(!shot.by_player() && shot.explodes());
        assert!(shot.from.truncate().distance(tank) < 100.0);
        let steps = -shot.from.z / shot.way.z;
        let lands = (shot.from + shot.way * steps).truncate();
        assert!((0.0..110.0).contains(&lands.distance(target)), "{lands}");
        // Beside the barrel it still flies away from the tank.
        let close = Shot::by_army(Entity::PLACEHOLDER, tank, Vec2::new(200.0, 100.0), 0.0, 100.0);
        assert!(close.way.x > 0.0);
    }

    #[test]
    fn police_bullets_fly_at_the_player() {
        let target = Vec3::new(100.0, 50.0, 20.0);
        let shot = Shot::by_enemy(Entity::PLACEHOLDER, Some(Crew::Cop), WeaponKind::Pistol, Vec2::ZERO, target);
        let steps = (target - shot.from).length();
        assert!((shot.from + shot.way * steps).distance(target) < 0.01);
        assert!(!shot.by_player());
    }

    #[test]
    fn one_shoots_over_the_car_one_stands_behind_but_not_through_another() {
        use crate::vehicles::{parked, MUSTANG, VAN};
        let feet = Vec2::ZERO;
        let goal = Vec3::new(200.0, 0.0, 20.0);
        let fire = |cars: &[&Vehicle]| {
            Shot::by_enemy(Entity::PLACEHOLDER, Some(Crew::Cop), WeaponKind::Pistol, Vec2::new(17.0, 0.0), goal)
                .leaning_on(feet, goal, cars)
        };
        // Across the way of the bullet, the cabin in the middle.
        let near = parked(&MUSTANG, Vec2::new(24.0, 0.0), 90.0);
        let far = parked(&MUSTANG, Vec2::new(120.0, 0.0), 90.0);
        let shot = fire(&[&near, &far]);
        assert!(shot.from.z > near.top(Vec2::new(24.0, 0.0)));
        assert!(shot.passes_over(&near, Vec2::new(24.0, 0.0)));
        assert!(!shot.passes_over(&far, Vec2::new(120.0, 0.0)));
        // A van is too high.
        let van = parked(&VAN, Vec2::new(28.0, 0.0), 90.0);
        let shot = fire(&[&van]);
        assert!(shot.from.z == 23.0 && !shot.passes_over(&van, Vec2::new(28.0, 0.0)));
    }
}
