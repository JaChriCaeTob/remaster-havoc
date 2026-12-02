// Static level geometry: up to two texture layers, baked per-vertex light.
// Colours are combined in gamma space, as the original renderer did.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // x: seconds since the level was shown
    time: vec4<f32>,
};

struct Material {
    // xy: layer 0 scroll per second (u, v), zw: layer 1
    scroll: vec4<f32>,
    // x: layer count, y: layer 1 operation,
    // z: blending (0 none or cut-out, 1 additive, 2 alpha)
    params: vec4<u32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(1) @binding(3) var tex1: texture_2d<f32>;
@group(1) @binding(4) var samp1: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    // how much of layer 0 and layer 1 shows at this vertex
    @location(4) weights: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) weights: vec2<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = camera.view_proj * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    let t = camera.time.x;
    out.uv0 = v.uv0 + material.scroll.xy * t;
    out.uv1 = v.uv1 + material.scroll.zw * t;
    out.weights = v.weights;
    return out;
}

struct Shaded {
    color: vec4<f32>,
    // Reflective surfaces: rgb is what the surface turns towards, a how
    // much of what lies behind it (the mirrored copy of the scene that the
    // levels build under such surfaces) shows through.
    reflection: vec4<f32>,
};

fn shade(in: VertexOut) -> Shaded {
    let t0 = textureSample(tex0, samp0, in.uv0);
    let t1 = textureSample(tex1, samp1, in.uv1);
    var c = mix(vec4<f32>(0.0), in.color * t0, in.weights.x);
    var reflection = vec4<f32>(0.0);
    if (material.params.x > 1u) {
        let w = in.weights.y;
        switch material.params.y {
            // additive
            case 1u: { c = c + vec4<f32>(t1.rgb * t1.a * w, 0.0); }
            // multiply
            case 4u: { c = c * mix(vec4<f32>(1.0), vec4<f32>(t1.rgb, 1.0), t1.a * w); }
            // lightmap
            case 6u: { c = c + vec4<f32>(t1.rgb * w, 0.0); }
            // reflection mask: the texture's alpha is the reflection strength
            case 9u: { reflection = vec4<f32>(t1.rgb, t1.a * w); }
            // blended over the layer below
            default: { c = mix(c, in.color * t1, w); }
        }
    }
    return Shaded(c, reflection);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let s = shade(in);
    let c = s.color;
    switch material.params.z {
        // additive: the blend state adds rgb; alpha scales it
        case 1u: { return vec4<f32>(c.rgb * c.a, 1.0); }
        // alpha: premultiplied for the blend state
        case 2u: {
            let r = s.reflection;
            return vec4<f32>(mix(c.rgb, r.rgb, r.a) * c.a, c.a * (1.0 - r.a));
        }
        default: { return c; }
    }
}
