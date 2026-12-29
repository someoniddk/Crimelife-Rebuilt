//! Fighting with bare hands. Not in the original: the user's wish.
//!
//! With no weapon in hand the fire button throws a left, a right and then a
//! kick. A blow lands a few steps after it starts, on whoever is nearest in
//! front; what it does to them is up to `npcs::suffer`.

use bevy::prelude::*;

use crate::actors::Actor;
use crate::bowling::Bowling;
use crate::holdup::fighting;
use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::grapple::Grapple;
use crate::interiors::Place;
use crate::gore::Hit;
use crate::npcs::{Cause, Harm, Ped};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::{CameraRig, PlayerState};
use crate::rig::{
    approach, Pose, LEAN, LEFT_ARM, LEFT_FOREARM, RIGHT_ARM, RIGHT_FOREARM, RIGHT_SHIN,
    RIGHT_THIGH,
};
use crate::steps::Presses;
use crate::vehicles::DrivingState;
use crate::weapons::WeaponState;
use crate::world::CollisionWorld;

/// Steps after a blow in which the next one still follows on from it, and in
/// which the hands stay up.
const COMBO_PAUSE: u32 = 20;
/// A blow turns to whoever is this near, and this far to the side of where the
/// camera looks at most.
const NOTICES: f32 = 55.0;
const NOTICES_ASIDE: f32 = 70.0;
/// How far to the side it still lands.
const HITS_ASIDE: f32 = 50.0;
/// Nobody is hit from higher up than this.
const HITS_BELOW: f32 = 20.0;
/// Upper arm and forearm of a raised fist.
pub const GUARD: [f32; 2] = [40.0, 95.0];
/// The same for townspeople, whose arms have no elbows.
pub const STRAIGHT_GUARD: [f32; 2] = [65.0, 0.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Left,
    Right,
    Kick,
}

impl Blow {
    const COMBO: [Self; 3] = [Self::Left, Self::Right, Self::Kick];

    /// The step in which it lands.
    pub fn lands(self) -> u32 {
        if self == Self::Kick { 5 } else { 3 }
    }

    pub fn steps(self) -> u32 {
        if self == Self::Kick { 14 } else { 9 }
    }

    /// People keep `BODIES` apart, so this has to be well above that.
    pub fn reach(self) -> f32 {
        if self == Self::Kick { 34.0 } else { 28.0 }
    }

    /// All three together bring a townsman down.
    pub fn damage(self) -> f32 {
        if self == Self::Kick { 10.0 } else { 5.0 }
    }

    /// Pixels per step at first.
    fn push(self) -> f32 {
        if self == Self::Kick { 5.0 } else { 0.8 }
    }

    pub fn sound(self) -> Sfx {
        if self == Self::Kick { Sfx::Kick } else { Sfx::Punch }
    }

    /// Move the limbs of a figure that has already taken its step.
    pub fn show(self, step: u32, pose: &mut Pose, guard: [f32; 2]) {
        raise_guard(pose, guard);
        let out = step + 1 >= self.lands() && step <= self.lands() + 2;
        let drawn_back = step + 1 < self.lands();
        let (upper, lower) = match self {
            Self::Left => (LEFT_ARM, LEFT_FOREARM),
            Self::Right => (RIGHT_ARM, RIGHT_FOREARM),
            Self::Kick => (RIGHT_THIGH, RIGHT_SHIN),
        };
        let (goal, most) = match self {
            Self::Kick if out => ([80.0, -5.0], 50.0),
            Self::Kick if drawn_back => ([50.0, -85.0], 40.0),
            // The foot comes down again before the next step.
            Self::Kick => ([pose.goal[upper], pose.goal[lower]], 18.0),
            _ if out => ([88.0, 4.0], 60.0),
            _ if drawn_back => ([-15.0, 100.0], 40.0),
            _ => (guard, 25.0),
        };
        for (joint, goal) in [upper, lower].into_iter().zip(goal) {
            pose.rot[joint] = approach(pose.rot[joint], goal, most);
        }
        if self == Self::Kick && (out || drawn_back) {
            pose.rot[LEAN] = approach(pose.rot[LEAN], 10.0, 8.0);
        }
    }
}

pub fn raise_guard(pose: &mut Pose, guard: [f32; 2]) {
    for (joint, goal) in [RIGHT_ARM, RIGHT_FOREARM, LEFT_ARM, LEFT_FOREARM]
        .into_iter()
        .zip([guard, guard].concat())
    {
        pose.rot[joint] = approach(pose.rot[joint], goal, 25.0);
    }
    pose.forearm_roll = 0.0;
}

/// The player's.
#[derive(Resource, Default, Debug)]
pub struct Fists {
    /// Under way, and for how many steps.
    blow: Option<(Blow, u32)>,
    /// The place in the combination of the blow that comes next.
    next: usize,
    /// Steps until the combination is forgotten.
    warm: u32,
    /// A click during a blow is good for the next one.
    queued: bool,
    facing: f32,
}

impl Fists {
    /// Where the player looks during a blow.
    pub fn facing(&self) -> Option<f32> {
        self.blow.map(|_| self.facing)
    }

    pub fn show(&self, pose: &mut Pose) {
        match self.blow {
            Some((blow, step)) => blow.show(step, pose, GUARD),
            None if self.warm > 0 => raise_guard(pose, GUARD),
            None => {}
        }
    }

    /// One step. A blow that begins or lands in it is returned.
    fn step(&mut self, clicked: bool) -> (Option<Blow>, Option<Blow>) {
        self.queued |= clicked;
        let mut landed = None;
        if let Some((blow, step)) = &mut self.blow {
            *step += 1;
            if *step == blow.lands() {
                landed = Some(*blow);
            }
            if *step >= blow.steps() {
                self.blow = None;
                self.warm = COMBO_PAUSE;
            }
        } else {
            self.warm = self.warm.saturating_sub(1);
            if self.warm == 0 {
                self.next = 0;
            }
        }
        if self.blow.is_some() || !std::mem::take(&mut self.queued) {
            return (None, landed);
        }
        let blow = Blow::COMBO[self.next];
        self.next = (self.next + 1) % Blow::COMBO.len();
        self.blow = Some((blow, 0));
        (Some(blow), landed)
    }
}

/// The nearest within `reach`, at most `aside` degrees off `way`.
fn nearest<T>(
    people: impl Iterator<Item = (T, Vec2)>,
    here: Vec2,
    way: f32,
    reach: f32,
    aside: f32,
) -> Option<(T, Vec2)> {
    people
        .filter(|(_, at)| {
            let distance = at.distance(here);
            // Whoever stands in the same place is in front as well.
            distance <= reach
                && (distance < 1.0 || turn_between(way, vector_direction(*at - here)).abs() <= aside)
        })
        .min_by(|one, other| one.1.distance(here).total_cmp(&other.1.distance(here)))
}

/// Comes before `weapons::use_weapon`, and leaves it the click whenever there
/// is something else in the player's hand.
#[allow(clippy::too_many_arguments)]
pub fn fight(
    mut presses: ResMut<Presses>,
    (place, bowling): (Res<Place>, Res<Bowling>),
    audio: Res<GameAudio>,
    world: Res<CollisionWorld>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    weapons: Res<WeaponState>,
    grapple: Res<Grapple>,
    camera: Res<CameraRig>,
    mut player: ResMut<PlayerState>,
    mut fists: ResMut<Fists>,
    mut harm: MessageWriter<Harm>,
    peds: Query<(Entity, &Ped)>,
    mut actors: Query<(Entity, &mut Actor)>,
) {
    if !fighting(&place, &crime, &bowling) {
        // The lanes have had their click by now. It must not wait for the
        // player to come out.
        presses.fire = false;
        *fists = Fists::default();
        return;
    }
    let ready = weapons.selected.is_none()
        && driving.active.is_none()
        && crime.alive()
        && !player.down()
        && !player.rolling()
        && !player.swimming()
        && !player.flying
        && !grapple.towing();
    if !ready {
        *fists = Fists::default();
        return;
    }
    let (begun, landed) = fists.step(std::mem::take(&mut presses.fire));
    if begun.is_none() && landed.is_none() && fists.blow.is_none() {
        return;
    }
    let here = player.position();
    let people: Vec<(Entity, Vec2)> = peds
        .iter()
        .filter(|(_, ped)| ped.can_be_hit() && !ped.is_companion())
        .map(|(entity, ped)| (entity, ped.position))
        .chain(
            actors
                .iter()
                .filter(|(_, actor)| actor.unharmed())
                .map(|(entity, actor)| (entity, actor.position)),
        )
        .filter(|(_, at)| at.distance(here) <= NOTICES && player.z < HITS_BELOW)
        .filter(|(_, at)| world.sees(here, *at))
        .collect();
    if let Some(blow) = landed {
        let target = nearest(people.iter().copied(), here, fists.facing, blow.reach(), HITS_ASIDE);
        if let Some((target, _)) = target {
            audio.play(blow.sound());
            if let Ok((_, mut actor)) = actors.get_mut(target) {
                actor.bruise(blow.damage());
            }
            let way = direction_vector(fists.facing);
            let at = (here + way * 10.0).extend(if blow == Blow::Kick { 21.0 } else { 30.5 });
            harm.write(Harm {
                target,
                cause: Cause::Blow { damage: blow.damage() },
                push: way * blow.push(),
                by_player: true,
                hit: Some(Hit { at, way: way.extend(0.0), tears: false }),
            });
        }
    }
    if begun.is_some() {
        audio.play(Sfx::Swing);
        fists.facing = camera.yaw;
    }
    // Until it lands, it follows whom it is meant for.
    if fists.blow.is_some_and(|(blow, step)| step < blow.lands()) {
        let meant = nearest(people.into_iter(), here, camera.yaw, NOTICES, NOTICES_ASIDE);
        if let Some((_, at)) = meant.filter(|(_, at)| at.distance(here) >= 1.0) {
            fists.facing = vector_direction(at - here);
        }
    }
    if let Some(facing) = fists.facing() {
        player.dir = facing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::PedKind;
    use crate::player::BODIES;

    #[test]
    fn a_combination_is_left_right_kick() {
        let mut fists = Fists::default();
        let (mut begun, mut landed) = (Vec::new(), Vec::new());
        // Somebody who clicks like mad gets no more blows for it.
        for _ in 0..40 {
            let (begins, lands) = fists.step(true);
            begun.extend(begins);
            landed.extend(lands);
        }
        assert_eq!(begun, [Blow::Left, Blow::Right, Blow::Kick, Blow::Left]);
        assert_eq!(landed, begun);
        // After a while it starts again from the left.
        let mut fists = Fists::default();
        assert_eq!(fists.step(true).0, Some(Blow::Left));
        for _ in 0..Blow::Left.steps() + COMBO_PAUSE {
            assert_eq!(fists.step(false).0, None);
        }
        assert!(fists.facing().is_none());
        assert_eq!(fists.step(true).0, Some(Blow::Left));
    }

    #[test]
    fn blows_reach_those_who_keep_their_distance() {
        for blow in Blow::COMBO {
            assert!(blow.reach() > BODIES + 8.0 && blow.lands() < blow.steps());
            assert!(blow.reach() <= NOTICES);
        }
        let people = [(1, Vec2::new(-15.0, 0.0)), (2, Vec2::new(26.0, 0.0)), (3, Vec2::new(20.0, 3.0))];
        let hit = |way, reach| nearest(people.into_iter(), Vec2::ZERO, way, reach, 50.0).map(|hit| hit.0);
        assert_eq!(hit(0.0, 28.0), Some(3), "the nearest in front");
        assert_eq!(hit(180.0, 28.0), Some(1));
        assert_eq!(hit(90.0, 28.0), None);
        assert_eq!(hit(0.0, 10.0), None);
    }

    #[test]
    fn a_punch_stretches_the_arm_and_a_kick_the_leg() {
        for blow in Blow::COMBO {
            let mut pose = Pose::default();
            let mut furthest = [0f32; 2];
            for step in 0..blow.steps() {
                pose.step();
                blow.show(step, &mut pose, GUARD);
                if step == blow.lands() {
                    let limb = match blow {
                        Blow::Left => [LEFT_ARM, LEFT_FOREARM],
                        Blow::Right => [RIGHT_ARM, RIGHT_FOREARM],
                        Blow::Kick => [RIGHT_THIGH, RIGHT_SHIN],
                    };
                    furthest = limb.map(|joint| pose.rot[joint]);
                }
            }
            assert!(furthest[0] > 60.0 && furthest[1].abs() < 30.0, "{blow:?} {furthest:?}");
            assert!(pose.rot[RIGHT_THIGH] < 10.0, "back on both feet");
        }
    }

    fn ring(selected: bool, victim: Vec2) -> (App, Entity) {
        let mut app = App::new();
        let here = Vec2::new(4200.0, 6500.0);
        let mut player = PlayerState::default();
        player.place(here, 180.0);
        let mut weapons = WeaponState::default();
        weapons.selected = selected.then_some(crate::weapons::WeaponKind::Pistol);
        let mut camera = CameraRig::default();
        camera.yaw = 0.0;
        app.insert_resource(player)
            .insert_resource(camera)
            .insert_resource(crate::world::town_collision())
            .insert_resource(weapons)
            .insert_resource(GameAudio::silent())
            .init_resource::<Presses>()
            .init_resource::<Place>()
            .init_resource::<Bowling>()
            .init_resource::<Crime>()
            .init_resource::<DrivingState>()
            .init_resource::<Grapple>()
            .init_resource::<Fists>()
            .add_message::<Harm>()
            .add_systems(Update, fight);
        let victim = app.world_mut().spawn(Ped::for_tests(PedKind::Man(0), here + victim)).id();
        app.world_mut().resource_mut::<Presses>().fire = true;
        (app, victim)
    }

    fn harmed(app: &mut App) -> Vec<Entity> {
        let mut all = Vec::new();
        for _ in 0..12 {
            app.update();
            all.extend(app.world_mut().resource_mut::<Messages<Harm>>().drain().map(|harm| harm.target));
        }
        all
    }

    #[test]
    fn only_bare_hands_punch() {
        let (mut app, victim) = ring(false, Vec2::new(18.0, 0.0));
        app.update();
        assert_eq!(app.world().resource::<PlayerState>().dir, 0.0, "turns to them");
        assert_eq!(harmed(&mut app), [victim], "once");
        let (mut app, _) = ring(false, Vec2::new(45.0, 0.0));
        assert!(harmed(&mut app).is_empty(), "too far away");
        let (mut app, _) = ring(false, Vec2::new(-18.0, 0.0));
        assert!(harmed(&mut app).is_empty(), "behind");
        let (mut app, _) = ring(true, Vec2::new(18.0, 0.0));
        assert!(harmed(&mut app).is_empty());
        assert!(app.world().resource::<Presses>().fire, "the gun gets the click");
    }

    #[test]
    fn an_actor_takes_more_than_one_punch() {
        let (mut app, victim) = ring(false, Vec2::new(18.0, 0.0));
        let at = app.world().get::<Ped>(victim).unwrap().position;
        app.world_mut().despawn(victim);
        let friend = app.world_mut().spawn(Actor::for_tests(at)).id();
        let well = |app: &App| app.world().get::<Actor>(friend).unwrap().unharmed();
        assert_eq!(harmed(&mut app), [friend], "for the bruise");
        assert!(well(&app));
        for _ in 0..3 {
            app.world_mut().resource_mut::<Presses>().fire = true;
            harmed(&mut app);
        }
        assert!(!well(&app));
    }
}
