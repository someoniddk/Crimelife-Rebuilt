//! Meshes and materials that are made once and shared, so that people and cars
//! can appear during play without a hitch.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::HashMap;

use crate::modelfmt::{
    build_mesh, build_parts_mesh, cutout_material, floor_mesh, gm_to_bevy, ModelCache, Part,
};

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
}

#[derive(Resource, Default)]
pub struct LibraryStore {
    parts: HashMap<(String, [u32; 6]), Handle<Mesh>>,
    floors: HashMap<[u32; 4], Handle<Mesh>>,
    blocks: HashMap<[u32; 3], Handle<Mesh>>,
    picture: Option<Handle<Mesh>>,
    ball: Option<Handle<Mesh>>,
    materials: HashMap<(String, Look), Handle<StandardMaterial>>,
}

#[derive(SystemParam)]
pub struct Library<'w> {
    cache: Res<'w, ModelCache>,
    server: Res<'w, AssetServer>,
    store: ResMut<'w, LibraryStore>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub materials: ResMut<'w, Assets<StandardMaterial>>,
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

    pub fn image(&self, texture: &str) -> Handle<Image> {
        self.server.load(format!("textures/{texture}.png"))
    }

    fn material(&mut self, texture: &str, look: Look) -> Handle<StandardMaterial> {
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
        }
        let material = self.materials.add(material);
        self.store.materials.insert(key, material.clone());
        material
    }

    pub fn solid(&mut self, texture: &str) -> Handle<StandardMaterial> {
        self.material(texture, Look::Solid)
    }

    pub fn blended(&mut self, texture: &str) -> Handle<StandardMaterial> {
        self.tinted(texture, [255; 3], 255)
    }

    pub fn tinted(&mut self, texture: &str, colour: [u8; 3], alpha: u8) -> Handle<StandardMaterial> {
        self.material(texture, Look::Blended(colour, alpha))
    }

    pub fn coloured(&mut self, texture: &str, colour: [u8; 3]) -> Handle<StandardMaterial> {
        self.material(texture, Look::Coloured(colour))
    }

    /// Rain, snow and the moon.
    pub fn weather(&mut self, texture: &str, alpha: f32) -> Handle<StandardMaterial> {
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

    pub fn shining(&mut self, texture: &str, colour: [u8; 3]) -> Handle<StandardMaterial> {
        self.material(texture, Look::Glowing(colour))
    }

    /// GameMaker adds light to colours as they are stored, which shows on
    /// bright paint too. Here it takes this much more light to do that.
    pub fn beaming(&mut self, texture: &str, strength: u8) -> Handle<StandardMaterial> {
        self.material(texture, Look::Beaming(strength))
    }

    pub fn glowing(&mut self, texture: &str) -> Handle<StandardMaterial> {
        self.shining(texture, [255; 3])
    }
}
