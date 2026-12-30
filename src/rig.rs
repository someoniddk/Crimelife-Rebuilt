//! The walking figure that the player and everybody else in town share.
//!
//! The original draws each limb from its own chain of transforms; the joints
//! here are the same chains. `Pose::rot` holds its `rot1` to `rot9`.

use bevy::prelude::*;

use crate::gore::{Flesh, Limb};
use crate::modelfmt::gm_to_bevy;
use crate::paint::Paint;
use crate::steps::Stepped;

pub const RIGHT_THIGH: usize = 0;
pub const RIGHT_SHIN: usize = 1;
pub const LEFT_THIGH: usize = 2;
pub const LEFT_SHIN: usize = 3;
pub const RIGHT_ARM: usize = 4;
pub const RIGHT_FOREARM: usize = 5;
pub const LEFT_ARM: usize = 6;
pub const LEFT_FOREARM: usize = 7;
pub const LEAN: usize = 8;

const LIMB_LENGTH: f32 = 7.0;
const SHOULDER_HEIGHT: f32 = 10.0;
pub const STANDING_WAIST: f32 = 14.0;
pub const BODY_HEIGHT: f32 = 3.8;
const HIP_HEIGHT: f32 = 1.0;
const ARM_HEIGHT: f32 = 1.2;
const FOREARM_HEIGHT: f32 = 2.0;

/// Leaning further than this many degrees, the limbs begin to go along with the
/// torso, and by the second they hang on it wholly.
const JOINING: [f32; 2] = [15.0, 45.0];

/// Where a limb begins that is at `height` when standing. The original turns
/// torso, arms and legs each about a point of its own; walking, nobody sees
/// that, but whoever lies down would come apart.
fn joined(pose: &Pose, height: f32) -> Vec3 {
    let lean = pose.rot[LEAN];
    let share = ((lean.abs() - JOINING[0]) / (JOINING[1] - JOINING[0])).clamp(0.0, 1.0);
    let offset = Vec3::Y * (height - BODY_HEIGHT);
    let turned = Quat::from_rotation_z(lean.to_radians()) * offset;
    Vec3::Y * (BODY_HEIGHT + pose.waist) + offset.lerp(turned, share)
}

/// Joint angles over one walk cycle: `sin(phase) * swing + rest`.
pub struct Stride {
    swing: [f32; 8],
    rest: [f32; 8],
}

pub const PLAYER_WALK: Stride = Stride {
    swing: [20.0, 20.0, -20.0, -20.0, -25.0, -10.0, 25.0, 10.0],
    rest: [5.0, -20.0, 5.0, -20.0, 0.0, 20.0, 0.0, 20.0],
};
pub const PLAYER_RUN: Stride = Stride {
    swing: [50.0, 40.0, -50.0, -40.0, -40.0, -25.0, 40.0, 25.0],
    rest: [0.0, -38.0, 0.0, -38.0, 0.0, 25.0, 0.0, 25.0],
};
pub const PED_WALK: Stride = Stride {
    swing: [20.0, -20.0, -20.0, 20.0, 25.0, -10.0, -25.0, 10.0],
    rest: [5.0, -20.0, 5.0, -20.0, 0.0, 20.0, 0.0, 20.0],
};
pub const PED_RUN: Stride = Stride {
    swing: [50.0, -40.0, -50.0, 40.0, 38.0, -10.0, -38.0, 10.0],
    rest: [0.0, -40.0, 0.0, -40.0, 0.0, 40.0, 0.0, 40.0],
};

/// Crimelife 2's `set_crouch_walking` and `set_crouching`.
pub const CROUCH_WALK: Stride = Stride {
    swing: [25.0, 25.0, -50.0, 20.0, -15.0, -10.0, 30.0, 10.0],
    rest: [70.0, -90.0, 35.0, -80.0, 10.0, 70.0, -20.0, 50.0],
};
pub const CROUCH: [f32; 9] = [80.0, -90.0, 10.0, -80.0, 10.0, 70.0, -35.0, 50.0, 0.0];
/// Rolled up like a ball.
pub const TUCKED: [f32; 9] = [115.0, -130.0, 105.0, -125.0, 60.0, 85.0, 60.0, 85.0, -40.0];

#[derive(Component)]
pub struct Pose {
    pub rot: [f32; 9],
    pub goal: [f32; 9],
    /// Furthest a joint turns in one step, `max_change`.
    pub max_change: f32,
    /// Furthest the waist moves in one step.
    pub waist_change: f32,
    pub waist: f32,
    pub phase: f32,
    /// Running legs of the player are spread by this many degrees.
    pub leg_spread: f32,
    /// The player's forearms turn inwards while leaning.
    pub forearm_roll: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            rot: [0.0; 9],
            goal: [0.0; 9],
            max_change: 5.0,
            waist_change: 1.0,
            waist: STANDING_WAIST,
            phase: 0.0,
            leg_spread: 0.0,
            forearm_roll: 0.0,
        }
    }
}

pub fn approach(current: f32, goal: f32, most: f32) -> f32 {
    current + (goal - current).clamp(-most, most)
}

impl Pose {
    pub fn stand(&mut self) {
        self.phase = 0.0;
        self.goal = [0.0; 9];
    }

    pub fn stride(&mut self, stride: &Stride, advance: f32, lean: f32) {
        self.phase += advance;
        let sin = self.phase.sin();
        for joint in 0..8 {
            self.goal[joint] = sin * stride.swing[joint] + stride.rest[joint];
        }
        self.goal[LEAN] = lean;
    }

    /// The outermost points of the figure, each with how thick it is there.
    fn outline(&self) -> [(Vec3, f32); 9] {
        let turn = |degrees: f32| Quat::from_rotation_z(degrees.to_radians());
        let body = Vec3::Y * (BODY_HEIGHT + self.waist);
        let up = |forwards: f32, height: f32| {
            body + turn(self.rot[LEAN]) * Vec3::new(forwards, height, 0.0)
        };
        let hip = joined(self, HIP_HEIGHT);
        let leg = |thigh: usize, shin: usize| {
            let knee = hip + turn(self.rot[thigh]) * Vec3::NEG_Y * LIMB_LENGTH;
            let ankle = turn(self.rot[thigh] + self.rot[shin]);
            let foot = knee + ankle * Vec3::NEG_Y * LIMB_LENGTH;
            [(knee, 2.0), (foot, 1.0), (foot + ankle * Vec3::X * 4.0, 1.0)]
        };
        let [a, b, c] = leg(RIGHT_THIGH, RIGHT_SHIN);
        let [d, e, f] = leg(LEFT_THIGH, LEFT_SHIN);
        [(up(0.5, 14.5), 3.5), (up(-0.5, 8.0), 3.0), (up(-0.5, 0.0), 3.0), a, b, c, d, e, f]
    }

    /// Where torso, head, hips, arms, thighs and shins are, right ones first:
    /// the parts of `ragdoll.rs`, below the figure's root.
    pub fn parts(&self) -> [Transform; 9] {
        let body = JointKind::Body.place(self);
        let arm = |joint| JointKind::ArmBase.place(self) * JointKind::Shoulder(joint).place(self);
        let thigh = |joint, side| JointKind::Hip(side).place(self) * JointKind::Thigh(joint).place(self);
        let shin = |joint| thigh(joint, 0) * JointKind::Knee(joint + 1).place(self);
        [
            body,
            body,
            body,
            arm(RIGHT_ARM),
            arm(LEFT_ARM),
            thigh(RIGHT_THIGH, 1),
            thigh(LEFT_THIGH, -1),
            shin(RIGHT_THIGH),
            shin(LEFT_THIGH),
        ]
    }

    /// How high above the ground the figure is once it has been moved so.
    pub fn lowest(&self, moved: Transform) -> f32 {
        self.outline()
            .into_iter()
            .map(|(point, thick)| (moved * point).y - thick)
            .fold(f32::MAX, f32::min)
    }

    /// Ease every joint towards its goal and stand on the lower foot.
    pub fn step(&mut self) {
        for joint in 0..9 {
            let most = if joint == LEAN {
                self.max_change / 2.0
            } else {
                self.max_change
            };
            self.rot[joint] = approach(self.rot[joint], self.goal[joint], most);
        }
        let leg = |thigh: f32, shin: f32| {
            (thigh.to_radians().cos() + (thigh + shin).to_radians().cos()) * LIMB_LENGTH
        };
        let standing = leg(self.rot[RIGHT_THIGH], self.rot[RIGHT_SHIN])
            .max(leg(self.rot[LEFT_THIGH], self.rot[LEFT_SHIN]));
        self.waist = approach(self.waist, standing, self.waist_change);
    }
}

#[derive(Component)]
pub struct Joint {
    owner: Entity,
    kind: JointKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum JointKind {
    /// Torso and pelvis.
    Body,
    ArmBase,
    ForearmBase,
    Shoulder(usize),
    /// With `Outfit::elbow`.
    Elbow(usize, Option<Vec2>),
    /// Spread of the right (1) or left (-1) leg.
    Hip(i8),
    Thigh(usize),
    Knee(usize),
}

impl JointKind {
    fn place(self, pose: &Pose) -> Transform {
        // GameMaker's `rotation_y` is Bevy's z axis; see `world.rs`.
        let swing = |degrees: f32| Quat::from_rotation_z(degrees.to_radians());
        let roll = |degrees: f32| Quat::from_rotation_x(degrees.to_radians());
        let side = |joint: usize| if joint < LEFT_ARM { 1.0 } else { -1.0 };
        let lean = swing(pose.rot[LEAN]);
        let up = |height: f32| Vec3::Y * height;
        let (at, rotation) = match self {
            Self::Body => (up(BODY_HEIGHT + pose.waist), lean),
            Self::ArmBase => (joined(pose, ARM_HEIGHT), lean),
            // Leaning lifts the forearms a little.
            Self::ForearmBase => (joined(pose, FOREARM_HEIGHT + pose.forearm_roll / 6.0), lean),
            Self::Shoulder(joint) => (up(SHOULDER_HEIGHT), swing(pose.rot[joint])),
            Self::Elbow(joint, elbow) => {
                let bend = swing(pose.rot[joint]);
                let rotation = bend * roll(side(joint) * pose.forearm_roll);
                let mut at = Vec3::NEG_Y * LIMB_LENGTH;
                if let Some(elbow) = elbow {
                    // Turn about the elbow, not about the forearm's origin, and
                    // from the same shoulder as the upper arm, which is lower.
                    let elbow = elbow.extend(0.0);
                    let higher = Vec3::Y * (FOREARM_HEIGHT - ARM_HEIGHT);
                    let raised = swing(pose.rot[joint - 1]);
                    at += elbow - bend * elbow + higher - raised.inverse() * higher;
                }
                return Transform::from_translation(at).with_rotation(rotation);
            }
            Self::Hip(side) => (joined(pose, HIP_HEIGHT), roll(side as f32 * pose.leg_spread)),
            Self::Thigh(joint) => (Vec3::ZERO, swing(pose.rot[joint])),
            Self::Knee(joint) => (up(-LIMB_LENGTH), swing(pose.rot[joint])),
        };
        Transform::from_translation(at).with_rotation(rotation)
    }
}

impl Joint {
    /// Moves a shin and nothing else.
    pub fn is_shin(&self) -> bool {
        matches!(self.kind, JointKind::Knee(_))
    }

    pub fn owner(&self) -> Entity {
        self.owner
    }

    /// Where the joint has to be for the limbs to be at these `Pose::parts`,
    /// with the elbows (right, left) bent so far.
    pub fn hang(&self, parts: &[Transform; 9], elbows: [f32; 2]) -> Transform {
        let side = |joint: usize, first: usize| usize::from(joint >= first + 2);
        let within = |outer: Transform, inner: Transform| {
            Transform::from_matrix((outer.compute_affine().inverse() * inner.compute_affine()).into())
        };
        match self.kind {
            JointKind::Body => parts[0],
            JointKind::ArmBase | JointKind::ForearmBase | JointKind::Hip(_) => Transform::IDENTITY,
            JointKind::Shoulder(joint) => parts[3 + side(joint, RIGHT_ARM)],
            JointKind::Elbow(joint, _) => {
                let mut pose = Pose::default();
                pose.rot[joint] = elbows[side(joint, RIGHT_FOREARM)];
                let shoulder = JointKind::Shoulder(joint - 1).place(&pose);
                let upper = JointKind::ArmBase.place(&pose) * shoulder;
                within(upper, JointKind::ForearmBase.place(&pose) * shoulder * self.kind.place(&pose))
            }
            JointKind::Thigh(joint) => parts[5 + side(joint, RIGHT_THIGH)],
            JointKind::Knee(joint) => {
                let side = side(joint, RIGHT_SHIN);
                within(parts[5 + side], parts[7 + side])
            }
        }
    }

    /// Where a joint of the arms has to be, right ones first, for upper arms
    /// and forearms to be at these places below the figure's root. Both of an
    /// arm have the same size.
    #[cfg(feature = "vr")]
    pub fn reach(&self, upper: [Transform; 2], fore: [Transform; 2]) -> Option<Transform> {
        let side = |joint: usize| usize::from(joint >= LEFT_ARM);
        Some(match self.kind {
            JointKind::ArmBase | JointKind::ForearmBase => Transform::IDENTITY,
            JointKind::Shoulder(joint) => upper[side(joint)],
            JointKind::Elbow(joint, _) => {
                let (upper, fore) = (upper[side(joint)], fore[side(joint)]);
                let back = upper.rotation.inverse();
                Transform::from_translation(back * (fore.translation - upper.translation) / upper.scale)
                    .with_rotation(back * fore.rotation)
            }
            _ => return None,
        })
    }

    pub fn belongs_to(&self, owner: Entity) -> bool {
        self.owner == owner
    }

    pub fn place(&self, pose: &Pose) -> Transform {
        self.kind.place(pose)
    }
}

pub fn pose_joints(poses: Query<&Pose>, mut joints: Query<(&Joint, &mut Stepped)>) {
    for (joint, mut stepped) in &mut joints {
        if let Ok(pose) = poses.get(joint.owner) {
            stepped.set(joint.kind.place(pose));
        }
    }
}

pub type Shape = (Handle<Mesh>, Handle<Paint>);

/// What a figure wears; every list may hold several meshes.
#[derive(Default)]
pub struct Outfit {
    /// Torso, hidden while flinching or aiming.
    pub torso: Vec<Shape>,
    /// If it is not a part of the torso.
    pub head: Vec<Shape>,
    pub hat: Option<Shape>,
    pub pelvis: Vec<Shape>,
    pub arms: [Option<Shape>; 2],
    pub forearms: [Option<Shape>; 2],
    /// Where the forearm meets the upper arm, forwards and up from the
    /// forearm's origin, if it is not there that they meet.
    pub elbow: Option<Vec2>,
    pub thighs: [Option<Shape>; 2],
    pub shins: [Option<Shape>; 2],
}

/// Parts of a figure that can be swapped for an aiming or flinching pose.
#[derive(Component)]
#[require(Visibility)]
pub struct BodyPart {
    /// The entity with the `Pose`.
    pub owner: Entity,
    /// The player's right forearm, which has a second shape that grips a gun.
    pub gun_hand: bool,
}

/// Where extra meshes are attached.
pub struct Sockets {
    /// Torso, at `3.8 + waist`.
    pub body: Entity,
    /// Right elbow; only figures with separate forearms have one.
    pub hand: Option<Entity>,
    /// Left elbow.
    pub left_hand: Option<Entity>,
    /// Right and left knee.
    pub knees: [Option<Entity>; 2],
}

fn joint(
    commands: &mut Commands,
    owner: Entity,
    parent: Entity,
    kind: JointKind,
) -> Entity {
    let at = kind.place(&Pose::default());
    commands
        .spawn((Joint { owner, kind }, Stepped::new(at), at, ChildOf(parent)))
        .id()
}

fn attach(commands: &mut Commands, parent: Entity, shape: &Shape) -> Entity {
    commands
        .spawn((
            Mesh3d(shape.0.clone()),
            MeshMaterial3d(shape.1.clone()),
            Transform::default(),
            Visibility::default(),
            ChildOf(parent),
        ))
        .id()
}

/// Build the joints of a figure below `owner`, which also carries the `Pose`.
pub fn spawn_figure(commands: &mut Commands, owner: Entity, outfit: &Outfit) -> Sockets {
    spawn_look(commands, owner, owner, outfit)
}

/// The same below `parent`, so that one pose can move several looks.
pub fn spawn_look(
    commands: &mut Commands,
    owner: Entity,
    parent: Entity,
    outfit: &Outfit,
) -> Sockets {
    let soft = |gun_hand| BodyPart { owner, gun_hand };
    let body = joint(commands, owner, parent, JointKind::Body);
    for shape in &outfit.torso {
        let part = attach(commands, body, shape);
        commands.entity(part).insert((soft(false), Flesh::new(owner, Limb::Trunk)));
    }
    for shape in &outfit.head {
        let part = attach(commands, body, shape);
        commands.entity(part).insert((soft(false), Flesh::new(owner, Limb::Head)));
    }
    if let Some(shape) = &outfit.hat {
        let part = attach(commands, body, shape);
        let hat = Flesh { skin: false, ..Flesh::new(owner, Limb::Head) };
        commands.entity(part).insert((soft(false), hat));
    }
    for shape in &outfit.pelvis {
        let part = attach(commands, body, shape);
        commands.entity(part).insert(Flesh::new(owner, Limb::Hips));
    }

    let (mut hand, mut left_hand) = (None, None);
    for (side, [arm, forearm]) in [[RIGHT_ARM, RIGHT_FOREARM], [LEFT_ARM, LEFT_FOREARM]]
        .into_iter()
        .enumerate()
    {
        let flesh = Flesh::new(owner, [Limb::RightArm, Limb::LeftArm][side]);
        if let Some(shape) = &outfit.arms[side] {
            let base = joint(commands, owner, parent, JointKind::ArmBase);
            let shoulder = joint(commands, owner, base, JointKind::Shoulder(arm));
            let part = attach(commands, shoulder, shape);
            commands.entity(part).insert((soft(false), flesh));
        }
        if let Some(shape) = &outfit.forearms[side] {
            let base = joint(commands, owner, parent, JointKind::ForearmBase);
            let shoulder = joint(commands, owner, base, JointKind::Shoulder(arm));
            let elbow = joint(commands, owner, shoulder, JointKind::Elbow(forearm, outfit.elbow));
            let part = attach(commands, elbow, shape);
            if side == 0 {
                hand = Some(elbow);
                commands.entity(part).insert((soft(true), flesh));
            } else {
                left_hand = Some(elbow);
                commands.entity(part).insert((soft(false), flesh));
            }
        }
    }

    let mut knees = [None; 2];
    for (side, [thigh, shin]) in [[RIGHT_THIGH, RIGHT_SHIN], [LEFT_THIGH, LEFT_SHIN]]
        .into_iter()
        .enumerate()
    {
        let flesh = Flesh::new(owner, [Limb::RightLeg, Limb::LeftLeg][side]);
        if let Some(shape) = &outfit.thighs[side] {
            let spread = if side == 0 { 1 } else { -1 };
            let hip = joint(commands, owner, parent, JointKind::Hip(spread));
            let leg = joint(commands, owner, hip, JointKind::Thigh(thigh));
            let part = attach(commands, leg, shape);
            commands.entity(part).insert(flesh);
        }
        if let Some(shape) = &outfit.shins[side] {
            // The shin is drawn from the hip again, without the spread.
            let hip = joint(commands, owner, parent, JointKind::Hip(0));
            let leg = joint(commands, owner, hip, JointKind::Thigh(thigh));
            let knee = joint(commands, owner, leg, JointKind::Knee(shin));
            let part = attach(commands, knee, shape);
            commands.entity(part).insert(flesh);
            knees[side] = Some(knee);
        }
    }
    Sockets { body, hand, left_hand, knees }
}

/// Root transform of a figure standing at a room position.
pub fn figure_at(position: Vec2, z: f32, direction: f32) -> Transform {
    Transform::from_translation(gm_to_bevy([position.x, position.y, z]))
        .with_rotation(Quat::from_rotation_y(direction.to_radians()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_figure_touches_the_ground() {
        // The shin model reaches 1.37 below the knee and is scaled by 5.5.
        let sole = HIP_HEIGHT + STANDING_WAIST - LIMB_LENGTH - 1.37 * 5.5;
        assert!((0.0..1.0).contains(&sole), "soles are {sole} high");
    }

    #[test]
    fn every_joint_follows_the_pose_and_inherits_visibility() {
        let mut app = App::new();
        let shape = || Some((Handle::default(), Handle::default()));
        let outfit = Outfit {
            torso: vec![shape().unwrap()],
            arms: [shape(), shape()],
            forearms: [shape(), shape()],
            thighs: [shape(), shape()],
            shins: [shape(), shape()],
            ..default()
        };
        let owner = app
            .world_mut()
            .spawn((
                Pose {
                    rot: [20.0; 9],
                    leg_spread: 3.0,
                    ..default()
                },
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        let sockets = spawn_figure(&mut app.world_mut().commands(), owner, &outfit);
        app.world_mut().flush();
        assert!(sockets.hand.is_some());
        app.add_systems(Update, pose_joints);
        app.update();
        let mut joints = app.world_mut().query::<(&Joint, &Stepped)>();
        for (joint, stepped) in joints.iter(app.world()) {
            if joint.kind != JointKind::Hip(0) {
                let turned = stepped.target().rotation;
                assert!(turned.angle_between(Quat::IDENTITY) > 0.01, "{:?}", joint.kind);
            }
        }
        let mut hidden = app
            .world_mut()
            .query_filtered::<Entity, (With<Transform>, Without<Visibility>)>();
        assert_eq!(hidden.iter(app.world()).count(), 0);
    }

    #[test]
    fn an_elbow_holds_the_arm_together_however_it_bends() {
        let elbow = Vec2::new(-0.65, 1.0);
        let ends = |arm: f32, forearm: f32, elbow_of: Option<Vec2>| {
            let mut pose = Pose::default();
            pose.rot[RIGHT_ARM] = arm;
            pose.rot[RIGHT_FOREARM] = forearm;
            let shoulder = JointKind::Shoulder(RIGHT_ARM).place(&pose);
            let upper = JointKind::ArmBase.place(&pose) * shoulder;
            let lower = JointKind::ForearmBase.place(&pose)
                * shoulder
                * JointKind::Elbow(RIGHT_FOREARM, elbow_of).place(&pose);
            let joined = elbow + Vec2::Y * (FOREARM_HEIGHT - ARM_HEIGHT - LIMB_LENGTH);
            let gap = upper.transform_point(joined.extend(0.0))
                - lower.transform_point(elbow.extend(0.0));
            (gap.length(), lower)
        };
        for arm in [-15.0, 0.0, 40.0, 88.0] {
            for forearm in [0.0, 20.0, 60.0, 100.0] {
                let gap = ends(arm, forearm, Some(elbow)).0;
                assert!(gap < 0.001, "{arm} {forearm}: {gap}");
            }
        }
        // Hanging down nothing changes.
        let (with, without) = (ends(0.0, 0.0, Some(elbow)).1, ends(0.0, 0.0, None).1);
        assert!(with.translation.distance(without.translation) < 0.001);
    }

    #[test]
    fn whoever_lies_down_stays_in_one_piece() {
        // Where the limbs begin, seen from the torso.
        let seen = |pose: &Pose| {
            let body = JointKind::Body.place(pose).to_matrix().inverse();
            [JointKind::ArmBase, JointKind::ForearmBase, JointKind::Hip(0)]
                .map(|kind| body.transform_point3(kind.place(pose).translation))
        };
        let standing = seen(&Pose::default());
        for lean in [-90.0, -60.0, 60.0, 90.0] {
            let mut pose = Pose { waist: 0.0, ..default() };
            pose.rot[LEAN] = lean;
            for (lying, standing) in seen(&pose).into_iter().zip(standing) {
                assert!(lying.distance(standing) < 0.001, "{lean}: {lying} {standing}");
            }
        }
        // Walking looks as in the original.
        let mut pose = Pose::default();
        pose.rot[LEAN] = -10.0;
        assert_eq!(JointKind::Hip(0).place(&pose).translation.x, 0.0);
        let arms = JointKind::ArmBase.place(&pose).translation;
        assert!(arms.distance(Vec3::Y * (ARM_HEIGHT + STANDING_WAIST)) < 0.001);
    }

    #[test]
    fn limbs_hung_where_they_are_stay_there() {
        let chain = |pose: &Pose, kinds: &[JointKind], hang: bool| {
            let bends = [pose.rot[RIGHT_FOREARM], pose.rot[LEFT_FOREARM]];
            kinds.iter().fold(Transform::IDENTITY, |at, kind| {
                let joint = Joint { owner: Entity::PLACEHOLDER, kind: *kind };
                at * if hang { joint.hang(&pose.parts(), bends) } else { joint.place(pose) }
            })
        };
        let elbow = Some(Vec2::new(0.3, 0.8));
        let mut bent = Pose { rot: CROUCH, waist: 9.0, ..default() };
        bent.rot[LEAN] = 0.0;
        for pose in [Pose::default(), bent, Pose { rot: [30.0, -40.0, -20.0, -10.0, 25.0, 20.0, -25.0, 35.0, -60.0], ..default() }] {
            for kinds in [
                vec![JointKind::Body],
                vec![JointKind::ArmBase, JointKind::Shoulder(RIGHT_ARM)],
                vec![JointKind::ArmBase, JointKind::Shoulder(LEFT_ARM)],
                vec![JointKind::ForearmBase, JointKind::Shoulder(RIGHT_ARM), JointKind::Elbow(RIGHT_FOREARM, elbow)],
                vec![JointKind::ForearmBase, JointKind::Shoulder(LEFT_ARM), JointKind::Elbow(LEFT_FOREARM, None)],
                vec![JointKind::Hip(1), JointKind::Thigh(RIGHT_THIGH)],
                vec![JointKind::Hip(-1), JointKind::Thigh(LEFT_THIGH)],
                vec![JointKind::Hip(0), JointKind::Thigh(RIGHT_THIGH), JointKind::Knee(RIGHT_SHIN)],
                vec![JointKind::Hip(0), JointKind::Thigh(LEFT_THIGH), JointKind::Knee(LEFT_SHIN)],
            ] {
                let (stands, hangs) = (chain(&pose, &kinds, false), chain(&pose, &kinds, true));
                for point in [Vec3::ZERO, Vec3::NEG_Y * 7.0, Vec3::X * 4.0] {
                    let off = stands.transform_point(point).distance(hangs.transform_point(point));
                    // Without an elbow of its own a forearm swings a little apart.
                    let most = if matches!(kinds.last(), Some(JointKind::Elbow(..))) { 0.9 } else { 0.01 };
                    assert!(off < most, "{kinds:?}: {off}");
                }
            }
        }
    }

    #[test]
    fn dropping_to_the_knees_lowers_the_waist() {
        let mut pose = Pose::default();
        pose.goal[RIGHT_SHIN] = -90.0;
        pose.goal[LEFT_SHIN] = -90.0;
        for _ in 0..60 {
            pose.step();
        }
        assert!((pose.waist - 7.0).abs() < 0.01);
    }
}
