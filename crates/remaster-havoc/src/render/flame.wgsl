// 3D volumetric raymarched torch/brazier flames and Teensie portal vortexes.
// Renders back faces of per-effect bounding boxes in normalized [-1, 1]^3 local
// space, intersecting the view ray against both the box and the opaque scene
// depth buffer so flames & portals nestle smoothly into stone geometry and look
// genuinely 3D from every viewing angle (including straight down).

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

fn hash33(p: vec3<i32>) -> vec3<f32> {
    let hx = pcg(bitcast<u32>(p.x) ^ pcg(bitcast<u32>(p.y) ^ pcg(bitcast<u32>(p.z) + 0x9e3779b9u)));
    let hy = pcg(hx ^ 0x85ebca6bu);
    let hz = pcg(hy ^ 0xc2b2ae35u);
    return vec3<f32>(f32(hx), f32(hy), f32(hz)) * (1.0 / 4294967296.0);
}

fn wrap_pi(a: f32) -> f32 {
    return fract((a + 3.14159265) * (1.0 / 6.2831853)) * 6.2831853 - 3.14159265;
}

// Analytic 3D glowing volumetric orb contribution along world ray `(ro, rd)`
// within `[t_near, t_far]`. Because every orb is evaluated analytically in true
// 3D world space (never slice-sampled), orbs stay perfectly spherical, crisp,
// and artifact-free from every viewing angle (ground, side, or straight down).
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
    let perp = ro + rd * t_c - orb_pos;
    let d2 = dot(perp, perp);
    let r2 = max(orb_r * orb_r, 1e-4);
    if (d2 > r2 * 9.5) {
        return vec3<f32>(0.0);
    }
    // Smooth near-camera fade so walking right through an orb never pops.
    let near_fade = smoothstep(0.65, 2.2, t_c);
    // Soft depth-edge fade when orb sits right against opaque scene geometry.
    let occ_fade = smoothstep(0.0, orb_r * 1.4, t_far - t_c);
    let core = exp(-d2 / (r2 * 0.22));
    let mid = exp(-d2 / (r2 * 0.95));
    let halo = exp(-d2 / (r2 * 3.10));

    let gold_col = vec3<f32>(2.40, 2.18, 1.15) * core * 1.35
        + vec3<f32>(1.65, 1.20, 0.14) * mid * 0.62
        + vec3<f32>(0.95, 0.62, 0.05) * halo * 0.22;
    let viol_col = vec3<f32>(1.85, 1.45, 2.55) * core * 1.25
        + vec3<f32>(0.88, 0.24, 1.75) * mid * 0.58
        + vec3<f32>(0.24, 0.72, 1.25) * halo * 0.22;
    return select(viol_col, gold_col, is_gold) * (twinkle * near_fade * occ_fade);
}

// Iridescent Teensie portal hue ramp (emerald -> cyan -> royal violet -> magenta -> gold).
fn portal_iridescence(t: f32) -> vec3<f32> {
    let a = vec3<f32>(0.48, 0.42, 0.62);
    let b = vec3<f32>(0.46, 0.40, 0.36);
    let c = vec3<f32>(1.0, 1.0, 1.0);
    let d = vec3<f32>(0.76, 0.24, 0.06);
    return max(a + b * cos(6.2831853 * (c * t + d)), vec3<f32>(0.04));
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
    let jitter = ign(in.clip.xy);

    // Palette 5: true 3D volumetric glowing Teensie cage conjuration orb / vortex.
    if (palette >= 4.5) {
        let p_steps = 16;
        let dt = (t_far - t_near) / f32(p_steps);
        let local_ds = length(ld * dt);
        var p_accum = vec3<f32>(0.0);
        var p_trans = 1.0;

        for (var i = 0; i < p_steps; i++) {
            let t_ray = t_near + (f32(i) + jitter) * dt;
            let p = lo + ld * t_ray; // normalized [-1, 1]^3
            let d = length(p);
            if (d > 0.98) {
                continue;
            }
            let env = smoothstep(0.98, 0.35, d);
            let r_xy = length(p.xy);
            let theta = atan2(p.y, p.x);
            let y_up = p.z * 0.5 + 0.5;

            // Radiant breathing white-cyan / amethyst inner plasma core
            let pulse = 0.84 + 0.16 * sin(time * 9.0 + seed);
            let core_g = exp(-(d * d) / 0.085) * pulse;
            let aura_g = exp(-(d * d) / 0.28) * env;
            let core_col = vec3<f32>(2.30, 2.75, 3.10) * core_g * 1.15
                + mix(vec3<f32>(0.20, 1.15, 2.20), vec3<f32>(1.10, 0.28, 2.05), 0.5 + 0.5 * sin(time * 2.4 + d * 4.5 + seed)) * aura_g * 0.48;
            var em = core_col;
            var dens = core_g * 0.45 + aura_g * 0.14;

            // Three rapid counter-spinning 3D arcane ribbons hugging the conjuration sphere
            for (var k = 0; k < 3; k++) {
                let fk = f32(k);
                let dir_k = select(1.0, -1.25, k == 1);
                let ang_k = y_up * 7.8 * dir_k - time * (3.6 + fk * 0.9) + fk * 2.0943951 + seed;
                let shell_r = (0.52 + 0.10 * sin(y_up * 6.0 - time * 3.0 + fk)) * sqrt(max(1.0 - p.z * p.z * 0.72, 0.06));
                let d_arc = wrap_pi(theta - ang_k) * max(r_xy, 0.12);
                let d_rad = r_xy - shell_r;
                let d2 = d_arc * d_arc + d_rad * d_rad;
                if (d2 < 0.05) {
                    let ribbon_core = exp(-d2 / 0.0028);
                    let ribbon_glow = exp(-d2 / 0.015);
                    let r_col = select(
                        select(
                            vec3<f32>(0.24, 1.55, 2.45), // electric cyan
                            vec3<f32>(1.65, 0.36, 2.35), // royal orchid-violet
                            k == 1,
                        ),
                        vec3<f32>(2.35, 1.72, 0.34),     // astral gold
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

        // 14 crisp analytic 3D electric/stardust sparks orbiting rapidly in 3D space
        let base_r = clamp(min(radius, half_h) * 0.075, 0.055, 0.14);
        for (var oi = 0; oi < 14; oi++) {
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

        let fog = fog_amount(center);
        p_accum *= (1.0 - fog * 0.45);
        if (dot(p_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(p_accum, 1.0);
    }

    // Palettes 3 & 4: true 3D volumetric Teensie level-entry portal vortex & stardust orbs.
    if (palette >= 2.5) {
        let is_vortex = palette < 3.5;
        var p_accum = vec3<f32>(0.0);

        if (is_vortex) {
            // Lean 18-step analytic raymarch (zero 3D noise calls): crisp, clear-air
            // helical energy streams + iridescent top crown ring + subtle dais halo.
            let p_steps = 18;
            let dt = (t_far - t_near) / f32(p_steps);
            let local_ds = length(ld * dt);
            var p_trans = 1.0;

            for (var i = 0; i < p_steps; i++) {
                let t_ray = t_near + (f32(i) + jitter) * dt;
                let p = lo + ld * t_ray; // normalized [-1, 1]^3
                let r = length(p.xy);
                let y_up = p.z * 0.5 + 0.5;
                if (r > 0.96 || y_up < 0.01 || y_up > 0.99) {
                    continue;
                }
                let edge_fade = smoothstep(0.96, 0.72, r) * smoothstep(0.01, 0.08, y_up) * smoothstep(0.99, 0.88, y_up);
                if (edge_fade < 0.004) {
                    continue;
                }

                let theta = atan2(p.y, p.x);
                // Graceful funnel widening from the stone dais rim up to the floating portal crown.
                let funnel_r = mix(0.36, 0.68, pow(y_up, 0.78));
                var em = vec3<f32>(0.0);
                var dens = 0.0;

                // Four distinct, crisp 3D helical energy ribbons spiralling smoothly upward.
                for (var k = 0; k < 4; k++) {
                    let fk = f32(k);
                    let twist_dir = select(1.0, -0.78, k == 3);
                    let wobble = 0.14 * sin(y_up * 7.5 - time * 1.8 + fk * 1.9);
                    let ang_k = y_up * 8.2 * twist_dir - time * (1.25 + 0.18 * fk) + fk * 1.5707963 + wobble + seed * 0.15;
                    let rk = funnel_r * (0.86 + 0.14 * sin(y_up * 5.2 + fk * 1.7 - time * 1.1));
                    let d_arc = wrap_pi(theta - ang_k) * max(r, 0.16);
                    let d_rad = r - rk;
                    let d_tube2 = d_arc * d_arc + d_rad * d_rad;
                    if (d_tube2 < 0.045) {
                        let pulse = 0.68 + 0.32 * sin(y_up * 10.5 - time * 3.1 + fk * 2.1);
                        let tube_core = exp(-d_tube2 / 0.0020);
                        let tube_glow = exp(-d_tube2 / 0.0105);
                        let stream_col = select(
                            select(
                                select(
                                    vec3<f32>(0.88, 0.16, 1.95), // royal violet
                                    vec3<f32>(0.12, 1.18, 1.85), // luminous cyan-emerald
                                    k == 1,
                                ),
                                vec3<f32>(1.45, 0.22, 1.48),     // electric magenta
                                k == 2,
                            ),
                            vec3<f32>(1.65, 1.18, 0.22),         // counter-spiralling astral gold
                            k == 3,
                        );
                        let hot_core = mix(stream_col, vec3<f32>(2.10, 1.95, 2.30), 0.55);
                        let s_w = pulse * smoothstep(0.03, 0.16, y_up) * smoothstep(0.97, 0.80, y_up);
                        em += (stream_col * tube_glow * 0.52 + hot_core * tube_core * 1.45) * s_w;
                        dens += (tube_core * 0.55 + tube_glow * 0.14) * s_w;
                    }
                }

                // Crisp overhead iridescent Teensie portal crown torus right beneath the sky ring.
                if (y_up > 0.72) {
                    let z_ring = (y_up - 0.88) * 7.2;
                    let r_wobble = 0.42 + 0.035 * sin(theta * 3.0 - time * 1.5);
                    let d_torus2 = (r - r_wobble) * (r - r_wobble) + z_ring * z_ring;
                    if (d_torus2 < 0.14) {
                        let ring_core = exp(-d_torus2 / 0.012);
                        let ring_halo = exp(-d_torus2 / 0.055);
                        let iris = portal_iridescence(r * 0.9 + theta * (1.0 / 6.2831853) - time * 0.22);
                        em += iris * (ring_core * 1.35 + ring_halo * 0.42);
                        dens += ring_core * 0.40 + ring_halo * 0.12;
                    }
                }

                // Delicate arcane rim ring hugging the carved stone dais medallion (open center).
                if (y_up < 0.16) {
                    let z_dais = (y_up - 0.05) * 9.0;
                    let d_rim2 = (r - 0.34) * (r - 0.34) + z_dais * z_dais;
                    if (d_rim2 < 0.06) {
                        let rim_w = exp(-d_rim2 / 0.012) * smoothstep(0.0, 0.04, y_up);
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

        // Exact analytic 3D volumetric orbiting stardust orbs (true 3D world-space spheres,
        // razor-crisp from ground level, side views, and straight top-down).
        let orb_count = select(16, 28, is_vortex);
        let base_orb_r = clamp(min(radius, half_h) * 0.026, 0.11, 0.28);
        for (var oi = 0; oi < orb_count; oi++) {
            let rnd = hash33(vec3<i32>(oi * 17 + 3, i32(seed * 13.0) + oi, oi * 31 + 11));
            let rise_speed = 0.045 + rnd.x * 0.055;
            let y_cycle = fract(rnd.y + time * rise_speed);
            // Smooth fade-in at bottom and fade-out at top so orbs never pop in/out.
            let life_fade = smoothstep(0.0, 0.14, y_cycle) * smoothstep(1.0, 0.84, y_cycle);
            let spin_dir = select(-1.0, 1.0, (oi & 1) == 0);
            let ang = rnd.z * 6.2831853 + time * (0.28 + rnd.x * 0.34) * spin_dir + y_cycle * 3.4 * spin_dir;
            var local_p: vec3<f32>;
            if (is_vortex) {
                let funnel_r = mix(0.32, 0.74, pow(y_cycle, 0.72));
                let orb_rad_xy = funnel_r * (0.76 + 0.38 * rnd.x) + 0.04 * sin(time * 1.4 + rnd.z * 12.0);
                local_p = vec3<f32>(cos(ang) * orb_rad_xy, sin(ang) * orb_rad_xy, y_cycle * 1.76 - 0.88);
            } else {
                let shell_r = 0.22 + 0.62 * pow(rnd.x, 0.65);
                let z_bob = (y_cycle * 1.6 - 0.8) * sqrt(max(1.0 - shell_r * shell_r * 0.5, 0.1));
                local_p = vec3<f32>(cos(ang) * shell_r, sin(ang) * shell_r, z_bob);
            }
            let orb_world = center + local_p * scale;
            let twinkle = (0.64 + 0.36 * sin(time * (2.4 + rnd.x * 3.0) + rnd.z * 19.0)) * life_fade;
            let orb_r = base_orb_r * mix(0.68, 1.38, rnd.z);
            let is_gold = rnd.y > 0.32;
            p_accum += eval_analytic_orb(ro, rd, t_near, t_far, orb_world, orb_r, is_gold, twinkle);
        }

        let fog = fog_amount(center);
        p_accum *= (1.0 - fog * 0.55);
        if (dot(p_accum, vec3<f32>(1.0)) < 0.002) {
            discard;
        }
        return vec4<f32>(p_accum, 1.0);
    }

    let wind_xy = camera.wind.direction.xy * (camera.wind.direction.z * 0.22);
    let steps = 20;
    let dt = (t_far - t_near) / f32(steps);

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
