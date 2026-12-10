// Screen-space ambient occlusion (two passes):
// 1. `fs_ao`: half-resolution hemisphere SSAO from the opaque pass's reverse-Z
//    depth buffer, reconstructing edge-safe normals from minimum-delta neighbors
//    and rotating a 12-tap kernel per pixel via Interleaved Gradient Noise.
// 2. `fs_composite`: depth-aware 3x3 bilateral blur composited as subtle dark
//    occlusion directly onto the multisampled scene colour target before the
//    blended/water/glow pass.

struct AoUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // xy: full screen size (px), zw: half-res AO target size (px)
    screen: vec4<f32>,
    // x: radius (world units), y: bias (world units), z: strength (0..1), w: fog fade end
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ao: AoUniform;
@group(0) @binding(1) var scene_depth: texture_depth_multisampled_2d;

// Pass 2 bindings (composite)
@group(1) @binding(0) var ao_tex: texture_2d<f32>;
@group(1) @binding(1) var linear_clamp: sampler;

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

// Reconstruct world normal using minimum-depth-delta neighbors so object
// silhouettes do not produce false normals or dark halos.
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
    // Fade AO smoothly at far distance so distant mountains stay crisp
    let dist_fade = 1.0 - smoothstep(ao.params.w * 0.45, ao.params.w, dist_eye);
    if (dist_fade <= 0.01) {
        return 1.0;
    }

    let n = reconstruct_normal(full_px, p, d);
    // Orthonormal tangent basis around the surface normal
    let up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);

    let base_radius = ao.params.x * clamp(0.55 + dist_eye * 0.03, 0.55, 2.2);
    let base_bias = ao.params.y * clamp(0.6 + dist_eye * 0.025, 0.6, 2.5);
    let rot = ign(floor(in.clip.xy)) * 6.2831853;

    // Two-scale 12-tap hemisphere kernel:
    // - Even taps: tight contact radius (under shoes, mushroom stems, wooden planks)
    // - Odd taps: wide architectural radius (cliff overhangs, giant tree trunks, cave arches)
    var occ = 0.0;
    let count = 12u;
    for (var i = 0u; i < count; i++) {
        let wide = (i & 1u) != 0u;
        let radius = select(base_radius * 0.65, base_radius * 2.25, wide);
        let bias = select(base_bias, base_bias * 1.8, wide);
        let fi = (f32(i >> 1u) + 0.5) / 6.0;
        let r = sqrt(fi) * radius;
        let theta = f32(i) * 2.3999632 + rot;
        // Hemisphere elevation: higher samples near centre, lower near rim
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
        // Occluder must lie within radius and in front of the surface plane
        if (vlen > bias && vlen < radius * 1.45) {
            let vn = dot(v / vlen, n);
            if (vn > 0.14) {
                let range = 1.0 - smoothstep(radius * 0.35, radius * 1.45, vlen);
                let scale_w = select(1.15, 0.85, wide);
                occ += clamp((vn - 0.14) / 0.86, 0.0, 1.0) * range * scale_w;
            }
        }
    }

    let raw = clamp(occ / f32(count) * 2.45, 0.0, 1.0);
    return 1.0 - raw * dist_fade;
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
    // 3x3 depth-aware bilateral filter over the half-res AO buffer
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let off = vec2<f32>(f32(dx), f32(dy));
            let suv = clamp(in.uv + off * texel, vec2<f32>(0.001), vec2<f32>(0.999));
            let sample_ao = textureSampleLevel(ao_tex, linear_clamp, suv, 0.0).r;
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
    // Darken scene colour via standard alpha blending: rgb = 0, a = dark
    return vec4<f32>(0.0, 0.0, 0.0, dark);
}
