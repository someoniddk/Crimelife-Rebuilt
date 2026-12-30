//! Whoever dies goes limp (the user's wish, not in the original): nine bodies
//! held together by joints, moved by the physics library Avian, and the
//! figure's limbs follow them.
//!
//! The bodies live in a `World` of their own, the `Arena`. So Avian never sees
//! the town, costs nothing while nobody falls, and stops with the town. What is
//! solid is put in there around those who fall: walls out of `CollisionWorld`,
//! lamp posts, vehicles, people, and those who lie there already.

mod living;

pub use living::*;

use avian3d::dynamics::solver::SolverConfig;
use avian3d::prelude::*;
use bevy::ecs::schedule::{ScheduleLabel, SingleThreadedExecutor};
use bevy::prelude::*;
use rand::Rng;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::effects::Effect;
use crate::gore::{Flesh, Limb, Stump};
use crate::npcs::Ped;
use crate::physics::STEPS_PER_SECOND;
use crate::player::PlayerState;
use crate::rig::Joint;
use crate::steps::Stepped;
use crate::vehicles::{DrivingState, Vehicle};
use crate::world::{CollisionWorld, CEILING, INDOORS};

const TRUNK: usize = 0;
const HEAD: usize = 1;
const HIPS: usize = 2;
const ARMS: usize = 3;
const THIGHS: usize = 5;
const SHINS: usize = 7;
pub const PARTS: usize = 9;

/// Pixels per second, twice. Somebody is about 33 high, so this is a little
/// more than on earth, and less than the original's 450.
pub const GRAVITY: f32 = 340.0;
/// A metre, for Avian's tolerances.
const METRE: f32 = 18.0;
/// How often the physics runs in one step of the town, and its substeps.
const RUNS: u32 = 3;
const SUBSTEPS: u32 = 6;
const FASTEST: f32 = 700.0;
/// Out of the sky, until near the ground.
const FALLS_FASTEST: f32 = 3000.0;
const LANDS_FASTEST: f32 = 330.0;
/// The living are seen this deep in the ground at most.
const PRESSED: f32 = 0.5;
/// Of more than so many, those who are down already stop early.
const MOST_AWAKE: usize = 12;
/// They stay as they are after so many steps slower than this.
const STILL_STEPS: u32 = 10;
const STILL_SPEED: f32 = 9.0;
/// Nobody tosses about for longer than this.
const TIRED: u32 = 150;
const LONGEST: u32 = 300;
/// So often somebody who still stands is pushed over.
const PUSHES: u32 = 7;
/// This deep in the sea nobody sees them any more.
const DROWNED: f32 = -40.0;

const LIMB: u32 = 1;
const GROUND: u32 = 2;
const WALL: u32 = 4;
const CAR: u32 = 8;
const PERSON: u32 = 16;

/// Squares in which walls are looked up, and their cells.
const TILE: f32 = 48.0;
const CELL: f32 = 2.0;
const CELLS: usize = 24;
const HIGHEST_WALL: f32 = 120.0;
/// Half a torso, about.
const THICK: f32 = 3.0;

/// How somebody is sent to the ground.
#[derive(Clone, Copy, Debug, Default)]
pub struct Throw {
    /// Pixels per second, of all of them.
    pub velocity: Vec3,
    /// What a bullet or a fist adds where it hits.
    pub hit: Option<(Vec3, Vec3)>,
    /// Turns head over heels, in radians per second.
    pub spin: Vec3,
    /// Hit low, by a bumper: the legs go first.
    pub trips: bool,
    /// Steps on failing knees before they go limp.
    pub buckles: u32,
    /// Burnt people leave more money.
    pub burnt: bool,
}

/// On whoever has gone limp: a `Ped`, or somebody with `Limp`.
#[derive(Component)]
pub struct Ragdoll {
    /// What is left of them: a holder below the figure, with the meshes on it.
    holders: [Option<Entity>; PARTS],
    places: [Transform; PARTS],
    speeds: [(Vec3, Vec3); PARTS],
    awake: bool,
    age: u32,
    still: u32,
    pushed: u32,
    /// Has come to rest once and left behind what the dead leave.
    rested: bool,
    /// No longer within a vehicle that has hit them.
    clear: bool,
    sinking: bool,
    /// The vehicle they lie on, and where it was.
    on: Option<(Entity, Vec2)>,
    /// They may get up again: nothing is taken off their joints.
    living: bool,
    /// On the way out of the sky, where their middle has to be next.
    guide: Option<Vec3>,
}

impl Ragdoll {
    /// Where their waist is seen at this moment, if they still have one.
    pub fn waist<F: bevy::ecs::query::QueryFilter>(
        &self,
        root: &Transform,
        limbs: &Query<&Transform, F>,
    ) -> Option<Vec3> {
        let limb = limbs.get(self.holders[HIPS]?).ok()?;
        Some(root.transform_point(limb.transform_point(middle_of(HIPS))))
    }

    fn middle(&self) -> Vec3 {
        self.places[TRUNK].translation
    }

    fn ground(&self) -> Vec2 {
        self.middle().xz()
    }

    /// The middle of each part that is there.
    fn spots(&self) -> impl Iterator<Item = Vec3> + '_ {
        (0..PARTS)
            .filter(|part| self.holders[*part].is_some())
            .map(|part| self.places[part].transform_point(middle_of(part)))
    }

    /// Nobody would see much of what is still to come. Whoever is in the air or
    /// on their feet has to go on falling.
    fn is_down(&self) -> bool {
        !self.sinking
            && self.spots().all(|spot| spot.y < 12.0)
            && self.speeds.iter().all(|(speed, _)| speed.length() < 40.0)
    }

    /// Jammed in a gap, on their feet or knees. Nobody dead stands.
    fn stands(&self) -> bool {
        let up = self.places[TRUNK].rotation * Vec3::Y;
        up.y > 0.75 && self.places[HIPS].transform_point(middle_of(HIPS)).y > 9.0
    }

    /// Where they have most room to fall, of eight directions.
    fn way_down(&self, world: &CollisionWorld) -> Vec2 {
        let room = |way: Vec2| {
            (2..20).take_while(|far| wall_at(world, self.ground() + way * *far as f32) == 0.0).count()
        };
        let turn = rand::thread_rng().gen_range(0.0..std::f32::consts::TAU);
        let ways = (0..8).map(|number| Vec2::from_angle(turn + number as f32 * std::f32::consts::FRAC_PI_4));
        ways.max_by_key(|way| room(*way)).unwrap_or(Vec2::X)
    }

    fn new(places: [Transform; PARTS], holders: [Option<Entity>; PARTS]) -> Self {
        Self {
            holders,
            places,
            speeds: [(Vec3::ZERO, Vec3::ZERO); PARTS],
            awake: true,
            age: 0,
            still: 0,
            pushed: 0,
            rested: false,
            clear: false,
            sinking: false,
            on: None,
            living: false,
            guide: None,
        }
    }

    fn send(&mut self, throw: &Throw, rng: &mut impl Rng) {
        let spots: Vec<(usize, Vec3)> = (0..PARTS)
            .filter(|part| self.holders[*part].is_some())
            .map(|part| (part, self.places[part].transform_point(middle_of(part))))
            .collect();
        let far = |spot: Vec3| throw.hit.map_or(0.0, |(at, _)| at.distance_squared(spot));
        let struck = spots.iter().min_by(|one, other| far(one.1).total_cmp(&far(other.1))).map(|one| one.0);
        for (part, spot) in spots {
            let mut velocity = throw.velocity + ragged(rng, 6.0);
            if throw.trips {
                let share = 1.25 - 0.5 * (spot.y / 32.0).clamp(0.0, 1.0);
                velocity *= Vec3::new(share, 1.0, share);
            }
            if let Some((_, push)) = throw.hit {
                velocity += push * if struck == Some(part) { 1.0 } else { 0.2 };
            }
            velocity += throw.spin.cross(spot - self.middle());
            let own = if throw.spin == Vec3::ZERO { 0.8 } else { 4.0 };
            self.speeds[part] = (velocity, throw.spin + ragged(rng, own));
        }
    }

    fn wake(&mut self) {
        (self.awake, self.age, self.still, self.pushed) = (true, 0, 0, 0);
        self.speeds = Default::default();
        self.on = None;
    }

    /// Who stands close to a wall may have an arm in it, or through it, and
    /// would be pulled out on the far side.
    fn step_off_walls(&mut self, world: &CollisionWorld, mut stands: Vec2) {
        for _ in 0..4 {
            let mut back = Vec2::ZERO;
            for part in (0..PARTS).filter(|part| self.holders[*part].is_some()) {
                for point in [middle_of(part), tip_of(part)] {
                    let point = self.places[part].transform_point(point);
                    let way = point.xz() - stands;
                    let far = way.length();
                    let way = way.normalize_or_zero();
                    // A little more than the point, as limbs are thick.
                    let free = (0..=(far + THICK) as u32)
                        .map(|step| step as f32)
                        .take_while(|step| wall_at(world, stands + way * *step) <= (point.y - 1.0).max(0.0))
                        .last()
                        .unwrap_or(0.0);
                    let much = far + THICK - 1.0 - free;
                    if much > back.length() {
                        back = -way * much;
                    }
                }
            }
            if back == Vec2::ZERO || wall_at(world, stands + back) > 0.0 {
                return;
            }
            stands += back;
            self.places.iter_mut().for_each(|place| place.translation += Vec3::new(back.x, 0.0, back.y));
        }
    }

    /// The physics keeps joints together only nearly.
    fn join(&mut self) {
        for part in 1..PARTS {
            let tie = tie(part);
            let anchor = self.places[tie.to].transform_point(tie.there);
            let place = &mut self.places[part];
            place.translation = anchor - place.rotation * tie.here;
        }
    }
}

fn side(part: usize) -> f32 {
    // The right one comes first.
    if (part - ARMS).is_multiple_of(2) { 1.0 } else { -1.0 }
}

fn part_of(limb: Limb, shin: bool) -> usize {
    let leg = if shin { SHINS } else { THIGHS };
    match limb {
        Limb::Trunk => TRUNK,
        Limb::Head => HEAD,
        Limb::Hips => HIPS,
        Limb::RightArm => ARMS,
        Limb::LeftArm => ARMS + 1,
        Limb::RightLeg => leg,
        Limb::LeftLeg => leg + 1,
    }
}

fn middle_of(part: usize) -> Vec3 {
    match part {
        TRUNK => Vec3::new(0.5, 5.4, 0.0),
        HEAD => Vec3::new(0.9, 13.6, 0.0),
        HIPS => Vec3::new(0.2, -2.4, 0.0),
        ARMS | 4 => Vec3::new(-0.4, -5.8, 4.6 * side(part)),
        THIGHS | 6 => Vec3::new(0.3, -3.7, 1.8 * side(part)),
        _ => Vec3::new(0.3, -3.5, 2.2 * side(part)),
    }
}

/// The end of a part that reaches out furthest.
fn tip_of(part: usize) -> Vec3 {
    let reach = match part {
        HEAD => Vec3::Y * 2.0,
        ARMS | 4 => Vec3::NEG_Y * 7.0,
        SHINS.. => Vec3::new(3.0, -3.6, 0.0),
        _ => Vec3::ZERO,
    };
    middle_of(part) + reach
}

/// How high a wall is, 0 where there is none.
fn wall_at(world: &CollisionWorld, point: Vec2) -> f32 {
    if !world.solid(point.x, point.y) {
        return 0.0;
    }
    let height = world.height_at(point);
    match point.x > INDOORS {
        // Up to the ceiling, and beyond it.
        true if height >= CEILING => HIGHEST_WALL,
        // Where the picture of a wall is wider than the wall.
        false if height < 6.0 => 40.0,
        _ => height,
    }
}

/// As big as the models, in the frame of the joint that moves them in `rig.rs`.
fn shape_of(part: usize) -> Collider {
    let middle = middle_of(part);
    // Not `round_cuboid`: whoever lies on one never stops trembling.
    let block = |size: Vec3| {
        Collider::compound(vec![(middle, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z))])
    };
    let rod = |top: f32, bottom: f32, thick: f32| {
        let at = |height: f32| Vec3::new(middle.x, height, middle.z);
        Collider::capsule_endpoints(thick, at(top), at(bottom))
    };
    match part {
        TRUNK => block(Vec3::new(5.4, 13.0, 6.2)),
        HEAD => block(Vec3::new(4.2, 4.8, 3.4)),
        HIPS => block(Vec3::new(4.4, 3.8, 6.0)),
        ARMS | 4 => rod(0.5, -12.1, 1.25),
        THIGHS | 6 => rod(-0.4, -6.6, 1.6),
        _ => {
            let foot = Collider::cuboid(4.6, 1.6, 2.4);
            Collider::compound(vec![
                (Vec3::ZERO, Quat::IDENTITY, Collider::capsule_endpoints(
                    1.4,
                    Vec3::new(0.0, -0.4, middle.z),
                    Vec3::new(0.0, -6.0, middle.z),
                )),
                (Vec3::new(1.1, -6.7, middle.z), Quat::IDENTITY, foot),
            ])
        }
    }
}

/// How a part hangs on another one.
struct Tie {
    to: usize,
    /// The joint, seen from the other one and from this one.
    there: Vec3,
    here: Vec3,
    bends: Bends,
}

enum Bends {
    /// Within a cone, whose middle leans forwards and out, and about itself.
    /// All in degrees.
    Ball { forwards: f32, out: f32, cone: f32, twist: f32 },
    /// Forwards from the first to the second.
    Hinge(f32, f32),
}

fn tie(part: usize) -> Tie {
    let (neck, waist) = (Vec3::new(0.2, 11.2, 0.0), Vec3::new(0.0, -0.9, 0.0));
    match part {
        HEAD => Tie {
            to: TRUNK,
            there: neck,
            here: neck,
            bends: Bends::Ball { forwards: 0.0, out: 0.0, cone: 38.0, twist: 50.0 },
        },
        HIPS => Tie {
            to: TRUNK,
            there: waist,
            here: waist,
            bends: Bends::Ball { forwards: -8.0, out: 0.0, cone: 32.0, twist: 25.0 },
        },
        ARMS | 4 => {
            let here = Vec3::new(-0.4, 0.3, 4.6 * side(part));
            Tie {
                to: TRUNK,
                // The shoulder is 7.4 above the origin of the torso.
                there: here + Vec3::Y * 7.4,
                here,
                bends: Bends::Ball { forwards: 50.0, out: 35.0, cone: 95.0, twist: 60.0 },
            }
        }
        THIGHS | 6 => {
            let here = Vec3::new(0.3, 0.0, 1.8 * side(part));
            Tie {
                to: HIPS,
                there: here - Vec3::Y * 2.8,
                here,
                bends: Bends::Ball { forwards: 38.0, out: 14.0, cone: 58.0, twist: 25.0 },
            }
        }
        _ => {
            let here = Vec3::new(0.0, 0.0, 2.0 * side(part));
            Tie {
                to: part - SHINS + THIGHS,
                there: here - Vec3::Y * 7.0,
                here,
                bends: Bends::Hinge(-140.0, 2.0),
            }
        }
    }
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Physics30;

/// Those of one person in the arena.
struct Limbs {
    bodies: [Option<Entity>; PARTS],
    joints: Vec<Entity>,
    moving: bool,
}

/// The world of the physics. Its middle is where the first one fell: far from
/// zero, numbers would be too coarse.
#[derive(Resource)]
pub struct Arena {
    world: World,
    middle: Vec3,
    limbs: HashMap<Entity, Limbs>,
    /// Walls of a square, if there are any.
    walls: HashMap<IVec2, Option<Entity>>,
    posts: HashMap<usize, Entity>,
    /// Vehicles and people, and where they were.
    movers: HashMap<Entity, (Entity, Vec3, f32)>,
    ground: Option<Entity>,
    ceiling: Option<Entity>,
}

/// So far from its middle the arena is of use; the ground reaches further.
const REACH: f32 = 8000.0;

impl Default for Arena {
    fn default() -> Self {
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            bevy::time::TimePlugin,
            TransformPlugin,
            PhysicsPlugins::new(Physics30).with_length_unit(METRE),
        ))
        .insert_resource(Gravity(Vec3::NEG_Y * GRAVITY))
        .insert_resource(SubstepCount(SUBSTEPS))
        // Gentler than usual, so that they come to rest.
        .insert_resource(SolverConfig {
            contact_frequency_factor: 1.0,
            max_overlap_solve_speed: 2.0,
            ..default()
        });
        // It runs within a system of the town. If it shared out its systems
        // among the same threads, they could wait for each other for ever.
        app.edit_schedule(Physics30, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.finish();
        app.cleanup();
        Self {
            world: std::mem::take(app.world_mut()),
            middle: Vec3::ZERO,
            limbs: HashMap::new(),
            walls: HashMap::new(),
            posts: HashMap::new(),
            movers: HashMap::new(),
            ground: None,
            ceiling: None,
        }
    }
}

fn ragged(rng: &mut impl Rng, most: f32) -> Vec3 {
    Vec3::new(rng.gen_range(-most..most), rng.gen_range(-most..most), rng.gen_range(-most..most))
}

fn layers(own: u32, others: u32) -> CollisionLayers {
    CollisionLayers::from_bits(own, others)
}

fn limb_layers(doll: &Ragdoll) -> CollisionLayers {
    if doll.guide.is_some() {
        return layers(LIMB, LIMB);
    }
    let ground = if doll.sinking { 0 } else { GROUND };
    let cars = if doll.clear { CAR } else { 0 };
    layers(LIMB, LIMB | WALL | PERSON | ground | cars)
}

impl Arena {
    fn is_empty(&self) -> bool {
        self.ground.is_none()
    }

    fn clear(&mut self) {
        for who in self.limbs.keys().copied().collect::<Vec<_>>() {
            self.take_out(who);
        }
        let rest = self.walls.drain().filter_map(|(_, wall)| wall);
        let rest = rest.chain(self.posts.drain().map(|(_, post)| post));
        let rest = rest.chain(self.movers.drain().map(|(_, mover)| mover.0));
        for entity in rest.chain(self.ground.take()).chain(self.ceiling.take()).collect::<Vec<_>>() {
            self.world.despawn(entity);
        }
    }

    /// Whether it is about this place, and not about the town outside a room.
    fn covers(&self, spot: Vec3) -> bool {
        (self.middle.x > INDOORS) == (spot.x > INDOORS) && self.middle.distance(spot) < REACH
    }

    fn open(&mut self, around: Vec3) {
        self.middle = Vec3::new(around.x.round(), 0.0, around.z.round());
        let ground = self.world.spawn((
            RigidBody::Static,
            Collider::cuboid(20_000.0, 40.0, 20_000.0),
            Position(Vec3::NEG_Y * 20.0),
            Friction::new(0.8),
            layers(GROUND, LIMB),
        ));
        self.ground = Some(ground.id());
        if around.x > INDOORS {
            let ceiling = self.world.spawn((
                RigidBody::Static,
                Collider::cuboid(4000.0, 40.0, 4000.0),
                Position(Vec3::Y * (CEILING + 20.0)),
                layers(WALL, LIMB),
            ));
            self.ceiling = Some(ceiling.id());
        }
    }

    fn take_out(&mut self, who: Entity) {
        let Some(limbs) = self.limbs.remove(&who) else { return };
        for entity in limbs.joints.into_iter().chain(limbs.bodies.into_iter().flatten()) {
            self.world.despawn(entity);
        }
    }

    /// Puts somebody in, falling or lying there for good.
    fn put_in(&mut self, who: Entity, doll: &Ragdoll) {
        if self.limbs.get(&who).is_some_and(|limbs| limbs.moving == doll.awake) {
            return;
        }
        self.take_out(who);
        let mut bodies = [None; PARTS];
        for part in (0..PARTS).filter(|part| doll.holders[*part].is_some()) {
            let place = doll.places[part];
            let (velocity, spin) = doll.speeds[part];
            let mut body = self.world.spawn((
                if doll.awake { RigidBody::Dynamic } else { RigidBody::Static },
                shape_of(part),
                Position(place.translation - self.middle),
                Rotation(place.rotation),
                Friction::new(0.7),
                Restitution::new(0.05),
                if doll.awake { limb_layers(doll) } else { layers(LIMB, LIMB) },
            ));
            if doll.awake {
                body.insert((
                    LinearVelocity(velocity),
                    AngularVelocity(spin),
                    LinearDamping(0.1),
                    AngularDamping(if doll.guide.is_some() { 0.2 } else { 1.5 }),
                    MaxLinearSpeed(if doll.living { FALLS_FASTEST } else { FASTEST }),
                    MaxAngularSpeed(20.0),
                    SleepingDisabled,
                ));
            }
            bodies[part] = Some(body.id());
        }
        let mut joints = Vec::new();
        for part in (1..PARTS).filter(|_| doll.awake) {
            let tie = tie(part);
            let (Some(on), Some(body)) = (bodies[tie.to], bodies[part]) else { continue };
            let damping = JointDamping { linear: 0.0, angular: 3.0 };
            let mut joint = match tie.bends {
                Bends::Ball { forwards, out, cone, twist } => {
                    let out = if part < ARMS { 0.0 } else { -out * side(part) };
                    let lean = Quat::from_rotation_x(out.to_radians())
                        * Quat::from_rotation_z(forwards.to_radians());
                    // The living have heads that are one with the torso.
                    let stiff = doll.living && part == HEAD;
                    let (cone, twist) = if stiff { (2.0, 2.0) } else { (cone, twist) };
                    let (cone, twist) = (cone.to_radians(), twist.to_radians());
                    self.world.spawn((
                        SphericalJoint::new(on, body)
                            .with_local_anchor1(tie.there)
                            .with_local_anchor2(tie.here)
                            .with_local_basis1(lean)
                            // Avian's cone is about an axis square to this one:
                            // Y, along the limb.
                            .with_twist_axis(Vec3::X)
                            .with_swing_limits(-cone, cone)
                            .with_twist_limits(-twist, twist)
                            .with_swing_compliance(1e-8)
                            .with_twist_compliance(1e-8),
                        damping,
                    ))
                }
                Bends::Hinge(low, high) => self.world.spawn((
                    RevoluteJoint::new(on, body)
                        .with_hinge_axis(Vec3::Z)
                        .with_local_anchor1(tie.there)
                        .with_local_anchor2(tie.here)
                        .with_angle_limits(low.to_radians(), high.to_radians())
                        .with_limit_compliance(1e-8),
                    damping,
                )),
            };
            // Arms are beside the torso and stay out of it; the others begin
            // within what they hang on.
            if !(ARMS..THIGHS).contains(&part) {
                joint.insert(JointCollisionDisabled);
            }
            joints.push(joint.id());
        }
        self.limbs.insert(who, Limbs { bodies, joints, moving: doll.awake });
    }

    /// The walls around a place.
    fn wall_up(&mut self, world: &CollisionWorld, around: Vec2, needed: &mut HashSet<IVec2>) {
        let from = ((around - 40.0) / TILE).floor().as_ivec2();
        let to = ((around + 40.0) / TILE).floor().as_ivec2();
        for x in from.x..=to.x {
            for y in from.y..=to.y {
                let tile = IVec2::new(x, y);
                needed.insert(tile);
                if self.walls.contains_key(&tile) {
                    continue;
                }
                let blocks = walls_in(world, tile);
                let middle = self.middle;
                let wall = (!blocks.is_empty()).then(|| {
                    let blocks = blocks.into_iter().map(|(at, size)| {
                        (at - middle, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z))
                    });
                    self.world
                        .spawn((
                            RigidBody::Static,
                            Collider::compound(blocks.collect()),
                            Position::default(),
                            Friction::new(0.5),
                            layers(WALL, LIMB),
                        ))
                        .id()
                });
                self.walls.insert(tile, wall);
            }
        }
    }

    /// Something that goes its own way and pushes the limp about.
    fn guide(&mut self, who: Entity, at: Vec3, turn: f32, own: u32, shape: impl FnOnce() -> Collider) {
        let seconds = 1.0 / STEPS_PER_SECOND;
        let to = at - self.middle;
        let rotation = Quat::from_rotation_y(turn);
        if let Some((entity, was, before)) = self.movers.get_mut(&who) {
            let moved = to - *was;
            let turned = (turn - *before + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            // Whoever is suddenly somewhere else does not sweep the street.
            let jumped = moved.length() > 40.0;
            let mut mover = self.world.entity_mut(*entity);
            let (from, facing) = if jumped { (to, rotation) } else { (*was, Quat::from_rotation_y(*before)) };
            let (velocity, spin) = if jumped { (Vec3::ZERO, 0.0) } else { (moved / seconds, turned / seconds) };
            mover.insert((
                Position(from),
                Rotation(facing),
                LinearVelocity(velocity),
                AngularVelocity(Vec3::Y * spin),
            ));
            (*was, *before) = (to, turn);
            return;
        }
        let mover = self.world.spawn((
            RigidBody::Kinematic,
            shape(),
            Position(to),
            Rotation(rotation),
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
            // Things slide off the paint.
            Friction::new(0.35),
            layers(own, LIMB),
            SleepingDisabled,
        ));
        self.movers.insert(who, (mover.id(), to, turn));
    }

    /// One step of the town.
    fn run(&mut self) {
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f64(1.0 / (STEPS_PER_SECOND as f64 * RUNS as f64)));
        self.world.insert_resource(time);
        for _ in 0..RUNS {
            self.world.run_schedule(Physics30);
        }
        self.world.clear_trackers();
    }

    /// Where the parts of somebody are now. False if the physics lost them.
    fn read(&self, who: Entity, doll: &mut Ragdoll) -> bool {
        let Some(limbs) = self.limbs.get(&who) else { return false };
        let (mut places, mut speeds) = (doll.places, doll.speeds);
        for part in 0..PARTS {
            let Some(body) = limbs.bodies[part].and_then(|body| self.world.get_entity(body).ok()) else {
                continue;
            };
            let (Some(at), Some(turn)) = (body.get::<Position>(), body.get::<Rotation>()) else { return false };
            let (Some(velocity), Some(spin)) = (body.get::<LinearVelocity>(), body.get::<AngularVelocity>())
            else {
                return false;
            };
            if !(at.is_finite() && turn.is_finite() && velocity.is_finite() && spin.is_finite()) {
                return false;
            }
            places[part] = Transform::from_translation(at.0 + self.middle).with_rotation(turn.0.normalize());
            speeds[part] = (velocity.0, spin.0);
        }
        (doll.places, doll.speeds) = (places, speeds);
        doll.join();
        if doll.living && doll.guide.is_none() {
            // Whoever hits the ground hard is pressed into it for a moment,
            // which nobody shall see.
            let deep = -living::lowest(&doll.places) - PRESSED;
            if deep > 0.0 {
                doll.places.iter_mut().for_each(|place| place.translation.y += deep);
            }
        }
        true
    }

    fn push_over(&mut self, who: Entity, push: Vec3) {
        let Some(limbs) = self.limbs.get(&who) else { return };
        for (part, share) in [(TRUNK, 1.0), (HEAD, 1.0), (HIPS, 0.4)] {
            let body = limbs.bodies[part].and_then(|body| self.world.get_entity_mut(body).ok());
            if let Some(mut velocity) = body.and_then(|body| body.into_mut::<LinearVelocity>()) {
                velocity.0 += push * share;
            }
        }
    }

    fn each_body(&mut self, who: Entity, mut change: impl FnMut(&mut EntityWorldMut)) {
        let Some(limbs) = self.limbs.get(&who) else { return };
        for body in limbs.bodies.into_iter().flatten() {
            if let Ok(mut body) = self.world.get_entity_mut(body) {
                change(&mut body);
            }
        }
    }
}

/// Boxes that fill what is solid in a square: middle and size.
fn walls_in(world: &CollisionWorld, tile: IVec2) -> Vec<(Vec3, Vec3)> {
    let corner = tile.as_vec2() * TILE;
    let height = |x: usize, y: usize| {
        let cell = corner + Vec2::new(x as f32, y as f32) * CELL;
        ((wall_at(world, cell + CELL / 2.0) / 2.0).ceil() as u32 * 2)
            .min(HIGHEST_WALL as u32)
    };
    let mut heights = [[0; CELLS]; CELLS];
    for (y, row) in heights.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = height(x, y);
        }
    }
    let mut blocks = Vec::new();
    for y in 0..CELLS {
        for x in 0..CELLS {
            let high = heights[y][x];
            if high == 0 {
                continue;
            }
            let wide = (x..CELLS).take_while(|x| heights[y][*x] == high).count();
            let long = (y..CELLS).take_while(|y| heights[*y][x..x + wide].iter().all(|cell| *cell == high)).count();
            for row in &mut heights[y..y + long] {
                row[x..x + wide].fill(0);
            }
            let size = Vec3::new(wide as f32 * CELL, high as f32, long as f32 * CELL);
            let low = Vec3::new(corner.x + x as f32 * CELL, 0.0, corner.y + y as f32 * CELL);
            blocks.push((low + size / 2.0, size));
        }
    }
    blocks
}

/// Bonnet, cabin and boot, standing on the street.
fn car_shape(vehicle: &Vehicle) -> Collider {
    const CLEARANCE: f32 = 1.5;
    let half = vehicle.half;
    let block = |from: f32, to: f32, high: f32| {
        let size = Vec3::new((to - from) * half.x, high - CLEARANCE, half.y * 2.0);
        let at = Vec3::new((from + to) / 2.0 * half.x, CLEARANCE + size.y / 2.0, 0.0);
        (at, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z))
    };
    if !vehicle.has_deck() {
        let high = if vehicle.spec.flies() { vehicle.roof.clamp(14.0, 60.0) } else { 15.0 };
        return Collider::compound(vec![block(-1.0, 1.0, high)]);
    }
    let heights = vehicle.shape.0;
    let along = |piece: usize| piece as f32 / heights.len() as f32 * 2.0 - 1.0;
    let mut blocks = Vec::new();
    let mut first = 0;
    for piece in 1..=heights.len() {
        if piece == heights.len() || (heights[piece] - heights[first]).abs() > 1.5 {
            let high = heights[first..piece].iter().copied().fold(CLEARANCE + 4.0, f32::max);
            blocks.push(block(along(first), along(piece), high));
            first = piece;
        }
    }
    Collider::compound(blocks)
}

/// The vehicle that a point is in, or right on top of.
fn vehicle_at<'a>(
    vehicles: &'a [(Entity, &Vehicle)],
    spot: Vec3,
    margin: f32,
    above: f32,
) -> Option<&'a (Entity, &'a Vehicle)> {
    vehicles.iter().find(|(_, car)| {
        let top = if car.has_deck() { car.top(spot.xz()) } else { 15.0 };
        car.covers(spot.xz(), margin) && spot.y < top + above
    })
}

/// Those whose knees have given way get a body for each limb. Runs once limbs
/// have come off, so that only what is left falls.
#[allow(clippy::type_complexity)]
pub fn go_limp(
    mut commands: Commands,
    world: Res<CollisionWorld>,
    mut fallen: Query<(Entity, &mut Ped, &mut Stepped), Without<Ragdoll>>,
    flesh: Query<(Entity, &Flesh, &ChildOf)>,
    joints: Query<&Joint>,
    stumps: Query<(), With<Stump>>,
    children: Query<&Children>,
    places: Query<(&Transform, Option<&Stepped>, Option<&ChildOf>), Without<Ped>>,
) {
    let mut rng = rand::thread_rng();
    for (who, mut ped, mut root) in &mut fallen {
        let Some(throw) = ped.bypass_change_detection().goes_limp() else { continue };
        let figure = ped.figure();
        let below = |mut entity: Entity| {
            // Up to the figure; the figure itself turns while they roll.
            let mut place = Transform::IDENTITY;
            while let Ok((at, stepped, parent)) = places.get(entity) {
                place = *stepped.map_or(at, Stepped::target) * place;
                match parent {
                    Some(parent) if parent.parent() != who => entity = parent.parent(),
                    _ => break,
                }
            }
            place
        };
        let stands = *root.target();
        let mut doll = Ragdoll::new([stands; PARTS], [None; PARTS]);
        // From now on the root only says where they are.
        let ground = Transform { translation: stands.translation * Vec3::new(1.0, 0.0, 1.0), ..stands };
        root.jump(ground);
        let back = ground.compute_affine().inverse();
        let mut moved = HashSet::new();
        for (mesh, flesh, parent) in &flesh {
            if flesh.owner != figure {
                continue;
            }
            if flesh.spare {
                commands.entity(mesh).try_despawn();
                continue;
            }
            let joint = parent.parent();
            let part = part_of(flesh.limb, joints.get(joint).is_ok_and(Joint::is_shin));
            let holder = *doll.holders[part].get_or_insert_with(|| {
                doll.places[part] = stands * below(joint);
                commands
                    .spawn((Stepped::new(Transform::IDENTITY), Transform::default(), Visibility::default()))
                    .id()
            });
            // With what is on it: the flesh where a limb was.
            let on_torso = part <= HIPS;
            let rest = children.get(joint).into_iter().flatten().copied().filter(|child| {
                let low = places.get(*child).is_ok_and(|(at, ..)| at.translation.y < -1.0);
                stumps.contains(*child) && (!on_torso || part == if low { HIPS } else { TRUNK })
            });
            for child in rest.chain([mesh]).filter(|child| moved.insert(*child)) {
                commands.entity(child).insert(ChildOf(holder));
            }
        }
        // What was not there keeps the place it would have.
        for part in [HEAD, HIPS] {
            if doll.holders[part].is_none() {
                doll.places[part] = doll.places[TRUNK];
            }
        }
        doll.join();
        doll.step_off_walls(&world, ground.translation.xz());
        // The bare joints are not needed any longer.
        for child in children.get(figure).into_iter().flatten() {
            commands.entity(*child).try_despawn();
        }
        commands
            .entity(figure)
            .insert((Transform::default(), Stepped::new(Transform::default())));
        for part in 0..PARTS {
            let Some(holder) = doll.holders[part] else { continue };
            let local = Transform::from_matrix((back * doll.places[part].compute_affine()).into());
            commands.entity(holder).insert((Stepped::new(local), local, ChildOf(figure)));
        }
        doll.send(&throw, &mut rng);
        commands.entity(who).insert(doll);
    }
}

/// One step for all who are limp, and the figures follow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fall_limp(
    mut commands: Commands,
    mut arena: ResMut<Arena>,
    world: Res<CollisionWorld>,
    player: Res<PlayerState>,
    driving: Res<DrivingState>,
    mut effects: MessageWriter<Effect>,
    vehicles: Query<(Entity, &Vehicle)>,
    people: Query<(Entity, &Ped), Without<Ragdoll>>,
    mut dolls: Query<(Entity, Option<&mut Ped>, &mut Stepped, &mut Ragdoll)>,
    mut holders: Query<&mut Stepped, Without<Ragdoll>>,
) {
    let arena = &mut *arena;
    if arena.is_empty() && dolls.is_empty() {
        return;
    }
    let indoors = player.x > INDOORS;
    let here = |doll: &Ragdoll| (doll.middle().x > INDOORS) == indoors;
    let cars: Vec<(Entity, &Vehicle)> =
        vehicles.iter().filter(|(_, car)| !indoors && !car.airborne() && car.depth > -3.0).collect();

    // A car, or the player's feet, stir those who lie there.
    let walks = driving.active.is_none() && player.z < 10.0 && player.vel.length() > 0.5 && !player.swimming();
    let mut stirred = Vec::new();
    for (.., mut doll) in &mut dolls {
        if doll.awake || !here(&doll) {
            continue;
        }
        let moves = |car: &&(Entity, &Vehicle)| car.1.motion.speed() > 1.0;
        let near = |spot: Vec3| {
            let by_car = cars.iter().filter(moves).any(|(_, car)| {
                car.covers(spot.xz(), 5.0 + car.motion.speed() * 1.5) && spot.y < car.top(spot.xz()) + 6.0
            });
            by_car || walks && spot.y < 30.0 && spot.xz().distance(player.position()) < 8.0
        };
        // What they lay on is gone.
        let dropped = doll.on.is_some_and(|(car, at)| {
            vehicles.get(car).map_or(true, |(_, car)| car.position.distance(at) > 0.5)
        });
        if dropped || doll.spots().any(near) {
            doll.wake();
            stirred.push(doll.middle());
        }
    }
    // And with them whoever lies on them.
    while let Some(spot) = stirred.pop() {
        for (.., mut doll) in &mut dolls {
            let on_top = doll.middle().y > spot.y + 1.0 && doll.middle().distance(spot) < 24.0;
            if !doll.awake && on_top && here(&doll) {
                doll.wake();
                stirred.push(doll.middle());
            }
        }
    }

    let mut awake: Vec<(Entity, u32, Vec3)> = dolls
        .iter()
        .filter(|(.., doll)| doll.awake && here(doll))
        .map(|(who, _, _, doll)| (who, doll.age, doll.middle()))
        .collect();
    // The one who has moved longest comes first.
    awake.sort_by_key(|(_, age, _)| std::cmp::Reverse(*age));
    let mut too_many = awake.len().saturating_sub(MOST_AWAKE);
    awake.retain(|(who, ..)| {
        let Some((_, ped, _, mut doll)) = dolls.get_mut(*who).ok().filter(|_| too_many > 0) else { return true };
        if !doll.is_down() {
            return true;
        }
        too_many -= 1;
        doll.awake = false;
        if let (false, Some(mut ped)) = (std::mem::replace(&mut doll.rested, true), ped) {
            ped.lies_dead(&mut effects);
        }
        false
    });
    if awake.is_empty() {
        arena.clear();
        return;
    }
    if !arena.is_empty() && !arena.covers(awake[0].2) {
        arena.clear();
    }
    if arena.is_empty() {
        arena.open(awake[0].2);
    }

    // Who takes part, and what is around them.
    let close = |at: Vec3, reach: f32| awake.iter().any(|(_, _, spot)| spot.distance(at) < reach);
    let mut present = HashSet::new();
    let mut tiles = HashSet::new();
    for (who, _, _, mut doll) in &mut dolls {
        if !here(&doll) || !doll.awake && !close(doll.middle(), 80.0) {
            continue;
        }
        present.insert(who);
        if doll.awake {
            arena.wall_up(&world, doll.ground(), &mut tiles);
            // The living swim, or drift on the water.
            let sinking = !doll.living && world.in_sea(doll.ground()) && doll.middle().y < 12.0;
            // Whoever is hit begins in the middle of the car.
            // And whoever a car drives right over is pressed into it.
            let within = |margin: f32| doll.spots().filter(|spot| vehicle_at(&cars, *spot, margin, margin).is_some()).count();
            let inside = if doll.clear { within(-2.0) >= PARTS / 2 + 1 } else { within(-1.0) > 0 };
            if (sinking, !inside) != (doll.sinking, doll.clear) {
                (doll.sinking, doll.clear) = (sinking, !inside);
                let layers = limb_layers(&doll);
                arena.each_body(who, |body| {
                    body.insert(layers);
                    if sinking {
                        body.insert((GravityScale(0.2), LinearDamping(2.5)));
                    }
                });
            }
        }
        arena.put_in(who, &doll);
        if let Some(goal) = doll.guide.filter(|_| doll.awake) {
            let push = (goal - doll.middle()) * STEPS_PER_SECOND - doll.speeds[TRUNK].0;
            arena.each_body(who, |body| {
                if let Some(mut velocity) = body.get_mut::<LinearVelocity>() {
                    velocity.0 += push;
                }
            });
        }
        if doll.awake && !doll.clear {
            // Out of it on the nearest side, and up.
            let way = vehicle_at(&cars, doll.middle(), 6.0, 2.0).map(|(_, car)| {
                let off = Transform::from_rotation(Quat::from_rotation_y(car.motion.heading.to_radians()))
                    .compute_affine()
                    .inverse()
                    .transform_vector3(doll.middle() - car.position.extend(0.0).xzy());
                let turn = Quat::from_rotation_y(car.motion.heading.to_radians());
                turn * Vec3::Z * if off.z < 0.0 { -1.0 } else { 1.0 }
            });
            if let Some(way) = way {
                arena.each_body(who, |body| {
                    if let Some(mut velocity) = body.get_mut::<LinearVelocity>() {
                        velocity.0 += way * 14.0 + Vec3::Y * 12.0;
                    }
                });
            }
        }
    }
    for who in arena.limbs.keys().copied().filter(|who| !present.contains(who)).collect::<Vec<_>>() {
        arena.take_out(who);
    }
    let far_walls: Vec<IVec2> = arena.walls.keys().copied().filter(|tile| !tiles.contains(tile)).collect();
    for tile in far_walls {
        if let Some(wall) = arena.walls.remove(&tile).flatten() {
            arena.world.despawn(wall);
        }
    }
    let flat = |at: Vec2, height: f32| Vec3::new(at.x, height, at.y);
    for (number, post) in world.posts.iter().enumerate() {
        let there = post.standing && !indoors && close(flat(post.at, 0.0), 150.0);
        if there && !arena.posts.contains_key(&number) {
            let post = arena.world.spawn((
                RigidBody::Static,
                Collider::cylinder(post.radius.max(1.0), 60.0),
                Position(flat(post.at, 30.0) - arena.middle),
                layers(WALL, LIMB),
            ));
            let post = post.id();
            arena.posts.insert(number, post);
        } else if !there {
            if let Some(post) = arena.posts.remove(&number) {
                arena.world.despawn(post);
            }
        }
    }
    let mut movers = HashSet::new();
    for (entity, car) in &cars {
        let reach = car.half.x + 60.0 + car.motion.speed() * 3.0;
        if close(flat(car.position, 0.0), reach.max(100.0)) {
            movers.insert(*entity);
            let at = flat(car.position, car.altitude);
            arena.guide(*entity, at, car.motion.heading.to_radians(), CAR, || car_shape(car));
        }
    }
    // Their hips are where they stand, so nothing is swept off the ground.
    let person = || Collider::capsule_endpoints(3.6, Vec3::Y * 5.0, Vec3::Y * 28.0);
    let standing = people.iter().filter(|(_, ped)| ped.alive()).map(|(who, ped)| (who, ped.position, ped.z));
    let on_foot = driving.active.is_none() && !player.down();
    let player = on_foot.then(|| (Entity::PLACEHOLDER, player.position(), player.z));
    for (who, at, height) in standing.chain(player) {
        if close(flat(at, 15.0), 70.0) {
            movers.insert(who);
            arena.guide(who, flat(at, height), 0.0, PERSON, person);
        }
    }
    for gone in arena.movers.keys().copied().filter(|who| !movers.contains(who)).collect::<Vec<_>>() {
        if let Some((mover, ..)) = arena.movers.remove(&gone) {
            arena.world.despawn(mover);
        }
    }

    arena.run();

    for (who, mut ped, mut root, mut doll) in &mut dolls {
        if !doll.awake || !present.contains(&who) {
            continue;
        }
        let known = arena.read(who, &mut doll);
        doll.age = if doll.guide.is_some() { 0 } else { doll.age + 1 };
        let middle = doll.middle();
        if doll.sinking && middle.y < DROWNED {
            arena.take_out(who);
            commands.entity(who).try_despawn();
            continue;
        }
        let lost = !known || middle.y < -12.0 && !doll.sinking;
        let there = |part: &usize| doll.holders[*part].is_some();
        let fastest = (0..PARTS)
            .filter(there)
            .map(|part| doll.speeds[part].0.length().max(doll.speeds[part].1.length() * 6.0))
            .fold(0.0, f32::max);
        doll.still = if fastest < STILL_SPEED { doll.still + 1 } else { 0 };
        if doll.age > TIRED && !doll.sinking {
            // Whatever still trembles calms down.
            let tired = (doll.age - TIRED) as f32 * 0.08;
            arena.each_body(who, |body| {
                body.insert((LinearDamping(0.1 + tired), AngularDamping(1.5 + tired)));
            });
        }
        let settles = doll.still >= STILL_STEPS || doll.age >= LONGEST && !doll.sinking;
        if settles && !lost && doll.pushed < PUSHES && doll.stands() {
            // Harder each time, at the shoulders, and up out of the gap.
            doll.pushed += 1;
            (doll.still, doll.age) = (0, doll.age.min(TIRED));
            let force = doll.pushed as f32 * 25.0;
            let way = doll.way_down(&world) * (60.0 + force);
            arena.push_over(who, Vec3::new(way.x, force, way.y));
        }
        if lost || doll.still >= STILL_STEPS || doll.age >= LONGEST && !doll.sinking {
            if lost {
                // Never seen, but nobody may vanish below the street.
                let low = doll.spots().map(|spot| spot.y).fold(f32::MAX, f32::min);
                let lift = (2.0 - low).max(0.0);
                doll.places.iter_mut().for_each(|place| place.translation.y += lift);
                warn!("somebody limp got lost at {middle}");
            }
            doll.awake = false;
            doll.on = vehicle_at(&cars, middle, 2.0, 12.0)
                .filter(|_| middle.y > 8.0)
                .map(|(car, vehicle)| (*car, vehicle.position));
        }

        let hips = doll.places[HIPS].transform_point(middle_of(HIPS));
        let height = (hips.y - 4.0).max(0.0);
        if let Some(ped) = &mut ped {
            ped.limp_at(hips.xz(), height, fastest > 60.0 && hips.y > 9.0);
            if !doll.awake && !std::mem::replace(&mut doll.rested, true) {
                ped.lies_dead(&mut effects);
            }
        }
        let mut ground = *root.target();
        ground.translation = flat(hips.xz(), if doll.living { height } else { 0.0 });
        root.set(ground);
        let back = ground.compute_affine().inverse();
        for part in 0..PARTS {
            if let Some(mut holder) = doll.holders[part].and_then(|holder| holders.get_mut(holder).ok()) {
                holder.set(Transform::from_matrix((back * doll.places[part].compute_affine()).into()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Paint;
    use crate::audio::GameAudio;
    use crate::cities::City;
    use crate::gore::{Hit, Slain};
    use crate::npcs::{Cause, Harm, NewPed, PedKind};
    use crate::settings::Settings;
    use crate::weapons::{Shot, WeaponState};

    /// Open ground in Seaside City.
    const GROUND_THERE: Vec2 = Vec2::new(4200.0, 6500.0);

    fn town() -> App {
        let mut app = App::new();
        let mut player = PlayerState::default();
        player.place(GROUND_THERE + Vec2::new(0.0, 200.0), 0.0);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<Paint>()
            .insert_resource(crate::modelfmt::load_model_cache())
            .init_resource::<crate::library::LibraryStore>()
            .insert_resource(crate::world::town_collision())
            .insert_resource(GameAudio::silent())
            .insert_resource(player)
            .insert_resource(Settings::default())
            .init_resource::<Arena>()
            .init_resource::<DrivingState>()
            .init_resource::<crate::clock::Clock>()
            .init_resource::<crate::crime::Crime>()
            .init_resource::<WeaponState>()
            .init_resource::<crate::escape::Escape>()
            .init_resource::<crate::squads::Squads>()
            .init_resource::<crate::backup::Backup>()
            .add_message::<Harm>()
            .add_message::<NewPed>()
            .add_message::<Effect>()
            .add_message::<Shot>()
            .add_message::<crate::chatter::Provoked>()
            .add_message::<Slain>()
            .add_systems(
                Update,
                (
                    crate::steps::begin_step,
                    crate::npcs::spawn_arrivals,
                    crate::npcs::suffer,
                    crate::npcs::live,
                    go_limp,
                    fall_limp,
                    crate::rig::pose_joints,
                )
                    .chain(),
            );
        app
    }

    fn somebody(app: &mut App, at: Vec2) -> Entity {
        let before: HashSet<Entity> = everybody(app);
        app.world_mut().write_message(NewPed::indoors(PedKind::Man(0), at, 0.0));
        app.update();
        *everybody(app).difference(&before).next().unwrap()
    }

    fn everybody(app: &mut App) -> HashSet<Entity> {
        app.world_mut().query_filtered::<Entity, With<Ped>>().iter(app.world()).collect()
    }

    fn kill(app: &mut App, target: Entity, cause: Cause, push: Vec2) {
        let at = app.world().get::<Ped>(target).unwrap().position;
        let hit = matches!(cause, Cause::Blow { .. }).then(|| Hit { at: at.extend(24.0), way: Vec3::X, tears: false });
        app.world_mut().write_message(Harm { target, cause, push, by_player: false, hit });
    }

    const DEADLY: Cause = Cause::Blow { damage: 99.0 };

    fn doll(app: &App, who: Entity) -> &Ragdoll {
        app.world().get::<Ragdoll>(who).expect("limp")
    }

    /// Steps until everybody lies still.
    fn rest(app: &mut App, who: Entity) -> u32 {
        for step in 0..600 {
            app.update();
            if app.world().get::<Ragdoll>(who).is_some_and(|doll| !doll.awake) {
                return step;
            }
        }
        panic!("never still: {:?}", doll(app, who).speeds);
    }

    fn spread(doll: &Ragdoll) -> (Vec3, Vec3) {
        let spots: Vec<Vec3> = doll.spots().collect();
        (spots.iter().copied().fold(Vec3::MAX, Vec3::min), spots.iter().copied().fold(Vec3::MIN, Vec3::max))
    }

    /// How deep one part is within another, at most.
    fn sunk(one: &Ragdoll, other: &Ragdoll) -> f32 {
        let mut deepest = 0.0f32;
        for a in 0..PARTS {
            for b in 0..PARTS {
                let (at, to) = (one.places[a], other.places[b]);
                let contacts = avian3d::collision::collider::contact_query::contact(
                    &shape_of(a), at.translation, at.rotation, &shape_of(b), to.translation, to.rotation, 0.0,
                );
                if let Ok(Some(contact)) = contacts {
                    deepest = deepest.max(contact.penetration);
                }
            }
        }
        deepest
    }

    #[test]
    fn who_is_shot_buckles_goes_limp_and_lies_on_the_ground_in_one_piece() {
        let mut app = town();
        for number in 0..12 {
            let who = somebody(&mut app, GROUND_THERE + Vec2::X * 90.0 * (number % 4) as f32);
            kill(&mut app, who, DEADLY, Vec2::ZERO);
            app.update();
            assert!(app.world().get::<Ragdoll>(who).is_none(), "the knees first");
            let stood = app.world().get::<Ped>(who).unwrap().position;
            while app.world().get::<Ragdoll>(who).is_none() {
                app.update();
            }
            let leap = doll(&app, who).ground().distance(stood);
            assert!(leap < 8.0, "leaps {leap} on open ground");
            let steps = rest(&mut app, who);
            let doll = doll(&app, who);
            let (low, high) = spread(doll);
            println!("{steps} steps, {low} .. {high}");
            assert!(low.y > 0.3 && high.y < 13.0, "lies flat: {low} {high}");
            assert!(steps > 12 && steps < 260);
            assert!((high - low).length() > 15.0, "not in a heap");
            let ped = app.world().get::<Ped>(who).unwrap();
            assert!(!ped.alive() && !ped.thrown() && ped.position.distance(doll.ground()) < 12.0);
            for part in 1..PARTS {
                let tie = tie(part);
                let (there, here) = (doll.places[tie.to], doll.places[part]);
                assert!(there.transform_point(tie.there).distance(here.transform_point(tie.here)) < 0.01);
            }
            // Knees do not bend forwards.
            for leg in 0..2 {
                let bend = doll.places[THIGHS + leg].rotation.inverse() * doll.places[SHINS + leg].rotation;
                let angle = (bend * Vec3::X).y.atan2((bend * Vec3::X).x).to_degrees();
                assert!(angle < 15.0, "{angle}");
            }
            app.world_mut().entity_mut(who).despawn();
            app.update();
            assert!(app.world().resource::<Arena>().is_empty(), "nothing is left behind");
        }
    }

    #[test]
    fn whoever_is_thrown_stops_at_walls() {
        let mut app = town();
        let collision = crate::world::town_collision();
        let mut tried = 0;
        for number in 0..3000 {
            let way = Vec2::from_angle(number as f32);
            let at = Vec2::new(3000.0 + (number * 97 % 3000) as f32, 3500.0 + (number * 61 % 4000) as f32);
            let spot = |far: i32, side: f32| at + way * far as f32 + way.perp() * side;
            let clear = |from: i32, to: i32| {
                (from..to).step_by(4).all(|far| {
                    [-9.0, 0.0, 9.0].into_iter().all(|side| {
                        let spot = spot(far, side);
                        !collision.blocked(spot.x, spot.y)
                    })
                })
            };
            let walled = (0..80).step_by(4).any(|far| {
                [-8.0, 0.0, 8.0].into_iter().all(|side| {
                    let spot = spot(far, side);
                    collision.solid(spot.x, spot.y)
                })
            });
            if tried == 24 || !clear(-20, 36) || !walled {
                continue;
            }
            tried += 1;
            app.world_mut().resource_mut::<PlayerState>().place(at - way * 60.0, 0.0);
            let who = somebody(&mut app, at);
            kill(&mut app, who, Cause::Blast, way * 9.0);
            rest(&mut app, who);
            let deep = doll(&app, who)
                .spots()
                .filter(|spot| (-6..=6).step_by(6).all(|x| (-6..=6).step_by(6).all(|y| {
                    let spot = *spot + Vec3::new(x as f32, 0.0, y as f32);
                    collision.solid(spot.x, spot.z) && spot.y < collision.height_at(spot.xz()) - 2.0
                })))
                .count();
            assert_eq!(deep, 0, "in the wall at {at}");
        }
        assert!(tried >= 20, "{tried}");
    }

    #[test]
    fn they_do_not_sink_into_each_other_and_a_dozen_is_quick() {
        let mut app = town();
        let all: Vec<Entity> = (0..12)
            .map(|number| somebody(&mut app, GROUND_THERE + Vec2::new(number as f32 % 4.0, (number / 4) as f32) * 13.0))
            .collect();
        for who in &all {
            kill(&mut app, *who, DEADLY, Vec2::ZERO);
        }
        let mut slowest = 0.0f32;
        let start = std::time::Instant::now();
        for _ in 0..330 {
            let step = std::time::Instant::now();
            app.update();
            slowest = slowest.max(step.elapsed().as_secs_f32() * 1000.0);
        }
        println!("{:.2} ms a step, {slowest:.1} at most", start.elapsed().as_secs_f32() * 1000.0 / 330.0);
        let mut deepest = 0.0f32;
        for (number, one) in all.iter().enumerate() {
            assert!(!doll(&app, *one).awake);
            for other in &all[..number] {
                deepest = deepest.max(sunk(doll(&app, *one), doll(&app, *other)));
            }
        }
        println!("{deepest} deep");
        assert!(deepest < 1.5, "{deepest}");
    }

    #[test]
    fn a_blast_among_a_crowd_leaves_nobody_standing_or_in_the_air() {
        let mut app = town();
        let all: Vec<Entity> = (0..50)
            .map(|number| somebody(&mut app, GROUND_THERE + Vec2::new((number % 8) as f32, (number / 8) as f32) * 14.0))
            .collect();
        for (number, who) in all.iter().enumerate() {
            kill(&mut app, *who, Cause::Blast, Vec2::from_angle(number as f32) * 4.0);
        }
        let (mut slowest, start) = (0.0f32, std::time::Instant::now());
        for _ in 0..330 {
            let step = std::time::Instant::now();
            app.update();
            slowest = slowest.max(step.elapsed().as_secs_f32() * 1000.0);
        }
        println!("crowd: {:.2} ms a step, {slowest:.1} at most", start.elapsed().as_secs_f32() * 1000.0 / 330.0);
        let mut limp = 0;
        for who in &all {
            let ped = app.world().get::<Ped>(*who).unwrap();
            assert!(!ped.alive() && !ped.thrown());
            let Some(doll) = app.world().get::<Ragdoll>(*who) else { continue };
            limp += 1;
            let (low, high) = spread(doll);
            assert!(!doll.awake && low.y < 14.0 && high.y < 24.0, "{low} {high}");
        }
        println!("{limp} limp");
        assert!(limp >= 30);
    }

    #[test]
    fn nobody_is_thrown_out_of_a_room() {
        let mut app = town();
        for room in 0..6 {
            let plan = crate::interiors::read_plan(room).unwrap();
            app.world_mut().resource_mut::<CollisionWorld>().add_room(plan);
        }
        let mut upright = 0;
        let seats = |app: &App, spot: Vec2| app.world().resource::<CollisionWorld>().height_at(spot);
        for room in 0..6 {
            let door = crate::interiors::entrance(room);
            // Squares that can be reached from the door.
            let mut inside = HashSet::from([IVec2::ZERO]);
            let mut next = vec![IVec2::ZERO];
            while let Some(square) = next.pop() {
                for way in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                    let to = square + way;
                    // Furniture does not end a room.
                    if seats(&app, door + to.as_vec2() * 2.0) < 60.0 && inside.insert(to) {
                        next.push(to);
                    }
                }
            }
            assert!(inside.len() < 60_000, "room {room} has a hole: {}", inside.len());
            app.world_mut().resource_mut::<PlayerState>().place(door, 270.0);
            for number in 0..8 {
                let way = Vec2::from_angle(rand::thread_rng().gen_range(0.0..6.28));
                let mut from = door;
                // Every second one stands with their back to a wall.
                let free = |app: &App, at: Vec2| {
                    let world = app.world().resource::<CollisionWorld>();
                    !crate::player::blocked_at(world, at.x, at.y, crate::paths::WIDTH)
                };
                while number % 2 == 1 && free(&app, from + way) {
                    from += way;
                }
                let who = somebody(&mut app, from);
                kill(&mut app, who, Cause::Blast, way * 16.0);
                let mut highest: f32 = 0.0;
                while app.world().get::<Ragdoll>(who).is_none_or(|doll| doll.awake) {
                    app.update();
                    if let Some(doll) = app.world().get::<Ragdoll>(who) {
                        highest = highest.max(spread(doll).1.y);
                        assert!(doll.pushed <= PUSHES && doll.age <= LONGEST, "never still");
                    }
                }
                let lies = doll(&app, who).ground();
                assert!(inside.contains(&((lies - door) / 2.0).round().as_ivec2()), "room {room}: {}", lies - door);
                assert!(highest < 71.0, "through the ceiling: {highest}");
                upright += usize::from(doll(&app, who).stands());
                app.world_mut().entity_mut(who).despawn();
            }
        }
        // Shot between the furniture, where they fall slowly.
        for room in 0..6 {
            let door = crate::interiors::entrance(room);
            app.world_mut().resource_mut::<PlayerState>().place(door, 270.0);
            let world = app.world().resource::<CollisionWorld>();
            let free = |at: &Vec2| !crate::player::blocked_at(world, at.x, at.y, crate::paths::WIDTH);
            let narrow = |at: &Vec2| {
                let around = (0..8).map(|number| *at + Vec2::from_angle(number as f32 * 0.785) * 8.0);
                around.filter(|spot| world.solid(spot.x, spot.y)).count() > 2
            };
            let spots: Vec<Vec2> = (0..4000)
                .map(|number| door + Vec2::new((number % 63) as f32 - 31.0, (number / 63) as f32 - 5.0) * 4.0)
                .filter(|at| at.distance(door) < 150.0 && free(at) && narrow(at))
                .collect();
            for _ in 0..4 {
                let Some(at) = spots.get(rand::thread_rng().gen_range(0..spots.len().max(1))) else { continue };
                let who = somebody(&mut app, *at);
                kill(&mut app, who, DEADLY, Vec2::ZERO);
                rest(&mut app, who);
                upright += usize::from(doll(&app, who).stands());
                app.world_mut().entity_mut(who).despawn();
            }
        }
        assert_eq!(upright, 0, "stand there dead");
    }

    #[test]
    fn they_lie_on_cars_and_are_pushed_by_them() {
        let mut app = town();
        let car = crate::vehicles::tests::test_car(GROUND_THERE, Vec2::ZERO);
        let (roof, half) = (car.roof, car.half);
        let car = app.world_mut().spawn(car).id();
        let who = somebody(&mut app, GROUND_THERE + Vec2::new(-half.x - 30.0, 0.0));
        kill(&mut app, who, Cause::Blast, Vec2::X * 4.0);
        rest(&mut app, who);
        let spots: Vec<Vec3> = doll(&app, who).spots().collect();
        println!("roof {roof} half {half} {spots:?}");
        let inside = |app: &App, who: Entity| {
            let car = app.world().get::<Vehicle>(car).unwrap();
            doll(app, who).spots().filter(|spot| car.covers(spot.xz(), -2.0) && spot.y < car.top(spot.xz()) - 2.0).count()
        };
        assert_eq!(inside(&app, who), 0);
        // Now it drives over where they lie.
        let lies = doll(&app, who).ground();
        {
            let mut car = app.world_mut().get_mut::<Vehicle>(car).unwrap();
            car.position = lies - Vec2::X * (half.x + 60.0);
            car.motion.velocity = Vec2::X * 6.0;
        }
        for _ in 0..40 {
            app.world_mut().get_mut::<Vehicle>(car).unwrap().position.x += 6.0;
            app.update();
        }
        assert!(doll(&app, who).ground().distance(lies) > 15.0, "pushed");
        app.world_mut().get_mut::<Vehicle>(car).unwrap().motion.velocity = Vec2::ZERO;
        rest(&mut app, who);
        assert!(inside(&app, who) <= 1, "{}", inside(&app, who));
        assert!(spread(doll(&app, who)).0.y > 0.0);
    }

    #[test]
    fn a_car_that_hits_somebody_does_not_keep_them_inside() {
        let mut app = town();
        for number in 0..10 {
            let speed = 5.0 + number as f32;
            let car = crate::vehicles::tests::test_car(GROUND_THERE, Vec2::X * speed);
            let half = car.half;
            let car = app.world_mut().spawn(car).id();
            let who = somebody(&mut app, GROUND_THERE + Vec2::new(half.x + 2.0, 0.0));
            let push = if number % 2 == 0 { Vec2::X * speed * 1.2 } else { -Vec2::X * speed * 1.1 };
            kill(&mut app, who, Cause::Car, push);
            for _ in 0..25 {
                app.world_mut().get_mut::<Vehicle>(car).unwrap().position.x += speed;
                app.update();
            }
            app.world_mut().get_mut::<Vehicle>(car).unwrap().motion.velocity = Vec2::ZERO;
            rest(&mut app, who);
            let vehicle = app.world().get::<Vehicle>(car).unwrap();
            let inside = doll(&app, who)
                .spots()
                .filter(|spot| vehicle.covers(spot.xz(), -2.0) && spot.y < vehicle.top(spot.xz()) - 2.0)
                .count();
            assert!(inside <= 1, "{inside} parts at {speed}");
            app.world_mut().despawn(car);
            app.world_mut().despawn(who);
        }
    }

    #[test]
    fn the_waist_is_where_the_flames_should_be() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = town();
        let who = somebody(&mut app, GROUND_THERE);
        kill(&mut app, who, Cause::Blast, Vec2::X * 6.0);
        let mut highest: f32 = 0.0;
        for _ in 0..60 {
            app.update();
            if app.world().get::<Ragdoll>(who).is_none() {
                continue;
            }
            let hips = doll(&app, who).places[HIPS].transform_point(middle_of(HIPS));
            let seen = app
                .world_mut()
                .run_system_once(move |dolls: Query<(&Stepped, &Ragdoll)>, limbs: Query<&Stepped>| {
                    let (root, doll) = dolls.get(who).unwrap();
                    let limb = limbs.get(doll.holders[HIPS].unwrap()).unwrap();
                    root.target().transform_point(limb.target().transform_point(middle_of(HIPS)))
                })
                .unwrap();
            assert!(seen.distance(hips) < 0.1, "{seen} {hips}");
            highest = highest.max(seen.y);
        }
        assert!(highest > 30.0, "{highest}");
    }

    #[test]
    fn the_sea_takes_them() {
        let mut app = town();
        let [low, _] = City::Seaside.bounds();
        let at = low + 60.0;
        assert!(app.world().resource::<CollisionWorld>().in_sea(at));
        app.world_mut().resource_mut::<PlayerState>().place(at + 100.0, 0.0);
        let who = somebody(&mut app, at);
        kill(&mut app, who, Cause::Blast, Vec2::X);
        for _ in 0..400 {
            app.update();
        }
        assert!(app.world().get_entity(who).is_err(), "gone");
        assert!(app.world().resource::<Arena>().is_empty());
    }

    #[test]
    fn without_ragdolls_they_die_as_in_the_original() {
        let mut app = town();
        app.world_mut().resource_mut::<Settings>().ragdolls = false;
        for (number, cause) in [DEADLY, Cause::Blast, Cause::Fire].into_iter().enumerate() {
            let who = somebody(&mut app, GROUND_THERE + Vec2::X * 60.0 * number as f32);
            kill(&mut app, who, cause, Vec2::X * 4.0);
            for _ in 0..90 {
                app.update();
            }
            let world = app.world();
            assert!(world.get::<Ragdoll>(who).is_none() && !world.get::<Ped>(who).unwrap().alive());
        }
    }
}
