// Screen-space ambient occlusion, screen-space contact shadows, 1-bounce SSGI,
// and glossy floor SSR:
// 1. `fs_ao`: half-resolution 12-tap hemisphere SSAO + 6-step depth-buffer contact
//    shadow raymarch toward the key sun (zero bias gap under shoes/props).
// 2. `fs_composite`: depth-aware 3x3 bilateral blur composited onto the multisampled
//    opaque scene colour buffer before blended/water/crystal passes.
// 3. `fs_ssgi`: half-resolution 8-tap hemisphere 1-bounce diffuse color bleed.
// 4. `fs_ssgi_composite`: depth-aware 3x3 bilateral additive bounce composite.
// 5. `fs_ssr`: half-resolution screen-space reflection march gated strictly to
//    upward-facing nearby floor pixels (n.z > 0.82, dist < 38u) -> < 0.2ms.
// 6. `fs_ssr_composite`: 3x3 bilateral soft composite onto the scene colour target.

struct AoUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // xy: full screen size (px), zw: half-res target size (px)
    screen: vec4<f32>,
    // x: radius (world units), y: bias (world units), z: AO strength (0..1), w: fog fade end
    params: vec4<f32>,
    // xyz: unit vector TOWARD key sun light, w: contact shadow strength (0..1)
    sun_dir: vec4<f32>,
    // x: ssr strength (0..1), y: nearest water Z, z: 1 if water Z valid, w: elapsed time
    ssr: vec4<f32>,
};

struct RainInfo {
    rect: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ao: AoUniform;
@group(0) @binding(1) var scene_depth: texture_depth_multisampled_2d;
@group(0) @binding(2) var<uniform> rain_info: RainInfo;
@group(0) @binding(3) var rain_map: texture_2d<f32>;

// Auxiliary bindings:
// - `fs_ssgi` / `fs_ssr`: binding 0 = opaque_resolved, binding 1 = linear_clamp
// - `fs_combined_composite`: binding 0 = ao_view, binding 1 = linear_clamp,
//   binding 2 = gi_view, binding 3 = ssr_view
@group(1) @binding(0) var aux_tex: texture_2d<f32>;
@group(1) @binding(1) var linear_clamp: sampler;
@group(1) @binding(2) var gi_tex: texture_2d<f32>;
@group(1) @binding(3) var ssr_tex: texture_2d<f32>;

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

fn depth_at(px: vec2<i32>) -> f32 {
    let max_px = vec2<i32>(ao.screen.xy) - vec2<i32>(1, 1);
    let c = clamp(px, vec2<i32>(0, 0), max_px);
    return textureLoad(scene_depth, c, 0);
}

fn world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let h = ao.inv_view_proj * ndc;
    return h.xyz / h.w;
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

@fragment
fn fs_ao(in: VsOut) -> @location(0) f32 {
    let full_px = vec2<i32>(in.uv * ao.screen.xy);
    let d = depth_at(full_px);
    if (d <= 0.0) {
        return 1.0;
    }

    let p = world_pos((vec2<f32>(full_px) + 0.5) / ao.screen.xy, d);
    let dist_eye = distance(p, ao.eye.xyz);
    let dist_fade = 1.0 - smoothstep(ao.params.w * 0.45, ao.params.w, dist_eye);
    if (dist_fade <= 0.01) {
        return 1.0;
    }

    let n = reconstruct_normal(full_px, p, d);
    let up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);

    let base_radius = ao.params.x * clamp(0.55 + dist_eye * 0.03, 0.55, 2.2);
    let base_bias = ao.params.y * clamp(0.6 + dist_eye * 0.025, 0.6, 2.5);
    let jitter = ign(floor(in.clip.xy));
    let rot = jitter * 6.2831853;

    // 1. Two-scale 12-tap hemisphere SSAO
    var occ = 0.0;
    let count = 12u;
    for (var i = 0u; i < count; i++) {
        let wide = (i & 1u) != 0u;
        let radius = select(base_radius * 0.65, base_radius * 2.25, wide);
        let bias = select(base_bias, base_bias * 1.8, wide);
        let fi = (f32(i >> 1u) + 0.5) / 6.0;
        let r = sqrt(fi) * radius;
        let theta = f32(i) * 2.3999632 + rot;
        let z = mix(0.20, 0.85, 1.0 - fi);
        let xy = sqrt(max(1.0 - z * z, 0.0));
        let dir = t * (cos(theta) * xy) + b * (sin(theta) * xy) + n * z;
        let sample_world = p + dir * r;

        let clip = ao.view_proj * vec4<f32>(sample_world, 1.0);
        if (clip.w <= 0.0) {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) {
            continue;
        }
        let sd = depth_at(vec2<i32>(suv * ao.screen.xy));
        if (sd <= 0.0) {
            continue;
        }
        let occluder = world_pos(suv, sd);
        let v = occluder - p;
        let vlen = length(v);
        if (vlen > bias && vlen < radius * 1.45) {
            let vn = dot(v / vlen, n);
            if (vn > 0.14) {
                let range = 1.0 - smoothstep(radius * 0.35, radius * 1.45, vlen);
                let scale_w = select(1.15, 0.85, wide);
                occ += clamp((vn - 0.14) / 0.86, 0.0, 1.0) * range * scale_w;
            }
        }
    }
    let ao_vis = 1.0 - clamp(occ / f32(count) * 2.45, 0.0, 1.0) * dist_fade;

    // 2. Screen-Space Contact Shadows: short 6-step raymarch toward the key sun
    //    for nearby sun-facing pixels (< 36u), eliminating shadow-map bias gaps
    //    beneath Rayman's shoes, gems, pillars, and small props.
    var contact_occ = 0.0;
    let sun_l = ao.sun_dir.xyz;
    let cs_strength = ao.sun_dir.w;
    if (cs_strength > 0.01 && dist_eye < 36.0 && dot(n, sun_l) > 0.08) {
        let cs_fade = (1.0 - smoothstep(22.0, 36.0, dist_eye)) * smoothstep(0.08, 0.28, dot(n, sun_l));
        let max_len = clamp(0.85 + dist_eye * 0.016, 0.85, 1.65);
        let step_len = max_len / 6.0;
        let origin = p + n * (0.04 + dist_eye * 0.002);
        for (var s = 0u; s < 6u; s++) {
            let march_d = (f32(s) + 0.35 + jitter * 0.65) * step_len;
            let ray_p = origin + sun_l * march_d;
            let clip = ao.view_proj * vec4<f32>(ray_p, 1.0);
            if (clip.w <= 0.0) {
                break;
            }
            let ndc = clip.xyz / clip.w;
            let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) {
                break;
            }
            let sd = depth_at(vec2<i32>(suv * ao.screen.xy));
            if (sd <= 0.0) {
                continue;
            }
            // Reversed-Z: sd > ndc.z means scene geometry is closer to camera than the ray sample
            if (sd > ndc.z) {
                let occ_p = world_pos(suv, sd);
                let ray_dist = distance(ray_p, ao.eye.xyz);
                let occ_dist = distance(occ_p, ao.eye.xyz);
                let thickness = ray_dist - occ_dist;
                if (thickness > 0.03 && thickness < 0.65) {
                    let hit_w = (1.0 - f32(s) / 6.5) * (1.0 - smoothstep(0.32, 0.65, thickness));
                    contact_occ = max(contact_occ, hit_w);
                    break;
                }
            }
        }
        contact_occ *= cs_strength * cs_fade;
    }

    return clamp(ao_vis * (1.0 - contact_occ * 0.45), 0.0, 1.0);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let d0 = depth_at(px);
    if (d0 <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let texel = 1.0 / ao.screen.zw;
    var sum = 0.0;
    var wsum = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let off = vec2<f32>(f32(dx), f32(dy));
            let suv = clamp(in.uv + off * texel, vec2<f32>(0.001), vec2<f32>(0.999));
            let sample_ao = textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).r;
            let sd = depth_at(px + vec2<i32>(dx * 2, dy * 2));
            let dz = abs(sd - d0) / max(d0, 1e-4);
            let spatial = select(1.0, 0.65, dx != 0 || dy != 0);
            let w = spatial * exp(-dz * 22.0);
            sum += sample_ao * w;
            wsum += w;
        }
    }
    let smooth_ao = sum / max(wsum, 1e-4);
    let dark = clamp((1.0 - smooth_ao) * ao.params.z, 0.0, 0.72);
    return vec4<f32>(0.0, 0.0, 0.0, dark);
}

// ---- 1-Bounce Screen-Space Global Illumination (Half-Resolution) -----------
// 8-tap golden-angle hemisphere bounce gather reading `opaque_resolved` (`aux_tex`)
// and `scene_depth`. Transfers subtle indirect color bleed from sunlit meadows,
// colored carpets, lava, emerald acid, and glowing crystals onto nearby walls,
// floors, and characters while preserving deep shadow contrast.

@fragment
fn fs_ssgi(in: VsOut) -> @location(0) vec4<f32> {
    let full_px = vec2<i32>(in.uv * ao.screen.xy);
    let d = depth_at(full_px);
    if (d <= 0.0) {
        return vec4<f32>(0.0);
    }

    let p = world_pos((vec2<f32>(full_px) + 0.5) / ao.screen.xy, d);
    let dist_eye = distance(p, ao.eye.xyz);
    let dist_fade = 1.0 - smoothstep(46.0, 86.0, dist_eye);
    if (dist_fade <= 0.01) {
        return vec4<f32>(0.0);
    }

    let self_col = textureSampleLevel(aux_tex, linear_clamp, in.uv, 0.0).rgb;
    let self_luma = dot(self_col, vec3<f32>(0.2126, 0.7152, 0.0722));
    // Keep pitch-black caves dark and avoid blowing out already-bright sunlit peaks
    let dark_gate = smoothstep(0.012, 0.14, self_luma);
    if (dark_gate <= 0.01) {
        return vec4<f32>(0.0);
    }
    let headroom = 1.0 - smoothstep(0.60, 1.65, self_luma) * 0.62;
    let max_c = max(self_col.r, max(self_col.g, self_col.b));
    let recv_tint = clamp(self_col / max(max_c, 0.16), vec3<f32>(0.22), vec3<f32>(1.0));
    let recv_albedo = mix(vec3<f32>(0.78), recv_tint, 0.62) * dark_gate * headroom;

    let n = reconstruct_normal(full_px, p, d);
    let up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);

    let rot = ign(floor(in.clip.xy)) * 6.2831853;
    let dist_scale = clamp(0.65 + dist_eye * 0.024, 0.65, 1.85);
    var gi = vec3<f32>(0.0);
    let taps = 8u;
    for (var i = 0u; i < taps; i++) {
        let fi = (f32(i) + 0.5) / f32(taps);
        let radius = mix(1.4, 12.0, fi * fi) * dist_scale;
        let theta = f32(i) * 2.3999632 + rot;
        let z = mix(0.28, 0.86, 1.0 - fi);
        let xy = sqrt(max(1.0 - z * z, 0.0));
        let dir = t * (cos(theta) * xy) + b * (sin(theta) * xy) + n * z;
        let sample_world = p + dir * radius;

        let clip = ao.view_proj * vec4<f32>(sample_world, 1.0);
        if (clip.w <= 0.0) {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(suv < vec2<f32>(0.005)) || any(suv > vec2<f32>(0.995))) {
            continue;
        }
        let sd = depth_at(vec2<i32>(suv * ao.screen.xy));
        if (sd <= 0.0) {
            continue;
        }
        let sender = world_pos(suv, sd);
        let v = sender - p;
        let vlen = length(v);
        let max_range = radius * 1.85;
        if (vlen > 0.30 && vlen < max_range) {
            let cos_r = dot(v / vlen, n);
            if (cos_r > 0.08) {
                let att = (1.0 - smoothstep(radius * 0.35, max_range, vlen)) / (1.0 + vlen * 0.22);
                let raw_rad = textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).rgb;
                // Compress extreme HDR fireflies so indirect bounce never shimmers
                let rad = raw_rad / (vec3<f32>(1.0) + max(raw_rad - vec3<f32>(1.15), vec3<f32>(0.0)) * 0.8);
                // Mild chroma boost so colored grass/carpet/lava/crystal bounce reads clearly
                let rl = dot(rad, vec3<f32>(0.2126, 0.7152, 0.0722));
                let bounce = max(mix(vec3<f32>(rl), rad, 1.30), vec3<f32>(0.0));
                gi += bounce * cos_r * att;
            }
        }
    }

    gi = (gi / f32(taps)) * recv_albedo * 0.56 * dist_fade;
    gi = gi / (vec3<f32>(1.0) + gi * 0.90);
    return vec4<f32>(gi, 1.0);
}

@fragment
fn fs_ssgi_composite(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let d0 = depth_at(px);
    if (d0 <= 0.0) {
        return vec4<f32>(0.0);
    }
    // Slightly wider 1.45-texel depth-aware bilateral blur smooths out half-res IGN taps cleanly
    let texel = 1.45 / ao.screen.zw;
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let off = vec2<f32>(f32(dx), f32(dy));
            let suv = clamp(in.uv + off * texel, vec2<f32>(0.001), vec2<f32>(0.999));
            let s = textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).rgb;
            let sd = depth_at(px + vec2<i32>(dx * 3, dy * 3));
            let dz = abs(sd - d0) / max(d0, 1e-4);
            let spatial = select(1.0, 0.70, dx != 0 || dy != 0);
            let w = spatial * exp(-dz * 18.0);
            sum += s * w;
            wsum += w;
        }
    }
    return vec4<f32>(sum / max(wsum, 1e-4), 1.0);
}

// ---- Glossy Floor & Rain-Puddle Screen-Space Reflections (Half-Resolution) --
// Strictly gated to upward-facing floor pixels (`n.z > 0.82`) within 38 units
// so walls, ceilings, characters, and sky exit immediately with zero raymarch cost.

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

fn ao_puddle_mask(p: vec3<f32>, moss_mask: f32) -> f32 {
    if (rain_info.params.y <= 0.005 || moss_mask > 0.95) {
        return 0.0;
    }
    let e0 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy) - p.z);
    let e1 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy + vec2<f32>(0.65, 0.0)) - p.z);
    let e2 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy - vec2<f32>(0.65, 0.0)) - p.z);
    let e3 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy + vec2<f32>(0.0, 0.65)) - p.z);
    let e4 = 1.0 - smoothstep(0.38, 1.35, ao_sky_z_at(p.xy - vec2<f32>(0.0, 0.65)) - p.z);
    let sky_exp = e0 * 0.40 + (e1 + e2 + e3 + e4) * 0.15;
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
    let base_strength = ao.ssr.x;
    if (base_strength <= 0.01 && rain_info.params.y <= 0.01) {
        return vec4<f32>(0.0);
    }
    let full_px = vec2<i32>(in.uv * ao.screen.xy);
    let d = depth_at(full_px);
    if (d <= 0.0) {
        return vec4<f32>(0.0);
    }
    let p = world_pos((vec2<f32>(full_px) + 0.5) / ao.screen.xy, d);
    let to_eye = ao.eye.xyz - p;
    let dist_eye = length(to_eye);
    if (dist_eye > 38.0 || dist_eye < 0.4) {
        return vec4<f32>(0.0);
    }
    let n = reconstruct_normal(full_px, p, d);
    // Only glossy upward-facing floors (stone, marble, tiles, wet banks, ice, puddles)
    if (n.z < 0.82) {
        return vec4<f32>(0.0);
    }
    let view = to_eye / dist_eye;
    let ndv = clamp(dot(n, view), 0.0, 1.0);
    // Suppress floor SSR on green moss / grass pixels so organic turf stays matte.
    let floor_col = textureSampleLevel(aux_tex, linear_clamp, in.uv, 0.0).rgb;
    let moss_excess = floor_col.g - max(floor_col.r * 0.96, floor_col.b * 0.94);
    let moss_mask = smoothstep(0.015, 0.085, moss_excess) * smoothstep(0.10, 0.28, floor_col.g);
    let puddle = ao_puddle_mask(p, moss_mask);
    if (ndv > 0.88 && puddle < 0.10) {
        return vec4<f32>(0.0);
    }
    // Boost glossiness automatically in the capillary wet zone right next to waterlines & rain puddles
    var eff_strength = base_strength;
    if (ao.ssr.z > 0.5) {
        let above_w = p.z - ao.ssr.y;
        if (above_w > -0.25 && above_w < 1.15) {
            eff_strength = max(eff_strength, 0.58 * (1.0 - smoothstep(0.05, 1.15, above_w)));
        }
    }
    eff_strength = max(eff_strength * (1.0 - moss_mask), puddle * 0.86);
    if (eff_strength <= 0.01) {
        return vec4<f32>(0.0);
    }
    let refl_n = normalize(mix(n, vec3<f32>(0.0, 0.0, 1.0), puddle * 0.90));
    let refl = reflect(-view, refl_n);
    if (refl.z < -0.05) {
        return vec4<f32>(0.0);
    }

    let jitter = ign(floor(in.clip.xy));
    let max_ray = clamp(12.0 + dist_eye * 0.35, 12.0, 24.0);
    let origin = p + n * 0.06;
    var hit_uv = vec2<f32>(0.0);
    var hit_t = 0.0;
    var found = false;
    var prev_t = 0.0;

    // 12 accelerating raymarch steps + 3 binary refinement steps
    for (var i = 1u; i <= 12u; i++) {
        let frac = (f32(i) - 0.5 + jitter * 0.5) / 12.0;
        let t = max_ray * frac * frac;
        let ray_p = origin + refl * t;
        let clip = ao.view_proj * vec4<f32>(ray_p, 1.0);
        if (clip.w <= 0.0) {
            break;
        }
        let ndc = clip.xyz / clip.w;
        let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(suv < vec2<f32>(0.005)) || any(suv > vec2<f32>(0.995))) {
            break;
        }
        let sd = depth_at(vec2<i32>(suv * ao.screen.xy));
        if (sd <= 0.0) {
            prev_t = t;
            continue;
        }
        if (sd > ndc.z) {
            let occ_p = world_pos(suv, sd);
            let thick = distance(ray_p, ao.eye.xyz) - distance(occ_p, ao.eye.xyz);
            if (thick > 0.0 && thick < 1.35 + t * 0.14) {
                // Binary search refinement between prev_t and t
                var lo = prev_t;
                var hi = t;
                var best_uv = suv;
                for (var b = 0u; b < 3u; b++) {
                    let mid = 0.5 * (lo + hi);
                    let mp = origin + refl * mid;
                    let mc = ao.view_proj * vec4<f32>(mp, 1.0);
                    let mndc = mc.xyz / max(mc.w, 1e-5);
                    let muv = vec2<f32>(mndc.x * 0.5 + 0.5, 0.5 - mndc.y * 0.5);
                    let msd = depth_at(vec2<i32>(muv * ao.screen.xy));
                    if (msd > mndc.z) {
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
    if (!found) {
        return vec4<f32>(0.0);
    }

    let hit_col = textureSampleLevel(aux_tex, linear_clamp, hit_uv, 0.0).rgb;
    let edge = min(min(hit_uv.x, 1.0 - hit_uv.x), min(hit_uv.y, 1.0 - hit_uv.y));
    let edge_fade = smoothstep(0.01, 0.14, edge);
    let ray_fade = 1.0 - smoothstep(max_ray * 0.45, max_ray, hit_t);
    let dist_fade = 1.0 - smoothstep(24.0, 38.0, dist_eye);
    let fresnel = mix(pow(1.0 - ndv, 3.2), 0.14 + 0.86 * pow(1.0 - ndv, 2.8), puddle);
    let floor_mask = smoothstep(0.82, 0.94, n.z);
    let max_alpha = mix(0.44, 0.66, puddle);
    let alpha = clamp(eff_strength * fresnel * edge_fade * ray_fade * dist_fade * floor_mask * mix(0.72, 1.05, puddle), 0.0, max_alpha);
    // Clamp fireflies so HDR blooms stay smooth and satin-glossy
    let safe_col = hit_col / (vec3<f32>(1.0) + max(hit_col - vec3<f32>(1.8), vec3<f32>(0.0)) * 0.5);
    return vec4<f32>(safe_col * alpha, alpha);
}

// ---- Unified Full-Res Bilateral Composite (AO + SSGI + SSR in 1 pass) -------
// Replaces 3 separate full-res 4× MSAA Rgba16Float passes (27 depth loads + 3
// framebuffer round-trips) with ONE single pass and a shared 5-tap depth-aware
// diamond bilateral filter (5 depth loads total -> ~3× faster).
// Premultiplied blend: dst * (1 - dark) * (1 - ssr.a) + gi + ssr.rgb.
@fragment
fn fs_combined_composite(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let d0 = depth_at(px);
    if (d0 <= 0.0) {
        return vec4<f32>(0.0);
    }

    let texel = 1.15 / ao.screen.zw;
    let use_ssr = ao.ssr.x > 0.01;
    let offs = array<vec2<f32>, 5>(
        vec2<f32>( 0.0,  0.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let d_offs = array<vec2<i32>, 5>(
        vec2<i32>( 0,  0),
        vec2<i32>(-2, -2),
        vec2<i32>( 2, -2),
        vec2<i32>(-2,  2),
        vec2<i32>( 2,  2),
    );

    var ao_sum = 0.0;
    var gi_sum = vec3<f32>(0.0);
    var ssr_sum = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        let suv = clamp(in.uv + offs[i] * texel, vec2<f32>(0.001), vec2<f32>(0.999));
        let sd = select(depth_at(px + d_offs[i]), d0, i == 0);
        let dz = abs(sd - d0) / max(d0, 1e-4);
        let spatial = select(0.72, 1.0, i == 0);
        let w = spatial * exp(-dz * 20.0);
        ao_sum += textureSampleLevel(aux_tex, linear_clamp, suv, 0.0).r * w;
        gi_sum += textureSampleLevel(gi_tex, linear_clamp, suv, 0.0).rgb * w;
        if (use_ssr) {
            ssr_sum += textureSampleLevel(ssr_tex, linear_clamp, suv, 0.0) * w;
        }
        wsum += w;
    }
    let inv_w = 1.0 / max(wsum, 1e-4);
    let smooth_ao = ao_sum * inv_w;
    let smooth_gi = gi_sum * inv_w;
    let smooth_ssr = ssr_sum * inv_w;

    let dark = clamp((1.0 - smooth_ao) * ao.params.z, 0.0, 0.72);
    let out_a = 1.0 - (1.0 - dark) * (1.0 - clamp(smooth_ssr.a, 0.0, 0.60));
    let out_rgb = smooth_gi + smooth_ssr.rgb;
    return vec4<f32>(out_rgb, out_a);
}
