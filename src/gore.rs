//! What weapons do to a body: blood and bruises painted on the skin where it
//! was hit, and limbs that come off. Not in the original.
//!
//! Every figure is made of `Flesh`, one mesh for each limb in each of its
//! poses. All poses share one layout of the skin, so that what is painted on it
//! stays where it is when somebody aims, flies through the air or lies dead.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::image::Image;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::actors::Actor;
use crate::audio::{GameAudio, Wet};
use crate::effects::{Effect, Stain};
use crate::modelfmt::{build_mesh, gm_to_bevy, ModelData};
use crate::npcs::{Cause, Harm, Ped};
use crate::paint::Paint;
use crate::player::PlayerState;
use crate::settings::{Gore, Settings};
use crate::steps::Stepped;
use crate::textures::build_mipmaps;
use crate::world::CollisionWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limb {
    Trunk,
    Head,
    RightArm,
    LeftArm,
    Hips,
    RightLeg,
    LeftLeg,
}

/// What a body can lose.
const SEVERABLE: [Limb; 5] =
    [Limb::Head, Limb::RightArm, Limb::LeftArm, Limb::RightLeg, Limb::LeftLeg];

impl Limb {
    /// The limbs in models of a whole upper body, and of both legs.
    pub const UPPER: [Self; 4] = [Self::Trunk, Self::Head, Self::RightArm, Self::LeftArm];
    pub const LOWER: [Self; 3] = [Self::Hips, Self::RightLeg, Self::LeftLeg];

    /// What it hangs from.
    fn root(self) -> Self {
        match self {
            Self::RightLeg | Self::LeftLeg | Self::Hips => Self::Hips,
            _ => Self::Trunk,
        }
    }

    /// Limbs with the same number share a picture of their skin. The two arms
    /// lie on the same place of the original's, so each needs its own.
    fn region(self) -> Self {
        if self == Self::Head { Self::Trunk } else { self }
    }

    /// To which limb a triangle of a model belongs.
    fn of(model: &str, triangle: usize, uv: Vec2) -> Self {
        let within = |ranges: &[std::ops::Range<usize>]| {
            ranges.iter().any(|range| range.contains(&triangle))
        };
        let legs = |hips: std::ops::Range<usize>, right: &[std::ops::Range<usize>]| {
            if hips.contains(&triangle) {
                Self::Hips
            } else if within(right) {
                Self::RightLeg
            } else {
                Self::LeftLeg
            }
        };
        match model {
            "hittedped1legs" => return legs(20..72, &[0..20, 144..194]),
            "deadped1legs" => return legs(0..52, &[52..72, 134..175]),
            // Franky's picture has the head to the left of the jacket, and the
            // black below it in the corner.
            #[cfg(feature = "vr")]
            "fk_body" => return if uv.x > 0.28 || uv.y < 0.035 { Self::Trunk } else { Self::Head },
            _ => {}
        }
        // The skin of a head is the left half of the picture, and that of the
        // arms is in the lower right.
        if uv.x < 0.5 {
            return Self::Head;
        }
        if uv.y < 0.705 {
            return Self::Trunk;
        }
        let right = match model {
            "pedbodytarg" => 0..42,
            "policebodytarg" => 143..185,
            "polcbodytarshotgun" => 101..143,
            _ => 145..187,
        };
        if right.contains(&triangle) { Self::RightArm } else { Self::LeftArm }
    }

    /// Only the triangles of a model that belong to it.
    pub fn cut_from(self, name: &str, model: &ModelData) -> ModelData {
        let mut own = ModelData { verts: Vec::new(), uvs: Vec::new(), normals: Vec::new() };
        for triangle in 0..model.verts.len() / 3 {
            let corners = triangle * 3..triangle * 3 + 3;
            let middle: Vec2 = model.uvs[corners.clone()].iter().map(|uv| Vec2::from(*uv)).sum();
            if Self::of(name, triangle, middle / 3.0) == self {
                own.verts.extend_from_slice(&model.verts[corners.clone()]);
                own.uvs.extend_from_slice(&model.uvs[corners.clone()]);
                own.normals.extend_from_slice(&model.normals[corners]);
            }
        }
        own
    }
}

/// A mesh of somebody's body.
#[derive(Component, Clone, Copy)]
pub struct Flesh {
    /// The entity below which the whole figure hangs.
    pub owner: Entity,
    pub limb: Limb,
    /// Shows the skin; a hat does not, but goes with the head.
    pub skin: bool,
    /// Belongs to the pose of somebody who aims or flinches.
    pub spare: bool,
}

impl Flesh {
    pub fn new(owner: Entity, limb: Limb) -> Self {
        Self { owner, limb, skin: true, spare: false }
    }
}

/// Where a bullet or a fist hits, in room coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub at: Vec3,
    pub way: Vec3,
    /// From a gun that tears off limbs.
    pub tears: bool,
}

/// Somebody was killed.
#[derive(Message, Clone, Copy)]
pub struct Slain {
    pub figure: Entity,
    pub cause: Cause,
    pub tears: bool,
    /// Where they were thrown, pixels per step.
    pub push: Vec2,
    pub woman: bool,
    /// Drawn as the original's limp body, which turns about its middle.
    pub flies: bool,
}

/// What was done to a figure. Survives when the figure changes its pose.
#[derive(Component, Default)]
pub struct Body {
    skins: HashMap<Limb, Skin>,
    lost: Vec<Limb>,
    /// Black all over: nothing painted on the skin can be seen any more.
    burnt: bool,
    /// Where the last bullet went in.
    hit: Option<Limb>,
}

/// Somebody's own copy of the picture of their skin.
struct Skin {
    size: UVec2,
    pixels: Vec<u8>,
    material: Handle<Paint>,
    /// What everybody with this skin shows.
    plain: Handle<Paint>,
    fresh: bool,
}

/// A triangle of a figure as it stands in the world.
struct Triangle {
    limb: Limb,
    corners: [Vec3; 3],
    uvs: [Vec2; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// Of a bullet, with blood around it.
    Hole,
    Blood,
    Bruise,
}

#[derive(Clone, Copy)]
struct Splat {
    mark: Mark,
    at: Vec3,
    reach: f32,
}

const BLOOD: Vec3 = Vec3::new(118.0, 4.0, 6.0);
const DARK_BLOOD: Vec3 = Vec3::new(66.0, 0.0, 4.0);
const HOLE: Vec3 = Vec3::new(18.0, 0.0, 2.0);
const BRUISE: Vec3 = Vec3::new(72.0, 26.0, 104.0);
const BRUISE_EDGE: Vec3 = Vec3::new(126.0, 48.0, 96.0);

/// A number from 0 to 1 that changes smoothly from place to place.
fn noise(at: Vec3) -> f32 {
    let cell = at.floor();
    let part = at - cell;
    let part = part * part * (3.0 - 2.0 * part);
    // This is asked thousands of times for each wound, so it mixes whole numbers.
    let [x, y, z] = [cell.x as i32 as u32, cell.y as i32 as u32, cell.z as i32 as u32];
    let corner = |right: u32, up: u32, on: u32| {
        let mut value = x.wrapping_add(right).wrapping_mul(0x8da6_b343)
            ^ y.wrapping_add(up).wrapping_mul(0xd816_3841)
            ^ z.wrapping_add(on).wrapping_mul(0xcb1a_b31f);
        value = (value ^ (value >> 15)).wrapping_mul(0x2c1b_3c6d);
        value = (value ^ (value >> 12)).wrapping_mul(0x297a_2d39);
        (value >> 8) as f32 / (1 << 24) as f32
    };
    let along = |up, on| corner(0, up, on).lerp(corner(1, up, on), part.x);
    let across = |on| along(0, on).lerp(along(1, on), part.y);
    across(0).lerp(across(1), part.z)
}

impl Splat {
    /// Whether it can reach a triangle at all.
    fn near(&self, triangle: &Triangle) -> bool {
        let [a, b, c] = triangle.corners;
        let (low, high) = (a.min(b).min(c), a.max(b).max(c));
        // A little more for the pixels around its edges. Drops fly a bit
        // farther than the blood, and it runs down.
        let far = Vec3::splat(self.reach * 1.5 + 0.4);
        let down = Vec3::new(far.x, self.reach * 2.8 + 0.4, far.z);
        low.cmple(self.at + far).all() && high.cmpge(self.at - down).all()
    }

    /// Its colour at a place of the body, and how much it covers there.
    fn colour(&self, place: Vec3) -> Option<(Vec3, f32)> {
        let mut away = place - self.at;
        if self.mark == Mark::Bruise {
            let far = away.length() / self.reach;
            return (far < 1.0).then(|| {
                let cover = 0.9 * (1.0 - far * far) * (0.65 + 0.35 * noise(place * 0.9));
                (BRUISE.lerp(BRUISE_EDGE, far), cover)
            });
        }
        if self.mark == Mark::Hole && away.length() < 0.55 {
            return Some((HOLE, 1.0));
        }
        // Blood runs down.
        if away.y < 0.0 {
            away.y *= 0.55;
        }
        let far = away.length() / self.reach;
        if far >= 1.5 {
            return None;
        }
        // The edge is somewhere from 0.45 to 1, and only matters close to it.
        let edge = match far {
            0.28..1.0 => 0.45 + 0.55 * noise(place * 1.1),
            _ => 0.45,
        };
        if far < edge {
            let cover = ((edge - far) * 6.0).min(1.0) * 0.93;
            return Some((DARK_BLOOD.lerp(BLOOD, noise(place * 0.7 + 9.0)), cover));
        }
        (noise(place * 2.3 + 40.0) > 0.80).then_some((BLOOD, 0.85))
    }
}

impl Skin {
    /// Paint on every pixel that shows a place of the body within reach.
    fn paint(&mut self, triangle: &Triangle, splat: &Splat) {
        let size = self.size.as_vec2();
        let [a, b, c] = triangle.uvs.map(|uv| uv * size);
        let double = (b - a).perp_dot(c - a);
        if double.abs() < 1e-4 {
            return;
        }
        // One pixel more on every side, or seams would stay clean.
        let from = (a.min(b).min(c) - 1.0).floor().max(Vec2::ZERO).as_uvec2();
        let to = (a.max(b).max(c) + 1.0).ceil().min(size).max(Vec2::ZERO).as_uvec2();
        // How far outside each edge a pixel may be, as a share of the triangle.
        let slack = [(b, c), (c, a), (a, b)]
            .map(|(one, other)| -0.8 * one.distance(other).max(1e-4) / double.abs());
        // The shares of two corners grow evenly from pixel to pixel.
        let share = |one: Vec2, other: Vec2| {
            let edge = other - one;
            let start = (one - from.as_vec2() - 0.5).perp_dot(other - from.as_vec2() - 0.5) / double;
            (start, -edge.y / double, edge.x / double)
        };
        let ((first, right_a, down_a), (second, right_b, down_b)) = (share(b, c), share(c, a));
        let [corner_a, corner_b, corner_c] = triangle.corners;
        // Whole stretches of a large triangle are out of reach.
        let step = (corner_a - corner_c) * right_a + (corner_b - corner_c) * right_b;
        let (step, reach) = (step.length().max(1e-4), splat.reach * 2.8);
        for y in from.y..to.y {
            let down = (y - from.y) as f32;
            let mut next = from.x;
            while next < to.x {
                let x = next;
                next += 1;
                let right = (x - from.x) as f32;
                let share_a = first + right_a * right + down_a * down;
                let share_b = second + right_b * right + down_b * down;
                let share_c = 1.0 - share_a - share_b;
                if share_a < slack[0] || share_b < slack[1] || share_c < slack[2] {
                    continue;
                }
                let place = corner_a * share_a + corner_b * share_b + corner_c * share_c;
                let gap = place.distance(splat.at) - reach;
                if gap > 0.0 {
                    next += (gap / step) as u32;
                    continue;
                }
                let Some((colour, cover)) = splat.colour(place) else { continue };
                let start = ((y * self.size.x + x) * 4) as usize;
                let cover = cover.clamp(0.0, 1.0);
                for (pixel, value) in self.pixels[start..start + 3].iter_mut().zip(colour.to_array()) {
                    *pixel = (*pixel as f32).lerp(value, cover) as u8;
                }
                self.fresh = true;
            }
        }
    }
}

/// Everything about the figures as they stand there now.
#[derive(SystemParam)]
pub struct Anatomy<'w, 's> {
    flesh: Query<
        'w,
        's,
        (
            Entity,
            &'static Flesh,
            &'static Mesh3d,
            &'static MeshMaterial3d<Paint>,
            &'static Visibility,
        ),
    >,
    places: Query<
        'w,
        's,
        (&'static Transform, Option<&'static Stepped>, Option<&'static ChildOf>),
        Without<Piece>,
    >,
    meshes: Res<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<Paint>>,
    images: ResMut<'w, Assets<Image>>,
}

impl Anatomy<'_, '_> {
    /// Where something is after this step.
    fn place(&self, entity: Entity) -> Transform {
        let mut place = Transform::IDENTITY;
        let mut next = Some(entity);
        while let Some((at, stepped, parent)) = next.and_then(|entity| self.places.get(entity).ok()) {
            place = *stepped.map_or(at, Stepped::target) * place;
            next = parent.map(ChildOf::parent);
        }
        place
    }

    /// The skin of a figure in one of its poses: the one it is seen in, or its
    /// own without a gun.
    fn triangles(&self, figure: Entity, seen: bool) -> Vec<Triangle> {
        let mut all = Vec::new();
        for (entity, flesh, mesh, _, visibility) in &self.flesh {
            let shown = if seen { *visibility != Visibility::Hidden } else { !flesh.spare };
            if flesh.owner != figure || !flesh.skin || !shown {
                continue;
            }
            let Some(mesh) = self.meshes.get(&mesh.0) else { continue };
            let (
                Some(VertexAttributeValues::Float32x3(corners)),
                Some(VertexAttributeValues::Float32x2(uvs)),
                Some(order),
            ) = (
                mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                mesh.attribute(Mesh::ATTRIBUTE_UV_0),
                mesh.indices(),
            )
            else {
                continue;
            };
            let place = self.place(entity);
            let order: Vec<usize> = order.iter().collect();
            all.extend(order.chunks_exact(3).map(|corner| Triangle {
                limb: flesh.limb,
                corners: [0, 1, 2].map(|n| place.transform_point(corners[corner[n]].into())),
                uvs: [0, 1, 2].map(|n| uvs[corner[n]].into()),
            }));
        }
        all
    }

    /// A copy of the skin of a limb, to be painted on.
    fn copy_skin(&mut self, figure: Entity, limb: Limb) -> Option<Skin> {
        let (.., worn, _) = self.flesh.iter().find(|(_, flesh, ..)| {
            flesh.owner == figure && flesh.skin && flesh.limb.region() == limb.region()
        })?;
        let plain = worn.0.clone();
        let mut material = self.materials.get(&plain)?.clone();
        let image = self.images.get(material.base_color_texture.as_ref()?)?;
        let size = image.size();
        let bytes = (size.x * size.y * 4) as usize;
        if image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
            return None;
        }
        // Smaller copies for the distance follow after the picture itself.
        let pixels = image.data.as_ref()?.get(..bytes)?.to_vec();
        material.base_color_texture = None;
        let material = self.materials.add(material);
        Some(Skin { size, pixels, material, plain, fresh: false })
    }

    fn paint(&mut self, figure: Entity, body: &mut Body, triangles: &[Triangle], splats: &[Splat]) {
        if body.burnt {
            return;
        }
        for triangle in triangles {
            let region = triangle.limb.region();
            for splat in splats.iter().filter(|splat| splat.near(triangle)) {
                if !body.skins.contains_key(&region) {
                    let Some(skin) = self.copy_skin(figure, region) else { break };
                    body.skins.insert(region, skin);
                }
                if let Some(skin) = body.skins.get_mut(&region) {
                    skin.paint(triangle, splat);
                }
            }
        }
        // Limbs that nothing has reached keep the skin they share. Whatever else
        // was painted is seen after `show`.
        body.skins.retain(|_, skin| {
            let painted = self
                .materials
                .get(&skin.material)
                .is_some_and(|material| material.base_color_texture.is_some());
            skin.fresh || painted
        });
    }

    /// Hands what was painted to the graphics card, once for all the wounds of
    /// a step: this takes longer than the painting.
    fn show(&mut self, body: &mut Body) {
        for skin in body.skins.values_mut() {
            if !std::mem::take(&mut skin.fresh) {
                continue;
            }
            let mut image = Image::new(
                Extent3d { width: skin.size.x, height: skin.size.y, depth_or_array_layers: 1 },
                TextureDimension::D2,
                skin.pixels.clone(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            build_mipmaps(&mut image);
            let image = self.images.add(image);
            if let Some(mut material) = self.materials.get_mut(&skin.material) {
                material.base_color_texture = Some(image);
            }
        }
    }
}

/// Where a line enters a body, and where it leaves it. One that goes past hits
/// what is next to it.
fn strike(triangles: &[Triangle], from: Vec3, way: Vec3) -> Option<[(Vec3, Limb); 2]> {
    let crossing = |triangle: &Triangle| {
        let [a, b, c] = triangle.corners;
        let across = (b - a).cross(c - a);
        let slope = across.dot(way);
        if slope.abs() < 1e-6 {
            return None;
        }
        let along = (a - from).dot(across) / slope;
        let point = from + way * along;
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(one, other)| (*other - *one).cross(point - *one).dot(across) >= 0.0);
        (along >= 0.0 && inside).then_some((along, point, triangle.limb))
    };
    let crossings: Vec<_> = triangles.iter().filter_map(crossing).collect();
    let first = crossings.iter().min_by(|one, other| one.0.total_cmp(&other.0));
    let last = crossings.iter().max_by(|one, other| one.0.total_cmp(&other.0));
    if let (Some(first), Some(last)) = (first, last) {
        return Some([(first.1, first.2), (last.1, last.2)]);
    }
    triangles
        .iter()
        .flat_map(|triangle| triangle.corners.map(|corner| (corner, triangle.limb)))
        .min_by(|one, other| {
            let past = |point: Vec3| (point - from).reject_from_normalized(way).length();
            past(one.0).total_cmp(&past(other.0))
        })
        .map(|nearest| [nearest; 2])
}

/// What a hit leaves on a body that stands at `root`.
fn splats(
    cause: Cause,
    hit: Option<Hit>,
    triangles: &[Triangle],
    root: &Transform,
    rng: &mut impl Rng,
) -> (Vec<Splat>, Option<Limb>) {
    let mut marks = Vec::new();
    let mut struck = None;
    let mut mark = |mark, at, reach| marks.push(Splat { mark, at, reach });
    let shake = |rng: &mut dyn rand::RngCore, most: f32| {
        Vec3::new(rng.gen_range(-most..most), rng.gen_range(-most..most), rng.gen_range(-most..most))
    };
    match (cause, hit) {
        (Cause::Bullet | Cause::Shotgun, Some(hit)) => {
            let way = gm_to_bevy(hit.way.to_array()).normalize_or(Vec3::X);
            let from = gm_to_bevy(hit.at.to_array()) - way * 40.0;
            if let Some([(entry, limb), (exit, _)]) = strike(triangles, from, way) {
                struck = Some(limb);
                let shell = cause == Cause::Shotgun;
                // A head is small, and its face should still be there.
                let size = if limb == Limb::Head { 0.55 } else { 1.0 };
                mark(Mark::Hole, entry, size * if shell { 4.0 } else { 2.4 });
                mark(Mark::Blood, exit, size * if shell { 5.0 } else { 3.0 });
                for _ in 0..if shell { 6 } else { 0 } {
                    mark(Mark::Hole, entry + shake(rng, 3.0), 1.6 * size);
                }
            }
        }
        (Cause::Blow { .. }, Some(hit)) => {
            // Whoever is hit turns around to see who did it.
            let way = root.rotation * Vec3::NEG_X;
            let aside = way.cross(Vec3::Y) * rng.gen_range(-1.6..1.6);
            let height = Vec3::Y * rng.gen_range(-1.5..1.0);
            let at = root.translation + Vec3::Y * hit.at.z + aside + height;
            if let Some([(spot, limb), _]) = strike(triangles, at - way * 40.0, way) {
                struck = Some(limb);
                mark(Mark::Bruise, spot, rng.gen_range(1.0..1.6));
                // From the nose, the lips or a cut.
                mark(Mark::Blood, spot + shake(rng, 0.8), rng.gen_range(0.6..1.1));
            }
        }
        (Cause::Car, _) => {
            for _ in 0..5 {
                if let Some(triangle) = triangles.choose(rng) {
                    mark(Mark::Blood, triangle.corners[0], rng.gen_range(1.5..3.5));
                }
            }
        }
        _ => {}
    }
    (marks, struck)
}

/// The bodies that are worked on in a step.
#[derive(Default)]
struct Table(HashMap<Entity, Body>);

impl Table {
    fn body(&mut self, figure: Entity, bodies: &mut Query<&mut Body>) -> &mut Body {
        self.0.entry(figure).or_insert_with(|| {
            bodies.get_mut(figure).map(|mut body| std::mem::take(&mut *body)).unwrap_or_default()
        })
    }

    fn give_back(self, commands: &mut Commands) {
        for (figure, body) in self.0 {
            commands.entity(figure).try_insert(body);
        }
    }
}

/// Paints every wound where it is. Runs before people fall over.
#[allow(clippy::too_many_arguments)]
pub fn wound(
    mut commands: Commands,
    mut harm: MessageReader<Harm>,
    mut slain: MessageWriter<Slain>,
    mut anatomy: Anatomy,
    (audio, settings): (Res<GameAudio>, Res<Settings>),
    player: Res<PlayerState>,
    peds: Query<&Ped>,
    actors: Query<&Actor>,
    mut bodies: Query<&mut Body>,
) {
    if settings.gore() != Gore::Full {
        harm.clear();
        return;
    }
    let mut rng = rand::thread_rng();
    let mut table = Table::default();
    for harm in harm.read() {
        let (figure, position) = match (peds.get(harm.target), actors.get(harm.target)) {
            (Ok(ped), _) if ped.can_be_hit() => (ped.figure(), ped.position),
            (_, Ok(actor)) => (harm.target, actor.position),
            _ => continue,
        };
        let distance = position.distance(player.position());
        match harm.cause {
            Cause::Bullet => audio.wet(Wet::Squish, distance),
            Cause::Car => audio.wet(Wet::Crack, distance),
            _ => {}
        }
        let body = table.body(figure, &mut bodies);
        let triangles = anatomy.triangles(figure, true);
        let root = anatomy.place(figure);
        let (splats, struck) = splats(harm.cause, harm.hit, &triangles, &root, &mut rng);
        body.hit = struck.or(body.hit);
        anatomy.paint(figure, body, &triangles, &splats);
        // Those with a part to play go down with the first bullet.
        if actors.contains(harm.target) && !matches!(harm.cause, Cause::Blow { .. }) {
            let tears = harm.hit.is_some_and(|hit| hit.tears);
            let flies = matches!(harm.cause, Cause::Blast | Cause::Shotgun);
            slain.write(Slain { figure, cause: harm.cause, tears, push: harm.push, woman: true, flies });
        }
    }
    table.give_back(&mut commands);
}

/// Which limbs come off: the one that was hit, or one next to it.
fn torn(
    cause: Cause,
    tears: bool,
    hit: Option<Limb>,
    left: &HashSet<Limb>,
    rng: &mut impl Rng,
) -> Vec<Limb> {
    let most = match cause {
        Cause::Blast => rng.gen_range(1..=3),
        Cause::Shotgun if tears => rng.gen_range(1..=2),
        Cause::Bullet if tears => 1,
        _ => return Vec::new(),
    };
    let mut all: Vec<Limb> = SEVERABLE.into_iter().filter(|limb| left.contains(limb)).collect();
    all.shuffle(rng);
    if let Some(hit) = hit.filter(|_| cause != Cause::Blast) {
        all.sort_by_key(|limb| match () {
            _ if *limb == hit => 0,
            _ if limb.root() == hit.root() => 1,
            _ => 2,
        });
    }
    all.truncate(most);
    all
}

/// The cut end of a limb: where it is, and which way the limb goes from there.
fn cut(limb: Limb, triangles: &[Triangle]) -> Option<(Vec3, Vec3)> {
    let corners = |limb: Limb| -> Vec<Vec3> {
        triangles.iter().filter(|one| one.limb == limb).flat_map(|one| one.corners).collect()
    };
    let middle = |all: &[Vec3]| all.iter().sum::<Vec3>() / all.len().max(1) as f32;
    let (mut own, root) = (corners(limb), corners(limb.root()));
    if own.is_empty() || root.is_empty() {
        return None;
    }
    let (whole, body) = (middle(&own), middle(&root));
    own.sort_by(|one, other| one.distance(body).total_cmp(&other.distance(body)));
    own.truncate(own.len().div_ceil(6));
    let end = middle(&own);
    Some((end, (whole - end).normalize_or(Vec3::Y)))
}

/// How wide the stump of a limb is.
fn width(limb: Limb) -> f32 {
    match limb {
        Limb::Head => 1.75,
        Limb::RightArm | Limb::LeftArm => 1.45,
        _ => 1.8,
    }
}

/// The flesh that is seen where a limb was.
#[derive(Resource)]
pub struct Meat {
    mesh: Handle<Mesh>,
    material: Handle<Paint>,
}

pub fn setup_gore(mut commands: Commands, mut library: crate::library::Library) {
    // A shallow dome around its picture.
    const EDGES: u32 = 14;
    let mut corners = vec![[0.0, 0.45, 0.0]];
    let mut uvs = vec![[0.5, 0.5]];
    let mut order = Vec::new();
    for (ring, (far, height)) in [(0.62, 0.36), (1.0, 0.0), (0.8, -0.5)].into_iter().enumerate() {
        for edge in 0..EDGES {
            let (sin, cos) = (edge as f32 * std::f32::consts::TAU / EDGES as f32).sin_cos();
            let out = [0.32, 0.47, 0.49][ring];
            corners.push([far * cos, height, far * sin]);
            uvs.push([0.5 + out * cos, 0.5 + out * sin]);
            let next = (edge + 1) % EDGES;
            let first = 1 + ring as u32 * EDGES;
            if ring == 0 {
                order.extend([0, first + next, first + edge]);
            } else {
                let inner = first - EDGES;
                order.extend([inner + edge, inner + next, first + edge]);
                order.extend([inner + next, first + next, first + edge]);
            }
        }
    }
    let mesh = library.meshes.add(build_mesh(corners, uvs, order));
    let material = library.solid("gore_meat");
    commands.insert_resource(Meat { mesh, material });
}

impl Meat {
    /// On the cut end at `at`, facing `way`.
    fn spawn(&self, commands: &mut Commands, parent: Entity, at: Vec3, way: Vec3, width: f32, spurts: u32) {
        let place = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)))
            .with_scale(Vec3::splat(width));
        commands.spawn((
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            place,
            Stump { spurts },
            ChildOf(parent),
        ));
    }
}

/// Blood spurts from it for so many steps.
#[derive(Component)]
pub(crate) struct Stump {
    spurts: u32,
}

/// A limb that has come off.
#[derive(Component)]
pub struct Piece {
    /// Of Bevy's axes, pixels per step.
    velocity: Vec3,
    axis: Vec3,
    turn: f32,
    /// How it comes to rest, and how high its middle is then.
    rest: Quat,
    low: f32,
    steps: u32,
    /// In flames for so many steps.
    burns: u32,
    landed: bool,
}

const MOST_PIECES: usize = 40;
const PIECE_STEPS: u32 = 1800;
const SPURTS: u32 = 75;
/// A body that is thrown turns about its middle, which is this high.
const MIDDLE: f32 = 12.0;

/// Limbs come off those who were killed so. Runs after they have changed into
/// the body that flies off or falls.
#[allow(clippy::too_many_arguments)]
pub fn dismember(
    mut commands: Commands,
    mut slain: MessageReader<Slain>,
    mut anatomy: Anatomy,
    mut effects: MessageWriter<Effect>,
    mut pieces: Local<VecDeque<Entity>>,
    meat: Res<Meat>,
    (audio, settings): (Res<GameAudio>, Res<Settings>),
    player: Res<PlayerState>,
    mut bodies: Query<&mut Body>,
) {
    if settings.gore() != Gore::Full {
        slain.clear();
        return;
    }
    let mut rng = rand::thread_rng();
    let mut table = Table::default();
    for slain in slain.read() {
        let root = anatomy.place(slain.figure).translation;
        let here = Vec2::new(root.x, root.z);
        let distance = here.distance(player.position());
        let body = table.body(slain.figure, &mut bodies);
        let blast = slain.cause == Cause::Blast;
        if blast || slain.cause == Cause::Fire {
            body.burnt = true;
            body.skins.clear();
        }
        let triangles = anatomy.triangles(slain.figure, false);
        let mut left: HashSet<Limb> = triangles.iter().map(|one| one.limb).collect();
        left.retain(|limb| !body.lost.contains(limb));
        let lost = torn(slain.cause, slain.tears, body.hit, &left, &mut rng);
        if lost.is_empty() {
            match slain.cause {
                Cause::Blow { .. } => audio.wet(Wet::Crack, distance),
                Cause::Bullet if !slain.woman && rng.gen_bool(0.45) => audio.wet(Wet::Choke, distance),
                _ => {}
            }
            continue;
        }
        audio.wet(Wet::Burst, distance);
        if !blast {
            audio.wet(Wet::Crack, distance);
        }
        let lift = Vec3::Y * if slain.flies { MIDDLE } else { 0.0 };
        let ends: Vec<_> = lost.iter().map(|limb| cut(*limb, &triangles)).collect();
        let around: Vec<Splat> = ends
            .iter()
            .zip(&lost)
            .filter_map(|(end, limb)| {
                let reach = if *limb == Limb::Head { 2.2 } else { 4.2 };
                end.map(|(at, _)| Splat { mark: Mark::Blood, at, reach })
            })
            .collect();
        anatomy.paint(slain.figure, body, &triangles, &around);
        for (number, (limb, end)) in lost.into_iter().zip(ends).enumerate() {
            body.lost.push(limb);
            let Some((end, way)) = end else { continue };
            let spot = end + lift;
            let at = Vec2::new(spot.x, spot.z);
            effects.write(Effect::Blood { at, z: spot.y, drops: 16 });
            // What the blast itself hit is gone.
            if blast && number == 0 {
                continue;
            }
            let own = |triangle: &&Triangle| triangle.limb == limb;
            let corners = || triangles.iter().filter(own).flat_map(|triangle| triangle.corners);
            let low = corners().fold(Vec3::MAX, Vec3::min);
            let high = corners().fold(Vec3::MIN, Vec3::max);
            let (middle, size) = ((low + high) / 2.0, high - low);
            // The longest side of it lies on the ground.
            let upright = size.y > size.x.max(size.z);
            let turned = Quat::from_rotation_y(rng.gen_range(0.0..std::f32::consts::TAU));
            let rest = if upright { turned * Quat::from_rotation_z(90f32.to_radians()) } else { turned };
            let thick = if upright { size.x } else { size.y };
            let away = Vec3::new(way.x, 0.0, way.z) * rng.gen_range(0.5..2.0);
            let pushed = Vec3::new(slain.push.x, 0.0, slain.push.y) * rng.gen_range(0.3..0.8);
            let aside = Vec3::new(rng.gen_range(-1.2..1.2), rng.gen_range(3.0..6.5), rng.gen_range(-1.2..1.2));
            let start = Transform::from_translation(middle + lift);
            let piece = commands
                .spawn((
                    Piece {
                        velocity: away + pushed + aside,
                        axis: Vec3::new(rng.gen_range(-1.0..1.0), 0.3, rng.gen_range(-1.0..1.0)).normalize(),
                        turn: rng.gen_range(12f32..28.0).to_radians(),
                        rest,
                        low: (thick / 2.0).clamp(0.6, 3.0),
                        steps: 0,
                        burns: if blast { 260 } else { 0 },
                        landed: false,
                    },
                    Stepped::new(start),
                    start,
                ))
                .id();
            pieces.push_back(piece);
            for (entity, flesh, mesh, material, _) in &anatomy.flesh {
                if flesh.owner != slain.figure || flesh.limb != limb || flesh.spare {
                    continue;
                }
                let painted = body.skins.get(&limb.region()).filter(|_| flesh.skin);
                let mut place = anatomy.place(entity);
                place.translation -= middle;
                commands.spawn((
                    mesh.clone(),
                    painted.map_or(material.clone(), |skin| MeshMaterial3d(skin.material.clone())),
                    place,
                    ChildOf(piece),
                ));
            }
            meat.spawn(&mut commands, piece, end - middle, -way, width(limb), 0);
        }
        while pieces.len() > MOST_PIECES {
            pieces.pop_front().map(|oldest| commands.entity(oldest).try_despawn());
        }
    }
    table.give_back(&mut commands);
}

/// Whatever pose somebody takes, they keep their wounds, and what they have
/// lost is not there.
pub fn keep_wounds(
    mut commands: Commands,
    mut anatomy: Anatomy,
    meat: Res<Meat>,
    fresh: Query<&Flesh, Added<Flesh>>,
    mut bodies: Query<(Entity, &mut Body)>,
) {
    let changed: Vec<Entity> =
        bodies.iter_mut().filter(|(_, body)| body.is_changed()).map(|(figure, _)| figure).collect();
    let figures: HashSet<Entity> =
        fresh.iter().map(|flesh| flesh.owner).filter(|owner| bodies.contains(*owner)).chain(changed).collect();
    for figure in figures {
        let Ok((_, mut body)) = bodies.get_mut(figure) else { continue };
        let body = body.bypass_change_detection();
        anatomy.show(body);
        let triangles = if body.lost.is_empty() { Vec::new() } else { anatomy.triangles(figure, false) };
        for limb in &body.lost {
            let root = anatomy.flesh.iter().find(|(_, flesh, ..)| {
                flesh.owner == figure && !flesh.spare && flesh.limb == limb.root()
            });
            let parent = root.and_then(|(entity, ..)| anatomy.places.get(entity).ok()?.2);
            if let (Some((at, way)), Some(parent)) = (cut(*limb, &triangles), parent) {
                let back = anatomy.place(parent.parent()).compute_affine().inverse();
                let (at, way) = (back.transform_point3(at), back.transform_vector3(way));
                meat.spawn(&mut commands, parent.parent(), at, way, width(*limb), SPURTS);
            }
        }
        for (entity, flesh, ..) in anatomy.flesh.iter().filter(|(_, flesh, ..)| flesh.owner == figure) {
            if body.lost.contains(&flesh.limb) {
                commands.entity(entity).try_despawn();
            } else if let Some(skin) = body.skins.get(&flesh.limb.region()).filter(|_| flesh.skin && !body.burnt) {
                commands.entity(entity).try_insert(MeshMaterial3d(skin.material.clone()));
            }
        }
    }
}

/// Clears away what the player does not want to see any longer.
#[allow(clippy::type_complexity)]
pub fn tidy(
    mut commands: Commands,
    settings: Res<Settings>,
    mut shown: Local<Option<Gore>>,
    leftovers: Query<Entity, Or<(With<Piece>, With<Stump>, With<Stain>)>>,
    bodies: Query<(Entity, &Body, Option<&ChildOf>)>,
    flesh: Query<(Entity, &Flesh)>,
    peds: Query<&Ped>,
) {
    let gore = settings.gore();
    if shown.replace(gore) == Some(gore) || gore == Gore::Full {
        return;
    }
    for entity in &leftovers {
        commands.entity(entity).try_despawn();
    }
    for (figure, body, parent) in &bodies {
        commands.entity(figure).remove::<Body>();
        for (entity, flesh) in flesh.iter().filter(|(_, flesh)| flesh.owner == figure && flesh.skin) {
            if let Some(skin) = body.skins.get(&flesh.limb.region()) {
                commands.entity(entity).try_insert(MeshMaterial3d(skin.plain.clone()));
            }
        }
        // There is no way to put a limb back on.
        let owner = parent.map(ChildOf::parent).filter(|owner| peds.contains(*owner));
        if let Some(owner) = owner.filter(|_| !body.lost.is_empty()) {
            commands.entity(owner).try_despawn();
        }
    }
}

/// Torn off limbs fly, bounce and come to rest, and stumps spurt blood.
pub fn move_pieces(
    mut commands: Commands,
    world: Res<CollisionWorld>,
    mut effects: MessageWriter<Effect>,
    mut pieces: Query<(Entity, &mut Piece, &mut Stepped)>,
    mut stumps: Query<(&mut Stump, &GlobalTransform)>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut piece, mut stepped) in &mut pieces {
        piece.steps += 1;
        if piece.steps > PIECE_STEPS {
            commands.entity(entity).despawn();
            continue;
        }
        let mut to = *stepped.target();
        let at = Vec2::new(to.translation.x, to.translation.z);
        if piece.burns > 0 {
            piece.burns -= 1;
            if piece.landed && rng.gen_ratio(1, 14) {
                effects.write(Effect::Flame { at, size: 9.0 });
            } else if !piece.landed && piece.steps % 2 == 0 {
                effects.write(Effect::Smoke { at, z: to.translation.y, size: 4.0 });
            }
        }
        if piece.landed {
            continue;
        }
        piece.velocity.y -= 0.5;
        let next = at + Vec2::new(piece.velocity.x, piece.velocity.z);
        if world.blocked(next.x, next.y) && to.translation.y < world.height_at(next) {
            piece.velocity.x *= -0.3;
            piece.velocity.z *= -0.3;
        }
        to.translation += piece.velocity;
        to.rotation = Quat::from_axis_angle(piece.axis, piece.turn) * to.rotation;
        if piece.steps % 3 == 0 {
            effects.write(Effect::Blood { at, z: to.translation.y.max(1.0), drops: 1 });
        }
        if to.translation.y <= piece.low {
            if world.in_sea(at) {
                commands.entity(entity).despawn();
                continue;
            }
            to.translation.y = piece.low;
            if piece.velocity.y < -3.0 {
                piece.velocity *= Vec3::new(0.5, -0.35, 0.5);
                piece.turn *= 0.6;
            } else {
                piece.landed = true;
                to.rotation = piece.rest;
                effects.write(Effect::Pool { at, size: rng.gen_range(5.0..9.0) });
            }
        }
        stepped.set(to);
    }
    for (mut stump, place) in stumps.iter_mut().filter(|(stump, _)| stump.spurts > 0) {
        stump.spurts -= 1;
        // It has no place in the world before it is drawn for the first time.
        let at = place.translation();
        if stump.spurts % 5 == 0 && at != Vec3::ZERO {
            effects.write(Effect::Blood { at: Vec2::new(at.x, at.z), z: at.y.max(1.0), drops: 2 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::load_model_cache;
    use crate::npcs::PedKind;
    use crate::rig::{spawn_figure, Pose};
    use bevy::ecs::system::RunSystemOnce;
    use rand::SeedableRng;

    #[test]
    fn every_pose_has_all_of_its_limbs() {
        let cache = load_model_cache();
        let count = |name: &str, limb: Limb| limb.cut_from(name, &cache.models[name]).verts.len() / 3;
        for torso in ["ped1", "ped2", "pedwmnbody", "ped2fat", "policebody"] {
            let whole = cache.models[torso].verts.len() / 3;
            assert_eq!(count(torso, Limb::Trunk) + count(torso, Limb::Head), whole, "{torso}");
            assert!(count(torso, Limb::Head) > 25 && count(torso, Limb::Trunk) > 25, "{torso}");
        }
        for body in [
            "pedhit", "pedbodytarg", "policebodytarg", "polcbodytarshotgun", "hittedped1body",
            "deadped1body",
        ] {
            let whole = cache.models[body].verts.len() / 3;
            assert_eq!(count(body, Limb::RightArm), 42, "{body}");
            assert_eq!(count(body, Limb::LeftArm), 42, "{body}");
            assert_eq!(count(body, Limb::Trunk) + count(body, Limb::Head), whole - 84, "{body}");
            // The right arm hangs from the right shoulder.
            let shoulder = |limb: Limb| {
                let arm = limb.cut_from(body, &cache.models[body]).verts;
                let near = arm.iter().map(|at| at[1] * if limb == Limb::RightArm { 1.0 } else { -1.0 });
                near.fold(f32::MIN, f32::max)
            };
            assert!(shoulder(Limb::RightArm) > 0.45 && shoulder(Limb::LeftArm) > 0.45, "{body}");
        }
        for legs in ["hittedped1legs", "deadped1legs"] {
            for limb in [Limb::RightLeg, Limb::LeftLeg] {
                assert!((60..=72).contains(&count(legs, limb)), "{legs} {}", count(legs, limb));
                let cut = limb.cut_from(legs, &cache.models[legs]).verts;
                let side: f32 = cut.iter().map(|at| at[1]).sum::<f32>() / cut.len() as f32;
                assert_eq!(side > 0.0, limb == Limb::RightLeg, "{legs}");
            }
        }
    }

    #[test]
    fn paint_lands_on_the_pixels_that_show_the_place() {
        // One pixel is one unit of the body, whichever way round it is drawn.
        let corners = [Vec3::ZERO, Vec3::X * 64.0, Vec3::Y * 64.0];
        let uvs = [Vec2::ZERO, Vec2::X, Vec2::Y];
        let at = Vec3::new(20.0, 15.0, 0.0);
        let splat = Splat { mark: Mark::Bruise, at, reach: 6.0 };
        for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
            let triangle = Triangle {
                limb: Limb::Trunk,
                corners: order.map(|n| corners[n]),
                uvs: order.map(|n| uvs[n]),
            };
            assert!(splat.near(&triangle));
            let size = UVec2::splat(64);
            let mut skin = Skin { size, pixels: vec![255; 64 * 64 * 4], material: default(), plain: default(), fresh: false };
            skin.paint(&triangle, &splat);
            assert!(skin.fresh);
            for (number, pixel) in skin.pixels.chunks_exact(4).enumerate() {
                let here = Vec3::new((number % 64) as f32 + 0.5, (number / 64) as f32 + 0.5, 0.0);
                let far = here.distance(at);
                assert!(pixel[3] == 255 && (pixel[1] < 250 || far > 5.5) && (pixel[1] == 255 || far < 6.0));
            }
        }
        let far = Splat { at: Vec3::new(20.0, 15.0, 30.0), ..splat };
        let triangle = Triangle { limb: Limb::Trunk, corners, uvs };
        assert!(!far.near(&triangle));
    }

    #[test]
    fn guns_tear_off_what_they_hit_and_a_pistol_nothing() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(4);
        let whole: HashSet<Limb> = SEVERABLE.into_iter().collect();
        for _ in 0..100 {
            let mut torn = |cause, tears, hit| torn(cause, tears, hit, &whole, &mut rng);
            assert!(torn(Cause::Bullet, false, Some(Limb::Head)).is_empty());
            assert!(torn(Cause::Car, false, None).is_empty());
            assert!(torn(Cause::Blow { damage: 9.0 }, false, Some(Limb::Head)).is_empty());
            assert_eq!(torn(Cause::Bullet, true, Some(Limb::Head)), [Limb::Head]);
            assert_eq!(torn(Cause::Shotgun, true, Some(Limb::LeftLeg))[0], Limb::LeftLeg);
            // Shot in the belly, one of the legs goes.
            let leg = torn(Cause::Bullet, true, Some(Limb::Hips));
            assert!(matches!(leg[..], [Limb::RightLeg | Limb::LeftLeg]), "{leg:?}");
            assert!((1..=3).contains(&torn(Cause::Blast, false, None).len()));
        }
        assert!(torn(Cause::Blast, false, None, &HashSet::new(), &mut rng).is_empty());
    }

    /// A town with one man in it who faces east, and what he wears.
    fn town() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<Paint>()
            .insert_resource(load_model_cache())
            .init_resource::<crate::library::LibraryStore>()
            .insert_resource(crate::world::town_collision())
            .insert_resource(GameAudio::silent())
            .init_resource::<PlayerState>()
            .insert_resource(crate::settings::Settings::default())
            .add_message::<Harm>()
            .add_message::<Slain>()
            .add_message::<Effect>()
            .add_systems(Startup, setup_gore)
            .add_systems(Update, (tidy, wound, dismember, keep_wounds, move_pieces).chain());
        let position = Vec2::new(4200.0, 6500.0);
        let root = app.world_mut().spawn_empty().id();
        let figure = app.world_mut().spawn((Transform::default(), ChildOf(root))).id();
        let at = crate::rig::figure_at(position, 0.0, 0.0);
        let ped = Ped::for_tests(PedKind::Man(0), position).with_figure(figure);
        app.world_mut().entity_mut(root).insert((ped, Stepped::new(at), at));
        app.world_mut()
            .run_system_once(move |mut commands: Commands, mut library: crate::library::Library| {
                let clothes = crate::npcs::dress(&mut library, "ped1", "s_tex_peds_0", "s_tex_pllegs_0", None);
                spawn_figure(&mut commands, figure, &clothes);
                commands.entity(figure).insert(Pose::default());
                // The pictures are there at once.
                for (name, size) in [("s_tex_peds_0", (256, 128)), ("s_tex_pllegs_0", (128, 128))] {
                    let blank = Image::new(
                        Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        TextureDimension::D2,
                        vec![255; size.0 as usize * size.1 as usize * 4],
                        TextureFormat::Rgba8UnormSrgb,
                        RenderAssetUsages::default(),
                    );
                    let image = library.images_for_tests(blank);
                    let material = library.solid(name);
                    library.materials.get_mut(&material).unwrap().base_color_texture = Some(image);
                }
            })
            .unwrap();
        app.update();
        (app, root, figure)
    }

    fn harm(app: &mut App, target: Entity, cause: Cause, height: f32, tears: bool) {
        // From the east, into the face.
        let at = Vec3::new(4207.0, 6500.0, height);
        let hit = Some(Hit { at, way: Vec3::NEG_X, tears });
        app.world_mut().write_message(Harm { target, cause, push: Vec2::ZERO, by_player: true, hit });
        app.update();
    }

    /// How many pixels of the skin are painted, and their colours all together.
    fn painted(app: &App, figure: Entity, limb: Limb, part: std::ops::Range<u32>) -> (usize, Vec3) {
        let Some(skin) = app.world().get::<Body>(figure).and_then(|body| body.skins.get(&limb)) else {
            return (0, Vec3::ZERO);
        };
        let mut found = (0, Vec3::ZERO);
        for (number, pixel) in skin.pixels.chunks_exact(4).enumerate() {
            if part.contains(&(number as u32 % skin.size.x)) && pixel[1] < 200 {
                found.0 += 1;
                found.1 += Vec3::new(pixel[0] as f32, pixel[1] as f32, pixel[2] as f32);
            }
        }
        found
    }

    #[test]
    fn blood_is_painted_where_the_bullet_goes_in() {
        let (mut app, man, figure) = town();
        harm(&mut app, man, Cause::Bullet, 31.0, false);
        assert_eq!(app.world().get::<Body>(figure).unwrap().hit, Some(Limb::Head));
        let (face, colour) = painted(&app, figure, Limb::Trunk, 0..64);
        assert!(face > 20 && colour.x > colour.z * 2.0, "{face} {colour}");
        assert_eq!(painted(&app, figure, Limb::RightLeg, 0..128).0, 0);

        let (mut app, man, figure) = town();
        harm(&mut app, man, Cause::Bullet, 23.0, false);
        assert_eq!(app.world().get::<Body>(figure).unwrap().hit, Some(Limb::Trunk));
        assert!(painted(&app, figure, Limb::Trunk, 128..256).0 > 20, "on the chest");
        assert!(painted(&app, figure, Limb::Trunk, 0..64).0 == 0, "and not in the face");
        // What he is seen in shows it.
        let world = app.world_mut();
        let skin = world.get::<Body>(figure).unwrap().skins[&Limb::Trunk].material.clone();
        let mut shown = world.query::<(&Flesh, &MeshMaterial3d<Paint>)>();
        let trunk = shown.iter(world).find(|(flesh, _)| flesh.limb == Limb::Trunk).unwrap();
        assert_eq!(trunk.1 .0, skin);
    }

    #[test]
    fn a_punch_leaves_a_purple_bruise_in_the_face() {
        let (mut app, man, figure) = town();
        harm(&mut app, man, Cause::Blow { damage: 5.0 }, 30.5, false);
        let (face, _) = painted(&app, figure, Limb::Trunk, 0..128);
        assert!(face > 15, "{face}");
        // A bloody nose hides a part of it.
        let skin = &app.world().get::<Body>(figure).unwrap().skins[&Limb::Trunk];
        let purple = skin.pixels.chunks_exact(4).filter(|pixel| {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
            g < 200.0 && r > g * 1.1 && b > g * 1.1 && b > r * 0.75
        });
        assert!(purple.count() > 15, "of {face}");
    }

    #[test]
    fn a_torn_off_head_flies_away_and_stays_off() {
        let (mut app, man, figure) = town();
        harm(&mut app, man, Cause::Bullet, 31.0, true);
        let slain = Slain { figure, cause: Cause::Bullet, tears: true, push: Vec2::ZERO, woman: false, flies: false };
        app.world_mut().write_message(slain);
        app.update();
        let limbs = |app: &mut App| -> Vec<Limb> {
            let world = app.world_mut();
            world.query::<&Flesh>().iter(world).map(|flesh| flesh.limb).collect()
        };
        let left = limbs(&mut app);
        assert!(!left.contains(&Limb::Head) && left.contains(&Limb::Trunk));
        // It takes the painted skin with it, and both ends show flesh.
        let world = app.world_mut();
        assert_eq!(world.query::<&Stump>().iter(world).count(), 2);
        assert_eq!(world.query::<&Piece>().iter(world).count(), 1);
        // A new pose has a head again, but not for long.
        world.spawn((
            Flesh::new(figure, Limb::Head),
            Mesh3d::default(),
            MeshMaterial3d::<Paint>::default(),
            Visibility::default(),
            ChildOf(figure),
        ));
        for _ in 0..120 {
            app.update();
        }
        assert!(!limbs(&mut app).contains(&Limb::Head));
        let world = app.world_mut();
        let (piece, at) = world.query::<(&Piece, &Stepped)>().single(world).unwrap();
        assert!(piece.landed && at.target().translation.y == piece.low);
    }

    #[test]
    fn without_gore_nobody_is_torn_apart_and_old_wounds_are_gone() {
        let (mut app, man, figure) = town();
        harm(&mut app, man, Cause::Bullet, 23.0, true);
        let slain = Slain { figure, cause: Cause::Bullet, tears: true, push: Vec2::ZERO, woman: false, flies: false };
        app.world_mut().write_message(slain);
        app.update();
        assert!(app.world_mut().query::<&Piece>().iter(app.world()).count() == 1);
        app.world_mut().resource_mut::<Settings>().gore = 1;
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query_filtered::<(), Or<(With<Piece>, With<Stump>, With<Body>)>>().iter(world).count(), 0);
        assert!(world.get_entity(man).is_err(), "nobody lies there without a limb");

        // Wounds alone are washed off.
        let (mut app, man, figure) = town();
        let worn = |app: &mut App| -> Vec<Handle<Paint>> {
            let world = app.world_mut();
            world.query::<(&Flesh, &MeshMaterial3d<Paint>)>().iter(world).map(|(_, worn)| worn.0.clone()).collect()
        };
        let clean = worn(&mut app);
        harm(&mut app, man, Cause::Bullet, 23.0, false);
        assert_ne!(worn(&mut app), clean);
        app.world_mut().resource_mut::<Settings>().gore = 2;
        app.update();
        assert_eq!(worn(&mut app), clean);
        harm(&mut app, man, Cause::Shotgun, 23.0, true);
        app.world_mut().write_message(slain_of(figure));
        app.update();
        assert_eq!(worn(&mut app), clean);
        assert!(app.world().get::<Body>(figure).is_none());
    }

    fn slain_of(figure: Entity) -> Slain {
        Slain { figure, cause: Cause::Blast, tears: true, push: Vec2::X, woman: false, flies: true }
    }

    #[test]
    fn a_blast_takes_a_limb_away_for_good_and_burns_the_rest() {
        for _ in 0..12 {
            let (mut app, _, figure) = town();
            let slain = Slain { figure, cause: Cause::Blast, tears: false, push: Vec2::X, woman: true, flies: true };
            app.world_mut().write_message(slain);
            app.update();
            let world = app.world_mut();
            let body = world.get::<Body>(figure).unwrap();
            assert!(body.burnt && body.skins.is_empty());
            let lost = body.lost.len();
            assert!((1..=3).contains(&lost));
            let mut pieces = world.query::<&Piece>();
            assert_eq!(pieces.iter(world).count(), lost - 1, "the first is nowhere");
            assert!(pieces.iter(world).all(|piece| piece.burns > 0));
        }
    }
}
