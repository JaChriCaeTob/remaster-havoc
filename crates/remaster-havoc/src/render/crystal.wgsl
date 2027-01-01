// Modern refractive crystal & antique church-window glass shader:
//
// Mode 0 (`material.water2.x < 0.5`) — Cut Gemstones (yellow, red, green gems):
// - Analytical 3D internal pavilion facets (total internal reflection inside the gem)
//   creating sharp dark-next-to-brilliant internal crystal shards on every face
// - Deep Beer-Lambert jewel absorption (rich blood-ruby / emerald / honey-amber,
//   never washed-out pastel or chalky milky-white)
// - Screen-space optical refraction with prismatic RGB dispersion fire
// - Geometric facet-ridge diamond edge highlights + razor-sharp HDR clear-coat specular
//
// Mode 1 (`material.water2.x >= 0.5`) — Smooth Leaded Stained & Architectural Glass:
// - 100% smooth vertex normals (zero flat-triangle seams on curved domes/lanterns)
// - Texture-derived leaded-glass bevel/pillow normals from the dark lead-came borders
// - Optical screen-space refraction warping geometry behind the glass panes
// - Symmetric, glare-free Fresnel sky sheen + rich backlit stained-glass transmittance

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
    // Packed shader parameters:
    // Crystal:  x=IOR, y=transparency, z=dispersion, w=specular
    // Glass:    x=IOR, y=transparency, z=bump,       w=specular
    // Bubble:   x=IOR, y=iridescence,  z=dispersion, w=specular
    // Gold:     rgb=24k metallic F0 tint, w=specular
    // HeatHaze:      x=strength, y=rise_speed, z=wave_freq, w=mode (0=curtain, 1=cone, 2=puff)
    // VortexTornado: x=refract_strength, y=density, z=spin_speed, w=glow
    crystal: vec4<f32>,
    // x: 0.0 = crystal gem, 1.0 = leaded/imperfect glass, 2.0 = soap/arcane bubble,
    //    3.0 = reflective 24k gold, 4.0 = Alyx sloshing liquid-in-glass,
    //    5.0 = clear cut diamond glass, 6.0 = blast shockwave / Doppler / volumetric trail,
    //    7.0 = Reflux arcane rune shield, 8.0 = physical optical heat haze,
    //    9.0 = volumetric 3D Vortex tornado & helical slipstream ribbons
    // y: spatial ripple frequency (glass) / arcane flag (bubble) / polish (gold) /
    //    fill (liquid_glass) / warm mirage crest sheen (heat_haze)
    // z: industrial imperfections (glass) / wobble scale (liquid_glass)
    water2: vec4<f32>,
    // LiquidGlass: rgb = meniscus foam highlight tint
    wind: vec4<f32>,
    offset: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
};

struct CrystalPass {
    // xy: viewport size in pixels, zw: 1 / viewport size
    screen: vec4<f32>,
    // Camera world-space basis for physically directional screen-space refraction
    view_right: vec4<f32>,
    view_up: vec4<f32>,
    view_fwd: vec4<f32>,
};

struct MoverTransform {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> movers: array<MoverTransform>;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(1) @binding(3) var tex1: texture_2d<f32>;
@group(1) @binding(4) var samp1: sampler;
@group(2) @binding(0) var<uniform> pass_data: CrystalPass;
@group(2) @binding(1) var scene_bg: texture_2d<f32>;
@group(2) @binding(2) var linear_clamp: sampler;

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
    @location(4) uv1: vec2<f32>,
    // LiquidGlass: x = normalized local height (-1..1), y = slosh plane dz, z = agitation, w = 1 if dynamic
    @location(5) liquid: vec4<f32>,
};

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    var out: VertexOut;
    var pos = v.position;
    var norm = v.normal;
    if (inst > 0u) {
        let mv = movers[inst];
        pos = (mv.model * vec4<f32>(pos, 1.0)).xyz;
        if (dot(norm, norm) > 1e-8) {
            let wn = (mv.normal * vec4<f32>(norm, 0.0)).xyz;
            let wn2 = dot(wn, wn);
            norm = select(vec3<f32>(0.0), wn * inverseSqrt(wn2), wn2 > 1e-8);
        }
    }
    // Bay #33 Hoodmonger Blunderbuss Doppler Mach Cone (`water2.x == 6.0 && crystal.x in (-2.25..-1.5)`):
    // Displace 4 fast-streaking, expanding, quick-fading shock rings physically outward along the
    // smooth analytical world-space normal as they sweep backward behind the incandescent plasma nose!
    if (material.water2.x >= 5.5 && material.water2.x < 6.5 && material.crystal.x < -1.5 && material.crystal.x > -2.25) {
        let n_len2 = dot(norm, norm);
        if (n_len2 > 1e-6) {
            let n_dir = norm * inverseSqrt(n_len2);
            let t = camera.time.x;
            let ax = clamp(v.uv0.x, 0.0, 1.0);
            var ring_bulge = 0.0;
            for (var ri = 0; ri < 4; ri = ri + 1) {
                let p = fract(t * 3.10 + f32(ri) * 0.25);
                let center = mix(0.07, 0.86, p);
                let d = ax - center;
                let w = select(mix(0.016, 0.030, p), mix(0.042, 0.074, p), d > 0.0);
                let prof = exp(-(d * d) / max(w * w, 1e-5));
                let life = smoothstep(0.0, 0.10, p) * pow(1.0 - p, 1.95);
                ring_bulge += prof * life;
            }
            let end_damp = smoothstep(0.0, 0.05, ax) * (1.0 - smoothstep(0.80, 0.96, ax));
            pos += n_dir * (ring_bulge * end_damp * 0.105);
        }
    }
    out.clip = camera.view_proj * vec4<f32>(pos, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0;
    out.world = pos;
    out.normal = norm;
    out.uv1 = v.uv1;
    out.liquid = v.wind;
    return out;
}

fn fog_amount(world: vec3<f32>) -> f32 {
    if (material.fog_color.a < -0.5) {
        return 0.0;
    }
    let use_mat = material.fog_color.a > 0.5;
    if (!use_mat && camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let to_pt = world - camera.eye.xyz;
    let d = length(to_pt);
    let f = select(camera.fog, material.fog_params, use_mat);
    var t = select(0.0, 1.0, d >= f.x);
    if (f.y > f.x) {
        t = clamp((d - f.x) / (f.y - f.x), 0.0, 1.0);
    }
    var amount = mix(f.z, f.w, t);
    if (camera.time.y > 0.5 && f.w > 0.01) {
        let ray_up = to_pt.z / max(d, 0.001);
        let sky_clear = 1.0 - smoothstep(0.08, 0.36, ray_up);
        let far_ref = max(f.y, 120.0);
        let dist_mist = smoothstep(max(f.x, 24.0), far_ref, d);
        let below_eye = clamp((camera.eye.z - world.z + 4.0) / 36.0, 0.0, 1.0);
        let valley_mist = dist_mist * below_eye * sky_clear * (0.18 * f.w);
        amount = min(amount + valley_mist * (1.0 - amount), max(f.w, 0.85));
    }
    return amount;
}

fn fog_tint(world: vec3<f32>) -> vec3<f32> {
    let use_mat = material.fog_color.a > 0.5;
    let base_rgb = select(camera.fog_color.rgb, material.fog_color.rgb, use_mat);
    let same_zone = !use_mat || length(material.fog_color.rgb - camera.fog_color.rgb) < 0.04;
    if (camera.time.y > 0.5 && same_zone && camera.background.a > 0.5) {
        let bg_luma = dot(camera.background.rgb, vec3<f32>(0.299, 0.587, 0.114));
        if (bg_luma > 0.04) {
            let d = distance(world, camera.eye.xyz);
            let f = select(camera.fog, material.fog_params, use_mat);
            let far_ref = max(f.y, 120.0);
            return mix(base_rgb, camera.background.rgb, smoothstep(far_ref * 0.55, far_ref * 1.15, d) * 0.65);
        }
    }
    return base_rgb;
}

// High-contrast studio/sky environment probe so polished glass & gems show
// deep dark contrasts right next to crisp sky highlights (never milky grey).
fn studio_env(dir: vec3<f32>, sky_base: vec3<f32>) -> vec3<f32> {
    let up = dir.z;
    // Deep shadow band below horizon, sharp bright horizon rim, crisp sky dome above
    let ground = sky_base * 0.14;
    let horizon = mix(sky_base * 0.9 + vec3<f32>(0.22, 0.25, 0.30), vec3<f32>(1.05, 1.02, 0.98), 0.45);
    let zenith = mix(sky_base * 0.55, vec3<f32>(0.42, 0.56, 0.85), 0.50);
    var col = select(
        mix(ground, horizon, smoothstep(-0.55, 0.02, up)),
        mix(horizon, zenith, smoothstep(0.0, 0.65, up)),
        up > 0.0,
    );
    // Two crisp overhead key windows + warm side bounce for jewel scintillation
    let k1 = normalize(vec3<f32>(0.38, -0.28, 0.88));
    let k2 = normalize(vec3<f32>(-0.66, 0.44, 0.61));
    let k3 = normalize(vec3<f32>(0.18, 0.78, 0.60));
    col += vec3<f32>(1.65, 1.58, 1.45) * pow(max(dot(dir, k1), 0.0), 48.0);
    col += vec3<f32>(0.95, 1.08, 1.35) * pow(max(dot(dir, k2), 0.0), 32.0);
    col += vec3<f32>(1.10, 0.95, 0.82) * pow(max(dot(dir, k3), 0.0), 28.0);
    return col;
}

// Smooth, azimuth-symmetric reflection dome for architectural & stained glass.
// No directional point-light hotspots, so curved domes and lanterns look rich,
// smooth, and glossy from all 360 degrees without one-sided white glare.
fn glass_env(dir: vec3<f32>, sky_base: vec3<f32>) -> vec3<f32> {
    let up = dir.z;
    let ground = sky_base * 0.28 + vec3<f32>(0.04, 0.05, 0.08);
    let horizon = mix(sky_base * 0.85 + vec3<f32>(0.18, 0.20, 0.24), vec3<f32>(0.76, 0.80, 0.86), 0.32);
    let zenith = mix(sky_base * 0.65 + vec3<f32>(0.12, 0.16, 0.26), vec3<f32>(0.48, 0.62, 0.88), 0.38);
    return select(
        mix(ground, horizon, smoothstep(-0.65, 0.05, up)),
        mix(horizon, zenith, smoothstep(0.0, 0.72, up)),
        up > 0.0,
    );
}

// Smooth mask separating colored/clear glass panes (1.0) from dark lead cames / mullions (0.0).
fn glass_pane_height(rgb: vec3<f32>) -> f32 {
    let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
    let max_c = max(rgb.r, max(rgb.g, rgb.b));
    let min_c = min(rgb.r, min(rgb.g, rgb.b));
    let chroma = max_c - min_c;
    return smoothstep(0.05, 0.24, luma + chroma * 0.72);
}

fn shade_glass(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    // Perform all implicit-derivative texture samples and dpdx/dpdy in uniform
    // control flow before any alpha discard.
    let tex_sample = textureSample(tex0, samp0, in.uv0);
    let tex_dim = max(vec2<f32>(textureDimensions(tex0, 0)), vec2<f32>(64.0));
    let eps = max(vec2<f32>(2.4) / tex_dim, vec2<f32>(0.012));
    let s_r = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>( eps.x, 0.0), 1.25).rgb;
    let s_l = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(-eps.x, 0.0), 1.25).rgb;
    let s_u = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0,  eps.y), 1.25).rgb;
    let s_d = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0, -eps.y), 1.25).rgb;

    let eps2 = eps * 2.2;
    let w_r = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>( eps2.x, 0.0), 2.0).rgb;
    let w_l = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(-eps2.x, 0.0), 2.0).rgb;
    let w_u = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0,  eps2.y), 2.0).rgb;
    let w_d = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0, -eps2.y), 2.0).rgb;

    let dpx = dpdx(in.world);
    let dpy = dpdy(in.world);
    let duvx = dpdx(in.uv0);
    let duvy = dpdy(in.uv0);

    if (tex_sample.a < 0.04) {
        discard;
    }

    let ior = max(material.crystal.x, 1.05);
    let base_transparency = clamp(material.crystal.y, 0.0, 0.95);
    let bump_strength = material.crystal.z;
    let spec_strength = material.crystal.w;

    // 100% smooth vertex normal so curved domes and lanterns never show triangle seams.
    let base_n = n_smooth;

    // Smooth UV cotangent basis projected onto base_n's tangent plane.
    let dp1 = dpx - base_n * dot(dpx, base_n);
    let dp2 = dpy - base_n * dot(dpy, base_n);
    let sign_w = select(1.0, -1.0, dot(cross(dp1, dp2), base_n) < 0.0);
    let dp2_perp = cross(dp2, base_n);
    let dp1_perp = cross(base_n, dp1);
    let raw_t = (dp2_perp * duvx.x + dp1_perp * duvy.x) * sign_w;
    let raw_b = (dp2_perp * duvx.y + dp1_perp * duvy.y) * sign_w;
    let max_tb = max(dot(raw_t, raw_t), dot(raw_b, raw_b));
    let inv_max = inverseSqrt(max(max_tb, 1e-8));
    let uv_valid = smoothstep(1e-5, 1e-3, max_tb);
    let t_uv = raw_t * inv_max;
    let b_uv = raw_b * inv_max;

    // Separate stained/clear glass panes from dark lead cames / mullions.
    let rgb_tex = tex_sample.rgb;
    let luma = dot(rgb_tex, vec3<f32>(0.299, 0.587, 0.114));
    let max_c = max(rgb_tex.r, max(rgb_tex.g, rgb_tex.b));
    let min_c = min(rgb_tex.r, min(rgb_tex.g, rgb_tex.b));
    let chroma = max_c - min_c;
    let glass_mask = glass_pane_height(rgb_tex);

    // Texture-derived leaded-glass bevel/pillow gradient: each colored pane bulges
    // gently out of its recessed dark lead frame with zero procedural polka dots.
    let dh_du = (glass_pane_height(s_r) - glass_pane_height(s_l)) * 0.55
              + (glass_pane_height(w_r) - glass_pane_height(w_l)) * 0.45;
    let dh_dv = (glass_pane_height(s_u) - glass_pane_height(s_d)) * 0.55
              + (glass_pane_height(w_u) - glass_pane_height(w_d)) * 0.45;

    let dist_fade = clamp(1.0 - smoothstep(28.0, 95.0, dist), 0.25, 1.0);
    let bevel_strength = clamp(bump_strength * 0.85, 0.15, 0.60) * glass_mask * uv_valid * dist_fade;
    let bevel_vec = (-t_uv * dh_du - b_uv * dh_dv) * bevel_strength;

    let imp = clamp(material.water2.z, 0.0, 1.5);

    // Optical curved polycarbonate visor mode (Throttle Copter flight visor:
    // `transparency >= 0.88`, `bump <= 0.04`, `imperfections == 0.0`). Keeps
    // architectural stained-glass (`bump >= 0.45`) and factory tubes untouched,
    // while giving visors crystal-clear Beer-Lambert blue-teal tinting so
    // Rayman's real eyes & dark pupils stay razor-sharp behind the curved glass.
    let optical_visor = smoothstep(0.84, 0.90, base_transparency)
                      * (1.0 - smoothstep(0.05, 0.14, bump_strength))
                      * (1.0 - smoothstep(0.05, 0.15, imp));

    // Ultra-broad, low-amplitude crown-glass curvature for subtle optical refraction
    // on plain unframed clear windows (invisible as bumps, no repeating spots).
    let up_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(base_n.z) > 0.92);
    let w_tan = normalize(cross(up_ref, base_n));
    let w_bit = normalize(cross(base_n, w_tan));
    let gentle_wave = (w_tan * cos(in.world.x * 0.45 + in.world.y * 0.30)
                     + w_bit * sin(in.world.z * 0.42 - in.world.x * 0.28)) * (0.028 * glass_mask * dist_fade * (1.0 - optical_visor));

    // Industrial blown-glass imperfections (Factory glass tubes, lamps, antique panes):
    // wavy borosilicate thickness ripples, trapped air bubbles, diagonal micro-scratches,
    // mineral grime streaks, and selective frosted refraction distortion.
    var imp_n = vec3<f32>(0.0);
    var scratch_glint = 0.0;
    var bubble_glint = 0.0;
    var grime = 0.0;
    if (imp > 0.05) {
        let wp = in.world * max(material.water2.y * 0.45, 0.8);
        // 1. Subtle hand-blown borosilicate glass waves (organic lensing without S-curve glare)
        let wx = sin(wp.x * 1.35 + wp.z * 1.45 + sin(wp.y * 1.1) * 0.7)
               + 0.45 * sin(wp.z * 3.1 - wp.x * 2.2);
        let wy = cos(wp.y * 1.40 - wp.z * 1.25 + cos(wp.x * 1.0) * 0.6)
               + 0.45 * cos(wp.z * 2.8 + wp.y * 2.4);
        imp_n += (w_tan * wx + w_bit * wy) * (0.028 * imp * dist_fade);

        // 2. Tiny pinpoint trapped glass seeds / air micro-bubbles inside the thick wall
        let bcell = floor(wp * 7.2);
        let bfrac = fract(wp * 7.2);
        let bh = fract(sin(vec3<f32>(
            dot(bcell, vec3<f32>(127.1, 311.7, 74.7)),
            dot(bcell, vec3<f32>(269.5, 183.3, 246.1)),
            dot(bcell, vec3<f32>(113.5, 271.9, 124.6)),
        )) * 43758.5453);
        let bdist = length(bfrac - (vec3<f32>(0.22) + bh * 0.56));
        let b_exist = step(0.84, fract(bh.x * 19.3 + bh.y * 7.1 + bh.z * 11.7));
        let bubble = (1.0 - smoothstep(0.025, 0.075, bdist)) * b_exist * imp * dist_fade;
        bubble_glint = bubble;
        imp_n += normalize(bfrac - vec3<f32>(0.5)) * (bubble * 0.18);

        // 3. Fine anisotropic hairline factory scuffs & diagonal scratches
        let s1 = fract(sin(floor((in.world.x * 7.5 + in.world.z * 11.2) * 3.5)) * 43758.5);
        let s2 = abs(fract((in.world.x * 2.4 - in.world.y * 1.9 + in.world.z * 3.2) * 2.6 + s1 * 0.4) - 0.5);
        let s_mask = smoothstep(0.62, 0.94, sin(in.world.z * 2.1 + in.world.x * 1.7) * 0.5 + 0.5);
        scratch_glint = (1.0 - smoothstep(0.005, 0.018, s2)) * s_mask * imp * dist_fade * 0.42;

        // 4. Patchy industrial soot/condensation smudges (mostly subtle; thickens near frame edges)
        let g1 = sin(wp.x * 0.85 + sin(wp.y * 1.3)) * cos(wp.z * 0.65 + cos(wp.x * 0.9));
        let g2 = sin(wp.y * 2.1 - wp.z * 1.7 + wp.x * 1.4);
        let frame_soot = clamp(1.0 - luma, 0.0, 1.0);
        grime = clamp((smoothstep(0.28, 0.88, 0.5 + 0.35 * g1 + 0.22 * g2) * 0.36 + frame_soot * 0.72) * imp, 0.0, 0.62);
    }

    var normal = normalize(base_n + bevel_vec + gentle_wave + imp_n);
    if (dot(normal, view) < 0.08) {
        normal = normalize(mix(base_n, normal, 0.35));
    }
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    // Physical Fresnel for glass (~4.5% at normal incidence, silky sheen at grazing angles).
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 4.2), f0, 0.76) * glass_mask;

    // Smooth optical screen-space refraction through the leaded / industrial glass panes.
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp((0.11 + 0.04 * imp) / clamp(dist * 0.08, 0.50, 3.5), 0.010, 0.095) * mix(1.0, 0.14, optical_visor);
    let offset = bend_screen * dist_scale * glass_mask;
    let disp = (0.06 + 0.08 * imp) * mix(1.0, 0.12, optical_visor);
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    var refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );
    // Selective 2-tap condensation frost blur ONLY in dirty/steamed patches on imperfect tubes
    if (grime > 0.22) {
        let blur_r = pass_data.screen.zw * (2.6 * grime);
        let b1 = textureSampleLevel(scene_bg, linear_clamp, clamp(uv_g + vec2<f32>(blur_r.x, blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        let b2 = textureSampleLevel(scene_bg, linear_clamp, clamp(uv_g - vec2<f32>(blur_r.x, blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        refracted_bg = mix(refracted_bg, (refracted_bg + b1 + b2) * (1.0 / 3.0), clamp((grime - 0.22) * 1.8, 0.0, 0.72));
    }

    // Rich stained-glass colour filtering & backlit glow.
    // Over dark interior ceilings/walls, colored stained glass keeps its warm luminous
    // body instead of turning muddy; over bright sky/rooms, refracted light pours through.
    // For optical visors, apply a pure Beer-Lambert tint filter so black pupils stay dark
    // and white sclera glows crisp blue-emerald with zero milky haze.
    let stained_hue = rgb_tex / max(max_c, 0.08);
    let tint_strength = mix(clamp(chroma * 1.25 + 0.16, 0.14, 0.84), 0.56, optical_visor);
    let stained_tint = mix(vec3<f32>(1.0), stained_hue, tint_strength);
    let bevel_slope = clamp(length(vec2<f32>(dh_du, dh_dv)) * 1.4, 0.0, 1.0);
    let bevel_relief = clamp(1.0 + (dh_dv * 0.14 - abs(dh_du) * 0.05) * glass_mask * (1.0 - optical_visor), 0.88, 1.14);

    let bg_luma = dot(refracted_bg, vec3<f32>(0.299, 0.587, 0.114));
    let is_stained = smoothstep(0.08, 0.28, chroma) * (1.0 - optical_visor);
    let clear_tube = smoothstep(0.45, 0.90, imp) * (1.0 - is_stained);
    let bg_trans_factor = mix(1.0, smoothstep(0.03, 0.36, bg_luma) * 0.82 + 0.18, is_stained);

    // Subtle Beer-Lambert edge thickening on curved optical visors (clear center, deeper teal edges).
    let visor_edge_abs = mix(vec3<f32>(1.0), mix(vec3<f32>(0.96, 1.0, 1.0), stained_hue * 0.62, pow(1.0 - ndv, 2.0)), optical_visor);
    let transmitted = refracted_bg * stained_tint * visor_edge_abs * bevel_relief;
    let lit_surface = rgb_tex * max(in.color.rgb, vec3<f32>(0.54)) * bevel_relief;
    let backlit = rgb_tex * stained_tint * smoothstep(0.14, 0.85, luma) * 0.32 * glass_mask * (1.0 - clear_tube) * (1.0 - optical_visor);
    let base_tw = clamp(base_transparency * (0.68 + 0.32 * ndv) * (1.0 - fresnel * 0.45) * bg_trans_factor, 0.0, 0.84);
    let tube_tw = clamp(0.96 * (1.0 - fresnel * 0.45), 0.45, 0.97);
    let visor_tw = clamp(0.96 * (1.0 - fresnel * 0.35), 0.58, 0.97);
    let trans_weight = mix(mix(base_tw, tube_tw, clear_tube), visor_tw, optical_visor) * glass_mask;
    let body_tint_mix = mix(mix(0.34, 0.01, clear_tube), 0.025, optical_visor);
    let glass_body = mix(lit_surface + backlit, transmitted + lit_surface * body_tint_mix, trans_weight);

    // Azimuth-symmetric glossy Fresnel reflection + gentle view-aligned bevel sheen.
    let refl = reflect(-view, normal);
    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    // Keep clear industrial tube reflections moody & deep so dark shafts never turn milky grey.
    let raw_env = glass_env(refl, sky_base) * mix(vec3<f32>(1.0), stained_tint, 0.30);
    let env_refl = mix(mix(raw_env, raw_env * vec3<f32>(0.26, 0.34, 0.36), clear_tube), raw_env * vec3<f32>(0.36, 0.72, 0.78), optical_visor);

    let top_light = normalize(vec3<f32>(view.x, view.y, max(view.z, 0.0) + 0.85));
    let h_top = normalize(top_light + view);
    let soft_sheen = pow(max(dot(normal, h_top), 0.0), 28.0) * (0.14 + 0.28 * bevel_slope)
                   + pow(max(dot(normal, h_top), 0.0), 8.0) * 0.06;
    let sheen_color = mix(vec3<f32>(0.94, 0.96, 1.0), stained_hue, 0.32);

    // Sleek, razor-sharp curved-glass flank reflection streaks (warm furnace on one curve,
    // cool factory skylight on the opposite curve) leaving the middle crystal-clear & transparent.
    var tube_refl = vec3<f32>(0.0);
    if (clear_tube > 0.01) {
        let cam_right_l = normalize(view + pass_data.view_right.xyz * 0.72 + pass_data.view_up.xyz * 0.22);
        let cam_left_l = normalize(view - pass_data.view_right.xyz * 0.78 + pass_data.view_up.xyz * 0.18);
        let h_cr = normalize(cam_right_l + view);
        let h_cl = normalize(cam_left_l + view);
        let right_streak = pow(max(dot(normal, h_cr), 0.0), 220.0) * vec3<f32>(1.0, 0.84, 0.62) * 0.95
                         + pow(max(dot(normal, h_cr), 0.0), 36.0) * vec3<f32>(0.95, 0.72, 0.45) * 0.10;
        let left_streak = pow(max(dot(normal, h_cl), 0.0), 170.0) * vec3<f32>(0.68, 0.94, 1.0) * 0.70
                        + pow(max(dot(normal, h_cl), 0.0), 28.0) * vec3<f32>(0.50, 0.78, 0.88) * 0.08;
        tube_refl = (right_streak + left_streak) * clear_tube * (1.0 - grime * 0.65);
    }
    var visor_refl = vec3<f32>(0.0);
    if (optical_visor > 0.01) {
        // Sleek upper-curve aviation visor specular glint + subtle curved-edge cyan rim,
        // keeping the central eye window ultra-transparent so Rayman's eyes read clearly!
        let v_key = normalize(view + pass_data.view_up.xyz * 0.62 + pass_data.view_right.xyz * 0.44);
        let v_fill = normalize(view + pass_data.view_up.xyz * 0.45 - pass_data.view_right.xyz * 0.60);
        let h_vk = normalize(v_key + view);
        let h_vf = normalize(v_fill + view);
        let glint = pow(max(dot(normal, h_vk), 0.0), 140.0) * vec3<f32>(0.86, 0.99, 1.0) * 0.95
                  + pow(max(dot(normal, h_vf), 0.0), 90.0) * vec3<f32>(0.36, 0.92, 0.96) * 0.35;
        let rim = stained_hue * (pow(1.0 - ndv, 2.8) * 0.42);
        visor_refl = (glint + rim) * optical_visor;
    }

    let imp_glints = vec3<f32>(0.86, 0.96, 0.94) * (bubble_glint * (0.22 + 0.55 * pow(1.0 - ndv, 1.6)) + scratch_glint * (0.14 + 0.55 * pow(1.0 - ndv, 2.2)));
    let spec = sheen_color * soft_sheen * spec_strength * (1.0 - grime * 0.55) * (1.0 - clear_tube * 0.75) * (1.0 - optical_visor * 0.88) * glass_mask + tube_refl + visor_refl + imp_glints;

    // Thick soda-lime borosilicate tube edge tint (deep emerald-teal strictly along curved flanks) + subtle smoky grime
    let soda_rim = vec3<f32>(0.24, 0.68, 0.58) * (pow(1.0 - ndv, mix(2.8, 3.2, clear_tube)) * mix(0.28, 0.44, clear_tube) * imp);
    let grime_lit = vec3<f32>(0.15, 0.17, 0.14) * max(in.color.rgb, vec3<f32>(0.45));
    let dirty_body = mix(glass_body, grime_lit, grime * mix(0.36, 0.24, clear_tube));

    var rgb = mix(dirty_body, env_refl, clamp(fresnel * mix(mix(0.56, 0.52, clear_tube), 0.42, optical_visor) + 0.03 * glass_mask * (1.0 - clear_tube) * (1.0 - optical_visor), 0.0, 0.66)) + spec + soda_rim;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

fn shade_crystal(in: VertexOut, view: vec3<f32>, dist: f32, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    // Razor-crisp flat facet normal (95% geometric facet plane so every cut facet on
    // our high-poly gemstones refracts & reflects like true polished optical crystal).
    let crease = 1.0 - clamp(dot(n_geo, n_smooth), 0.0, 1.0);
    let bevel = smoothstep(0.055, 0.28, crease);
    let normal = normalize(mix(n_geo, n_smooth, 0.05));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    let ior = max(material.crystal.x, 1.05);
    let base_transparency = clamp(material.crystal.y, 0.0, 0.96);
    let dispersion = clamp(material.crystal.z, 0.0, 1.0);
    let spec_strength = material.crystal.w;

    // Extract pure, luminous gemstone chroma from the reflection map + authored texture
    // (citrine gold, ruby crimson, emerald/sapphire green) with zero UV seam artifacts.
    let refl = reflect(-view, normal);
    let env_uv = vec2<f32>(
        dot(refl, pass_data.view_right.xyz) * 0.36 + 0.5,
        -dot(refl, pass_data.view_up.xyz) * 0.36 + 0.5,
    );
    let tex_base = textureSample(tex0, samp0, in.uv0).rgb;
    let tex_env = textureSample(tex0, samp0, clamp(env_uv, vec2<f32>(0.06), vec2<f32>(0.94))).rgb;
    let raw_jewel = mix(tex_env, tex_base, 0.45);
    let raw_luma = dot(raw_jewel, vec3<f32>(0.299, 0.587, 0.114));
    let vivid = clamp(mix(vec3<f32>(raw_luma), raw_jewel, 1.50), vec3<f32>(0.02), vec3<f32>(1.6));
    let max_v = max(vivid.r, max(vivid.g, vivid.b));
    let jewel_hue = clamp(vivid / max(max_v, 0.08), vec3<f32>(0.04), vec3<f32>(1.0));

    // Optical Beer-Lambert crystal absorption: ultra-clear glass transparency straight
    // through facing facets so refracted walls, stairs & dispersion pop cleanly, while
    // steep angled bevels & deep pavilion facets build rich pigeon-blood/emerald/citrine depth.
    let sigma = (vec3<f32>(1.0) - jewel_hue) * 1.65 + vec3<f32>(0.02);

    // Physical Fresnel from high gemstone IOR (ultra-clear center, glossy grazing facets)
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 4.8), f0, 0.90);

    // Refract view ray into the crystal body
    let refr_dir = refract(-view, normal, 1.0 / ior);

    // Analytical 3D internal back-pavilion facets (gives subtle real-gem internal
    // lensing & sparkling TIR fire flashes without clouding the transparent glass).
    let ref_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_geo.z) > 0.92);
    let t_axis = normalize(cross(ref_up, n_geo));
    let b_axis = normalize(cross(n_geo, t_axis));
    let r_local = normalize(vec3<f32>(
        dot(refr_dir, t_axis) + (in.uv0.x - 0.5) * 0.44,
        dot(refr_dir, b_axis) + (in.uv0.y - 0.5) * 0.44,
        dot(refr_dir, n_geo) - 0.30,
    ));

    var best_dot = -2.0;
    var second_dot = -2.0;
    var best_n = vec3<f32>(0.0, 0.0, -1.0);
    var best_id = 0.0;

    for (var i = 0; i < 8; i = i + 1) {
        let ang = f32(i) * 0.78539816 + 0.38;
        let tilt = select(0.74, 0.52, (i & 1) == 0);
        let z_comp = -sqrt(max(1.0 - tilt * tilt, 0.05));
        let pn = vec3<f32>(cos(ang) * tilt, sin(ang) * tilt, z_comp);
        let d_val = dot(r_local, pn);
        if (d_val > best_dot) {
            second_dot = best_dot;
            best_dot = d_val;
            best_n = pn;
            best_id = f32(i);
        } else if (d_val > second_dot) {
            second_dot = d_val;
        }
    }
    let culet_d = dot(r_local, vec3<f32>(0.0, 0.0, -1.0)) * 0.92;
    if (culet_d > best_dot) {
        second_dot = best_dot;
        best_dot = culet_d;
        best_n = vec3<f32>(0.0, 0.0, -1.0);
        best_id = 8.0;
    } else if (culet_d > second_dot) {
        second_dot = culet_d;
    }

    let n_back_world = normalize(t_axis * best_n.x + b_axis * best_n.y + n_geo * best_n.z);
    let r_tir = reflect(refr_dir, -n_back_world);
    let inner_crease = 1.0 - smoothstep(0.0, 0.024, best_dot - second_dot);

    // Optical thickness through the gem: crystal-clear straight through facing crown
    // tables, thickening cleanly along beveled step cuts & deep pavilion facets.
    let path_depth = mix(0.26, 1.32, pow(1.0 - ndv, 1.35)) + bevel * 0.14;
    let beer = exp(-sigma * path_depth);

    // High-clarity 5-band spectral screen-space refraction (`R / Y / G / C / B`),
    // driven sharply by each physical cut facet's flat normal so walls, stairs,
    // torches, and characters visibly refract & split across every cut plane.
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let bend = (refr_dir + view) + n_back_world * 0.12;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let angle_boost = 0.78 + 1.05 * pow(1.0 - ndv, 1.20) + 0.45 * bevel;
    let dist_scale = clamp(0.105 / clamp(dist * 0.092, 0.28, 3.6), 0.012, 0.088);
    let offset = bend_screen * dist_scale * angle_boost;
    let disp = dispersion * (0.34 + 0.62 * pow(1.0 - ndv, 1.15) + 0.48 * bevel);

    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_y = clamp(screen_uv + offset * (1.0 - disp * 0.5), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_c = clamp(screen_uv + offset * (1.0 + disp * 0.5), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));

    let s_r = textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0);
    let s_y = textureSampleLevel(scene_bg, linear_clamp, uv_y, 0.0);
    let s_g = textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0);
    let s_c = textureSampleLevel(scene_bg, linear_clamp, uv_c, 0.0);
    let s_b = textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0);
    let refracted_bg = vec3<f32>(
        s_r.r * 0.55 + s_y.r * 0.45,
        s_y.g * 0.30 + s_g.g * 0.40 + s_c.g * 0.30,
        s_c.b * 0.45 + s_b.b * 0.55,
    );
    let bg_luma = dot(refracted_bg, vec3<f32>(0.299, 0.587, 0.114));

    // Prismatic internal total-internal-reflection fire (high contrast so it sparks
    // cleanly inside faceted crystals without adding cloudy opacity to the glass)
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.08, 0.12, 0.20));
    let d_shift = cross(r_tir, normal) * (dispersion * 0.36);
    let raw_int_env = vec3<f32>(
        studio_env(normalize(r_tir - d_shift), sky_base).r,
        studio_env(r_tir, sky_base).g,
        studio_env(normalize(r_tir + d_shift), sky_base).b,
    );
    let internal_env = pow(max(raw_int_env, vec3<f32>(0.0)), vec3<f32>(1.65)) * 1.10;

    let key_dir = normalize(vec3<f32>(0.36, -0.26, 0.90));
    let rim_dir = normalize(vec3<f32>(-0.58, 0.46, 0.67));
    let ndl_key = max(dot(normal, key_dir), 0.0);
    let tir_flash = pow(max(dot(r_tir, key_dir), 0.0), 20.0) * 1.35
        + pow(max(dot(r_tir, rim_dir), 0.0), 16.0) * 0.80;

    // Ultra-clear glass transmission: refracted background contrast shines cleanly
    // through every facet while Beer-Lambert absorption + subtle rim glow preserve
    // unmistakable emerald, ruby, and citrine jewel colour in every lighting condition.
    let facet_step = select(0.78, 1.14, (i32(best_id) & 1) == 0);
    let inner_fire = (internal_env * 0.38 + vec3<f32>(tir_flash) * 0.42) * beer * mix(jewel_hue, vec3<f32>(1.0), 0.48);
    let crease_flash = mix(jewel_hue, vec3<f32>(1.0, 0.99, 0.95), 0.65) * inner_crease * 0.16;
    let vertex_light = max(in.color.rgb, vec3<f32>(0.65));
    let deep_core = jewel_hue * vertex_light * (0.30 + 0.50 * ndl_key) * facet_step;

    let transmitted = refracted_bg * beer
        + jewel_hue * (bg_luma * 0.16 + 0.045) * (0.34 + 0.66 * (1.0 - ndv));
    let trans_weight = clamp(base_transparency * (0.86 + 0.14 * ndv) * (1.0 - fresnel * 0.36), 0.55, 0.94);
    let interior = mix(deep_core * 0.55 + inner_fire * 0.65, transmitted + inner_fire * 0.32, trans_weight)
        + crease_flash;

    // High-contrast clear-coat outer Fresnel reflection (glassy highlights, zero milky veil)
    let raw_outer = studio_env(refl, sky_base);
    let outer_refl = pow(max(raw_outer, vec3<f32>(0.0)), vec3<f32>(1.55)) * 1.12 * mix(vec3<f32>(1.0), jewel_hue, 0.14);

    // Pinpoint HDR diamond specular flashes (tight exponents avoid blowing out flat girdles)
    // + prismatic spectral edge glints along crisp physical cut ridges
    let cam_sparkle_dir = normalize(view + pass_data.view_up.xyz * 0.48 + pass_data.view_right.xyz * 0.30);
    let cam_sparkle_dir2 = normalize(view + pass_data.view_up.xyz * 0.34 - pass_data.view_right.xyz * 0.42);
    let h_key = normalize(key_dir + view);
    let h_cam = normalize(cam_sparkle_dir + view);
    let h_cam2 = normalize(cam_sparkle_dir2 + view);
    let h_rim = normalize(rim_dir + view);
    let spec_pinpoint = pow(max(dot(normal, h_key), 0.0), 420.0) * 2.8
        + pow(max(dot(normal, h_cam), 0.0), 280.0) * 1.45
        + pow(max(dot(normal, h_cam2), 0.0), 220.0) * 0.90
        + pow(max(dot(normal, h_rim), 0.0), 180.0) * 0.85;

    let spectral_phase = dot(refr_dir, pass_data.view_right.xyz) * 8.0
        + dot(normal, pass_data.view_up.xyz) * 5.2
        + (1.0 - ndv) * 6.283;
    let spectral = 0.5 + 0.5 * cos(spectral_phase + vec3<f32>(0.0, 2.094, 4.188));
    let bevel_glint = bevel * (0.14 + 0.46 * pow(max(dot(n_smooth, h_cam), 0.0), 10.0));
    let prism_edge = mix(vec3<f32>(1.0, 0.99, 0.97), spectral, 0.62) * bevel * (0.14 + 0.38 * (1.0 - ndv));
    let spec_color = mix(vec3<f32>(1.0, 0.995, 0.98), jewel_hue, 0.10);
    let specular = spec_color * (spec_pinpoint + bevel_glint) * spec_strength + prism_edge;

    // Keep the flat center super transparent; let steep grazing faces gleam like cut crystal
    let refl_mix = clamp(fresnel * 0.28 + pow(1.0 - ndv, 4.0) * 0.22, 0.02, 0.54);
    var rgb = mix(interior, outer_refl, refl_mix) + specular;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// Mode 2 (`material.water2.x >= 1.5`) — Iridescent Oil-Film Soap Bubbles:
// - Physical thin-film spectral interference (rainbow cyan/magenta/gold/emerald
//   oil-slick bands swirling across the curved bubble surface with view angle)
// - Curved screen-space lensing with strong chromatic RGB dispersion fringing
// - Ultra-clear glassy center transitioning to a luminous iridescent Fresnel rim
// - Dual crisp sky/studio window specular glints
fn bubble_iridescence(opd_nm: f32) -> vec3<f32> {
    // Physical RGB wavelengths in nanometers (650nm red, 532nm green, 460nm blue)
    let phase = 6.2831853 * opd_nm / vec3<f32>(650.0, 532.0, 460.0);
    let raw = 0.5 + 0.5 * cos(phase);
    // Boost spectral purity so rainbow bands pop like a real soap/oil film
    let luma = dot(raw, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(luma), raw, 1.48), vec3<f32>(0.04), vec3<f32>(1.15));
}

fn shade_bubble(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let normal = n_smooth;
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let is_arcane = material.water2.y > 0.5;

    let ior = max(material.crystal.x, 1.05);
    let irid_strength = clamp(material.crystal.y, 0.0, 2.0);
    let dispersion = clamp(material.crystal.z, 0.0, 1.0);
    let spec_strength = material.crystal.w;

    // Subtle organic swirling soap-film thickness across the sphere surface
    let world_freq = select(1.0, material.water2.z, material.water2.z > 0.001);
    let is_boss_dome = world_freq < 0.5;
    let wp = in.world * world_freq;
    let swirl_speed = select(1.0, 1.65, is_arcane);
    let swirl_a = sin(normal.x * 4.2 + normal.z * 3.1 + t * 1.15 * swirl_speed) * cos(normal.y * 3.7 - t * 0.85 * swirl_speed);
    let swirl_b = sin((normal.x - normal.y) * 6.5 - normal.z * 4.8 + t * 1.65 * swirl_speed) * 0.55;
    let swirl_c = cos(wp.x * 1.3 + wp.y * 1.1 - wp.z * 1.7 + t * 0.95 * swirl_speed) * 0.45;
    // Arcane shields add flowing vertical energy waves across the thin-film thickness
    let arcane_wave = select(0.0, sin(wp.z * 4.6 - t * 4.2 + swirl_a * 2.2) * 70.0, is_arcane);
    let film_nm = 420.0 + (swirl_a * 165.0 + swirl_b * 95.0 + swirl_c * 75.0) + arcane_wave;

    // Real thin-film optical path difference: 2 * n_film * d * cos(theta_t)
    let n_film = 1.38;
    let sin2_t = max(1.0 - ndv * ndv, 0.0) / (n_film * n_film);
    let cos_t = sqrt(max(1.0 - sin2_t, 0.04));
    let opd = 2.0 * n_film * film_nm * cos_t;
    let irid = bubble_iridescence(opd);
    // Secondary higher-order interference shimmer for rich oil-slick bands
    let irid2 = bubble_iridescence(opd * 1.37 + 140.0);
    let oil_film = mix(irid, irid2, 0.35);

    // Physical Fresnel: ultra-clear center, bright glossy iridescent rim
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let rim = pow(1.0 - ndv, 2.75);
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 3.6), f0, 0.92);

    // Curved spherical screen-space lensing with strong chromatic RGB dispersion
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.14 / clamp(dist * 0.09, 0.45, 3.6), 0.012, 0.095);
    let lens_offset = bend_screen * dist_scale * (0.65 + 1.15 * rim);
    let disp = dispersion * 0.48;
    let uv_r = clamp(screen_uv + lens_offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + lens_offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + lens_offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Subtle tint inside the transmitted bubble (lavender-cyan for soap bubbles,
    // luminous mystic violet-rainbow shimmer for Hoodsorcerer arcane shields)
    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    let refl_dir = reflect(-view, normal);
    let env_refl = studio_env(refl_dir, sky_base);

    // Transmitted background stays crystal-clear glassy in the middle so the
    // lensed world/protected enemy shows through cleanly, building into rich
    // iridescent oil-film rainbow bands toward the smooth round silhouette rim
    let base_tint = select(vec3<f32>(0.94, 0.90, 1.0), vec3<f32>(0.92, 0.84, 1.08), is_arcane);
    let plum_tint = mix(base_tint, oil_film, 0.52);
    let center_tint = mix(vec3<f32>(1.0), plum_tint, 0.14 + 0.40 * rim);
    let transmitted = refracted_bg * center_tint;
    let film_refl = (env_refl * 0.78 + vec3<f32>(0.10, 0.13, 0.18)) * mix(vec3<f32>(0.92, 0.96, 1.0), oil_film * 1.48, clamp(irid_strength * 0.76, 0.0, 1.0));
    let arcane_pulse = select(0.0, (0.5 + 0.5 * sin(wp.z * 6.0 - t * 5.0)) * 0.28, is_arcane);
    let impact_flash = max(in.color.a - 1.0, 0.0);
    let rim_accent = select(vec3<f32>(0.26, 0.14, 0.38) * 0.22, vec3<f32>(0.55, 0.24, 0.92) * (0.42 + arcane_pulse + impact_flash * 1.35), is_arcane);
    let rim_glow = oil_film * pow(1.0 - ndv, 2.55) * (0.62 * irid_strength * (1.0 + impact_flash * 0.95)) + rim_accent * rim;

    // On Reflux's giant 25u boss repel dome, illuminate a crisp shimmering ground-contact
    // perimeter ring where the bubble meets the arena floor (`base_z = in.uv1.x`) so the
    // exact 25u repel boundary is unmistakable from the aerial bombing camera.
    var floor_ring = vec3<f32>(0.0);
    if (is_boss_dome) {
        let dz_floor = abs(in.world.z - in.uv1.x);
        let contact = exp(-dz_floor * dz_floor * 0.38);
        let shimmer = 0.72 + 0.28 * sin(atan2(normal.y, normal.x) * 14.0 - t * 3.8);
        floor_ring = mix(oil_film, vec3<f32>(0.82, 0.62, 1.0), 0.35) * contact * shimmer * (0.95 + impact_flash * 1.65);
    }

    // Dual crisp wet-glass specular glints (tight upper-right key + cool lower-left bounce)
    let key_dir = normalize(view + pass_data.view_up.xyz * 0.62 + pass_data.view_right.xyz * 0.44);
    let fill_dir = normalize(view - pass_data.view_up.xyz * 0.40 - pass_data.view_right.xyz * 0.55);
    let h_key = normalize(key_dir + view);
    let h_fill = normalize(fill_dir + view);
    let spec_sharp = pow(max(dot(normal, h_key), 0.0), 420.0) * 3.4 + pow(max(dot(normal, h_key), 0.0), 72.0) * 0.22;
    let spec_fill = pow(max(dot(normal, h_fill), 0.0), 220.0) * 1.15;
    let spec_col = mix(vec3<f32>(1.0), oil_film, 0.22);
    let specular = spec_col * (spec_sharp + spec_fill) * spec_strength;

    let refl_scale = select(0.68, 0.44, is_boss_dome);
    let impact_sheen = vec3<f32>(0.85, 0.70, 1.0) * (impact_flash * (0.18 + 0.75 * rim));
    var rgb = mix(transmitted, film_refl, clamp(fresnel * refl_scale + 0.04, 0.0, 0.84)) + rim_glow + floor_ring + impact_sheen + specular;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// Mode 3 (`material.water2.x >= 2.5`) — Reflective Burnished 24k Gold (crowns):
// - Physical conductor Schlick Fresnel (`F0` = rich 24k metallic gold tint)
// - High-contrast golden studio/sky environment reflection blended with live
//   screen-space surrounding room reflection (`scene_bg`)
// - Sculpted crevice AO from layer 1 (`charact/pickup.gf` when present) so carved
//   grooves show warm bronze depth without ever crushing to black
// - Razor-sharp HDR specular glints & beveled crown-tip edge shimmer
fn shade_gold(in: VertexOut, view: vec3<f32>, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let t0 = textureSample(tex0, samp0, in.uv0);
    let t1 = textureSample(tex1, samp1, in.uv1);

    let f0 = clamp(material.crystal.rgb, vec3<f32>(0.78, 0.54, 0.14), vec3<f32>(1.0, 0.92, 0.58));
    let spec_strength = material.crystal.w;
    let polish = clamp(material.water2.y, 0.15, 1.0);

    // Blend smooth crown curvature with crisp geometric facet edges for jewel-like crown tips.
    let normal = normalize(mix(n_smooth, n_geo, 0.24));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndv, 4.6);

    // Optional layer-1 crevice occlusion (`charact/pickup.gf` carries AO in alpha with black RGB).
    var crevice_ao = 1.0;
    if (material.params.x > 1u && material.params.y == 3u) {
        let t1_luma = dot(t1.rgb, vec3<f32>(0.299, 0.587, 0.114));
        // If layer 1 is a black AO overlay (`charact/pickup.gf`), keep sculpted warm-bronze depth
        // (`0.56..1.0`); otherwise softly blend painted royal details (gems/trim).
        if (t1_luma < 0.08) {
            crevice_ao = mix(1.0, 0.56, clamp(t1.a, 0.0, 1.0));
        }
    }
    // Subtle micro-variation from the source texture luminance so hammered/engraved gold breathes.
    let tex_luma = dot(t0.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let surface_var = mix(0.88, 1.12, clamp(tex_luma, 0.0, 1.0));

    // High-contrast reflective dome + live screen-space room reflection from `scene_bg`.
    let refl_dir = reflect(-view, normal);
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.24, 0.26, 0.34));
    let env_studio = studio_env(refl_dir, sky_base);

    // Project reflected ray onto screen plane to pull real room colors (e.g. stained glass in flash_10).
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refl_screen = vec2<f32>(
        dot(refl_dir, pass_data.view_right.xyz),
        -dot(refl_dir, pass_data.view_up.xyz),
    );
    let ruv = clamp(screen_uv + refl_screen * 0.24, vec2<f32>(0.01), vec2<f32>(0.99));
    let room_refl = textureSampleLevel(scene_bg, linear_clamp, ruv, 0.0).rgb;
    let room_luma = dot(room_refl, vec3<f32>(0.299, 0.587, 0.114));
    let room_w = clamp(polish * 0.42 * smoothstep(0.02, 0.22, room_luma), 0.0, 0.42);
    let env_comb = mix(env_studio, max(room_refl * 1.35, env_studio * 0.65), room_w);

    // Rich metallic gold response: dark burnished amber-bronze shadows right next to gleaming gold bands.
    let light_floor = max(in.color.rgb, vec3<f32>(0.58, 0.54, 0.46));
    let metal_refl = env_comb * fresnel * (0.85 + 0.35 * polish) * surface_var;
    let warm_core = f0 * vec3<f32>(0.42, 0.26, 0.06) * (0.45 + 0.55 * ndv) * light_floor;

    // Multi-lobe HDR golden specular glints + sparkling beveled crown-tip ridges.
    let key_dir = normalize(vec3<f32>(0.36, -0.24, 0.90));
    let cam_glint1 = normalize(view + pass_data.view_up.xyz * 0.48 + pass_data.view_right.xyz * 0.32);
    let cam_glint2 = normalize(view + pass_data.view_up.xyz * 0.26 - pass_data.view_right.xyz * 0.44);
    let h_key = normalize(key_dir + view);
    let h_c1 = normalize(cam_glint1 + view);
    let h_c2 = normalize(cam_glint2 + view);
    let exp_sharp = mix(64.0, 220.0, polish);
    let exp_broad = mix(18.0, 48.0, polish);
    let spec_sharp = pow(max(dot(normal, h_key), 0.0), exp_sharp) * 2.8
        + pow(max(dot(normal, h_c1), 0.0), exp_sharp * 0.75) * 1.9
        + pow(max(dot(normal, h_c2), 0.0), exp_sharp * 0.65) * 1.15;
    let spec_broad = pow(max(dot(normal, h_key), 0.0), exp_broad) * 0.42
        + pow(max(dot(normal, h_c1), 0.0), exp_broad) * 0.28;
    let bevel = smoothstep(0.05, 0.36, 1.0 - clamp(dot(n_geo, n_smooth), 0.0, 1.0));
    let bevel_fire = bevel * (0.28 + 0.65 * pow(max(dot(n_smooth, h_c1), 0.0), 6.0));
    let spec_tint = mix(f0, vec3<f32>(1.0, 0.96, 0.82), 0.55);
    let specular = spec_tint * (spec_sharp + spec_broad + bevel_fire) * spec_strength;

    var rgb = (warm_core + metal_refl) * crevice_ao + specular * (0.65 + 0.35 * crevice_ao);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// Blown Optical Glass + Volumetric Sloshing Alchemical Liquid Shader (`material.water2.x >= 3.5`):
// - Preserves opaque bottle trim (leather X-straps, cork stopper, braided rope collar)
//   with tactile PBR matte shading so fittings never turn into glass or liquid.
// - Renders the empty upper vessel as crystal-clear refractive blown optical glass with
//   chromatic dispersion, wall-thickness rim tint, studio reflections, and crisp specular glints.
// - Renders the gravity-aligned sloshing interior liquid with Beer-Lambert depth absorption,
//   swirling animated alchemical plasma currents, internal caustic bounce, multi-octave
//   rising effervescent bubbles, luminous frothy meniscus, and back-face liquid top surface.
fn shade_liquid_glass(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>, is_front: bool) -> vec4<f32> {
    let t = camera.time.x;
    let tex_sample = textureSample(tex0, samp0, in.uv0);
    if (tex_sample.a < 0.05) {
        discard;
    }

    // Separate warm tan/ochre opaque fittings (leather X-straps, cork stopper, braided rope
    // on `charact/cagbomb_bottle.gf`) from the glass/liquid body (violet/green/clear).
    let warm_rb = tex_sample.r - tex_sample.b;
    let warm_gb = tex_sample.g - tex_sample.b;
    let trim_mask = smoothstep(0.11, 0.24, warm_rb)
        * smoothstep(0.03, 0.14, warm_gb)
        * smoothstep(0.20, 0.36, tex_sample.r);

    let fill_frac = clamp(material.water2.y, 0.1, 0.95);
    let wobble_mul = material.water2.z;
    let ior = max(material.crystal.w, 1.32);

    // Compute normalized local height (-1 = vessel base, +1 = vessel top) + tilted slosh plane.
    var h_norm: f32;
    var slosh_dz: f32;
    var agitation: f32;
    if (in.liquid.w > 0.5) {
        h_norm = in.liquid.x;
        slosh_dz = in.liquid.y * wobble_mul;
        agitation = clamp(in.liquid.z * wobble_mul, 0.0, 1.35);
    } else {
        h_norm = (1.0 - clamp(in.uv0.y, 0.0, 1.0)) * 2.0 - 1.0;
        slosh_dz = (0.045 * wobble_mul) * sin(t * 2.1 + in.world.x * 1.7 + in.world.y * 1.3);
        agitation = 0.22;
    }
    let fill_line = mix(-0.80, 0.80, fill_frac);
    let ripple = (0.018 + 0.048 * agitation)
        * sin(in.world.x * 11.5 + t * 5.8)
        * cos(in.world.y * 11.5 - t * 4.9);
    let level_diff = (h_norm + slosh_dz + ripple) - fill_line;

    // Liquid colour: explicit `materials.toml` tint, or vivid hue auto-extracted from `tex0`.
    var liq_color = material.crystal.rgb;
    if (dot(liq_color, vec3<f32>(1.0)) < 0.05) {
        let tc = tex_sample.rgb;
        let max_c = max(tc.r, max(tc.g, tc.b));
        let luma = dot(tc, vec3<f32>(0.299, 0.587, 0.114));
        let sat = clamp(mix(vec3<f32>(luma), tc, 1.65), vec3<f32>(0.08), vec3<f32>(1.2));
        liq_color = select(vec3<f32>(0.28, 0.88, 0.96), sat / max(max_c, 0.25), max_c > 0.18);
    }
    let foam_color = select(
        mix(liq_color, vec3<f32>(1.0), 0.72),
        material.wind.rgb,
        dot(material.wind.rgb, vec3<f32>(1.0)) > 0.05,
    );

    // Animated 3D alchemical liquid swirl pattern (reacts to flight/motion agitation).
    let flow_t = t * (1.85 + 2.1 * agitation);
    let sw_p = in.world * 7.5 + vec3<f32>(sin(in.world.y * 4.0 + flow_t), cos(in.world.x * 4.0 - flow_t), -flow_t * 0.65);
    let swirl_a = 0.5 + 0.5 * sin(sw_p.x + sin(sw_p.y * 1.3 + sw_p.z));
    let swirl_b = 0.5 + 0.5 * cos(sw_p.y * 1.4 - sw_p.z * 1.1 + swirl_a * 2.2);
    let swirl = clamp(swirl_a * 0.55 + swirl_b * 0.45, 0.0, 1.0);

    // Back faces render ONLY the glowing interior liquid volume & sloshing top meniscus.
    if (!is_front) {
        if (trim_mask > 0.55 || level_diff > 0.04) {
            discard;
        }
        let ndv_back = clamp(dot(n_smooth, view), 0.0, 1.0);
        let surface_band = smoothstep(-0.24, 0.02, level_diff);
        let top_sheen = pow(1.0 - ndv_back, 2.2) * 0.42;
        let deep_pool = liq_color * (0.58 + 0.38 * swirl);
        let bright_meniscus = mix(liq_color * 1.25, foam_color * 1.35, 0.62 + 0.26 * agitation);
        var top_rgb = mix(deep_pool, bright_meniscus, surface_band * (0.52 + 0.30 * swirl + 0.18 * agitation))
            + foam_color * (top_sheen * surface_band);
        top_rgb = mix(top_rgb, fog_tint(in.world), fog_amount(in.world));
        return vec4<f32>(top_rgb, 1.0);
    }

    let normal = n_smooth;
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 3.8), f0, 0.90);

    // Screen-space refraction through the curved optical glass wall (stronger bending in liquid).
    let in_liquid = 1.0 - smoothstep(-0.02, 0.03, level_diff);
    let eff_ior = mix(ior, ior + 0.16, in_liquid);
    let refr_dir = refract(-view, normal, 1.0 / eff_ior);
    let bend = refr_dir + view;
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.115 / clamp(dist * 0.10, 0.42, 3.8), 0.010, 0.088);
    let offset = bend_screen * dist_scale * (0.85 + 0.55 * in_liquid);
    let disp = 0.15 + 0.18 * in_liquid;
    let bg_r = textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r;
    let bg_g = textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g;
    let bg_b = textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b;
    let bg = vec3<f32>(bg_r, bg_g, bg_b);

    // High-contrast curved glass reflection dome + glass wall edge tint.
    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    let refl_dir = reflect(-view, normal);
    let env_refl = mix(glass_env(refl_dir, sky_base), studio_env(refl_dir, sky_base), 0.65);

    // Crystal-clear blown glass upper chamber: clean optical transmission + subtle rim wall tint.
    let glass_wall_tint = mix(vec3<f32>(0.95, 0.98, 1.0), mix(vec3<f32>(1.0), liq_color, 0.28), pow(1.0 - ndv, 2.1));
    let empty_glass = bg * glass_wall_tint;

    // Volumetric alchemical liquid interior: Beer-Lambert depth absorption + swirling luminescence
    // + internal bottom caustic focus + two octaves of rising effervescent fizz micro-bubbles.
    let depth_in_liq = clamp(-level_diff * 0.85 + (1.0 - ndv) * 0.72, 0.06, 1.55);
    let sigma = (vec3<f32>(1.0) - clamp(liq_color, vec3<f32>(0.04), vec3<f32>(1.0))) * 2.35 + vec3<f32>(0.06);
    let beer = exp(-sigma * depth_in_liq);

    // Two octaves of animated rising fizz bubbles drifting upward toward the sloshing meniscus
    let rise_speed = 1.65 + 2.2 * agitation;
    let bp1 = vec3<f32>(in.world.x * 10.5, in.world.y * 10.5, in.world.z * 10.5 - t * rise_speed);
    let bc1 = floor(bp1);
    let bf1 = fract(bp1);
    let bh1 = fract(sin(vec3<f32>(
        dot(bc1, vec3<f32>(127.1, 311.7, 74.7)),
        dot(bc1, vec3<f32>(269.5, 183.3, 246.1)),
        dot(bc1, vec3<f32>(113.5, 271.9, 124.6)),
    )) * 43758.5453);
    let b_present1 = step(0.54 - 0.26 * agitation, fract(bh1.x * 13.7 + bh1.z * 5.3));
    let fizz1 = (1.0 - smoothstep(0.07, 0.22, length(bf1 - (vec3<f32>(0.2) + bh1 * 0.6)))) * b_present1;

    let bp2 = vec3<f32>(in.world.x * 19.0 + 3.1, in.world.y * 19.0 - 1.7, in.world.z * 19.0 - t * rise_speed * 1.45);
    let bc2 = floor(bp2);
    let bf2 = fract(bp2);
    let bh2 = fract(sin(vec3<f32>(
        dot(bc2, vec3<f32>(127.1, 311.7, 74.7)),
        dot(bc2, vec3<f32>(269.5, 183.3, 246.1)),
        dot(bc2, vec3<f32>(113.5, 271.9, 124.6)),
    )) * 43758.5453);
    let b_present2 = step(0.62 - 0.22 * agitation, fract(bh2.y * 17.3 + bh2.x * 7.1));
    let fizz2 = (1.0 - smoothstep(0.06, 0.20, length(bf2 - (vec3<f32>(0.22) + bh2 * 0.56)))) * b_present2;
    let fizz = clamp((fizz1 + fizz2 * 0.72) * in_liquid, 0.0, 1.35);

    // Translucent liquid body: refracted background tinted by Beer-Lambert absorption +
    // swirling bioluminescent alchemical currents + caustic belly glow + sparkling bubbles.
    let belly_caustic = smoothstep(-0.95, -0.15, h_norm) * (1.0 - smoothstep(-0.15, 0.45, h_norm)) * pow(ndv, 1.4);
    let swirl_glow = mix(liq_color * 0.42, mix(liq_color, foam_color, 0.32) * 0.92, swirl);
    let core_glow = swirl_glow * (0.52 + 0.42 * ndv) + foam_color * (belly_caustic * 0.24 * (0.6 + 0.4 * swirl));
    var liquid_body = bg * beer * 0.64 + core_glow + foam_color * (fizz * 1.15);

    // Luminous frothy meniscus ring right along the tilted sloshing liquid plane
    let meniscus_w = 0.062 + 0.052 * agitation;
    let meniscus = exp(-pow(level_diff / meniscus_w, 2.0));
    let meniscus_froth = 0.74 + 0.26 * sin(in.world.x * 28.0 + in.world.y * 24.0 + t * 6.5);
    liquid_body = mix(liquid_body, foam_color * (1.42 + 0.40 * agitation), clamp(meniscus * meniscus_froth * 0.92, 0.0, 0.96));

    var body = mix(empty_glass, liquid_body, in_liquid);

    // Curved optical glass Fresnel reflection + razor-sharp dual-lobe HDR specular highlights
    let key_dir = normalize(vec3<f32>(0.36, -0.24, 0.90));
    let cam_glint1 = normalize(view + pass_data.view_up.xyz * 0.50 + pass_data.view_right.xyz * 0.36);
    let cam_glint2 = normalize(view - pass_data.view_up.xyz * 0.28 - pass_data.view_right.xyz * 0.54);
    let spec_sharp = pow(max(dot(normal, normalize(key_dir + view)), 0.0), 260.0) * 3.4
        + pow(max(dot(normal, normalize(cam_glint1 + view)), 0.0), 160.0) * 1.85
        + pow(max(dot(normal, normalize(cam_glint2 + view)), 0.0), 96.0) * 0.95;
    let spec_broad = pow(max(dot(normal, normalize(cam_glint1 + view)), 0.0), 28.0) * 0.18;
    let spec = vec3<f32>(0.97, 0.99, 1.0) * (spec_sharp + spec_broad);

    // Delicate refractive glass rim glow (clear cyan-white on empty top, vibrant potion hue on liquid)
    let rim_col = mix(vec3<f32>(0.78, 0.92, 1.0) * 0.22, liq_color * 0.52, in_liquid);
    let glass_rgb = mix(body, env_refl, clamp(fresnel * 0.68 + 0.04, 0.0, 0.80))
        + spec
        + rim_col * pow(1.0 - ndv, 2.75);

    // Opaque bottle fittings (leather X-straps, cork stopper, braided rope) get crisp matte PBR shading.
    let ndl_trim = max(dot(normal, key_dir), 0.0);
    let wrap_trim = clamp(dot(normal, key_dir) * 0.45 + 0.55, 0.28, 1.0);
    let trim_sheen = pow(max(dot(normal, normalize(cam_glint1 + view)), 0.0), 18.0) * 0.14;
    let trim_rgb = tex_sample.rgb * max(in.color.rgb, vec3<f32>(0.55)) * (0.48 + 0.68 * wrap_trim + 0.22 * ndl_trim)
        + vec3<f32>(1.0, 0.92, 0.80) * trim_sheen;

    var rgb = mix(glass_rgb, trim_rgb, trim_mask);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// Clear Optical Crystal Glass Shader (`material.water2.x >= 4.5`):
// Ultra-clear, diamond-grade smooth optical glass for `Flash_30`'s mirror-puzzle
// platforms: razor-crisp planar & chamfered glass faces, water-white optical
// clarity straight through the slab, high-IOR refraction of `scene_bg`, rich
// 5-band prismatic spectral dispersion along angled rims & chamfers, and sharp
// specular edge glints without any milky/frosted reflection veil.
fn shade_diamond_glass(in: VertexOut, view: vec3<f32>, dist: f32, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let ior = max(material.crystal.x, 2.25);
    let dispersion = clamp(material.crystal.z, 0.35, 1.0);
    let spec_strength = material.crystal.w;

    // Preserve the crisp flat top and sharp chamfered octagonal sides of the real
    // 3D platform geometry (avoiding pillowy blurred smooth normals that look frosted).
    let crease = 1.0 - clamp(dot(n_geo, n_smooth), 0.0, 1.0);
    let edge_line = smoothstep(0.14, 0.48, crease);
    let normal = normalize(mix(n_geo, n_smooth, 0.16));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    // Physical optical Fresnel: nearly invisible straight through the broad glass top,
    // crisp mirror reflection jumping cleanly on steep grazing side faces.
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 4.8), f0, 0.94);

    // True high-IOR refraction vector + strong crisp 5-band spectral dispersion
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    // Gentle, distortion-free lens shift on flat top; bold prismatic bend on angled chamfers/sides
    let angle_weight = 0.42 + 1.15 * pow(1.0 - ndv, 1.35) + edge_line * 0.55;
    let dist_scale = clamp(0.072 / clamp(dist * 0.085, 0.35, 3.4), 0.008, 0.058);
    let offset = bend_screen * dist_scale * angle_weight;

    // 5-band spectral sampling (R / Y / G / C / B) summing to neutral white on uniform bg,
    // producing razor-clean optical diamond dispersion rainbows across edges and details behind.
    let disp = dispersion * (0.20 + 0.52 * pow(1.0 - ndv, 1.25) + 0.42 * edge_line);
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_y = clamp(screen_uv + offset * (1.0 - disp * 0.5), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_c = clamp(screen_uv + offset * (1.0 + disp * 0.5), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));

    let s_r = textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0);
    let s_y = textureSampleLevel(scene_bg, linear_clamp, uv_y, 0.0);
    let s_g = textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0);
    let s_c = textureSampleLevel(scene_bg, linear_clamp, uv_c, 0.0);
    let s_b = textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0);
    let refracted_bg = vec3<f32>(
        s_r.r * 0.55 + s_y.r * 0.45,
        s_y.g * 0.30 + s_g.g * 0.40 + s_c.g * 0.30,
        s_c.b * 0.45 + s_b.b * 0.55,
    );

    // High-contrast crisp optical reflection (dark shadow troughs + razor bright highlights,
    // never a cloudy grey veil over the clear center of the glass)
    let refl = reflect(-view, normal);
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.08, 0.14, 0.24));
    let d_shift = cross(refl, normal) * (dispersion * 0.30);
    let env_raw = vec3<f32>(
        studio_env(normalize(refl - d_shift), sky_base).r,
        studio_env(refl, sky_base).g,
        studio_env(normalize(refl + d_shift), sky_base).b,
    );
    // Keep only crisp bright specular bands of the environment reflection, not flat ambient grey
    let prism_refl = pow(max(env_raw, vec3<f32>(0.0)), vec3<f32>(1.65)) * 1.15;

    // Razor-sharp optical crystal specular glints + delicate spectral dispersion along true chamfers
    let key_dir = normalize(vec3<f32>(0.34, -0.26, 0.90));
    let h_key = normalize(key_dir + view);
    let h_cam = normalize(normalize(view + pass_data.view_up.xyz * 0.44 + pass_data.view_right.xyz * 0.24) + view);
    let spec_pin = pow(max(dot(normal, h_key), 0.0), 480.0) * 3.4
                 + pow(max(dot(normal, h_cam), 0.0), 320.0) * 1.9
                 + pow(max(dot(normal, h_key), 0.0), 96.0) * 0.10;

    let spectral_phase = dot(refr_dir, pass_data.view_right.xyz) * 7.0 + dot(normal, pass_data.view_up.xyz) * 4.5 + (1.0 - ndv) * 6.28;
    let spectral = 0.5 + 0.5 * cos(spectral_phase + vec3<f32>(0.0, 2.094, 4.188));
    let grazing_rim = pow(1.0 - ndv, 3.8);
    // Crisp prismatic rim outline & thin optical edge gleam (zero fuzzy cloudiness)
    let edge_prism = mix(vec3<f32>(0.92, 0.97, 1.0), spectral, 0.62) * (grazing_rim * 0.42 + edge_line * (0.14 + 0.24 * (1.0 - ndv)));

    // Ultra-clear glass body: 92-96% pure refracted background in center, crisp specular & dispersion on edges
    let clear_body = refracted_bg * mix(vec3<f32>(1.0), vec3<f32>(0.94, 0.98, 1.02), pow(1.0 - ndv, 2.8));
    let refl_mix = clamp(fresnel * 0.14 + grazing_rim * 0.36, 0.02, 0.54);
    var rgb = mix(clear_body, prism_refl, refl_mix);
    rgb += edge_prism + vec3<f32>(0.99, 0.995, 1.0) * spec_pin * spec_strength;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// Mode 6 (`material.water2.x >= 5.5 && < 6.5`) — Pure Colorless Exaggerated Edge-Refraction
// Blast Shockwave (Stage 3 `level post-blend refract`, `ALPHA_BLENDING`, `depth_write = false`):
// - ZERO color tint, ZERO chromatic RGB dispersion, ZERO iridescence, ZERO glowing colored rim!
// - 100% invisible calm interior (`r_proj < 0.62`) + smoothly feathered outer silhouette
//   (`r_proj -> 1.0`) so ZERO geometric sphere border ever shows.
// - Visible STRICTLY as a taut, razor-circular advancing refraction front where compressed
//   air bends background light dramatically around the edge (Interstellar-style optical lensing)!
fn shade_shockwave(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let prog = clamp(in.uv0.x, 0.0, 1.0);
    let fade = clamp(in.color.a, 0.0, 1.0);
    if (fade <= 0.003) {
        discard;
    }

    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    // Exact screen-space projected radius across the spherical shell (0 = center, 1 = outer rim)
    let r_proj = sqrt(max(1.0 - ndv * ndv, 0.0));

    // Tight hollow travelling shock shell: 100% calm invisible interior all the way out to
    // `r_proj = 0.62`, smoothly feathered outer limb (`r_proj -> 1.0`) with ZERO hard rim.
    let inner_feather = smoothstep(0.62, 0.72, r_proj);
    let outer_feather = smoothstep(1.0, 0.945, r_proj);
    let shell_support = inner_feather * outer_feather;
    if (shell_support <= 0.002) {
        discard;
    }

    // Exact 2D screen-space outward radial vector around the spherical shock front
    let radial_raw = vec2<f32>(
        dot(n_smooth, pass_data.view_right.xyz),
        -dot(n_smooth, pass_data.view_up.xyz),
    );
    let radial_len = length(radial_raw);
    if (radial_len <= 1e-4) {
        discard;
    }
    let radial_dir = radial_raw / radial_len;
    let angle = atan2(radial_dir.y, radial_dir.x);
    // Keep optical lensing perfectly circular regardless of viewport aspect ratio
    let aspect_uv = vec2<f32>(pass_data.screen.y * pass_data.screen.z, 1.0);

    // Whisper-subtle high-frequency thermal micro-shimmer (keeps the shock front taut & circular,
    // never wobbly like water!)
    let micro_shimmer = (sin(angle * 11.0 + t * 14.0 - prog * 8.0) * 0.6
                       + cos(angle * 19.0 - t * 18.0) * 0.4) * 0.0025 * (1.0 - prog * 0.5);
    let r_w = clamp(r_proj + micro_shimmer, 0.0, 1.0);

    // Crisp bipolar Friedlander N-wave lensing profile concentrated tightly at the advancing edge:
    // - Razor-taut leading compression ridge (`r_w ~ 0.905`) bends background geometry outward into
    //   a bold circular Einstein-ring warp right along the advancing shock front
    // - Tight trailing rarefaction trough (`r_w ~ 0.795`) snaps light cleanly inward right behind
    //   the ridge, creating an unmistakable crisp optical lensing ring with a 100% calm center!
    let crest_pos = mix(0.895, 0.918, prog);
    let crest_w = mix(0.044, 0.030, prog);
    let lead_crest = exp(-pow((r_w - crest_pos) / crest_w, 2.0));
    let rare_trough = -0.52 * exp(-pow((r_w - (crest_pos - 0.105)) / (crest_w * 1.32), 2.0));
    let n_wave = (lead_crest + rare_trough) * outer_feather * inner_feather;

    // Exaggerated pure achromatic radial optical deflection (ZERO color, ZERO chromatic dispersion!)
    let strength = max(material.crystal.x, 0.5) * fade;
    let dist_scale = clamp(0.088 / clamp(dist * 0.052, 0.60, 2.8), 0.028, 0.088);
    let raw_offset = -radial_dir * (n_wave * dist_scale * strength) * aspect_uv;
    let off_len = length(raw_offset);
    let max_off = 0.095;
    let offset = select(raw_offset, raw_offset * (max_off / max(off_len, 1e-6)), off_len > max_off);

    // Single pure achromatic scene lookup: NO RGB dispersion, NO color tint, NO glow!
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let uv_refr = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = textureSampleLevel(scene_bg, linear_clamp, uv_refr, 0.0).rgb;

    // Crisp single-image edge blend: alpha reaches 1.0 well before peak deflection (ZERO ghosting),
    // then feathers smoothly to 0 at the inner and outer boundaries where deflection vanishes!
    let alpha = smoothstep(0.0, 0.14, shell_support) * smoothstep(0.0, 0.08, fade);
    if (alpha <= 0.003) {
        discard;
    }
    return vec4<f32>(refracted_bg, alpha);
}

// Helper: crisp 2D hexagonal forcefield grid returning `x = distance to nearest hex edge`,
// `y = cell hash (0..1)` for arcane magic-wall shielding.
fn hex_wall(p: vec2<f32>) -> vec2<f32> {
    let s = vec2<f32>(1.0, 1.7320508);
    let h = s * 0.5;
    let a = p - s * floor(p / s) - h;
    let b = (p - h) - s * floor((p - h) / s) - h;
    let gv = select(b, a, dot(a, a) < dot(b, b));
    let id = p - gv;
    let ag = abs(gv);
    let edge = 0.5 - max(dot(ag, normalize(s)), ag.x);
    let hash = fract(sin(dot(floor(id * 2.0), vec2<f32>(127.1, 311.7))) * 43758.5453);
    return vec2<f32>(max(edge, 0.0), hash);
}

// Seam-free 360° cylindrical hexagonal lattice wrapping X modulo an exact integer
// `period_x` so spherical Hoodsorcerer & Reflux domes have ZERO meridian seam at `±π`.
fn hex_wall_cyl(p: vec2<f32>, period_x: f32) -> vec2<f32> {
    let s = vec2<f32>(1.0, 1.7320508);
    let h = s * 0.5;
    let a = p - s * floor(p / s) - h;
    let b = (p - h) - s * floor((p - h) / s) - h;
    let gv = select(b, a, dot(a, a) < dot(b, b));
    let id = p - gv;
    let ag = abs(gv);
    let edge = 0.5 - max(dot(ag, normalize(s)), ag.x);
    let wrap_x = id.x - period_x * floor(id.x / period_x);
    let id_q = floor(vec2<f32>(wrap_x, id.y) * 2.0 + vec2<f32>(0.5));
    let hash = fract(sin(dot(id_q, vec2<f32>(127.1, 311.7))) * 43758.5453);
    return vec2<f32>(max(edge, 0.0), hash);
}

// Mode 7 (`material.water2.x >= 6.5 && < 7.5`) — Unified Translucent Colored-Glass
// Refractive Energy-Shield Force Wall (Stage 3 `level post-blend refract`,
// `ALPHA_BLENDING`, `depth_write = false`, reading complete post-glass + post-blended `scene_bg`):
//
// Powers EVERY energy shield & magic barrier across the entire game:
//   - Submode 0 (`water2.y < 0.5`): 4-ring concentric runic crystal-glass domes
//     (`Tower_40` `charact/shield.gf` on `YAM_mRefBlob`, `lept_15` `charact/shield_l15.gf`
//     on `NIN_m_RefLept15_Shield` with `water2.w > 0.5`)
//   - Submode 1 (`water2.y in [0.5..1.5)`): Vertical golden stained-glass barrier curtain
//     (`Knaar_60` `knagrott/kna_bouclier.gf`)
//   - Submode 2 (`water2.y in [1.5..2.5)`): Radial concentric stained-glass mandala
//     (`Knaar_10..60` `sfx/shlid.gf`)
//   - Submode 3 (`water2.y in [2.5..3.5)`): 3D spherical dichroic crystal-glass arcane
//     force domes (`lept_15` 25u boss repel barrier `water2.z < 0.5`, Hoodsorcerer
//     protective domes/conduits, and `sfx/shockwave.gf`)
//   - Submode 4 (`water2.y >= 3.5`): Radial royal-purple crystal-glass protection disc
//     (`Tower_40` `sfx/protection.gf`)
//
// Design: real curved-glass optical refraction warping Reflux & the world behind,
// low interior opacity (~18–32% Beer-Lambert tinted glass so targets inside are ALWAYS
// sharp and clearly visible), subtly acid-etched translucent runes, whisper-delicate
// crystalline hex facets, glossy Fresnel curved-glass reflection, dual sharp specular
// highlights, and strictly bounded HDR luminance (NEVER overexposing into solid white!).
fn shade_rune_shield(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    // Perform ALL implicit-derivative texture samples in uniform control flow
    // before any non-uniform discard or branch (strict Vulkan/DX12/Metal WGSL compliance).
    let tex_sample = textureSample(tex0, samp0, in.uv0);
    let tex_dim = max(vec2<f32>(textureDimensions(tex0, 0)), vec2<f32>(64.0));
    let eps = max(vec2<f32>(1.8) / tex_dim, vec2<f32>(0.010));
    let s_r = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>( eps.x, 0.0), 0.75).rgb;
    let s_l = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(-eps.x, 0.0), 0.75).rgb;
    let s_u = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0,  eps.y), 0.75).rgb;
    let s_d = textureSampleBias(tex0, samp0, in.uv0 + vec2<f32>(0.0, -eps.y), 0.75).rgb;
    let tex_broad = textureSampleBias(tex0, samp0, in.uv0, 1.85).rgb;

    let t = camera.time.x;
    let submode = i32(round(material.water2.y));
    let is_curtain = submode == 1;
    let is_mandala = submode == 2;
    let is_sphere_dome = submode == 3;
    let is_prot_disc = submode == 4;
    let is_l15_orb = (submode == 0) && (material.water2.w > 0.5);
    let world_scale = select(1.0, material.water2.z, material.water2.z > 0.001);
    let is_boss_dome = is_sphere_dome && (world_scale < 0.5);

    let tex_rgb = tex_sample.rgb;
    let tex_luma = max(tex_rgb.r, max(tex_rgb.g, tex_rgb.b));
    let broad_luma = max(tex_broad.r, max(tex_broad.g, tex_broad.b));

    // Geometry coordinates & outer silhouette mask per shield family
    var ring_id = 0;
    var r_norm = 0.5;
    var r_total = 0.5;
    var angle = in.uv0.x * 6.2831853;
    var disc_mask = 1.0;
    var is_dome_disc = false;

    if (is_curtain) {
        ring_id = 3;
        r_norm = clamp(in.uv0.y, 0.0, 1.0);
        r_total = r_norm;
        // `kna_bouclier.gf`: smoothly fades to invisible at top (`uv0.y = 0`), anchored at floor (`uv0.y = 1`).
        disc_mask = smoothstep(0.03, 0.34, in.uv0.y);
    } else if (is_mandala) {
        is_dome_disc = true;
        let c = in.uv0 - vec2<f32>(0.5, 0.5);
        let rad = length(c);
        angle = atan2(c.y, c.x);
        r_total = clamp(rad * 2.08, 0.0, 1.0);
        if (rad < 0.145) {
            ring_id = 0;
            r_norm = clamp(rad / 0.145, 0.0, 1.0);
        } else if (rad < 0.245) {
            ring_id = 1;
            r_norm = clamp((rad - 0.145) / 0.10, 0.0, 1.0);
        } else if (rad < 0.355) {
            ring_id = 2;
            r_norm = clamp((rad - 0.245) / 0.11, 0.0, 1.0);
        } else {
            ring_id = 3;
            r_norm = clamp((rad - 0.355) / 0.125, 0.0, 1.0);
        }
        disc_mask = 1.0 - smoothstep(0.41, 0.492, rad);
    } else if (is_prot_disc) {
        is_dome_disc = true;
        let c = in.uv0 - vec2<f32>(0.5, 0.5);
        let rad = length(c);
        angle = atan2(c.y, c.x);
        r_norm = clamp(rad * 2.0, 0.0, 1.0);
        r_total = r_norm;
        disc_mask = 1.0 - smoothstep(0.41, 0.492, rad);
    } else if (is_sphere_dome) {
        r_norm = 0.5;
        r_total = 0.5;
        angle = atan2(n_smooth.y, n_smooth.x);
        disc_mask = 1.0;
    } else if (in.uv1.y >= -0.25) {
        // Bone-tagged 4-ring Reflux shield dome (`Tower_40` `charact/shield.gf`, `lept_15` `charact/shield_l15.gf`).
        is_dome_disc = true;
        ring_id = clamp(i32(round(in.uv1.x)), 0, 3);
        r_norm = clamp(in.uv1.y, 0.0, 1.0);
        r_total = clamp((f32(ring_id) + r_norm) * 0.25, 0.0, 1.0);
        // Smooth circular feather inside the 12-sided polygonal rim so edges look silky curved!
        disc_mask = select(1.0, 1.0 - smoothstep(0.74, 0.985, r_norm), ring_id == 3);
    } else {
        is_dome_disc = true;
        let c = in.uv0 - vec2<f32>(0.5, 0.5);
        let rad = length(c);
        angle = atan2(c.y, c.x);
        r_norm = clamp(rad * 2.0, 0.0, 1.0);
        r_total = r_norm;
        disc_mask = 1.0 - smoothstep(0.41, 0.492, rad);
    }

    let impact_flash = select(0.0, max(in.color.a - 1.0, 0.0), is_sphere_dome);
    let vert_alpha = clamp(in.color.a, 0.0, 1.0);
    let mask = disc_mask * vert_alpha;
    if (mask <= 0.003) {
        discard;
    }

    // 1. Orthonormal curved-glass tangent basis + undulating refractive force-field ripples
    //    + acid-etched rune relief micro-bevels so engraved glyphs physically refract light.
    let up_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_smooth.z) > 0.92);
    let t_ax = normalize(cross(up_ref, n_smooth));
    let b_ax = normalize(cross(n_smooth, t_ax));

    let wp = in.world * select(0.45, world_scale * 0.95, is_sphere_dome);
    let rip_x = sin(wp.x * 2.6 + wp.z * 2.2 - t * 1.95) * cos(wp.y * 2.3 + t * 1.35)
              + 0.45 * sin(wp.z * 4.4 - t * 2.8 + wp.x * 1.8);
    let rip_y = cos(wp.y * 2.5 - wp.z * 2.0 + t * 1.65) * sin(wp.x * 2.4 - t * 1.50)
              + 0.45 * cos(wp.z * 4.0 + t * 2.4 - wp.y * 1.9);
    let rip_amp = (0.045 + 0.032 * impact_flash) * clamp(1.0 - smoothstep(45.0, 140.0, dist), 0.30, 1.0);

    var rune_bevel = vec3<f32>(0.0);
    if (!is_sphere_dome) {
        let lr = max(s_r.r, max(s_r.g, s_r.b));
        let ll = max(s_l.r, max(s_l.g, s_l.b));
        let lu = max(s_u.r, max(s_u.g, s_u.b));
        let ld = max(s_d.r, max(s_d.g, s_d.b));
        let d_u = clamp((lr - ll) * 1.55, -1.0, 1.0);
        let d_v = clamp((lu - ld) * 1.55, -1.0, 1.0);
        rune_bevel = (t_ax * d_u + b_ax * d_v) * 0.16;
    }

    // For 4-ring domes & radial mandalas, synthesize continuous convex spherical curvature
    // so optical refraction and Fresnel flow smoothly from crystal-clear center to glossy rim!
    let rad_dir = normalize(t_ax * cos(angle) + b_ax * sin(angle));
    let dome_tilt = select(0.0, smoothstep(0.08, 0.96, r_total) * 0.52, is_dome_disc);
    var normal = normalize(n_smooth + rad_dir * dome_tilt + (t_ax * rip_x + b_ax * rip_y) * rip_amp + rune_bevel);
    if (dot(normal, view) < 0.08) {
        normal = normalize(mix(n_smooth, normal, 0.35));
    }
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let om_raw = 1.0 - ndv;
    let om_dome = clamp(1.0 - sqrt(max(1.0 - r_total * r_total * 0.92, 0.04)), 0.0, 1.0);
    let om = select(om_raw, max(om_raw * 0.42, om_dome), is_dome_disc);

    // 2. Cohesive deep jewel-toned colored-glass hues per shield family
    //    (rich saturated stained-glass absorption — NEVER pale pastel-pink or whiteout!)
    var glass_hue = vec3<f32>(0.48, 0.22, 0.92);
    var rim_hue = vec3<f32>(0.72, 0.54, 1.0);
    var spin_dir = 1.0;

    if (is_curtain) {
        // Knaar_60 golden barrier wall: rich translucent honey-amber stained glass
        glass_hue = vec3<f32>(0.92, 0.56, 0.12);
        rim_hue = vec3<f32>(1.0, 0.80, 0.38);
        spin_dir = -1.0;
    } else if (is_prot_disc) {
        // Tower_40 purple protection disc: deep royal-amethyst crystal glass
        glass_hue = vec3<f32>(0.54, 0.20, 0.94);
        rim_hue = vec3<f32>(0.80, 0.54, 1.0);
    } else if (is_sphere_dome) {
        // 3D Spherical arcane force domes (`lept_15` 25u repel barrier + Hoodsorcerer domes
        // `sfx/shockwave.gf` / `sorcerer_shield_material`): dichroic royal-amethyst, electric
        // sapphire & arcane emerald-cyan crystal glass shifting organically with view angle.
        let dichroic = clamp(0.5 + 0.5 * sin(om * 4.2 + wp.z * 2.2 - t * 1.45), 0.0, 1.0);
        let teal_shift = clamp(0.5 + 0.5 * cos(angle * 3.0 + wp.z * 1.8 - t * 1.85), 0.0, 1.0);
        let irid = bubble_iridescence(470.0 + om * 260.0 + sin(wp.z * 2.6 - t * 2.1) * 55.0);
        let amethyst_sapphire = mix(vec3<f32>(0.50, 0.24, 0.96), vec3<f32>(0.16, 0.72, 0.96), dichroic * 0.64);
        let emerald_arcane = vec3<f32>(0.12, 0.84, 0.78);
        glass_hue = mix(amethyst_sapphire, emerald_arcane, select(teal_shift * 0.36, 0.0, is_boss_dome));
        rim_hue = mix(mix(glass_hue, vec3<f32>(0.58, 0.92, 1.0), 0.24), irid, 0.42);
    } else if (is_mandala) {
        // Knaar_* `sfx/shlid.gf`: authentic deep indigo-violet & glacier-sapphire mandala glass
        let tex_hue = tex_rgb / max(tex_luma, 0.14);
        if (ring_id == 0 || ring_id == 2) {
            glass_hue = mix(vec3<f32>(0.38, 0.28, 0.94), tex_hue, 0.36);
            rim_hue = vec3<f32>(0.64, 0.58, 1.0);
            spin_dir = 1.0;
        } else {
            glass_hue = mix(vec3<f32>(0.16, 0.66, 0.92), tex_hue, 0.36);
            rim_hue = vec3<f32>(0.54, 0.90, 1.0);
            spin_dir = -1.0;
        }
    } else if (is_l15_orb) {
        // lept_15 Reflux top back shield orb (`charact/shield_l15.gf`): deep cosmic
        // amethyst -> royal violet -> twilight sapphire -> antique amber-violet crystal glass
        let radial_blend = smoothstep(0.0, 1.0, r_total);
        let base_body = mix(vec3<f32>(0.46, 0.18, 0.92), vec3<f32>(0.66, 0.20, 0.86), radial_blend);
        if (ring_id == 0) {
            glass_hue = base_body;
            rim_hue = vec3<f32>(0.76, 0.48, 1.0);
            spin_dir = 1.0;
        } else if (ring_id == 1) {
            glass_hue = mix(base_body, vec3<f32>(0.24, 0.52, 0.96), 0.38);
            rim_hue = vec3<f32>(0.64, 0.72, 1.0);
            spin_dir = -1.0;
        } else if (ring_id == 2) {
            glass_hue = mix(base_body, vec3<f32>(0.72, 0.22, 0.78), 0.42);
            rim_hue = vec3<f32>(0.90, 0.52, 0.96);
            spin_dir = 1.0;
        } else {
            glass_hue = mix(base_body, vec3<f32>(0.88, 0.52, 0.18), 0.62);
            rim_hue = vec3<f32>(1.0, 0.78, 0.42);
            spin_dir = -1.0;
        }
    } else {
        // Tower_40 `YAM_mRefBlob` (`charact/shield.gf`): unified royal amethyst-sapphire
        // stained crystal glass with graceful jewel tint transitions & antique-gold outer rim
        let smooth_inner = mix(vec3<f32>(0.42, 0.22, 0.90), vec3<f32>(0.16, 0.62, 0.92), smoothstep(0.18, 0.52, r_total));
        let smooth_mid = mix(smooth_inner, vec3<f32>(0.56, 0.20, 0.86), smoothstep(0.48, 0.78, r_total));
        glass_hue = mix(smooth_mid, vec3<f32>(0.88, 0.54, 0.16), smoothstep(0.76, 0.96, r_total));
        if (ring_id == 0) {
            rim_hue = vec3<f32>(0.72, 0.56, 1.0);
            spin_dir = 1.0;
        } else if (ring_id == 1) {
            rim_hue = vec3<f32>(0.44, 0.88, 1.0);
            spin_dir = -1.0;
        } else if (ring_id == 2) {
            rim_hue = vec3<f32>(0.82, 0.48, 0.98);
            spin_dir = 1.0;
        } else {
            rim_hue = vec3<f32>(1.0, 0.80, 0.40);
            spin_dir = -1.0;
        }
    }

    // 3. Real curved-glass screen-space optical refraction with subtle prism dispersion
    //    (warps Reflux, arena geometry, flames & lightning clearly through curved glass!)
    let ior = select(select(1.42, 1.36, is_curtain || is_mandala), select(1.38, 1.32, is_boss_dome), is_sphere_dome);
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.125 / clamp(dist * 0.072, 0.42, 3.8), 0.012, 0.072);
    let lens_boost = 0.65 + 1.05 * pow(om, 1.30) + 0.35 * impact_flash;
    let offset = (bend_screen * (dist_scale * lens_boost) + vec2<f32>(rip_x, rip_y) * 0.0028) * mask;
    let disp = 0.14 + 0.24 * pow(om, 1.45);

    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // 4. Pure Physical Beer-Lambert Translucent Colored-Glass Transmission (ZERO milky haze!):
    //    Center transmits ~80-86% crystal-clear light (low ~16-22% glass tint so targets
    //    inside stay razor sharp), deepening into rich jewel-stained crystal along curved flanks!
    let thickness_scale = select(1.0, 0.78, is_boss_dome);
    let glass_depth = mix(0.20, 1.10, pow(om, 1.35)) * thickness_scale;
    let sigma = (vec3<f32>(1.0) - clamp(glass_hue, vec3<f32>(0.08), vec3<f32>(1.0))) * 1.42 + vec3<f32>(0.055);
    let beer = exp(-sigma * glass_depth);
    let transmitted = refracted_bg * beer;

    // 5. Delicate acid-etched translucent runes + whisper-subtle crystalline hex facets
    //    (adaptive thresholds prevent bright `shield_l15.gf` from blowing out!)
    let sphere_period_x = select(12.0, 18.0, is_boss_dome);
    let sphere_az_01 = angle * 0.15915494 + 0.5;
    let sphere_lat = asin(clamp(n_smooth.z, -0.999, 0.999)) * 0.31830989;
    let pole_fade = smoothstep(0.985, 0.72, abs(n_smooth.z));
    let wall_uv = select(
        vec2<f32>(angle * (1.6 + f32(ring_id) * 1.0), r_norm * 3.0),
        in.world.xy * 0.45 + vec2<f32>(in.world.z * 0.55, -t * 0.45),
        is_curtain,
    );
    let hex_flat = hex_wall(wall_uv * 2.2 + vec2<f32>(t * 0.24 * spin_dir, -t * 0.18));
    let hex_sphere = hex_wall_cyl(
        vec2<f32>(sphere_az_01 * sphere_period_x + t * 0.22, sphere_lat * select(5.8, 8.6, is_boss_dome) - t * 0.20),
        sphere_period_x,
    );
    let hex = select(hex_flat, hex_sphere, is_sphere_dome);
    let hex_line = (1.0 - smoothstep(0.012, 0.064, hex.x)) * select(1.0, pole_fade, is_sphere_dome);
    let cell_shimmer = 0.5 + 0.5 * sin(hex.y * 6.283 + t * 2.6 - f32(ring_id) * 1.2);
    let sweep = pow(0.5 + 0.5 * sin(r_total * 7.5 - t * 2.6 + wp.z * 1.2), 5.0);

    var etched_rune = vec3<f32>(0.0);
    var filigree = vec3<f32>(0.0);
    var floor_ring = vec3<f32>(0.0);

    if (is_sphere_dome) {
        // Seam-free hexagonal arcane glass lattice + double-harmonic rising energy ripple veins
        // matching Reflux's reworked translucent colored-glass shield (crystal-clear center,
        // crisp jewel-toned energy veins & Fresnel silhouette rim, zero whiteout!).
        let wave_band = pow(0.5 + 0.5 * sin(wp.z * 4.2 - t * 3.2 + rip_x * 1.8), 3.0);
        let spiral_vein = pow(0.5 + 0.5 * sin(angle * 4.0 + wp.z * 3.1 - t * 2.75 + rip_y * 1.4), 5.0) * pole_fade;
        let hex_vis = hex_line * (0.075 + 0.095 * cell_shimmer) * (0.26 + 0.74 * pow(om, 1.10));
        etched_rune = glass_hue * (wave_band * 0.095 + hex_vis)
                    + rim_hue * ((spiral_vein * 0.115 + hex_line * wave_band * 0.085) * (0.35 + 0.65 * om));
        if (is_boss_dome) {
            // Crisp ground-contact perimeter ring showing the exact 25u repel radius on the arena floor
            let dz_floor = abs(in.world.z - in.uv1.x);
            let contact = exp(-dz_floor * dz_floor * 0.42);
            let c_shim = 0.78 + 0.22 * sin(angle * 12.0 - t * 3.2);
            floor_ring = mix(glass_hue, rim_hue, 0.55) * (contact * c_shim * (0.58 + impact_flash * 0.85));
        }
    } else if (is_prot_disc) {
        let ring_band = smoothstep(0.24, 0.80, tex_luma);
        let outer_ring = exp(-pow((r_norm - 0.80) * 14.0, 2.0));
        etched_rune = glass_hue * (ring_band * 0.12) + rim_hue * (outer_ring * 0.28);
    } else if (is_curtain) {
        let vein = smoothstep(0.22, 0.72, tex_luma);
        let base_anchor = exp(-pow((1.0 - r_norm - 0.06) * 11.0, 2.0));
        let v_stream = pow(max(0.5 + 0.5 * sin(in.world.x * 2.0 + in.world.y * 2.0 - t * 2.2), 0.0), 4.0);
        etched_rune = glass_hue * (vein * 0.18 + hex_line * 0.05 * (0.4 + 0.6 * cell_shimmer));
        filigree = rim_hue * (base_anchor * 0.28 + v_stream * 0.10);
    } else {
        // Concentric 4-ring domes (`shield.gf`, `shield_l15.gf`) & radial mandala (`sfx/shlid.gf`):
        // crisp laser-etched runes with ZERO milky flat haze & ZERO harsh center sticker ring!
        let lo_th = select(0.30, 0.52, is_l15_orb);
        let hi_th = select(0.74, 0.92, is_l15_orb);
        let raw_glyph = smoothstep(lo_th, hi_th, tex_luma);
        let detail_ridge = smoothstep(0.04, 0.24, tex_luma - broad_luma * 0.82);
        let glyph_core = clamp(raw_glyph * 0.42 + detail_ridge * 0.72, 0.0, 1.0);
        let glyph_soft = smoothstep(lo_th * 0.65, hi_th * 0.85, tex_luma);
        // Keep the center window over Reflux's face/chest ultra-clear; runes strengthen gracefully outward!
        let radial_clarity = smoothstep(0.10, 0.62, r_total);

        // Whisper-delicate stained-glass filigree + silky luminous rim inside the feathered edge
        let inner_seam = select(exp(-pow((r_norm - 0.04) * 32.0, 2.0)) * smoothstep(0.32, 0.68, r_total), 0.0, ring_id == 0);
        let outer_ring_glow = select(0.0, exp(-pow((r_norm - 0.76) * 14.0, 2.0)), ring_id == 3);
        let pips = 6.0 + f32(ring_id) * 4.0;
        let pip_glint = pow(max(0.5 + 0.5 * cos(angle * pips + t * 2.4 * spin_dir), 0.0), 16.0)
            * select(inner_seam, outer_ring_glow, ring_id == 3);

        let hex_faint = hex_line * (0.04 + 0.05 * cell_shimmer) * (0.25 + 0.75 * radial_clarity) + sweep * 0.045;
        etched_rune = glass_hue * (glyph_soft * 0.035 * radial_clarity + hex_faint)
                    + rim_hue * (glyph_core * (0.075 + 0.125 * radial_clarity));
        filigree = glass_hue * (inner_seam * 0.09 + outer_ring_glow * 0.24)
                 + rim_hue * (inner_seam * 0.08 + outer_ring_glow * 0.20 + pip_glint * 0.26);
    }

    // 6. Glossy Curved-Glass Fresnel Reflection + Crisp Edge Rim + Dual Specular Glints
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(om, 3.4), f0, 0.62);
    let rim = pow(om, 2.85);

    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    let raw_env = glass_env(reflect(-view, normal), sky_base);
    let env_refl = min(raw_env, vec3<f32>(0.72)) * mix(vec3<f32>(0.78, 0.86, 1.0), glass_hue, 0.52) * 0.46;

    let key_dir = normalize(view + pass_data.view_up.xyz * 0.56 + pass_data.view_right.xyz * 0.42);
    let fill_dir = normalize(view - pass_data.view_up.xyz * 0.36 - pass_data.view_right.xyz * 0.52);
    let h_key = normalize(key_dir + view);
    let h_fill = normalize(fill_dir + view);
    let spec_sharp = pow(max(dot(normal, h_key), 0.0), 260.0) * 1.18
                   + pow(max(dot(normal, h_key), 0.0), 54.0) * 0.055;
    let spec_fill = pow(max(dot(normal, h_fill), 0.0), 160.0) * 0.40;
    let specular = mix(vec3<f32>(1.0, 0.99, 1.0), rim_hue, 0.24) * (spec_sharp + spec_fill);

    let rim_glow = rim_hue * (rim * select(0.32, 0.34, is_boss_dome) + impact_flash * (0.14 + 0.55 * rim));

    // Strictly bounded soft-knee emission guard: keeps force-wall runes, facets & rim
    // jewel-saturated and crisp WITHOUT EVER blowing out to white or blinding bloom!
    let raw_emissive = etched_rune + filigree + rim_glow + floor_ring;
    let bounded_emissive = raw_emissive / (vec3<f32>(1.0) + raw_emissive * 0.85);

    var rgb = mix(transmitted, env_refl, fresnel * 0.42) + bounded_emissive + specular;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * 0.55);

    // Stage 3 `ALPHA_BLENDING`: reaches 1.0 cleanly across active glass pane for crisp
    // single-image optical refraction (zero ghosting), smoothly feathering to 0 at edges.
    let out_alpha = smoothstep(0.0, 0.32, mask);
    return vec4<f32>(rgb, out_alpha);
}

// =============================================================================
// Mode 1B (`water2.x == 1.0 && water2.z < -0.5`) — Clear Glacial Ice Block
// (Bay #58 Ice-Block Globox): IOR 1.31 optical refraction of Globox + Stage-1
// enclosed 3D air bubbles, chiseled bevel glints, subtle glacial frost & melt!
// =============================================================================
fn shade_glacial_ice(in: VertexOut, view: vec3<f32>, dist: f32, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let ior = clamp(material.crystal.x, 1.24, 1.42);
    let clarity = clamp(material.crystal.y, 0.50, 0.96);
    let spec_strength = material.crystal.w;

    // Preserve crisp chiseled bevel edges while keeping broad face windows silky smooth
    let crease = 1.0 - clamp(dot(n_geo, n_smooth), 0.0, 1.0);
    let edge_bevel = smoothstep(0.06, 0.34, crease);
    let base_n = normalize(mix(n_smooth, n_geo, 0.14 + 0.32 * edge_bevel));

    // Gentle glacial melt-flow surface ripples (very subtle so Globox stays razor-clear!)
    let up_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(base_n.z) > 0.92);
    let t_ax = normalize(cross(up_ref, base_n));
    let b_ax = normalize(cross(base_n, t_ax));
    let wp = in.world * 1.65;
    let melt_x = sin(wp.x * 1.7 + wp.z * 2.1 + cos(wp.y * 1.5) * 0.6)
               + 0.45 * sin(wp.y * 3.8 - wp.z * 3.1);
    let melt_y = cos(wp.y * 1.9 - wp.z * 1.8 + sin(wp.x * 1.6) * 0.6)
               + 0.45 * cos(wp.x * 3.5 + wp.z * 2.9);
    let dist_fade = clamp(1.0 - smoothstep(26.0, 85.0, dist), 0.25, 1.0);
    var normal = normalize(base_n + (t_ax * melt_x + b_ax * melt_y) * (0.022 * dist_fade));
    if (dot(normal, view) < 0.06) {
        normal = normalize(mix(base_n, normal, 0.35));
    }
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let om = 1.0 - ndv;

    // Physical ice Fresnel (`IOR = 1.31` -> F0 ~ 0.018 at normal incidence -> crystal-clear center!)
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(om, 4.4), f0, 0.86);

    // Genuine screen-space optical refraction (refracts Globox AND all 38 Stage-1 air bubbles!)
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let angle_w = 0.52 + 1.25 * pow(om, 1.40) + 0.50 * edge_bevel;
    let dist_scale = clamp(0.095 / clamp(dist * 0.095, 0.35, 3.6), 0.008, 0.056);
    let offset = bend_screen * dist_scale * angle_w;
    // Real glacial ice has high Abbe number (~70): crisp optical refraction with minimal rainbow fringe!
    let disp = 0.025 + 0.045 * pow(om, 1.45) + 0.035 * edge_bevel;

    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    var refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Delicate subsurface frost near beveled edges/corners + hairline micro-cracks (keeps center ultra-clear!)
    let crack_v = abs(sin(wp.x * 4.4 + sin(wp.y * 3.1 + wp.z * 2.7) * 1.6));
    let hairline = (1.0 - smoothstep(0.0, 0.032, crack_v)) * (0.20 + 0.80 * pow(om, 1.5)) * edge_bevel;
    let corner_frost = clamp((edge_bevel * 0.42 + pow(om, 3.4) * 0.36) * (0.65 + 0.35 * sin(wp.x * 3.2 - wp.y * 2.8 + wp.z * 3.6)), 0.0, 0.48);
    if (corner_frost > 0.10) {
        let br = pass_data.screen.zw * (2.2 * corner_frost);
        let b1 = textureSampleLevel(scene_bg, linear_clamp, clamp(uv_g + vec2<f32>(br.x, br.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        let b2 = textureSampleLevel(scene_bg, linear_clamp, clamp(uv_g - vec2<f32>(br.x, br.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        refracted_bg = mix(refracted_bg, (refracted_bg + b1 + b2) * (1.0 / 3.0), corner_frost * 0.55);
    }

    // Glacial ice Beer-Lambert absorption: water-clear in center, luminous glacier-aqua along thick edges
    let ice_sigma = vec3<f32>(0.42, 0.12, 0.03);
    let path_depth = mix(0.14, 1.15, pow(om, 1.45)) + edge_bevel * 0.22;
    let beer = exp(-ice_sigma * path_depth);
    let transmitted = refracted_bg * mix(vec3<f32>(1.0), beer, clamp(1.0 - clarity * 0.45, 0.35, 0.85));

    // Subtle frosted subsurface ice glow strictly along chiseled corners & grazing silhouette
    let frost_col = vec3<f32>(0.76, 0.93, 1.0) * max(in.color.rgb, vec3<f32>(0.55));
    let ice_body = mix(transmitted, frost_col, corner_frost * 0.34);

    // Crisp sky/studio reflection + icy Fresnel cyan rim + pinpoint bevel crystal glints
    let refl = reflect(-view, normal);
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.22, 0.34, 0.50));
    let env_raw = studio_env(refl, sky_base);
    let env_ice = pow(max(env_raw, vec3<f32>(0.0)), vec3<f32>(1.35)) * vec3<f32>(0.84, 0.96, 1.06);

    let key_dir = normalize(vec3<f32>(0.36, -0.26, 0.90));
    let cam_k1 = normalize(view + pass_data.view_up.xyz * 0.52 + pass_data.view_right.xyz * 0.36);
    let cam_k2 = normalize(view + pass_data.view_up.xyz * 0.32 - pass_data.view_right.xyz * 0.46);
    let h_key = normalize(key_dir + view);
    let h_c1 = normalize(cam_k1 + view);
    let h_c2 = normalize(cam_k2 + view);
    let spec_sharp = pow(max(dot(normal, h_key), 0.0), 320.0) * 2.6
                   + pow(max(dot(normal, h_c1), 0.0), 210.0) * 1.45
                   + pow(max(dot(normal, h_c2), 0.0), 150.0) * 0.85;
    let bevel_glint = edge_bevel * (0.20 + 0.58 * pow(max(dot(n_smooth, h_c1), 0.0), 10.0));
    let ice_rim = vec3<f32>(0.54, 0.88, 1.0) * (pow(om, 2.75) * 0.52 + edge_bevel * 0.14);
    let fracture_glint = vec3<f32>(0.88, 0.97, 1.0) * (hairline * 0.48);
    let spec = vec3<f32>(0.92, 0.98, 1.0) * (spec_sharp + bevel_glint) * spec_strength + ice_rim + fracture_glint;

    let refl_mix = clamp(fresnel * 0.44 + pow(om, 3.8) * 0.24, 0.02, 0.62);
    var rgb = mix(ice_body, env_ice, refl_mix) + spec;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// =============================================================================
// Mode 2B (`water2.x == 2.0 && crystal.y in (-1.5..-0.5)`) — Enclosed 3D Trapped
// Air Bubbles inside Ice (Stage 1 non-glass pass, refracted by Stage 2 IceOuter!)
// Physically models air-in-ice Total Internal Reflection (silvery mercury rim +
// clear refracted center + pinpoint crystalline bubble highlight!).
// =============================================================================
fn shade_ice_bubble(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let normal = n_smooth;
    let ndv = clamp(dot(normal, view), 0.0, 1.0);
    let om = 1.0 - ndv;

    // Air pocket inside glacial ice (n_ice/n_air = 1.31): inverse lens refraction
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let bend = normal - view * ndv;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.055 / clamp(dist * 0.12, 0.40, 3.2), 0.006, 0.036);
    let uv_refr = clamp(screen_uv - bend_screen * dist_scale * (0.4 + 0.9 * om), vec2<f32>(0.002), vec2<f32>(0.998));
    let bg = textureSampleLevel(scene_bg, linear_clamp, uv_refr, 0.0).rgb;

    // Total internal reflection (TIR) band around bubble rim -> bright silvery-white ice-air interface!
    let tir_ring = smoothstep(0.68, 0.22, ndv);
    let core_tint = bg * vec3<f32>(0.88, 0.96, 1.04) + vec3<f32>(0.06, 0.11, 0.16);
    let silver_wall = vec3<f32>(0.82, 0.95, 1.04) * max(in.color.rgb, vec3<f32>(0.62));

    // Crisp dual pinpoint crescent specular glints on each tiny frozen air sphere
    let key_dir = normalize(view + pass_data.view_up.xyz * 0.56 + pass_data.view_right.xyz * 0.40);
    let fill_dir = normalize(view - pass_data.view_up.xyz * 0.35 - pass_data.view_right.xyz * 0.52);
    let h_key = normalize(key_dir + view);
    let h_fill = normalize(fill_dir + view);
    let spec = vec3<f32>(1.0, 0.99, 1.0) * (
        pow(max(dot(normal, h_key), 0.0), 160.0) * 2.4
        + pow(max(dot(normal, h_fill), 0.0), 80.0) * 0.75
    );

    var rgb = mix(core_tint, silver_wall, clamp(tir_ring * 0.76, 0.0, 0.84)) + spec;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

// =============================================================================
// Mode 2C (`water2.x == 2.0 && crystal.y <= -1.5`) — Blunderbuss Incandescent
// Plasma Core (Bay #33, rendered at end of `level blended` with `ALPHA_BLENDING`,
// AFTER Stage-2 glass floors and BEFORE Stage-3 `DopplerCone` captures `scene_bg`!)
// =============================================================================
fn shade_plasma_core(in: VertexOut, view: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let axial = clamp(in.uv0.x, 0.0, 1.0); // 0 = supersonic nose, 1 = tail tip

    // Swirling superheated plasma filaments streaking backward at high velocity
    let swirl = 0.5 + 0.5 * sin(in.uv0.y * 18.85 + axial * 12.0 - t * 18.0 + sin(axial * 9.0 - t * 11.0) * 1.4);
    let pulse = 0.86 + 0.14 * sin(t * 22.0 - axial * 14.0);

    // Doppler-tinted incandescent core: blue-white leading hot-spot -> solar gold -> fiery crimson tail
    let nose_col = vec3<f32>(0.78, 0.96, 1.45);
    let hot_col = vec3<f32>(1.55, 1.38, 0.85);
    let amber_col = vec3<f32>(1.45, 0.56, 0.10);
    let tail_col = vec3<f32>(0.95, 0.18, 0.04);

    let axial_tint = select(
        mix(hot_col, amber_col, smoothstep(0.24, 0.72, axial)),
        mix(nose_col, hot_col, smoothstep(0.0, 0.24, axial)),
        axial < 0.24,
    );
    let body_col = mix(axial_tint, tail_col, smoothstep(0.65, 1.0, axial));
    let core_heat = pow(ndv, 1.35) * (1.0 - smoothstep(0.70, 1.0, axial) * 0.55);
    let filament = (0.45 + 0.55 * swirl) * pow(1.0 - ndv, 1.45) * (1.0 - axial * 0.35);

    let mask = clamp((pow(ndv, 0.55) * 0.90 + filament * 0.45) * (1.0 - smoothstep(0.84, 1.0, axial)), 0.0, 1.0);
    let alpha = clamp(mask * 0.68, 0.0, 0.94);
    if (alpha <= 0.003) {
        discard;
    }
    let emission = (body_col * (0.95 + 0.85 * core_heat) + vec3<f32>(1.65, 1.52, 1.25) * pow(core_heat, 2.2) + amber_col * filament * 0.85) * pulse;
    var rgb = (emission * mask) / max(alpha, 1e-4);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * 0.35);
    return vec4<f32>(rgb, alpha);
}

// Softly-feathered incandescent plasma nose aura (`crystal.y in (-2.5..-2.05)`),
// rendered at end of `level blended` with `ALPHA_BLENDING` right alongside `CorePlasma`
// so Stage-3's `DopplerCone` refracts both glowing plasma AND Stage-2 glass floors cleanly!
fn shade_plasma_nose_aura(in: VertexOut, view: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let edge_soft = pow(ndv, 1.75);
    let alpha = clamp(edge_soft * 0.22, 0.0, 0.38);
    if (alpha <= 0.003) {
        discard;
    }
    let pulse = 0.90 + 0.10 * sin(t * 22.0);
    let core_glow = mix(vec3<f32>(0.65, 0.96, 1.55), vec3<f32>(1.65, 1.48, 1.08), pow(ndv, 0.75)) * (edge_soft * 1.05 * pulse);
    var rgb = core_glow / max(alpha, 1e-4);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * 0.25);
    return vec4<f32>(rgb, alpha);
}

// =============================================================================
// Mode 6B (`water2.x == 6.0 && crystal.x < -1.5`) — Hoodmonger Blunderbuss
// Smoothly Fading Doppler Mach Cone & 4 Fast-Streaking Expanding Shock Rings (Bay #33)
// Stage 3 `ALPHA_BLENDING` pass reading complete post-glass + post-blended `scene_bg`!
// =============================================================================
fn shade_doppler_shot(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let screen_uv = in.clip.xy * pass_data.screen.zw;

    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let om = 1.0 - ndv;
    let axial = clamp(in.uv0.x, 0.0, 1.0);
    let phi = in.uv0.y * 6.2831853;

    // Physical Doppler shift palette:
    // Blueshifted compressed bow shock (electric cyan-white) -> solar gold -> redshifted ember wake!
    let blue_shift = vec3<f32>(0.38, 0.92, 1.85);
    let mid_gold = vec3<f32>(1.65, 1.15, 0.40);
    let red_shift = vec3<f32>(1.55, 0.36, 0.06);
    let prism_irid = bubble_iridescence(480.0 + om * 360.0 + axial * 220.0 - t * 150.0);

    let refr_dir = refract(-view, n_smooth, 1.0 / 1.46);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.17 / clamp(dist * 0.085, 0.35, 3.6), 0.012, 0.098);

    // 1. Sleek translucent aerodynamic Mach bow-shock cone:
    // Smoothly dissolves BOTH opacity AND refraction to EXACT 0.0 well before the trailing end (`axial = 0.86`),
    // plus softens grazing silhouette edges so there is ZERO clear-cut circular rear edge!
    let tail_t = 1.0 - smoothstep(0.10, 0.84, axial);
    let cone_tail = pow(tail_t, 2.25);
    let grazing_soft = mix(smoothstep(0.0, 0.28, ndv), 1.0, smoothstep(0.24, 0.03, axial));
    let cone_fade = cone_tail * grazing_soft;
    let cone_col = select(
        mix(mid_gold, red_shift, smoothstep(0.28, 0.78, axial)),
        mix(blue_shift, mid_gold, smoothstep(0.02, 0.28, axial)),
        axial < 0.28,
    );

    // 2. 4 Fast-Streaking, Growing, Quick-Fading Doppler Shock Rings behind the bullet!
    // Each ring spawns tight behind the hot nose (p = 0), rapidly expands outward along the flaring
    // cone (`speed = 3.10 Hz` -> ~0.32s snappy pulse), trails a sleek luminous wake, and fades quickly!
    var ring_crest_sum = 0.0;
    var ring_streak_sum = 0.0;
    var ring_lens_sum = 0.0;
    var ring_slope_sum = 0.0;
    var ring_glow_rgb = vec3<f32>(0.0);
    let ring_end_guard = smoothstep(0.01, 0.06, axial) * (1.0 - smoothstep(0.82, 0.96, axial));
    let az_shimmer = 0.92 + 0.08 * sin(phi * 6.0 - t * 16.0 + axial * 10.0);

    for (var ri = 0; ri < 4; ri = ri + 1) {
        let p = fract(t * 3.10 + f32(ri) * 0.25);
        let center = mix(0.07, 0.86, p);
        let d = axial - center;
        // Quick birth right behind nose, fast snappy fade-out before reaching rear end!
        let life = smoothstep(0.0, 0.10, p) * pow(1.0 - p, 1.95);

        // Razor-smooth leading shock crest + quick sleek aerodynamic motion streak behind the ring
        let w_front = mix(0.012, 0.022, p);
        let w_back = mix(0.036, 0.066, p);
        let w_eff = select(w_front, w_back, d > 0.0);
        let prof = exp(-(d * d) / max(w_eff * w_eff, 1e-5)) * life;
        let crest = exp(-(d * d) / max(w_front * w_front * 0.72, 1e-5)) * life;
        let streak = select(0.0, exp(-d / max(w_back * 1.05, 1e-4)) * smoothstep(0.0, 0.010, d), d > 0.0) * life * 0.65;

        // Ring Doppler hue shifts rapidly from electric cyan-white at birth -> gold -> fading amber-red
        let r_col = select(
            mix(mid_gold, red_shift, smoothstep(0.36, 0.86, p)),
            mix(blue_shift, mid_gold, smoothstep(0.04, 0.36, p)),
            p < 0.36,
        );
        let rim_ring = 0.30 + 1.05 * pow(om, 1.45);
        ring_glow_rgb += (r_col * (crest * (1.25 + 1.30 * rim_ring) + streak * (0.38 + 0.55 * rim_ring))
                        + mix(vec3<f32>(1.08, 1.04, 1.0), prism_irid, 0.45) * (crest * pow(om, 2.2) * 1.28)) * az_shimmer;
        ring_crest_sum += crest;
        ring_streak_sum += streak;
        ring_lens_sum += prof;
        ring_slope_sum += clamp(-d / max(w_eff, 1e-4), -2.0, 2.0) * prof;
    }
    ring_crest_sum *= ring_end_guard;
    ring_streak_sum *= ring_end_guard;
    ring_lens_sum *= ring_end_guard;
    ring_glow_rgb *= ring_end_guard * (0.26 + 0.74 * smoothstep(0.0, 0.14, ndv));

    // Sleek translucent fading bow-shock sheath + punchy fast-streaking Doppler shock rings!
    let cone_rim = pow(om, 1.95);
    let bow_hot = exp(-axial * axial * 34.0) * 1.10;
    let cone_glow = (cone_col * (cone_rim * 0.34 + 0.08)
                   + vec3<f32>(0.82, 0.96, 1.48) * bow_hot
                   + prism_irid * (pow(om, 3.2) * 0.20)) * cone_fade;
    let glow = cone_glow + ring_glow_rgb;
    let blend_w = clamp(cone_fade * (0.14 + 0.52 * cone_rim) + clamp(ring_crest_sum * 0.85 + ring_streak_sum * 0.42, 0.0, 0.92), 0.0, 0.92);
    let glow_a = clamp(max(glow.r, max(glow.g, glow.b)) * 0.20, 0.0, 0.24);
    let out_alpha = clamp(max(blend_w, glow_a), 0.0, 0.94);
    if (out_alpha <= 0.003) {
        discard;
    }

    // Smooth curved optical screen-space lensing (modulated strictly by cone_fade + ring_lens_sum -> EXACT 0 at tail!)
    let total_lens = cone_fade * (0.18 + 0.88 * cone_rim) + ring_lens_sum * (0.95 + 1.45 * pow(om, 1.15));
    let wave_nudge = vec2<f32>(pass_data.view_right.y, -pass_data.view_up.y) * (ring_slope_sum * 0.015);
    let offset = bend_screen * (dist_scale * total_lens) + wave_nudge;
    let disp = clamp(material.crystal.y, 0.25, 1.0) * (0.32 + 0.55 * cone_rim + 0.48 * clamp(ring_crest_sum, 0.0, 1.0));

    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    let tint_col = mix(cone_col, mix(blue_shift, mid_gold, 0.5), clamp(ring_crest_sum, 0.0, 1.0));
    let body = refracted_bg * mix(vec3<f32>(1.0), mix(vec3<f32>(1.0), tint_col, 0.08), blend_w);
    let fog_glow = mix(glow, fog_tint(in.world) * glow_a, fog_amount(in.world) * 0.25);
    let premul_rgb = body * blend_w + refracted_bg * max(out_alpha - blend_w, 0.0) + fog_glow;
    let out_rgb = max(premul_rgb / max(out_alpha, 1e-4), vec3<f32>(0.0));
    return vec4<f32>(out_rgb, out_alpha);
}

// =============================================================================
// Mode 2D (`water2.x == 2.0 && crystal.y < -2.5`) — Spectral Ghost Shaders
// (Stage 1 non-glass pass, `depth_write = true`):
// - `crystal.y in [-3.5..-2.5)` (`-3.0`): Knaaren Shadow Spirit (`Mic_mEvilShadow`),
//   clean front-face spectral body + crisp un-distorted glowing emerald eyes & plumes!
// - `crystal.y in (-5.5..-3.5)` (`-4.0` head/hands, `-4.5` tattered hem): Teensie Ghost
//   (`SET_mTeensyGhost`), aquamarine-cyan ethereal ectoplasm with real-time screen-space
//   refraction + prismatic turquoise/violet dispersion, rising spirit wisps, wispy
//   dissolving hem (`-4.5`), and strict ink-black preservation of crisp eyes & grin!
// =============================================================================
fn shade_ghost_spirit(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let tex_s = textureSample(tex0, samp0, in.uv0);
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let raw_bg = textureSampleLevel(scene_bg, linear_clamp, screen_uv, 0.0).rgb;
    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let om = 1.0 - ndv;

    // Teensie Ghost (`SET_mTeensyGhost`, `crystal.y = -4.0` body/head, `-4.5` tattered wispy hem)
    if (material.crystal.y < -3.5) {
        let is_hem = material.crystal.y < -4.25;
        let ior = clamp(material.crystal.x, 1.05, 1.42);
        let disp_base = clamp(material.crystal.z, 0.05, 0.60);
        let spec_mul = clamp(material.crystal.w, 0.20, 2.20);
        let tg_luma = dot(tex_s.rgb, vec3<f32>(0.299, 0.587, 0.114));

        // Animated rising ectoplasmic spirit wisps drifting upward along world Z
        let wisp_a = 0.5 + 0.5 * sin(in.world.z * 5.6 - t * 3.6 + in.world.x * 2.9 + cos(in.world.y * 3.4 - t * 2.2) * 0.9);
        let wisp_b = 0.5 + 0.5 * cos(in.world.z * 10.4 - t * 5.1 - in.world.y * 3.5 + in.world.x * 2.5);
        let wisp_wave = wisp_a * 0.60 + wisp_b * 0.40;

        let refr_dir = refract(-view, n_smooth, 1.0 / ior);
        let bend = refr_dir + view;
        let bend_screen = vec2<f32>(
            dot(bend, pass_data.view_right.xyz),
            -dot(bend, pass_data.view_up.xyz),
        );
        let dist_scale = clamp(0.088 / clamp(dist * 0.09, 0.36, 3.6), 0.005, 0.046);
        let fresnel_rim = pow(om, 2.15);
        let prism_rim = mix(
            vec3<f32>(0.34, 0.98, 1.08),
            vec3<f32>(0.68, 0.54, 1.24),
            0.30 + 0.34 * sin(in.world.z * 3.8 - t * 2.9 + om * 4.2),
        );
        let key_dir = normalize(view + pass_data.view_up.xyz * 0.52 + pass_data.view_right.xyz * 0.38);
        let h_key = normalize(key_dir + view);
        let spec_glint = pow(max(dot(n_smooth, h_key), 0.0), 110.0) * spec_mul;

        if (is_hem) {
            // Part[1] (`charact/teen_ghost02_ad.gf`, tattered wispy conical ghost robe/hem):
            // Cleanly dissolve tattered alpha boundary & dark fringe into glowing cyan mist!
            let raw_mask = tex_s.a * smoothstep(0.03, 0.24, tg_luma);
            let edge_wisp = (wisp_wave - 0.5) * 0.16 * (1.0 - smoothstep(0.55, 0.95, raw_mask));
            let edge_dissolve = smoothstep(0.04, 0.70, raw_mask + edge_wisp);
            if (edge_dissolve <= 0.015) {
                discard;
            }
            let h_off = (bend_screen * dist_scale * (0.34 + 0.78 * om) + vec2<f32>(wisp_a - 0.5, wisp_b - 0.5) * 0.0036) * edge_dissolve;
            let disp = disp_base * (0.45 + 0.75 * om) * edge_dissolve;
            let refr_bg = vec3<f32>(
                textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + h_off * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r,
                textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + h_off, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g,
                textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + h_off * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b,
            );
            // Lift dark alpha-fringe texels into pure translucent aquamarine-cyan mist
            let unpremul = tex_s.rgb / max(tex_s.a, 0.24);
            let clean_cloth = mix(vec3<f32>(0.48, 0.94, 0.98), unpremul, smoothstep(0.24, 0.88, tex_s.a));
            let aqua_cloth = clamp(clean_cloth, vec3<f32>(0.24, 0.62, 0.72), vec3<f32>(0.96, 1.0, 1.0));

            let robe_alpha = clamp((0.36 + 0.42 * pow(om, 1.08)) * edge_dissolve, 0.0, 0.84);
            let refr_mix = mix(raw_bg, refr_bg, clamp(edge_dissolve * 0.84, 0.0, 0.86));
            let ecto_body = refr_mix * vec3<f32>(0.80, 0.98, 1.04) * 0.42
                          + aqua_cloth * vec3<f32>(0.74, 1.05, 1.12) * (0.88 + 0.16 * wisp_a);
            let wisp_glow = vec3<f32>(0.34, 0.96, 1.08) * (wisp_a * wisp_b * (0.20 + 0.34 * fresnel_rim));
            let rim_glow = prism_rim * (fresnel_rim * 0.64) + vec3<f32>(0.88, 0.99, 1.05) * (spec_glint * 0.36);

            var rgb = mix(refr_mix, ecto_body, robe_alpha) + (wisp_glow + rim_glow) * edge_dissolve;
            rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * robe_alpha * 0.42);
            return vec4<f32>(rgb, 1.0);
        }

        // Part[0] (`charact/teen_ghost01_ad.gf`, head & floating hands):
        // Strictly detect dark ink texels (`tg_luma < 0.28`: jet-black eyes & cheerful grin)
        // and lock them opaque obsidian ink-black with ZERO refraction washout or blurring!
        let ink_mask = 1.0 - smoothstep(0.14, 0.28, tg_luma);
        let refr_gate = 1.0 - ink_mask;

        let b_off = (bend_screen * dist_scale * (0.38 + 0.82 * om) + vec2<f32>(wisp_a - 0.5, wisp_b - 0.5) * 0.0030) * refr_gate;
        let disp = disp_base * (0.48 + 0.78 * om) * refr_gate;
        let refr_bg = vec3<f32>(
            textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + b_off * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r,
            textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + b_off, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g,
            textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + b_off * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b,
        );

        // Preserve delicate turquoise cheek & forehead swirls with crisp teal contrast
        let swirl_accent = smoothstep(0.76, 0.44, tg_luma) * refr_gate;
        let face_tint = mix(
            tex_s.rgb * vec3<f32>(0.84, 1.04, 1.08),
            tex_s.rgb * vec3<f32>(0.64, 0.98, 1.06),
            swirl_accent * 0.45,
        ) * (0.92 + 0.12 * wisp_a);

        let body_alpha = clamp(0.46 + 0.38 * pow(om, 1.05), 0.0, 0.88);
        let refr_mix = mix(raw_bg, refr_bg, clamp(0.84 * refr_gate, 0.0, 0.86));
        let ecto_rgb = mix(refr_mix, refr_mix * vec3<f32>(0.78, 0.98, 1.04) * 0.38 + face_tint * 1.06, body_alpha)
                     + prism_rim * (fresnel_rim * 0.72 * refr_gate)
                     + vec3<f32>(0.42, 0.98, 1.08) * (wisp_a * wisp_b * 0.18 * refr_gate)
                     + vec3<f32>(0.90, 0.99, 1.05) * (spec_glint * 0.44 * refr_gate);

        // Crisp glossy opaque ink-black eyes & smile (ZERO background lines or refraction!)
        let ink_spec = pow(max(dot(n_smooth, h_key), 0.0), 160.0) * 0.55;
        let ink_rgb = tex_s.rgb * 0.18 + vec3<f32>(0.008, 0.014, 0.018) + vec3<f32>(0.85, 0.98, 1.0) * ink_spec;

        var rgb = mix(ecto_rgb, ink_rgb, ink_mask);
        rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * max(body_alpha, ink_mask) * 0.42);
        return vec4<f32>(rgb, 1.0);
    }

    let tex_rgb = tex_s.rgb;
    let tex_luma = max(tex_rgb.r, max(tex_rgb.g, tex_rgb.b));

    // Exact eye & pupil mask: strictly gated to the bottom-left eye quadrant of `evilshadow.gf`
    // (`u < 0.23 && v > 0.72`) so golden-yellow robe cloth NEVER accidentally triggers green eye glow!
    // Eyes are rendered 100% crisp, smooth, opaque & un-distorted (ZERO horizontal lines bleeding through!).
    let in_eye_uv = (1.0 - smoothstep(0.21, 0.24, in.uv0.x)) * smoothstep(0.72, 0.75, in.uv0.y);
    let iris_chroma = smoothstep(0.28, 0.56, tex_rgb.g) * (1.0 - smoothstep(0.22, 0.42, tex_rgb.b)) * in_eye_uv;
    let is_eye_solid = in_eye_uv;
    let is_plume = smoothstep(0.12, 0.32, tex_rgb.b - tex_rgb.r) * smoothstep(0.24, 0.52, tex_rgb.b);

    // Subtle spectral refraction strictly on the semi-transparent ectoplasmic body (ZERO on eyes!)
    let body_refr_gate = (1.0 - is_eye_solid) * (1.0 - is_plume * 0.78);
    let w_a = sin(in.world.z * 3.2 - t * 3.4 + in.world.x * 2.0);
    let w_b = cos(in.world.y * 3.0 + in.world.x * 2.4 - t * 2.7);
    let refr_dir = refract(-view, n_smooth, 1.0 / 1.24);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.095 / clamp(dist * 0.09, 0.38, 3.6), 0.006, 0.052);
    let body_vis = clamp(smoothstep(0.03, 0.24, tex_luma) * (0.45 + 0.55 * pow(om, 0.90)), 0.0, 1.0);
    let g_off = (bend_screen * dist_scale * (0.38 + 0.80 * om) + vec2<f32>(w_a, w_b) * 0.0028) * body_vis * body_refr_gate;
    let disp = clamp(material.crystal.z, 0.30, 1.0) * (0.32 + 0.52 * om) * body_refr_gate;
    let refr_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + g_off * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + g_off, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + g_off * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b,
    );

    let ghost_irid = bubble_iridescence(430.0 + om * 340.0 + in.world.z * 52.0 - t * 68.0);
    let fresnel_rim = pow(om, 2.25);
    let shimmer = 0.90 + 0.10 * sin(in.world.z * 4.6 - t * 4.0 + w_a * 1.1);
    let spectral_rim = mix(vec3<f32>(0.44, 0.92, 1.18), ghost_irid, 0.50) * (fresnel_rim * 0.68 * smoothstep(0.04, 0.28, tex_luma));

    // Ethereal translucent bone/shroud body + luminous sapphire-cyan head plumes
    let ghost_body_tint = tex_rgb * mix(vec3<f32>(0.98, 1.00, 1.06), vec3<f32>(0.76, 1.04, 1.32), is_plume * 0.72) * shimmer;
    let plume_glow = vec3<f32>(0.30, 0.80, 1.48) * (is_plume * (0.52 + 0.48 * fresnel_rim));
    let ghost_alpha = clamp(smoothstep(0.02, 0.26, tex_luma) * (0.56 + 0.34 * pow(om, 1.15)) + is_plume * 0.32, 0.0, 0.92);
    let refr_mix = mix(raw_bg, refr_bg, clamp(body_vis * 0.82 * body_refr_gate, 0.0, 0.88));
    let ghost_rgb = mix(refr_mix, refr_mix * 0.36 + ghost_body_tint * 1.15, ghost_alpha) + spectral_rim + plume_glow;

    // 100% solid, razor-smooth glowing emerald-chartreuse eyes + glossy dark pupils (ZERO stripes/refraction!)
    let eye_key = normalize(view + pass_data.view_up.xyz * 0.52 + pass_data.view_right.xyz * 0.38);
    let eye_spec = pow(max(dot(n_smooth, normalize(eye_key + view)), 0.0), 140.0) * 1.35;
    let eye_pulse = 1.0 + 0.12 * sin(t * 5.8);
    let iris_glow = mix(vec3<f32>(0.55, 1.15, 0.12), vec3<f32>(1.28, 1.92, 0.24), smoothstep(0.20, 0.88, ndv)) * eye_pulse;
    let dark_pupil = tex_rgb * 0.55 + vec3<f32>(0.02, 0.04, 0.02);
    let eye_rgb = mix(dark_pupil, iris_glow, iris_chroma) + vec3<f32>(0.95, 1.0, 0.88) * eye_spec + vec3<f32>(0.45, 0.95, 0.18) * (fresnel_rim * 0.35 * iris_chroma);

    var rgb = mix(ghost_rgb, eye_rgb, is_eye_solid);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * max(ghost_alpha, is_eye_solid) * 0.45);
    return vec4<f32>(rgb, 1.0);
}

// Smooth 3D value noise & 3-octave turbulent FBM for true 3D volumetric ghostly ectoplasm!
fn ghost_hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let q2 = q + dot(q, q.yxz + vec3<f32>(33.33));
    return fract((q2.x + q2.y) * q2.z);
}

fn ghost_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let n000 = ghost_hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = ghost_hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = ghost_hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = ghost_hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = ghost_hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = ghost_hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = ghost_hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = ghost_hash3(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    return mix(mix(nx00, nx10, u.y), mix(nx01, nx11, u.y), u.z);
}

fn ghost_fbm3(p: vec3<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.54;
    var q = p;
    for (var o = 0; o < 3; o = o + 1) {
        sum += ghost_noise3(q) * amp;
        q = q * 2.08 + vec3<f32>(17.3, -9.1, 23.7);
        amp *= 0.48;
    }
    return sum;
}

// =============================================================================
// Mode 6C (`water2.x == 6.0 && crystal.x in [-1.5..-0.5)`) — Knaaren Shadow
// Spirit True 3D Volumetric Raymarched Ghostly Trail (Stage 3 `ALPHA_BLENDING`,
// `depth_write = false`, `cull = true` on closed convex bounding sphere!)
// ZERO 2D cards, ZERO polygon seams, true 3D volume from EVERY camera angle!
// =============================================================================
fn shade_ghost_volumetric_trail(in: VertexOut, view: vec3<f32>, dist: f32, n_w: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let screen_uv = in.clip.xy * pass_data.screen.zw;

    // Exact, seam-free, scale-invariant reconstruction of the bounding sphere's orthonormal
    // local 3D frame `(x_w, y_w, z_w)` from unit-sphere coordinates `uv0 = (d.x, d.y)` + `n_w`!
    let e1 = dpdx(in.world);
    let e2 = dpdy(in.world);
    let du = vec2<f32>(dpdx(in.uv0.x), dpdy(in.uv0.x));
    let dv = vec2<f32>(dpdx(in.uv0.y), dpdy(in.uv0.y));
    let n_c = cross(e1, e2);
    let denom = dot(n_c, n_w);
    if (abs(denom) < 1e-9) {
        discard;
    }
    let inv_den = 1.0 / denom;
    let c2 = cross(e2, n_w);
    let c1 = cross(n_w, e1);
    let grad_u = (c2 * du.x + c1 * du.y) * inv_den;
    let grad_v = (c2 * dv.x + c1 * dv.y) * inv_den;
    let u = clamp(in.uv0.x, -1.0, 1.0);
    let v = clamp(in.uv0.y, -1.0, 1.0);
    let g_sum = dot(grad_u, grad_u) + dot(grad_v, grad_v);
    let r_eff = sqrt(clamp((2.0 - u * u - v * v) / max(g_sum, 1e-7), 0.10, 16.0));

    let x_raw = grad_u * r_eff + n_w * u;
    let y_raw = grad_v * r_eff + n_w * v;
    let x_w = normalize(x_raw);
    let y_w = normalize(y_raw - x_w * dot(y_raw, x_w));
    let z_w = normalize(cross(x_w, y_w));

    // Exact local unit-sphere entry coordinate `ro` and ray direction `rd` entering the volume
    let ro = vec3<f32>(dot(n_w, x_w), dot(n_w, y_w), dot(n_w, z_w));
    let ray_w = -view;
    let rd = normalize(vec3<f32>(dot(ray_w, x_w), dot(ray_w, y_w), dot(ray_w, z_w)));
    let t_exit = max(-2.0 * dot(ro, rd), 0.0);
    if (t_exit <= 0.005) {
        discard;
    }

    // 16-step jittered 3D volumetric raymarch through animated turbulent FBM ectoplasmic wisps!
    let ign = fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
    let n_steps = 16;
    let dt = t_exit / f32(n_steps);

    var trans = 1.0;
    var accum_rgb = vec3<f32>(0.0);
    var refr_acc = vec2<f32>(0.0);

    let col_gold = vec3<f32>(1.08, 0.82, 0.36);
    let col_cyan = vec3<f32>(0.24, 0.92, 1.28);
    let col_violet = vec3<f32>(0.64, 0.34, 1.26);

    for (var si = 0; si < n_steps; si = si + 1) {
        let step_t = (f32(si) + ign) * dt;
        let q = ro + rd * step_t;
        let r_sph = length(q);
        // Smooth 3D spherical volume boundary guard -> density GUARANTEED 0.0 well inside sphere!
        let sph_guard = smoothstep(0.98, 0.74, r_sph);
        if (sph_guard <= 0.001) {
            continue;
        }

        // Axial trail coordinate `s`: 0 = emerging out of spirit's back (-Y), 1 = wispy trailing tip (+Y)
        let s = clamp((q.y + 0.88) / 1.76, 0.0, 1.0);
        let axial_env = smoothstep(0.0, 0.16, s) * pow(1.0 - smoothstep(0.32, 0.97, s), 1.25);

        // Undulating 3D ghostly plume spine curving organically in X and drooping gently in Z
        let cx = sin(s * 5.6 - t * 3.1) * 0.16 * s;
        let cz = -0.16 * s * s + cos(s * 4.4 - t * 2.6) * 0.10 * s;
        let rad_profile = mix(0.56, 0.30, pow(s, 0.80));
        let d_perp = length(vec2<f32>(q.x - cx, (q.z - cz) * 0.85)) / max(rad_profile, 0.08);
        let radial_env = pow(clamp(1.0 - d_perp, 0.0, 1.0), 1.35);

        // High-contrast 3D curl-warped turbulent ectoplasmic wisps & swirling tendrils scrolling backward!
        let flow_p = vec3<f32>(q.x * 3.2, q.y * 2.4 - t * 2.1, q.z * 3.0);
        let w1 = ghost_fbm3(flow_p);
        let warp = vec3<f32>(w1 - 0.5, sin(s * 6.5 - t * 3.4) * 0.28, ghost_fbm3(flow_p + vec3<f32>(7.1, 3.3, 11.9)) - 0.5);
        let w2 = ghost_fbm3(flow_p * 1.95 + warp * 1.65 - vec3<f32>(0.0, t * 1.55, 0.0));
        let wisp = pow(smoothstep(0.30, 0.78, w1 * 0.45 + w2 * 0.55), 1.25);

        let dens = sph_guard * axial_env * radial_env * (0.14 + 1.45 * wisp);
        if (dens > 0.002) {
            // Sculptural spectral vapor scatter: warm tarnished-gold near back -> eerie ghostly cyan & amethyst curls!
            let irid = bubble_iridescence(440.0 + s * 340.0 + w2 * 260.0 - t * 75.0);
            let tail_col = mix(col_cyan, mix(col_violet, irid * 1.15, 0.44), smoothstep(0.38, 0.92, s));
            let scatter_col = mix(col_gold, tail_col, smoothstep(0.08, 0.52, s));
            let core_boost = 0.58 + 0.95 * radial_env * wisp;
            let step_alpha = 1.0 - exp(-dens * dt * 2.60);
            accum_rgb += scatter_col * (core_boost * step_alpha * trans * 1.18);
            refr_acc += vec2<f32>(warp.x, warp.z) * (step_alpha * trans);
            trans *= (1.0 - step_alpha);
            if (trans < 0.03) {
                break;
            }
        }
    }

    let opacity = clamp(1.0 - trans, 0.0, 0.90);
    if (opacity <= 0.003) {
        discard;
    }
    // Subtle volumetric refraction & chromatic prism dispersion through the thick ectoplasm core!
    let dist_scale = clamp(0.085 / clamp(dist * 0.09, 0.40, 3.6), 0.005, 0.042);
    let r_off = refr_acc * (dist_scale * 0.95);
    let disp = clamp(material.crystal.y, 0.25, 1.0) * 0.55;
    let refr_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + r_off * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + r_off, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, clamp(screen_uv + r_off * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b,
    );

    let out_alpha = clamp(opacity, 0.0, 0.94);
    let fogged_accum = mix(accum_rgb, fog_tint(in.world) * out_alpha, fog_amount(in.world) * 0.35);
    let premul_rgb = refr_bg * vec3<f32>(0.90, 0.97, 1.06) * (out_alpha * 0.72) + fogged_accum;
    let out_rgb = max(premul_rgb / max(out_alpha, 1e-4), vec3<f32>(0.0));
    return vec4<f32>(out_rgb, out_alpha);
}

// =============================================================================
// Mode 2E (`water2.x == 2.0 && crystal.y in [-6.25..-5.5)`) — Reflux Boss
// 3D Volumetric Solar-Magma Fireball Core (`Tower_40` `YAM_mRefluxProj`,
// Stage 1 non-glass pass, `depth_write = true`, `cull = true`):
// Churning domain-warped 3D molten magma orb with dark volcanic basalt crust
// islands, incandescent orange-gold magma fissures, and bounded HDR solar glow!
// =============================================================================
fn shade_reflux_fireball_core(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let om = 1.0 - ndv;

    // Seamless pole-free 3D coordinate rotating organically over the sphere surface
    let spin_a = t * 0.85;
    let cs = cos(spin_a);
    let sn = sin(spin_a);
    let n_rot = vec3<f32>(
        n_smooth.x * cs - n_smooth.y * sn,
        n_smooth.x * sn + n_smooth.y * cs,
        n_smooth.z,
    );
    let seed_p = n_rot * 2.45 + in.world * 0.35;

    // Two-stage domain-warped 3D turbulent magma convection
    let f1 = ghost_fbm3(seed_p + vec3<f32>(0.0, 0.0, -t * 1.15));
    let warp = vec3<f32>(
        f1 - 0.5,
        ghost_fbm3(seed_p + vec3<f32>(5.3, -2.7, 8.1) + vec3<f32>(t * 0.65, 0.0, -t * 0.90)) - 0.5,
        ghost_fbm3(seed_p + vec3<f32>(-4.1, 7.2, 3.4) + vec3<f32>(0.0, t * 0.72, -t * 1.05)) - 0.5,
    );
    let f2 = ghost_fbm3(seed_p * 1.85 + warp * 1.95 + vec3<f32>(0.0, 0.0, -t * 1.60));
    let f3 = ghost_fbm3(seed_p * 3.60 - warp * 1.35 + vec3<f32>(t * 0.90, -t * 0.75, -t * 2.10));

    // Cooled dark volcanic basalt plates vs blazing glowing magma fissures
    let ridge = 1.0 - abs(f2 * 2.0 - 1.0);
    let crack_vein = pow(clamp(ridge, 0.0, 1.0), 2.8);
    let fine_crack = pow(clamp(1.0 - abs(f3 * 2.0 - 1.0), 0.0, 1.0), 3.4) * 0.55;
    let magma_heat = clamp(crack_vein * 0.88 + fine_crack * 0.46 + smoothstep(0.42, 0.82, f1) * 0.48, 0.0, 1.25);
    let crust_mask = smoothstep(0.54, 0.24, magma_heat);
    let pulse = 0.90 + 0.10 * sin(t * 7.5 + f1 * 5.2);

    // Sculptural 3D lighting on dark volcanic crust islands (never a flat dead black patch!)
    let key_dir = normalize(view + pass_data.view_up.xyz * 0.48 + pass_data.view_right.xyz * 0.36);
    let h_key = normalize(key_dir + view);
    let crust_spec = pow(max(dot(n_smooth, h_key), 0.0), 42.0) * 0.45 * crust_mask;
    let crust_col = vec3<f32>(0.11, 0.032, 0.014) + vec3<f32>(0.42, 0.12, 0.03) * (pow(om, 1.75) * 0.55 + crust_spec);

    // Rich volcanic magma spectrum: crimson lava -> blazing orange -> solar gold -> white-gold veins
    let col_red = vec3<f32>(0.98, 0.14, 0.02);
    let col_orange = vec3<f32>(1.42, 0.48, 0.05);
    let col_gold = vec3<f32>(1.65, 1.08, 0.24);
    let col_hot = vec3<f32>(1.78, 1.48, 0.88);

    var magma_col = mix(col_red, col_orange, smoothstep(0.18, 0.54, magma_heat));
    magma_col = mix(magma_col, col_gold, smoothstep(0.50, 0.86, magma_heat));
    magma_col = mix(magma_col, col_hot, smoothstep(0.84, 1.18, magma_heat) * (0.45 + 0.55 * ndv));

    // Incandescent limb-brightening solar plasma corona rim framing the molten core
    let limb_glow = mix(col_orange, col_gold, 0.45 + 0.35 * f3) * (pow(om, 1.95) * (0.72 + 0.36 * f1));
    let raw_rgb = (mix(magma_col, crust_col, crust_mask * 0.78) * pulse + limb_glow)
                * clamp(1.0 - smoothstep(140.0, 260.0, dist) * 0.25, 0.75, 1.0);
    // Strict HDR soft-knee cap: vivid blazing molten magma without ever blowing out to flat white!
    var rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.42), vec3<f32>(0.0)) * 0.62);
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * 0.28);
    return vec4<f32>(rgb, 1.0);
}

// =============================================================================
// Mode 6D (`water2.x == 6.0 && crystal.x < -2.5`) / Mode 2F (`crystal.y < -6.25`) —
// Reflux Boss Fireball Translucent Optical Heat-Refraction & Golden-Ember Solar
// Corona Shell (Stage 3 `ALPHA_BLENDING`, `depth_write = false`, `cull = true`):
// Refracts the Stage-1 molten magma core & Tower_40 backdrop with shimmering
// convective thermal waves + golden-amber solar prominence halo fading to exact 0!
// =============================================================================
fn shade_reflux_fireball_corona(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let ndv = clamp(dot(n_smooth, view), 0.0, 1.0);
    let om = 1.0 - ndv;

    // Smooth radial outer-boundary fade: GUARANTEED 0.0 at sphere silhouette (zero hard edge!)
    let edge_fade = smoothstep(0.02, 0.34, ndv);
    if (edge_fade <= 0.003) {
        discard;
    }

    // Convective rising 3D thermal turbulence & licking solar prominence streamers
    let flow_p = in.world * 1.45 + n_smooth * 1.35 + vec3<f32>(0.0, 0.0, -t * 3.1);
    let h1 = ghost_fbm3(flow_p);
    let h2 = ghost_fbm3(flow_p * 1.95 + vec3<f32>(h1 * 1.4, -h1 * 1.2, -t * 2.4));
    let swirl_prom = pow(clamp(smoothstep(0.28, 0.84, h1 * 0.45 + h2 * 0.55), 0.0, 1.0), 1.45);

    // Peak corona ring sits right around the inner magma core's limb (`ndv ~ 0.30..0.72`),
    // staying crystal-translucent over the center (`ndv -> 1.0`) so crust cracks read sharply!
    let corona_ring = edge_fade * smoothstep(0.98, 0.42, ndv);
    let center_shimmer = smoothstep(0.32, 0.92, ndv) * 0.24;
    let heat_env = clamp((corona_ring * (0.65 + 0.55 * h1) + center_shimmer * (0.55 + 0.45 * h2)) * edge_fade, 0.0, 1.0);

    // Screen-space convective thermal refraction + subtle fiery RGB chromatic dispersion
    let refr_dir = refract(-view, n_smooth, 1.0 / 1.18);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let turb_vec = vec2<f32>(h1 - 0.5, h2 - 0.5) * 0.014;
    let dist_scale = clamp(0.095 / clamp(dist * 0.09, 0.38, 3.8), 0.005, 0.048);
    let offset = (bend_screen * dist_scale * (0.45 + 0.85 * om) + turb_vec) * heat_env;
    let raw_disp = select(material.crystal.z, material.crystal.y, material.water2.x >= 5.5);
    let disp = clamp(raw_disp, 0.20, 0.65) * (0.28 + 0.42 * corona_ring);

    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refr_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Golden-ember solar corona halo & hot drifting ember flecks around the fireball limb
    let ember_col = vec3<f32>(1.42, 0.46, 0.06);
    let gold_col = vec3<f32>(1.65, 1.06, 0.28);
    let spark_fleck = smoothstep(0.66, 0.88, h2) * smoothstep(0.54, 0.80, h1) * corona_ring;
    let corona_energy = clamp(corona_ring * (0.22 + 0.78 * swirl_prom) + spark_fleck * 0.65 + center_shimmer * 0.14, 0.0, 1.15);
    let raw_corona = mix(ember_col, gold_col, clamp(swirl_prom * 0.75 + spark_fleck * 0.50, 0.0, 1.0)) * (corona_energy * 0.78);
    let corona_rgb = raw_corona / (vec3<f32>(1.0) + max(raw_corona - vec3<f32>(1.15), vec3<f32>(0.0)) * 0.65);

    let refr_w = clamp(heat_env * 0.68, 0.0, 0.78);
    let glow_a = clamp(corona_energy * 0.34, 0.0, 0.48);
    let out_alpha = clamp(max(refr_w, glow_a), 0.0, 0.86);
    if (out_alpha <= 0.004) {
        discard;
    }

    let fogged_corona = mix(corona_rgb, fog_tint(in.world) * glow_a, fog_amount(in.world) * 0.28);
    let premul_rgb = refr_bg * vec3<f32>(1.04, 0.99, 0.94) * out_alpha + fogged_corona;
    let out_rgb = clamp(premul_rgb / max(out_alpha, 1e-4), vec3<f32>(0.0), vec3<f32>(2.4));
    return vec4<f32>(out_rgb, out_alpha);
}

// Analytical C2-continuous quintic 3D value noise + exact spatial gradient `(val, dN/dx, dN/dy, dN/dz)`
// for silky curl-free convective thermal refraction with zero lattice cell seams.
fn haze_noise3_grad(p: vec3<f32>) -> vec4<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);

    let a = ghost_hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let b = ghost_hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let c = ghost_hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let d = ghost_hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let e = ghost_hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let f1 = ghost_hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let g = ghost_hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let h = ghost_hash3(i + vec3<f32>(1.0, 1.0, 1.0));

    let k0 = a;
    let k1 = b - a;
    let k2 = c - a;
    let k3 = e - a;
    let k4 = a - b - c + d;
    let k5 = a - c - e + g;
    let k6 = a - b - e + f1;
    let k7 = -a + b + c - d + e - f1 - g + h;

    let val = k0 + k1 * u.x + k2 * u.y + k3 * u.z
            + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x
            + k7 * u.x * u.y * u.z;
    let grad = du * vec3<f32>(
        k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z,
        k2 + k5 * u.z + k4 * u.x + k7 * u.z * u.x,
        k3 + k6 * u.x + k5 * u.y + k7 * u.x * u.y,
    );
    return vec4<f32>(val, grad.x, grad.y, grad.z);
}

// =============================================================================
// Mode 8 (`material.water2.x >= 7.5`) — Physical Optical Heat Haze
// Pure Schlieren convective air-index refraction reading `scene_bg` (Stage 3
// `level heat haze` after `level blended`, `depth_write = false`, `ALPHA_BLENDING`).
// ZERO visible polygon borders, ZERO milky fog wash, 100% seamless feathered
// boundaries and invisible multi-curtain / multi-puff overlaps from every angle!
//   - `crystal.x` = peak UV refraction strength (`0.004..0.0095`)
//   - `crystal.y` = convective rise / exhaust flow speed
//   - `crystal.z` = 3D spatial turbulence wave frequency
//   - `crystal.w` = mode: `0` = lava curtain/canopy, `1` = nozzle plume cone,
//                         `2` = soft radial fire-jet puff
//   - `water2.y`  = subtle warm mirage crest sheen (`0..1`, capped <= 0.025 RGB)
// =============================================================================
fn shade_heat_haze(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let screen_uv = in.clip.xy * pass_data.screen.zw;

    let mode = material.crystal.w;
    let near_fade = select(smoothstep(0.28, 1.05, dist), smoothstep(0.16, 0.50, dist), mode >= 0.5);
    let far_fade = 1.0 - smoothstep(42.0, 118.0, dist);
    let dist_gate = near_fade * far_fade;
    if (dist_gate <= 0.002) {
        discard;
    }

    let ndv_abs = abs(dot(n_smooth, view));
    var envelope = 0.0;

    if (mode < 0.5) {
        // Mode 0: Rising lava curtains & horizontal overhead convective canopies.
        // Smooth horizontal edge feather + bottom/top convective plume decay +
        // oblique grazing fade so intersecting curtains NEVER pop or show seams!
        let u_fade = smoothstep(0.0, 0.22, in.uv0.x) * smoothstep(1.0, 0.78, in.uv0.x);
        let is_horizontal = abs(n_smooth.z) > 0.75;
        let v_fade = select(
            smoothstep(0.0, 0.12, in.uv0.y) * pow(1.0 - smoothstep(0.32, 1.0, in.uv0.y), 1.45),
            smoothstep(0.0, 0.24, in.uv0.y) * smoothstep(1.0, 0.76, in.uv0.y),
            is_horizontal,
        );
        let grazing = smoothstep(0.08, 0.40, ndv_abs);
        let alpha_mod = clamp(in.color.a, 0.0, 1.5);
        envelope = u_fade * v_fade * grazing * alpha_mod;
    } else if (mode < 1.5) {
        // Mode 1: Closed 3D aerodynamic Shock Rocket exhaust plume sheath.
        // `uv0.y = 0` at exhaust nozzle exit -> `1` at trailing tip; front-face
        // silhouette fade (`ndv -> 0` along the entire 360-deg boundary) guarantees
        // zero hard cone edges from side, 3/4, AND direct chase-cam angles!
        let ax = clamp(in.uv0.y, 0.0, 1.0);
        let axial_env = smoothstep(0.0, 0.12, ax) * pow(1.0 - smoothstep(0.16, 0.98, ax), 1.45);
        let sil_env = pow(smoothstep(0.03, 0.42, clamp(dot(n_smooth, view), 0.0, 1.0)), 1.15);
        let alpha_mod = clamp(in.color.a, 0.0, 1.6);
        envelope = axial_env * sil_env * alpha_mod;
    } else {
        // Mode 2: Soft radial billboard puff for directional fire jets (`ago_steamfire`).
        let d_rad = length(in.uv0 * 2.0 - vec2<f32>(1.0));
        let radial_env = pow(smoothstep(1.0, 0.16, d_rad), 1.55);
        let alpha_mod = clamp(in.color.a, 0.0, 1.5);
        envelope = radial_env * alpha_mod;
    }

    let weight = envelope * dist_gate;
    if (weight <= 0.004) {
        discard;
    }

    let strength = max(material.crystal.x, 0.0);
    let rise_speed = max(material.crystal.y, 0.25);
    let wave_freq = max(material.crystal.z, 0.25);

    // Two-octave rising 3D convective turbulent air-density gradient (`nabla n`):
    // - Modes 0 & 2 stretch vertically along world +Z so buoyant plumes rise organically.
    // - Mode 1 combines fast axial nozzle exhaust streaming (`uv0.y`) with gentle upward
    //   buoyant world +Z thermal curl (looks alive both while idling docked AND flying!).
    var p1: vec3<f32>;
    var p2: vec3<f32>;
    if (mode >= 0.5 && mode < 1.5) {
        let ax_flow = in.uv0.y * 4.4 - t * rise_speed;
        let swirl_u = sin(in.uv0.x * 6.2831853 + ax_flow * 0.55) * 0.35;
        p1 = vec3<f32>(
            in.world.x * wave_freq + swirl_u,
            in.world.y * wave_freq + ax_flow * 0.72,
            in.world.z * wave_freq - t * rise_speed * 0.48,
        );
        p2 = vec3<f32>(
            in.world.x * (wave_freq * 2.15) + 11.7 - swirl_u,
            in.world.y * (wave_freq * 2.15) + ax_flow * 1.48 - 5.3,
            in.world.z * (wave_freq * 2.15) - t * rise_speed * 0.92 + 7.1,
        );
    } else {
        let phase_off = select(vec2<f32>(0.0), in.uv1 * 7.3, mode >= 1.5);
        let meander = sin(in.world.z * (wave_freq * 0.55) - t * rise_speed * 0.65) * 0.28;
        p1 = vec3<f32>(
            in.world.x * wave_freq + meander + phase_off.x,
            in.world.y * wave_freq - meander * 0.8 + phase_off.y,
            in.world.z * (wave_freq * 0.62) - t * rise_speed,
        );
        p2 = vec3<f32>(
            in.world.x * (wave_freq * 2.08) + 13.4 - meander,
            in.world.y * (wave_freq * 2.08) - 8.9 + meander,
            in.world.z * (wave_freq * 1.38) - t * (rise_speed * 1.65) + 4.7,
        );
    }

    let n1 = haze_noise3_grad(p1);
    let n2 = haze_noise3_grad(p2);
    // Smooth analytical curl-like air refractive-index gradient
    let g3 = n1.yzw * 0.66 + n2.yzw * 0.40;
    let refr_screen = vec2<f32>(
        dot(g3, pass_data.view_right.xyz),
        -dot(g3, pass_data.view_up.xyz),
    );

    // Distance-attenuated optical UV deflection (crisp close-up, restrained at distance)
    let dist_atten = clamp(6.5 / max(dist, 2.2), 0.28, 1.35);
    let raw_offset = refr_screen * (strength * weight * dist_atten);
    let max_off = strength * 1.55;
    let off_len = length(raw_offset);
    let offset = select(raw_offset, raw_offset * (max_off / max(off_len, 1e-6)), off_len > max_off);

    // Ultra-subtle chromatic dispersion (~8% R/B split only along strong wave crests)
    let crest_mag = clamp(length(g3), 0.0, 1.6);
    let disp = 0.08 * crest_mag;
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Ultra-subtle warm mirage highlight strictly on thermal wave crests (<= 0.025 RGB,
    // keeping the image >98% pure refracted background with zero opaque color wash!)
    let crest = smoothstep(0.45, 1.35, crest_mag) * weight;
    let warmth = clamp(material.water2.y, 0.0, 1.0);
    let mirage_sheen = vec3<f32>(1.0, 0.64, 0.26) * (crest * warmth * 0.024);
    let blend_alpha = smoothstep(0.0, 0.30, weight);
    return vec4<f32>(refracted_bg + mirage_sheen, blend_alpha);
}

// =============================================================================
// Mode 9 (`material.water2.x >= 8.5`) — Volumetric 3D Vortex Cyclone
// Rayman 3's green Vortex powerup tornado (`LaunchAGO(10022)`), rendered in the
// Stage 3 `ALPHA_BLENDING` + `depth_write = false` + `scene_bg` pass:
//   - Submode 0 (`in.liquid.w > 0.0`): 16-step jittered 3D volumetric raymarch
//     through a swaying, tapered, hollow-eyed emerald-teal cyclone with seam-free
//     helical 3D turbulent wind clouds, razor spiral pressure bands, glowing
//     mint-white low-pressure eye core, backlit turquoise rim scatter, AND
//     tangential cyclonic optical refraction of `scene_bg` with emerald fringe!
//   - Submode 1 (`in.liquid.w < -0.5 && >= -1.5`): 3 intertwining 3D helical
//     aerodynamic slipstream wind ribbons spiraling upward around the funnel.
//   - Submode 2 (`in.liquid.w < -1.5`): Orbiting motion-streaked glowing wind
//     flecks / air-energy sparks whipping upward around the cyclone.
//
// `material.crystal`: x=refract_strength, y=density, z=spin_speed, w=glow
// =============================================================================
const VORTEX_H_OVER_S: f32 = 2.15;

// Shared analytically with `render/vortex_fx.rs`: helical S-curve centerline sway
// in scale-normalized local XY coordinates as a function of `h in [0..1]` and `t_sync`.
fn vortex_spine(h: f32, t_sync: f32) -> vec2<f32> {
    let whip = h * (0.48 + 0.52 * h);
    let a1 = h * 4.4 - t_sync * 6.8;
    let a2 = h * 2.5 + t_sync * 3.9 + 1.37;
    return vec2<f32>(
        (cos(a1) * 0.105 + sin(a2) * 0.048) * whip,
        (sin(a1) * 0.105 + cos(a2) * 0.048) * whip,
    );
}

// Shared analytically with `render/vortex_fx.rs`: tapered cyclone funnel radius
// (tight spinning bottom tip flaring smoothly upward into a churning anvil crown).
fn vortex_radius(h: f32) -> f32 {
    let hc = clamp(h, 0.0, 1.0);
    let flare = pow(hc, 1.36);
    let anvil = smoothstep(0.56, 0.90, hc) * 0.28;
    let base_pinch = 0.42 + 0.58 * smoothstep(0.0, 0.12, hc);
    let top_tuck = 1.0 - smoothstep(0.84, 1.0, hc) * 0.22;
    return (0.16 + 1.02 * flare + anvil) * base_pinch * top_tuck;
}

fn shade_vortex_tornado(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t_sync = in.uv0.x;
    let alive_int = clamp(in.uv0.y, 0.0, 1.0);
    let refract_strength = clamp(material.crystal.x, 0.0, 0.06);
    let density_mul = max(material.crystal.y, 0.2);
    let spin_mul = max(material.crystal.z, 0.2);
    let glow_mul = max(material.crystal.w, 0.2);

    let near_fade = smoothstep(0.18, 0.62, dist);
    let far_fade = 1.0 - smoothstep(75.0, 150.0, dist);
    let vis_gate = alive_int * near_fade * far_fade;
    if (vis_gate <= 0.003) {
        discard;
    }

    // -------------------------------------------------------------------------
    // Submode 2: Orbiting glowing wind-leaf / air-energy sparks (`in.liquid.w < -1.5`)
    // -------------------------------------------------------------------------
    if (in.liquid.w < -1.5) {
        let qu = in.liquid.x;
        let qv = in.liquid.y;
        let r2 = qu * qu + qv * qv * 3.4;
        let edge = 1.0 - smoothstep(0.58, 1.0, max(abs(qu), abs(qv)));
        let mask = exp(-r2 * 4.8) * edge;
        let twinkle = 0.68 + 0.32 * sin(t_sync * 18.0 * spin_mul + in.uv1.x * 37.7);
        let alpha = clamp(mask * vis_gate * twinkle * 0.88, 0.0, 0.90);
        if (alpha <= 0.005) {
            discard;
        }
        let core = exp(-r2 * 12.0);
        let col = mix(vec3<f32>(0.14, 0.88, 0.38), vec3<f32>(1.05, 1.52, 1.06), core) * glow_mul;
        let rgb = mix(col, fog_tint(in.world), fog_amount(in.world) * 0.35);
        return vec4<f32>(rgb, alpha);
    }

    // -------------------------------------------------------------------------
    // Submode 1: 3D Helical Aerodynamic Slipstream Wind Ribbons (`in.liquid.w < -0.5`)
    // -------------------------------------------------------------------------
    if (in.liquid.w < -0.5) {
        let u_along = clamp(in.liquid.x, 0.0, 1.0);
        let v_across = clamp(in.liquid.y, 0.0, 1.0);
        let h_rib = clamp(in.liquid.z, 0.0, 1.0);
        let rib_phase = in.uv1.x * 6.2831853;

        let across = abs(v_across * 2.0 - 1.0);
        let end_taper = smoothstep(0.0, 0.24, u_along) * smoothstep(1.0, 0.72, u_along);
        // Silky gossamer ribbon edge (no hard wireframe line!)
        let edge_soft = pow(max(1.0 - across, 0.0), 1.85);
        let core_streak = exp(-across * across * 7.5);

        let wave1 = 0.5 + 0.5 * sin(u_along * 18.0 - t_sync * 22.0 * spin_mul + rib_phase);
        let wave2 = 0.5 + 0.5 * sin(u_along * 35.0 - t_sync * 36.0 * spin_mul - rib_phase * 1.7);
        let gust = smoothstep(0.14, 0.90, wave1 * 0.62 + wave2 * 0.38);

        let ndv_r = abs(dot(n_smooth, view));
        let view_soft = smoothstep(0.04, 0.26, ndv_r);
        let alpha = clamp(end_taper * edge_soft * (0.16 + 0.84 * gust) * (0.42 + 0.58 * view_soft) * vis_gate * 0.44, 0.0, 0.66);
        if (alpha <= 0.004) {
            discard;
        }

        let emerald = vec3<f32>(0.10, 0.74, 0.32);
        let lime_mint = vec3<f32>(0.44, 1.14, 0.64);
        let hot_core = vec3<f32>(0.96, 1.48, 1.06);
        var rgb = mix(emerald, lime_mint, clamp(h_rib * 0.40 + wave1 * 0.60, 0.0, 1.0));
        rgb = mix(rgb, hot_core, core_streak * (0.38 + 0.36 * wave2)) * glow_mul;
        rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world) * 0.40);
        return vec4<f32>(rgb, alpha);
    }

    // -------------------------------------------------------------------------
    // Submode 0: 28-Step 3D Volumetric Raymarched Cyclone Funnel (`in.liquid.w > 0`)
    // Reconstruct exact orthonormal local frame `(bx, by, bz)` analytically from
    // `in.uv1 = (bz.x, bz.y)` (zero `dpdx`/`dpdy`, zero seam or quad-edge noise!).
    // -------------------------------------------------------------------------
    let bz_xy = clamp(in.uv1, vec2<f32>(-0.55), vec2<f32>(0.55));
    let bz_z = sqrt(max(1.0 - dot(bz_xy, bz_xy), 0.25));
    let bz = vec3<f32>(bz_xy.x, bz_xy.y, bz_z);
    let bx = normalize(vec3<f32>(bz.z, 0.0, -bz.x));
    let by = cross(bz, bx);

    // Local scale-normalized ray entry point `ro` and unit ray direction `rd`
    let ro = vec3<f32>(in.liquid.x, in.liquid.y, clamp(in.liquid.z, 0.0, 1.0) * VORTEX_H_OVER_S);
    let ray_w = -view;
    let rd = normalize(vec3<f32>(dot(ray_w, bx), dot(ray_w, by), dot(ray_w, bz)));

    // Tight, always-finite analytical exit distance `t_exit` against height slab
    // `[0, VORTEX_H_OVER_S]` and a height-adapted bounding cylinder (positive semidefinite).
    var t_z_max = 4.4;
    if (rd.z > 1e-4) {
        t_z_max = (VORTEX_H_OVER_S - ro.z) / rd.z;
    } else if (rd.z < -1e-4) {
        t_z_max = -ro.z / rd.z;
    }
    let h_entry = clamp(in.liquid.z, 0.0, 1.0);
    let r_cyl = max(
        clamp(vortex_radius(h_entry) * 1.48 + 0.44 + max(rd.z, 0.0) * 1.25, 0.92, 2.45),
        length(ro.xy) + 0.05,
    );
    var t_cyl_max = 4.4;
    let a_xy = dot(rd.xy, rd.xy);
    if (a_xy > 1e-5) {
        let b_xy = dot(ro.xy, rd.xy);
        let c_xy = dot(ro.xy, ro.xy) - r_cyl * r_cyl;
        let disc = max(b_xy * b_xy - a_xy * c_xy, 0.0);
        t_cyl_max = (-b_xy + sqrt(disc)) / a_xy;
    }
    let t_exit = clamp(min(t_z_max, t_cyl_max), 0.0, 4.20);
    if (t_exit <= 0.01) {
        discard;
    }

    // Subtle sub-step phase offset (`0.25 + 0.50 * ign`) + 28 steps = buttery-smooth volumetric
    // clouds with zero visible checkerboard dithering stipple!
    let ign = fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
    const N_STEPS: i32 = 28;
    let dt = t_exit / f32(N_STEPS);

    let ndv_front = clamp(dot(n_smooth, view), 0.0, 1.0);
    let om = 1.0 - ndv_front;
    let spin_t = t_sync * spin_mul;

    // Directional sky/key highlight vector in local funnel coordinates for sculptural 3D cloud folds
    let sun_w = normalize(vec3<f32>(0.38, -0.28, 0.88));
    let sun_local = normalize(vec3<f32>(dot(sun_w, bx), dot(sun_w, by), dot(sun_w, bz)));
    let sun_xy = normalize(sun_local.xy + vec2<f32>(1e-4, 0.0));

    // Rich Rayman 3 Vortex emerald-green palette: deep storm-pine shadows, vibrant emerald body,
    // luminous sunlit chartreuse-mint cloud crests, and a glowing magic core!
    let col_deep_shadow = vec3<f32>(0.016, 0.115, 0.068);
    let col_emerald     = vec3<f32>(0.062, 0.620, 0.255);
    let col_lime_crest  = vec3<f32>(0.340, 1.080, 0.460);
    let col_wind_streak = vec3<f32>(0.840, 1.460, 0.960);
    let col_core        = vec3<f32>(1.120, 1.720, 1.180);

    var trans = 1.0;
    var optical_acc = 0.0;
    var accum_rgb = vec3<f32>(0.0);
    var refr_vec_w = vec3<f32>(0.0);
    var air_depth = 0.0;

    for (var si = 0; si < N_STEPS; si = si + 1) {
        let step_t = (f32(si) + 0.43 + 0.14 * ign) * dt;
        let q = ro + rd * step_t;
        let h = q.z / VORTEX_H_OVER_S;
        // Fade cleanly to zero WELL before both bounding-shell dome caps (h < 0.045, h > 0.91)
        if (h <= 0.04 || h >= 0.91) {
            continue;
        }
        let v_env = smoothstep(0.05, 0.18, h) * smoothstep(0.90, 0.66, h);
        if (v_env <= 0.002) {
            continue;
        }

        let c_xy = vortex_spine(h, t_sync);
        let d_xy = q.xy - c_xy;
        let rad = length(d_xy);
        let r_max = vortex_radius(h);
        let rn = rad / max(r_max, 0.08);
        if (rn >= 1.32) {
            continue;
        }

        // Seam-free 3D helical rotation around the spine (zero atan2 branch cut!)
        let phi = h * 8.4 - spin_t * 12.2;
        let sp = sin(phi);
        let cp = cos(phi);
        let rxy = vec2<f32>(d_xy.x * cp - d_xy.y * sp, d_xy.x * sp + d_xy.y * cp);
        let r_norm_xy = rxy / max(r_max, 0.18);
        let q_cyl = rxy * 0.52 + r_norm_xy * 0.48;

        // 2-octave domain-warped 3D quintic gradient noise rising rapidly up the funnel
        let p1 = vec3<f32>(q_cyl.x * 2.05, q_cyl.y * 2.05, h * 3.6 - spin_t * 6.6);
        let n1 = haze_noise3_grad(p1);
        let p2 = vec3<f32>(
            q_cyl.x * 4.4 + n1.y * 0.62,
            q_cyl.y * 4.4 + n1.z * 0.62,
            h * 7.4 - spin_t * 12.0 + n1.w * 0.48,
        );
        let n2 = haze_noise3_grad(p2);
        let turb = n1.x * 0.58 + n2.x * 0.42;

        // Integer-harmonic periodic spiral wind-shear compression bands (100% seam-free!)
        let theta = atan2(d_xy.y, d_xy.x);
        let b2 = 0.5 + 0.5 * cos(2.0 * theta + h * 11.5 - spin_t * 17.5 + n1.x * 2.6);
        let b3 = 0.5 + 0.5 * cos(3.0 * theta + h * 17.0 - spin_t * 24.0 - n2.x * 2.4);
        let spiral_bands = pow(b2, 1.9) * 0.66 + pow(b3, 2.5) * 0.48;

        // Accumulate cyclonic tangential optical airflow refraction (extends softly into clear air skirt)
        let air_env = v_env * (1.0 - smoothstep(0.42, 1.26, rn));
        let tang_2d = select(vec2<f32>(0.0, 1.0), vec2<f32>(-d_xy.y, d_xy.x) / rad, rad > 1e-4);
        let tang_w = bx * tang_2d.x + by * tang_2d.y + bz * 0.36;
        let flow_turb_w = bx * n1.y + by * n1.z + bz * n1.w;
        refr_vec_w += (tang_w * 0.90 + flow_turb_w * 0.48) * (air_env * (0.45 + 0.95 * spiral_bands) * dt * trans);
        air_depth += air_env * dt * 1.25;

        // Noise-warped organic outer edge: billowing swirling wind wisps bulge outward while gaps stay
        // see-through — zero geometric cone silhouette!
        let wisp_disp = (turb - 0.5) * 0.48 + (spiral_bands - 0.34) * 0.28;
        let rn_org = rn - wisp_disp;
        let outer_soft = 1.0 - smoothstep(0.38, 1.00, rn_org);

        // Hollow low-pressure eye + lush swirling emerald cloud walls + transparent spiral windows
        let eye_r = mix(0.16, 0.36, smoothstep(0.18, 0.86, h));
        let wall_mask = smoothstep(eye_r * 0.46, eye_r * 1.12, rn) * outer_soft;
        let cloud_fold = pow(smoothstep(0.24, 0.78, turb + spiral_bands * 0.32), 1.30);
        let shear_wisp = pow(spiral_bands, 1.45) * (0.42 + 0.58 * n2.x);
        let wall_dens = wall_mask * (1.15 * cloud_fold + 1.05 * shear_wisp);

        // Radiant twisting emerald-mint vortex filament spiraling right up the hollow core
        let eye_core_r = max(eye_r * 0.62, 0.11);
        let eye_fil = exp(-pow(rn / eye_core_r, 2.0)) * (0.42 + 0.58 * pow(b2, 1.3)) * (0.68 + 0.32 * turb);
        let eye_dens = eye_fil * (0.78 + 0.42 * smoothstep(0.84, 0.10, h));

        // Swirling ground-suction air/mist whorl flaring around the spinning base tip
        let base_band = smoothstep(0.05, 0.13, h) * smoothstep(0.32, 0.14, h);
        let base_ring = exp(-pow((rn - 0.82) / 0.40, 2.0)) * pow(b3, 1.25);
        let base_whorl = base_band * base_ring * (0.50 + 0.50 * turb) * 0.95;

        // Churning upper anvil mist breaking apart into curling emerald wisps near the crown
        let crown_curl = smoothstep(0.46, 0.70, h) * smoothstep(0.89, 0.68, h)
            * outer_soft * cloud_fold * 0.68;

        let tip_boost = 1.0 + 0.58 * (1.0 - smoothstep(0.08, 0.40, h));
        let dens = v_env * (wall_dens + eye_dens * 0.90 + base_whorl + crown_curl) * tip_boost * density_mul * vis_gate;
        if (dens > 0.002) {
            let r_dir = select(vec2<f32>(1.0, 0.0), d_xy / rad, rad > 1e-4);
            let lit_dir = clamp(dot(r_dir, sun_xy) * 0.5 + 0.5, 0.0, 1.0);
            // 3D volumetric cloud-fold normal lighting from exact analytical quintic noise gradients
            let grad_n = n1.yzw * 0.62 + n2.yzw * 0.38;
            let fold_lit = clamp(0.5 + dot(grad_n, sun_local) * 0.44, 0.0, 1.0);
            // Beer-Lambert self-shadowing + powder edge lift for authentic 3D cloud billow depth
            let self_occ = exp(-optical_acc * 0.72);
            let powder = 0.55 + 0.45 * (1.0 - exp(-dens * 2.2));
            let light_term = clamp(
                (0.22 + 0.44 * lit_dir + 0.28 * h) * (0.45 + 0.55 * fold_lit) * (0.40 + 0.60 * self_occ) * powder,
                0.06,
                1.20,
            );

            var sample_col = mix(col_deep_shadow, col_emerald, smoothstep(0.08, 0.50, light_term));
            sample_col = mix(sample_col, col_lime_crest, smoothstep(0.44, 0.94, light_term));

            // Luminous supersonic spiral air-compression streaks carving the swirling flow
            let streak_w = clamp(pow(spiral_bands, 1.9) * smoothstep(0.28, 0.84, n2.x) * (0.50 + 0.50 * light_term), 0.0, 0.88);
            sample_col = mix(sample_col, col_wind_streak * glow_mul, streak_w);

            // Translucent backlit emerald rim on wispy outer vapor tendrils
            let rim_scatter = smoothstep(0.46, 0.98, rn_org) * (0.30 + 0.70 * pow(om, 1.5)) * outer_soft;
            sample_col += vec3<f32>(0.14, 0.76, 0.42) * (rim_scatter * 0.38 * glow_mul);

            // Radiant twisting magic core & internal core-to-cloud bounce glow
            let inner_bounce = exp(-rn * 2.2) * (0.42 + 0.58 * (1.0 - h)) * 0.42;
            sample_col += vec3<f32>(0.16, 0.90, 0.42) * (inner_bounce * glow_mul);
            let core_w = clamp(eye_fil * (0.94 - 0.32 * h), 0.0, 1.0);
            sample_col = mix(sample_col, col_core * glow_mul, core_w * 0.90);

            let step_od = dens * dt * 1.38;
            let step_alpha = 1.0 - exp(-step_od);
            accum_rgb += sample_col * (step_alpha * trans);
            optical_acc += step_od;
            trans *= (1.0 - step_alpha);
            if (trans < 0.03) {
                break;
            }
        }
    }

    let vol_alpha = 1.0 - trans;
    let air_mask = clamp(1.0 - exp(-air_depth * 0.85), 0.0, 1.0) * vis_gate;
    let refr_mask = smoothstep(0.05, 0.50, air_mask) * smoothstep(0.02, 0.22, ndv_front);

    let out_alpha = clamp(1.0 - (1.0 - refr_mask) * trans, 0.0, 1.0);
    if (out_alpha <= 0.003) {
        discard;
    }

    // Physical cyclonic screen-space refraction with subtle emerald chromatic fringe
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let dist_atten = clamp(7.5 / max(dist, 2.0), 0.25, 1.35);
    let refr_screen = vec2<f32>(
        dot(refr_vec_w, pass_data.view_right.xyz),
        -dot(refr_vec_w, pass_data.view_up.xyz),
    );
    let raw_off = refr_screen * (refract_strength * dist_atten * vis_gate);
    let max_off = refract_strength * 2.2;
    let off_len = length(raw_off);
    let offset = select(raw_off, raw_off * (max_off / max(off_len, 1e-6)), off_len > max_off);

    let disp = 0.22 * refr_mask;
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refr_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );
    let bg_tint = mix(vec3<f32>(1.0), vec3<f32>(0.93, 1.03, 0.94), refr_mask * 0.24);

    // Fog only the volumetric cloud emission (refr_bg already carries scene fog)
    let fog_a = fog_amount(in.world) * 0.45;
    let fogged_cloud = mix(accum_rgb, fog_tint(in.world) * vol_alpha, fog_a);
    let premul_rgb = refr_bg * bg_tint * (refr_mask * trans) + fogged_cloud;
    let out_rgb = max(premul_rgb / max(out_alpha, 1e-4), vec3<f32>(0.0));
    return vec4<f32>(out_rgb, out_alpha);
}

// Mode 7 Submode 5 (`material.water2.x >= 6.5 && < 7.5 && material.water2.y >= 4.5`) —
// Teensie Highway Refractive Laser Hard-Light Bridge (`sk8_plank_laser.gf`,
// Stage 3 `level post-blend refract`, `ALPHA_BLENDING`, `depth_write = false`, double-sided):
//
// Stretches across the open center of the lightweight brushed-metal hover-rail frame:
// - True screen-space optical refraction (`scene_bg`) with prismatic RGB chromatic
//   dispersion warping the psychedelic disco tunnel stars, flowers & candy stripes beneath
// - 10 luminous golden-amber / incandescent white-core transverse laser beams aligned
//   1:1 with the 10 machined emitter nozzle pairs along both brushed-metal side rails
//   (`v_i = (i + 0.5) / 10.0`), honoring Ubisoft's iconic glowing energy bars
// - Animated harmonic hard-light wave ripples & emitter contact flares along `u = 0 / 1`
// - Crystal-clear translucent containment field (~16-28% soft tint + Fresnel glass sheen)
//   so the disco highway shines right through without ever turning opaque or blown out!
fn shade_sk8_laser_deck(in: VertexOut, view: vec3<f32>, dist: f32, n_smooth: vec3<f32>) -> vec4<f32> {
    let t = camera.time.x;
    let u = clamp(in.uv0.x, 0.0, 1.0); // 0 = left emitter rail, 1 = right emitter rail
    let v = in.uv0.y;                  // UNCLAMPED: 0..1 on sk8_plank, 0..N/10 on long highway ribbons & 24-spoke rings

    // Closed circular portal rings pass `in.liquid.x <= -0.5` (`v` in `0..2.4` -> 24 exact radial spokes);
    // rescale slow continuous sine-wave phase onto `0..2.0` so all travelling harmonics wrap 360° seamlessly.
    // Track ribbons pass `in.liquid.x = v_max` (total strip length in V units); dynamic `sk8_plank` has `0.0` (-> `1.0`).
    let is_ring = in.liquid.x <= -0.5;
    let v_wave = select(v, v * (2.0 / 2.4), is_ring);
    let v_end = select(in.liquid.x, 1.0, !is_ring && in.liquid.x <= 0.001);
    let has_ends = select(1.0, 0.0, is_ring);

    // Smooth orthonormal surface tangent basis from screen derivatives (strictly uniform CF).
    let dpx = dpdx(in.world);
    let dpy = dpdy(in.world);
    let duvx = dpdx(in.uv0);
    let duvy = dpdy(in.uv0);
    let dp1 = dpx - n_smooth * dot(dpx, n_smooth);
    let dp2 = dpy - n_smooth * dot(dpy, n_smooth);
    let sign_w = select(1.0, -1.0, dot(cross(dp1, dp2), n_smooth) < 0.0);
    let raw_t = (cross(dp2, n_smooth) * duvx.x + cross(n_smooth, dp1) * duvy.x) * sign_w;
    let raw_b = (cross(dp2, n_smooth) * duvx.y + cross(n_smooth, dp1) * duvy.y) * sign_w;
    let fallback_t = normalize(cross(select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_smooth.z) > 0.9), n_smooth));
    let fallback_b = normalize(cross(n_smooth, fallback_t));
    let t_dir = select(fallback_t, normalize(raw_t), dot(raw_t, raw_t) > 1e-6);
    let b_dir = select(fallback_b, normalize(raw_b), dot(raw_b, raw_b) > 1e-6);

    // Crisp transverse laser rungs (10 per 1.0 V unit) matching rail emitter nozzle pairs at (i + 0.5)/10.
    let rung_pos = fract(v * 10.0) - 0.5;
    let rung_d2 = rung_pos * rung_pos;

    // Gentle travelling shimmer wave sweeping down the highway + cross-beam harmonic oscillation
    let travel_wave = 0.84 + 0.16 * sin(v_wave * 12.56637 - t * 4.4 + sin(u * 3.14159) * 0.9);
    let beam_ripple = sin(u * 18.8495 + t * 5.2 + floor(v * 10.0) * 1.7) * 0.012;
    let d_wavy = rung_pos + beam_ripple * sin(u * 3.14159);
    let d_wavy2 = d_wavy * d_wavy;

    // Tight incandescent laser core + radiant plasma bloom halo around each rung
    let laser_core = exp(-d_wavy2 / 0.0026) * travel_wave;
    let laser_inner = exp(-rung_d2 / 0.014) * (0.86 + 0.14 * sin(v_wave * 6.28318 - t * 3.1));
    let laser_halo = exp(-rung_d2 / 0.075);

    // Brighter focused emitter flares right where each beam launches out of the metal rail nozzles
    let edge_u = min(u, 1.0 - u);
    let edge_v = max(min(v, v_end - v), 0.0);
    let emitter_flare = exp(-edge_u * edge_u / 0.0045) * exp(-rung_d2 / 0.022);
    let rail_lock_glow = exp(-edge_u * edge_u / 0.0018) * (0.65 + 0.35 * sin(v_wave * 31.4159 - t * 4.8));
    let end_bar_glow = exp(-edge_v * edge_v / 0.0009) * 0.55 * has_ends;

    // Subtle holographic longitudinal guide filaments & delicate wave interference
    let center_filament = exp(-pow(u - 0.5, 2.0) / 0.0014) * (0.35 + 0.25 * sin(v_wave * 25.1327 - t * 6.2));
    let wave_interference = 0.5 + 0.5 * sin(v_wave * 62.83185 - t * 5.8 + sin(u * 9.42478 + t * 2.2) * 1.6);

    // Analytical optical-lens + energy-ripple surface normal for crisp screen-space refraction:
    // - Smooth cylindrical lens bow across width `u` so the tunnel bends visibly through the deck
    // - Sharp refraction ridge along every laser rung (each beam bends light like a cylindrical prism!)
    // - Subtle travelling plasma ripple between rungs
    let lens_u = (u - 0.5) * 1.45;
    let rung_slope = -rung_pos * exp(-rung_d2 / 0.020) * 11.5;
    let ripple_u = cos(u * 15.708 + t * 2.9) * sin(v_wave * 31.416 - t * 3.8) * 0.24;
    let ripple_v = sin(u * 15.708 + t * 2.9) * cos(v_wave * 31.416 - t * 3.8) * 0.28;
    let n_refr = normalize(
        n_smooth
        + t_dir * (lens_u * 0.42 + ripple_u)
        + b_dir * (rung_slope * 0.38 + ripple_v)
    );

    // True directional screen-space refraction + prismatic RGB chromatic dispersion (`scene_bg`)
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_vec = n_refr - n_smooth;
    let refr_screen = vec2<f32>(
        dot(refr_vec, pass_data.view_right.xyz),
        -dot(refr_vec, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(12.0 / max(dist, 2.5), 0.30, 1.35);
    let base_off = refr_screen * (0.042 * dist_scale);
    let off_len = length(base_off);
    let clamped_off = select(base_off, base_off * (0.068 / max(off_len, 1e-6)), off_len > 0.068);

    // Prismatic R/G/B dispersion strongest around laser rungs & glancing angles
    let ndv = max(dot(n_smooth, view), 0.04);
    let fresnel = pow(1.0 - ndv, 3.2);
    let disp_amt = 0.28 + 0.36 * laser_inner + 0.25 * fresnel;
    let uv_r = clamp(screen_uv + clamped_off * (1.0 - disp_amt), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + clamped_off, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + clamped_off * (1.0 + disp_amt), vec2<f32>(0.002), vec2<f32>(0.998));
    let refr_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Per-track disco color tinting via `in.color.rgb`:
    // - Near white `(1,1,1)` (`sk8_plank` & golden `sk8_way`/`sk8_way2`): exact existing golden-amber palette!
    // - Tinted (rose-magenta `sk8_wayd2`, sapphire-cyan `sk8_waye2`): vivid disco plasma, halo, flares & glaze
    //   while keeping the laser core incandescent white-hot!
    let tint_raw = max(in.color.rgb, vec3<f32>(0.0));
    let tint_max = max(tint_raw.r, max(tint_raw.g, tint_raw.b));
    let tint_min = min(tint_raw.r, min(tint_raw.g, tint_raw.b));
    let is_tinted = smoothstep(0.05, 0.25, tint_max - tint_min);
    let tint_norm = tint_raw / max(tint_max, 0.01);

    // Subtle crystal-clear iridescent hard-light transmittance tint (never darkens the tunnel!)
    let glass_tint_gold = mix(
        vec3<f32>(1.04, 0.99, 0.95),
        vec3<f32>(1.06, 0.96, 1.12),
        0.35 + 0.45 * fresnel + 0.20 * wave_interference,
    );
    let glass_tint_disco = mix(
        vec3<f32>(1.02, 1.01, 1.03),
        mix(vec3<f32>(1.0), tint_norm, 0.26) * 1.10,
        0.35 + 0.45 * fresnel + 0.20 * wave_interference,
    );
    let glass_tint = mix(glass_tint_gold, glass_tint_disco, is_tinted);
    var col = refr_bg * glass_tint;

    // Luminous laser beams: preserve exact golden-amber for white vertex color, tint richly for magenta/sapphire tracks
    let col_beam_gold = vec3<f32>(1.28, 0.80, 0.16);
    let col_hot_gold = vec3<f32>(1.62, 1.48, 1.02);
    let col_accent_gold = vec3<f32>(0.32, 0.96, 1.25);

    let col_beam_disco = tint_norm * 1.38;
    let col_hot_disco = mix(vec3<f32>(1.66, 1.62, 1.70), tint_norm * 1.62, 0.30);
    let col_accent_disco = mix(
        vec3<f32>(0.58, 0.92, 1.36),
        vec3<f32>(1.18, 0.58, 1.38),
        clamp(tint_norm.b - tint_norm.r + 0.5, 0.0, 1.0),
    );

    let col_beam = mix(col_beam_gold, col_beam_disco, is_tinted);
    let col_hot = mix(col_hot_gold, col_hot_disco, is_tinted);
    let col_accent = mix(col_accent_gold, col_accent_disco, is_tinted);

    // Glossy optical Fresnel reflection sheen + crisp glancing specular shimmer
    let refl_dir = reflect(-view, n_refr);
    let sheen_a = mix(vec3<f32>(0.95, 0.78, 0.42), tint_norm * 1.05, is_tinted);
    let sheen_b = mix(vec3<f32>(0.55, 0.92, 1.05), col_accent * 0.82, is_tinted);
    let env_sheen = mix(sheen_a, sheen_b, 0.45 + 0.40 * sin(u * 6.283 + v_wave * 9.425 - t * 2.1));
    let spec_k1 = pow(max(dot(refl_dir, normalize(vec3<f32>(0.35, -0.25, 0.90))), 0.0), 42.0);
    col += env_sheen * (fresnel * 0.34 + spec_k1 * 0.28 + wave_interference * 0.055);

    // Additive-style glowing laser radiance layered cleanly on top of the refracted tunnel backdrop!
    col += col_beam * (laser_halo * 0.30 + laser_inner * 0.62 + emitter_flare * 0.55);
    col += col_hot * (laser_core * 0.85 + emitter_flare * 0.48);
    col += col_accent * (rail_lock_glow * 0.45 + center_filament * 0.42 + end_bar_glow * 0.35 + laser_inner * fresnel * 0.24);

    // Keep HDR bounded so disco tunnel bloom adds a clean laser halo without blowing out to flat white
    col = min(col, vec3<f32>(1.85, 1.72, 1.65));

    // Smooth opacity: mostly translucent refractive energy window (0.86..0.98) so our
    // custom refracted `scene_bg` fully replaces the unrefracted pixel cleanly without
    // double-blending ghosting, while feathering softly at the very inner edge.
    let alpha = clamp(0.84 + 0.14 * max(laser_inner, max(fresnel, rail_lock_glow)), 0.0, 0.98);
    let fog_a = fog_amount(in.world) * 0.35;
    col = mix(col, fog_tint(in.world), fog_a);
    return vec4<f32>(col, alpha);
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let to_eye = camera.eye.xyz - in.world;
    let dist = max(length(to_eye), 0.001);
    let view = to_eye / dist;

    let dpx = dpdx(in.world);
    let dpy = dpdy(in.world);
    var n_geo = normalize(cross(dpx, dpy));
    if (dot(n_geo, view) < 0.0) {
        n_geo = -n_geo;
    }
    var n_smooth = n_geo;
    if (dot(in.normal, in.normal) > 1e-6) {
        n_smooth = normalize(in.normal);
        if (dot(n_smooth, view) < 0.0) {
            n_smooth = -n_smooth;
        }
    }

    if (material.water2.x >= 8.5) {
        return shade_vortex_tornado(in, view, dist, n_smooth);
    }
    if (material.water2.x >= 7.5) {
        return shade_heat_haze(in, view, dist, n_smooth);
    }
    if (material.water2.x >= 6.5) {
        if (material.water2.y >= 4.5) {
            return shade_sk8_laser_deck(in, view, dist, n_smooth);
        }
        return shade_rune_shield(in, view, dist, n_smooth);
    }
    if (material.water2.x >= 5.5) {
        if (material.crystal.x < -2.5) {
            return shade_reflux_fireball_corona(in, view, dist, n_smooth);
        }
        if (material.crystal.x < -1.5) {
            return shade_doppler_shot(in, view, dist, n_smooth);
        }
        if (material.crystal.x < -0.5) {
            return shade_ghost_volumetric_trail(in, view, dist, n_smooth);
        }
        return shade_shockwave(in, view, dist, n_smooth);
    }
    if (material.water2.x >= 4.5) {
        return shade_diamond_glass(in, view, dist, n_geo, n_smooth);
    }
    if (material.water2.x >= 3.5) {
        return shade_liquid_glass(in, view, dist, n_smooth, is_front);
    }
    if (material.water2.x >= 2.5) {
        return shade_gold(in, view, n_geo, n_smooth);
    }
    if (material.water2.x >= 1.5) {
        if (material.crystal.y < -6.25) {
            return shade_reflux_fireball_corona(in, view, dist, n_smooth);
        }
        if (material.crystal.y < -5.5) {
            return shade_reflux_fireball_core(in, view, dist, n_smooth);
        }
        if (material.crystal.y < -2.5) {
            return shade_ghost_spirit(in, view, dist, n_smooth);
        }
        if (material.crystal.y < -2.05) {
            return shade_plasma_nose_aura(in, view, n_smooth);
        }
        if (material.crystal.y <= -1.5) {
            return shade_plasma_core(in, view, n_smooth);
        }
        if (material.crystal.y < -0.5) {
            return shade_ice_bubble(in, view, dist, n_smooth);
        }
        return shade_bubble(in, view, dist, n_smooth);
    }
    if (material.water2.x >= 0.5) {
        if (material.water2.z < -0.5) {
            return shade_glacial_ice(in, view, dist, n_geo, n_smooth);
        }
        return shade_glass(in, view, dist, n_smooth);
    }
    return shade_crystal(in, view, dist, n_geo, n_smooth);
}
