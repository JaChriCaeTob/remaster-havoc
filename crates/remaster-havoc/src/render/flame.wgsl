// Half-resolution single-pass 3D volumetric raymarched torch/brazier flames
// and Teensie portal vortexes + fast full-res additive composite.
//
// Renders back faces of per-effect bounding boxes ONCE into a half-resolution
// Rgba16Float buffer (rgb = additive HDR radiance, a = front reverse-Z depth
// via BlendOperation::Max), reading the shared L2-hot half-res R32Float depth.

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
    ray_tl: vec4<f32>,
    ray_dx: vec4<f32>,
    ray_dy: vec4<f32>,
    // xy: full viewport (px), zw: half-res flame target (px)
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var flame_half_tex: texture_2d<f32>;
@group(0) @binding(2) var flame_lin_samp: sampler;
@group(0) @binding(3) var scene_depth_msaa: texture_depth_multisampled_2d;

@group(1) @binding(0) var<uniform> flame_scene: FlameScene;
@group(1) @binding(1) var half_depth: texture_2d<f32>;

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

struct FullVsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> FullVsOut {
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    var out: FullVsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

@fragment
fn fs_smoke_comp(in: FullVsOut) -> @location(0) vec4<f32> {
    let s = textureSampleLevel(flame_half_tex, flame_lin_samp, in.uv, 0.0);
    if (s.a < 0.002) {
        discard;
    }
    return s;
}

@fragment
fn fs_smoke(in: VertexOut) -> @location(0) vec4<f32> {
    let center = in.center_radius.xyz;
    let radius = max(in.center_radius.w, 0.05);
    let half_h = max(in.height_seed_palette.x, 0.05);
    let seed = in.height_seed_palette.y;
    let scale = vec3<f32>(radius, radius, half_h);

    let ro = camera.eye.xyz;
    let to_frag = in.world - ro;
    let frag_dist = length(to_frag);
    if (frag_dist < 1e-4) {
        discard;
    }
    let rd = to_frag / frag_dist;

    let lo = (ro - center) / scale;
    let ld = rd / scale;
    let inv_ld = 1.0 / select(ld, vec3<f32>(1e-6), abs(ld) < vec3<f32>(1e-6));
    let t0 = (-vec3<f32>(1.0) - lo) * inv_ld;
    let t1 = ( vec3<f32>(1.0) - lo) * inv_ld;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let t_near = max(max(max(tmin.x, tmin.y), tmin.z), 0.0);
    var t_far = min(min(tmax.x, tmax.y), tmax.z);

    let hpx = clamp(vec2<i32>(in.clip.xy), vec2<i32>(0), vec2<i32>(flame_scene.screen.zw) - vec2<i32>(1));
    let depth = textureLoad(half_depth, hpx, 0).r;
    if (depth > 0.0) {
        let screen_uv = in.clip.xy / flame_scene.screen.zw;
        let ray = flame_scene.ray_tl.xyz + screen_uv.x * flame_scene.ray_dx.xyz + screen_uv.y * flame_scene.ray_dy.xyz;
        let t_scene = length(ray) / depth;
        t_far = min(t_far, t_scene);
    }

    if (t_far <= t_near + 0.002) {
        discard;
    }

    let time = camera.time.x;
    let jitter = ign(in.clip.xy);
    let center_dist = distance(center, ro);
    let is_steam = i32(round(in.height_seed_palette.z)) == 10;
    let steps = select(select(14, 10, center_dist > 34.0), 7, center_dist > 85.0);
    let dt = (t_far - t_near) / f32(steps);
    let norm_step = dt / max(radius * 1.15, 0.4);
    let wind_xy = camera.wind.direction.xy * (camera.wind.direction.z * 0.16);
    let near_steam_detail = center_dist < 24.0;

    var accum = vec3<f32>(0.0);
    var transmit = 1.0;

    if (is_steam) {
        // Palette 10: airy, wispy translucent rising steam billowing smoothly out of
        // floor grates (`Swamp_50` Razoff's Mansion), soft-depth blended against walls
        // and floor geometry with zero flat quad borders.
        for (var i = 0; i < steps; i++) {
            let t_ray = t_near + (f32(i) + jitter) * dt;
            let p = lo + ld * t_ray;
            let y_up = p.z * 0.5 + 0.5;
            let p_r2 = dot(p.xy, p.xy);
            if (p_r2 > 0.96 || y_up < 0.005 || y_up > 0.995) {
                continue;
            }

            let rise_sway = vec2<f32>(
                sin(time * 0.72 + seed + y_up * 4.2) * 0.13 + cos(time * 1.18 + seed * 1.9 + y_up * 2.5) * 0.05,
                cos(time * 0.66 + seed * 1.4 + y_up * 3.7) * 0.13 + sin(time * 1.05 + seed * 0.7 + y_up * 2.9) * 0.05,
            ) * smoothstep(0.0, 0.45, y_up) + wind_xy * (y_up * 0.75);

            // Multi-scale rising 3D vapor curls + fine wispy filaments (skip sub-pixel 3rd octave past 24m).
            let n_coord = vec3<f32>(p.x * 2.25 + seed * 2.1, p.y * 2.25 - seed * 1.7, y_up * 2.95 - time * 0.68);
            let n_a = fbm3(n_coord);
            let n_b = noise3(n_coord * 2.35 + vec3<f32>(n_a * 1.75, -n_a * 1.65, -time * 0.55 + 4.9));
            var wisp = n_a * 0.56 + n_b * 0.44;
            if (near_steam_detail) {
                let n_c = noise3(n_coord * 4.10 + vec3<f32>(-n_b * 1.1, n_a * 1.1, -time * 0.92 + 11.3));
                wisp = n_a * 0.48 + n_b * 0.34 + n_c * 0.18;
            }

            let curl = (vec2<f32>(n_a, n_b) - vec2<f32>(0.5)) * (0.34 + 0.62 * y_up);
            let q_xy = p.xy - rise_sway + curl;
            let r = length(q_xy);

            // Billowing vapor emerging across the whole floor grate, expanding into
            // layered curling tendrils that dissolve completely before the box edges.
            let cone_r = mix(0.46, 0.92, pow(y_up, 0.52)) * (0.76 + 0.42 * n_a);
            let radial = smoothstep(cone_r, cone_r * 0.08, r) * smoothstep(0.96, 0.62, sqrt(p_r2));
            let vertical = smoothstep(0.0, 0.07, y_up) * smoothstep(1.0, 0.16, y_up);
            let puff = smoothstep(0.24, 0.74, wisp + (1.0 - y_up) * 0.14);
            let soft_depth = smoothstep(0.0, 0.65, t_far - t_ray);
            let density = radial * vertical * puff * soft_depth;

            if (density > 0.004) {
                // Soft directional self-scattering across steam wisps (warm ivory lit crest,
                // cool muted misty core, gentle warm amber bounce near the floor grate).
                let n_lit = noise3(n_coord + vec3<f32>(0.28, -0.22, 0.36));
                let scatter = clamp(0.48 + (wisp - n_lit) * 1.35 + (1.0 - r) * 0.16, 0.0, 1.0);
                let shade_col = vec3<f32>(0.46, 0.42, 0.41);
                let lit_col = vec3<f32>(1.02, 0.96, 0.90);
                var col = mix(shade_col, lit_col, scatter);
                // Subtle warm glow right where steam exits the floor grate
                let grate_warmth = pow(1.0 - clamp(y_up * 2.2, 0.0, 1.0), 1.6) * 0.18;
                col += vec3<f32>(0.95, 0.72, 0.48) * grate_warmth;

                let step_ext = density * norm_step * 1.28;
                let step_trans = exp(-step_ext);
                accum += col * (1.0 - step_trans) * transmit;
                transmit *= step_trans;
                if (transmit < 0.22) {
                    break;
                }
            }
        }

        let alpha = clamp(1.0 - transmit, 0.0, 0.60);
        if (alpha < 0.004) {
            discard;
        }
        let fog = fog_amount(center_dist);
        let out_rgb = mix(accum, camera.fog_color.rgb * alpha, fog * 0.72);
        return vec4<f32>(out_rgb, alpha);
    }

    for (var i = 0; i < steps; i++) {
        let t_ray = t_near + (f32(i) + jitter) * dt;
        let p = lo + ld * t_ray;
        let y_up = p.z * 0.5 + 0.5;
        let p_r2 = dot(p.xy, p.xy);
        if (p_r2 > 0.96 || y_up < 0.01 || y_up > 0.99) {
            continue;
        }

        // Gentle organic billowing drift & helical curl as hot furnace smoke rises.
        let sway = vec2<f32>(
            sin(time * 0.95 + seed + y_up * 3.1) * 0.14 + cos(time * 1.45 + seed * 1.7 + y_up * 1.9) * 0.06,
            cos(time * 0.82 + seed * 1.3 + y_up * 2.7) * 0.14 + sin(time * 1.35 + seed * 0.6 + y_up * 2.2) * 0.06,
        ) * smoothstep(0.0, 0.55, y_up) + wind_xy * y_up;

        // Rising volumetric 3D cloud billows (multi-octave curled fbm + 1-tap directional
        // self-shadowing so every puff reads as sculptural 3D smoke against the cavern wall).
        let n_coord = vec3<f32>(p.x * 2.05 + seed * 2.3, p.y * 2.05 - seed * 1.9, y_up * 2.65 - time * 0.78);
        let n_a = fbm3(n_coord);
        let n_b = noise3(n_coord * 2.25 + vec3<f32>(n_a * 1.35, -n_a * 1.25, -time * 0.58 + 7.4));
        let billow = n_a * 0.62 + n_b * 0.38;

        let disp = (vec2<f32>(n_a, n_b) - vec2<f32>(0.5)) * (0.28 + 0.46 * y_up);
        let q_xy = p.xy - sway + disp;
        let r = length(q_xy);

        // Expanding plume column: tight dense neck rising directly off the molten spout/chimney,
        // curling and expanding into soft billowing wisps higher up.
        let cone_r = mix(0.46, 0.90, pow(y_up, 0.52)) * (0.76 + 0.38 * n_a);
        let radial = smoothstep(cone_r, cone_r * 0.08, r);
        let vertical = smoothstep(0.0, 0.12, y_up) * smoothstep(1.0, 0.32, y_up);
        let puff = smoothstep(0.22, 0.72, billow + (1.0 - y_up) * 0.18);
        let soft_depth = smoothstep(0.0, 0.55, t_far - t_ray);
        let density = radial * vertical * puff * soft_depth;

        if (density > 0.004) {
            // Sculptural 3D cloud shading: directional density gradient + bright warm rim
            // vs deep charcoal soot crevices + fiery orange lava under-lighting at the base.
            let n_lit = noise3(n_coord + vec3<f32>(0.32, -0.24, 0.40));
            let cloud_shade = clamp(0.42 + (billow - n_lit) * 1.35 + (1.0 - r) * 0.20, 0.0, 1.0);
            let dark_soot = vec3<f32>(0.045, 0.048, 0.055);
            let lit_smoke = vec3<f32>(0.44, 0.43, 0.40);
            var col = mix(dark_soot, lit_smoke, cloud_shade);

            let under_glow = pow(1.0 - clamp(y_up * 1.45, 0.0, 1.0), 1.85) * (0.52 + 0.48 * (1.0 - r));
            let rim_warmth = smoothstep(0.35, 0.80, n_b) * (1.0 - y_up * 0.65);
            col += vec3<f32>(1.85, 0.56, 0.08) * (under_glow * 1.05 + rim_warmth * 0.22);

            let step_ext = density * norm_step * 2.85;
            let step_trans = exp(-step_ext);
            accum += col * (1.0 - step_trans) * transmit;
            transmit *= step_trans;
            if (transmit < 0.04) {
                break;
            }
        }
    }

    let alpha = clamp(1.0 - transmit, 0.0, 0.90);
    if (alpha < 0.004) {
        discard;
    }
    let fog = fog_amount(center_dist);
    let out_rgb = mix(accum, camera.fog_color.rgb * alpha, fog * 0.78);
    return vec4<f32>(out_rgb, alpha);
}

@fragment
fn fs_flame_comp_plain(in: FullVsOut) -> @location(0) vec4<f32> {
    let f = textureSampleLevel(flame_half_tex, flame_lin_samp, in.uv, 0.0);
    if (f.r + f.g + f.b < 0.0005) {
        discard;
    }
    return vec4<f32>(f.rgb, 0.0);
}

@fragment
fn fs_flame_comp_depth(in: FullVsOut) -> @location(0) vec4<f32> {
    let f = textureSampleLevel(flame_half_tex, flame_lin_samp, in.uv, 0.0);
    if (f.r + f.g + f.b < 0.0005) {
        discard;
    }
    // Use hardware GATHER4 max across the 2×2 bilinear footprint so half-res edges
    // never dilute the flame's front reverse-Z depth toward 0.0.
    let gz = textureGather(3, flame_half_tex, flame_lin_samp, in.uv);
    let flame_z = max(max(gz.x, gz.y), max(gz.z, gz.w));
    let px = vec2<i32>(in.clip.xy);
    let sd = textureLoad(scene_depth_msaa, px, 0);
    // Reverse-Z: sd > flame_z means a crystal/bubble surface was written in front of
    // this flame (which already refracted it via opaque_resolved) -> skip double-add.
    if (sd > flame_z + 0.0004) {
        discard;
    }
    return vec4<f32>(f.rgb, 0.0);
}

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

fn hash33(p: vec3<i32>) -> vec3<f32> {
    let hx = pcg(bitcast<u32>(p.x) ^ pcg(bitcast<u32>(p.y) ^ pcg(bitcast<u32>(p.z) + 0x9e3779b9u)));
    let hy = pcg(hx ^ 0x85ebca6bu);
    let hz = pcg(hy ^ 0xc2b2ae35u);
    return vec3<f32>(f32(hx), f32(hy), f32(hz)) * (1.0 / 4294967296.0);
}

fn wrap_pi(a: f32) -> f32 {
    return fract((a + 3.14159265) * (1.0 / 6.2831853)) * 6.2831853 - 3.14159265;
}

fn eval_analytic_orb(
    ro: vec3<f32>,
    rd: vec3<f32>,
    t_near: f32,
    t_far: f32,
    orb_pos: vec3<f32>,
    orb_r: f32,
    is_gold: bool,
    twinkle: f32,
) -> vec3<f32> {
    let to_orb = orb_pos - ro;
    let t_c = dot(to_orb, rd);
    if (t_c < t_near || t_c > t_far) {
        return vec3<f32>(0.0);
    }
    let perp = rd * t_c - to_orb;
    let d2 = dot(perp, perp);
    let r2 = max(orb_r * orb_r, 1e-4);
    if (d2 > r2 * 9.5) {
        return vec3<f32>(0.0);
    }
    let near_fade = smoothstep(0.65, 2.2, t_c);
    let occ_fade = smoothstep(0.0, orb_r * 1.4, t_far - t_c);
    let inv_r2 = 1.0 / r2;
    let u = d2 * inv_r2;
    let core = exp(-u * 4.54545);
    let mid = exp(-u * 1.05263);
    let halo = exp(-u * 0.32258);

    let gold_col = vec3<f32>(2.40, 2.18, 1.15) * core * 1.35
        + vec3<f32>(1.65, 1.20, 0.14) * mid * 0.62
        + vec3<f32>(0.95, 0.62, 0.05) * halo * 0.22;
    let viol_col = vec3<f32>(1.85, 1.45, 2.55) * core * 1.25
        + vec3<f32>(0.88, 0.24, 1.75) * mid * 0.58
        + vec3<f32>(0.24, 0.72, 1.25) * halo * 0.22;
    return select(viol_col, gold_col, is_gold) * (twinkle * near_fade * occ_fade);
}

fn eval_purple_spark(
    ro: vec3<f32>,
    rd: vec3<f32>,
    t_near: f32,
    t_far: f32,
    orb_pos: vec3<f32>,
    orb_r: f32,
    is_magenta: bool,
    twinkle: f32,
) -> vec3<f32> {
    let to_orb = orb_pos - ro;
    let t_c = dot(to_orb, rd);
    if (t_c < t_near || t_c > t_far) {
        return vec3<f32>(0.0);
    }
    let perp = rd * t_c - to_orb;
    let d2 = dot(perp, perp);
    let r2 = max(orb_r * orb_r, 1e-4);
    if (d2 > r2 * 9.5) {
        return vec3<f32>(0.0);
    }
    let near_fade = smoothstep(0.55, 2.0, t_c);
    let occ_fade = smoothstep(0.0, orb_r * 1.4, t_far - t_c);
    let u = d2 / r2;
    let core = exp(-u * 5.0);
    let mid = exp(-u * 1.25);
    let halo = exp(-u * 0.38);

    let violet_col = vec3<f32>(2.40, 1.85, 3.30) * core * 1.30
        + vec3<f32>(1.15, 0.16, 2.55) * mid * 0.65
        + vec3<f32>(0.42, 0.05, 1.25) * halo * 0.26;
    let magenta_col = vec3<f32>(2.85, 1.75, 3.05) * core * 1.25
        + vec3<f32>(1.95, 0.22, 2.25) * mid * 0.62
        + vec3<f32>(0.72, 0.06, 1.15) * halo * 0.24;
    return select(violet_col, magenta_col, is_magenta) * (twinkle * near_fade * occ_fade);
}

fn portal_iridescence(t: f32) -> vec3<f32> {
    let a = vec3<f32>(0.48, 0.42, 0.62);
    let b = vec3<f32>(0.46, 0.40, 0.36);
    let c = vec3<f32>(1.0, 1.0, 1.0);
    let d = vec3<f32>(0.76, 0.24, 0.06);
    return max(a + b * cos(6.2831853 * (c * t + d)), vec3<f32>(0.04));
}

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

fn ign(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn flame_color(temp: f32, palette: f32) -> vec3<f32> {
    let x = clamp(temp, 0.0, 1.0);
    let pal = i32(round(palette));
    if (pal == 7) {
        // Vivid turquoise-cyan / electric-blue mystical hearth fire (`Tower_10`).
        let dark = vec3<f32>(0.02, 0.22, 0.72);
        let mid = vec3<f32>(0.05, 0.92, 1.18);
        let hot = vec3<f32>(0.42, 1.88, 1.98);
        let core = vec3<f32>(1.65, 2.55, 2.65);
        if (x < 0.35) { return mix(dark, mid, x * (1.0 / 0.35)); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) * (1.0 / 0.37)); }
        return mix(hot, core, (x - 0.72) * (1.0 / 0.28));
    } else if (pal == 2) {
        let dark = vec3<f32>(0.04, 0.35, 0.05);
        let mid = vec3<f32>(0.24, 1.05, 0.14);
        let hot = vec3<f32>(0.78, 1.65, 0.42);
        let core = vec3<f32>(1.55, 2.00, 1.25);
        if (x < 0.35) { return mix(dark, mid, x * (1.0 / 0.35)); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) * (1.0 / 0.37)); }
        return mix(hot, core, (x - 0.72) * (1.0 / 0.28));
    } else if (pal == 1) {
        let dark = vec3<f32>(0.06, 0.14, 0.75);
        let mid = vec3<f32>(0.16, 0.58, 1.45);
        let hot = vec3<f32>(0.55, 1.35, 1.95);
        let core = vec3<f32>(1.55, 1.95, 2.20);
        if (x < 0.35) { return mix(dark, mid, x * (1.0 / 0.35)); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) * (1.0 / 0.37)); }
        return mix(hot, core, (x - 0.72) * (1.0 / 0.28));
    } else {
        let dark = vec3<f32>(0.78, 0.10, 0.01);
        let mid = vec3<f32>(1.35, 0.44, 0.03);
        let hot = vec3<f32>(1.85, 1.18, 0.18);
        let core = vec3<f32>(2.30, 2.05, 1.25);
        if (x < 0.35) { return mix(dark, mid, x * (1.0 / 0.35)); }
        if (x < 0.72) { return mix(mid, hot, (x - 0.35) * (1.0 / 0.37)); }
        return mix(hot, core, (x - 0.72) * (1.0 / 0.28));
    }
}

fn fog_amount(dist: f32) -> f32 {
    if (camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let f = camera.fog;
    var t = select(0.0, 1.0, dist >= f.x);
    if (f.y > f.x) {
        t = clamp((dist - f.x) / (f.y - f.x), 0.0, 1.0);
    }
    return mix(f.z, f.w, t);
}

fn front_reverse_z(ro: vec3<f32>, rd: vec3<f32>, t_near: f32, t_far: f32) -> f32 {
    let p_front = ro + rd * (t_near + (t_far - t_near) * 0.22);
    let c = camera.view_proj * vec4<f32>(p_front, 1.0);
    return clamp(c.z / max(c.w, 1e-4), 0.0, 1.0);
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

    // Clip ray cleanly against L2-hot single-sample half-res opaque scene depth.
    let hpx = clamp(vec2<i32>(in.clip.xy), vec2<i32>(0), vec2<i32>(flame_scene.screen.zw) - vec2<i32>(1));
    let depth = textureLoad(half_depth, hpx, 0).r;
    if (depth > 0.0) {
        let screen_uv = in.clip.xy / flame_scene.screen.zw;
        let ray = flame_scene.ray_tl.xyz + screen_uv.x * flame_scene.ray_dx.xyz + screen_uv.y * flame_scene.ray_dy.xyz;
        let t_scene = length(ray) / depth;
        t_far = min(t_far, t_scene);
    }

    if (t_far <= t_near + 0.002) {
        discard;
    }

    let time = camera.time.x;
    let jitter = ign(in.clip.xy);
    let center_dist = distance(center, ro);
    let pal = i32(round(palette));

    // Palettes 8 (warm golden bulb) & 9 (crimson furnace lantern): soft 3D
    // volumetric incandescent light core inside hanging factory lamps/lanterns,
    // depth-clipped against cage bars & lamp shades in 3D space.
    if (pal == 8 || pal == 9) {
        let l_steps = select(12, 8, center_dist > 55.0);
        let dt = (t_far - t_near) / f32(l_steps);
        let local_ds = length(ld * dt);
        let flicker = 0.94 + 0.06 * sin(time * 7.5 + seed) * cos(time * 4.3 - seed * 1.7);
        var l_accum = vec3<f32>(0.0);
        let is_red = pal == 9;
        let core_c = select(vec3<f32>(2.85, 2.45, 1.65), vec3<f32>(2.85, 1.15, 0.55), is_red);
        let mid_c = select(vec3<f32>(1.95, 1.12, 0.34), vec3<f32>(1.95, 0.18, 0.06), is_red);
        let halo_c = select(vec3<f32>(1.15, 0.48, 0.10), vec3<f32>(1.15, 0.05, 0.02), is_red);
        for (var i = 0; i < l_steps; i++) {
            let t_ray = t_near + (f32(i) + jitter) * dt;
            let p = lo + ld * t_ray;
            let d2 = dot(p, p);
            if (d2 >= 0.98) {
                continue;
            }
            let edge = smoothstep(0.98, 0.25, sqrt(d2));
            let core_g = exp(-d2 * 14.5);
            let mid_g = exp(-d2 * 4.4);
            let halo_g = exp(-d2 * 1.8) * edge;
            l_accum += (core_c * core_g * 1.85 + mid_c * mid_g * 0.72 + halo_c * halo_g * 0.28) * local_ds;
        }
        l_accum *= flicker * (1.0 - fog_amount(center_dist) * 0.72);
        if (dot(l_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(l_accum, front_reverse_z(ro, rd, t_near, t_far));
    }

    // Palette 11: Leptys Arcane Purple Dark-Magic Sphere (`VolumetricFxKind::LeptysArcane`,
    // `lept_15` Reflux homing magic balls, orbiting mines, back crystal, `Tower_40` scepter).
    // Pure spherical churning royal-purple & electric violet-magenta plasma orb with a
    // radiant lilac-white energy nucleus, twisting plasma tendrils, soft dark-violet aura,
    // and orbiting purple-lilac arcane sparks (ZERO flame teardrop shape!).
    if (pal == 11) {
        let p_steps = select(18, 12, center_dist > 45.0);
        let dt = (t_far - t_near) / f32(p_steps);
        let local_ds = length(ld * dt);
        var p_accum = vec3<f32>(0.0);
        var p_trans = 1.0;

        let spin_a = time * 3.8 + seed;
        let ca = cos(spin_a);
        let sa = sin(spin_a);
        let spin_b = -time * 2.9 + seed * 1.7;
        let cb = cos(spin_b);
        let sb = sin(spin_b);

        for (var i = 0; i < p_steps; i++) {
            let t_ray = t_near + (f32(i) + jitter) * dt;
            let p = lo + ld * t_ray;
            let d2_p = dot(p, p);
            if (d2_p > 0.9604) {
                continue;
            }
            let d = sqrt(d2_p);
            let env = smoothstep(0.98, 0.36, d);

            // Counter-twisting 3D domain-warped dark-magic plasma swirls inside the sphere
            let q1 = vec3<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca, p.z);
            let q2 = vec3<f32>(p.x, p.y * cb - p.z * sb, p.y * sb + p.z * cb);
            let n_a = fbm3(q1 * 3.1 + vec3<f32>(seed * 2.1, -time * 1.6, time * 2.1));
            let n_b = noise3(q2 * 4.6 + vec3<f32>(n_a * 2.0, -n_a * 1.8, -time * 2.8 + seed * 3.3));
            let swirl = clamp(n_a * 0.56 + n_b * 0.44, 0.0, 1.0);

            // Crisp, high-contrast spherical purple dark-magic orb (NO flat cotton-candy bloom!):
            // - Pin-sharp radiant lilac-white center nucleus (`d < 0.28`)
            // - High-contrast swirling deep royal-violet & electric-magenta plasma eddies
            //   (dark voids right beside crisp luminous filaments so swirls stay sharply legible!)
            // - Razor-defined spherical energy boundary shell (`d ~ 0.62`) + soft dark-indigo outer aura
            let pulse = 0.88 + 0.12 * sin(time * 11.0 + seed);
            let nucleus = exp(-d2_p * 14.5) * pulse;
            let swirl_fil = smoothstep(0.44, 0.82, swirl) * smoothstep(0.78, 0.16, d);
            let deep_core = smoothstep(0.74, 0.22, d) * (0.24 + 0.36 * n_a);
            let rim_shell = exp(-pow((d - 0.62) * 11.5, 2.0)) * (0.60 + 0.65 * smoothstep(0.28, 0.76, n_b)) * env;
            let aura = exp(-d2_p * 2.9) * env * env;

            let col_nucleus = vec3<f32>(2.75, 1.55, 3.85);
            let col_magenta = vec3<f32>(2.45, 0.06, 3.20);
            let col_violet  = vec3<f32>(1.40, 0.03, 3.55);
            let col_indigo  = vec3<f32>(0.50, 0.02, 1.75);

            var em = col_nucleus * (nucleus * 1.90)
                + mix(col_violet, col_magenta, smoothstep(0.32, 0.80, n_b)) * (swirl_fil * 1.40 + rim_shell * 1.55)
                + col_violet * (deep_core * 0.48)
                + col_indigo * (aura * 0.40);
            var dens = nucleus * 0.52 + swirl_fil * 0.34 + deep_core * 0.18 + rim_shell * 0.30 + aura * 0.08;

            // 3 razor-sharp counter-orbiting electric violet-magenta plasma ribbons hugging the sphere
            let r_xy = length(p.xy);
            let theta = atan2(p.y, p.x);
            let y_up = p.z * 0.5 + 0.5;
            for (var k = 0; k < 3; k++) {
                let fk = f32(k);
                let dir_k = select(1.0, -1.3, k == 1);
                let ang_k = y_up * 7.2 * dir_k - time * (5.2 + fk * 1.2) + fk * 2.0943951 + seed;
                let shell_r = (0.58 + 0.07 * sin(y_up * 6.5 - time * 4.0 + fk)) * sqrt(max(1.0 - p.z * p.z * 0.82, 0.06));
                let d_arc = wrap_pi(theta - ang_k) * max(r_xy, 0.10);
                let d_rad = r_xy - shell_r;
                let dr2 = d_arc * d_arc + d_rad * d_rad;
                if (dr2 < 0.045) {
                    let r_core = exp(-dr2 * 380.0);
                    let r_glow = exp(-dr2 * 76.0);
                    let r_col = select(vec3<f32>(1.25, 0.06, 3.05), vec3<f32>(2.35, 0.12, 2.85), k == 1);
                    em += (r_col * r_glow * 0.65 + vec3<f32>(2.65, 1.45, 3.45) * r_core * 1.25) * env;
                    dens += (r_core * 0.42 + r_glow * 0.14) * env;
                }
            }

            if (dens > 0.002) {
                let step_w = local_ds * 1.15;
                p_accum += em * step_w * p_trans;
                p_trans *= exp(-dens * step_w * 0.45);
                if (p_trans < 0.07) {
                    break;
                }
            }
        }

        // Orbiting crackling violet & magenta micro-sparks zipping around the purple magic sphere
        let base_r = clamp(min(radius, half_h) * 0.064, 0.050, 0.14);
        let orb_n = select(10, 6, center_dist > 50.0);
        for (var oi = 0; oi < orb_n; oi++) {
            let rnd = hash33(vec3<i32>(oi * 29 + 11, i32(seed * 19.0) + oi, oi * 43 + 3));
            let spin = select(-1.0, 1.0, (oi & 1) == 0);
            let ang = rnd.z * 6.2831853 + time * (3.4 + rnd.x * 3.4) * spin;
            let elev = sin(time * (2.4 + rnd.y * 2.8) + rnd.x * 12.0) * 0.72;
            let rad_xy = (0.50 + 0.44 * rnd.x) * sqrt(max(1.0 - elev * elev * 0.65, 0.15));
            let orb_world = center + vec3<f32>(cos(ang) * rad_xy, sin(ang) * rad_xy, elev) * scale;
            let twinkle = 0.65 + 0.35 * sin(time * (9.5 + rnd.y * 6.0) + rnd.z * 23.0);
            let orb_r = base_r * mix(0.60, 1.25, rnd.y);
            p_accum += eval_purple_spark(ro, rd, t_near, t_far, orb_world, orb_r, rnd.y > 0.45, twinkle) * 0.75;
        }

        // Soft-knee HDR shoulder keeps the swirling purple eddies, crisp spherical rim,
        // and orbiting purple lightning razor-legible without blowing out to pink cotton-candy!
        p_accum = p_accum / (vec3<f32>(1.0) + p_accum * 0.28);

        let fog = fog_amount(center_dist);
        p_accum *= (1.0 - fog * 0.35);
        if (dot(p_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(p_accum, front_reverse_z(ro, rd, t_near, t_far));
    }

    // Palette 5: true 3D volumetric glowing Teensie cage conjuration orb / vortex.
    if (pal == 5) {
        let p_steps = select(14, 10, center_dist > 36.0);
        let dt = (t_far - t_near) / f32(p_steps);
        let local_ds = length(ld * dt);
        var p_accum = vec3<f32>(0.0);
        var p_trans = 1.0;

        for (var i = 0; i < p_steps; i++) {
            let t_ray = t_near + (f32(i) + jitter) * dt;
            let p = lo + ld * t_ray;
            let d2_p = dot(p, p);
            if (d2_p > 0.9604) {
                continue;
            }
            let d = sqrt(d2_p);
            let env = smoothstep(0.98, 0.35, d);
            let r_xy = length(p.xy);
            let theta = atan2(p.y, p.x);
            let y_up = p.z * 0.5 + 0.5;

            let pulse = 0.84 + 0.16 * sin(time * 9.0 + seed);
            let core_g = exp(-d2_p * 11.7647) * pulse;
            let aura_g = exp(-d2_p * 3.5714) * env;
            let core_col = vec3<f32>(2.30, 2.75, 3.10) * core_g * 1.15
                + mix(vec3<f32>(0.20, 1.15, 2.20), vec3<f32>(1.10, 0.28, 2.05), 0.5 + 0.5 * sin(time * 2.4 + d * 4.5 + seed)) * aura_g * 0.48;
            var em = core_col;
            var dens = core_g * 0.45 + aura_g * 0.14;

            for (var k = 0; k < 3; k++) {
                let fk = f32(k);
                let dir_k = select(1.0, -1.25, k == 1);
                let ang_k = y_up * 7.8 * dir_k - time * (3.6 + fk * 0.9) + fk * 2.0943951 + seed;
                let shell_r = (0.52 + 0.10 * sin(y_up * 6.0 - time * 3.0 + fk)) * sqrt(max(1.0 - p.z * p.z * 0.72, 0.06));
                let d_arc = wrap_pi(theta - ang_k) * max(r_xy, 0.12);
                let d_rad = r_xy - shell_r;
                let d2 = d_arc * d_arc + d_rad * d_rad;
                if (d2 < 0.05) {
                    let ribbon_core = exp(-d2 * 357.14);
                    let ribbon_glow = exp(-d2 * 66.667);
                    let r_col = select(
                        select(
                            vec3<f32>(0.24, 1.55, 2.45),
                            vec3<f32>(1.65, 0.36, 2.35),
                            k == 1,
                        ),
                        vec3<f32>(2.35, 1.72, 0.34),
                        k == 2,
                    );
                    em += (r_col * ribbon_glow * 0.55 + vec3<f32>(2.2, 2.4, 2.7) * ribbon_core * 1.25) * env;
                    dens += (ribbon_core * 0.42 + ribbon_glow * 0.12) * env;
                }
            }

            if (dens > 0.002) {
                let step_w = local_ds * 1.15;
                p_accum += em * step_w * p_trans;
                p_trans *= exp(-dens * step_w * 0.42);
                if (p_trans < 0.08) {
                    break;
                }
            }
        }

        let base_r = clamp(min(radius, half_h) * 0.075, 0.055, 0.14);
        let orb_n = select(12, 8, center_dist > 40.0);
        for (var oi = 0; oi < orb_n; oi++) {
            let rnd = hash33(vec3<i32>(oi * 23 + 7, i32(seed * 17.0) + oi, oi * 41 + 5));
            let spin = select(-1.0, 1.0, (oi & 1) == 0);
            let ang = rnd.z * 6.2831853 + time * (1.8 + rnd.x * 2.2) * spin;
            let elev = sin(time * (1.4 + rnd.y * 1.9) + rnd.x * 12.0) * 0.72;
            let rad_xy = (0.32 + 0.58 * rnd.x) * sqrt(max(1.0 - elev * elev * 0.65, 0.15));
            let orb_world = center + vec3<f32>(cos(ang) * rad_xy, sin(ang) * rad_xy, elev) * scale;
            let twinkle = 0.62 + 0.38 * sin(time * (6.5 + rnd.y * 5.0) + rnd.z * 21.0);
            let orb_r = base_r * mix(0.65, 1.35, rnd.y);
            p_accum += eval_analytic_orb(ro, rd, t_near, t_far, orb_world, orb_r, rnd.y > 0.42, twinkle);
        }

        let fog = fog_amount(center_dist);
        p_accum *= (1.0 - fog * 0.45);
        if (dot(p_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(p_accum, front_reverse_z(ro, rd, t_near, t_far));
    }

    // Palettes 3 & 4: true 3D volumetric Teensie level-entry portal vortex & stardust orbs.
    if (pal == 3 || pal == 4) {
        let is_vortex = pal == 3;
        var p_accum = vec3<f32>(0.0);

        if (is_vortex) {
            let p_steps = select(14, 10, center_dist > 42.0);
            let dt = (t_far - t_near) / f32(p_steps);
            let local_ds = length(ld * dt);
            var p_trans = 1.0;

            for (var i = 0; i < p_steps; i++) {
                let t_ray = t_near + (f32(i) + jitter) * dt;
                let p = lo + ld * t_ray;
                let r2 = dot(p.xy, p.xy);
                let y_up = p.z * 0.5 + 0.5;
                if (r2 > 0.9216 || y_up < 0.01 || y_up > 0.99) {
                    continue;
                }
                let r = sqrt(r2);
                let edge_fade = smoothstep(0.96, 0.72, r) * smoothstep(0.01, 0.08, y_up) * smoothstep(0.99, 0.88, y_up);
                if (edge_fade < 0.004) {
                    continue;
                }

                let theta = atan2(p.y, p.x);
                let sy = sqrt(y_up);
                let funnel_r = mix(0.36, 0.68, sy * mix(1.0, y_up, 0.56));
                var em = vec3<f32>(0.0);
                var dens = 0.0;

                for (var k = 0; k < 4; k++) {
                    let fk = f32(k);
                    let twist_dir = select(1.0, -0.78, k == 3);
                    let wobble = 0.14 * sin(y_up * 7.5 - time * 1.8 + fk * 1.9);
                    let ang_k = y_up * 8.2 * twist_dir - time * (1.25 + 0.18 * fk) + fk * 1.5707963 + wobble + seed * 0.15;
                    let rk = funnel_r * (0.86 + 0.14 * sin(y_up * 5.2 + fk * 1.7 - time * 1.1));
                    let d_rad = r - rk;
                    if (d_rad * d_rad >= 0.045) {
                        continue;
                    }
                    let d_arc = wrap_pi(theta - ang_k) * max(r, 0.16);
                    let d_tube2 = d_arc * d_arc + d_rad * d_rad;
                    if (d_tube2 < 0.045) {
                        let pulse = 0.68 + 0.32 * sin(y_up * 10.5 - time * 3.1 + fk * 2.1);
                        let tube_core = exp(-d_tube2 * 500.0);
                        let tube_glow = exp(-d_tube2 * 95.238);
                        let stream_col = select(
                            select(
                                select(
                                    vec3<f32>(0.88, 0.16, 1.95),
                                    vec3<f32>(0.12, 1.18, 1.85),
                                    k == 1,
                                ),
                                vec3<f32>(1.45, 0.22, 1.48),
                                k == 2,
                            ),
                            vec3<f32>(1.65, 1.18, 0.22),
                            k == 3,
                        );
                        let hot_core = mix(stream_col, vec3<f32>(2.10, 1.95, 2.30), 0.55);
                        let s_w = pulse * smoothstep(0.03, 0.16, y_up) * smoothstep(0.97, 0.80, y_up);
                        em += (stream_col * tube_glow * 0.52 + hot_core * tube_core * 1.45) * s_w;
                        dens += (tube_core * 0.55 + tube_glow * 0.14) * s_w;
                    }
                }

                if (y_up > 0.72) {
                    let z_ring = (y_up - 0.88) * 7.2;
                    let r_wobble = 0.42 + 0.035 * sin(theta * 3.0 - time * 1.5);
                    let d_torus2 = (r - r_wobble) * (r - r_wobble) + z_ring * z_ring;
                    if (d_torus2 < 0.14) {
                        let ring_core = exp(-d_torus2 * 83.333);
                        let ring_halo = exp(-d_torus2 * 18.182);
                        let iris = portal_iridescence(r * 0.9 + theta * (1.0 / 6.2831853) - time * 0.22);
                        em += iris * (ring_core * 1.35 + ring_halo * 0.42);
                        dens += ring_core * 0.40 + ring_halo * 0.12;
                    }
                }

                if (y_up < 0.16) {
                    let z_dais = (y_up - 0.05) * 9.0;
                    let d_rim2 = (r - 0.34) * (r - 0.34) + z_dais * z_dais;
                    if (d_rim2 < 0.06) {
                        let rim_w = exp(-d_rim2 * 83.333) * smoothstep(0.0, 0.04, y_up);
                        let dais_col = mix(vec3<f32>(0.95, 0.28, 1.75), vec3<f32>(1.55, 1.15, 0.28), 0.5 + 0.5 * sin(theta * 2.0 + time * 1.2));
                        em += dais_col * rim_w * 0.65;
                        dens += rim_w * 0.22;
                    }
                }

                if (dens > 0.002) {
                    let step_w = local_ds * edge_fade * 1.25;
                    p_accum += em * step_w * p_trans;
                    p_trans *= exp(-dens * step_w * 0.48);
                    if (p_trans < 0.08) {
                        break;
                    }
                }
            }
        }

        // Exact analytic 3D volumetric orbiting stardust orbs
        let orb_count = select(select(18, 24, is_vortex), 12, center_dist > 55.0);
        let base_orb_r = clamp(min(radius, half_h) * 0.028, 0.11, 0.28);
        if (!is_vortex) {
            // Subtle warm golden volumetric cosmic haze gently shimmering inside stardust clouds
            // (replaces giant flat yellow oval sprite cards such as `menu_00` node 93 with true 3D depth).
            let m_steps = select(8, 5, center_dist > 40.0);
            let m_dt = (t_far - t_near) / f32(m_steps);
            let m_ds = length(ld * m_dt);
            for (var mi = 0; mi < m_steps; mi++) {
                let t_ray = t_near + (f32(mi) + jitter) * m_dt;
                let p = lo + ld * t_ray;
                let d2_p = dot(p, p);
                if (d2_p > 0.9216) {
                    continue;
                }
                let env = smoothstep(0.96, 0.22, sqrt(d2_p));
                let wisp = fbm3(vec3<f32>(p.x * 1.9 + seed * 0.37, p.y * 1.9 - seed * 0.29, p.z * 1.7 - time * 0.32));
                let soft = smoothstep(0.42, 0.86, wisp) * env * env;
                let warm_col = mix(vec3<f32>(1.15, 0.76, 0.16), vec3<f32>(0.78, 0.42, 1.05), 0.18 + 0.14 * sin(time * 0.7 + p.z * 2.5 + seed));
                p_accum += warm_col * (soft * m_ds * 0.055);
            }
        }
        for (var oi = 0; oi < orb_count; oi++) {
            let rnd = hash33(vec3<i32>(oi * 17 + 3, i32(seed * 13.0) + oi, oi * 31 + 11));
            let rise_speed = 0.045 + rnd.x * 0.055;
            let y_cycle = fract(rnd.y + time * rise_speed);
            let life_fade = smoothstep(0.0, 0.14, y_cycle) * smoothstep(1.0, 0.84, y_cycle);
            let spin_dir = select(-1.0, 1.0, (oi & 1) == 0);
            let ang = rnd.z * 6.2831853 + time * (0.28 + rnd.x * 0.34) * spin_dir + y_cycle * 3.4 * spin_dir;
            var local_p: vec3<f32>;
            if (is_vortex) {
                let sy = sqrt(y_cycle);
                let funnel_r = mix(0.32, 0.74, sy * mix(1.0, y_cycle, 0.44));
                let orb_rad_xy = funnel_r * (0.76 + 0.38 * rnd.x) + 0.04 * sin(time * 1.4 + rnd.z * 12.0);
                local_p = vec3<f32>(cos(ang) * orb_rad_xy, sin(ang) * orb_rad_xy, y_cycle * 1.76 - 0.88);
            } else {
                let sx = sqrt(rnd.x);
                let shell_r = 0.18 + 0.70 * (sx * mix(1.0, rnd.x, 0.30));
                let z_bob = (y_cycle * 1.66 - 0.83) * sqrt(max(1.0 - shell_r * shell_r * 0.45, 0.12));
                local_p = vec3<f32>(cos(ang) * shell_r, sin(ang) * shell_r, z_bob);
            }
            let orb_world = center + local_p * scale;
            let twinkle = (0.64 + 0.36 * sin(time * (2.4 + rnd.x * 3.0) + rnd.z * 19.0)) * life_fade;
            let orb_r = base_orb_r * mix(0.62, 1.32, rnd.z);
            let is_gold = select(rnd.y > 0.20, rnd.y > 0.32, is_vortex);
            p_accum += eval_analytic_orb(ro, rd, t_near, t_far, orb_world, orb_r, is_gold, twinkle);
        }

        let fog = fog_amount(center_dist);
        p_accum *= (1.0 - fog * 0.55);
        if (dot(p_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(p_accum, front_reverse_z(ro, rd, t_near, t_far));
    }

    // Torch / brazier volumetric flame (distance-adaptive steps + early radial reject)
    let wind_xy = camera.wind.direction.xy * (camera.wind.direction.z * 0.22);
    let steps = select(select(16, 12, center_dist > 22.0), 8, center_dist > 55.0);
    let dt = (t_far - t_near) / f32(steps);
    let norm_step = dt / max(radius * 1.45, 0.25);

    var accum = vec3<f32>(0.0);
    var transmit = 1.0;

    for (var i = 0; i < steps; i++) {
        let t_ray = t_near + (f32(i) + jitter) * dt;
        let p = lo + ld * t_ray;
        let y_up = p.z * 0.5 + 0.5;
        let p_r2 = dot(p.xy, p.xy);
        if (p_r2 > 0.94 || y_up < 0.01 || y_up > 0.99) {
            continue;
        }

        let y2 = y_up * y_up;
        let sway = vec2<f32>(
            sin(time * 5.6 + seed + y_up * 3.8) * 0.11 + cos(time * 8.9 + seed * 1.7) * 0.04,
            cos(time * 4.9 + seed * 1.3 + y_up * 3.4) * 0.11 + sin(time * 7.7 + seed * 0.8) * 0.04,
        ) * y2 + wind_xy * y2;

        // Rising 3D turbulence (1 fbm3 + 1 offset noise3 = 3 noise3 vs 4 previously)
        let n_coord = vec3<f32>(p.x * 2.1 + seed * 3.1, p.y * 2.1 - seed * 2.3, y_up * 2.8 - time * 3.8);
        let n_a = fbm3(n_coord);
        let n_b = noise3(n_coord * 1.45 + vec3<f32>(5.3, -4.1, -time * 1.6));

        let disp = (vec2<f32>(n_a, n_b) - vec2<f32>(0.5)) * (0.35 + 0.62 * y_up);
        let q_xy = p.xy - sway + disp;
        let r = length(q_xy);

        let sy = sqrt(clamp(y_up, 0.0, 1.0));
        let belly = sin(sy * mix(1.0, y_up, 0.36) * 3.14159265);
        let profile = belly * (0.76 - 0.28 * y_up) * (0.78 + 0.44 * n_a);

        let radial = smoothstep(profile, profile * 0.12, r);
        let vertical = smoothstep(0.0, 0.12, y_up) * smoothstep(1.0, 0.68, y_up);
        let tongue = smoothstep(0.24, 0.78, n_a * 0.68 + n_b * 0.32 + (1.0 - y_up) * 0.28);
        var density = radial * vertical * tongue;

        // Rising tiny ember sparks dancing above the main tongues (skip when far or outside core)
        if (y_up > 0.32 && center_dist < 40.0 && p_r2 < 0.72) {
            let sp = vec3<f32>(p.xy * 4.2 + sway * 1.8, y_up * 4.2 - time * 5.2 + seed * 7.0);
            let sn = noise3(sp);
            let spark = smoothstep(0.86, 0.96, sn) * smoothstep(0.85, 0.18, sqrt(p_r2)) * smoothstep(1.0, 0.72, y_up);
            density += spark * 0.95;
        }

        if (density > 0.005) {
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

    let fog = fog_amount(center_dist);
    accum *= (1.0 - fog * 0.85);
    if (dot(accum, vec3<f32>(1.0)) < 0.002) {
        discard;
    }
    return vec4<f32>(accum, front_reverse_z(ro, rd, t_near, t_far));
}

// ---- Oriented 3D Volumetric Ray-Marched Godray Beams -----------------------
// Replaces flat 2D window/skylight/forest light-beam cards (`raz_light_adnzw`,
// `mar_lucarn_light`, `ptz_lucarn_light*`, `wood_ray*`, etc.) with true 3D
// volume-scattered sunbeams featuring window-pane crepuscular streaks, swirling
// 3D sunlit dust clouds, twinkling suspended motes, Henyey-Greenstein forward
// scattering, and soft depth intersection against rafters, crates & Rayman.

struct BeamVertexIn {
    @location(0) local_pos: vec3<f32>,
    // xyz = world OBB center, w = deterministic seed
    @location(1) center_seed: vec4<f32>,
    // xyz = half-width axis (along window width), w = intensity
    @location(2) axis_u: vec4<f32>,
    // xyz = half-thickness axis (volumetric depth), w = top aperture taper (0.4..0.85)
    @location(3) axis_v: vec4<f32>,
    // xyz = half-length axis pointing FROM window origin (-1) DOWN toward floor (+1), w = striation freq
    @location(4) axis_w: vec4<f32>,
    // rgb = linear sunlit beam color, a = dust mote amount
    @location(5) color_dust: vec4<f32>,
};

struct BeamVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) center_seed: vec4<f32>,
    @location(2) axis_u: vec4<f32>,
    @location(3) axis_v: vec4<f32>,
    @location(4) axis_w: vec4<f32>,
    @location(5) color_dust: vec4<f32>,
};

@vertex
fn vs_beam(in: BeamVertexIn) -> BeamVertexOut {
    let world = in.center_seed.xyz
        + in.axis_u.xyz * in.local_pos.x
        + in.axis_v.xyz * in.local_pos.y
        + in.axis_w.xyz * in.local_pos.z;
    var out: BeamVertexOut;
    out.clip = camera.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.center_seed = in.center_seed;
    out.axis_u = in.axis_u;
    out.axis_v = in.axis_v;
    out.axis_w = in.axis_w;
    out.color_dust = in.color_dust;
    return out;
}

@fragment
fn fs_beam(in: BeamVertexOut) -> @location(0) vec4<f32> {
    let center = in.center_seed.xyz;
    let seed = in.center_seed.w;
    let u = in.axis_u.xyz;
    let v = in.axis_v.xyz;
    let w = in.axis_w.xyz;
    let intensity = in.axis_u.w;
    let taper = clamp(in.axis_v.w, 0.35, 0.92);
    let striation_freq = max(in.axis_w.w, 1.0);

    let uu = max(dot(u, u), 1e-4);
    let vv = max(dot(v, v), 1e-4);
    let ww = max(dot(w, w), 1e-4);
    let half_u = sqrt(uu);
    let half_v = sqrt(vv);
    let half_w = sqrt(ww);
    let w_dir = w / half_w;

    let ro = camera.eye.xyz;
    let to_frag = in.world - ro;
    let frag_dist = length(to_frag);
    if (frag_dist < 1e-4) {
        discard;
    }
    let rd = to_frag / frag_dist;

    // Transform camera ray into the beam's canonical unit OBB `[-1, 1]^3`
    let rel_o = ro - center;
    let lo = vec3<f32>(dot(rel_o, u) / uu, dot(rel_o, v) / vv, dot(rel_o, w) / ww);
    let ld = vec3<f32>(dot(rd, u) / uu, dot(rd, v) / vv, dot(rd, w) / ww);
    let inv_ld = 1.0 / select(ld, vec3<f32>(1e-6), abs(ld) < vec3<f32>(1e-6));
    let t0 = (-vec3<f32>(1.0) - lo) * inv_ld;
    let t1 = ( vec3<f32>(1.0) - lo) * inv_ld;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let t_near = max(max(max(tmin.x, tmin.y), tmin.z), 0.0);
    var t_far = min(min(tmax.x, tmax.y), tmax.z);

    // Clamp strictly against scene opaque depth so crates, beams & Rayman slice into the light!
    let hpx = clamp(vec2<i32>(in.clip.xy), vec2<i32>(0), vec2<i32>(flame_scene.screen.zw) - vec2<i32>(1));
    let depth = textureLoad(half_depth, hpx, 0).r;
    if (depth > 0.0) {
        let screen_uv = in.clip.xy / flame_scene.screen.zw;
        let ray = flame_scene.ray_tl.xyz + screen_uv.x * flame_scene.ray_dx.xyz + screen_uv.y * flame_scene.ray_dy.xyz;
        let t_scene = length(ray) / depth;
        t_far = min(t_far, t_scene);
    }

    if (t_far <= t_near + 0.01) {
        discard;
    }

    let time = camera.time.x;
    let jitter = ign(in.clip.xy);
    let center_dist = distance(center, ro);
    let steps = select(select(16, 12, center_dist > 34.0), 8, center_dist > 80.0);
    let near_beam_detail = center_dist < 30.0;
    let dt = (t_far - t_near) / f32(steps);
    let thick_ref = max((half_u + half_v) * 0.92, 1.5);
    let norm_step = dt / thick_ref;

    // Henyey-Greenstein anisotropic forward scattering toward the window/sun aperture (`-w_dir`)
    let cos_t = dot(rd, -w_dir);
    let g = 0.44;
    let hg_den = max(1.0 + g * g - 2.0 * g * cos_t, 0.14);
    let hg = (1.0 - g * g) / (4.0 * 3.14159265 * pow(hg_den, 1.5));
    let phase = clamp(0.76 + hg * 1.25, 0.68, 1.55);

    let beam_col = in.color_dust.rgb;
    let mote_amt = in.color_dust.a;
    let do_motes = mote_amt > 0.05 && center_dist < 44.0;
    var accum = vec3<f32>(0.0);

    for (var i = 0; i < steps; i++) {
        let t_ray = t_near + (f32(i) + jitter) * dt;
        let p = lo + ld * t_ray;
        // `along = 0.0` at the bright window aperture, `1.0` at the far room/floor end
        let along = p.z * 0.5 + 0.5;
        if (along <= 0.002 || along >= 0.998) {
            continue;
        }

        // Fast superellipse frustum approximation (matches L2.5 within <1.5%, ZERO `pow()` calls!)
        let spread_x = mix(taper, 0.94, along);
        let spread_y = mix(taper * 0.92, 0.94, along);
        let qx = p.x / spread_x;
        let qy = p.y / spread_y;
        let aqx = abs(qx);
        let aqy = abs(qy);
        let r_ell = mix(sqrt(qx * qx + qy * qy), max(aqx, aqy), 0.25);
        let box_guard = smoothstep(0.99, 0.72, max(abs(p.x), abs(p.y)));
        let radial = smoothstep(0.98, 0.14, r_ell) * box_guard;
        if (radial <= 0.002) {
            continue;
        }

        // Luminous warm entrance right at the window glass, streaming clearly across the room air
        let top_soft = smoothstep(0.0, 0.065, along);
        let one_m = 1.0 - along * 0.44;
        let bot_soft = (1.0 - smoothstep(0.60, 0.98, along)) * one_m;
        let axial = top_soft * bot_soft;

        // Distinct crepuscular parallel sub-shafts (mullion / foliage shadow bands streaming
        // along the true 3D light direction, skipping fine 2nd octave past 30m)
        let s_coord = vec3<f32>(qx * striation_freq + seed * 1.7, qy * (striation_freq * 0.90) - seed * 1.3, along * 0.25);
        let sub_a = noise3(s_coord);
        var sub_comb = sub_a;
        if (near_beam_detail) {
            let sub_b = noise3(s_coord * 2.25 + vec3<f32>(4.3, -2.7, 1.9));
            sub_comb = sub_a * 0.60 + sub_b * 0.40;
        }
        let mullion_x = 1.0 - 0.38 * exp(-qx * qx * 26.0) * (1.0 - along * 0.58);
        let mullion_y = 1.0 - 0.32 * exp(-qy * qy * 22.0) * (1.0 - along * 0.58);
        let shafts = (0.40 + 0.92 * smoothstep(0.18, 0.80, sub_comb)) * mullion_x * mullion_y;

        // Slow 3D swirling volumetric dust haze inside the sunlit shaft (lean 1-octave noise)
        let wp = ro + rd * t_ray;
        let d_coord = wp * 0.22 + vec3<f32>(time * 0.055, -time * 0.04, -time * 0.075 + seed);
        let dust_haze = 0.70 + 0.56 * noise3(d_coord);

        // Sparkling suspended sunlit dust motes drifting lazily through the shaft
        var mote = 0.0;
        if (do_motes && r_ell < 0.84) {
            let mp = wp * 1.25 + vec3<f32>(sin(time * 0.35 + wp.z) * 0.18, cos(time * 0.28 + wp.x) * 0.18, -time * 0.20);
            let mn = noise3(mp * 2.4 + vec3<f32>(seed * 3.1));
            mote = smoothstep(0.82, 0.94, mn) * mote_amt * 1.75;
        }

        // Silky soft depth fade against rafters, crates, floor, and Rayman
        let soft_depth = smoothstep(0.0, 0.60, t_far - t_ray) * smoothstep(0.0, 0.35, t_ray);
        let density = radial * axial * shafts * dust_haze * soft_depth;
        let warm_core = mix(beam_col, vec3<f32>(1.0, 0.97, 0.86), (1.0 - along) * 0.24 * (1.0 - min(r_ell, 1.0)));
        let sample_col = warm_core * (density * (0.76 + 0.58 * (1.0 - along)))
            + mix(beam_col, vec3<f32>(1.0, 0.99, 0.90), 0.65) * (mote * radial * axial * soft_depth);
        accum += sample_col * (norm_step * intensity * phase);
    }

    // Filmic shoulder keeps overlapping attic sunbeams rich and golden without washing out wood/crates
    let fog = fog_amount(center_dist);
    accum = (accum / (vec3<f32>(1.0) + accum * 0.88)) * (1.0 - fog * 0.70);
    if (dot(accum, vec3<f32>(1.0)) < 0.002) {
        discard;
    }
    return vec4<f32>(accum, front_reverse_z(ro, rd, t_near, t_far));
}

// ---- Cinematic Full-Resolution Depth-Occluded Optical Lens Flares ----------
// Replaces legacy flat glare/halo billboards (`wood_eclat`, `sfx/lens_ad`,
// `lep_glow`, `eclat*_spritegen`, `lan_light00/01`, `mar_lucarn_light`) with
// native-resolution physically motivated optical glare:
//   - Quad 0: Inverse-power Mie atmospheric veil + delicate chromatically
//     dispersed 6-blade iris diffraction shimmer + refined thin anamorphic sheen
//   - Quads 1..3 (strong on-screen off-axis lights only, NEVER small candles):
//     3 soft-focus, feathered cinema bokeh reflections (rounded hexagonal iris
//     bokeh, anti-reflective coating crescent wash, near-axis chromatic micro-glint)
//     — zero hard wireframe soap-bubble rings!
//   - Smooth 9-tap Gaussian `half_depth` occlusion (never clamps off-screen edges).

struct FlareVertexIn {
    // xyz = world light center, w = world radius scale
    @location(0) pos_radius: vec4<f32>,
    // rgb = linear light source tint, a = intensity multiplier
    @location(1) color_intensity: vec4<f32>,
    // x = ghost strength (0 for candles), y = anamorphic streak strength, z = deterministic seed, w = unused
    @location(2) optical_params: vec4<f32>,
};

struct FlareVertexOut {
    @builtin(position) clip: vec4<f32>,
    // local quad coords in [-1, 1]^2
    @location(0) uv: vec2<f32>,
    // xy = projected light center in half-res pixel coords, z = light reverse-Z depth, w = quad kind (0=main, 1..3=bokeh ghosts)
    @location(1) center_depth_kind: vec4<f32>,
    // rgb = light color, a = effective intensity (distance + edge + fog attenuated)
    @location(2) color_alpha: vec4<f32>,
    // xy = normalized optical axis direction (from screen center toward light), z = anamorphic strength, w = seed
    @location(3) axis_anam_seed: vec4<f32>,
};

fn flare_hex_dist(p: vec2<f32>) -> f32 {
    let q = abs(p);
    // Smoothly rounded 6-blade cinema aperture iris distance
    let h = max(q.x * 0.8660254 + q.y * 0.5, q.y);
    return mix(length(p), h, 0.58);
}

@vertex
fn vs_flare(in: FlareVertexIn, @builtin(vertex_index) vid: u32) -> FlareVertexOut {
    var out: FlareVertexOut;
    out.clip = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(0.0);
    out.center_depth_kind = vec4<f32>(0.0);
    out.color_alpha = vec4<f32>(0.0);
    out.axis_anam_seed = vec4<f32>(0.0);

    let clip_c = camera.view_proj * vec4<f32>(in.pos_radius.xyz, 1.0);
    if (clip_c.w <= 0.20) {
        return out;
    }
    let ndc = clip_c.xyz / clip_c.w;
    // Strict screen-bounds reject so off-screen lights NEVER clamp edge depth or leak artifacts!
    if (abs(ndc.x) > 1.04 || abs(ndc.y) > 1.04 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return out;
    }

    let quad_idx = vid / 6u;
    let qid = vid % 6u;
    let ghost_strength = in.optical_params.x;
    let anamorphic = in.optical_params.y;
    let seed = in.optical_params.z;

    let edge_max = max(abs(ndc.x), abs(ndc.y));
    let axis_len = length(ndc.xy);
    if (quad_idx > 0u) {
        // Collapse ghost quads to zero-area immediately for candles, near-center lights, or near-edge lights!
        if (ghost_strength <= 0.005 || edge_max >= 0.94 || axis_len <= 0.06) {
            return out;
        }
    }

    var corner = vec2<f32>(-1.0, -1.0);
    if (qid == 1u) { corner = vec2<f32>(1.0, -1.0); }
    else if (qid == 2u) { corner = vec2<f32>(1.0, 1.0); }
    else if (qid == 3u) { corner = vec2<f32>(-1.0, -1.0); }
    else if (qid == 4u) { corner = vec2<f32>(1.0, 1.0); }
    else if (qid == 5u) { corner = vec2<f32>(-1.0, 1.0); }

    // Scale occlusion probe to clear the fixture's own housing/globe while still
    // smoothly occluding behind walls, statues, cliffs, branches, and Rayman:
    //   candles (r~1.1) -> ~0.62m, chain lamps (r~1.65) -> ~0.92m, giant lanterns (r~3.2) -> ~1.80m.
    let to_eye = camera.eye.xyz - in.pos_radius.xyz;
    let dist = length(to_eye);
    let view_dir = to_eye / max(dist, 1e-4);
    let pull = min(dist * 0.30, clamp(in.pos_radius.w * 0.56, 0.42, 1.85));
    let probe_clip = camera.view_proj * vec4<f32>(in.pos_radius.xyz + view_dir * pull, 1.0);
    let probe_z = clamp(probe_clip.z / max(probe_clip.w, 0.05), 0.0, 1.0);

    let aspect = max(flame_scene.screen.x / max(flame_scene.screen.y, 1.0), 0.5);
    // Perspective-accurate delicate scale (shrinks naturally at distance — never a giant far-off sticker).
    let base_ndc = clamp((in.pos_radius.w * 0.42) / max(dist, 2.2), 0.022, 0.24);
    let edge_fade = smoothstep(1.04, 0.78, edge_max);
    let dist_fade = smoothstep(130.0, 18.0, dist) * smoothstep(0.85, 2.6, dist);
    let fog = fog_amount(dist);
    var alpha = in.color_intensity.a * edge_fade * dist_fade * (1.0 - fog * 0.82);

    var center_ndc = ndc.xy;
    // Main quad stretches smoothly horizontally only when anamorphic sheen is active.
    let stretch_x = mix(1.22, 2.45, clamp(anamorphic, 0.0, 1.0));
    var half_ext = vec2<f32>(base_ndc * stretch_x / aspect, base_ndc * 1.15);

    if (quad_idx > 0u) {
        // Ghosts fade smoothly to zero near screen edges AND near optical center (natural lens physics).
        let ghost_env = ghost_strength
            * smoothstep(0.94, 0.56, edge_max)
            * smoothstep(0.06, 0.38, axis_len);
        alpha *= ghost_env;
        if (quad_idx == 1u) {
            // Soft warm rounded-hex iris bokeh on opposite side of optical axis
            center_ndc = -ndc.xy * 0.34;
            let r_g = base_ndc * 0.58;
            half_ext = vec2<f32>(r_g / aspect, r_g);
        } else if (quad_idx == 2u) {
            // Broad, deeply defocused complementary anti-reflective coating wash
            center_ndc = -ndc.xy * 0.74;
            let r_g = base_ndc * 0.92;
            half_ext = vec2<f32>(r_g / aspect, r_g);
        } else {
            // Delicate tight near-axis chromatic micro-glint
            center_ndc = ndc.xy * 0.44;
            let r_g = base_ndc * 0.36;
            half_ext = vec2<f32>(r_g / aspect, r_g);
        }
    }

    let half_px = vec2<f32>(
        (ndc.x * 0.5 + 0.5) * flame_scene.screen.z,
        (0.5 - ndc.y * 0.5) * flame_scene.screen.w,
    );
    let axis_dir = select(vec2<f32>(1.0, 0.0), ndc.xy / axis_len, axis_len > 1e-4);

    out.clip = vec4<f32>(center_ndc + corner * half_ext, 0.5, 1.0);
    out.uv = corner;
    out.center_depth_kind = vec4<f32>(half_px.x, half_px.y, probe_z, f32(quad_idx));
    out.color_alpha = vec4<f32>(in.color_intensity.rgb, alpha);
    out.axis_anam_seed = vec4<f32>(axis_dir.x, axis_dir.y, anamorphic, seed);
    return out;
}

@fragment
fn fs_flare(in: FlareVertexOut) -> @location(0) vec4<f32> {
    let alpha = in.color_alpha.a;
    if (alpha < 0.002) {
        discard;
    }
    let dims = vec2<i32>(flame_scene.screen.zw);
    let cpx = vec2<i32>(in.center_depth_kind.xy);
    let light_z = in.center_depth_kind.z;

    // Smooth 3x3 Gaussian-weighted reverse-Z occlusion test around the actual light source.
    // Out-of-bounds taps count as occluded (never clamp to unrelated screen-edge pixels).
    let z_tol = max(light_z * 0.045, 0.00028);
    var vis = 0.0;
    let offs = array<vec2<i32>, 9>(
        vec2<i32>( 0,  0),
        vec2<i32>( 2,  0), vec2<i32>(-2,  0), vec2<i32>( 0,  2), vec2<i32>( 0, -2),
        vec2<i32>( 2,  2), vec2<i32>(-2,  2), vec2<i32>( 2, -2), vec2<i32>(-2, -2),
    );
    let wts = array<f32, 9>(0.24, 0.12, 0.12, 0.12, 0.12, 0.07, 0.07, 0.07, 0.07);
    for (var i = 0; i < 9; i++) {
        let p = cpx + offs[i];
        if (p.x >= 0 && p.x < dims.x && p.y >= 0 && p.y < dims.y) {
            let d = textureLoad(half_depth, p, 0).r;
            if (d <= light_z + z_tol) {
                vis += wts[i];
            }
        }
    }
    if (vis <= 0.02) {
        discard;
    }
    // Smooth optical iris fade curve so passing silhouettes dim glare organically
    vis = vis * vis * (3.0 - 2.0 * vis);

    let col = in.color_alpha.rgb;
    let kind = i32(round(in.center_depth_kind.w));
    let uv = in.uv;
    let axis = in.axis_anam_seed.xy;
    let anamorphic = clamp(in.axis_anam_seed.z, 0.0, 1.0);
    let seed = in.axis_anam_seed.w;
    var rgb = vec3<f32>(0.0);

    if (kind == 0) {
        // Aspect-corrected radial space matching `stretch_x` in `vs_flare`
        let stretch_x = mix(1.22, 2.45, anamorphic);
        let p_rad = vec2<f32>(uv.x * (stretch_x / 1.15), uv.y);
        let r2 = dot(p_rad, p_rad);
        let r = sqrt(r2);
        // Smooth C2 radial window guarantees zero visible quad boundary anywhere
        let rad_win = smoothstep(1.0, 0.18, r);
        let box_win = smoothstep(1.0, 0.78, max(abs(uv.x), abs(uv.y)));

        // 1. Physically based inverse-power Mie atmospheric glare veil (velvety smooth!)
        let core = pow(1.0 / (1.0 + r2 * 28.0), 2.0) * 0.56;
        let mid_veil = (1.0 / (1.0 + r2 * 6.5)) * 0.30 * rad_win * rad_win;
        let soft_bloom = (1.0 / (1.0 + r2 * 2.4)) * 0.12 * rad_win * rad_win * rad_win;

        // 2. Delicate, fine 6+12 blade iris diffraction shimmer with subtle RGB spectral dispersion
        let ang = atan2(p_rad.y, p_rad.x);
        let rot = 0.22 + seed * 0.15;
        let ray6 = pow(abs(cos(ang * 3.0 + rot)), 24.0);
        let ray12 = pow(abs(cos(ang * 6.0 + rot + 0.52)), 38.0) * 0.45;
        let rays = (ray6 + ray12) * rad_win;
        // Subtle radial spectral fringes along the diffraction needles (red outer, blue tighter)
        let ray_spec = vec3<f32>(
            exp(-r * 2.90) * 1.08,
            exp(-r * 3.25),
            exp(-r * 3.70) * 0.96,
        );
        let ray_gain = 0.08 + 0.15 * anamorphic;

        // 3. Refined ultra-thin anamorphic glass sheen (whisper-soft on candles, sleek on bright lamps!)
        let st_core = exp(-abs(uv.y) * 28.0);
        let st_soft = exp(-abs(uv.y) * 9.5) * 0.24;
        let st_x = (1.0 / (1.0 + uv.x * uv.x * 6.5)) * smoothstep(1.0, 0.12, abs(uv.x));
        let streak = (st_core + st_soft) * st_x * (0.36 * anamorphic);
        let st_tint = mix(col, vec3<f32>(col.r * 0.94, col.g * 1.02, col.b * 1.24), clamp(abs(uv.x) * 0.85, 0.0, 0.55));

        // Subtle organic atmospheric scintillation (gentle, never strobe-like)
        let breathe = 0.95 + 0.05 * sin(camera.time.x * 2.4 + seed * 5.7);
        let hot_core = mix(col, vec3<f32>(1.0, 0.99, 0.96), 0.42);

        rgb = (
            hot_core * core
            + col * (mid_veil + soft_bloom)
            + col * ray_spec * (rays * ray_gain)
            + st_tint * streak
        ) * (box_win * breathe);
    } else if (kind == 1) {
        // Quad 1: Soft-focus rounded hexagonal cinema iris bokeh with chromatic axis shift
        let shift = axis * 0.055;
        let hr = flare_hex_dist(uv - shift);
        let hg = flare_hex_dist(uv);
        let hb = flare_hex_dist(uv + shift);
        let bokeh = vec3<f32>(
            smoothstep(0.95, 0.22, hr) * (0.55 + 0.45 * smoothstep(0.42, 0.82, hr)),
            smoothstep(0.95, 0.22, hg) * (0.55 + 0.45 * smoothstep(0.42, 0.82, hg)),
            smoothstep(0.95, 0.22, hb) * (0.55 + 0.45 * smoothstep(0.42, 0.82, hb)),
        );
        // Subtle warm-gold to violet cinema lens coating tint
        let coat = mix(col, vec3<f32>(col.r * 1.05, col.g * 0.96, col.b * 1.15), 0.28);
        rgb = coat * bokeh * 0.068;
    } else if (kind == 2) {
        // Quad 2: Broad, deeply defocused complementary anti-reflective lens coating wash
        let r2 = dot(uv, uv);
        if (r2 >= 0.98) {
            discard;
        }
        let r = sqrt(r2);
        let wash = exp(-r2 * 3.8) * smoothstep(0.98, 0.25, r);
        // Gentle directional crescent facing back toward the light source (like real curved lens glass)
        let dir_u = uv / max(r, 1e-4);
        let crescent = 0.62 + 0.38 * clamp(dot(dir_u, -axis), -1.0, 1.0);
        // Subtle anti-reflective lens coating tint (soft cool teal-indigo tint on warm lights)
        let ar_tint = mix(col, vec3<f32>(0.55, 0.78, 1.00), 0.34);
        rgb = ar_tint * (wash * crescent * 0.052);
    } else {
        // Quad 3: Tight near-axis soft chromatic micro-glint
        let shift = axis * 0.075;
        let dr = dot(uv - shift, uv - shift);
        let dg = dot(uv, uv);
        let db = dot(uv + shift, uv + shift);
        let dot_rgb = vec3<f32>(exp(-dr * 6.8), exp(-dg * 6.8), exp(-db * 6.8));
        let win = smoothstep(0.96, 0.35, length(uv));
        rgb = mix(col, vec3<f32>(1.0, 0.96, 0.90), 0.25) * (dot_rgb * win * 0.065);
    }

    rgb *= alpha * vis;
    if (dot(rgb, vec3<f32>(1.0)) < 0.0004) {
        discard;
    }
    return vec4<f32>(rgb, 0.0);
}
