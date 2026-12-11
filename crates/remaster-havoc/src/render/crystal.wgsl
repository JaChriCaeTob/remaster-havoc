// Modern faceted crystal / gem shader:
// - Crisp per-facet normals (geometric facet normal blended with smooth vertex normal)
// - Screen-space optical refraction of the resolved opaque scene behind the gem
//   with subtle RGB chromatic dispersion along tilted facets
// - Glassy Beer-Lambert crystal transmission (clearer through facet centers,
//   richer jewel absorption toward grazing edges)
// - Internal back-facet bounce ("inner fire") + Fresnel edge reflections
// - Multi-lobe HDR specular glints that sparkle naturally through ACES + bloom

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
    // Crystal parameters packed into `water`:
    // x: IOR (1.55..2.2), y: transparency (0..0.95), z: dispersion (0..1), w: specular multiplier
    crystal: vec4<f32>,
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
    let to_eye = camera.eye.xyz - in.world;
    let dist = max(length(to_eye), 0.001);
    let view = to_eye / dist;

    // Flat geometric facet normal blended slightly with vertex normal so every cut
    // crystal plane catches crisp, distinct specular and refractive shifts.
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
    let normal = normalize(mix(n_smooth, n_geo, 0.88));
    let ndv = clamp(dot(normal, view), 0.0, 1.0);

    let ior = max(material.crystal.x, 1.05);
    let base_transparency = clamp(material.crystal.y, 0.0, 0.95);
    let dispersion = clamp(material.crystal.z, 0.0, 1.0);
    let spec_strength = material.crystal.w;

    // Preserve the gem's authored jewel colour (yellow, red, green) while letting
    // the reflection map shimmer across spinning facets.
    let refl = reflect(-view, normal);
    let env_uv = vec2<f32>(
        dot(refl, pass_data.view_right.xyz) * 0.42 + 0.5,
        -dot(refl, pass_data.view_up.xyz) * 0.42 + 0.5,
    );
    let tex_base = textureSample(tex0, samp0, in.uv0).rgb;
    let tex_env = textureSample(tex0, samp0, clamp(env_uv, vec2<f32>(0.02), vec2<f32>(0.98))).rgb;
    let raw_jewel = mix(tex_base, tex_env, 0.40);
    // Boost chromatic richness slightly so translucent gems stay vivid and jewel-like
    let jewel_luma = dot(raw_jewel, vec3<f32>(0.299, 0.587, 0.114));
    let jewel_vivid = clamp(mix(vec3<f32>(jewel_luma), raw_jewel, 1.25), vec3<f32>(0.02), vec3<f32>(1.5));
    let vertex_light = max(in.color.rgb, vec3<f32>(0.55));
    let jewel_tint = jewel_vivid / max(max(jewel_vivid.r, max(jewel_vivid.g, jewel_vivid.b)), 0.05);

    // Physical Fresnel from index of refraction (F0 ~ 0.06 at IOR 1.65)
    let r0 = (ior - 1.0) / (ior + 1.0);
    let f0 = r0 * r0;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndv, 3.6), f0, 0.92);

    // Screen-space optical refraction of the opaque scene directly behind the crystal
    // with subtle RGB chromatic dispersion across tilted facets.
    let screen_uv = in.clip.xy * pass_data.screen.zw;
    let refr_dir = refract(-view, normal, 1.0 / ior);
    let bend = refr_dir + view;
    let bend_screen = vec2<f32>(
        dot(bend, pass_data.view_right.xyz),
        -dot(bend, pass_data.view_up.xyz),
    );
    let dist_scale = clamp(0.055 / clamp(dist * 0.13, 0.45, 4.2), 0.004, 0.048);
    let offset = bend_screen * dist_scale * (1.0 + 0.45 * (1.0 - ndv));
    let disp = dispersion * 0.28;
    let uv_r = clamp(screen_uv + offset * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + offset * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
    let bg_r = textureSampleLevel(scene_bg, linear_clamp, uv_r, 0.0).r;
    let bg_g = textureSampleLevel(scene_bg, linear_clamp, uv_g, 0.0).g;
    let bg_b = textureSampleLevel(scene_bg, linear_clamp, uv_b, 0.0).b;
    let refracted_bg = vec3<f32>(bg_r, bg_g, bg_b);

    // Tinted glass transmission: clearer through the centre of facets, deeper colour
    // along grazing crystal thickness.
    let absorption_tint = mix(vec3<f32>(1.0), jewel_tint, 0.58 + 0.28 * (1.0 - ndv));
    let transmitted = refracted_bg * absorption_tint;
    let trans_weight = clamp(base_transparency * (0.45 + 0.65 * pow(ndv, 0.65)) * (1.0 - fresnel), 0.05, 0.72);

    // Faceted crystal body + internal back-facet bounce ("inner fire")
    let key_dir = normalize(vec3<f32>(0.36, -0.26, 0.90));
    let rim_dir = normalize(vec3<f32>(-0.58, 0.46, 0.67));
    let cam_sparkle_dir = normalize(view + pass_data.view_up.xyz * 0.52 + pass_data.view_right.xyz * 0.34);

    let ndl_key = max(dot(normal, key_dir), 0.0);
    let ndl_rim = max(dot(normal, rim_dir), 0.0);
    // Internal bounce: simulate light entering the opposite facet and bouncing back out
    let back_bounce = pow(clamp(dot(refr_dir, -key_dir) * 0.5 + 0.5, 0.0, 1.0), 3.0) * 0.42
        + pow(clamp(dot(refr_dir, -rim_dir) * 0.5 + 0.5, 0.0, 1.0), 2.5) * 0.24;
    let facet_shade = 0.56 + 0.48 * ndl_key + 0.20 * ndl_rim + back_bounce;
    let crystal_body = jewel_vivid * vertex_light * facet_shade;

    // Glossy Fresnel sky/environment reflection along oblique facet edges
    let sky_tint = mix(camera.background.rgb, vec3<f32>(0.85, 0.92, 1.0), 0.65);
    let env_refl = mix(jewel_tint * 0.65 + sky_tint * 0.45, vec3<f32>(1.0, 0.98, 0.94), clamp(refl.z * 0.6 + 0.4, 0.0, 1.0));

    // Multi-lobe razor-sharp crystal specular glints (HDR values > 1.0 trigger subtle bloom)
    let h_key = normalize(key_dir + view);
    let h_cam = normalize(cam_sparkle_dir + view);
    let h_rim = normalize(rim_dir + view);
    let cam_sparkle_dir2 = normalize(view + pass_data.view_up.xyz * 0.42 - pass_data.view_right.xyz * 0.46);
    let h_cam2 = normalize(cam_sparkle_dir2 + view);
    let spec_key = pow(max(dot(normal, h_key), 0.0), 220.0) * 3.4 + pow(max(dot(normal, h_key), 0.0), 38.0) * 0.58;
    let spec_cam = pow(max(dot(normal, h_cam), 0.0), 160.0) * 2.15 + pow(max(dot(normal, h_cam), 0.0), 28.0) * 0.36;
    let spec_cam2 = pow(max(dot(normal, h_cam2), 0.0), 140.0) * 1.35 + pow(max(dot(normal, h_cam2), 0.0), 26.0) * 0.22;
    let spec_rim = pow(max(dot(normal, h_rim), 0.0), 110.0) * 1.25;
    let facet_edge_glint = pow(1.0 - ndv, 3.0) * 0.48;
    let spec_color = mix(vec3<f32>(1.0, 0.99, 0.96), jewel_tint, 0.18);
    let specular = spec_color * (spec_key + spec_cam + spec_cam2 + spec_rim + facet_edge_glint) * spec_strength;

    // Combine glassy refraction, saturated crystal body, Fresnel edge reflection, and specular fire
    let interior = mix(crystal_body, transmitted, trans_weight);
    var rgb = mix(interior, env_refl, fresnel * 0.82) + specular;
    rgb = mix(rgb, camera.fog_color.rgb, fog_amount(in.world));
    return vec4<f32>(rgb, 1.0);
}
