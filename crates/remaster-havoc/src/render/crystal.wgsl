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
// Mode 1 (`material.water2.x >= 0.5`) — Antique Bumpy Church-Window Glass:
// - Hand-blown crown/hammered multi-octave organic glass undulations
// - Automatic lead-came / wooden-mullion detection (dark cames stay solid matte)
// - Optical screen-space refraction warping geometry behind uneven glass panes
// - Rich stained-glass light transmission + glossy Fresnel sky reflection ripples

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
    // Packed refractive parameters:
    // Crystal: x=IOR, y=transparency, z=dispersion, w=specular
    // Glass:   x=IOR, y=transparency, z=bump,       w=specular
    crystal: vec4<f32>,
    // x: 0.0 = cut crystal gem, 1.0 = antique bumpy church-window glass
    // y: spatial ripple frequency for glass mode
    water2: vec4<f32>,
};

struct CrystalPass {
    // xy: viewport size in pixels, zw: 1 / viewport size
    screen: vec4<f32>,
    // Camera world-space basis for physically directional screen-space refraction
    view_right: vec4<f32>,
    view_up: vec4<f32>,
    view_fwd: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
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
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = camera.view_proj * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0;
    out.world = v.position;
    out.normal = v.normal;
    return out;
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

// Smooth organic church-window glass analytical gradient (broad hand-blown
// crown-glass waves + gentle secondary swells — large wavelength so refraction
// and specular glide smoothly with zero moire, hatching, or grain).
fn glass_bump_grad(p: vec2<f32>) -> vec2<f32> {
    // Layer 1: broad sweeping hand-blown crown-glass waves
    let a1 = p.x * 1.10 + sin(p.y * 0.72) * 0.65;
    let b1 = p.y * 0.98 + cos(p.x * 0.68) * 0.65;
    let g1 = vec2<f32>(
        cos(a1) * 1.10 - sin(b1) * sin(p.x * 0.68) * 0.442,
        cos(b1) * 0.98 + cos(a1) * cos(p.y * 0.72) * 0.468,
    ) * 0.50;

    // Layer 2: gentle diagonal organic crown-glass ripples (non-grid, low frequency)
    let u = p.x * 0.80 + p.y * 0.60;
    let v = -p.x * 0.60 + p.y * 0.80;
    let p2a = u * 1.95 + sin(v * 1.35) * 0.55;
    let p2b = v * 1.85 + cos(u * 1.25) * 0.55;
    let du = cos(p2a) * 1.95 - sin(p2b) * sin(u * 1.25) * 0.6875;
    let dv = cos(p2b) * 1.85 + cos(p2a) * cos(v * 1.35) * 0.7425;
    let g2 = vec2<f32>(
        du * 0.80 - dv * 0.60,
        du * 0.60 + dv * 0.80,
    ) * 0.16;

    return g1 + g2;
}

fn shade_glass(in: VertexOut, view: vec3<f32>, dist: f32, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    let tex_sample = textureSample(tex0, samp0, in.uv0);
    if (tex_sample.a < 0.04) {
        discard;
    }

    let ior = max(material.crystal.x, 1.05);
    let base_transparency = clamp(material.crystal.y, 0.0, 0.95);
    let bump_strength = material.crystal.z;
    let spec_strength = material.crystal.w;
    let ripple_scale = max(material.water2.y, 0.5);

    // Build orthonormal tangent frame on the glass plane
    let base_n = normalize(mix(n_smooth, n_geo, 0.65));
    let up_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(base_n.z) > 0.92);
    let tangent = normalize(cross(up_ref, base_n));
    let bitangent = normalize(cross(base_n, tangent));

    // Detect dark stained-glass lead cames / mullions so they stay crisp, matte
    // & opaque while the colored glass panes ripple and refract cleanly.
    let rgb_tex = tex_sample.rgb;
    let luma = dot(rgb_tex, vec3<f32>(0.299, 0.587, 0.114));
    let max_c = max(rgb_tex.r, max(rgb_tex.g, rgb_tex.b));
    let min_c = min(rgb_tex.r, min(rgb_tex.g, rgb_tex.b));
    let chroma = max_c - min_c;
    let glass_mask = smoothstep(0.06, 0.20, luma + chroma * 0.65);

    // Sculpted wavy crown-glass bump perturbation (pure world-space coordinates)
    let plane_uv = vec2<f32>(dot(in.world, tangent), dot(in.world, bitangent)) * ripple_scale * 0.52;
    let grad = glass_bump_grad(plane_uv);
    let dist_fade = clamp(1.0 - smoothstep(26.0, 90.0, dist), 0.35, 1.0);
    let bump = bump_strength * glass_mask * dist_fade;
    var normal = normalize(base_n + (tangent * grad.x + bitangent * grad.y) * bump);
    if (dot(normal, view) < 0.06) {
        normal = normalize(mix(base_n, normal, 0.35));
    }
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    // Physical Fresnel for glass (~4% at normal incidence, strong mirror sheen at grazing angles)
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 3.8), f0, 0.88) * glass_mask;

    // Vivid optical screen-space refraction through the wavy church-window panes
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.16 / clamp(dist * 0.08, 0.45, 3.4), 0.015, 0.11);
    let offset = bend_screen * dist_scale * glass_mask;
    let disp = 0.10;
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Stained-glass optical colour filtering: light passing through colored church
    // glass picks up rich saturated hue while clearly revealing the refracted scene behind.
    let stained_hue = rgb_tex / max(max_c, 0.08);
    let stained_tint = mix(vec3<f32>(1.0), stained_hue, clamp(chroma * 1.25 + 0.18, 0.15, 0.82));
    // Add subtle wave-slope caustic brightening so the hammered dimples feel sculpted
    // even over uniform walls.
    let wave_relief = clamp(0.92 + dot(grad, vec2<f32>(0.18, 0.22)) * bump_strength * 0.55, 0.72, 1.28);
    let transmitted = refracted_bg * stained_tint * wave_relief;

    // Authored stained-glass / backlit window surface (with lead cames preserved)
    let lit_surface = rgb_tex * max(in.color.rgb, vec3<f32>(0.44)) * mix(1.0, wave_relief, glass_mask);
    let backlit = rgb_tex * stained_tint * smoothstep(0.18, 0.85, luma) * 0.24 * glass_mask;
    let trans_weight = clamp(base_transparency * (0.72 + 0.28 * ndv) * (1.0 - fresnel * 0.45), 0.0, 0.86) * glass_mask;
    let glass_body = mix(lit_surface + backlit, transmitted + lit_surface * 0.30, trans_weight);

    // Smooth glossy Fresnel reflection + liquid specular highlights across the sculpted waves
    let refl = reflect(-view, normal);
    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    let env_refl = studio_env(refl, sky_base) * mix(vec3<f32>(1.0), stained_tint, 0.28);

    let key_dir = normalize(vec3<f32>(0.36, -0.26, 0.90));
    let rim_dir = normalize(vec3<f32>(-0.58, 0.46, 0.67));
    let h_key = normalize(key_dir + view);
    let h_rim = normalize(rim_dir + view);
    let spec_val = pow(max(dot(normal, h_key), 0.0), 46.0) * 0.95
        + pow(max(dot(normal, h_key), 0.0), 14.0) * 0.18
        + pow(max(dot(normal, h_rim), 0.0), 32.0) * 0.42;
    let spec = vec3<f32>(1.0, 0.99, 0.96) * spec_val * spec_strength * glass_mask;

    var rgb = mix(glass_body, env_refl, clamp(fresnel * 0.72 + 0.06 * glass_mask, 0.0, 0.85)) + spec;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

fn shade_crystal(in: VertexOut, view: vec3<f32>, dist: f32, n_geo: vec3<f32>, n_smooth: vec3<f32>) -> vec4<f32> {
    // Crisp flat facet normal (92% geometric facet normal so cut planes stay sharp)
    let normal = normalize(mix(n_smooth, n_geo, 0.92));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    let ior = max(material.crystal.x, 1.05);
    let base_transparency = clamp(material.crystal.y, 0.0, 0.95);
    let dispersion = clamp(material.crystal.z, 0.0, 1.0);
    let spec_strength = material.crystal.w;

    // Extract luminous, pure gemstone colour from the reflection map + authored texture
    // (citrine gold, ruby crimson, emerald green) without any noisy UV stretching.
    let refl = reflect(-view, normal);
    let env_uv = vec2<f32>(
        dot(refl, pass_data.view_right.xyz) * 0.38 + 0.5,
        -dot(refl, pass_data.view_up.xyz) * 0.38 + 0.5,
    );
    let tex_base = textureSample(tex0, samp0, in.uv0).rgb;
    let tex_env = textureSample(tex0, samp0, clamp(env_uv, vec2<f32>(0.04), vec2<f32>(0.96))).rgb;
    let raw_jewel = mix(tex_env, tex_base, 0.45);
    let raw_luma = dot(raw_jewel, vec3<f32>(0.299, 0.587, 0.114));
    let vivid = clamp(mix(vec3<f32>(raw_luma), raw_jewel, 1.45), vec3<f32>(0.02), vec3<f32>(1.6));
    let max_v = max(vivid.r, max(vivid.g, vivid.b));
    let jewel_hue = clamp(vivid / max(max_v, 0.08), vec3<f32>(0.04), vec3<f32>(1.0));
    // Moderate Beer-Lambert absorption: rich saturated jewel depth, never muddy brown/black
    let sigma = (vec3<f32>(1.0) - jewel_hue) * 1.55 + vec3<f32>(0.04);

    // Physical Fresnel from IOR (tight power 4.5 keeps facing facets clear & deep)
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 4.5), f0, 0.78);

    // Refract view ray into the crystal body
    let refr_dir = refract(-view, normal, 1.0 / ior);

    // Analytical 3D internal pavilion (9 clean virtual back-facets inside the cut gem):
    // Driven purely by smooth refracted ray + subtle tangent parallax across the facet
    // (no sine distortion, no 2x2 derivative noise!) so every face reveals razor-sharp,
    // contrasting internal crystal facets that shimmer as you move around the gem.
    let ref_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_geo.z) > 0.92);
    let t_axis = normalize(cross(ref_up, n_geo));
    let b_axis = normalize(cross(n_geo, t_axis));
    let facet_pos = vec2<f32>(dot(in.world, t_axis), dot(in.world, b_axis));
    let parallax = (fract(facet_pos * 0.45) - 0.5) * 0.0;
    let r_local = normalize(vec3<f32>(
        dot(refr_dir, t_axis) + (in.uv0.x - 0.5) * 0.55 + parallax.x,
        dot(refr_dir, b_axis) + (in.uv0.y - 0.5) * 0.55 + parallax.y,
        dot(refr_dir, n_geo) - 0.25,
    ));

    var best_dot = -2.0;
    var second_dot = -2.0;
    var best_n = vec3<f32>(0.0, 0.0, -1.0);
    var best_id = 0.0;

    // 8 octagonal pavilion planes (alternating steep/shallow star & main pavilion cuts)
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
    // Culet base plane
    let culet_d = dot(r_local, vec3<f32>(0.0, 0.0, -1.0)) * 0.92;
    if (culet_d > best_dot) {
        second_dot = best_dot;
        best_dot = culet_d;
        best_n = vec3<f32>(0.0, 0.0, -1.0);
        best_id = 8.0;
    } else if (culet_d > second_dot) {
        second_dot = culet_d;
    }

    // Internal back-facet world normal, total internal reflection ray, and sharp crease line
    let n_back_world = normalize(t_axis * best_n.x + b_axis * best_n.y + n_geo * best_n.z);
    let r_tir = reflect(refr_dir, -n_back_world);
    let inner_crease = 1.0 - smoothstep(0.0, 0.032, best_dot - second_dot);

    // Distinct internal brightness per cut facet: alternating deep rich jewel shadow
    // facets right next to blazing fiery bright facets (classic cut-gemstone scintillation!)
    let facet_step = select(0.55, 1.25, (i32(best_id) & 1) == 0);
    let path_depth = mix(0.22, 1.05, clamp(1.0 - best_dot * 0.85, 0.0, 1.0));
    let beer = exp(-sigma * path_depth);

    // Screen-space refraction of the real opaque background, faceted across the internal planes
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let bend = (refr_dir + view) + n_back_world * 0.18;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.058 / clamp(dist * 0.13, 0.42, 4.2), 0.005, 0.048);
    let offset = bend_screen * dist_scale * (1.0 + 0.42 * (1.0 - ndv));
    let disp = dispersion * 0.34;
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let refracted_bg = vec3<f32>(
        textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r,
        textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g,
        textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b,
    );

    // Prismatic internal total reflection + sparkling spectral fire
    let sky_base = mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5);
    let d_shift = cross(r_tir, normal) * (dispersion * 0.26);
    let fire_r = studio_env(normalize(r_tir - d_shift), sky_base).r;
    let fire_g = studio_env(r_tir, sky_base).g;
    let fire_b = studio_env(normalize(r_tir + d_shift), sky_base).b;
    let internal_env = vec3<f32>(fire_r, fire_g, fire_b);

    let key_dir = normalize(vec3<f32>(0.36, -0.26, 0.90));
    let rim_dir = normalize(vec3<f32>(-0.58, 0.46, 0.67));
    let ndl_key = max(dot(normal, key_dir), 0.0);
    let tir_flash = pow(max(dot(r_tir, key_dir), 0.0), 10.0) * 1.85
        + pow(max(dot(r_tir, rim_dir), 0.0), 8.0) * 1.15;

    // Luminous jewel body: deep rich colour in shadowed facets, glowing fiery core in lit facets
    let vertex_light = max(in.color.rgb, vec3<f32>(0.68));
    let deep_core = jewel_hue * vertex_light * (0.42 + 0.58 * ndl_key) * facet_step;
    let inner_fire = (internal_env * 0.85 + vec3<f32>(tir_flash)) * beer * mix(jewel_hue, vec3<f32>(1.0), 0.35);
    let crease_flash = mix(jewel_hue, vec3<f32>(1.0, 0.98, 0.92), 0.55) * inner_crease * 0.55;
    let internal_crystal = deep_core * 0.55 + inner_fire * 0.85 + crease_flash;

    // Blend glassy refracted background through Beer-Lambert tint with internal jewel facets
    let transmitted = refracted_bg * mix(beer, jewel_hue, 0.30);
    let trans_weight = clamp(base_transparency * (0.38 + 0.62 * pow(ndv, 0.7)) * (1.0 - fresnel), 0.05, 0.52);
    let interior = mix(internal_crystal, transmitted + inner_fire * 0.65 + crease_flash, trans_weight);

    // Glossy clear-coat outer Fresnel reflection (high-contrast sky reflection, tinted with jewel hue)
    let outer_refl = studio_env(refl, sky_base) * mix(vec3<f32>(1.0), jewel_hue, 0.20);

    // Pinpoint HDR diamond specular glints + clean bevel edge sparkle via smooth-vs-flat normal diff
    let cam_sparkle_dir = normalize(view + pass_data.view_up.xyz * 0.46 + pass_data.view_right.xyz * 0.28);
    let cam_sparkle_dir2 = normalize(view + pass_data.view_up.xyz * 0.32 - pass_data.view_right.xyz * 0.40);
    let h_key = normalize(key_dir + view);
    let h_cam = normalize(cam_sparkle_dir + view);
    let h_cam2 = normalize(cam_sparkle_dir2 + view);
    let h_rim = normalize(rim_dir + view);
    let spec_pinpoint = pow(max(dot(normal, h_key), 0.0), 260.0) * 3.8
        + pow(max(dot(normal, h_cam), 0.0), 180.0) * 2.2
        + pow(max(dot(normal, h_cam2), 0.0), 160.0) * 1.25
        + pow(max(dot(normal, h_rim), 0.0), 130.0) * 1.2;
    // Smooth bevel highlight where curved vertex normal diverges from flat facet plane (artifact-free!)
    let bevel = smoothstep(0.06, 0.38, 1.0 - clamp(dot(n_geo, n_smooth), 0.0, 1.0));
    let bevel_glint = bevel * (0.18 + 0.55 * pow(max(dot(n_smooth, h_cam), 0.0), 8.0));
    let spec_color = mix(vec3<f32>(1.0, 0.99, 0.96), jewel_hue, 0.12);
    let specular = spec_color * (spec_pinpoint + bevel_glint) * spec_strength;

    var rgb = mix(interior, outer_refl, fresnel * 0.56) + specular;
    rgb = mix(rgb, fog_tint(in.world), fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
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

    if (material.water2.x >= 0.5) {
        return shade_glass(in, view, dist, n_geo, n_smooth);
    }
    return shade_crystal(in, view, dist, n_geo, n_smooth);
}
