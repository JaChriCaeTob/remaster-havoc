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
    // x: wave strength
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

fn hash2(p: vec2<f32>) -> vec2<f32> {
    let k = vec2<f32>(0.3183099, 0.3678794);
    let q = p * k + k.yx;
    return -1.0 + 2.0 * fract(16.0 * k * fract(q.x * q.y * (q.x + q.y)));
}

// Gradient noise with its derivatives: (value, d/dx, d/dy).
fn noised(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = hash2(i);
    let gb = hash2(i + vec2<f32>(1.0, 0.0));
    let gc = hash2(i + vec2<f32>(0.0, 1.0));
    let gd = hash2(i + vec2<f32>(1.0, 1.0));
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
// `footprint` is a pixel's size on the surface: waves smaller than a pixel
// fade out instead of flickering.
fn wave_slope(p: vec2<f32>, t: f32, footprint: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    // Smooth natural wavelengths from ~7 units down to ~0.6, gently drifting
    var freqs = array<f32, 4>(0.14, 0.34, 0.78, 1.65);
    var amps = array<f32, 4>(0.09, 0.045, 0.022, 0.009);
    var drift = array<vec2<f32>, 4>(vec2<f32>(0.28, 0.11), vec2<f32>(-0.20, 0.30), vec2<f32>(0.42, -0.35), vec2<f32>(-0.55, -0.45));
    for (var i = 0; i < 4; i++) {
        let n = noised(p * freqs[i] + drift[i] * t * freqs[i] * 1.6 + f32(i) * 17.3);
        let visible = 1.0 - smoothstep(0.12, 0.42, freqs[i] * footprint);
        slope += n.yz * amps[i] * freqs[i] * visible;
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

fn fog_amount(world: vec3<f32>) -> f32 {
    if (camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let d = distance(world, camera.eye.xyz);
    let f = camera.fog;
    var t = select(0.0, 1.0, d >= f.x);
    if (f.y > f.x) {
        t = clamp((d - f.x) / (f.y - f.x), 0.0, 1.0);
    }
    var amount = mix(f.z, f.w, t);
    if (camera.time.y > 0.5) {
        let dist_mist = smoothstep(22.0, 150.0, d);
        let below_eye = clamp((camera.eye.z - world.z + 6.0) / 36.0, 0.25, 1.15);
        let height_mist = dist_mist * below_eye * 0.26;
        amount = clamp(amount + height_mist * (1.0 - amount), 0.0, 0.96);
    }
    return amount;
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
    var slope = flowing_slope(in.world.xy, flow, t, footprint) * strength * 0.85;
    let field_uv = (in.world.xy - water.ripples.xy) / water.ripples.z;
    var ripple = 0.0;
    if (all(field_uv > vec2<f32>(0.0)) && all(field_uv < vec2<f32>(1.0))) {
        let e = water.ripples.w;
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
    let transmit = exp(-thickness / clarity);

    // Physical water Fresnel (F0 = 0.02) and smooth reflection fallback
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let fresnel = clamp(0.02 + 0.86 * pow(1.0 - ndv, 5.0), 0.02, 0.88);
    let refl_dir = reflect(-view, normal);
    let env_dark = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.4) * 0.55;
    let sky_base = max(env_dark, material.water.rgb * 0.24 + vec3<f32>(0.02, 0.04, 0.07));
    let sky_zenith = sky_base * 0.85 + vec3<f32>(0.04, 0.07, 0.12);
    var reflected = mix(sky_base, sky_zenith, clamp(refl_dir.z * 0.7 + 0.2, 0.0, 1.0));
    let plane = water.reflect_plane;
    if (water.screen.z > 0.0) {
        let plane_dist = abs(dot(plane.xyz, in.world) - plane.w);
        if (plane_dist < 2.6) {
            let distortion = (normal.xy - n_geo.xy) * 0.045;
            let ruv = clamp(screen_uv + distortion, vec2<f32>(0.001), vec2<f32>(0.999));
            let sampled = textureSampleLevel(reflection, linear_clamp, ruv, 0.0).rgb;
            let plane_w = 1.0 - smoothstep(0.35, 2.6, plane_dist);
            reflected = mix(reflected, sampled, plane_w);
        }
    }

    // Tight, crisp sun/moon specular sparkle on wave crests (no broad plastic foil wash)
    let light_dir = normalize(vec3<f32>(0.28, 0.22, 0.93));
    let half_v = normalize(light_dir + view);
    let ndh = max(dot(normal, half_v), 0.0);
    let spec = pow(ndh, 190.0) * 0.55;
    let spec_color = mix(vec3<f32>(0.75, 0.86, 1.0), vec3<f32>(1.0, 0.95, 0.85), clamp(dot(in.color.rgb, vec3<f32>(0.333)), 0.0, 1.0));

    // Deep translucent water body colour + subtle animated shallow caustics shimmer
    let light = max(in.color.rgb, vec3<f32>(0.12, 0.15, 0.22));
    let avg = max(dot(material.water.rgb, vec3<f32>(0.333)), 0.02);
    let pattern = mix(1.0, clamp(dot(original, vec3<f32>(0.333)) / avg, 0.65, 1.35), 0.22);
    let caustic_n = noised(in.world.xy * 1.45 + flow * t * 0.7 + vec2<f32>(t * 0.22, -t * 0.17)).x;
    let caustic = pow(clamp(1.0 - abs(caustic_n) * 2.2, 0.0, 1.0), 3.0) * transmit * (1.0 - fresnel) * 0.18;
    let body = material.water.rgb * 0.40 * light * pattern + material.water.rgb * light * caustic;

    // Soft foam along shallow shorelines and strong splashes only
    let shore = 1.0 - smoothstep(0.0, 0.45, below);
    let foam_noise = noised(in.world.xy * 2.1 + flow * t + vec2<f32>(t * 0.14, 0.0)).x * 0.5 + 0.5;
    var foam = shore * smoothstep(0.46, 0.76, foam_noise);
    foam = max(foam, smoothstep(0.14, 0.28, ripple) * 0.45);
    foam = clamp(foam, 0.0, 1.0) * 0.55;
    let foam_color = light * 0.85 + 0.10;

    let through = transmit * (1.0 - fresnel) * (1.0 - foam);
    var rgb = (body * (1.0 - transmit) * (1.0 - fresnel) + reflected * fresnel) * (1.0 - foam) + foam_color * foam + spec_color * spec * (1.0 - foam);
    let alpha = clamp(1.0 - through, 0.0, 1.0);
    rgb = mix(rgb, camera.fog_color.rgb * alpha, fog_amount(in.world));
    return vec4<f32>(rgb, alpha);
}
