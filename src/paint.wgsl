// A picture, a colour and the haze: all that the game needs. Bevy's own shader
// for materials has light, shadows and much more in it, which costs a phone a
// lot of time in every pixel, also where it is not used.

#import bevy_pbr::{
    mesh_functions::get_world_from_local,
    mesh_view_bindings::{view, fog},
    view_transformations::position_world_to_clip,
}

struct Paint {
    colour: vec4<f32>,
    cutoff: f32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> paint: Paint;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var picture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var picture_sampler: sampler;

struct Corner {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

struct Between {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
#ifdef HAZE
    @location(1) from_eye: vec3<f32>,
#endif
}

@vertex
fn vertex(corner: Corner) -> Between {
    var out: Between;
    let place = get_world_from_local(corner.instance) * vec4<f32>(corner.position, 1.0);
    out.position = position_world_to_clip(place.xyz);
    out.uv = corner.uv;
#ifdef HAZE
    out.from_eye = place.xyz - view.world_position.xyz;
#endif
    return out;
}

@fragment
fn fragment(in: Between) -> @location(0) vec4<f32> {
    var colour = paint.colour * textureSample(picture, picture_sampler, in.uv);

#ifdef SOLID
    colour.a = 1.0;
#endif
#ifdef MAY_DISCARD
    if colour.a < paint.cutoff {
        discard;
    }
    colour.a = 1.0;
#endif

#ifdef HAZE
    // `FogFalloff::Linear`, the only one in use.
    let clear = clamp((fog.be.y - length(in.from_eye)) / (fog.be.y - fog.be.x), 0.0, 1.0);
    colour = vec4<f32>(mix(colour.rgb, fog.base_color.rgb, fog.base_color.a * (1.0 - clear)), colour.a);
#endif

#ifdef BLEND_PREMULTIPLIED_ALPHA
    // `AlphaMode::Add`
    colour = vec4<f32>(colour.rgb * colour.a, 0.0);
#endif
    return colour;
}
