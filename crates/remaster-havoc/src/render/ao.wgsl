// Screen-space ambient occlusion, contact shadows, 1-bounce SSGI,
// Experimental Hybrid RT Global Illumination (full lighting replacement with
// demodulated full-res albedo remodulation + flickering torch lights + 2-cascade
// world-space SH-L1 RT probes), Experimental RT Shadows (world-space surfel DDA +
// screen-space soft sun & local torch shadows), and Experimental RT Reflections
// (all-angle hybrid screen-space + world-space surfel ray-traced reflections).

struct AoUniform {
    view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // Exact infinite reverse-Z world-ray basis at d = 1:
    // world_pos(uv, d) = eye + (ray_tl + uv.x * ray_dx + uv.y * ray_dy) / d
    ray_tl: vec4<f32>,
    ray_dx: vec4<f32>,
    ray_dy: vec4<f32>,
    // xy: full screen size (px), zw: half-res target size (px)
    screen: vec4<f32>,
    // x: radius (world units), y: bias (world units), z: AO strength (0..1), w: fog fade end
    params: vec4<f32>,
    // xyz: unit vector TOWARD key sun light, w: contact shadow strength (0..1)
    sun_dir: vec4<f32>,
    // x: ssr strength (0..1), y: nearest water Z, z: 1 if water Z valid, w: elapsed time
    ssr: vec4<f32>,
    // x: rt_gi (0 or 1), y: temporal frame index (0..63), z: history valid (0 or 1), w: probe strength
    gi_cfg: vec4<f32>,
    // x: rt_shadows (0 or 1), y: rt_reflections (0 or 1), z: sky luminance (0..1), w: reserved
    rt_flags: vec4<f32>,
};

struct GiProbeUniform {
    c0_origin: vec4<f32>,
    c1_origin: vec4<f32>,
    c0_prev_burst: vec4<f32>,
    c1_prev_slice: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color_lights: vec4<f32>,
    sky_zenith_cell: vec4<f32>,
    sky_horizon_div: vec4<f32>,
};

struct RtSurfel {
    pos_radius: vec4<f32>,
    normal_emissive: vec4<f32>,
    albedo_baked: vec4<f32>,
};

struct RtPointLight {
    pos_near: vec4<f32>,
    color_far: vec4<f32>,
    box_lo: vec4<f32>,
    box_hi: vec4<f32>,
};

struct RainInfo {
    rect: vec4<f32>,
    params: vec4<f32>,
};

// Group 0 (`depth_layout` uses bindings 0, 1; `half_gbuf_layout` uses bindings 0, 2, 3, 4, 5, 6)
@group(0) @binding(0) var<uniform> ao: AoUniform;
@group(0) @binding(1) var scene_depth: texture_depth_multisampled_2d;
@group(0) @binding(2) var<uniform> rain_info: RainInfo;
@group(0) @binding(3) var rain_map: texture_2d<f32>;
@group(0) @binding(4) var half_depth: texture_2d<f32>;
@group(0) @binding(5) var half_normal: texture_2d<f32>;
@group(0) @binding(6) var half_mat: texture_2d<f32>;

// Group 1 auxiliary bindings:
// - `fs_ao_ssgi` / `fs_ssr`: binding 0 = half_color, binding 1 = linear_clamp, binding 2 = prev gi_hist
// - `fs_combined_composite`: binding 0 = ao_view, binding 1 = linear_clamp,
//   binding 2 = gi_view/hist, binding 3 = ssr_view, binding 4 = half_depth,
//   binding 5 = full-res opaque_resolved (for crisp demodulated RT-GI albedo remodulation)
@group(1) @binding(0) var aux_tex: texture_2d<f32>;
@group(1) @binding(1) var linear_clamp: sampler;
@group(1) @binding(2) var gi_tex: texture_2d<f32>;
@group(1) @binding(3) var ssr_tex: texture_2d<f32>;
@group(1) @binding(4) var comp_half_depth: texture_2d<f32>;
@group(1) @binding(5) var scene_opaque_tex: texture_2d<f32>;

// Group 2 (`gi_probes::sample_layout`, bound by `fs_ao_ssgi` and `fs_ssr`):
@group(2) @binding(0) var<uniform> gi_probe: GiProbeUniform;
@group(2) @binding(1) var gi_sh_r: texture_3d<f32>;
@group(2) @binding(2) var gi_sh_g: texture_3d<f32>;
@group(2) @binding(3) var gi_sh_b: texture_3d<f32>;
@group(2) @binding(4) var gi_meta: texture_3d<f32>;
@group(2) @binding(5) var gi_probe_samp: sampler;
@group(2) @binding(6) var<storage, read> rt_surfels: array<RtSurfel>;
@group(2) @binding(7) var<storage, read> rt_hash_buckets: array<vec2<u32>>;
@group(2) @binding(8) var<storage, read> rt_surfel_indices: array<u32>;
@group(2) @binding(9) var<storage, read> rt_point_lights: array<RtPointLight>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct HalfGbufOut {
    @location(0) normal: vec4<f32>,
    @location(1) depth: f32,
    @location(2) color: vec4<f32>,
    @location(3) mat: vec4<f32>,
};

struct AoSsgiOut {
    @location(0) ao: f32,
    @location(1) gi: vec4<f32>,
};

const RT_HASH_MASK: u32 = 16383u;

// Precomputed golden-angle hemisphere directions (cos*xy*r_mul, sin*xy*r_mul, z*r_mul, is_wide).
const SSAO_DIRS = array<vec4<f32>, 12>(
    vec4<f32>( 0.113618,  0.000000,  0.149329, 0.0),
    vec4<f32>(-0.290003,  0.265666,  0.516909, 1.0),
    vec4<f32>( 0.020633, -0.235106,  0.223438, 0.0),
    vec4<f32>( 0.497069,  0.648338,  0.773438, 1.0),
    vec4<f32>(-0.336811, -0.059577,  0.243003, 0.0),
    vec4<f32>( 0.998993, -0.635478,  0.841164, 1.0),
    vec4<f32>(-0.113700,  0.422959,  0.233743, 0.0),
    vec4<f32>(-0.698767, -1.345433,  0.809111, 1.0),
    vec4<f32>( 0.492795,  0.179968,  0.204057, 0.0),
    vec4<f32>(-1.678633,  0.692916,  0.706352, 1.0),
    vec4<f32>( 0.255109, -0.545153,  0.158175, 0.0),
    vec4<f32>( 0.623549,  1.987970,  0.547529, 1.0),
);

const SSGI_DIRS = array<vec4<f32>, 8>(
    vec4<f32>( 0.817210,  0.000000,  1.187358,  1.441406),
    vec4<f32>(-0.862710,  0.790313,  1.331708,  1.772656),
    vec4<f32>( 0.156344, -1.781457,  1.652862,  2.435156),
    vec4<f32>( 1.659165,  2.164086,  2.078774,  3.428906),
    vec4<f32>(-3.958651, -0.700229,  2.537397,  4.753906),
    vec4<f32>( 4.798892, -3.052663,  2.956685,  6.410156),
    vec4<f32>(-2.008589,  7.471858,  3.264589,  8.397656),
    vec4<f32>(-4.685765, -9.022151,  3.389063, 10.716406),
);

// Cosine-weighted hemisphere basis directions for fast 4-ray spatiotemporal Hybrid RT-GI tracing
const RTGI_DIRS = array<vec3<f32>, 4>(
    vec3<f32>( 0.560,  0.000,  0.828),
    vec3<f32>(-0.240,  0.710,  0.662),
    vec3<f32>(-0.665, -0.455,  0.592),
    vec3<f32>( 0.425, -0.765,  0.484),
);

fn decode_half_color(e: vec3<f32>) -> vec3<f32> {
    return e / max(vec3<f32>(1.0) - e, vec3<f32>(0.05));
}

fn wrap_probe(v: i32, size: i32) -> i32 {
    return ((v % size) + size) % size;
}

fn rt_hash_cell(c: vec3<i32>) -> u32 {
    let ux = bitcast<u32>(c.x) * 73856093u;
    let uy = bitcast<u32>(c.y) * 19349663u;
    let uz = bitcast<u32>(c.z) * 83492791u;
    return (ux ^ uy ^ uz) & RT_HASH_MASK;
}

struct GiSh {
    r: vec4<f32>,
    g: vec4<f32>,
    b: vec4<f32>,
    /// `x`: cascade edge fade/weight, `y`: probe sky openness (`0` = enclosed cave, `1` = open sky)
    info: vec2<f32>,
};

// Evaluates directional L1 SH diffuse radiance (`E(dir) / pi`) from pre-fetched probe coefficients in 3 dot products!
fn eval_sh_dir(sh: GiSh, dir: vec3<f32>) -> vec3<f32> {
    let r = max(sh.r.x * 0.282095 + dot(sh.r.yzw, dir) * 0.325735, 0.0);
    let g = max(sh.g.x * 0.282095 + dot(sh.g.yzw, dir) * 0.325735, 0.0);
    let b = max(sh.b.x * 0.282095 + dot(sh.b.yzw, dir) * 0.325735, 0.0);
    return vec3<f32>(r, g, b);
}

// Gathers a single toroidal SH-L1 irradiance cascade ONCE per pixel using 2x2x2 trilinear
// interpolation with normal-offset bias, inside-wall validity rejection, front-hemisphere
// weighting, and Chebychev radial visibility to eliminate cave/wall light leaks.
fn gather_gi_cascade(
    cascade: i32,
    origin_f: vec3<f32>,
    spacing: f32,
    p: vec3<f32>,
    n: vec3<f32>,
    view: vec3<f32>,
) -> GiSh {
    let empty = GiSh(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec2<f32>(0.0, 1.0));
    let origin = vec3<i32>(origin_f);
    let biased = p + n * (spacing * 0.42) + view * (spacing * 0.10);
    let rel = biased / spacing - origin_f - vec3<f32>(0.5);
    if (any(rel < vec3<f32>(0.0)) || any(rel > vec3<f32>(15.0, 15.0, 7.0))) {
        return empty;
    }
    let base = vec3<i32>(floor(rel));
    let f = clamp(rel - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
    let z_off = cascade * 8;

    var acc_r = vec4<f32>(0.0);
    var acc_g = vec4<f32>(0.0);
    var acc_b = vec4<f32>(0.0);
    var acc_sky = 0.0;
    var w_sum = 0.0;

    for (var dz = 0; dz <= 1; dz = dz + 1) {
        let wz = select(1.0 - f.z, f.z, dz == 1);
        for (var dy = 0; dy <= 1; dy = dy + 1) {
            let wy = select(1.0 - f.y, f.y, dy == 1);
            for (var dx = 0; dx <= 1; dx = dx + 1) {
                let wx = select(1.0 - f.x, f.x, dx == 1);
                let gc = origin + clamp(base + vec3<i32>(dx, dy, dz), vec3<i32>(0), vec3<i32>(15, 15, 7));
                let tc = vec3<i32>(wrap_probe(gc.x, 16), wrap_probe(gc.y, 16), wrap_probe(gc.z, 8) + z_off);
                let pmeta = textureLoad(gi_meta, tc, 0);
                let valid = pmeta.w;
                if (valid < 0.05) {
                    continue;
                }
                let probe_pos = (vec3<f32>(gc) + vec3<f32>(0.5)) * spacing;
                let to_probe = probe_pos - p;
                let dist = length(to_probe);
                let dir_to_p = to_probe / max(dist, 1e-4);
                let front = max(dot(dir_to_p, n) * 0.5 + 0.5, 0.0);
                var w = wx * wy * wz * valid * (front * front + 0.04);

                let mean_d = pmeta.x;
                if (dist > mean_d) {
                    let variance = max(abs(pmeta.y - mean_d * mean_d), 0.15);
                    let diff = dist - mean_d;
                    let cheb = variance / (variance + diff * diff);
                    w *= max(cheb * cheb * cheb, 0.04);
                }
                if (w <= 1e-5) {
                    continue;
                }
                acc_r += textureLoad(gi_sh_r, tc, 0) * w;
                acc_g += textureLoad(gi_sh_g, tc, 0) * w;
                acc_b += textureLoad(gi_sh_b, tc, 0) * w;
                acc_sky += pmeta.z * w;
                w_sum += w;
            }
        }
    }
    if (w_sum <= 1e-4) {
        return empty;
    }
    let inv_w = 1.0 / w_sum;
    let edge_xy = min(min(rel.x, 15.0 - rel.x), min(rel.y, 15.0 - rel.y));
    let edge_z = min(rel.z, 7.0 - rel.z);
    // Wide 3-cell (~10.5u) Cascade 0 edge feather ensures 3.5u toroidal scrolls glide
    // smoothly into Cascade 1 instead of stepping visibly across walls 25u ahead.
    let fade = smoothstep(0.0, select(3.0, 1.8, cascade == 1), min(edge_xy, edge_z));
    return GiSh(acc_r * inv_w, acc_g * inv_w, acc_b * inv_w, vec2<f32>(fade, acc_sky * inv_w));
}

// Fetches the 2-cascade World-Space SH-L1 RT Probe Clipmap ONCE per pixel.
fn eval_gi_sh(p: vec3<f32>, n: vec3<f32>, view: vec3<f32>) -> GiSh {
    let c0 = gather_gi_cascade(0, gi_probe.c0_origin.xyz, gi_probe.c0_origin.w, p, n, view);
    if (c0.info.x > 0.98) {
        return c0;
    }
    let c1 = gather_gi_cascade(1, gi_probe.c1_origin.xyz, gi_probe.c1_origin.w, p, n, view);
    let t = c0.info.x;
    return GiSh(
        mix(c1.r * c1.info.x, c0.r, t),
        mix(c1.g * c1.info.x, c0.g, t),
        mix(c1.b * c1.info.x, c0.b, t),
        vec2<f32>(max(t, c1.info.x), mix(c1.info.y, c0.info.y, t)),
    );
}

// Fast single-probe directional sample for off-screen reflection fallback.
fn sample_gi_probe_fast(p: vec3<f32>, n: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let spacing = gi_probe.c0_origin.w;
    let origin = vec3<i32>(gi_probe.c0_origin.xyz);
    let rel = (p + n * (spacing * 0.45)) / spacing - gi_probe.c0_origin.xyz - vec3<f32>(0.5);
    var cascade = 0;
    var gc = origin + clamp(vec3<i32>(round(rel)), vec3<i32>(0), vec3<i32>(15, 15, 7));
    if (any(rel < vec3<f32>(0.0)) || any(rel > vec3<f32>(15.0, 15.0, 7.0))) {
        let sp1 = gi_probe.c1_origin.w;
        let orig1 = vec3<i32>(gi_probe.c1_origin.xyz);
        let rel1 = (p + n * (sp1 * 0.45)) / sp1 - gi_probe.c1_origin.xyz - vec3<f32>(0.5);
        if (any(rel1 < vec3<f32>(0.0)) || any(rel1 > vec3<f32>(15.0, 15.0, 7.0))) {
            return vec3<f32>(0.0);
        }
        cascade = 1;
        gc = orig1 + clamp(vec3<i32>(round(rel1)), vec3<i32>(0), vec3<i32>(15, 15, 7));
    }
    let tc = vec3<i32>(wrap_probe(gc.x, 16), wrap_probe(gc.y, 16), wrap_probe(gc.z, 8) + cascade * 8);
    let pmeta = textureLoad(gi_meta, tc, 0);
    if (pmeta.w < 0.08) {
        return vec3<f32>(0.0);
    }
    let sr = textureLoad(gi_sh_r, tc, 0);
    let sg = textureLoad(gi_sh_g, tc, 0);
    let sb = textureLoad(gi_sh_b, tc, 0);
    let r = max(sr.x * 0.282095 + dot(sr.yzw, dir) * 0.325735, 0.0);
    let g = max(sg.x * 0.282095 + dot(sg.yzw, dir) * 0.325735, 0.0);
    let b = max(sb.x * 0.282095 + dot(sb.yzw, dir) * 0.325735, 0.0);
    return vec3<f32>(r, g, b) * pmeta.w;
}

// Soft world-space spatial-hash surfel shadow ray traversal (`0.0` = occluded, `1.0` = clear).
// Uses radial penumbra falloff across each surfel disc & smooth distance fade so shadows never
// show hard 2u disc or spatial-hash cell cutoffs!
fn trace_surfel_shadow(orig: vec3<f32>, surf_n: vec3<f32>, dir: vec3<f32>, max_t: f32) -> f32 {
    let cell_sz = max(gi_probe.sky_zenith_cell.w, 1.0);
    let step_ts = array<f32, 10>(1.2, 3.6, 6.4, 9.6, 13.0, 16.6, 20.4, 24.4, 28.6, 33.0);
    var prev_hc = vec3<i32>(999999, 999999, 999999);
    var vis = 1.0;

    for (var s = 0u; s < 10u; s = s + 1u) {
        let st = step_ts[s];
        if (st > max_t + cell_sz * 0.5) {
            break;
        }
        let sample_p = orig + dir * min(st, max_t);
        let hc = vec3<i32>(floor(sample_p / cell_sz));
        if (all(hc == prev_hc)) {
            continue;
        }
        prev_hc = hc;

        let b = rt_hash_buckets[rt_hash_cell(hc)];
        let start = b.x;
        let cnt = min(b.y, 10u);
        for (var k = 0u; k < cnt; k = k + 1u) {
            let sf = rt_surfels[rt_surfel_indices[start + k]];
            let sn = sf.normal_emissive.xyz;
            let denom = dot(dir, sn);
            if (abs(denom) < 0.08) {
                continue;
            }
            let thit = dot(sf.pos_radius.xyz - orig, sn) / denom;
            if (thit <= 0.45 || thit >= max_t) {
                continue;
            }
            // Prevent curved-wall self-shadowing from coplanar surfels right next to origin
            if (thit < 1.50 && abs(dot(sn, surf_n)) > 0.78) {
                continue;
            }
            let off = (orig + dir * thit) - sf.pos_radius.xyz;
            let rad = sf.pos_radius.w * 1.15;
            let d2 = dot(off, off);
            if (d2 < rad * rad) {
                let radial = smoothstep(rad, rad * 0.38, sqrt(d2));
                let end_fade = 1.0 - smoothstep(max_t * 0.72, max_t, thit);
                vis = min(vis, 1.0 - radial * end_fade);
                if (vis < 0.04) {
                    return 0.0;
                }
            }
        }
    }
    return vis;
}

// Smooth trilinear directional reflection radiance from the 2-cascade RT SH-L1 probe field
// plus open-sky dome and nearby point-light specular reflections (ZERO surfel squares/circles!).
fn eval_smooth_env_reflection(p: vec3<f32>, refl_n: vec3<f32>, view: vec3<f32>, refl: vec3<f32>) -> vec3<f32> {
    let sh = eval_gi_sh(p, refl_n, view);
    let probe_lin = eval_sh_dir(sh, refl) * (1.28 * ao.gi_cfg.w);
    // Bridge linear probe irradiance smoothly into gamma-space SSR luminance
    let probe_col = pow(max(probe_lin, vec3<f32>(0.0)), vec3<f32>(0.82)) * 1.05;
    let sky_luma = ao.rt_flags.z;
    let up_t = clamp(refl.z * 0.5 + 0.5, 0.0, 1.0);
    let sky_r = mix(gi_probe.sky_horizon_div.rgb * 0.85, gi_probe.sky_zenith_cell.rgb * 1.15, up_t * up_t)
        * smoothstep(0.08, 0.28, sky_luma) * smoothstep(-0.05, 0.35, refl.z) * smoothstep(0.22, 0.65, sh.info.y);
    var col = max(probe_col, sky_r);

    // Add smooth glossy specular glints from nearby candles/torches/point lights along `refl`
    let n_lights = min(u32(gi_probe.sun_color_lights.w), 64u);
    var lspec = vec3<f32>(0.0);
    for (var li = 0u; li < n_lights; li = li + 1u) {
        let pl = rt_point_lights[li];
        if (any(p < pl.box_lo.xyz) || any(p > pl.box_hi.xyz)) {
            continue;
        }
        let to_l = pl.pos_near.xyz - p;
        let d2 = dot(to_l, to_l);
        let far = pl.color_far.w;
        if (d2 >= far * far || d2 < 0.04) {
            continue;
        }
        let d = sqrt(d2);
        let ldir = to_l / d;
        let align = max(dot(refl, ldir), 0.0);
        if (align <= 0.72) {
            continue;
        }
        let t = clamp((d - pl.pos_near.w) / max(far - pl.pos_near.w, 0.25), 0.0, 1.0);
        let att = (1.0 - t) * (1.0 - t);
        let lobe = pow(align, 28.0);
        lspec += pl.color_far.rgb * (lobe * att * 0.85);
    }
    col += lspec / (vec3<f32>(1.0) + lspec * 0.65);
    return col;
}

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> VsOut {
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn depth_at(px: vec2<i32>) -> f32 {
    let max_px = vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1);
    let c = clamp(px, vec2<i32>(0, 0), max_px);
    return textureLoad(scene_depth, c, 0);
}

fn half_depth_at(hpx: vec2<i32>) -> f32 {
    let max_px = vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1);
    let c = clamp(hpx, vec2<i32>(0, 0), max_px);
    return textureLoad(half_depth, c, 0).r;
}

fn half_depth_uv(uv: vec2<f32>) -> f32 {
    return half_depth_at(vec2<i32>(uv * ao.screen.zw));
}

fn world_ray(uv: vec2<f32>) -> vec3<f32> {
    return ao.ray_tl.xyz + uv.x * ao.ray_dx.xyz + uv.y * ao.ray_dy.xyz;
}

fn world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    return ao.eye.xyz + world_ray(uv) / depth;
}

fn reconstruct_normal(px: vec2<i32>, p: vec3<f32>, d: f32) -> vec3<f32> {
    let step = 2;
    let px_l = px - vec2<i32>(step, 0);
    let px_r = px + vec2<i32>(step, 0);
    let px_u = px - vec2<i32>(0, step);
    let px_d = px + vec2<i32>(0, step);
    let dl = depth_at(px_l);
    let dr = depth_at(px_r);
    let du = depth_at(px_u);
    let dd = depth_at(px_d);

    let inv = 1.0 / ao.screen.xy;
    var dx = vec3<f32>(1.0, 0.0, 0.0);
    if (abs(dr - d) < abs(dl - d) && dr > 0.0) {
        dx = world_pos((vec2<f32>(px_r) + 0.5) * inv, dr) - p;
    } else if (dl > 0.0) {
        dx = p - world_pos((vec2<f32>(px_l) + 0.5) * inv, dl);
    }

    var dy = vec3<f32>(0.0, 0.0, 1.0);
    if (abs(dd - d) < abs(du - d) && dd > 0.0) {
        dy = world_pos((vec2<f32>(px_d) + 0.5) * inv, dd) - p;
    } else if (du > 0.0) {
        dy = p - world_pos((vec2<f32>(px_u) + 0.5) * inv, du);
    }

    var n = cross(dx, dy);
    let len = length(n);
    if (len < 1e-6) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    n = n / len;
    if (dot(n, ao.eye.xyz - p) < 0.0) {
        n = -n;
    }
    return n;
}

fn ign(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn load_half_normal(hpx: vec2<i32>) -> vec3<f32> {
    return normalize(textureLoad(half_normal, hpx, 0).xyz * 2.0 - vec3<f32>(1.0));
}

// Fast near-field screen-space shadow raymarch (catches character limbs, grass, crates, and pillars).
fn trace_ss_shadow(
    offset_eye: vec3<f32>,
    p_clip: vec4<f32>,
    vp_n: vec4<f32>,
    n: vec3<f32>,
    ray_dir: vec3<f32>,
    max_len: f32,
    steps: u32,
    jitter: f32,
) -> f32 {
    let step_len = max_len / f32(steps);
    let bias_n = 0.045 + length(offset_eye) * 0.0022;
    let origin_off = offset_eye + n * bias_n;
    let orig_clip = p_clip + vp_n * bias_n;
    let dir_clip = ao.view_proj * vec4<f32>(ray_dir, 0.0);
    var occ = 0.0;
    for (var s = 0u; s < steps; s = s + 1u) {
        let march_d = (f32(s) + 0.22 + jitter * 0.78) * step_len;
        let clip = orig_clip + dir_clip * march_d;
        if (clip.w <= 0.0) {
            break;
        }
        let inv_w = 1.0 / clip.w;
        let ndc_z = clip.z * inv_w;
        let suv = vec2<f32>(clip.x * inv_w * 0.5 + 0.5, 0.5 - clip.y * inv_w * 0.5);
        if (any(suv < vec2<f32>(0.004)) || any(suv > vec2<f32>(0.996))) {
            break;
        }
        let sd = half_depth_uv(suv);
        if (sd <= 0.0) {
            continue;
        }
        if (sd > ndc_z) {
            let ray_dist = length(origin_off + ray_dir * march_d);
            let occ_dist = length(world_ray(suv)) / sd;
            let thick = ray_dist - occ_dist;
            let max_thick = 0.55 + march_d * 0.14;
            if (thick > 0.025 && thick < max_thick) {
                let edge_m = min(min(suv.x, 1.0 - suv.x), min(suv.y, 1.0 - suv.y));
                let edge_w = smoothstep(0.004, 0.060, edge_m);
                let dist_w = 1.0 - smoothstep(max_len * 0.52, max_len, march_d);
                let thick_w = smoothstep(0.025, 0.09, thick) * (1.0 - smoothstep(max_thick * 0.52, max_thick, thick));
                occ = max(occ, dist_w * thick_w * edge_w);
                if (occ > 0.95) {
                    return 0.0;
                }
            }
        }
    }
    return 1.0 - occ;
}

// ---- Pass 0: Shared Half-Res World Normal + Depth + L2-Hot Color + Mat Pre-Pass --
@fragment
fn fs_half_gbuf(in: VsOut) -> HalfGbufOut {
    let hpx = vec2<i32>(in.clip.xy);
    let full_px = min(hpx * 2, vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1));
    let src_col = max(textureSampleLevel(aux_tex, linear_clamp, in.uv, 0.0).rgb, vec3<f32>(0.0));
    let enc_col = src_col / (vec3<f32>(1.0) + src_col);
    let d = depth_at(full_px);
    if (d <= 0.0) {
        return HalfGbufOut(vec4<f32>(0.5, 0.5, 1.0, 0.0), 0.0, vec4<f32>(enc_col, 1.0), vec4<f32>(0.0));
    }
    let src_mat = textureLoad(gi_tex, full_px, 0);
    let uv_c = (vec2<f32>(full_px) + 0.5) / ao.screen.xy;
    let p = world_pos(uv_c, d);
    let n = reconstruct_normal(full_px, p, d);
    return HalfGbufOut(vec4<f32>(n * 0.5 + vec3<f32>(0.5), 1.0), d, vec4<f32>(enc_col, 1.0), src_mat);
}

// ---- Pass 1: Fused Half-Res SSAO + Contact/RT Shadows + SSGI / Full RT-GI -
@fragment
fn fs_ao_ssgi(in: VsOut) -> AoSsgiOut {
    let hpx = vec2<i32>(in.clip.xy);
    let d = textureLoad(half_depth, hpx, 0).r;
    if (d <= 0.0) {
        return AoSsgiOut(1.0, vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }

    let full_px = min(hpx * 2, vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1));
    let ray = world_ray((vec2<f32>(full_px) + 0.5) / ao.screen.xy);
    let offset_eye = ray / d;
    let p = ao.eye.xyz + offset_eye;
    let dist_eye = length(offset_eye);
    let dist_fade = 1.0 - smoothstep(ao.params.w * 0.45, ao.params.w, dist_eye);
    if (dist_fade <= 0.01) {
        return AoSsgiOut(1.0, vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }

    let n = load_half_normal(hpx);
    let up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);

    let base_radius = ao.params.x * clamp(0.55 + dist_eye * 0.03, 0.55, 2.2);
    let base_bias = ao.params.y * clamp(0.6 + dist_eye * 0.025, 0.6, 2.5);
    let jitter = ign(floor(in.clip.xy));
    let rot = jitter * 6.2831853;
    let cr = cos(rot);
    let sr = sin(rot);

    // Pre-project & rotate tangent basis ONCE for both SSAO (12 taps) and SSGI (8 taps).
    let p_clip = ao.view_proj * vec4<f32>(p, 1.0);
    let vp_t = ao.view_proj * vec4<f32>(t, 0.0);
    let vp_b = ao.view_proj * vec4<f32>(b, 0.0);
    let vp_n = ao.view_proj * vec4<f32>(n, 0.0);
    let rvp_t = vp_t * cr + vp_b * sr;
    let rvp_b = vp_b * cr - vp_t * sr;

    // 1. Two-scale 12-tap hemisphere SSAO
    var occ = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let dir = SSAO_DIRS[i];
        let wide = dir.w > 0.5;
        let radius = select(base_radius * 0.65, base_radius * 2.25, wide);
        let bias = select(base_bias, base_bias * 1.8, wide);
        let clip = p_clip + (rvp_t * dir.x + rvp_b * dir.y + vp_n * dir.z) * base_radius;
        if (clip.w <= 0.0) {
            continue;
        }
        let inv_w = 1.0 / clip.w;
        let suv = vec2<f32>(clip.x * inv_w * 0.5 + 0.5, 0.5 - clip.y * inv_w * 0.5);
        if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) {
            continue;
        }
        let sd = half_depth_uv(suv);
        if (sd <= 0.0) {
            continue;
        }
        let occluder = world_pos(suv, sd);
        let v = occluder - p;
        let v2 = dot(v, v);
        let max_r = radius * 1.45;
        if (v2 > bias * bias && v2 < max_r * max_r) {
            let vdn = dot(v, n);
            if (vdn > 0.0 && vdn * vdn > 0.0196 * v2) {
                let vlen = sqrt(v2);
                let vn = vdn / vlen;
                let range = 1.0 - smoothstep(radius * 0.35, max_r, vlen);
                let scale_w = select(1.15, 0.85, wide);
                occ += clamp((vn - 0.14) / 0.86, 0.0, 1.0) * range * scale_w;
            }
        }
    }
    let ao_vis = 1.0 - clamp(occ * (2.45 / 12.0), 0.0, 1.0) * dist_fade;

    let rt_gi_on = ao.gi_cfg.x > 0.5;
    let rt_shadows_on = ao.rt_flags.x > 0.5;
    let sun_l = ao.sun_dir.xyz;
    let ndl_sun = dot(n, sun_l);
    let frame_phase = ao.gi_cfg.y;
    let st_jitter = ign(floor(in.clip.xy) + vec2<f32>(frame_phase * 5.588238, frame_phase * 3.713191));
    let st_jitter2 = ign(floor(in.clip.xy) + vec2<f32>(frame_phase * 9.13721 + 17.3, frame_phase * 6.41893 + 5.7));

    // 2. Contact Shadows (standard mode) OR Full Ray-Traced Soft Sun & Local Torch Shadows (`rt_shadows_on`)
    var ao_out = ao_vis;
    var rt_shadow_vis = 1.0;

    if (rt_shadows_on) {
        let sky_luma = ao.rt_flags.z;
        let outdoor_sun = smoothstep(0.05, 0.22, sky_luma);
        if (outdoor_sun > 0.01 && ndl_sun > 0.03 && dist_eye < 75.0) {
            let sh_fade = (1.0 - smoothstep(50.0, 75.0, dist_eye)) * smoothstep(0.03, 0.16, ndl_sun) * outdoor_sun;
            // Spatiotemporally rotated soft-sun cone (`~2.0°` angular radius -> natural soft penumbra!)
            let ang = st_jitter * 6.2831853;
            let rad_c = sqrt(st_jitter2) * 0.036;
            let s_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(sun_l.z) > 0.92);
            let s_t = normalize(cross(s_up, sun_l));
            let s_b = cross(sun_l, s_t);
            let j_sun = normalize(sun_l + (s_t * cos(ang) + s_b * sin(ang)) * rad_c);

            // Near-field 14-step soft-cone screen-space contact shadow (characters, props, foliage, ledges)
            // paired with crisp full-geometry `world_shadow_map` in `level.wgsl` (zero coarse surfel polka dots!).
            let ss_max = clamp(2.4 + dist_eye * 0.09, 2.4, 6.2);
            let sun_vis = trace_ss_shadow(offset_eye, p_clip, vp_n, n, j_sun, ss_max, 14u, st_jitter);
            rt_shadow_vis = mix(1.0, sun_vis, sh_fade);
        }
    } else {
        // Standard lightweight 8-step screen-space contact shadows
        var contact_occ = 0.0;
        let cs_strength = ao.sun_dir.w;
        if (cs_strength > 0.01 && dist_eye < 36.0 && ndl_sun > 0.08) {
            let cs_fade = (1.0 - smoothstep(22.0, 36.0, dist_eye)) * smoothstep(0.08, 0.28, ndl_sun);
            let max_len = clamp(0.85 + dist_eye * 0.016, 0.85, 1.65);
            let vis = trace_ss_shadow(offset_eye, p_clip, vp_n, n, sun_l, max_len, 8u, jitter);
            contact_occ = (1.0 - vis) * cs_strength * cs_fade;
        }
        ao_out = clamp(ao_vis * (1.0 - contact_occ * 0.45), 0.0, 1.0);
    }

    // 2b. Evaluate real-time local torch / flame / point-light direct irradiance & local RT shadow
    var torch_direct = vec3<f32>(0.0);
    if (rt_gi_on || rt_shadows_on) {
        let n_lights = min(u32(gi_probe.sun_color_lights.w), 64u);
        var total_l_score = 0.0;
        var best_l_score = 0.0;
        var best_l_dir = vec3<f32>(0.0, 0.0, 1.0);
        var best_l_dist = 0.0;
        var best_l_cubemap_w = 0.0;
        for (var li = 0u; li < n_lights; li = li + 1u) {
            let pl = rt_point_lights[li];
            if (any(p < pl.box_lo.xyz) || any(p > pl.box_hi.xyz)) {
                continue;
            }
            let to_l = pl.pos_near.xyz - p;
            let d2 = dot(to_l, to_l);
            let far = pl.color_far.w;
            if (d2 >= far * far || d2 < 1e-4) {
                continue;
            }
            let ld = sqrt(d2);
            let ldir = to_l / ld;
            let ndl = max(dot(n, ldir), 0.0);
            if (ndl <= 0.01) {
                continue;
            }
            let near = pl.pos_near.w;
            let lt = clamp((ld - near) / max(far - near, 0.25), 0.0, 1.0);
            let att = (1.0 - lt) * (1.0 - lt);
            let is_flame = pl.box_lo.w > 0.5;
            let cubemap_w = clamp(pl.box_hi.w, 0.0, 1.0);
            let contrib = pl.color_far.rgb * (ndl * att * select(1.10, 1.45, is_flame));
            // Only add direct irradiance here for volumetric flame/torch emitters (`box_lo.w > 0.5`);
            // static `level_lights` and transient lights are ALREADY directly shaded in `level.wgsl`!
            if (is_flame) {
                torch_direct += contrib;
            }
            let sc = max(contrib.r, max(contrib.g, contrib.b));
            total_l_score += sc;
            if (sc > best_l_score) {
                best_l_score = sc;
                best_l_dir = ldir;
                best_l_dist = ld;
                best_l_cubemap_w = cubemap_w;
            }
        }
        torch_direct = torch_direct / (vec3<f32>(1.0) + torch_direct * 0.55);
        // Trace real-time soft shadow toward the strongest unshadowed local light/torch!
        // Smoothly hand off via `(1.0 - best_l_cubemap_w)` as `LightPass` fades a light
        // into/out of a 360° cubemap slot so there is zero double-shadowing and zero pop!
        let dominance = smoothstep(0.42, 0.86, best_l_score / max(total_l_score, 1e-4));
        let rt_handoff = 1.0 - best_l_cubemap_w;
        if (rt_shadows_on && rt_handoff > 0.01 && dominance > 0.02 && best_l_score > 0.03 && best_l_dist > 0.8 && dist_eye < 58.0) {
            let lang = st_jitter2 * 6.2831853;
            let lrad = sqrt(st_jitter) * 0.042;
            let l_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(best_l_dir.z) > 0.92);
            let l_t = normalize(cross(l_up, best_l_dir));
            let l_b = cross(best_l_dir, l_t);
            let j_ldir = normalize(best_l_dir + (l_t * cos(lang) + l_b * sin(lang)) * lrad);

            let local_vis = trace_ss_shadow(offset_eye, p_clip, vp_n, n, j_ldir, min(best_l_dist - 0.30, 5.8), 12u, st_jitter2);
            let local_w = smoothstep(0.03, 0.18, best_l_score) * dominance * rt_handoff * (1.0 - smoothstep(40.0, 58.0, dist_eye));
            torch_direct *= mix(1.0, local_vis, 0.80 * dominance * rt_handoff);
            rt_shadow_vis = min(rt_shadow_vis, mix(1.0, local_vis, local_w * 0.78));
        }
    }

    // 3. Diffuse Global Illumination:
    //    - RT Global Illumination (`rt_gi_on`): Full demodulated real-time ray-traced irradiance
    //      (4-ray screen-space multi-bounce + 2-cascade world-space SH-L1 RT probes + live flickering
    //      torch/flame lights). Albedo is remodulated at full native resolution in `fs_combined_composite`!
    //    - Standard mode (`!rt_gi_on`): existing 8-tap 1-bounce SSGI (unchanged).
    var gi_packed = vec3<f32>(0.0);
    let gi_fade = 1.0 - smoothstep(select(46.0, 75.0, rt_gi_on), select(86.0, 125.0, rt_gi_on), dist_eye);
    if (gi_fade > 0.01) {
        let dist_scale = clamp(0.65 + dist_eye * 0.024, 0.65, 1.85);
        if (rt_gi_on) {
            let view = -offset_eye / max(dist_eye, 1e-4);
            // Gather world SH-L1 probe field ONCE per pixel
            let sh = eval_gi_sh(p, n, view);

            // Deepen crevice/cave occlusion cleanly so RT-GI dominates ambient fill
            let sky_occ = mix(0.72, 0.98, smoothstep(0.05, 0.58, sh.info.y));
            ao_out = clamp(pow(ao_out, 1.18) * sky_occ, 0.0, 1.0);

            let st_rot = st_jitter * 6.2831853;
            let scr = cos(st_rot);
            let ssr = sin(st_rot);
            let rt_t = t * scr + b * ssr;
            let rt_b = b * scr - t * ssr;
            let orig_p = p + n * (0.06 + dist_eye * 0.0025);
            let orig_clip = ao.view_proj * vec4<f32>(orig_p, 1.0);
            let step_dists = array<f32, 4>(0.65, 1.85, 4.40, 9.80);

            var rt_acc = vec3<f32>(0.0);
            for (var r = 0u; r < 4u; r = r + 1u) {
                let ld = RTGI_DIRS[r];
                let ray_dir = normalize(rt_t * ld.x + rt_b * ld.y + n * ld.z);
                let ray_clip = ao.view_proj * vec4<f32>(ray_dir, 0.0);

                var hit_rad = vec3<f32>(0.0);
                var hit_found = false;
                let step_jit = 0.72 + 0.56 * fract(st_jitter + f32(r) * 0.371);

                for (var s = 0u; s < 4u; s = s + 1u) {
                    let march_t = step_dists[s] * dist_scale * step_jit;
                    let clip = orig_clip + ray_clip * march_t;
                    if (clip.w <= 0.0) {
                        break;
                    }
                    let inv_w = 1.0 / clip.w;
                    let ndc_z = clip.z * inv_w;
                    let suv = vec2<f32>(clip.x * inv_w * 0.5 + 0.5, 0.5 - clip.y * inv_w * 0.5);
                    if (any(suv < vec2<f32>(0.006)) || any(suv > vec2<f32>(0.994))) {
                        break;
                    }
                    let sd = half_depth_uv(suv);
                    if (sd <= 0.0) {
                        continue;
                    }
                    if (sd > ndc_z) {
                        let ray_dist = length(offset_eye + n * (0.06 + dist_eye * 0.0025) + ray_dir * march_t);
                        let occ_dist = length(world_ray(suv)) / sd;
                        let thick = ray_dist - occ_dist;
                        let max_thick = 0.65 + march_t * 0.18;
                        if (thick > 0.02 && thick < max_thick) {
                            let shpx = clamp(vec2<i32>(suv * ao.screen.zw), vec2<i32>(0), vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1));
                            let hit_n = load_half_normal(shpx);
                            if (dot(hit_n, -ray_dir) > -0.15) {
                                let raw_rad = decode_half_color(textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).rgb);
                                // Energy-conserving multi-bounce feedback (strictly linear)
                                let prev_irrad = textureSampleLevel(gi_tex, linear_clamp, suv, 0.0).rgb * (2.4 * 0.24 * ao.gi_cfg.z);
                                let hit_albedo = clamp(raw_rad / max(max(raw_rad.r, max(raw_rad.g, raw_rad.b)), 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
                                let tot_rad = raw_rad + hit_albedo * prev_irrad;
                                let safe_rad = tot_rad / (vec3<f32>(1.0) + max(tot_rad - vec3<f32>(1.25), vec3<f32>(0.0)) * 0.75);
                                hit_rad = safe_rad / (1.0 + march_t * 0.065);
                                hit_found = true;
                                break;
                            }
                        }
                    }
                }

                if (!hit_found) {
                    // World-space RT probe clipmap directional SH-L1 fallback in 3 dot products!
                    hit_rad = eval_sh_dir(sh, ray_dir) * (1.28 * ao.gi_cfg.w);
                }
                rt_acc += hit_rad;
            }

            // Pure demodulated HDR irradiance (indirect bounce + world probes + live flickering torches!).
            // Gently restrain outdoor sky-lit bounce (`sky_luma > 0.08`) so bright sunlit meadows (`Wood_10`)
            // stay crisp and balanced without overexposing while caves & night arenas keep full bounce.
            let outdoor_gi_scale = mix(1.0, 0.72, smoothstep(0.08, 0.30, ao.rt_flags.z));
            let probe_amb = eval_sh_dir(sh, n) * (0.64 * ao.gi_cfg.w * (0.38 + 0.62 * ao_vis));
            let raw_irrad = ((rt_acc * (1.18 / 4.0)) + probe_amb + torch_direct) * (gi_fade * outdoor_gi_scale);
            let safe_irrad = raw_irrad / (vec3<f32>(1.0) + raw_irrad * 0.48);
            // Pack linear 0..2.4 irradiance cleanly into Rgba8Unorm (unpacked * 2.4 at full-res composite)
            gi_packed = clamp(safe_irrad * (1.0 / 2.4), vec3<f32>(0.0), vec3<f32>(1.0));
        } else {
            let self_col = decode_half_color(textureSampleLevel(aux_tex, linear_clamp, in.uv, 0.0).rgb);
            let self_luma = dot(self_col, vec3<f32>(0.2126, 0.7152, 0.0722));
            let dark_gate = smoothstep(0.008, 0.10, self_luma);
            if (dark_gate > 0.01) {
                let headroom = 1.0 - smoothstep(0.60, 1.65, self_luma) * 0.60;
                let max_c = max(self_col.r, max(self_col.g, self_col.b));
                let recv_tint = clamp(self_col / max(max_c, 0.18), vec3<f32>(0.28), vec3<f32>(1.0));
                let recv_albedo = mix(vec3<f32>(0.78), recv_tint, 0.55) * dark_gate * headroom;
                var gi = vec3<f32>(0.0);
                for (var i = 0u; i < 8u; i++) {
                    let dir = SSGI_DIRS[i];
                    let clip = p_clip + (rvp_t * dir.x + rvp_b * dir.y + vp_n * dir.z) * dist_scale;
                    if (clip.w <= 0.0) {
                        continue;
                    }
                    let inv_w = 1.0 / clip.w;
                    let suv = vec2<f32>(clip.x * inv_w * 0.5 + 0.5, 0.5 - clip.y * inv_w * 0.5);
                    if (any(suv < vec2<f32>(0.005)) || any(suv > vec2<f32>(0.995))) {
                        continue;
                    }
                    let sd = half_depth_uv(suv);
                    if (sd <= 0.0) {
                        continue;
                    }
                    let sender = world_pos(suv, sd);
                    let v = sender - p;
                    let v2 = dot(v, v);
                    let radius = dir.w * dist_scale;
                    let max_range = radius * 1.85;
                    if (v2 > 0.09 && v2 < max_range * max_range) {
                        let vdn = dot(v, n);
                        if (vdn > 0.0 && vdn * vdn > 0.0064 * v2) {
                            let vlen = sqrt(v2);
                            let cos_r = vdn / vlen;
                            let att = (1.0 - smoothstep(radius * 0.35, max_range, vlen)) / (1.0 + vlen * 0.22);
                            let raw_rad = decode_half_color(textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).rgb);
                            let rad = raw_rad / (vec3<f32>(1.0) + max(raw_rad - vec3<f32>(1.15), vec3<f32>(0.0)) * 0.8);
                            let rl = dot(rad, vec3<f32>(0.2126, 0.7152, 0.0722));
                            let bounce = max(mix(vec3<f32>(rl), rad, 1.30), vec3<f32>(0.0));
                            gi += bounce * cos_r * att;
                        }
                    }
                }
                gi = (gi * (0.56 / 8.0)) * recv_albedo * gi_fade;
                gi = gi / (vec3<f32>(1.0) + gi * 0.90);
                gi_packed = clamp(gi * 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
            }
        }
    }
    return AoSsgiOut(ao_out, vec4<f32>(gi_packed, clamp(rt_shadow_vis, 0.0, 1.0)));
}

// ---- Pass 1b / 1c: Half-Res Separable Plane+Normal Cross-Bilateral Blur ----
// Blurs AO (R), GI irradiance (RGB), AND RT Shadow visibility (A) simultaneously!
fn blur_ao_gi_1d(hpx: vec2<i32>, axis: vec2<i32>) -> AoSsgiOut {
    let d0 = textureLoad(half_depth, hpx, 0).r;
    if (d0 <= 0.0) {
        return AoSsgiOut(1.0, vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    let max_hpx = vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1);
    let max_full = vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1);
    let inv_full = 1.0 / ao.screen.xy;
    let full0 = min(hpx * 2, max_full);
    let off0 = world_ray((vec2<f32>(full0) + 0.5) * inv_full) / d0;
    let dist0 = length(off0);
    let n0 = load_half_normal(hpx);
    let inv_sigma = 1.0 / max(0.08, dist0 * 0.015);
    let weights = array<f32, 5>(1.0, 0.88, 0.60, 0.32, 0.13);

    var ao_sum = textureLoad(aux_tex, hpx, 0).r;
    var gi_sum = textureLoad(gi_tex, hpx, 0);
    var w_sum = 1.0;

    for (var r = 1; r <= 4; r = r + 1) {
        let gw = weights[r];
        for (var s = -1; s <= 1; s = s + 2) {
            let spx = clamp(hpx + axis * (r * s), vec2<i32>(0), max_hpx);
            let sd = textureLoad(half_depth, spx, 0).r;
            if (sd <= 0.0) {
                continue;
            }
            let sfull = min(spx * 2, max_full);
            let offs = world_ray((vec2<f32>(sfull) + 0.5) * inv_full) / sd;
            let plane_t = abs(dot(offs - off0, n0)) * inv_sigma;
            let w_plane = 1.0 / (1.0 + plane_t * plane_t * 4.0);
            let sn = load_half_normal(spx);
            let ndn = max(dot(n0, sn), 0.0);
            let ndn2 = ndn * ndn;
            let w_n = ndn2 * ndn2;
            let w = gw * w_plane * w_n;
            ao_sum += textureLoad(aux_tex, spx, 0).r * w;
            gi_sum += textureLoad(gi_tex, spx, 0) * w;
            w_sum += w;
        }
    }
    let inv_w = 1.0 / w_sum;
    return AoSsgiOut(ao_sum * inv_w, gi_sum * inv_w);
}

@fragment
fn fs_ao_blur_h(in: VsOut) -> AoSsgiOut {
    return blur_ao_gi_1d(vec2<i32>(in.clip.xy), vec2<i32>(1, 0));
}

@fragment
fn fs_ao_blur_v(in: VsOut) -> AoSsgiOut {
    return blur_ao_gi_1d(vec2<i32>(in.clip.xy), vec2<i32>(0, 1));
}

// ---- Pass 1d: Temporal GI & RT Shadow Accumulation + 3x3 Variance Clamp ----
fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    let co = c.r - c.b;
    let t = c.b + co * 0.5;
    let cg = c.g - t;
    let y = t + cg * 0.5;
    return vec3<f32>(y, co, cg);
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let t = c.x - c.z * 0.5;
    let g = c.z + t;
    let b = t - c.y * 0.5;
    let r = b + c.y;
    return max(vec3<f32>(r, g, b), vec3<f32>(0.0));
}

@fragment
fn fs_gi_temporal(in: VsOut) -> @location(0) vec4<f32> {
    let hpx = vec2<i32>(in.clip.xy);
    let max_hpx = vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1);
    let cur = textureLoad(aux_tex, hpx, 0);
    let d0 = textureLoad(half_depth, hpx, 0).r;
    if (d0 <= 0.0 || ao.gi_cfg.z < 0.5) {
        return cur;
    }

    let full_px = min(hpx * 2, vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1));
    let p = world_pos((vec2<f32>(full_px) + 0.5) / ao.screen.xy, d0);
    let p_prev = ao.prev_view_proj * vec4<f32>(p, 1.0);
    if (p_prev.w <= 0.0) {
        return cur;
    }
    let inv_w = 1.0 / p_prev.w;
    let prev_ndc_z = p_prev.z * inv_w;
    let prev_uv = vec2<f32>(p_prev.x * inv_w * 0.5 + 0.5, 0.5 - p_prev.y * inv_w * 0.5);
    if (any(prev_uv < vec2<f32>(0.005)) || any(prev_uv > vec2<f32>(0.995))) {
        return cur;
    }

    let prev_hpx = clamp(vec2<i32>(prev_uv * ao.screen.zw), vec2<i32>(0), max_hpx);
    let prev_d = textureLoad(comp_half_depth, prev_hpx, 0).r;
    let depth_rel = abs(prev_d - prev_ndc_z) / max(prev_ndc_z, 1e-4);
    let disocc = 1.0 - smoothstep(0.03, 0.14, depth_rel);
    if (disocc <= 0.02) {
        return cur;
    }

    // 3x3 YCoCg variance clamp for GI RGB + 3x3 scalar variance clamp for RT Shadow alpha
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var a1 = 0.0;
    var a2 = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let sc = clamp(hpx + vec2<i32>(dx, dy), vec2<i32>(0), max_hpx);
            let sample4 = textureLoad(aux_tex, sc, 0);
            let ycc = rgb_to_ycocg(sample4.rgb);
            m1 += ycc;
            m2 += ycc * ycc;
            a1 += sample4.a;
            a2 += sample4.a * sample4.a;
        }
    }
    // Camera-motion-aware temporal stabilization: when standing still (`cam_motion -> 0`),
    // widen variance clamp and raise temporal weight to `0.96` so RT-GI & RT Shadows are
    // rock-solid with zero shimmering/boiling; when turning/walking, relax to prevent ghosting.
    let cam_motion = clamp(ao.rt_flags.w, 0.0, 1.0);
    let gi_sigma_k = mix(2.90, 1.55, cam_motion);
    let sh_sigma_k = mix(2.55, 1.50, cam_motion);
    let mean = m1 * (1.0 / 9.0);
    let sigma = sqrt(max(m2 * (1.0 / 9.0) - mean * mean, vec3<f32>(0.0)));
    let lo = mean - sigma * gi_sigma_k;
    let hi = mean + sigma * gi_sigma_k;

    let amean = a1 * (1.0 / 9.0);
    let asigma = sqrt(max(a2 * (1.0 / 9.0) - amean * amean, 0.0));
    let alo = clamp(amean - asigma * sh_sigma_k, 0.0, 1.0);
    let ahi = clamp(amean + asigma * sh_sigma_k, 0.0, 1.0);

    let raw_hist = textureSampleLevel(gi_tex, linear_clamp, prev_uv, 0.0);
    let clamped_rgb = ycocg_to_rgb(clamp(rgb_to_ycocg(raw_hist.rgb), lo, hi));
    let clamped_a = clamp(raw_hist.a, alo, ahi);
    let blend = mix(0.96, 0.84, cam_motion) * disocc;
    return vec4<f32>(mix(cur.rgb, clamped_rgb, blend), mix(cur.a, clamped_a, blend));
}

// ---- Pass 3: Glossy Floor SSR / All-Angle Hybrid RT Reflections ------------

fn ao_pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn ao_hash2(p: vec2<i32>) -> f32 {
    return f32(ao_pcg(u32(p.x) + ao_pcg(u32(p.y)))) / 4294967295.0;
}

fn ao_noise2(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(ao_hash2(i), ao_hash2(i + vec2<i32>(1, 0)), u.x),
        mix(ao_hash2(i + vec2<i32>(0, 1)), ao_hash2(i + vec2<i32>(1, 1)), u.x),
        u.y,
    );
}

fn ao_sky_z_at(xy: vec2<f32>) -> f32 {
    let u = (xy.x - rain_info.rect.x) * rain_info.rect.z;
    let v = (xy.y - rain_info.rect.y) * rain_info.rect.w;
    if (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0) {
        return -1.0e6;
    }
    let sz = i32(round(rain_info.params.z));
    let px = clamp(vec2<i32>(i32(u * rain_info.params.z), i32(v * rain_info.params.z)), vec2<i32>(0), vec2<i32>(sz - 1));
    return textureLoad(rain_map, px, 0).r;
}

fn ao_puddle_mask(p: vec3<f32>, moss_mask: f32, floor_luma: f32) -> f32 {
    if (rain_info.params.y <= 0.005 || moss_mask > 0.95 || floor_luma < 0.015) {
        return 0.0;
    }
    let z0 = ao_sky_z_at(p.xy);
    if (z0 < -5.0e5) {
        return 0.0;
    }
    let e0 = 1.0 - smoothstep(0.38, 1.35, z0 - p.z);
    let e1 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy + vec2<f32>(0.65, 0.0)) - p.z);
    let e2 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy - vec2<f32>(0.65, 0.0)) - p.z);
    let e3 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy + vec2<f32>(0.0, 0.65)) - p.z);
    let e4 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy - vec2<f32>(0.0, 0.65)) - p.z);
    let sky_exp = (e0 * 0.40 + (e1 + e2 + e3 + e4) * 0.15) * smoothstep(0.015, 0.075, floor_luma);
    if (sky_exp <= 0.02) {
        return 0.0;
    }
    let r1 = vec2<f32>(p.x * 0.8746 - p.y * 0.4848, p.x * 0.4848 + p.y * 0.8746);
    let r2 = vec2<f32>(p.x * 0.2924 - p.y * 0.9563, p.x * 0.9563 + p.y * 0.2924);
    let warp = vec2<f32>(ao_noise2(r1 * 0.11 + vec2<f32>(2.3, 6.7)) - 0.5, ao_noise2(r2 * 0.11 + vec2<f32>(9.1, 1.4)) - 0.5) * 2.2;
    let q = p.xy + warp;
    let q1 = vec2<f32>(q.x * 0.8746 - q.y * 0.4848, q.x * 0.4848 + q.y * 0.8746);
    let q2 = vec2<f32>(q.x * 0.2924 - q.y * 0.9563, q.x * 0.9563 + q.y * 0.2924);
    let macro_n = ao_noise2(q1 * 0.135 + vec2<f32>(4.1, 11.7));
    let mid_n = ao_noise2(q2 * 0.34 + vec2<f32>(17.3, 5.2));
    let fine_n = ao_noise2(q1 * 0.82 + vec2<f32>(23.8, 19.4));
    let pfield = macro_n * 0.56 + mid_n * 0.31 + fine_n * 0.13;
    return smoothstep(0.51, 0.60, pfield) * sky_exp * (1.0 - moss_mask) * rain_info.params.y;
}

@fragment
fn fs_ssr(in: VsOut) -> @location(0) vec4<f32> {
    let rt_refl_on = ao.rt_flags.y > 0.5;
    let base_strength = ao.ssr.x;
    if (!rt_refl_on && base_strength <= 0.01 && rain_info.params.y <= 0.01) {
        return vec4<f32>(0.0);
    }
    let hpx = vec2<i32>(in.clip.xy);
    let d = textureLoad(half_depth, hpx, 0).r;
    if (d <= 0.0) {
        return vec4<f32>(0.0);
    }
    let sm = textureLoad(half_mat, hpx, 0);
    // Metallic surfaces (`shade_static_metal`) pack exact smooth world normal in `sm.rgb`
    // and reflectivity in `sm.a in [0.05..0.46]` so curved bronze is silky smooth and flat
    // bronze faces are razor-flat mirrors with zero triangle faceting!
    let is_metal_smooth_n = sm.a > 0.02 && sm.a < 0.50;
    let mat_refl = select(sm.r, clamp((0.45 - sm.a) / 0.38, 0.45, 0.98), is_metal_smooth_n);
    let mat_metal = select(sm.g, 0.98, is_metal_smooth_n);
    let is_metal = is_metal_smooth_n || mat_metal > 0.35;
    let n_depth = load_half_normal(hpx);
    var n = select(n_depth, normalize(sm.rgb * 2.0 - vec3<f32>(1.0)), is_metal_smooth_n);
    // Standard SSR reflects upward wet/icy floors & polished metallic statues; RT Reflections traces any reflective/metallic surface!
    if (!rt_refl_on && !is_metal && n.z < 0.82) {
        return vec4<f32>(0.0);
    }
    let full_px = min(hpx * 2, vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1));
    let offset_eye = world_ray((vec2<f32>(full_px) + 0.5) / ao.screen.xy) / d;
    let dist_eye = length(offset_eye);
    let max_dist = select(42.0, 62.0, rt_refl_on);
    if (dist_eye > max_dist || dist_eye < 0.4) {
        return vec4<f32>(0.0);
    }
    let p = ao.eye.xyz + offset_eye;
    let view = -offset_eye / dist_eye;
    if (dot(n, view) < 0.02) {
        n = normalize(mix(n, view, 0.06));
    }
    let ndv = clamp(dot(n, view), 0.0, 1.0);
    let surf_col = decode_half_color(textureSampleLevel(aux_tex, linear_clamp, in.uv, 0.0).rgb);
    let moss_excess = surf_col.g - max(surf_col.r * 0.96, surf_col.b * 0.94);
    let moss_mask = smoothstep(0.015, 0.085, moss_excess) * smoothstep(0.08, 0.24, surf_col.g);
    let surf_luma = dot(surf_col, vec3<f32>(0.299, 0.587, 0.114));
    let puddle = select(0.0, ao_puddle_mask(p, moss_mask, surf_luma), n.z > 0.72 && !is_metal);
    if (!rt_refl_on && !is_metal && ndv > 0.88 && puddle < 0.10) {
        return vec4<f32>(0.0);
    }

    let is_floor = smoothstep(0.72, 0.90, n.z);
    var shore_w = 0.0;
    if (ao.ssr.z > 0.5 && n.z > 0.70 && !is_metal) {
        let above_w = p.z - ao.ssr.y;
        if (above_w > -0.25 && above_w < 1.35) {
            shore_w = 0.68 * (1.0 - smoothstep(0.05, 1.35, above_w));
        }
    }
    // Physically driven by per-pixel material G-buffer (`half_mat`):
    // - Metallic conductors (bronze statues, iron armor, steel weapons) get full-angle conductor RT reflections!
    // - Dry wooden plank floors, plaster walls, carpets, dirt, and skin have `mat_refl == 0` -> ZERO wet-glass shine!
    // - Wet stone, ice, polished marble, shorelines, and outdoor rain puddles get crisp dielectric Fresnel RT reflections!
    var eff_strength = 0.0;
    if (is_metal) {
        // Gently damp metallic SSR on 1-pixel ultra-high-curvature silhouettes (e.g. thin statue arms)
        // using neighbor `half_mat` normals so smooth curved contours & flat planes stay crystal-clear
        // without thin-edge sparkle dots.
        let hmax = vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1);
        let mr = textureLoad(half_mat, min(hpx + vec2<i32>(1, 0), hmax), 0);
        let md = textureLoad(half_mat, min(hpx + vec2<i32>(0, 1), hmax), 0);
        let nr = select(n, normalize(mr.rgb * 2.0 - vec3<f32>(1.0)), mr.a > 0.02 && mr.a < 0.50);
        let nd_n = select(n, normalize(md.rgb * 2.0 - vec3<f32>(1.0)), md.a > 0.02 && md.a < 0.50);
        let n_curv = length(nr - n) + length(nd_n - n);
        let curv_aa = 1.0 / (1.0 + n_curv * n_curv * 2.2);
        eff_strength = clamp(mat_refl * curv_aa * select(0.55, 1.0, rt_refl_on), 0.0, 0.98);
    } else {
        let dielec = max(max(mat_refl, shore_w), puddle * 0.94);
        let floor_scale = select(1.0, mix(0.60, 1.15, is_floor), rt_refl_on);
        eff_strength = max(dielec * floor_scale * (1.0 - moss_mask * 0.94), puddle * 0.94);
    }
    if (eff_strength <= 0.015) {
        return vec4<f32>(0.0);
    }

    let refl_n = normalize(mix(n, vec3<f32>(0.0, 0.0, 1.0), puddle * 0.90));
    let refl = reflect(-view, refl_n);
    if (!rt_refl_on && !is_metal && refl.z < -0.05) {
        return vec4<f32>(0.0);
    }

    // Zero jitter on metallic conductors so bronze/chrome reflections stay rock-solid & mirror-clear!
    let jitter = select(ign(floor(in.clip.xy)), 0.0, is_metal);
    let max_ray = clamp(select(14.0, select(20.0, 38.0, is_metal), rt_refl_on) + dist_eye * 0.45, 14.0, select(28.0, 48.0, rt_refl_on));
    let origin_bias = select(0.07, 0.11, is_metal);
    let origin = p + n * origin_bias;
    let orig_clip = ao.view_proj * vec4<f32>(origin, 1.0);
    let refl_clip = ao.view_proj * vec4<f32>(refl, 0.0);
    var hit_uv = vec2<f32>(0.0);
    var hit_t = 0.0;
    var found = false;
    let min_ray_t = select(0.0, 0.32, is_metal);
    var prev_t = min_ray_t;

    let num_steps = select(12u, select(16u, 32u, is_metal), rt_refl_on || is_metal);
    for (var i = 1u; i <= num_steps; i++) {
        let frac = (f32(i) - 0.5 + jitter * 0.5) / f32(num_steps);
        let t = min_ray_t + (max_ray - min_ray_t) * frac * frac;
        let clip = orig_clip + refl_clip * t;
        if (clip.w <= 0.0) {
            break;
        }
        let inv_w = 1.0 / clip.w;
        let ndc_z = clip.z * inv_w;
        let suv = vec2<f32>(clip.x * inv_w * 0.5 + 0.5, 0.5 - clip.y * inv_w * 0.5);
        if (any(suv < vec2<f32>(0.005)) || any(suv > vec2<f32>(0.995))) {
            break;
        }
        let sd = half_depth_uv(suv);
        if (sd <= 0.0) {
            prev_t = t;
            continue;
        }
        if (sd > ndc_z) {
            let ray_dist = length(offset_eye + n * origin_bias + refl * t);
            let occ_dist = length(world_ray(suv)) / sd;
            let thick = ray_dist - occ_dist;
            let min_thick = select(0.0, 0.045, is_metal);
            if (thick > min_thick && thick < 1.50 + t * 0.16) {
                if (is_metal && t < 1.15) {
                    let hdim = vec2<i32>(ao.screen.zw);
                    let hcoord = clamp(vec2<i32>(suv * ao.screen.zw), vec2<i32>(0), hdim - vec2<i32>(1));
                    let hmat = textureLoad(half_mat, hcoord, 0);
                    if (hmat.a > 0.02 && hmat.a < 0.50) {
                        prev_t = t;
                        continue;
                    }
                }
                var lo = prev_t;
                var hi = t;
                var best_uv = suv;
                let bisects = select(4u, 5u, is_metal);
                for (var b = 0u; b < bisects; b++) {
                    let mid = 0.5 * (lo + hi);
                    let mc = orig_clip + refl_clip * mid;
                    let m_inv_w = 1.0 / max(mc.w, 1e-5);
                    let mndc_z = mc.z * m_inv_w;
                    let muv = vec2<f32>(mc.x * m_inv_w * 0.5 + 0.5, 0.5 - mc.y * m_inv_w * 0.5);
                    let msd = half_depth_uv(muv);
                    if (msd > mndc_z) {
                        hi = mid;
                        best_uv = muv;
                    } else {
                        lo = mid;
                    }
                }
                hit_uv = best_uv;
                hit_t = hi;
                found = true;
                break;
            }
        }
        prev_t = t;
    }

    let dist_fade = 1.0 - smoothstep(max_dist * 0.65, max_dist, dist_eye);
    // Conductor Fresnel stays high even at normal incidence (`0.70..0.98`), while
    // dielectrics obey Schlick Fresnel (`pow(1 - ndv, 3.0)`).
    let metal_fres = mix(0.68, 0.96, pow(1.0 - ndv, 3.0));
    let dielec_fres = mix(pow(1.0 - ndv, 3.2), 0.14 + 0.86 * pow(1.0 - ndv, 2.5), max(puddle, is_floor * smoothstep(0.18, 0.50, eff_strength)));
    let fresnel = select(dielec_fres, metal_fres, is_metal);

    // Metallic reflections take on the conductor's F0 hue (rich antique golden-bronze on Razoff's statues,
    // silver-steel on weapons/helmets), without amplifying into neon-orange glare.
    let s_peak = max(surf_col.r, max(surf_col.g, surf_col.b));
    let s_hue = clamp(surf_col / max(s_peak, 0.08), vec3<f32>(0.28), vec3<f32>(1.0));
    let metal_tint = mix(vec3<f32>(0.92, 0.74, 0.44), s_hue * vec3<f32>(1.04, 0.94, 0.78), 0.35);
    let refl_tint = select(vec3<f32>(1.0), metal_tint, is_metal);

    if (!found) {
        if (rt_refl_on || is_metal) {
            let ws_col = eval_smooth_env_reflection(p, refl_n, view, refl) * refl_tint * select(1.0, 1.04, is_metal);
            let alpha_cap = select(mix(0.32, mix(0.56, 0.74, puddle), is_floor), 0.58, is_metal);
            let alpha = clamp(eff_strength * fresnel * dist_fade * select(mix(0.65, 0.92, is_floor), 0.72, is_metal), 0.0, alpha_cap);
            let safe_col = ws_col / (vec3<f32>(1.0) + max(ws_col - vec3<f32>(1.25), vec3<f32>(0.0)) * 0.65);
            return vec4<f32>(clamp(safe_col * alpha * 0.5, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
        }
        if (ao.gi_cfg.x > 0.5) {
            let probe_refl = eval_smooth_env_reflection(p, refl_n, view, refl);
            let floor_mask = smoothstep(0.82, 0.94, n.z);
            let alpha = clamp(eff_strength * fresnel * dist_fade * floor_mask * mix(0.42, 0.64, puddle), 0.0, 0.42);
            let safe_col = probe_refl / (vec3<f32>(1.0) + max(probe_refl - vec3<f32>(1.25), vec3<f32>(0.0)) * 0.65);
            return vec4<f32>(clamp(safe_col * alpha * 0.5, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
        }
        return vec4<f32>(0.0);
    }

    // Sample full-resolution `opaque_resolved` (bound at `gi_tex` for `fs_ssr`) on metallic hits
    // for crystal-clear mirror-sharp bronze reflections!
    let hit_col = select(
        decode_half_color(textureSampleLevel(aux_tex, linear_clamp, hit_uv, 0.0).rgb),
        max(textureSampleLevel(gi_tex, linear_clamp, hit_uv, 0.0).rgb, vec3<f32>(0.0)),
        is_metal,
    );
    let edge = min(min(hit_uv.x, 1.0 - hit_uv.x), min(hit_uv.y, 1.0 - hit_uv.y));
    let edge_fade = smoothstep(0.01, 0.14, edge);
    let ray_fade = 1.0 - smoothstep(max_ray * 0.65, max_ray, hit_t);
    let angle_mask = select(smoothstep(0.82, 0.94, n.z), 1.0, rt_refl_on || is_metal);
    let max_alpha = select(
        select(mix(0.44, 0.66, puddle), mix(0.38, mix(0.62, 0.76, puddle), is_floor), rt_refl_on),
        0.82,
        is_metal,
    );

    var final_hit_col = hit_col;
    var eff_edge = edge_fade;
    if ((rt_refl_on || is_metal) && edge_fade < 0.98) {
        let env_edge = eval_smooth_env_reflection(p, refl_n, view, refl);
        final_hit_col = mix(env_edge, hit_col, edge_fade);
        eff_edge = mix(0.88, 1.0, edge_fade);
    }
    let tinted_col = final_hit_col * refl_tint * select(1.0, 1.08, is_metal);
    let alpha = clamp(
        eff_strength * fresnel * eff_edge * ray_fade * dist_fade * angle_mask * select(mix(0.76, 1.05, puddle), 0.96, is_metal),
        0.0,
        max_alpha,
    );
    let safe_col = tinted_col / (vec3<f32>(1.0) + max(tinted_col - vec3<f32>(1.35), vec3<f32>(0.0)) * 0.65);
    return vec4<f32>(clamp(safe_col * alpha * 0.5, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}

// ---- Pass 4: Unified Full-Res Joint Bilateral Composite --------------------
// Combines AO + Full-Res Albedo-Remodulated RT-GI + RT Soft Shadows + RT Reflections!
@fragment
fn fs_combined_composite(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let d0 = depth_at(px);
    if (d0 <= 0.0) {
        return vec4<f32>(0.0);
    }

    let rt_gi_on = ao.gi_cfg.x > 0.5;
    let rt_shadows_on = ao.rt_flags.x > 0.5;
    let rt_refl_on = ao.rt_flags.y > 0.5;
    let use_ssr = ao.ssr.x > 0.01 || rt_refl_on;

    let h0 = px >> vec2<u32>(1u, 1u);
    let max_hpx = vec2<i32>(ao.screen.zw) - vec2<i32>(1, 1);
    let sub = vec2<f32>(px & vec2<i32>(1, 1));
    let fx = sub.x * 0.5;
    let fy = sub.y * 0.5;

    let h00 = clamp(h0, vec2<i32>(0), max_hpx);
    let h10 = clamp(h0 + vec2<i32>(1, 0), vec2<i32>(0), max_hpx);
    let h01 = clamp(h0 + vec2<i32>(0, 1), vec2<i32>(0), max_hpx);
    let h11 = clamp(h0 + vec2<i32>(1, 1), vec2<i32>(0), max_hpx);

    let coords = array<vec2<i32>, 4>(h00, h10, h01, h11);
    let bws = array<f32, 4>(
        (1.0 - fx) * (1.0 - fy),
        fx * (1.0 - fy),
        (1.0 - fx) * fy,
        fx * fy,
    );

    let inv_d0 = 1.0 / max(d0, 1e-4);
    var ao_sum = 0.0;
    var gi_sum = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let c = coords[i];
        let sd = textureLoad(comp_half_depth, c, 0).r;
        let dz = abs(sd - d0) * inv_d0;
        let w = (bws[i] + 1e-4) / (1.0 + dz * dz * 600.0);
        ao_sum += textureLoad(aux_tex, c, 0).r * w;
        gi_sum += textureLoad(gi_tex, c, 0) * w;
        wsum += w;
    }
    let inv_w = 1.0 / max(wsum, 1e-5);
    let smooth_ao = ao_sum * inv_w;
    let smooth_gi_raw = gi_sum * inv_w;

    var smooth_ssr = vec4<f32>(0.0);
    if (use_ssr) {
        // Sharp 4-tap depth-aware joint bilateral upsample keeps metallic statue & polished floor
        // reflections razor-crisp without 3×3 box blur smudging!
        var ssr_acc = vec4<f32>(0.0);
        var ssr_w = 0.0;
        for (var i = 0; i < 4; i = i + 1) {
            let sc = coords[i];
            let sd = textureLoad(comp_half_depth, sc, 0).r;
            let dz = abs(sd - d0) * inv_d0;
            let w = (bws[i] + 1e-4) / (1.0 + dz * dz * 1200.0);
            ssr_acc += textureLoad(ssr_tex, sc, 0) * w;
            ssr_w += w;
        }
        smooth_ssr = ssr_acc / max(ssr_w, 1e-5);
    }

    var dark = clamp(
        (1.0 - smooth_ao) * ao.params.z * select(1.0, 1.08, rt_gi_on),
        0.0,
        select(0.72, 0.74, rt_gi_on),
    );
    if (rt_shadows_on) {
        let rt_sh = clamp(smooth_gi_raw.a, 0.0, 1.0);
        let sh_dark = (1.0 - rt_sh) * select(0.52, 0.62, rt_gi_on);
        dark = clamp(1.0 - (1.0 - dark) * (1.0 - sh_dark), 0.0, 0.84);
    }

    var final_gi = smooth_gi_raw.rgb * 2.0;
    if (rt_gi_on) {
        // Full-resolution demodulated albedo remodulation: reads crisp native-res `opaque_resolved`
        // so brick crevices, wood grain, painted murals, and Rayman's textures stay razor-sharp!
        let max_full = vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1);
        let full_col = max(textureLoad(scene_opaque_tex, clamp(px, vec2<i32>(0), max_full), 0).rgb, vec3<f32>(0.0));
        let full_peak = max(full_col.r, max(full_col.g, full_col.b));
        let full_luma = dot(full_col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let albedo_full = clamp(full_col / max(full_peak, 0.24), vec3<f32>(0.0), vec3<f32>(1.0))
            * smoothstep(0.015, 0.068, full_peak);
        let bright_metric = max(full_luma, full_peak * 0.85);
        let headroom = 1.0 - smoothstep(0.36, 1.02, bright_metric) * 0.78;

        // Bridge linear RT-GI probe irradiance smoothly into Rayman 3's gamma-space lighting buffer
        // so shadowed caves/alcoves catch rich luminous bounce while bright direct-lit areas never blow out!
        let irrad_lin = smooth_gi_raw.rgb * 2.4;
        let irrad_disp = pow(max(irrad_lin, vec3<f32>(0.0)), vec3<f32>(0.80)) * 1.04;
        // Hue-preserving vibrancy around equal-weight RGB average (never Rec.709 luma!)
        let avg = (irrad_disp.r + irrad_disp.g + irrad_disp.b) * (1.0 / 3.0);
        let irrad_vib = max(mix(vec3<f32>(avg), irrad_disp, 1.16), vec3<f32>(0.0));
        let raw_add = albedo_full * irrad_vib * headroom;
        // Soft highlight-preserving cap keeps light-dense meadows (e.g. `intro_15`) & sunlit glades (`Wood_10`)
        // rich and saturated instead of overflowing into HDR white bloom while preserving full bounce in dark caves.
        let room_left = max(vec3<f32>(1.10) - full_col * 0.86, vec3<f32>(0.08));
        final_gi = raw_add * (room_left / (room_left + raw_add * 0.52));
    }

    let refl_a = clamp(smooth_ssr.a, 0.0, select(0.76, 0.92, rt_refl_on));
    let out_a = 1.0 - (1.0 - dark) * (1.0 - refl_a);
    let out_rgb = final_gi + smooth_ssr.rgb * 2.0;
    return vec4<f32>(out_rgb, out_a);
}
