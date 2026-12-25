//! Light poles and phone booths, `obj_column1` and `obj_phonebooth`, and the
//! three kinds of light poles in Torina City, `labacolona`: people walk round
//! them, and a vehicle that is fast enough knocks them over. The rules of
//! Crimelife 2 are the same as those of Crimelife 3.
//!
//! In the original both tilt to a random side and end half in the ground. Here
//! they fall the way they are hit and lie on the street.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::library::Library;
use crate::modelfmt::{asset, gm_to_bevy, ModelCache};
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::PlayerState;
use crate::steps::Stepped;
use crate::torina::Drawing;
use crate::world::{placed_rotation, room_objects, CollisionWorld};

/// `d3d_transform_set_scaling(6.4, 6.4, 6.4)`
const SCALE: f32 = 6.4;
/// `strength`: every step takes the speed of the vehicle from it.
const STRENGTH: f32 = 15.0;
/// Slower vehicles only run into it.
pub const FAST: f32 = 5.0;
/// It flies on at this part of the vehicle's speed.
const THROW: f32 = 1.5;
const FRICTION: f32 = 0.3;
const GRAVITY: f32 = 0.5;
/// Degrees a step it tilts; the original takes `random(4)` for two axes.
const SLOWEST_TILT: f32 = 2.0;
const FASTEST_TILT: f32 = 5.0;
const FLAT: f32 = 90.0;
/// Degrees a step it slides along a wall.
const SLIDE: f32 = 5.0;
/// Somebody has put it up again when the player comes back from this far.
const REPAIR_DISTANCE: f32 = 2_600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pole,
    Booth,
    Lamp(Lamp),
}

/// The light poles of Torina City.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    /// With an arm that holds the light.
    Arm,
    /// With a globe on top.
    Globe,
    /// Like the first, but twice as large.
    Tall,
}

impl Lamp {
    pub const ALL: [Self; 3] = [Self::Arm, Self::Globe, Self::Tall];

    /// As `make_torina.py` calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Arm => "arm",
            Self::Globe => "globe",
            Self::Tall => "tall",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lamp| lamp.name() == name)
    }

    pub fn drawing(self) -> Option<Drawing> {
        let file = asset(&format!("torina/lamp_{}.bin", self.name()));
        Drawing::parse(&std::fs::read(file).ok()?)
    }
}

impl Kind {
    fn new(name: &str) -> Option<Self> {
        match name {
            "obj_column1" => Some(Self::Pole),
            "obj_phonebooth" => Some(Self::Booth),
            _ => None,
        }
    }

    /// Model and texture; the lamps are drawings.
    fn model(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Pole => Some(("column1", "b_background709")),
            Self::Booth => Some(("phonebooth", "b_tex_phonebooth")),
            Self::Lamp(_) => None,
        }
    }

    /// Middle of what stands on the ground, from the object's own place, and
    /// how far it reaches.
    fn foot(self) -> (Vec2, f32) {
        match self {
            Self::Pole => (Vec2::ZERO, 2.5),
            Self::Booth => (Vec2::new(-4.5, 0.0), 8.0),
            Self::Lamp(Lamp::Arm) => (Vec2::new(-3.0, 0.0), 3.0),
            Self::Lamp(Lamp::Globe) => (Vec2::ZERO, 3.0),
            Self::Lamp(Lamp::Tall) => (Vec2::new(-6.0, 0.0), 6.0),
        }
    }

    fn sound(self) -> Sfx {
        match self {
            Self::Pole | Self::Lamp(_) => Sfx::PoleHit,
            Self::Booth => Sfx::BoothHit,
        }
    }

    /// Which way to turn while falling `towards`, so that it lies flat: the
    /// booth on one of its sides, the pole with its arm on the ground.
    fn settle(self, turned: f32, towards: f32) -> f32 {
        let sides: &[f32] = match self {
            // The arm points along -90 of the model.
            Self::Pole => &[0.0, 180.0],
            Self::Booth => &[0.0, 90.0, 180.0, 270.0],
            Self::Lamp(Lamp::Globe) => &[],
            // Here the arm points ahead.
            Self::Lamp(_) => &[90.0, 270.0],
        };
        let turns = sides.iter().map(|side| turn_between(turned, towards + side));
        turns.min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0)
    }
}

/// Whether the model of an object is drawn here and not with the town.
pub fn stands_alone(name: &str) -> bool {
    Kind::new(name).is_some()
}

/// What stands in the way; the world keeps it, so that everybody knows.
#[derive(Clone, Debug)]
pub struct Post {
    kind: Kind,
    /// Place and direction of the object.
    origin: Vec2,
    direction: f32,
    pub at: Vec2,
    pub radius: f32,
    pub standing: bool,
    strength: f32,
}

impl Post {
    pub fn is_light(&self) -> bool {
        !matches!(self.kind, Kind::Booth)
    }

    pub fn new(kind: Kind, origin: Vec2, direction: f32) -> Self {
        let (offset, radius) = kind.foot();
        let at = origin + direction_vector(direction) * offset.x;
        Self { kind, origin, direction, at, radius, standing: true, strength: STRENGTH }
    }

    /// One step in which a vehicle of this speed touches it. True when it gives
    /// way.
    pub fn strike(&mut self, speed: f32) -> bool {
        if speed > FAST {
            self.strength -= speed;
            self.standing = self.strength > 0.0;
        }
        !self.standing
    }
}

pub fn posts(room: &str) -> Vec<Post> {
    room_objects(room)
        .filter_map(|(name, x, y)| {
            let direction = placed_rotation(room, name, x, y);
            Some(Post::new(Kind::new(name)?, Vec2::new(x, y), direction))
        })
        .collect()
}

/// A vehicle has run into one of the posts.
#[derive(Message, Clone, Copy)]
pub struct Struck {
    pub post: usize,
    pub velocity: Vec2,
    pub falls: bool,
    pub by_player: bool,
}

/// The fall.
#[derive(Clone, Copy, Debug)]
struct Tumble {
    at: Vec2,
    z: f32,
    velocity: Vec2,
    rise: f32,
    /// Where the top goes.
    towards: f32,
    tilt: f32,
    tilting: f32,
    turned: f32,
    turning: f32,
    /// Something is in the way of the top on all sides.
    leans: bool,
}

impl Tumble {
    fn new(post: &Post, velocity: Vec2, tilting: f32, aside: f32) -> Self {
        let towards = vector_direction(velocity) + aside;
        let velocity = velocity * THROW;
        Self {
            at: post.origin,
            z: 0.0,
            velocity,
            rise: if post.kind == Kind::Booth { velocity.length() / 2.0 } else { 0.0 },
            towards,
            tilt: 0.0,
            tilting,
            turned: post.direction,
            turning: post.kind.settle(post.direction, towards) * tilting / FLAT,
            leans: false,
        }
    }

    fn rotation(&self) -> Quat {
        let way = direction_vector(self.towards);
        // Up turns towards `way`.
        let axis = Vec3::Y.cross(Vec3::new(way.x, 0.0, way.y));
        Quat::from_axis_angle(axis.normalize_or(Vec3::X), self.tilt.to_radians())
            * Quat::from_rotation_y(self.turned.to_radians())
    }

    /// High enough that nothing of it is in the ground.
    fn place(&self, corners: &[Vec3]) -> Transform {
        let rotation = self.rotation();
        let lowest = corners.iter().map(|corner| (rotation * *corner).y).fold(0.0, f32::min);
        // Standing, it may be rooted in the pavement as it always was.
        let rooted = corners.iter().map(|corner| corner.y).fold(0.0, f32::min);
        let lift = (rooted - lowest).max(0.0);
        Transform::from_translation(gm_to_bevy([self.at.x, self.at.y, self.z + lift]))
            .with_rotation(rotation)
    }

    /// One step; false when it has come to rest. `blocked` tells whether there
    /// is something solid at a place and a height.
    fn step(&mut self, length: f32, blocked: impl Fn(Vec2, f32) -> bool) -> bool {
        let speed = self.velocity.length();
        self.velocity = self.velocity.normalize_or_zero() * (speed - FRICTION).max(0.0);
        self.z += self.rise;
        self.rise -= GRAVITY;
        if self.z <= 0.0 {
            (self.z, self.rise) = (0.0, 0.0);
        }
        let towards = |at: Vec2, towards: f32, tilt: f32, z: f32| {
            let way = direction_vector(towards);
            let (sin, cos) = tilt.to_radians().sin_cos();
            (0..=4).any(|part| {
                let along = length * part as f32 / 4.0;
                blocked(at + way * along * sin, z + along * cos)
            })
        };
        let way = self.towards;
        let collides = |at: Vec2, tilt: f32, z: f32| towards(at, way, tilt, z);
        // What it touches already does not hold it.
        let stuck = collides(self.at, self.tilt, self.z);
        let pieces = (self.velocity.length() / 4.0).ceil().max(1.0);
        for _ in 0..pieces as u32 {
            let next = self.at + self.velocity / pieces;
            if !stuck && collides(next, self.tilt, self.z) {
                self.velocity = Vec2::ZERO;
                break;
            }
            self.at = next;
        }
        if self.tilt < FLAT {
            let step = self.tilting.min(FLAT - self.tilt);
            self.leans = !stuck && collides(self.at, self.tilt + step, self.z);
            if !self.leans {
                self.tilt += step;
                self.turned += self.turning * step / self.tilting;
            } else if let Some(aside) = (1..=18)
                .flat_map(|turn| [turn as f32 * 10.0, turn as f32 * -10.0])
                .find(|aside| !towards(self.at, way + aside, FLAT, self.z))
            {
                // It slides along the wall until there is room for it.
                let aside = aside.clamp(-SLIDE, SLIDE);
                self.towards += aside;
                self.turned += aside;
                self.leans = false;
            }
        }
        let falling = self.tilt < FLAT && !self.leans;
        falling || self.velocity != Vec2::ZERO || self.z > 0.0 || self.rise > 0.0
    }
}

/// A pole or booth that can be seen.
#[derive(Component)]
pub(crate) struct Furniture {
    post: usize,
    corners: Vec<Vec3>,
    fall: Option<Tumble>,
    at_rest: bool,
}

pub fn setup_street(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    collision: Res<CollisionWorld>,
) {
    for (index, post) in collision.posts.iter().enumerate() {
        let Some((model, texture)) = post.kind.model() else { continue };
        let corners = cache.models.get(model).map_or(Vec::new(), |model| {
            model.verts.iter().map(|vertex| gm_to_bevy(*vertex) * SCALE).collect()
        });
        let start = upright(post);
        commands.spawn((
            Furniture { post: index, corners, fall: None, at_rest: true },
            Mesh3d(library.part(model, [SCALE; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(texture)),
            Stepped::new(start),
            start,
        ));
    }
}

/// Puts up the lamps of Torina City once that town is built.
pub fn add_lamps(
    commands: &mut Commands,
    library: &mut Library,
    collision: &mut CollisionWorld,
    lamps: &[(Lamp, Vec2, f32)],
) {
    for lamp in Lamp::ALL {
        let Some(drawing) = lamp.drawing() else {
            error!("cannot load the light pole {}", lamp.name());
            continue;
        };
        let corners: Vec<Vec3> = drawing.corners().collect();
        for (_, at, direction) in lamps.iter().filter(|other| other.0 == lamp) {
            let post = Post::new(Kind::Lamp(lamp), *at, *direction);
            let start = upright(&post);
            let item = Furniture {
                post: collision.posts.len(),
                corners: corners.clone(),
                fall: None,
                at_rest: true,
            };
            let pole = commands.spawn((item, Stepped::new(start), start)).id();
            drawing.spawn_under(commands, library, pole);
            collision.posts.push(post);
        }
    }
}

fn upright(post: &Post) -> Transform {
    Transform::from_translation(gm_to_bevy([post.origin.x, post.origin.y, 0.0]))
        .with_rotation(Quat::from_rotation_y(post.direction.to_radians()))
}

/// Lets fall what has been hit, and puts it up again when nobody is near.
pub fn tumble(
    audio: Res<GameAudio>,
    player: Res<PlayerState>,
    mut collision: ResMut<CollisionWorld>,
    mut struck: MessageReader<Struck>,
    mut furniture: Query<(&mut Furniture, &mut Stepped)>,
) {
    let mut rng = rand::thread_rng();
    let hits: Vec<Struck> = struck.read().copied().collect();
    for (mut item, mut stepped) in &mut furniture {
        let index = item.post;
        let post = &collision.posts[index];
        for hit in hits.iter().filter(|hit| hit.post == index) {
            audio.play_at(post.kind.sound(), post.at.distance(player.position()));
            if hit.falls && item.fall.is_none() {
                let tilting = rng.gen_range(SLOWEST_TILT..FASTEST_TILT);
                let aside = rng.gen_range(-25.0..25.0);
                item.fall = Some(Tumble::new(post, hit.velocity, tilting, aside));
                item.at_rest = false;
            }
        }
        let Some(mut fall) = item.fall else { continue };
        if !item.at_rest {
            let length = item.corners.iter().map(|corner| corner.y).fold(0.0, f32::max);
            let solid = |at: Vec2, z: f32| {
                collision.blocked(at.x, at.y) && collision.height_at(at) > z
            };
            item.at_rest = !fall.step(length, solid);
            stepped.set(fall.place(&item.corners));
            item.fall = Some(fall);
        }
        let here = player.position();
        let far = |at: Vec2| at.distance(here) > REPAIR_DISTANCE;
        if item.at_rest && far(fall.at) && far(post.at) {
            item.fall = None;
            stepped.jump(upright(post));
            let post = &mut collision.posts[index];
            (post.standing, post.strength) = (true, STRENGTH);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::blocked_at;
    use crate::world::town_collision;

    const ROOM: &str = include_str!("../assets/room399.tsv");

    const KINDS: [Kind; 5] = [
        Kind::Pole,
        Kind::Booth,
        Kind::Lamp(Lamp::Arm),
        Kind::Lamp(Lamp::Globe),
        Kind::Lamp(Lamp::Tall),
    ];

    fn corners(kind: Kind) -> Vec<Vec3> {
        if let Kind::Lamp(lamp) = kind {
            return lamp.drawing().expect("its file").corners().collect();
        }
        let cache = crate::modelfmt::load_model_cache();
        let model = &cache.models[kind.model().unwrap().0];
        model.verts.iter().map(|vertex| gm_to_bevy(*vertex) * SCALE).collect()
    }

    fn post(kind: Kind) -> Post {
        Post::new(kind, Vec2::new(5_000.0, 5_000.0), 90.0)
    }

    #[test]
    fn the_town_has_its_poles_and_booths() {
        let posts = posts(ROOM);
        assert_eq!(posts.iter().filter(|post| post.kind == Kind::Pole).count(), 12);
        assert_eq!(posts.iter().filter(|post| post.kind == Kind::Booth).count(), 5);
    }

    #[test]
    fn people_cannot_walk_through_what_stands() {
        let mut world = town_collision();
        for index in 0..world.posts.len() {
            let at = world.posts[index].at;
            assert!(!world.blocked(at.x, at.y), "{at} is inside of a wall");
            assert!(blocked_at(&world, at.x + 6.0, at.y, 5.0));
            world.posts[index].standing = false;
            assert!(!blocked_at(&world, at.x, at.y, 1.0));
        }
    }

    #[test]
    fn speed_decides_what_falls() {
        let mut slow = post(Kind::Pole);
        assert!((0..100).all(|_| !slow.strike(5.0)));
        // `strength -= speed` in every step.
        let steps = |speed: f32| {
            let mut post = post(Kind::Booth);
            (1..).find(|_| post.strike(speed)).unwrap()
        };
        assert_eq!((steps(6.0), steps(8.0), steps(15.0), steps(30.0)), (3, 2, 1, 1));
    }

    #[test]
    fn they_fall_the_way_they_are_hit_and_lie_on_the_ground() {
        for kind in KINDS {
            let (post, corners) = (post(kind), corners(kind));
            let length = corners.iter().map(|corner| corner.y).fold(0.0, f32::max);
            for heading in (0..360).step_by(15) {
                for speed in [5.1, 15.0, 32.0] {
                    let hit = direction_vector(heading as f32) * speed;
                    let mut fall = Tumble::new(&post, hit, 3.0, 10.0);
                    let start = fall.place(&corners);
                    assert!(start.translation.distance(upright(&post).translation) < 0.01);
                    assert!(start.rotation.angle_between(upright(&post).rotation) < 0.01);
                    let steps = (1..1_000).find(|_| !fall.step(length, |_, _| false)).unwrap();
                    assert!(steps < 200, "{steps}");
                    // `speed * 1.5` with a friction of 0.3.
                    let far = (fall.at - post.origin).dot(hit.normalize());
                    let expected = (speed * THROW).powi(2) / (2.0 * FRICTION);
                    assert!((far - expected).abs() < speed * THROW, "{far} {expected}");
                    let end = fall.place(&corners);
                    let seen: Vec<_> =
                        corners.iter().map(|corner| end.transform_point(*corner)).collect();
                    let low = seen.iter().map(|at| at.y).fold(f32::MAX, f32::min);
                    let high = seen.iter().map(|at| at.y).fold(f32::MIN, f32::max);
                    assert!((-0.6..0.01).contains(&low), "{kind:?} {heading}: {low}");
                    let thick = match kind {
                        Kind::Pole | Kind::Lamp(Lamp::Arm) => 8.0,
                        Kind::Lamp(Lamp::Tall) => 14.0,
                        _ => 18.0,
                    };
                    assert!(high < thick, "{kind:?} {heading}: {high}");
                    let top = end.transform_point(Vec3::Y * length);
                    let way = Vec2::new(top.x, top.z) - fall.at;
                    assert!(way.dot(hit.normalize()) > length * 0.9);
                }
            }
        }
    }

    #[test]
    fn walls_hold_them() {
        let post = post(Kind::Pole);
        // A high wall 200 pixels to the east.
        let wall = |at: Vec2, _: f32| at.x > 5_200.0;
        let mut fall = Tumble::new(&post, Vec2::new(30.0, 0.0), 3.0, 0.0);
        while fall.step(90.0, wall) {
            assert!(fall.at.x <= 5_200.0);
        }
        // And one right behind it: it slides down there.
        let wall = |at: Vec2, _: f32| at.x > 5_040.0;
        for aside in [-20.0, 0.0, 20.0] {
            let mut fall = Tumble::new(&post, Vec2::new(12.0, 0.0), 3.0, aside);
            let steps = (0..500).take_while(|_| fall.step(90.0, wall)).count();
            assert!(steps < 100 && !fall.leans && fall.tilt == FLAT, "{fall:?}");
            let top = fall.at.x + 90.0 * direction_vector(fall.towards).x;
            assert!(top <= 5_040.0, "{top}");
        }
        // Between walls it can only lean.
        let well = |at: Vec2, _: f32| at.distance(Vec2::splat(5_000.0)) > 40.0;
        let mut fall = Tumble::new(&post, Vec2::new(6.0, 0.0), 3.0, 0.0);
        let steps = (0..500).take_while(|_| fall.step(90.0, well)).count();
        assert!(steps < 100 && fall.leans && fall.tilt < 60.0);
    }
}
