//! People with a part to play: friends, clients, shopkeepers and their guests.

use bevy::prelude::*;
use rand::Rng;

use crate::heroes::Hero;
use crate::library::Library;
use crate::npcs::{dress, fall_dead, spawn_shadow};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::blocked_at;
use crate::rig::{figure_at, spawn_figure, Pose, PED_RUN, PED_WALK};
use crate::steps::Stepped;
use crate::vehicles::Vehicle;
use crate::world::CollisionWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Eric or Franky, whichever is not played.
    Friend(Hero),
    GunDealer,
    Waitress,
    WebDealer,
    /// Guests and taxi clients, by what they wear.
    Guest(usize),
    /// A woman among the guests, `pedwoman1`.
    Lady(usize),
}

/// As much as a townsman has.
const HEALTH: f32 = 20.0;

#[derive(Component)]
pub struct Actor {
    pub role: Role,
    /// Somebody of the streets stands in for them, see `holdup.rs`.
    pub away: bool,
    pub position: Vec2,
    pub direction: f32,
    /// Walks here and stops.
    pub goal: Option<Vec2>,
    /// Strolls about within this distance of where they started.
    roams: Option<(Vec2, f32)>,
    speed: f32,
    pause: u32,
    /// Steps since a bullet or a car hit them.
    hurt: Option<u32>,
    /// What bare hands can still do to them.
    health: f32,
}

impl Actor {
    pub fn unharmed(&self) -> bool {
        self.hurt.is_none() && !self.away
    }

    pub fn harm(&mut self) {
        self.hurt.get_or_insert(0);
    }

    /// A punch or a kick.
    pub fn bruise(&mut self, damage: f32) {
        self.health -= damage;
        if self.health <= 0.0 {
            self.harm();
        }
    }

    #[cfg(test)]
    pub fn for_tests(position: Vec2) -> Self {
        Self {
            role: Role::Guest(0),
            away: false,
            position,
            direction: 0.0,
            goal: None,
            roams: None,
            speed: 0.0,
            pause: 0,
            hurt: None,
            health: HEALTH,
        }
    }

    pub fn covers(&self, point: Vec2, z: f32) -> bool {
        self.unharmed() && self.position.distance(point) < 8.0 && (0.0..36.0).contains(&z)
    }
}

pub fn spawn_actor(
    commands: &mut Commands,
    library: &mut Library,
    role: Role,
    position: Vec2,
    direction: f32,
) -> Entity {
    let legs = |number: usize| format!("s_tex_pllegs_{number}");
    let clothes = match role {
        Role::Friend(hero) => hero.outfit(library),
        Role::GunDealer => dress(library, "ped2", "s_tex_wepguy_0", &legs(4), None),
        Role::WebDealer => dress(library, "ped2", "s_tex_peds_1", &legs(4), None),
        Role::Waitress => {
            dress(library, "ped2fat", "s_sprite6526_0", &legs(1), Some("ped2fatfousta"))
        }
        Role::Guest(look) => {
            let body = format!("s_tex_peds_{}", look % 5);
            dress(library, "ped1", &body, &legs(look % 5), None)
        }
        Role::Lady(look) => {
            let body = format!("s_tex_pedsfemales_{}", look % 4);
            dress(library, "pedwmnbody", &body, &legs(0), Some("pedwmnfousta"))
        }
    };
    let at = figure_at(position, 0.0, direction);
    let entity = commands
        .spawn((
            Actor {
                role,
                away: false,
                position,
                direction,
                goal: None,
                roams: None,
                speed: 0.0,
                pause: 60,
                hurt: None,
                health: HEALTH,
            },
            Pose::default(),
            Stepped::new(at),
            at,
        ))
        .id();
    let sockets = spawn_figure(commands, entity, &clothes);
    if let Role::Friend(hero) = role {
        hero.put_on_shoes(commands, library, &sockets);
    }
    spawn_shadow(commands, library, entity);
    entity
}

/// Let somebody stroll about.
pub fn roam(commands: &mut Commands, actor: Entity, home: Vec2, reach: f32) {
    commands
        .entity(actor)
        .entry::<Actor>()
        .and_modify(move |mut actor| actor.roams = Some((home, reach)));
}

/// Walk one step.
pub fn act(
    collision: Res<CollisionWorld>,
    mut actors: Query<(&mut Actor, &mut Pose, &mut Stepped)>,
) {
    let mut rng = rand::thread_rng();
    for (mut actor, mut pose, mut stepped) in &mut actors {
        let actor = &mut *actor;
        if actor.away {
            continue;
        }
        if let Some(steps) = &mut actor.hurt {
            if *steps < 70 {
                fall_dead(&mut pose, *steps);
                *steps += 1;
            }
            continue;
        }
        if let (None, Some((home, reach))) = (actor.goal, actor.roams) {
            actor.pause = actor.pause.saturating_sub(1);
            if actor.pause == 0 {
                actor.pause = rng.gen_range(60..260);
                let way = direction_vector(rng.gen_range(0.0..360.0));
                actor.goal = Some(home + way * rng.gen_range(0.0..reach));
            }
        }
        let wanted = match actor.goal {
            Some(goal) if actor.position.distance(goal) > 3.0 => {
                let towards = vector_direction(goal - actor.position);
                let turn = turn_between(actor.direction, towards).clamp(-20.0, 20.0);
                actor.direction += turn;
                if actor.roams.is_some() { 1.0 } else { 2.5 }
            }
            _ => {
                actor.goal = None;
                0.0
            }
        };
        actor.speed += (wanted - actor.speed).clamp(-0.3, 0.3);
        let step = direction_vector(actor.direction) * actor.speed;
        let next = actor.position + step;
        if actor.roams.is_some() && blocked_at(&collision, next.x, next.y, 6.0) {
            actor.goal = None;
            actor.speed = 0.0;
        } else {
            actor.position = next;
        }
        if actor.speed < 0.1 {
            pose.stand();
        } else if actor.speed > 1.5 {
            pose.stride(&PED_RUN, actor.speed / 16.0, -actor.speed);
        } else {
            pose.stride(&PED_WALK, actor.speed / 6.0, -actor.speed);
        }
        pose.step();
        stepped.set(figure_at(actor.position, 0.0, actor.direction));
    }
}

/// Cars do not spare them.
pub fn run_actors_over(vehicles: Query<&Vehicle>, mut actors: Query<&mut Actor>) {
    for mut actor in &mut actors {
        let hit = vehicles
            .iter()
            .any(|vehicle| vehicle.motion.speed() > 4.5 && vehicle.covers(actor.position, 3.0));
        if hit && actor.unharmed() {
            actor.harm();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hurt_people_stay_hurt() {
        let mut actor = Actor::for_tests(Vec2::ZERO);
        assert!(actor.covers(Vec2::new(5.0, 0.0), 20.0));
        actor.harm();
        assert!(!actor.unharmed() && !actor.covers(Vec2::ZERO, 20.0));
    }
}
