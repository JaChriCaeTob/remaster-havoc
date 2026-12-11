// Modern water: a physically based surface in place of the original water
// texture. Waves come from layered gradient noise that drifts along the
// original's scroll direction, ripples from a simulated height field
// (ripples.wgsl), reflections from a mirrored render of the level, and the
// depth buffer gives how much water lies in front of what is behind, for
// absorption and shore foam. Output is premultiplied alpha, in gamma space
// like the rest of the level.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    time: vec4<f32>,
    fog_color: vec4<f32>,
    fog: vec4<f32>,
    background: vec4<f32>,
    clip: vec4<f32>,
};

struct Material {
    scroll: vec4<f32>,
    params: vec4<u32>,
    // rgb: the water's colour, a: clarity (units seen into the water)
    water: vec4<f32>,
    // x: wave strength, y: 1.0 when bubbling opaque toxic acid
    water2: vec4<f32>,
};

struct Water {
    inv_view_proj: mat4x4<f32>,
    // xyz: normal, w: distance of the plane the reflection was rendered for
    reflect_plane: vec4<f32>,
    // xy: world position of the ripple field's corner, z: its size in
    // units, w: one texel in field coordinates
    ripples: vec4<f32>,
    // xy: viewport size in pixels, z: 1 when there is a reflection texture
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(2) @binding(0) var<uniform> water: Water;
@group(2) @binding(1) var scene_depth: texture_depth_multisampled_2d;
@group(2) @binding(2) var reflection: texture_2d<f32>;
@group(2) @binding(3) var ripple_field: texture_2d<f32>;
@group(2) @binding(4) var linear_clamp: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    @location(4) weights: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) world: vec3<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = camera.view_proj * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0;
    out.world = v.position;
    return out;
}

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

// Integer-based 2D gradient hash: immune to float32 precision collapse at large
// world coordinates (unlike polynomial float hashes which degrade into square grids).
fn hash2(p: vec2<i32>) -> vec2<f32> {
    let h = pcg(bitcast<u32>(p.x) ^ pcg(bitcast<u32>(p.y) + 0x9e3779b9u));
    let angle = f32(h) * (6.28318530718 / 4294967296.0);
    return vec2<f32>(cos(angle), sin(angle));
}

// Gradient noise with its derivatives: (value, d/dx, d/dy).
fn noised(p: vec2<f32>) -> vec3<f32> {
    let fl = floor(p);
    let i = vec2<i32>(fl);
    let f = p - fl;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = hash2(i);
    let gb = hash2(i + vec2<i32>(1, 0));
    let gc = hash2(i + vec2<i32>(0, 1));
    let gd = hash2(i + vec2<i32>(1, 1));
    let va = dot(ga, f);
    let vb = dot(gb, f - vec2<f32>(1.0, 0.0));
    let vc = dot(gc, f - vec2<f32>(0.0, 1.0));
    let vd = dot(gd, f - vec2<f32>(1.0, 1.0));
    let value = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * (va - vb - vc + vd);
    let d = ga + u.x * (gb - ga) + u.y * (gc - ga) + u.x * u.y * (ga - gb - gc + gd)
        + du * (u.yx * (va - vb - vc + vd) + vec2<f32>(vb, vc) - va);
    return vec3<f32>(value, d);
}

// Slope (dh/dx, dh/dy) of the wave height at p, in units per unit.
// Each octave is rotated by a non-axis-aligned angle so swells never align to a grid.
// `footprint` is a pixel's size on the surface: waves smaller than a pixel
// fade out instead of flickering.
fn wave_slope(p: vec2<f32>, t: f32, footprint: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    // Smooth natural wavelengths from ~6 units down to ~0.65, gently drifting (~3–6 deg surface tilt)
    var freqs = array<f32, 4>(0.16, 0.36, 0.78, 1.55);
    var amps = array<f32, 4>(0.26, 0.13, 0.060, 0.026);
    var drift = array<vec2<f32>, 4>(
        vec2<f32>(0.26, 0.11),
        vec2<f32>(-0.20, 0.29),
        vec2<f32>(0.38, -0.32),
        vec2<f32>(-0.48, -0.40),
    );
    var cos_a = array<f32, 4>(1.0, 0.8, 0.28, -0.352);
    var sin_a = array<f32, 4>(0.0, 0.6, 0.96, 0.936);
    for (var i = 0; i < 4; i++) {
        let c = cos_a[i];
        let s = sin_a[i];
        let pr = vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
        let n = noised(pr * freqs[i] + drift[i] * t * freqs[i] * 1.45 + vec2<f32>(f32(i) * 19.7, f32(i) * 7.3));
        let visible = 1.0 - smoothstep(0.12, 0.42, freqs[i] * footprint);
        // rotate gradient back into world XY
        let g = vec2<f32>(c * n.y + s * n.z, -s * n.y + c * n.z);
        slope += g * amps[i] * freqs[i] * visible;
    }
    return slope;
}

// Waves carried along a flow (units per second) without stretching: two
// copies advected over overlapping cycles, cross-faded.
fn flowing_slope(p: vec2<f32>, flow: vec2<f32>, t: f32, footprint: f32) -> vec2<f32> {
    let cycle = 2.0;
    let a = fract(t / cycle);
    let b = fract(t / cycle + 0.5);
    let wa = 1.0 - abs(1.0 - 2.0 * a);
    let s0 = wave_slope(p - flow * a * cycle, t, footprint);
    let s1 = wave_slope(p - flow * b * cycle + vec2<f32>(7.1, 3.3), t, footprint);
    return s0 * wa + s1 * (1.0 - wa);
}

fn ripple_height(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(ripple_field, linear_clamp, uv, 0.0).x;
}

// Single Voronoi layer of animated boiling acid bubbles: each cell swells a
// glossy dome, then bursts into a glowing expanding ring.
// Returns (dome_height, ring_glow, dome_grad.x, dome_grad.y).
fn bubble_layer(p: vec2<f32>, t: f32, cell_scale: f32, speed: f32, seed_offset: u32) -> vec4<f32> {
    let q = p * cell_scale;
    let base = vec2<i32>(floor(q));
    var dome = 0.0;
    var ring = 0.0;
    var grad = vec2<f32>(0.0);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let cell = base + vec2<i32>(dx, dy);
            let h0 = pcg(bitcast<u32>(cell.x) ^ pcg(bitcast<u32>(cell.y) + seed_offset));
            let h1 = pcg(h0 ^ 0x517cc1b7u);
            let h2 = pcg(h1 ^ 0x9e3779b9u);
            let h3 = pcg(h2 ^ 0x85ebca6bu);
            // ~58% of cells actively bubble so clusters feel organic, not grid-like.
            if ((h0 & 0xffu) > 148u) {
                continue;
            }
            let ox = 0.16 + 0.68 * (f32(h1 & 0xffffu) / 65535.0);
            let oy = 0.16 + 0.68 * (f32(h1 >> 16u) / 65535.0);
            let cycle = 1.9 + 1.8 * (f32(h2 & 0xffffu) / 65535.0);
            let phase0 = f32(h2 >> 16u) / 65535.0;
            let phase = fract(t * speed / cycle + phase0);
            let max_r = 0.17 + 0.16 * (f32(h3 & 0xffffu) / 65535.0);
            let center = vec2<f32>(cell) + vec2<f32>(ox, oy);
            let delta = q - center;
            let dist = length(delta);

            if (phase < 0.72) {
                // Swelling glossy bubble dome.
                let grow = phase / 0.72;
                let r = max_r * sin(grow * 1.5707963);
                if (dist < r && r > 0.005) {
                    let u = dist / r;
                    let h = sqrt(max(1.0 - u * u, 0.0)) * smoothstep(0.0, 0.18, grow);
                    if (h > dome) {
                        dome = h;
                        grad = (delta / max(dist, 1e-4)) * (u / max(h, 0.28)) * smoothstep(0.0, 0.18, grow);
                    }
                    // Bright glowing rim just before popping.
                    ring = max(ring, smoothstep(0.62, 0.96, u) * smoothstep(0.35, 0.72, grow) * 0.75);
                }
            } else if (phase < 0.96) {
                // Pop! Expanding toxic foam ring that fades cleanly.
                let pop = (phase - 0.72) / 0.24;
                let r_ring = max_r * (0.95 + 0.65 * pop);
                let width = 0.045 + 0.035 * (1.0 - pop);
                let band = 1.0 - smoothstep(0.0, width, abs(dist - r_ring));
                ring = max(ring, band * (1.0 - pop) * (1.0 - pop) * 1.25);
            }
        }
    }
    return vec4<f32>(dome, ring, grad.x, grad.y);
}

fn shade_acid(
    in: VertexOut,
    t: f32,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    flow: vec2<f32>,
    slope: vec2<f32>,
    ripple: f32,
    footprint: f32,
    below: f32,
    thickness: f32,
) -> vec4<f32> {
    let base_col = material.water.rgb;
    let drift = flow * 0.45 + vec2<f32>(0.22, -0.15);

    // Domain-warped swirling toxic convection currents (thick viscous magma/acid look).
    let warp_uv = in.world.xy * 0.24 + drift * t * 0.18;
    let w1 = noised(warp_uv).yz;
    let w2 = noised(in.world.xy * 0.48 - drift * t * 0.24 + w1 * 0.85).yz;
    let swirl_p = in.world.xy * 0.34 + w1 * 0.65 + w2 * 0.35 + drift * t * 0.12;
    let swirl = noised(swirl_p).x * 0.5 + 0.5;
    let veins = pow(clamp(1.0 - abs(noised(swirl_p * 1.75 + vec2<f32>(t * 0.14, -t * 0.11)).x) * 2.4, 0.0, 1.0), 2.4);

    // Two rotated Voronoi scales of animated boiling & popping bubbles (distance-faded against aliasing).
    let b_vis_big = 1.0 - smoothstep(0.18, 0.55, footprint);
    let b_vis_small = 1.0 - smoothstep(0.07, 0.26, footprint);
    let p_rot = vec2<f32>(0.8 * in.world.x - 0.6 * in.world.y, 0.6 * in.world.x + 0.8 * in.world.y);
    let b_big = bubble_layer(in.world.xy - drift * t * 0.22, t, 0.52, 1.0, 0x13579bdfu) * b_vis_big;
    let b_small = bubble_layer(p_rot + drift * t * 0.16, t, 1.15, 1.35, 0x2468ace1u) * b_vis_small;

    let dome = max(b_big.x, b_small.x * 0.85);
    let pop_ring = clamp(b_big.y + b_small.y * 0.85, 0.0, 1.4);
    let bubble_grad = b_big.zw * 0.42 + vec2<f32>(0.8 * b_small.z + 0.6 * b_small.w, -0.6 * b_small.z + 0.8 * b_small.w) * 0.32;

    // Perturbed viscous acid normal combining GPU ripples, flowing waves, and bubble domes.
    let normal = normalize(n_geo + vec3<f32>(-(slope * 0.85 + bubble_grad), 0.0));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let fresnel = clamp(0.08 + 0.72 * pow(1.0 - ndv, 3.2), 0.08, 0.80);

    // Glossy toxic highlight on ripples, waves, and bubble domes.
    let light_dir = normalize(vec3<f32>(0.24, 0.18, 0.95));
    let half_v = normalize(light_dir + view);
    let ndh = max(dot(normal, half_v), 0.0);
    let spec = pow(ndh, 96.0) * (0.75 + dome * 1.4) + pow(ndh, 22.0) * 0.18;

    // Rich dark-jade depths -> vivid radioactive emerald -> incandescent chartreuse veins.
    let deep_col = base_col * vec3<f32>(0.10, 0.24, 0.12);
    let mid_col = base_col * vec3<f32>(0.65, 1.05, 0.45);
    let glow_col = vec3<f32>(0.76, 1.45, 0.18);
    let foam_col = vec3<f32>(0.92, 1.55, 0.38);

    // Rapid opaque extinction: completely hides canyon floors & submerged platform legs!
    let depth_fade = 1.0 - exp(-thickness / 0.24);
    let shore_edge = (1.0 - smoothstep(0.0, 0.65, below)) * smoothstep(0.0, 0.03, below);
    let shore_froth = shore_edge * smoothstep(0.28, 0.72, swirl + veins * 0.45);

    var rgb = mix(deep_col, mid_col, smoothstep(0.18, 0.82, swirl));
    rgb = mix(rgb, glow_col, clamp(veins * 0.68 + shore_edge * 0.55, 0.0, 0.92));

    // Subsurface glow inside raised bubble domes + popping acid rings + GPU ripple wakes!
    let dome_glow = dome * (0.55 + 0.45 * (1.0 - ndv));
    let ripple_glow = smoothstep(0.03, 0.22, ripple) * 0.95;
    rgb += glow_col * (dome_glow * 0.58 + ripple_glow * 0.65);
    rgb = mix(rgb, foam_col, clamp(pop_ring * 0.65 + shore_froth * 0.72, 0.0, 0.90));

    // Subtle green-tinted Fresnel sheen + specular highlights on bubbles and waves.
    let refl_tint = max(camera.fog_color.rgb * 0.45, vec3<f32>(0.08, 0.20, 0.08)) + vec3<f32>(0.08, 0.28, 0.06);
    rgb = mix(rgb, refl_tint, fresnel * 0.38) + vec3<f32>(0.88, 1.35, 0.48) * spec;

    // Fully opaque almost immediately away from the 2cm shoreline feather so nothing
    // underneath (canyon floors, submerged geometry) ever peeks through!
    let alpha = clamp(max(smoothstep(0.0, 0.05, below), depth_fade), 0.0, 1.0);
    // For deep open pools where `below` is huge, force 100% solid alpha.
    let solid_alpha = select(alpha, 1.0, below > 0.14);
    var out_rgb = rgb * solid_alpha;
    out_rgb = mix(out_rgb, fog_tint(in.world) * solid_alpha, fog_amount(in.world));
    return vec4<f32>(out_rgb, solid_alpha);
}

fn fog_amount(world: vec3<f32>) -> f32 {
    if (camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let to_pt = world - camera.eye.xyz;
    let d = length(to_pt);
    let f = camera.fog;
    var t = select(0.0, 1.0, d >= f.x);
    if (f.y > f.x) {
        t = clamp((d - f.x) / (f.y - f.x), 0.0, 1.0);
    }
    var amount = mix(f.z, f.w, t);
    if (camera.time.y > 0.5) {
        let ray_up = to_pt.z / max(d, 0.001);
        let sky_clear = 1.0 - smoothstep(0.16, 0.48, ray_up);
        let dist_mist = smoothstep(22.0, 110.0, d);
        let below_eye = clamp((camera.eye.z - world.z + 6.0) / 36.0, 0.25, 1.15);
        let height_mist = dist_mist * below_eye * 0.30 * sky_clear;
        let far_t = smoothstep(38.0, 145.0, d);
        let horizon_veil = (1.0 - exp(-3.4 * far_t * far_t)) * 0.96 * sky_clear;
        let extra = clamp(height_mist + horizon_veil * (1.0 - height_mist), 0.0, 0.96);
        amount = clamp(amount + extra * (1.0 - amount), 0.0, 0.98);
    }
    return amount;
}

fn fog_tint(world: vec3<f32>) -> vec3<f32> {
    if (camera.time.y > 0.5 && camera.background.a > 0.5) {
        let d = distance(world, camera.eye.xyz);
        let bg_luma = dot(camera.background.rgb, vec3<f32>(0.299, 0.587, 0.114));
        if (bg_luma > 0.02) {
            return mix(camera.fog_color.rgb, camera.background.rgb, smoothstep(50.0, 140.0, d));
        }
    }
    return camera.fog_color.rgb;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let t = camera.time.x;
    // the original texture, for a hint of its pattern in the colour
    let original = textureSample(tex0, samp0, in.uv0 + material.scroll.xy * t).rgb;

    // the surface's frame and the original's scroll direction in world space
    let dpx = dpdx(in.world);
    let dpy = dpdy(in.world);
    let duvx = dpdx(in.uv0);
    let duvy = dpdy(in.uv0);
    var n_geo = normalize(cross(dpx, dpy));
    let view = normalize(camera.eye.xyz - in.world);
    if (dot(n_geo, view) < 0.0) {
        n_geo = -n_geo;
    }
    let det = duvx.x * duvy.y - duvx.y * duvy.x;
    var flow = vec2<f32>(0.0);
    if (abs(det) > 1e-12) {
        let dp_du = (dpx * duvy.y - dpy * duvx.y) / det;
        let dp_dv = (dpy * duvx.x - dpx * duvy.x) / det;
        // the texture slides opposite to its coordinates' scroll
        let f3 = -(dp_du * material.scroll.x + dp_dv * material.scroll.y);
        flow = f3.xy;
        let speed = length(flow);
        if (speed > 6.0) {
            flow = flow / speed * 6.0;
        }
    }

    // waves and ripples gently tilt the surface normal (kept smooth so water looks liquid, not foil)
    let strength = material.water2.x;
    let footprint = max(length(dpx), length(dpy));
    var slope = flowing_slope(in.world.xy, flow, t, footprint) * strength * 0.90;
    let field_uv = (in.world.xy - water.ripples.xy) / water.ripples.z;
    var ripple = 0.0;
    if (all(field_uv > vec2<f32>(0.0)) && all(field_uv < vec2<f32>(1.0))) {
        let e = water.ripples.w * 1.5;
        let texel_units = water.ripples.z * e;
        let edge = min(min(field_uv.x, 1.0 - field_uv.x), min(field_uv.y, 1.0 - field_uv.y));
        let fade = smoothstep(0.0, 0.22, edge);
        let hx = ripple_height(field_uv + vec2<f32>(e, 0.0)) - ripple_height(field_uv - vec2<f32>(e, 0.0));
        let hy = ripple_height(field_uv + vec2<f32>(0.0, e)) - ripple_height(field_uv - vec2<f32>(0.0, e));
        slope += vec2<f32>(hx, hy) / (2.0 * texel_units) * fade * 0.65;
        ripple = abs(ripple_height(field_uv)) * fade;
    }
    let normal = normalize(n_geo + vec3<f32>(-slope, 0.0));

    // what lies behind the surface, from the depth buffer
    let screen_uv = in.clip.xy / water.screen.xy;
    // the farthest of the pixel's samples: at the edge of something in front
    // of the water, the samples it covers would read as no depth at all
    let px = vec2<i32>(in.clip.xy);
    var depth = textureLoad(scene_depth, px, 0);
    for (var i = 1; i < 4; i++) {
        depth = min(depth, textureLoad(scene_depth, px, i));
    }
    var thickness = 1.0e4;
    var below = 1.0e4;
    if (depth > 0.0) {
        let ndc = vec4<f32>(screen_uv.x * 2.0 - 1.0, 1.0 - screen_uv.y * 2.0, depth, 1.0);
        let h = water.inv_view_proj * ndc;
        let behind = h.xyz / h.w;
        if (distance(behind, camera.eye.xyz) > distance(in.world, camera.eye.xyz)) {
            thickness = distance(behind, in.world);
            below = max(dot(n_geo, in.world - behind), 0.0);
        }
    }
    let clarity = material.water.a;
    if (material.water2.y > 0.5) {
        return shade_acid(in, t, n_geo, view, flow, slope, ripple, footprint, below, thickness);
    }
    let transmit = exp(-thickness / clarity);
    let edge_soft = smoothstep(0.0, 0.06, below);

    // Physical water Fresnel (F0 = 0.055 so steep-angle pools stay visibly liquid) and smooth reflection fallback
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let fresnel = clamp(0.055 + 0.865 * pow(1.0 - ndv, 4.0), 0.055, 0.92) * edge_soft;
    let refl_dir = reflect(-view, normal);
    let env_dark = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5) * 0.65;
    let sky_base = max(env_dark, material.water.rgb * 0.42 + vec3<f32>(0.04, 0.08, 0.14));
    let sky_zenith = sky_base * 0.92 + vec3<f32>(0.08, 0.14, 0.24);
    var reflected = mix(sky_base, sky_zenith, clamp(refl_dir.z * 0.75 + 0.25, 0.0, 1.0));
    let plane = water.reflect_plane;
    if (water.screen.z > 0.0) {
        let plane_dist = abs(dot(plane.xyz, in.world) - plane.w);
        if (plane_dist < 2.6) {
            let distortion = (normal.xy - n_geo.xy) * 0.075;
            let ruv = clamp(screen_uv + distortion, vec2<f32>(0.001), vec2<f32>(0.999));
            let sampled = textureSampleLevel(reflection, linear_clamp, ruv, 0.0).rgb;
            let plane_w = 1.0 - smoothstep(0.35, 2.6, plane_dist);
            reflected = mix(reflected, sampled, plane_w);
        }
    }

    // Tight, crisp sun/moon specular sparkle on wave crests + subtle wave-slope sheen
    let light_dir = normalize(vec3<f32>(0.28, 0.22, 0.93));
    let half_v = normalize(light_dir + view);
    let ndh = max(dot(normal, half_v), 0.0);
    let spec = (pow(ndh, 180.0) * 0.85 + pow(ndh, 32.0) * 0.14) * edge_soft;
    let spec_color = mix(vec3<f32>(0.72, 0.88, 1.0), vec3<f32>(1.0, 0.96, 0.86), clamp(dot(in.color.rgb, vec3<f32>(0.333)), 0.0, 1.0));

    // Depth-graded translucent water body + wave-crest shading + fine dual-layer caustics
    let light = max(in.color.rgb, vec3<f32>(0.26, 0.32, 0.44));
    let orig_lum = dot(original, vec3<f32>(0.333));
    let avg = max(dot(material.water.rgb, vec3<f32>(0.333)), 0.02);
    // Only borrow subtle texture variation when the source texture isn't a near-black additive streak
    let pattern_w = select(0.0, 0.06, orig_lum > 0.15);
    let pattern = mix(1.0, clamp(orig_lum / avg, 0.85, 1.15), pattern_w);
    let wave_shade = clamp(0.84 + dot(normal, light_dir) * 0.32 + dot(normal - n_geo, vec3<f32>(0.65, 0.50, 0.0)) * 1.15, 0.74, 1.30);
    let shallow_tint = mix(material.water.rgb * 1.25 + vec3<f32>(0.05, 0.14, 0.17), material.water.rgb * 0.56, 1.0 - transmit);
    let cp1 = in.world.xy * 1.25 + flow * t * 0.55 + vec2<f32>(t * 0.18, -t * 0.14);
    let cp2 = vec2<f32>(0.8 * in.world.x - 0.6 * in.world.y, 0.6 * in.world.x + 0.8 * in.world.y) * 1.85 - flow * t * 0.35 + vec2<f32>(-t * 0.16, t * 0.21);
    let c1 = pow(clamp(1.0 - abs(noised(cp1).x) * 3.0, 0.0, 1.0), 3.2);
    let c2 = pow(clamp(1.0 - abs(noised(cp2).x) * 3.0, 0.0, 1.0), 3.2);
    let caustic = (c1 * 0.58 + c2 * 0.42) * smoothstep(0.0, 0.25, below) * (0.35 + 0.65 * transmit) * (1.0 - fresnel) * 0.30;
    let body = shallow_tint * light * pattern * wave_shade + (material.water.rgb * 0.65 + vec3<f32>(0.24, 0.42, 0.50)) * light * caustic;

    // Soft organic foam along true shallow shorelines and strong splashes only
    let shore = (1.0 - smoothstep(0.0, 0.14, below)) * smoothstep(0.0, 0.02, below);
    let fp = vec2<f32>(0.8 * in.world.x - 0.6 * in.world.y, 0.6 * in.world.x + 0.8 * in.world.y) * 1.6;
    let foam_noise = noised(fp + flow * t * 0.7 + vec2<f32>(t * 0.12, -t * 0.09)).x * 0.5 + 0.5;
    var foam = shore * smoothstep(0.42, 0.74, foam_noise);
    foam = max(foam, smoothstep(0.12, 0.26, ripple) * 0.42);
    foam = clamp(foam, 0.0, 1.0) * 0.52;
    let foam_color = light * 0.82 + vec3<f32>(0.12, 0.16, 0.22);

    let body_opacity = clamp((1.0 - transmit) * edge_soft, 0.0, 1.0);
    let through = (1.0 - body_opacity) * (1.0 - fresnel) * (1.0 - foam);
    var rgb = (body * body_opacity * (1.0 - fresnel) + reflected * fresnel) * (1.0 - foam) + foam_color * foam + spec_color * spec * (1.0 - foam);
    let alpha = clamp(1.0 - through, 0.0, 1.0);
    rgb = mix(rgb, fog_tint(in.world) * alpha, fog_amount(in.world));
    return vec4<f32>(rgb, alpha);
}
