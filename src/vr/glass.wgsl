// A picture that hangs in front of the eyes: no light, no haze, nothing in
// front of it. Its colours are already multiplied by how solid they are.

#import bevy_pbr::{
    mesh_functions::get_world_from_local,
    view_transformations::position_world_to_clip,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> colour: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var picture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var picture_sampler: sampler;

struct Between {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
) -> Between {
    var out: Between;
    let place = get_world_from_local(instance) * vec4<f32>(position, 1.0);
    out.position = position_world_to_clip(place.xyz);
    out.uv = uv;
    return out;
}

@fragment
fn fragment(in: Between) -> @location(0) vec4<f32> {
    let seen = textureSample(picture, picture_sampler, in.uv);
    return vec4<f32>(seen.rgb * colour.rgb, seen.a) * colour.a;
}
