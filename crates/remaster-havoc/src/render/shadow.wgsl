// Characters seen from the sun, into the shadow map (depth only). Cut-out
// parts (wings, hair cards) test their texture's alpha, as they do when drawn.

struct Light {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
};

// The same material block as level.wgsl; only the texture is used here.
struct Material {
    scroll: vec4<f32>,
    params: vec4<u32>,
    water: vec4<f32>,
    water2: vec4<f32>,
    wind: vec4<f32>,
};

@group(0) @binding(0) var<uniform> light: Light;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) alpha: f32,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_shadow(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = light.view_proj * vec4<f32>(v.position, 1.0);
    out.alpha = v.color.a;
    out.uv = v.uv0;
    return out;
}

@fragment
fn fs_cutout(in: VertexOut) {
    let a = in.alpha * textureSample(tex0, samp0, in.uv).a;
    if (a < 0.5) {
        discard;
    }
}
