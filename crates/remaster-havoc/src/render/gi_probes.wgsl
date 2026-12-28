// World-Space Surfel-Accelerated Ray-Traced 2-Cascade SH-L1 Irradiance Probe Clipmap
// ("DDGI-Lite" compute pass).
//
// Each frame dispatches across all 4,096 probes (`16×16×8` × 2 cascades stacked along Z:
// `z = 0..8` = Cascade 0 local arena @ 3.5u spacing, `z = 8..16` = Cascade 1 vista @ 10.5u):
// - Untouched probes copy straight through (`src -> dst`) in ~4 L2-cached texel ops.
// - Updated probes (256/frame rotating slice, plus any newly-scrolled toroidal boundary
//   probes or full-burst on level load / teleport) shoot 16 Fibonacci-sphere rays against
//   spatially hashed static scene surfels via analytic ray-disc intersection, gathering:
//   1. Bounced sun light + dynamic point lights (torches, lava, cauldrons, explosions)
//   2. Baked vertex radiosity & emissive surfels
//   3. Recursive 2nd-bounce SH-L1 irradiance from `src` (infinite multi-bounce GI!)
//   4. Sky hemisphere & sector fog radiance on open-sky misses
//   5. Backface inside-wall rejection + radial distance moments for Chebychev anti-leaking.

struct GiUniform {
    // Cascade 0 toroidal grid origin (integer cell coords in xyz, cell spacing in w)
    c0_origin: vec4<f32>,
    // Cascade 1 toroidal grid origin (integer cell coords in xyz, cell spacing in w)
    c1_origin: vec4<f32>,
    // xyz: previous c0 integer origin (for detecting newly-scrolled boundary probes), w: burst flag (0 or 1)
    c0_prev_burst: vec4<f32>,
    // xyz: previous c1 integer origin, w: update slice index (0..15)
    c1_prev_slice: vec4<f32>,
    // xyz: sun direction (toward light), w: sun bounce strength
    sun_dir: vec4<f32>,
    // rgb: sun tint, w: active dynamic light count (<= 64)
    sun_color_lights: vec4<f32>,
    // rgb: sky zenith/background color, w: surfel grid cell size (4.0)
    sky_zenith_cell: vec4<f32>,
    // rgb: sky horizon / fog color, w: probes-per-frame stride divisor (e.g. 16 for 256/frame)
    sky_horizon_div: vec4<f32>,
};

struct GiSurfel {
    // xyz: world center, w: disc radius
    pos_radius: vec4<f32>,
    // xyz: unit outward normal, w: emissive boost
    normal_emissive: vec4<f32>,
    // rgb: linear surface albedo, w: baked vertex luminance
    albedo_baked: vec4<f32>,
};

struct GiPointLight {
    // xyz: position, w: near radius
    pos_near: vec4<f32>,
    // rgb: non-negative linear color, w: far radius
    color_far: vec4<f32>,
    // xyz: sector AABB min corner
    box_lo: vec4<f32>,
    // xyz: sector AABB max corner
    box_hi: vec4<f32>,
};

@group(0) @binding(0) var<uniform> gi: GiUniform;
@group(0) @binding(1) var<storage, read> surfels: array<GiSurfel>;
@group(0) @binding(2) var<storage, read> hash_buckets: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read> surfel_indices: array<u32>;
@group(0) @binding(4) var<storage, read> point_lights: array<GiPointLight>;

@group(1) @binding(0) var src_sh_r: texture_3d<f32>;
@group(1) @binding(1) var src_sh_g: texture_3d<f32>;
@group(1) @binding(2) var src_sh_b: texture_3d<f32>;
@group(1) @binding(3) var src_meta: texture_3d<f32>;

@group(1) @binding(4) var dst_sh_r: texture_storage_3d<rgba16float, write>;
@group(1) @binding(5) var dst_sh_g: texture_storage_3d<rgba16float, write>;
@group(1) @binding(6) var dst_sh_b: texture_storage_3d<rgba16float, write>;
@group(1) @binding(7) var dst_meta: texture_storage_3d<rgba16float, write>;

// 16 uniform Fibonacci-sphere ray directions (precomputed, zero trig inside ray loop;
// higher angular density minimizes probe shimmer while staying ~0.15ms per frame).
const FIB_RAYS = array<vec3<f32>, 16>(
    vec3<f32>( 0.347424,  0.000000,  0.937500),
    vec3<f32>(-0.427979,  0.392170,  0.812500),
    vec3<f32>( 0.063844, -0.727495,  0.687500),
    vec3<f32>( 0.509188,  0.664037,  0.562500),
    vec3<f32>(-0.880887, -0.155817,  0.437500),
    vec3<f32>( 0.800349, -0.509525,  0.312500),
    vec3<f32>(-0.243050,  0.946900,  0.187500),
    vec3<f32>(-0.483878, -0.872606,  0.062500),
    vec3<f32>( 0.945791,  0.316305, -0.062500),
    vec3<f32>(-0.889182,  0.409887, -0.187500),
    vec3<f32>( 0.371248, -0.874383, -0.312500),
    vec3<f32>( 0.305411,  0.848194, -0.437500),
    vec3<f32>(-0.779651, -0.275563, -0.562500),
    vec3<f32>( 0.659496, -0.303999, -0.687500),
    vec3<f32>(-0.227922,  0.536800, -0.812500),
    vec3<f32>(-0.118054, -0.327858, -0.937500),
);

const HASH_MASK: u32 = 16383u;

fn hash_cell(c: vec3<i32>) -> u32 {
    let ux = bitcast<u32>(c.x) * 73856093u;
    let uy = bitcast<u32>(c.y) * 19349663u;
    let uz = bitcast<u32>(c.z) * 83492791u;
    return (ux ^ uy ^ uz) & HASH_MASK;
}

fn wrap_coord(v: i32, size: i32) -> i32 {
    return ((v % size) + size) % size;
}

// Evaluates previous-frame L1 SH irradiance at a world point for free 2nd-bounce feedback!
// Always indexes against `c0_prev_burst` / `c1_prev_slice` (the previous frame's grid origin)
// so newly scrolled toroidal slices NEVER sample wrapped stale texels from 56u away!
fn sample_prev_sh_bounce(pos: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let c0_min = gi.c0_prev_burst.xyz * gi.c0_origin.w;
    let rel0 = (pos - c0_min) / gi.c0_origin.w;
    var cascade = 0;
    var rel = rel0;
    var origin = vec3<i32>(gi.c0_prev_burst.xyz);
    if (any(rel0 < vec3<f32>(0.5)) || any(rel0 > vec3<f32>(14.5, 14.5, 6.5))) {
        let c1_min = gi.c1_prev_slice.xyz * gi.c1_origin.w;
        let rel1 = (pos - c1_min) / gi.c1_origin.w;
        if (any(rel1 < vec3<f32>(0.5)) || any(rel1 > vec3<f32>(14.5, 14.5, 6.5))) {
            return vec3<f32>(0.0);
        }
        cascade = 1;
        rel = rel1;
        origin = vec3<i32>(gi.c1_prev_slice.xyz);
    }
    let gc = origin + vec3<i32>(round(rel));
    let tc = vec3<i32>(wrap_coord(gc.x, 16), wrap_coord(gc.y, 16), wrap_coord(gc.z, 8) + cascade * 8);
    let m = textureLoad(src_meta, tc, 0);
    if (m.w < 0.1) {
        return vec3<f32>(0.0);
    }
    let sr = textureLoad(src_sh_r, tc, 0);
    let sg = textureLoad(src_sh_g, tc, 0);
    let sb = textureLoad(src_sh_b, tc, 0);
    // Lambertian cosine-lobe SH-L1 irradiance divided by PI (`0.886227 / pi = 0.282095`,
    // `1.023327 / pi = 0.325735`) so uniform unit radiance evaluates to exactly `1.0`.
    let r = max(sr.x * 0.282095 + dot(sr.yzw, n) * 0.325735, 0.0);
    let g = max(sg.x * 0.282095 + dot(sg.yzw, n) * 0.325735, 0.0);
    let b = max(sb.x * 0.282095 + dot(sb.yzw, n) * 0.325735, 0.0);
    return vec3<f32>(r, g, b);
}

struct SeedSh {
    r: vec4<f32>,
    g: vec4<f32>,
    b: vec4<f32>,
    w: f32,
};

// Trilinearly samples previous-frame Cascade 1 SH at `pos` (clamped inside `prev_c1`
// when `clamp_edge` is true so newly scrolled Cascade 1 boundary probes can seed smoothly
// from their nearest converged neighbor instead of popping with 1-frame 16-ray noise).
fn sample_prev_c1_sh(pos: vec3<f32>, clamp_edge: bool) -> SeedSh {
    let sp1 = gi.c1_origin.w;
    let orig1 = vec3<i32>(gi.c1_prev_slice.xyz);
    var rel1 = pos / sp1 - gi.c1_prev_slice.xyz - vec3<f32>(0.5);
    if (clamp_edge) {
        rel1 = clamp(rel1, vec3<f32>(0.0), vec3<f32>(15.0, 15.0, 7.0));
    } else if (any(rel1 < vec3<f32>(0.0)) || any(rel1 > vec3<f32>(15.0, 15.0, 7.0))) {
        return SeedSh(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), 0.0);
    }
    let base = clamp(vec3<i32>(floor(rel1)), vec3<i32>(0), vec3<i32>(14, 14, 6));
    let f = clamp(rel1 - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
    var ar = vec4<f32>(0.0);
    var ag = vec4<f32>(0.0);
    var ab = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dz = 0; dz <= 1; dz = dz + 1) {
        let wz = select(1.0 - f.z, f.z, dz == 1);
        for (var dy = 0; dy <= 1; dy = dy + 1) {
            let wy = select(1.0 - f.y, f.y, dy == 1);
            for (var dx = 0; dx <= 1; dx = dx + 1) {
                let wx = select(1.0 - f.x, f.x, dx == 1);
                let gc = orig1 + base + vec3<i32>(dx, dy, dz);
                let tc = vec3<i32>(wrap_coord(gc.x, 16), wrap_coord(gc.y, 16), wrap_coord(gc.z, 8) + 8);
                let m = textureLoad(src_meta, tc, 0);
                let w = wx * wy * wz * m.w;
                if (w > 1e-4) {
                    ar += textureLoad(src_sh_r, tc, 0) * w;
                    ag += textureLoad(src_sh_g, tc, 0) * w;
                    ab += textureLoad(src_sh_b, tc, 0) * w;
                    wsum += w;
                }
            }
        }
    }
    if (wsum <= 1e-4) {
        return SeedSh(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), 0.0);
    }
    let inv = 1.0 / wsum;
    return SeedSh(ar * inv, ag * inv, ab * inv, clamp(wsum, 0.0, 1.0));
}

fn shade_surfel(s: GiSurfel) -> vec3<f32> {
    let p = s.pos_radius.xyz;
    let n = s.normal_emissive.xyz;
    let alb = s.albedo_baked.rgb;
    let baked = s.albedo_baked.w;
    let em = s.normal_emissive.w;

    // 1. Direct sun bounce scaled by scene sky brightness & baked illumination (zero fake sun in caves!)
    let ndl_sun = max(dot(n, gi.sun_dir.xyz), 0.0);
    let sun_lit = gi.sun_color_lights.rgb * (ndl_sun * gi.sun_dir.w * clamp(baked * 1.45, 0.03, 1.0));

    // 2. Real-time nearby dynamic point lights (respecting sector AABB so adjacent rooms never leak!)
    var dyn_lit = vec3<f32>(0.0);
    let n_lights = min(u32(gi.sun_color_lights.w), 64u);
    for (var li = 0u; li < n_lights; li = li + 1u) {
        let pl = point_lights[li];
        if (any(p < pl.box_lo.xyz) || any(p > pl.box_hi.xyz)) {
            continue;
        }
        let to_l = pl.pos_near.xyz - p;
        let d2 = dot(to_l, to_l);
        let far = pl.color_far.w;
        if (d2 >= far * far || d2 < 1e-4) {
            continue;
        }
        let d = sqrt(d2);
        let ndl = max(dot(n, to_l / d), 0.0);
        if (ndl <= 0.0) {
            continue;
        }
        let near = pl.pos_near.w;
        let t = clamp((d - near) / max(far - near, 0.25), 0.0, 1.0);
        let att = (1.0 - t) * (1.0 - t);
        let gain = select(1.70, 2.45, pl.box_lo.w > 0.5);
        dyn_lit += pl.color_far.rgb * (ndl * att * gain);
    }
    // Soft-compress overlapping point lights so clusters (e.g. `intro_15` glowing mushrooms)
    // bounce rich colored light without linearly summing into white washout.
    dyn_lit = dyn_lit / (vec3<f32>(1.0) + dyn_lit * 0.46);

    // 3. Multi-bounce indirect feedback from previous probe field (physically normalized <= 0.52)
    let prev_bounce = sample_prev_sh_bounce(p + n * 0.65, n) * 0.52;

    // Bright-emitter radiosity bounce: dim unlit stone stays dark (zero self-bounce washout!),
    // while brightly lit walls (emerald cave torches, sunlit moss, cobalt cliffs, stained glass)
    // bounce clean, physically accurate true-color indirect light into surrounding caves & rooms.
    // Attenuate `baked_bounce` where live `dyn_lit` already illuminates the surfel so static
    // sector lights don't double-count against their own baked vertex colors.
    let dyn_peak = max(dyn_lit.r, max(dyn_lit.g, dyn_lit.b));
    let baked_bounce = smoothstep(0.20, 0.82, baked) * min(baked, 1.05) * 1.38 * (1.0 - clamp(dyn_peak * 0.42, 0.0, 0.60));
    let rad = alb * (sun_lit + dyn_lit + prev_bounce + vec3<f32>(baked_bounce)) + alb * (em * 2.20);
    // Soft knee HDR clamp to keep probe energy stable under multi-bounce feedback
    return rad / (vec3<f32>(1.0) + max(rad - vec3<f32>(1.55), vec3<f32>(0.0)) * 0.62);
}

@compute @workgroup_size(64, 1, 1)
fn cs_update_probes(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= 4096u) {
        return;
    }
    let cascade = i32(idx >> 11u); // 0 for 0..2048, 1 for 2048..4096
    let local = idx & 2047u;
    let lx = i32(local & 15u);
    let ly = i32((local >> 4u) & 15u);
    let lz = i32((local >> 8u) & 7u);

    let origin = select(vec3<i32>(gi.c0_origin.xyz), vec3<i32>(gi.c1_origin.xyz), cascade == 1);
    let prev_origin = select(vec3<i32>(gi.c0_prev_burst.xyz), vec3<i32>(gi.c1_prev_slice.xyz), cascade == 1);
    let spacing = select(gi.c0_origin.w, gi.c1_origin.w, cascade == 1);

    let grid_c = origin + vec3<i32>(lx, ly, lz);
    let tc = vec3<i32>(wrap_coord(grid_c.x, 16), wrap_coord(grid_c.y, 16), wrap_coord(grid_c.z, 8) + cascade * 8);

    // Detect whether this toroidal texel just scrolled into a brand-new world coordinate!
    let in_prev = all(grid_c >= prev_origin) && all(grid_c < prev_origin + vec3<i32>(16, 16, 8));
    let burst = gi.c0_prev_burst.w > 0.5;
    let slice_div = max(u32(gi.sky_horizon_div.w), 1u);
    let cur_slice = u32(gi.c1_prev_slice.w) % slice_div;
    let in_slice = (idx % slice_div) == cur_slice;

    if (!burst && in_prev && !in_slice) {
        // Pass-through copy from src -> dst (keeps untouched probes alive at near-zero cost!)
        textureStore(dst_sh_r, tc, textureLoad(src_sh_r, tc, 0));
        textureStore(dst_sh_g, tc, textureLoad(src_sh_g, tc, 0));
        textureStore(dst_sh_b, tc, textureLoad(src_sh_b, tc, 0));
        textureStore(dst_meta, tc, textureLoad(src_meta, tc, 0));
        return;
    }

    let probe_pos = (vec3<f32>(grid_c) + vec3<f32>(0.5)) * spacing;
    let cell_sz = max(gi.sky_zenith_cell.w, 1.0);
    let base_cell = vec3<i32>(floor(probe_pos / cell_sz));
    let max_ray = spacing * 3.6;

    // Gather up to 32 nearest surfels from the contiguous 3×3×3 neighborhood FIRST for
    // BOTH cascades (`step = 1`, zero skipped `±5u` walls!), then optionally expand to outer
    // `±2` vista cells on Cascade 1 if slots remain — prevents Cascade 1 wall-skipping leaks
    // that previously caused abrupt brightness pops whenever Cascade 0 scrolled by 3.5u!
    var local_idx: array<u32, 32>;
    var local_cnt: u32 = 0u;
    let gather_r2 = (max_ray * 1.10) * (max_ray * 1.10);
    let ord = array<i32, 3>(0, -1, 1);

    for (var iz = 0; iz < 3; iz = iz + 1) {
        let dz = ord[iz];
        for (var iy = 0; iy < 3; iy = iy + 1) {
            let dy = ord[iy];
            for (var ix = 0; ix < 3; ix = ix + 1) {
                if (local_cnt >= 32u) {
                    break;
                }
                let dx = ord[ix];
                let hc = base_cell + vec3<i32>(dx, dy, dz);
                let b = hash_buckets[hash_cell(hc)];
                let start = b.x;
                let cnt = min(b.y, 10u);
                for (var k = 0u; k < cnt; k = k + 1u) {
                    if (local_cnt >= 32u) {
                        break;
                    }
                    let si = surfel_indices[start + k];
                    let sp = surfels[si].pos_radius.xyz;
                    let dv = sp - probe_pos;
                    if (dot(dv, dv) <= gather_r2) {
                        local_idx[local_cnt] = si;
                        local_cnt = local_cnt + 1u;
                    }
                }
            }
        }
    }
    if (cascade == 1 && local_cnt < 32u) {
        let outer = array<vec3<i32>, 18>(
            vec3<i32>( 2, 0, 0), vec3<i32>(-2, 0, 0), vec3<i32>(0,  2, 0), vec3<i32>(0, -2, 0),
            vec3<i32>(0, 0,  2), vec3<i32>(0, 0, -2),
            vec3<i32>( 2,  2, 0), vec3<i32>( 2, -2, 0), vec3<i32>(-2,  2, 0), vec3<i32>(-2, -2, 0),
            vec3<i32>( 2, 0,  2), vec3<i32>(-2, 0,  2), vec3<i32>(0,  2,  2), vec3<i32>(0, -2,  2),
            vec3<i32>( 2, 0, -2), vec3<i32>(-2, 0, -2), vec3<i32>(0,  2, -2), vec3<i32>(0, -2, -2),
        );
        for (var oi = 0; oi < 18; oi = oi + 1) {
            if (local_cnt >= 32u) {
                break;
            }
            let hc = base_cell + outer[oi];
            let b = hash_buckets[hash_cell(hc)];
            let start = b.x;
            let cnt = min(b.y, 6u);
            for (var k = 0u; k < cnt; k = k + 1u) {
                if (local_cnt >= 32u) {
                    break;
                }
                let si = surfel_indices[start + k];
                let sp = surfels[si].pos_radius.xyz;
                let dv = sp - probe_pos;
                if (dot(dv, dv) <= gather_r2) {
                    local_idx[local_cnt] = si;
                    local_cnt = local_cnt + 1u;
                }
            }
        }
    }

    // Per-probe + per-slice deterministic yaw rotation breaks directional aliasing cleanly
    let slice_ang = (gi.c1_prev_slice.w * 0.61803399) * 6.2831853;
    let hash_ang = fract(sin(dot(vec3<f32>(grid_c), vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453) * 6.2831853 + slice_ang;
    let cy = cos(hash_ang);
    let sy = sin(hash_ang);

    var sh_r = vec4<f32>(0.0);
    var sh_g = vec4<f32>(0.0);
    var sh_b = vec4<f32>(0.0);
    var sky_sh_r = vec4<f32>(0.0);
    var sky_sh_g = vec4<f32>(0.0);
    var sky_sh_b = vec4<f32>(0.0);
    var dist_sum = 0.0;
    var dist2_sum = 0.0;
    var sky_hits = 0.0;
    var back_hits = 0.0;

    let sh_norm = 4.0 * 3.14159265 / 16.0;
    let sky_z = gi.sky_zenith_cell.rgb;
    let sky_h = gi.sky_horizon_div.rgb;
    let sky_luma = dot(sky_z, vec3<f32>(0.2126, 0.7152, 0.0722));

    for (var r = 0u; r < 16u; r = r + 1u) {
        let fr = FIB_RAYS[r];
        let dir = vec3<f32>(fr.x * cy - fr.y * sy, fr.x * sy + fr.y * cy, fr.z);

        var best_t = max_ray;
        var best_si: i32 = -1;
        var best_back = false;

        for (var j = 0u; j < local_cnt; j = j + 1u) {
            let si = local_idx[j];
            let sf = surfels[si];
            let sn = sf.normal_emissive.xyz;
            let denom = dot(dir, sn);
            if (abs(denom) < 0.08) {
                continue;
            }
            let t = dot(sf.pos_radius.xyz - probe_pos, sn) / denom;
            if (t <= 0.18 || t >= best_t) {
                continue;
            }
            let hit_p = probe_pos + dir * t;
            let off = hit_p - sf.pos_radius.xyz;
            let rad = sf.pos_radius.w * 1.25;
            if (dot(off, off) <= rad * rad) {
                best_t = t;
                best_si = i32(si);
                best_back = denom > 0.12;
            }
        }

        // Project into L0 + L1 Spherical Harmonics basis: Y0 = 0.282095, Y1 = 0.488603 * dir
        let basis = vec4<f32>(0.282095, 0.488603 * dir.x, 0.488603 * dir.y, 0.488603 * dir.z) * sh_norm;

        if (best_si >= 0) {
            if (best_back) {
                back_hits += 1.0;
            } else {
                let ray_rad = shade_surfel(surfels[u32(best_si)]);
                sh_r += basis * ray_rad.r;
                sh_g += basis * ray_rad.g;
                sh_b += basis * ray_rad.b;
            }
        } else {
            // Open sky miss: accumulate separately so enclosed caves/interiors never leak sky dome!
            let up_t = clamp(dir.z * 0.5 + 0.5, 0.0, 1.0);
            let sky_rad = mix(sky_h * 0.85, sky_z * 1.05, up_t * up_t) * smoothstep(-0.10, 0.35, dir.z) * 0.90;
            sky_sh_r += basis * sky_rad.r;
            sky_sh_g += basis * sky_rad.g;
            sky_sh_b += basis * sky_rad.b;
            sky_hits += 1.0;
        }

        dist_sum += best_t;
        dist2_sum += best_t * best_t;
    }

    let mean_d = dist_sum * (1.0 / 16.0);
    let mean_d2 = dist2_sum * (1.0 / 16.0);
    let sky_open = sky_hits * (1.0 / 16.0);
    // Enclosed room/cave suppression: if >58% of rays hit solid walls/ceilings (or scene sky is dark),
    // attenuate sky-miss radiance to zero so caves never wash out with fake sky light!
    let sky_gate = smoothstep(0.26, 0.62, sky_open) * smoothstep(0.02, 0.14, sky_luma);
    sh_r += sky_sh_r * sky_gate;
    sh_g += sky_sh_g * sky_gate;
    sh_b += sky_sh_b * sky_gate;

    // Reject probes trapped inside solid geometry (> 35% closest hits are backfaces)
    let valid = 1.0 - smoothstep(0.28, 0.45, back_hits * (1.0 / 16.0));
    let new_meta = vec4<f32>(mean_d, mean_d2, sky_open, valid);

    if (burst) {
        textureStore(dst_sh_r, tc, sh_r);
        textureStore(dst_sh_g, tc, sh_g);
        textureStore(dst_sh_b, tc, sh_b);
        textureStore(dst_meta, tc, new_meta);
    } else if (!in_prev) {
        // Seed newly scrolled Cascade 0 & Cascade 1 boundary probes smoothly from previous
        // converged Cascade 1 irradiance so walking across 3.5u / 10.5u toroidal grid boundaries
        // NEVER causes a single-frame brightness jump!
        let seed = sample_prev_c1_sh(probe_pos, cascade == 1);
        let sw = seed.w * select(0.70, 0.55, cascade == 1);
        textureStore(dst_sh_r, tc, mix(sh_r, seed.r, sw));
        textureStore(dst_sh_g, tc, mix(sh_g, seed.g, sw));
        textureStore(dst_sh_b, tc, mix(sh_b, seed.b, sw));
        textureStore(dst_meta, tc, new_meta);
    } else {
        let hyst = 0.94;
        textureStore(dst_sh_r, tc, mix(sh_r, textureLoad(src_sh_r, tc, 0), hyst));
        textureStore(dst_sh_g, tc, mix(sh_g, textureLoad(src_sh_g, tc, 0), hyst));
        textureStore(dst_sh_b, tc, mix(sh_b, textureLoad(src_sh_b, tc, 0), hyst));
        textureStore(dst_meta, tc, mix(new_meta, textureLoad(src_meta, tc, 0), hyst));
    }
}
