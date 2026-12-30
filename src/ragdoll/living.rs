//! Going limp for those who may get up again, the player and the friends of the
//! Horizon phone: `Limp` says what they do, and once the body lies still they
//! come up onto hands and knees and to their feet.

use super::*;
use crate::physics::direction_vector;
use crate::player::solid_at;
use crate::rig::{figure_at, Pose, LEFT_FOREARM, RIGHT_FOREARM};

/// On the player and the friends, who may get up again. Their meshes stay on
/// their joints, and `hang_limbs` puts the joints where the bodies are.
#[derive(Component, Default)]
pub struct Limp {
    stage: Stage,
    /// Health is left, or somebody has helped them up.
    pub may_rise: bool,
    /// On the way out of the sky, where the feet have to be next.
    pub guide: Option<Vec3>,
    /// Which way they face, in degrees.
    pub direction: f32,
    /// Free ground next to where they lie, be it on a rock. There they are
    /// helped, and there they will stand.
    pub beside: Vec2,
    /// Where they stood when they fell: there is room.
    stood: Vec2,
    /// Since they went limp, or came near the ground.
    steps: u32,
}

#[derive(Clone, Copy, Debug, Default)]
enum Stage {
    #[default]
    Stands,
    Asked(Throw),
    Falls,
    /// For so many steps now.
    Rises(u32),
}

/// Between how they lay and hands and knees.
#[derive(Component)]
pub struct Rising {
    from: [Transform; PARTS],
    parts: [Transform; PARTS],
    /// Of the root, at the beginning and at the end.
    way: [Vec3; 2],
}

/// Nobody gets up sooner, and nobody who can waits longer for the body to come
/// to rest, unless it is still pushed about.
const LIES: u32 = 30;
const WAITED: u32 = 90;
const WAITED_LONG: u32 = 150;
const MOVES: f32 = 60.0;
/// Steps onto hands and knees, until a knee comes up, until they straighten,
/// and until they stand.
const ON_ALL_FOURS: u32 = 18;
const KNEELS: u32 = 21;
const STRAIGHTENS: u32 = 29;
const STANDS: u32 = 38;
/// Hands and knees: thighs and shins, arms, and the lean.
const ALL_FOURS: [f32; 9] = [0.0, -90.0, 0.0, -90.0, 62.0, 6.0, 62.0, 6.0, -62.0];
const ONE_KNEE: [f32; 9] = [85.0, -85.0, 0.0, -90.0, 15.0, 25.0, 15.0, 25.0, -25.0];
/// So far around they look for a place to stand.
const ROOM: i32 = 24;
const ROOM_STEP: f32 = 3.0;
const FEET: f32 = 5.0;

impl Limp {
    /// Struck down while getting up.
    fn fall_again(&mut self) {
        (self.stage, self.steps) = (Stage::Asked(Throw::default()), 0);
    }

    /// Go limp in this step.
    pub fn fall(&mut self, throw: Throw, stood: Vec2, direction: f32) {
        (self.stage, self.steps) = (Stage::Asked(throw), 0);
        (self.stood, self.direction) = (stood, direction);
    }

    /// They are somewhere else, on their feet.
    pub fn cancel(&mut self) {
        (self.stage, self.guide) = (Stage::Stands, None);
    }

    pub fn stands(&self) -> bool {
        matches!(self.stage, Stage::Stands)
    }

    pub fn falls(&self) -> bool {
        matches!(self.stage, Stage::Falls)
    }
}

fn all_fours() -> Pose {
    Pose { rot: ALL_FOURS, goal: ALL_FOURS, waist: 8.0, ..default() }
}

/// Bodies for the living who are told to fall, and none for those who stand.
pub fn let_fall(
    mut commands: Commands,
    mut arena: ResMut<Arena>,
    world: Res<CollisionWorld>,
    mut all: Query<(Entity, &mut Limp, &Stepped, &Pose, Option<&mut Ragdoll>, Option<&Rising>)>,
) {
    for (who, mut limp, root, pose, doll, rising) in &mut all {
        match limp.stage {
            Stage::Stands => {
                if doll.is_some() || rising.is_some() {
                    arena.take_out(who);
                    commands.entity(who).remove::<(Ragdoll, Rising)>();
                }
            }
            Stage::Asked(throw) => {
                let stands = *root.target();
                let places = rising.map_or_else(|| pose.parts().map(|part| stands * part), |rising| rising.parts);
                let mut doll = Ragdoll::new(places, [Some(who); PARTS]);
                (doll.living, doll.guide) = (true, limp.guide.map(|feet| feet + Vec3::Y * STANDS_AT));
                doll.join();
                if doll.guide.is_none() {
                    doll.step_off_walls(&world, stands.translation.xz());
                }
                doll.send(&throw, &mut rand::thread_rng());
                arena.take_out(who);
                commands.entity(who).remove::<Rising>().insert(doll);
                limp.stage = Stage::Falls;
                limp.beside = limp.stood;
            }
            Stage::Falls => {
                let Some(mut doll) = doll else { continue };
                let guide = limp.guide.map(|feet| feet + Vec3::Y * STANDS_AT);
                if doll.guide.is_some() && guide.is_none() {
                    // Near the ground, from here on by themselves.
                    doll.guide = None;
                    let layers = limb_layers(&doll);
                    arena.each_body(who, |body| {
                        body.insert((layers, AngularDamping(1.5)));
                        if let Some(mut velocity) = body.get_mut::<LinearVelocity>() {
                            velocity.0 = velocity.0.clamp_length_max(LANDS_FASTEST);
                        }
                    });
                }
                doll.guide = guide;
                limp.steps = if guide.is_some() { 0 } else { limp.steps + 1 };
                let hips = doll.places[HIPS].transform_point(middle_of(HIPS)).xz();
                limp.beside = room_at(&world, &[], hips).unwrap_or(limp.stood);
            }
            Stage::Rises(_) => {}
        }
    }
}

/// The origin of a standing torso above the feet.
const STANDS_AT: f32 = 17.8;

/// The nearest free ground that can be reached from a place without a wall in
/// between.
fn room_at(world: &CollisionWorld, cars: &[&Vehicle], here: Vec2) -> Option<Vec2> {
    let free = |at: Vec2| {
        !solid_at(world, at.x, at.y, FEET) && !world.in_sea(at) && !cars.iter().any(|car| car.covers(at, FEET))
    };
    let reached = |at: Vec2| {
        let far = at.distance(here);
        let blocked = |step: &i32| {
            let spot = here.move_towards(at, *step as f32 * 2.0);
            world.solid(spot.x, spot.y)
        };
        // Whoever lies half in a wall gets out of it first.
        !(0..=(far / 2.0) as i32).skip_while(blocked).any(|step| blocked(&step))
    };
    (0..=ROOM)
        .flat_map(|ring| (0..if ring == 0 { 1 } else { 16 }).map(move |turn| (ring, turn)))
        .map(|(ring, turn)| here + direction_vector(turn as f32 * 22.5) * ring as f32 * ROOM_STEP)
        .find(|at| free(*at) && reached(*at))
}

/// From one figure to another, joint by joint, so that nothing comes apart.
fn blend(from: &[Transform; PARTS], to: &[Transform; PARTS], share: f32) -> [Transform; PARTS] {
    let mut mixed = Ragdoll::new(*from, [None; PARTS]);
    mixed.places[TRUNK] = Transform {
        translation: from[TRUNK].translation.lerp(to[TRUNK].translation, share),
        rotation: from[TRUNK].rotation.slerp(to[TRUNK].rotation, share),
        ..default()
    };
    for part in 1..PARTS {
        let on = tie(part).to;
        let within = |all: &[Transform; PARTS]| all[on].rotation.inverse() * all[part].rotation;
        let turned = within(from).slerp(within(to), share);
        mixed.places[part].rotation = mixed.places[on].rotation * turned;
    }
    mixed.join();
    let lift = (-lowest(&mixed.places)).max(0.0);
    mixed.places.iter_mut().for_each(|place| place.translation.y += lift);
    mixed.places
}

/// How high above the ground the lowest point is.
pub(super) fn lowest(places: &[Transform; PARTS]) -> f32 {
    (0..PARTS)
        .map(|part| shape_of(part).aabb(places[part].translation, places[part].rotation).min.y)
        .fold(f32::MAX, f32::min)
}

/// Onto hands and knees, onto one knee, and up.
pub fn get_up(
    mut commands: Commands,
    mut arena: ResMut<Arena>,
    world: Res<CollisionWorld>,
    vehicles: Query<&Vehicle>,
    mut all: Query<(Entity, &mut Limp, &mut Stepped, &mut Pose, Option<&Ragdoll>, Option<&mut Rising>)>,
) {
    for (who, mut limp, mut root, mut pose, doll, rising) in &mut all {
        match limp.stage {
            Stage::Falls if limp.may_rise && limp.guide.is_none() && limp.steps >= LIES => {
                let Some(doll) = doll else { continue };
                let fastest = doll.speeds.iter().map(|speed| speed.0.length()).fold(0.0, f32::max);
                let rests = !doll.awake || doll.still >= STILL_STEPS / 2;
                let waited = limp.steps >= WAITED && fastest < MOVES || limp.steps >= WAITED_LONG;
                if !rests && !waited {
                    continue;
                }
                let hips = doll.places[HIPS].transform_point(middle_of(HIPS));
                let cars: Vec<&Vehicle> =
                    vehicles.iter().filter(|car| car.position.distance(hips.xz()) < 200.0).collect();
                let spot = room_at(&world, &cars, hips.xz()).unwrap_or(limp.stood);
                // The head stays where it is; whoever lies on the back rolls over.
                let spine = (doll.places[TRUNK].rotation * Vec3::Y).xz();
                if spine.length() > 0.35 {
                    limp.direction = (-spine.y).atan2(spine.x).to_degrees();
                }
                let end = figure_at(spot, 0.0, limp.direction);
                let start = Transform { translation: root.target().translation, ..end };
                root.jump(start);
                *pose = Pose { waist_change: pose.waist_change, ..all_fours() };
                arena.take_out(who);
                commands.entity(who).remove::<Ragdoll>().insert(Rising {
                    from: doll.places,
                    parts: doll.places,
                    way: [start.translation, end.translation],
                });
                limp.stage = Stage::Rises(0);
            }
            Stage::Rises(_) if !limp.may_rise => {
                limp.fall_again();
            }
            Stage::Rises(steps) => {
                let steps = steps + 1;
                limp.stage = Stage::Rises(steps);
                if let Some(mut rising) = rising {
                    if steps > ON_ALL_FOURS {
                        commands.entity(who).remove::<Rising>();
                    } else {
                        let share = steps as f32 / ON_ALL_FOURS as f32;
                        let share = share * share * (3.0 - 2.0 * share);
                        let end = Transform { translation: rising.way[1], ..*root.target() };
                        let goal = pose.parts().map(|part| end * part);
                        rising.parts = blend(&rising.from, &goal, share);
                        let at = rising.way[0].lerp(rising.way[1], share);
                        root.set(Transform { translation: at, ..end });
                    }
                }
                match steps {
                    KNEELS => {
                        pose.goal = ONE_KNEE;
                        (pose.max_change, pose.waist_change) = (14.0, 1.0);
                    }
                    STRAIGHTENS => pose.stand(),
                    STANDS => {
                        (pose.max_change, pose.waist_change) = (5.0, 0.5);
                        limp.cancel();
                    }
                    _ => {}
                }
                if steps > ON_ALL_FOURS {
                    pose.step();
                }
            }
            _ => {}
        }
    }
}

/// Parts of a living figure that are off their usual place on the torso.
#[derive(Component)]
pub struct Loose;

/// The joints of the living follow their bodies. Runs after `pose_joints`.
#[allow(clippy::type_complexity)]
pub fn hang_limbs(
    mut commands: Commands,
    owners: Query<(&Limp, &Stepped, &Pose, Option<&Ragdoll>, Option<&Rising>), Without<Joint>>,
    turning: Query<(Entity, &Limp)>,
    mut joints: Query<(&Joint, &mut Stepped)>,
    mut flesh: Query<(Entity, &Flesh, Option<&mut Stepped>, Has<Loose>), (Without<Joint>, Without<Limp>)>,
    mut hung: Local<HashMap<Entity, [f32; 2]>>,
) {
    if hung.is_empty() && owners.iter().all(|(limp, ..)| limp.stands()) {
        return;
    }
    let shown = |who: Entity| {
        let (_, root, pose, doll, rising) = owners.get(who).ok()?;
        let places = rising.map(|rising| rising.parts).or(doll.filter(|doll| doll.living).map(|doll| doll.places))?;
        let back = root.target().compute_affine().inverse();
        let parts = places.map(|place| Transform::from_matrix((back * place.compute_affine()).into()));
        Some((parts, [pose.rot[RIGHT_FOREARM], pose.rot[LEFT_FOREARM]]))
    };
    // Whoever begins to get up faces another way at once.
    let turned: HashSet<Entity> = turning.iter().filter(|(_, limp)| matches!(limp.stage, Stage::Rises(0))).map(|it| it.0).collect();
    let mut now: HashMap<Entity, ([Transform; PARTS], [f32; 2])> = HashMap::new();
    let mut let_go: Vec<Entity> = Vec::new();
    for owner in joints.iter().map(|(joint, _)| joint.owner()).collect::<HashSet<_>>() {
        match shown(owner) {
            Some((parts, bends)) => {
                // A limp arm is one straight rod: a bent elbow would put the
                // hand into the ground.
                let was = hung.get(&owner).copied();
                let elbows = was.map_or(bends, |was| {
                    [0, 1].map(|side| was[side] + (bends[side].clamp(0.0, 8.0) - was[side]).clamp(-6.0, 6.0))
                });
                now.insert(owner, (parts, elbows));
            }
            None if hung.contains_key(&owner) => let_go.push(owner),
            None => {}
        }
    }
    for (joint, mut stepped) in &mut joints {
        let owner = joint.owner();
        if let Some((parts, elbows)) = now.get(&owner) {
            let at = joint.hang(parts, *elbows);
            // Joints and bodies share out the turns differently; gliding from
            // one to the other would twist the limbs.
            if hung.contains_key(&owner) && !turned.contains(&owner) { stepped.set(at) } else { stepped.jump(at) }
        } else if let_go.contains(&owner) {
            let at = *stepped.target();
            stepped.jump(at);
        }
    }
    for (mesh, flesh, stepped, loose) in &mut flesh {
        // Their heads are one with the torso.
        if flesh.limb != Limb::Hips {
            continue;
        }
        if let Some((parts, _)) = now.get(&flesh.owner) {
            let back = parts[TRUNK].compute_affine().inverse();
            let at = Transform::from_matrix((back * parts[HIPS].compute_affine()).into());
            match stepped {
                Some(mut stepped) => stepped.set(at),
                None => {
                    commands.entity(mesh).insert(Stepped::new(at));
                }
            }
            if !loose {
                commands.entity(mesh).insert(Loose);
            }
        } else if loose {
            if let Some(mut stepped) = stepped {
                stepped.jump(Transform::IDENTITY);
            }
            commands.entity(mesh).remove::<Loose>();
        }
    }
    *hung = now.into_iter().map(|(who, (_, elbows))| (who, elbows)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Paint;
    use crate::audio::GameAudio;
    use crate::controls::Doing;
    use crate::crime::Crime;
    use crate::fists::Fists;
    use crate::grapple::Grapple;
    use crate::heroes::Hero;
    use crate::library::{Library, LibraryStore};
    use crate::pad::Pad;
    use crate::player::{self, CameraRig, Player, KNOCKS_DOWN};
    use crate::progress::Progress;
    use crate::rig::spawn_figure;
    use crate::settings::Settings;
    use crate::steps::Presses;
    use crate::water::Splash;
    use crate::weapons::WeaponState;
    use bevy::ecs::system::RunSystemOnce;

    const OPEN: Vec2 = Vec2::new(4500.0, 9500.0);

    /// The player with a real figure, and what moves them.
    fn town(at: Vec2) -> App {
        let mut app = App::new();
        let mut state = PlayerState::default();
        state.place(at, 0.0);
        let root = state.root();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<Paint>()
            .insert_resource(crate::modelfmt::load_model_cache())
            .init_resource::<LibraryStore>()
            .insert_resource(crate::world::town_collision())
            .insert_resource(GameAudio::silent())
            .insert_resource(state)
            .insert_resource(Settings::default())
            .init_resource::<CameraRig>()
            .init_resource::<Doing>()
            .init_resource::<Pad>()
            .init_resource::<Presses>()
            .init_resource::<Crime>()
            .init_resource::<DrivingState>()
            .init_resource::<WeaponState>()
            .init_resource::<Fists>()
            .init_resource::<Grapple>()
            .init_resource::<Progress>()
            .init_resource::<Arena>()
            .add_message::<Splash>()
            .add_message::<Effect>()
            .add_systems(
                Update,
                (
                    crate::steps::begin_step,
                    player::walk,
                    player::feel_landing,
                    player::go_limp,
                    let_fall,
                    fall_limp,
                    get_up,
                    player::follow_body,
                    crate::rig::pose_joints,
                    hang_limbs,
                )
                    .chain(),
            );
        app.world_mut()
            .run_system_once(move |mut commands: Commands, mut library: Library| {
                let clothes = Hero::Eric.outfit(&mut library);
                let figure =
                    commands.spawn((Player, Limp::default(), Pose::default(), Stepped::new(root), root)).id();
                spawn_figure(&mut commands, figure, &clothes);
            })
            .unwrap();
        app
    }

    fn state(app: &App) -> &PlayerState {
        app.world().resource::<PlayerState>()
    }

    /// Where the end of each limb is seen after this step, by its mesh.
    fn seen(app: &mut App) -> HashMap<Entity, (Limb, Vec3)> {
        let world = app.world_mut();
        let flesh: Vec<(Entity, Limb)> =
            world.query::<(Entity, &Flesh)>().iter(world).map(|(mesh, flesh)| (mesh, flesh.limb)).collect();
        flesh
            .into_iter()
            .map(|(mesh, limb)| {
                let mut place = Transform::IDENTITY;
                let mut at = Some(mesh);
                while let Some(entity) = at {
                    place = world.get::<Stepped>(entity).map_or(Transform::IDENTITY, |to| *to.target()) * place;
                    at = world.get::<ChildOf>(entity).map(ChildOf::parent);
                }
                let end = match limb {
                    Limb::Trunk => Vec3::Y * 13.6,
                    Limb::Hips => Vec3::NEG_Y * 2.4,
                    // Beside the middle, where the mesh has them.
                    Limb::RightArm | Limb::LeftArm => {
                        Vec3::new(-0.4, -6.0, middle_of(if limb == Limb::RightArm { ARMS } else { ARMS + 1 }).z)
                    }
                    _ => Vec3::NEG_Y * 6.0,
                };
                (mesh, (limb, place.transform_point(end)))
            })
            .collect()
    }

    /// Runs until the player stands again, and looks at every step.
    fn until_up(app: &mut App, what: &str) -> u32 {
        let mut before = seen(app);
        for step in 0..500 {
            let was = {
                let world = app.world_mut();
                let limp = world.query::<&Limp>().single(world).unwrap();
                (limp.stage, limp.guide.is_some())
            };
            app.update();
            let now = seen(app);
            for (mesh, (limb, at)) in &now {
                assert!(at.is_finite() && at.y > -2.5, "{what}: {limb:?} at {at} in step {step}, {was:?}");
                let far = before[mesh].1.distance(*at);
                // Nobody getting up is quick, and nothing here is instant.
                let most = match was.0 {
                    Stage::Rises(_) => 9.0,
                    _ if was.1 => 60.0,
                    _ => 24.0,
                };
                assert!(far < most, "{what}: {limb:?} leaps {far} in step {step}, {was:?}");
            }
            before = now;
            if !state(app).down() {
                return step;
            }
        }
        panic!("{what}: never up");
    }

    fn stands_well(app: &mut App, what: &str) {
        let at = state(app).position();
        let world = app.world().resource::<CollisionWorld>();
        assert!(!solid_at(world, at.x, at.y, 4.0), "{what}: in a wall at {at}");
        assert_eq!(state(app).z, 0.0, "{what}");
        for _ in 0..25 {
            app.update();
        }
        let head = seen(app).values().find(|(limb, _)| *limb == Limb::Trunk).unwrap().1;
        assert!((head.y - 31.4).abs() < 1.0, "{what}: the head is at {head}");
        assert!(app.world_mut().query::<&Ragdoll>().iter(app.world()).next().is_none());
        assert!(app.world().resource::<Arena>().limbs.is_empty(), "{what}");
    }

    /// As `run_down` does it.
    fn knock(app: &mut App, way: Vec2, speed: f32) -> Vec2 {
        let here = state(app).position();
        app.world_mut().resource_scope(|world, collision: Mut<CollisionWorld>| {
            let mut state = world.resource_mut::<PlayerState>();
            state.knocked_for_tests(&collision, here, way, speed)
        })
    }

    #[test]
    fn hands_and_knees_are_on_the_ground() {
        let low = |rot, waist| lowest(&Pose { rot, waist, ..default() }.parts());
        let (fours, knee) = (low(ALL_FOURS, 8.0), low(ONE_KNEE, 7.6));
        assert!((-0.1..1.6).contains(&fours) && (-2.0..1.6).contains(&knee), "{fours} {knee}");
        // The end of getting there is just that.
        let goal = all_fours().parts();
        let lying = Transform::from_rotation(Quat::from_rotation_z(1.5)).with_translation(Vec3::Y * 4.0);
        let from = Pose::default().parts().map(|part| lying * part);
        for (mixed, goal) in blend(&from, &goal, 1.0).iter().zip(&goal) {
            assert!(mixed.translation.distance(goal.translation) < 0.9, "{mixed:?} {goal:?}");
            assert!(mixed.rotation.angle_between(goal.rotation) < 0.01);
        }
    }

    #[test]
    fn who_is_run_down_falls_limp_and_gets_up() {
        for speed in [KNOCKS_DOWN, 7.0, 12.0, 20.0] {
            let mut app = town(OPEN);
            app.update();
            // There is a wall in the west, and the sea in the south.
            let way = Vec2::from_angle(rand::thread_rng().gen_range(-1.2..0.2));
            let to = knock(&mut app, way, speed);
            let steps = until_up(&mut app, "run down");
            assert!((50..230).contains(&steps), "{steps}");
            let far = (state(&app).position() - OPEN).dot(way);
            assert!((20.0..320.0).contains(&far), "{speed}: {far} to {way} for {to}");
            stands_well(&mut app, "run down");
        }
    }

    #[test]
    fn nobody_gets_up_within_a_wall() {
        let world = crate::world::town_collision();
        let mut rng = rand::thread_rng();
        for _ in 0..6 {
            // The next wall in some direction.
            let way = Vec2::from_angle(rng.gen_range(3.3..6.1));
            let there = |step: i32| OPEN + way * step as f32 * 3.0;
            let Some(step) = (0..900).find(|step| solid_at(&world, there(*step).x, there(*step).y, 7.0)) else {
                continue;
            };
            let (at, wall) = (there(step - 1), there(step + 8));
            let mut app = town(at);
            app.update();
            app.world_mut().resource_mut::<PlayerState>().throw(at, wall, 0.0);
            until_up(&mut app, "by a wall");
            if !state(&app).swimming() {
                stands_well(&mut app, "by a wall");
            }
        }
    }

    #[test]
    fn out_of_the_sky_one_hangs_limp_and_lands_where_there_is_room() {
        for height in [120.0, 700.0, 2400.0] {
            let mut app = town(OPEN);
            app.update();
            app.world_mut().resource_scope(|world, collision: Mut<CollisionWorld>| {
                world.resource_mut::<PlayerState>().fall(&collision, OPEN, height, 90.0, |_| false);
            });
            app.world_mut().resource_mut::<Crime>().health = 1000.0;
            app.update();
            let up = state(&app).z;
            assert!(up > height * 0.9, "{up} of {height}");
            until_up(&mut app, "out of the sky");
            stands_well(&mut app, "out of the sky");
            let lost = 1000.0 - app.world().resource::<Crime>().health;
            assert!((lost - height * 0.1).abs() < 1.0, "{lost} for {height}");
        }
    }

    /// Flat on the ground, or slumped against a wall.
    fn lies_low(app: &App, head: Vec3) {
        let world = app.world().resource::<CollisionWorld>();
        let leans = solid_at(world, head.x, head.z, 10.0);
        assert!(head.y < if leans { 24.0 } else { 9.0 }, "the head is at {head}, by a wall: {leans}");
    }

    #[test]
    fn without_health_one_lies_until_somebody_helps() {
        let mut app = town(OPEN);
        app.update();
        {
            let mut crime = app.world_mut().resource_mut::<Crime>();
            crime.has_help = true;
            crime.hurt(1000.0);
            assert!(crime.is_down());
        }
        for step in 0..260 {
            app.update();
            assert_eq!(state(&app).down(), step >= 7, "{step}");
        }
        let head = seen(&mut app).values().find(|(limb, _)| *limb == Limb::Trunk).unwrap().1;
        lies_low(&app, head);
        app.world_mut().resource_mut::<Crime>().get_up();
        let steps = until_up(&mut app, "helped");
        assert!(steps < 50, "{steps}");
        stands_well(&mut app, "helped");
        // Shot again while getting up.
        app.world_mut().resource_mut::<Crime>().hurt(0.0);
        knock(&mut app, Vec2::X, 8.0);
        while !matches!(app.world_mut().query::<&Limp>().single(app.world()).unwrap().stage, Stage::Rises(6)) {
            app.update();
        }
        app.world_mut().resource_mut::<Crime>().health = 0.0;
        for _ in 0..200 {
            app.update();
        }
        let head = seen(&mut app).values().find(|(limb, _)| *limb == Limb::Trunk).unwrap().1;
        assert!(state(&app).down());
        lies_low(&app, head);
        // The hospital.
        let door = OPEN + Vec2::new(300.0, 0.0);
        app.world_mut().resource_mut::<PlayerState>().wake(door, 90.0);
        app.update();
        app.update();
        assert!(!state(&app).down() && state(&app).position() == door);
        app.world_mut().resource_mut::<Crime>().health = 100.0;
        stands_well(&mut app, "out of hospital");
    }

    #[test]
    fn friends_go_limp_and_are_helped_up() {
        use crate::companions::{follow_bodies, go_limp, Companion};
        for thrown in [false, true] {
            let mut app = town(OPEN - Vec2::Y * 200.0);
            app.add_systems(Update, (go_limp.after(player::go_limp).before(let_fall), follow_bodies.after(get_up)));
            let at = figure_at(OPEN, 0.0, 0.0);
            let friend = (Companion::for_tests(OPEN), Limp::default(), Pose::default(), Stepped::new(at), at);
            let friend = app.world_mut().spawn(friend).id();
            app.update();
            app.world_mut().get_mut::<Companion>(friend).unwrap().fell_for_tests(thrown);
            for _ in 0..320 {
                app.update();
            }
            let one = app.world().get::<Companion>(friend).unwrap();
            let doll = app.world().get::<Ragdoll>(friend).unwrap();
            assert!(!one.stands() && !doll.awake && doll.middle().y < 11.0, "{} {}", doll.awake, doll.middle());
            let world = app.world().resource::<CollisionWorld>();
            assert!(!solid_at(world, one.beside().x, one.beside().y, 4.0));
            assert!(one.position.distance(OPEN) < 260.0 && (one.position.distance(OPEN) > 25.0 || !thrown));
            app.world_mut().get_mut::<Companion>(friend).unwrap().helped_for_tests();
            let mut steps = 0;
            while !app.world().get::<Companion>(friend).unwrap().stands() {
                app.update();
                steps += 1;
                assert!(steps < 60);
            }
            assert!(steps > 20 && app.world().get::<Ragdoll>(friend).is_none());
            assert_eq!(app.world().get::<Stepped>(friend).unwrap().target().translation.y, 0.0);
        }
    }

    #[test]
    fn who_dies_on_a_car_falls_on_it_and_never_through_it() {
        for _ in 0..4 {
            let mut app = town(OPEN - Vec2::Y * 200.0);
            let parked = || crate::vehicles::parked(&crate::vehicles::MUSTANG, OPEN - Vec2::Y * 200.0, 0.0);
            let car = parked();
            app.world_mut().spawn(parked());
            app.world_mut().resource_mut::<PlayerState>().z = car.roof + 2.0;
            for _ in 0..20 {
                app.update();
            }
            assert!(state(&app).on_deck() && state(&app).z > 20.0, "{}", state(&app).z);
            app.world_mut().resource_mut::<Crime>().health = 0.0;
            for _ in 0..200 {
                app.update();
                let within = |spot: &Vec3| car.covers(spot.xz(), -4.0) && spot.y < car.top(spot.xz()) - 4.0;
                let doll = app.world_mut().query::<&Ragdoll>().iter(app.world()).next();
                let deep = doll.map_or(0, |doll| doll.spots().filter(|spot| within(spot)).count());
                assert!(deep <= 1, "{deep} parts within the car");
            }
            assert!(state(&app).down());
        }
    }

    #[test]
    fn who_dies_in_the_air_falls_down() {
        let world = crate::world::town_collision();
        let sea = (0..2000)
            .map(|step| OPEN + Vec2::new(0.0, step as f32 * 4.0))
            .find(|at| world.in_sea(*at) && world.in_sea(*at + Vec2::Y * 60.0))
            .unwrap() + Vec2::Y * 30.0;
        for (at, height) in [(OPEN, 30.0), (OPEN, 400.0), (sea, 400.0)] {
            let mut app = town(at);
            app.update();
            {
                let mut state = app.world_mut().resource_mut::<PlayerState>();
                (state.z, state.flying) = (height, true);
            }
            app.world_mut().resource_mut::<Crime>().health = 0.0;
            for _ in 0..220 {
                app.update();
            }
            let head = seen(&mut app).values().find(|(limb, _)| *limb == Limb::Trunk).unwrap().1;
            assert!(state(&app).z < 9.0 && head.y < 24.0, "{} and {head} from {height}", state(&app).z);
        }
    }

    #[test]
    fn who_lies_on_a_rock_is_helped_from_beside_it() {
        let world = crate::world::town_collision();
        let high = |at: Vec2| solid_at(&world, at.x, at.y, 1.0);
        // Deeper in than anybody reaches from the edge.
        let rock = (0..60)
            .flat_map(|ring| (0..32).map(move |turn| OPEN + Vec2::from_angle(turn as f32 * 0.196) * ring as f32 * 6.0))
            .find(|at| (0..16).all(|turn| high(*at + Vec2::from_angle(turn as f32 * 0.393) * 27.0)));
        let rock = rock.expect("a rock lies near");
        let beside = room_at(&world, &[], rock).expect("there is ground around it");
        assert!(!solid_at(&world, beside.x, beside.y, 4.0) && beside.distance(rock) > 27.0);
        for friend in [false, true] {
            let mut one = crate::companions::Companion::for_tests(rock);
            one.lies_for_tests(friend.then_some(beside));
            assert_eq!(one.reached_from(beside), friend, "help is near only once it is measured from the ground");
        }
    }

    #[test]
    fn who_comes_down_in_the_sea_swims() {
        let world = crate::world::town_collision();
        let beach = (0..2000)
            .map(|step| OPEN + Vec2::new(0.0, step as f32 * 4.0))
            .find(|at| world.in_sea(*at))
            .expect("the sea is in the south");
        let mut app = town(beach - Vec2::Y * 30.0);
        app.update();
        app.world_mut().resource_mut::<PlayerState>().throw(beach - Vec2::Y * 30.0, beach + Vec2::Y * 60.0, 0.0);
        for _ in 0..90 {
            app.update();
        }
        assert!(state(&app).swimming() && !state(&app).down());
    }

    #[test]
    fn without_ragdolls_the_player_falls_as_before() {
        let mut app = town(OPEN);
        app.world_mut().resource_mut::<Settings>().ragdolls = false;
        app.update();
        knock(&mut app, Vec2::X, 12.0);
        let mut steps = 0;
        while state(&app).down() {
            app.update();
            steps += 1;
            assert!(app.world_mut().query::<&Ragdoll>().iter(app.world()).next().is_none());
        }
        assert!(steps < 70, "{steps}");
    }
}
