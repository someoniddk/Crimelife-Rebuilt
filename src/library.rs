//! Meshes and materials that are made once and shared, so that people and cars
//! can appear during play without a hitch.

use bevy::ecs::system::SystemParam;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use std::collections::HashMap;

use crate::gore::Limb;
use crate::modelfmt::{
    build_mesh, build_parts_mesh, cutout_material, floor_mesh, gm_to_bevy, ModelCache, Part,
};
use crate::paint::Paint;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Solid,
    /// Colour and opacity.
    Blended([u8; 3], u8),
    /// Adds its light to what is behind it, in this colour.
    Glowing([u8; 3]),
    Beaming(u8),
    /// Solid, drawn in a colour.
    Coloured([u8; 3]),
    /// Lets light through and stays clear of the fog.
    Airy(u8),
    /// The black shell around a shape, of which only the inside is drawn, so
    /// that it is seen only around the shape's edges.
    Outline([u8; 3]),
}

#[derive(Resource, Default)]
pub struct LibraryStore {
    parts: HashMap<(String, [u32; 6]), Handle<Mesh>>,
    floors: HashMap<[u32; 4], Handle<Mesh>>,
    blocks: HashMap<[u32; 3], Handle<Mesh>>,
    picture: Option<Handle<Mesh>>,
    standing_picture: Option<Handle<Mesh>>,
    ball: Option<Handle<Mesh>>,
    materials: HashMap<(String, Look), Handle<Paint>>,
}

#[derive(SystemParam)]
pub struct Library<'w> {
    cache: Res<'w, ModelCache>,
    server: Res<'w, AssetServer>,
    store: ResMut<'w, LibraryStore>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub materials: ResMut<'w, Assets<Paint>>,
}

impl Library<'_> {
    /// `d3d_model_draw` with a scale. The offset is in model units, as it is in
    /// the original's draw calls, so it is scaled too.
    pub fn part(&mut self, model: &str, scale: [f32; 3], offset: [f32; 3]) -> Handle<Mesh> {
        let [a, b, c] = scale.map(f32::to_bits);
        let [d, e, f] = offset.map(f32::to_bits);
        let key = (model.to_string(), [a, b, c, d, e, f]);
        if let Some(mesh) = self.store.parts.get(&key) {
            return mesh.clone();
        }
        let part = Part {
            model,
            scale,
            translation: [0, 1, 2].map(|axis| offset[axis] * scale[axis]),
            rot_y: 0.0,
        };
        let mesh = build_parts_mesh(&self.cache, &[part])
            .map(|mesh| self.meshes.add(mesh))
            .unwrap_or_default();
        self.store.parts.insert(key, mesh.clone());
        mesh
    }

    /// `part`, but of a whole body only the triangles of one limb.
    pub fn limb(&mut self, model: &str, limb: Limb, scale: [f32; 3], offset: [f32; 3]) -> Handle<Mesh> {
        let [a, b, c] = scale.map(f32::to_bits);
        let [d, e, f] = offset.map(f32::to_bits);
        let key = (format!("{model}/{limb:?}"), [a, b, c, d, e, f]);
        if let Some(mesh) = self.store.parts.get(&key) {
            return mesh.clone();
        }
        let mut cache = ModelCache::default();
        if let Some(whole) = self.cache.models.get(model) {
            cache.models.insert(model.into(), limb.cut_from(model, whole));
        }
        let translation = [0, 1, 2].map(|axis| offset[axis] * scale[axis]);
        let part = Part { model, scale, translation, rot_y: 0.0 };
        let mesh = build_parts_mesh(&cache, &[part])
            .map(|mesh| self.meshes.add(mesh))
            .unwrap_or_default();
        self.store.parts.insert(key, mesh.clone());
        mesh
    }

    /// Middle of a model's bounding box, in Bevy's axes and model units.
    pub fn middle(&self, model: &str) -> Vec3 {
        let Some(model) = self.cache.models.get(model) else {
            return Vec3::ZERO;
        };
        let corners = model.verts.iter().map(|vertex| Vec3::from(*vertex));
        let (low, high) = corners.fold((Vec3::MAX, Vec3::MIN), |(low, high), vertex| {
            (low.min(vertex), high.max(vertex))
        });
        gm_to_bevy(((low + high) / 2.0).to_array())
    }

    /// A flat rectangle from corner to corner, for shadows and stains.
    pub fn floor(&mut self, from: [f32; 2], to: [f32; 2]) -> Handle<Mesh> {
        let key = [from[0], from[1], to[0], to[1]].map(f32::to_bits);
        if let Some(mesh) = self.store.floors.get(&key) {
            return mesh.clone();
        }
        let mesh = self.meshes.add(floor_mesh(from, to, 0.0));
        self.store.floors.insert(key, mesh.clone());
        mesh
    }

    /// A flat round disc facing up, in Bevy's axes, that takes the colour of
    /// the middle of its picture.
    pub fn disc(&mut self, radius: f32) -> Handle<Mesh> {
        const EDGES: u32 = 32;
        let mut corners = vec![[0.0, 0.0, 0.0]];
        corners.extend((0..EDGES).map(|edge| {
            let angle = edge as f32 * std::f32::consts::TAU / EDGES as f32;
            [radius * angle.cos(), 0.0, radius * angle.sin()]
        }));
        let middles = vec![[0.5, 0.5]; corners.len()];
        let mut order = Vec::new();
        for edge in 0..EDGES {
            order.extend([0, (edge + 1) % EDGES + 1, edge + 1]);
        }
        self.meshes.add(crate::modelfmt::build_mesh(corners, middles, order))
    }

    /// A box in Bevy's axes.
    pub fn block(&mut self, size: [f32; 3]) -> Handle<Mesh> {
        let key = size.map(f32::to_bits);
        if let Some(mesh) = self.store.blocks.get(&key) {
            return mesh.clone();
        }
        let mesh = self.meshes.add(Cuboid::from_size(size.into()));
        self.store.blocks.insert(key, mesh.clone());
        mesh
    }

    /// The shell of the tank, `d3d_draw_ellipsoid` from 21 to 25 high.
    pub fn ball(&mut self) -> Handle<Mesh> {
        self.store.ball.get_or_insert_with(|| self.meshes.add(Sphere::new(2.0))).clone()
    }

    /// An upright square of size one, for pictures that face the camera.
    pub fn picture(&mut self) -> Handle<Mesh> {
        self.store
            .picture
            .get_or_insert_with(|| self.meshes.add(Rectangle::new(1.0, 1.0)))
            .clone()
    }

    /// The same square with its picture the way `d3d_draw_wall` puts it on a
    /// wall that stands on the ground: the top row of the picture at the
    /// bottom. Flames are drawn so, and point up only on this.
    pub fn standing_picture(&mut self) -> Handle<Mesh> {
        self.store
            .standing_picture
            .get_or_insert_with(|| self.meshes.add(standing_square()))
            .clone()
    }

    #[cfg(test)]
    pub fn images_for_tests(&self, image: Image) -> Handle<Image> {
        self.server.add(image)
    }

    pub fn image(&self, texture: &str) -> Handle<Image> {
        self.server.load(format!("textures/{texture}.png"))
    }

    fn material(&mut self, texture: &str, look: Look) -> Handle<Paint> {
        let key = (texture.to_string(), look);
        if let Some(material) = self.store.materials.get(&key) {
            return material.clone();
        }
        let mut material = cutout_material(self.image(texture));
        match look {
            Look::Solid => {}
            Look::Blended([r, g, b], alpha) => {
                material.base_color = Color::srgba_u8(r, g, b, alpha);
                material.alpha_mode = AlphaMode::Blend;
            }
            Look::Glowing([r, g, b]) => {
                material.base_color = Color::srgb_u8(r, g, b);
                material.alpha_mode = AlphaMode::Add;
                material.fog_enabled = false;
            }
            Look::Beaming(strength) => {
                let strength = strength as f32;
                material.base_color = Color::linear_rgb(strength, strength, strength);
                material.alpha_mode = AlphaMode::Add;
                material.fog_enabled = false;
            }
            Look::Coloured([r, g, b]) => material.base_color = Color::srgb_u8(r, g, b),
            Look::Airy(alpha) => {
                material.base_color = Color::srgba_u8(255, 255, 255, alpha);
                material.alpha_mode = AlphaMode::Blend;
                material.fog_enabled = false;
            }
            Look::Outline([r, g, b]) => {
                material.base_color = Color::srgb_u8(r, g, b);
                // Its triangles face out; see `torina::Part::facing_out`.
                material.cull_mode = Some(bevy::render::render_resource::Face::Front);
            }
        }
        let material = self.materials.add(material);
        self.store.materials.insert(key, material.clone());
        material
    }

    /// One colour without a picture.
    #[cfg(feature = "vr")]
    pub fn plain(&mut self, colour: Color) -> Handle<Paint> {
        self.materials.add(Paint { base_color: colour, ..default() })
    }

    pub fn solid(&mut self, texture: &str) -> Handle<Paint> {
        self.material(texture, Look::Solid)
    }

    pub fn blended(&mut self, texture: &str) -> Handle<Paint> {
        self.tinted(texture, [255; 3], 255)
    }

    pub fn tinted(&mut self, texture: &str, colour: [u8; 3], alpha: u8) -> Handle<Paint> {
        self.material(texture, Look::Blended(colour, alpha))
    }

    pub fn coloured(&mut self, texture: &str, colour: [u8; 3]) -> Handle<Paint> {
        self.material(texture, Look::Coloured(colour))
    }

    /// What `d3d_set_hidden(false)` drew: a shell for an outline.
    pub fn outline(&mut self, texture: &str, colour: [u8; 3]) -> Handle<Paint> {
        self.material(texture, Look::Outline(colour))
    }

    /// Rain, snow and the moon.
    pub fn weather(&mut self, texture: &str, alpha: f32) -> Handle<Paint> {
        self.material(texture, Look::Airy((alpha * 255.0) as u8))
    }

    /// An upright rectangle around its middle that repeats its picture.
    pub fn repeated_picture(&mut self, [width, height]: [f32; 2], repeat: [f32; 2]) -> Handle<Mesh> {
        let (x, y) = (width / 2.0, height / 2.0);
        self.meshes.add(build_mesh(
            vec![[-x, y, 0.0], [x, y, 0.0], [x, -y, 0.0], [-x, -y, 0.0]],
            vec![[0.0, 0.0], [repeat[0], 0.0], repeat, [0.0, repeat[1]]],
            vec![0, 2, 1, 0, 3, 2],
        ))
    }

    /// `repeated_picture` the way `d3d_draw_wall` puts a picture on a wall
    /// that stands on the ground: its top row at the bottom.
    pub fn standing_wall(&mut self, size: [f32; 2]) -> Handle<Mesh> {
        self.meshes.add(standing_wall_mesh(size))
    }

    pub fn shining(&mut self, texture: &str, colour: [u8; 3]) -> Handle<Paint> {
        self.material(texture, Look::Glowing(colour))
    }

    /// GameMaker adds light to colours as they are stored, which shows on
    /// bright paint too. Here it takes this much more light to do that.
    pub fn beaming(&mut self, texture: &str, strength: u8) -> Handle<Paint> {
        self.material(texture, Look::Beaming(strength))
    }

    pub fn glowing(&mut self, texture: &str) -> Handle<Paint> {
        self.shining(texture, [255; 3])
    }
}

fn standing_wall_mesh([width, height]: [f32; 2]) -> Mesh {
    let (x, y) = (width / 2.0, height / 2.0);
    build_mesh(
        vec![[-x, y, 0.0], [x, y, 0.0], [x, -y, 0.0], [-x, -y, 0.0]],
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        vec![0, 2, 1, 0, 3, 2],
    )
}

/// `Rectangle::new(1.0, 1.0)` with the rows of its picture the other way up.
fn standing_square() -> Mesh {
    let mut mesh = Mesh::from(Rectangle::new(1.0, 1.0));
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for uv in uvs.iter_mut() {
            uv[1] = 1.0 - uv[1];
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standing_wall_has_its_top_row_at_the_bottom() {
        top_row_at_the_bottom(&standing_wall_mesh([55.2, 9.2]));
    }

    #[test]
    fn a_standing_picture_has_its_top_row_at_the_bottom() {
        top_row_at_the_bottom(&standing_square());
    }

    /// As `d3d_draw_wall` maps a picture: v = 0 along the lower edge.
    fn top_row_at_the_bottom(mesh: &Mesh) {
        let Some(VertexAttributeValues::Float32x3(corners)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("no corners")
        };
        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("no picture")
        };
        for (corner, uv) in corners.iter().zip(uvs) {
            // The lower corners show the top row (v = 0) of the picture.
            assert_eq!(uv[1], if corner[1] < 0.0 { 0.0 } else { 1.0 }, "{corner:?}");
        }
    }
}
