// 3D Instanced GPU Shell-Fur / Fuzzy Hair Pipeline (`render/fur.rs`).
//
// Renders multi-layer concentric hair shells directly over already-skinned
// character vertex buffers (zero extra CPU skinning, works with any multi-bone
// rig). Uses follicle-locked UV cellular hair clumps + wispy micro-strands with
// Nyquist `fwidth` anti-aliasing (zero stipple/dither shimmer under 1× DLSS or
// 4× MSAA), grazing-angle silhouette shell bridging, deep root-to-tip ambient
// occlusion, soft directional shading, and backlit fuzzy halo scattering.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    time: vec4<f32>,
    fog_color: vec4<f32>,
    fog: vec4<f32>,
    background: vec4<f32>,
    clip: vec4<f32>,
    wind_steady: vec4<f32>,
    wind_extra: vec4<f32>,
    wind_gusts: array<vec4<f32>, 16>,
};

struct Material {
    scroll: vec4<f32>,
    params: vec4<u32>,
    water: vec4<f32>,
    water2: vec4<f32>,
    wind: vec4<f32>,
    offset: vec4<f32>,
};

struct Shadow {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
    sun: vec4<f32>,
    world_view_proj: mat4x4<f32>,
    world_params: vec4<f32>,
};

struct FurUniform {
    // x = max strand length, y = UV tuft density, z = tip taper exponent, w = active shell count (f32)
    params: vec4<f32>,
    // xyz = backlit tip halo tint, w = gravity/fluff droop
    tip_droop: vec4<f32>,
    // xyz = sun to-light dir, w = reserved
    sun_info: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(1) @binding(3) var tex1: texture_2d<f32>;
@group(1) @binding(4) var samp1: sampler;
@group(2) @binding(0) var<uniform> shadow: Shadow;
@group(2) @binding(1) var shadow_map: texture_depth_2d;
@group(2) @binding(2) var shadow_sampler: sampler_comparison;
@group(2) @binding(6) var world_shadow_map: texture_depth_2d;
@group(3) @binding(0) var<uniform> fur_u: FurUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    @location(4) weights: vec2<f32>,
    @location(5) wind: vec4<f32>,
    @location(6) normal: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) world: vec3<f32>,
    @location(3) normal: vec3<f32>,
    // x = normalized shell height h in (0..1], y = distance to eye, z = local shell index fraction
    @location(4) fur_info: vec3<f32>,
};

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(127.13, 311.71));
    let d = dot(q, q + vec2<f32>(34.57));
    return fract(d * (q.x + q.y));
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += vec3<f32>(dot(p3, p3.yzx + vec3<f32>(33.33)));
    return fract((p3.xx + p3.yz) * p3.zy);
}

// Evaluates a jittered 2D Voronoi cellular hair-tuft layer in UV follicle space.
// Returns vec3(min_dist_to_strand_axis, cell_max_height, cell_shade_jitter).
fn strand_layer(uv: vec2<f32>, h: f32, curl_amt: f32) -> vec3<f32> {
    let cell = floor(uv);
    let f = fract(uv);
    var best_d = 10.0;
    var best_len = 0.0;
    var best_var = 0.5;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let nb = cell + vec2<f32>(f32(dx), f32(dy));
            let rnd = hash22(nb);
            let rnd2 = hash22(nb + vec2<f32>(17.3, 41.9));
            // Per-tuft curved lean so spiky hair tufts bend organically as h increases.
            let ang = rnd2.x * 6.2831853;
            let lean = vec2<f32>(cos(ang), sin(ang)) * (curl_amt * h * h);
            let pt = vec2<f32>(f32(dx), f32(dy)) + vec2<f32>(0.16, 0.16) + rnd * 0.68 + lean;
            let diff = f - pt;
            let d = length(diff);
            if (d < best_d) {
                best_d = d;
                // Wide strand length distribution (0.34..1.05) gives spiky uneven hair silhouettes!
                best_len = 0.34 + 0.71 * pow(rnd2.y, 0.85);
                best_var = rnd.x;
            }
        }
    }
    return vec3<f32>(best_d, best_len, best_var);
}

fn fog_amount(world: vec3<f32>, dist: f32) -> f32 {
    if (camera.fog.x <= 0.0) {
        return 0.0;
    }
    let d_t = clamp((dist - camera.fog.y) / max(camera.fog.z - camera.fog.y, 1.0), 0.0, 1.0);
    let base = d_t * d_t * (3.0 - 2.0 * d_t) * camera.fog.x;
    let h_fade = clamp(exp(-max(world.z - camera.fog.w, 0.0) * 0.012), 0.25, 1.0);
    return clamp(base * h_fade, 0.0, 0.88);
}

fn sample_world_shadow(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (shadow.world_params.x <= 0.001) {
        return 1.0;
    }
    let wp = world + n * 0.04;
    let sc = shadow.world_view_proj * vec4<f32>(wp, 1.0);
    let ndc = sc.xyz / max(sc.w, 1e-4);
    let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (suv.x < 0.01 || suv.x > 0.99 || suv.y < 0.01 || suv.y > 0.99 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let lit = textureSampleCompareLevel(world_shadow_map, shadow_sampler, suv, ndc.z);
    return mix(1.0 - shadow.world_params.x * 0.62, 1.0, lit);
}

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    let layers = max(fur_u.params.w, 1.0);
    let h = (f32(inst) + 1.0) / layers;
    let fur_len = fur_u.params.x;
    let droop = fur_u.tip_droop.w;

    let n_len = length(v.normal);
    let n_world = select(vec3<f32>(0.0, 0.0, 1.0), v.normal / n_len, n_len > 1e-4);

    // Subtle per-follicle wind flutter & flight tremor so fuzzy hair feels alive without swimming.
    let t = camera.time.x;
    let phase = v.uv0.x * 23.0 + v.uv0.y * 17.0;
    let flutter = vec3<f32>(
        sin(t * 3.4 + phase),
        cos(t * 2.9 + phase * 1.3),
        sin(t * 4.1 - phase * 0.8) * 0.5,
    ) * (fur_len * 0.045 * h * h);

    // Extrude outward along skinned world normal + subtle quadratic droop toward -Z.
    let h_curve = pow(h, 0.92);
    let droop_vec = vec3<f32>(0.0, 0.0, -droop) * (h * h);
    let world = v.position + n_world * (fur_len * h_curve) + droop_vec + flutter;
    let dist_eye = length(camera.eye.xyz - world);

    var out: VertexOut;
    out.clip = camera.view_proj * vec4<f32>(world, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0;
    out.world = world;
    out.normal = n_world;
    out.fur_info = vec3<f32>(h, dist_eye, 1.0 / layers);
    return out;
}

struct FurFragOut {
    @location(0) color: vec4<f32>,
    @location(1) mat: vec4<f32>,
};

@fragment
fn fs_main(in: VertexOut) -> FurFragOut {
    let h = in.fur_info.x;
    let dist_eye = in.fur_info.y;
    let dist_fade = 1.0 - smoothstep(46.0, 72.0, dist_eye);
    if (dist_fade <= 0.005) {
        discard;
    }

    let density = max(fur_u.params.y, 6.0);
    let taper = clamp(fur_u.params.z, 0.7, 3.0);

    let view = normalize(camera.eye.xyz - in.world);
    let n = normalize(in.normal);
    let abs_ndv = abs(dot(n, view));

    // Sample base follicle albedo from the character atlas.
    let t0 = textureSample(tex0, samp0, in.uv0);
    // In installed-albedo PBR mode (`material.water2.y <= 0.001`), use `tex1` roughness/metallic
    // to grow fur strictly on fuzzy pelt zones (`roughness >= 0.76, metallic <= 0.20`), keeping
    // glossy eyes, teeth, mouths, claws, skin, and alpha cutouts 100% fur-free!
    if (material.water2.y <= 0.001 && material.params.x > 1u) {
        let t1 = textureSample(tex1, samp1, in.uv0);
        if (t0.a < 0.45 || t1.b > 0.20 || t1.a < 0.76) {
            discard;
        }
    }
    // Slight grazing-angle thickening bridges concentric shell steps cleanly around silhouettes.
    let graze_boost = 1.0 + (1.0 - smoothstep(0.05, 0.45, abs_ndv)) * 0.42;

    // 1. Primary spiky hair clumps (coarse Voronoi tufts tapering into sharp wispy spikes!)
    let uv_coarse = in.uv0 * (density * 0.56);
    let s1 = strand_layer(uv_coarse, h, 0.24);
    let h_norm1 = h / max(s1.y, 0.05);
    let rad1 = select(0.0, pow(max(1.0 - h_norm1, 0.0), taper * 0.62) * 0.48 * graze_boost, h_norm1 < 1.0);
    let aa1 = clamp(max(length(dpdx(uv_coarse)), length(dpdy(uv_coarse))) * 0.85, 0.025, 0.22);
    let cov1 = smoothstep(rad1 + aa1, rad1 - aa1, s1.x) * step(h_norm1, 1.0);

    // 2. Secondary fine fuzzy undercoat / wispy micro-hairs between major tufts!
    let uv_fine = in.uv0 * (density * 1.28) + vec2<f32>(7.13, 3.71);
    let s2 = strand_layer(uv_fine, h, 0.32);
    let h_norm2 = h / max(s2.y * 0.88, 0.05);
    let rad2 = select(0.0, pow(max(1.0 - h_norm2, 0.0), taper * 0.72) * 0.42 * graze_boost, h_norm2 < 1.0);
    let aa2 = clamp(max(length(dpdx(uv_fine)), length(dpdy(uv_fine))) * 0.85, 0.03, 0.24);
    let cov2 = smoothstep(rad2 + aa2, rad2 - aa2, s2.x) * step(h_norm2, 1.0);

    let cov = max(cov1, cov2 * 0.85);
    // Softly feather the very outermost tips so outer shell boundaries vanish cleanly.
    let tip_soft = 1.0 - smoothstep(0.86, 1.0, h) * 0.35;
    let alpha = cov * tip_soft * dist_fade;
    if (alpha <= 0.02) {
        discard;
    }

    // Velvety deep root-to-tip ambient occlusion + subtle per-tuft tonal richness.
    let strand_var = mix(s1.z, s2.z, select(0.0, 1.0, cov2 > cov1));
    let root_ao = mix(0.24, 1.0, pow(h, 0.76));
    let base_col = max(t0.rgb, vec3<f32>(0.022, 0.022, 0.028)) * (0.86 + 0.28 * strand_var);
    let tip_tint = fur_u.tip_droop.xyz;

    // Soft fur lighting: wrap-diffuse key sun + upper-right camera fill + backlit fuzzy rim!
    let sun_dir = normalize(fur_u.sun_info.xyz);
    let world_sh = sample_world_shadow(in.world, n);
    let ndl_sun = clamp((dot(n, sun_dir) + 0.42) / 1.42, 0.0, 1.0);
    let cam_r_raw = vec3<f32>(camera.view_proj[0].x, camera.view_proj[1].x, camera.view_proj[2].x);
    let cam_u_raw = vec3<f32>(camera.view_proj[0].y, camera.view_proj[1].y, camera.view_proj[2].y);
    let cam_r = cam_r_raw * inverseSqrt(max(dot(cam_r_raw, cam_r_raw), 1e-12));
    let cam_u = cam_u_raw * inverseSqrt(max(dot(cam_u_raw, cam_u_raw), 1e-12));
    let fill_dir = normalize(view + cam_u * 0.56 + cam_r * 0.38);
    let ndl_fill = clamp((dot(n, fill_dir) + 0.30) / 1.30, 0.0, 1.0);

    let sector_lit = max(in.color.rgb, vec3<f32>(0.30));
    let diffuse_lit = (0.30 + 0.56 * ndl_sun * world_sh + 0.30 * ndl_fill) * root_ao;

    // Iconic fuzzy backlit rim halo (Kajiya-Kay / Charlie scatter around outer hair tips!).
    let fres = pow(1.0 - abs_ndv, 2.15);
    let backlit = pow(clamp(dot(view, -sun_dir + n * 0.35), 0.0, 1.0), 2.5);
    let fuzzy_rim = tip_tint * ((fres * 0.52 + backlit * 0.32 * world_sh) * (0.28 + 0.72 * h));

    // Gentle hair sheen highlight across mid-to-outer strands.
    let h_key = normalize(sun_dir + view);
    let sheen = tip_tint * (pow(max(dot(n, h_key), 0.0), 18.0) * 0.22 * h * world_sh);

    var rgb = base_col * sector_lit * diffuse_lit + fuzzy_rim * sector_lit + sheen;
    let fog = fog_amount(in.world, dist_eye);
    rgb = mix(rgb, camera.fog_color.rgb, fog);
    return FurFragOut(vec4<f32>(rgb, alpha), vec4<f32>(0.0, 0.0, 0.96, alpha));
}
