//! The material of everything in 3D: a picture, a colour and the haze. The
//! original has no light, so Bevy's `StandardMaterial` would only cost time,
//! most of all on phones.

use bevy::asset::{embedded_asset, embedded_path, AssetPath};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, MeshPipelineKey};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[uniform(0, PaintUniform)]
#[bind_group_data(PaintKey)]
pub struct Paint {
    pub base_color: Color,
    #[texture(1)]
    #[sampler(2)]
    pub base_color_texture: Option<Handle<Image>>,
    pub alpha_mode: AlphaMode,
    pub cull_mode: Option<Face>,
    pub fog_enabled: bool,
    /// The picture has no holes, so nothing has to be cut out: `find_solid`
    /// keeps it up to date. A graphics card can then skip what is hidden
    /// behind it, which it cannot where pixels may drop out.
    pub whole: bool,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            base_color: Color::WHITE,
            base_color_texture: None,
            alpha_mode: AlphaMode::Opaque,
            cull_mode: None,
            fog_enabled: true,
            whole: false,
        }
    }
}

#[derive(Clone, Debug, ShaderType)]
pub struct PaintUniform {
    colour: Vec4,
    cutoff: f32,
}

impl From<&Paint> for PaintUniform {
    fn from(paint: &Paint) -> Self {
        let cutoff = if let AlphaMode::Mask(cutoff) = paint.alpha_mode { cutoff } else { 0.0 };
        Self { colour: paint.base_color.to_linear().to_vec4(), cutoff }
    }
}

/// What needs a pipeline of its own.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PaintKey {
    cull_mode: Option<Face>,
    fog: bool,
}

impl From<&Paint> for PaintKey {
    fn from(paint: &Paint) -> Self {
        Self { cull_mode: paint.cull_mode, fog: paint.fog_enabled }
    }
}

fn shader() -> ShaderRef {
    AssetPath::from_path_buf(embedded_path!("paint.wgsl")).with_source("embedded").into()
}

impl Material for Paint {
    fn vertex_shader() -> ShaderRef {
        shader()
    }

    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode {
        match self.alpha_mode {
            // Unless the colour alone is too faint.
            AlphaMode::Mask(cutoff) if self.whole && self.base_color.alpha() >= cutoff => AlphaMode::Opaque,
            mode => mode,
        }
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let corners = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?;
        descriptor.vertex.buffers = vec![corners];
        descriptor.primitive.cull_mode = key.bind_group_data.cull_mode;
        let mut defs = Vec::new();
        if key.bind_group_data.fog && key.mesh_key.contains(MeshPipelineKey::DISTANCE_FOG) {
            defs.push("HAZE".into());
        }
        let blend = key.mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS);
        if blend == MeshPipelineKey::BLEND_OPAQUE && !key.mesh_key.contains(MeshPipelineKey::MAY_DISCARD) {
            defs.push("SOLID".into());
        }
        descriptor.vertex.shader_defs.extend(defs.iter().cloned());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.extend(defs);
        }
        Ok(())
    }
}

pub struct PaintPlugin;

impl Plugin for PaintPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "paint.wgsl");
        app.add_plugins(MaterialPlugin::<Paint>::default()).init_resource::<WholePictures>();
    }
}

/// Pictures without holes, as `textures::add_mipmaps` finds them.
#[derive(Resource, Default)]
pub struct WholePictures(pub HashSet<AssetId<Image>>);

/// Tells materials whether their picture is a whole one. Pictures come later
/// than the materials that show them, and materials change pictures.
pub fn find_solid(
    pictures: Res<WholePictures>,
    mut events: MessageReader<AssetEvent<Paint>>,
    mut paints: ResMut<Assets<Paint>>,
) {
    let is_whole = |paint: &Paint| {
        matches!(paint.alpha_mode, AlphaMode::Mask(_))
            && paint.base_color_texture.as_ref().is_some_and(|picture| pictures.0.contains(&picture.id()))
    };
    let changed: HashSet<AssetId<Paint>> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    for id in changed {
        // Whoever is touched is made ready for the graphics card again.
        if paints.get(id).is_some_and(|paint| is_whole(paint) != paint.whole) {
            if let Some(mut paint) = paints.get_mut(id) {
                paint.whole = !paint.whole;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_without_holes_are_drawn_solid() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Paint>()
            .init_resource::<WholePictures>()
            .add_systems(Update, find_solid);
        let images = app.world().resource::<Assets<Image>>();
        let [wall, fence] = [(); 2].map(|_| images.reserve_handle());
        let cut_out = |picture: &Handle<Image>| Paint {
            base_color_texture: Some(picture.clone()),
            alpha_mode: AlphaMode::Mask(0.25),
            ..default()
        };
        let mut paints = app.world_mut().resource_mut::<Assets<Paint>>();
        let glass = Paint { alpha_mode: AlphaMode::Blend, ..cut_out(&wall) };
        let faint = Paint { base_color: Color::WHITE.with_alpha(0.1), ..cut_out(&wall) };
        let all = [cut_out(&wall), cut_out(&fence), glass, faint].map(|paint| paints.add(paint));
        let modes = |app: &mut App| {
            // Messages of assets are sent at the end of a frame.
            for _ in 0..3 {
                app.update();
            }
            let paints = app.world().resource::<Assets<Paint>>();
            all.each_ref().map(|paint| Material::alpha_mode(paints.get(paint).unwrap()))
        };
        let mask = AlphaMode::Mask(0.25);
        assert_eq!(modes(&mut app), [mask, mask, AlphaMode::Blend, mask]);
        // The picture is there, and all materials are touched.
        app.world_mut().resource_mut::<WholePictures>().0.insert(wall.id());
        app.world_mut().resource_mut::<Assets<Paint>>().iter_mut().for_each(drop);
        assert_eq!(modes(&mut app), [AlphaMode::Opaque, mask, AlphaMode::Blend, mask]);
        // Another picture, with holes.
        let mut paints = app.world_mut().resource_mut::<Assets<Paint>>();
        paints.get_mut(&all[0]).unwrap().base_color_texture = Some(fence.clone());
        paints.get_mut(&all[1]).unwrap().base_color_texture = Some(wall.clone());
        assert_eq!(modes(&mut app), [mask, AlphaMode::Opaque, AlphaMode::Blend, mask]);
    }
}
