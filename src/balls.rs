//! The basketballs on the two courts, `obj_basketball`: they roll away when
//! the player runs into them and bounce off walls.

use bevy::prelude::*;

use crate::library::Library;
use crate::physics::direction_vector;
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::world::{room_objects, CollisionWorld};

const RADIUS: f32 = 2.5;
const FRICTION: f32 = 0.1;
/// The player kicks a ball that is this close.
const REACH: f32 = 9.0;
/// Degrees it turns for each pixel it rolls.
const SPIN: f32 = 6.0;
const FASTEST: f32 = 16.0;

#[derive(Component)]
pub(crate) struct Ball {
    at: Vec2,
    velocity: Vec2,
    rolled: f32,
    /// Degrees; it keeps facing this way when it stops.
    direction: f32,
}

impl Ball {
    fn root(&self) -> Transform {
        Transform::from_xyz(self.at.x, 0.0, self.at.y)
            .with_rotation(Quat::from_rotation_y(self.direction.to_radians()))
    }

    fn turn(&self) -> Quat {
        Quat::from_rotation_z(-self.rolled.to_radians())
    }

    fn step(&mut self, blocked: impl Fn(Vec2) -> bool) {
        let speed = self.velocity.length();
        if speed <= FRICTION {
            self.velocity = Vec2::ZERO;
            return;
        }
        let slower = if speed > FASTEST { speed * 0.98 } else { speed };
        self.velocity *= (slower - FRICTION) / speed;
        // Short enough pieces to find every wall.
        let pieces = (self.velocity.length() / RADIUS).ceil().max(1.0);
        for _ in 0..pieces as u32 {
            let piece = self.velocity / pieces;
            if blocked(self.at + piece) {
                let sideways = blocked(self.at + piece.with_y(0.0));
                let lengthways = blocked(self.at + piece.with_x(0.0));
                if sideways || !lengthways {
                    self.velocity.x = -self.velocity.x;
                }
                if lengthways || !sideways {
                    self.velocity.y = -self.velocity.y;
                }
            } else {
                self.at += piece;
            }
        }
        self.direction = crate::physics::vector_direction(self.velocity);
        self.rolled = (self.rolled + self.velocity.length() * SPIN) % 360.0;
    }
}

/// The ball itself, which rolls, unlike its shadow.
#[derive(Component)]
pub(crate) struct Leather(Entity);

pub fn setup_balls(mut commands: Commands, mut library: Library) {
    let ball = library.meshes.add(Sphere::new(RADIUS).mesh().uv(16, 10));
    let leather = library.solid("b_tex_bskball");
    let shadow = library.floor([-2.0, -2.0], [2.0, 2.0]);
    let dark = library.tinted("b_pl_shadow", [0, 0, 0], 120);
    for (name, x, y) in room_objects(include_str!("../assets/room399.tsv")) {
        if name != "obj_basketball" {
            continue;
        }
        let state = Ball {
            at: Vec2::new(x, y),
            velocity: Vec2::ZERO,
            rolled: 0.0,
            direction: 0.0,
        };
        let root = state.root();
        let entity = commands.spawn((state, Stepped::new(root), root)).id();
        let middle = Transform::from_xyz(0.0, RADIUS, 0.0);
        commands.spawn((
            Leather(entity),
            Mesh3d(ball.clone()),
            MeshMaterial3d(leather.clone()),
            Stepped::new(middle),
            middle,
            ChildOf(entity),
        ));
        commands.spawn((
            Mesh3d(shadow.clone()),
            MeshMaterial3d(dark.clone()),
            Transform::from_xyz(0.0, 0.3, 0.0),
            ChildOf(entity),
        ));
    }
}

pub fn roll_balls(
    player: Res<PlayerState>,
    collision: Res<CollisionWorld>,
    mut balls: Query<(&mut Ball, &mut Stepped), Without<Leather>>,
    mut leather: Query<(&Leather, &mut Stepped), Without<Ball>>,
) {
    for (mut ball, mut stepped) in &mut balls {
        let speed = player.vel.length();
        if speed > 0.5 && player.position().distance(ball.at) < REACH {
            ball.velocity = direction_vector(crate::physics::vector_direction(player.vel)) * speed * 1.5;
        }
        if ball.velocity == Vec2::ZERO {
            continue;
        }
        ball.step(|at| collision.blocked(at.x, at.y));
        stepped.set(ball.root());
    }
    for (leather, mut stepped) in &mut leather {
        if let Ok((ball, _)) = balls.get(leather.0) {
            let turned = stepped.target().with_rotation(ball.turn());
            stepped.set(turned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kicked(velocity: Vec2) -> Ball {
        Ball { at: Vec2::ZERO, velocity, rolled: 0.0, direction: 0.0 }
    }

    #[test]
    fn a_kicked_ball_comes_to_rest() {
        let mut ball = kicked(Vec2::new(6.0, 0.0));
        for _ in 0..100 {
            ball.step(|_| false);
        }
        assert_eq!(ball.velocity, Vec2::ZERO);
        assert!(ball.at.x > 100.0 && ball.at.y == 0.0);
    }

    #[test]
    fn walls_send_it_back() {
        let mut ball = kicked(Vec2::new(8.0, 3.0));
        for _ in 0..20 {
            ball.step(|at| at.x > 30.0);
            assert!(ball.at.x <= 30.0);
        }
        assert!(ball.velocity.x < 0.0 && ball.velocity.y > 0.0);
    }
}
