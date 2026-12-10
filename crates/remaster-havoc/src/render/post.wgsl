// HDR post-processing:
// 1. `fs_bright`: soft-knee linear-space bright extraction with 4-tap Karis average
//    (eliminates specular/glow fireflies) into half-res mip 0.
// 2. `fs_down`: 13-tap Jimenez progressive downsample through the bloom mip chain.
// 3. `fs_up`: 9-tap tent-filter upsample accumulated additively up the mip chain.
// 4. `fs_tonemap`: composites multi-scale linear bloom onto the HDR scene, applies
//    ACES filmic tone mapping, gentle vibrance, subtle vignette, and encodes to gamma.

struct PostUniform {
    // xy: source texture texel size (1/w, 1/h), z: bloom radius / strength, w: modern (1 or 0)
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: PostUniform;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;

// Composite-only secondary binding (bloom texture)
@group(1) @binding(0) var bloom_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> VsOut {
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn soft_threshold(c: vec3<f32>, threshold: f32, knee: f32) -> vec3<f32> {
    let br = max(c.r, max(c.g, c.b));
    let soft = clamp(br - threshold + knee, 0.0, 2.0 * knee);
    let soft_w = (soft * soft) / max(4.0 * knee, 1e-4);
    let contrib = max(soft_w, br - threshold) / max(br, 1e-4);
    return min(c * contrib, vec3<f32>(8.0));
}

@fragment
fn fs_bright(in: VsOut) -> @location(0) vec4<f32> {
    let d = post.params.xy * 0.5;
    let c0 = to_linear(textureSampleLevel(src_tex, linear_clamp, in.uv + vec2<f32>(-d.x, -d.y), 0.0).rgb);
    let c1 = to_linear(textureSampleLevel(src_tex, linear_clamp, in.uv + vec2<f32>( d.x, -d.y), 0.0).rgb);
    let c2 = to_linear(textureSampleLevel(src_tex, linear_clamp, in.uv + vec2<f32>(-d.x,  d.y), 0.0).rgb);
    let c3 = to_linear(textureSampleLevel(src_tex, linear_clamp, in.uv + vec2<f32>( d.x,  d.y), 0.0).rgb);

    // Karis weighting prevents bright single-pixel fireflies from pulsing in bloom
    let w0 = 1.0 / (1.0 + luma(c0));
    let w1 = 1.0 / (1.0 + luma(c1));
    let w2 = 1.0 / (1.0 + luma(c2));
    let w3 = 1.0 / (1.0 + luma(c3));
    let avg = (c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3) / (w0 + w1 + w2 + w3);

    let extracted = soft_threshold(avg, 0.82, 0.42);
    return vec4<f32>(extracted, 1.0);
}

// 13-tap Jimenez downsample (Call of Duty: Advanced Warfare)
@fragment
fn fs_down(in: VsOut) -> @location(0) vec4<f32> {
    let t = post.params.xy;
    let uv = in.uv;
    let a = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>(-2.0, -2.0), 0.0).rgb;
    let b = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 0.0, -2.0), 0.0).rgb;
    let c = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 2.0, -2.0), 0.0).rgb;
    let d = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>(-2.0,  0.0), 0.0).rgb;
    let e = textureSampleLevel(src_tex, linear_clamp, uv, 0.0).rgb;
    let f = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 2.0,  0.0), 0.0).rgb;
    let g = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>(-2.0,  2.0), 0.0).rgb;
    let h = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 0.0,  2.0), 0.0).rgb;
    let i = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 2.0,  2.0), 0.0).rgb;
    let j = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>(-1.0, -1.0), 0.0).rgb;
    let k = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 1.0, -1.0), 0.0).rgb;
    let l = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>(-1.0,  1.0), 0.0).rgb;
    let m = textureSampleLevel(src_tex, linear_clamp, uv + t * vec2<f32>( 1.0,  1.0), 0.0).rgb;

    var out = e * 0.125;
    out += (a + c + g + i) * 0.03125;
    out += (b + d + f + h) * 0.0625;
    out += (j + k + l + m) * 0.125;
    return vec4<f32>(max(out, vec3<f32>(0.0)), 1.0);
}

// 9-tap tent filter upsample (accumulated additively into the higher-res mip)
@fragment
fn fs_up(in: VsOut) -> @location(0) vec4<f32> {
    let t = post.params.xy * post.params.z;
    let uv = in.uv;
    var sum = textureSampleLevel(src_tex, linear_clamp, uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>(-t.x,  0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>( t.x,  0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>( 0.0, -t.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>( 0.0,  t.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>( t.x, -t.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>(-t.x,  t.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, linear_clamp, uv + vec2<f32>( t.x,  t.y), 0.0).rgb;
    return vec4<f32>(sum * (1.0 / 16.0), 1.0);
}

// ACES-inspired filmic curve tuned to keep Rayman 3's fairy-tale saturation
// without crushing dark forest shadows.
fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_tonemap(in: VsOut) -> @location(0) vec4<f32> {
    let raw = textureSampleLevel(src_tex, linear_clamp, in.uv, 0.0).rgb;
    if (post.params.w < 0.5) {
        return vec4<f32>(clamp(raw, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }

    let scene_lin = to_linear(raw);
    let bloom_lin = textureSampleLevel(bloom_tex, linear_clamp, in.uv, 0.0).rgb;

    // Combine HDR scene + soft multi-scale bloom
    var col = scene_lin + bloom_lin * post.params.z;

    // Filmic tone mapping with slightly lifted exposure so shadows remain legible
    col = aces_filmic(col * 1.12);

    // Gentle vibrance boost (lifts muted colours slightly without clipping vivid ones)
    let y = luma(col);
    let sat = max(col.r, max(col.g, col.b)) - min(col.r, min(col.g, col.b));
    let vib = 1.0 + 0.14 * (1.0 - clamp(sat, 0.0, 1.0));
    col = max(mix(vec3<f32>(y), col, vib), vec3<f32>(0.0));

    // Subtle cinematic edge vignette
    let p = in.uv * 2.0 - 1.0;
    let vig = 1.0 - dot(p, p) * 0.09;
    col *= clamp(vig, 0.78, 1.0);

    return vec4<f32>(to_gamma(col), 1.0);
}
