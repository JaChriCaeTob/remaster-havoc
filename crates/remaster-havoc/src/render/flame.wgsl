// 3D volumetric raymarched torch and brazier flames.
// Renders back faces of per-torch bounding boxes in normalized [-1, 1]^3 local
// space, intersecting the view ray against both the box and the opaque scene
// depth buffer so flames nestle smoothly inside stone braziers and look 3D
// from every viewing angle (including straight down).

struct Wind {
    direction: vec4<f32>,
    gust: vec4<f32>,
};

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    time: vec4<f32>,
    fog_color: vec4<f32>,
    fog: vec4<f32>,
    background: vec4<f32>,
    clip: vec4<f32>,
    wind: Wind,
};

struct FlameScene {
    inv_view_proj: mat4x4<f32>,
    // xy: viewport size in pixels
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> flame_scene: FlameScene;
@group(1) @binding(1) var scene_depth: texture_depth_multisampled_2d;

struct VertexIn {
    @location(0) local_pos: vec3<f32>,
    @location(1) center_radius: vec4<f32>,
    @location(2) height_seed_palette: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) center_radius: vec4<f32>,
    @location(2) height_seed_palette: vec4<f32>,
};

@vertex
fn vs_flame(v: VertexIn) -> VertexOut {
    let scale = vec3<f32>(v.center_radius.w, v.center_radius.w, v.height_seed_palette.x);
    let world = v.center_radius.xyz + v.local_pos * scale;
    var out: VertexOut;
    out.clip = camera.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.center_radius = v.center_radius;
    out.height_seed_palette = v.height_seed_palette;
    return out;
}

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn hash3(p: vec3<i32>) -> f32 {
    let h = pcg(bitcast<u32>(p.x) ^ pcg(bitcast<u32>(p.y) ^ pcg(bitcast<u32>(p.z) + 0x9e3779b9u)));
    return f32(h) * (1.0 / 4294967296.0);
}

// Smooth 3D value noise in [0, 1].
fn noise3(p: vec3<f32>) -> f32 {
    let fl = floor(p);
    let i = vec3<i32>(fl);
    let f = p - fl;
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = hash3(i + vec3<i32>(0, 0, 0));
    let n100 = hash3(i + vec3<i32>(1, 0, 0));
    let n010 = hash3(i + vec3<i32>(0, 1, 0));
    let n110 = hash3(i + vec3<i32>(1, 1, 0));
    let n001 = hash3(i + vec3<i32>(0, 0, 1));
    let n101 = hash3(i + vec3<i32>(1, 0, 1));
    let n011 = hash3(i + vec3<i32>(0, 1, 1));
    let n111 = hash3(i + vec3<i32>(1, 1, 1));

    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

fn fbm3(p: vec3<f32>) -> f32 {
    var v = noise3(p) * 0.62;
    v += noise3(p * 2.13 + vec3<f32>(13.7, -7.3, 5.1)) * 0.38;
    return v;
}

// Interleaved gradient noise for banding-free raymarch jitter.
fn ign(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn flame_color(temp: f32, palette: f32) -> vec3<f32> {
    let x = clamp(temp, 0.0, 1.0);
    if (palette > 1.5) {
        // Palette 2: toxic emerald / chartreuse flame
        let dark = vec3<f32>(0.04, 0.35, 0.05);
        let mid = vec3<f32>(0.24, 1.05, 0.14);
        let hot = vec3<f32>(0.78, 1.65, 0.42);
        let core = vec3<f32>(1.55, 2.00, 1.25);
        if (x < 0.35) { return mix(dark, mid, x / 0.35); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) / 0.37); }
        return mix(hot, core, (x - 0.72) / 0.28);
    } else if (palette > 0.5) {
        // Palette 1: mystic Knaaren blue / cyan flame
        let dark = vec3<f32>(0.06, 0.14, 0.75);
        let mid = vec3<f32>(0.16, 0.58, 1.45);
        let hot = vec3<f32>(0.55, 1.35, 1.95);
        let core = vec3<f32>(1.55, 1.95, 2.20);
        if (x < 0.35) { return mix(dark, mid, x / 0.35); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) / 0.37); }
        return mix(hot, core, (x - 0.72) / 0.28);
    } else {
        // Palette 0: fiery torch crimson -> orange -> golden -> incandescent white-gold
        let dark = vec3<f32>(0.78, 0.10, 0.01);
        let mid = vec3<f32>(1.35, 0.44, 0.03);
        let hot = vec3<f32>(1.85, 1.18, 0.18);
        let core = vec3<f32>(2.30, 2.05, 1.25);
        if (x < 0.35) { return mix(dark, mid, x / 0.35); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) / 0.37); }
        return mix(hot, core, (x - 0.72) / 0.28);
    }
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
    return mix(f.z, f.w, t);
}

@fragment
fn fs_flame(in: VertexOut) -> @location(0) vec4<f32> {
    let center = in.center_radius.xyz;
    let radius = max(in.center_radius.w, 0.05);
    let half_h = max(in.height_seed_palette.x, 0.05);
    let seed = in.height_seed_palette.y;
    let palette = in.height_seed_palette.z;
    let scale = vec3<f32>(radius, radius, half_h);

    let ro = camera.eye.xyz;
    let to_frag = in.world - ro;
    let frag_dist = length(to_frag);
    if (frag_dist < 1e-4) {
        discard;
    }
    let rd = to_frag / frag_dist;

    // Exact ray-box intersection against local [-1, 1]^3 in world-distance t.
    let lo = (ro - center) / scale;
    let ld = rd / scale;
    let inv_ld = 1.0 / select(ld, vec3<f32>(1e-6), abs(ld) < vec3<f32>(1e-6));
    let t0 = (-vec3<f32>(1.0) - lo) * inv_ld;
    let t1 = ( vec3<f32>(1.0) - lo) * inv_ld;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let t_near = max(max(max(tmin.x, tmin.y), tmin.z), 0.0);
    var t_far = min(min(tmax.x, tmax.y), tmax.z);

    // Clip ray cleanly against opaque scene depth (so brazier rims & Rayman
    // occlude the volumetric flame smoothly without polygonal seams).
    let px = vec2<i32>(in.clip.xy);
    var depth = textureLoad(scene_depth, px, 0);
    for (var s = 1; s < 4; s++) {
        depth = max(depth, textureLoad(scene_depth, px, s));
    }
    if (depth > 0.0) {
        let screen_uv = in.clip.xy / flame_scene.screen.xy;
        let ndc = vec4<f32>(screen_uv.x * 2.0 - 1.0, 1.0 - screen_uv.y * 2.0, depth, 1.0);
        let h = flame_scene.inv_view_proj * ndc;
        let scene_world = h.xyz / h.w;
        let t_scene = distance(scene_world, ro);
        t_far = min(t_far, t_scene);
    }

    if (t_far <= t_near + 0.002) {
        discard;
    }

    let time = camera.time.x;
    let wind_xy = camera.wind.direction.xy * (camera.wind.direction.z * 0.22);
    let steps = 20;
    let dt = (t_far - t_near) / f32(steps);
    let jitter = ign(in.clip.xy);

    // Normalize integration step so torches of different sizes have consistent brightness.
    let norm_step = dt / max(radius * 1.45, 0.25);

    var accum = vec3<f32>(0.0);
    var transmit = 1.0;

    for (var i = 0; i < steps; i++) {
        let t_ray = t_near + (f32(i) + jitter) * dt;
        let p = lo + ld * t_ray; // in [-1, 1]^3
        let y_up = p.z * 0.5 + 0.5; // 0 = base of brazier, 1 = tip of flame

        // Dynamic flame sway + gentle wind lean toward the tip.
        let sway = vec2<f32>(
            sin(time * 5.6 + seed + y_up * 3.8) * 0.11 + cos(time * 8.9 + seed * 1.7) * 0.04,
            cos(time * 4.9 + seed * 1.3 + y_up * 3.4) * 0.11 + sin(time * 7.7 + seed * 0.8) * 0.04,
        ) * (y_up * y_up) + wind_xy * (y_up * y_up);

        // Rising 3D turbulence sample coordinates.
        let n_coord = vec3<f32>(p.x * 2.1 + seed * 3.1, p.y * 2.1 - seed * 2.3, y_up * 2.8 - time * 3.8);
        let n_a = fbm3(n_coord);
        let n_b = fbm3(n_coord * 1.45 + vec3<f32>(5.3, -4.1, -time * 1.6));

        // Displace cross-section laterally by rising turbulence to form licking tongues.
        let disp = (vec2<f32>(n_a, n_b) - vec2<f32>(0.5)) * (0.35 + 0.62 * y_up);
        let q_xy = p.xy - sway + disp;
        let r = length(q_xy);

        // Teardrop torch profile: full round belly at base, tapering into flickering tongues.
        let belly = sin(pow(clamp(y_up, 0.0, 1.0), 0.68) * 3.14159265);
        let profile = belly * (0.76 - 0.28 * y_up) * (0.78 + 0.44 * n_a);

        let radial = smoothstep(profile, profile * 0.12, r);
        let vertical = smoothstep(0.0, 0.12, y_up) * smoothstep(1.0, 0.68, y_up);
        let tongue = smoothstep(0.24, 0.78, n_a * 0.68 + n_b * 0.32 + (1.0 - y_up) * 0.28);
        var density = radial * vertical * tongue;

        // Rising tiny ember sparks dancing above the main tongues.
        if (y_up > 0.32) {
            let sp = vec3<f32>(p.xy * 4.2 + sway * 1.8, y_up * 4.2 - time * 5.2 + seed * 7.0);
            let sn = noise3(sp);
            let spark = smoothstep(0.86, 0.96, sn) * smoothstep(0.85, 0.18, length(p.xy)) * smoothstep(1.0, 0.72, y_up);
            density += spark * 0.95;
        }

        if (density > 0.005) {
            // Core near the bottom-center burns hottest (white-gold), outer tongues cooler (crimson/orange).
            let core_heat = (1.0 - smoothstep(0.0, 0.55, r)) * (1.0 - smoothstep(0.05, 0.62, y_up));
            let temp = clamp(density * 0.85 + core_heat * 0.68, 0.0, 1.0);
            let col = flame_color(temp, palette);
            let contrib = density * norm_step * 2.15;
            accum += col * contrib * transmit;
            transmit *= exp(-density * norm_step * 0.85);
            if (transmit < 0.04) {
                break;
            }
        }
    }

    let fog = fog_amount(center);
    accum *= (1.0 - fog * 0.85);
    if (dot(accum, vec3<f32>(1.0)) < 0.002) {
        discard;
    }
    return vec4<f32>(accum, 1.0);
}
