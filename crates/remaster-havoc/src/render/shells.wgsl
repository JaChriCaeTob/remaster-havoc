// 3D Instanced Shell Grass, Moss, & Plush Velvet (`render/shells.rs`).
//
// Uses 4× MSAA alpha-to-coverage with screen-space derivative (`fwidth`)
// Nyquist anti-aliasing, curved anisotropic grass blades (instead of circular
// floating dots), grazing-angle slice bridging, wind gust waves, per-pixel
// Rayman footstep parting + helicopter-hair downdraft, root-to-tip AO,
// painterly meadow color variation, and backlit blade translucency.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    time: vec4<f32>,
    fog_color: vec4<f32>,
    fog: vec4<f32>,
    background: vec4<f32>,
    clip: vec4<f32>,
    wind_steady: vec4<f32>,
    wind_extra: vec4<f32>,
    wind_gusts: array<vec4<f32>, 16>,
};

struct Material {
    scroll: vec4<f32>,
    params: vec4<u32>,
    water: vec4<f32>,
    water2: vec4<f32>,
    wind: vec4<f32>,
    offset: vec4<f32>,
};

struct Shadow {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
    sun: vec4<f32>,
    world_view_proj: mat4x4<f32>,
    world_params: vec4<f32>,
};

struct ShellUniform {
    // x = max height, y = blade density, z = taper, w = active shell count (f32)
    params: vec4<f32>,
    // xyz = sunlit tip tint, w = velvet mode (1.0 = velvet carpet, 0.0 = grass/moss)
    tip_velvet: vec4<f32>,
    // xyz = player world pos, w = helicopter downdraft intensity (0..1)
    player: vec4<f32>,
    // xyz = sun to-light dir, w = sway amplitude
    sun_sway: vec4<f32>,
    // x = player_active (0 or 1), yzw = reserved
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(2) @binding(0) var<uniform> shadow: Shadow;
@group(2) @binding(1) var shadow_map: texture_depth_2d;
@group(2) @binding(2) var shadow_sampler: sampler_comparison;
@group(2) @binding(6) var world_shadow_map: texture_depth_2d;
@group(3) @binding(0) var<uniform> shell_u: ShellUniform;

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
    @location(3) base_xy: vec2<f32>,
    @location(4) normal: vec3<f32>,
    // x = normalized shell height h (0..1), y = unextruded terrain base Z, z = dist_fade (0..1)
    @location(5) shell_info: vec3<f32>,
};

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + vec2<f32>(45.32));
    return fract(d * (q.x + q.y));
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let n = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(n) * 43758.5453);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn wind_push(xy: vec2<f32>, time: f32) -> vec2<f32> {
    var push = vec2<f32>(0.0);
    if (camera.wind_steady.w > 0.0) {
        let dir = camera.wind_steady.xy;
        let perp = vec2<f32>(-dir.y, dir.x);
        let along = dot(xy, dir);
        let across = dot(xy, perp);
        let s = camera.wind_steady.z;
        let swell = sin(along * 0.14 - time * 1.9 + noise2(xy * 0.08) * 2.5) * 0.5 + 0.5;
        let wave = (0.35 + 0.65 * swell) * s;
        push += dir * wave + perp * (sin(across * 0.22 + time * 1.4) * 0.22 * s);
        for (var i = 0; i < 8; i = i + 1) {
            let a = camera.wind_gusts[i * 2];
            if (a.z <= 0.0) {
                continue;
            }
            let b = camera.wind_gusts[i * 2 + 1];
            let gdir = vec2<f32>(cos(a.w), sin(a.w));
            let gperp = vec2<f32>(-gdir.y, gdir.x);
            let rel = xy - a.xy;
            let u = -dot(rel, gdir) / max(b.x, 1.0);
            let c = dot(rel, gperp) / max(b.y, 1.0);
            let env = exp(-c * c) * exp(-max(u, 0.0) * 2.0) * step(-0.25, u);
            push += gdir * (a.z * env * 0.85);
        }
    } else {
        push = vec2<f32>(
            sin(time * 1.1 + xy.x * 0.25 + xy.y * 0.18),
            cos(time * 0.95 + xy.y * 0.22 - xy.x * 0.16),
        ) * 0.16;
    }
    return push / (1.0 + 0.45 * length(push));
}

fn fog_amount(world: vec3<f32>) -> f32 {
    if (camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let d = length(world - camera.eye.xyz);
    let span = max(camera.fog.y - camera.fog.x, 0.001);
    let t = clamp((d - camera.fog.x) / span, 0.0, 1.0);
    return mix(camera.fog.z, camera.fog.w, t);
}

fn shadow_at(world: vec3<f32>, baked_luma: f32) -> f32 {
    var vis = 1.0;
    let strength = shadow.params.x;
    if (strength > 0.0) {
        let p = shadow.view_proj * vec4<f32>(world, 1.0);
        let ndc = p.xyz / p.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
        let depth = ndc.z - shadow.params.z;
        let inside = edge > 0.0 && ndc.z > 0.0 && ndc.z < 1.0;
        let lit = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), clamp(depth, 0.0, 1.0));
        let fade = smoothstep(0.0, 0.08, edge);
        let cover = select(0.0, (1.0 - lit) * fade * strength, inside);
        vis = min(vis, 1.0 - cover);
    }
    let ws = shadow.world_params.x;
    if (ws > 0.001 && baked_luma > 0.28) {
        let wp = shadow.world_view_proj * vec4<f32>(world + vec3<f32>(0.0, 0.0, 0.20), 1.0);
        let wuv = vec2<f32>(wp.x * 0.5 + 0.5, 0.5 - wp.y * 0.5);
        let wedge = min(min(wuv.x, 1.0 - wuv.x), min(wuv.y, 1.0 - wuv.y));
        if (wedge > 0.0 && wp.z > 0.0 && wp.z < 1.0) {
            let rz = clamp(wp.z - shadow.world_params.z, 0.0, 1.0);
            // Comparison sampler uses hardware 2×2 bilinear PCF per tap
            let lit = textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(wuv, vec2<f32>(0.0), vec2<f32>(1.0)), rz);
            let occl = 1.0 - lit;
            let wfade = smoothstep(0.0, 0.12, wedge) * smoothstep(0.28, 0.72, baked_luma);
            vis = min(vis, 1.0 - ws * occl * wfade);
        }
    }
    return vis;
}

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    var out: VertexOut;
    let shell_count = max(shell_u.params.w, 1.0);
    // Concentrate lower slices slightly closer to ground (pow 1.15) to hide grazing gaps
    let lin_h = (f32(inst) + 0.85) / (shell_count + 0.15);
    let h = pow(lin_h, 1.12);
    let is_velvet = shell_u.tip_velvet.w > 0.5;
    let max_height = select(min(shell_u.params.x * 0.42, 0.16), shell_u.params.x, is_velvet);
    let sway = shell_u.sun_sway.w;

    let nlen = length(v.normal);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), v.normal / max(nlen, 1e-5), nlen > 1e-4);
    let dist_eye = length(camera.eye.xyz - v.position);
    let dist_fade = 1.0 - smoothstep(20.0, 34.0, dist_eye);
    let slope_w = select(smoothstep(0.68, 0.90, n.z), 1.0, is_velvet);

    var bend = vec2<f32>(0.0);
    let time = camera.time.x;

    if (!is_velvet && dist_fade > 0.001) {
        let wp = wind_push(v.position.xy, time);
        let flutter = vec2<f32>(
            sin(time * 2.6 + v.position.x * 1.05 + v.position.y * 0.72),
            cos(time * 2.2 + v.position.y * 0.95 - v.position.x * 0.82),
        ) * 0.065;
        bend += (wp + flutter) * (sway * h * h * max_height * 1.75);
    }

    let lift = max_height * h * dist_fade * slope_w;
    let pos = v.position + n * lift + vec3<f32>(bend, 0.0);

    out.clip = camera.view_proj * vec4<f32>(pos, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0 + material.offset.xy;
    out.world = pos;
    out.base_xy = v.position.xy;
    out.normal = n;
    out.shell_info = vec3<f32>(h, v.position.z, dist_fade);
    return out;
}

// Evaluates one anti-aliased curved anisotropic blade layer at world-space `xy`.
// Returns `vec2(smooth_coverage, clump_hue_seed)` so blades curve cohesively across
// shells and never stair-step or shimmer at mid-distance.
fn blade_layer_aa(xy: vec2<f32>, h: f32, taper: f32, scale: f32, fp: f32, grazing: f32) -> vec2<f32> {
    let p = xy * scale;
    let cell = floor(p);
    let f = fract(p);
    let rnd = hash22(cell);
    let hue = hash21(cell + vec2<f32>(19.7, 7.3));

    // Per-blade random lean direction + curved parabolic stalk drift across slices
    let ang = rnd.x * 6.2831853;
    let lean = vec2<f32>(cos(ang), sin(ang));
    let perp = vec2<f32>(-lean.y, lean.x);
    let center = vec2<f32>(0.24, 0.24) + rnd * 0.52 + lean * (h * h * 0.24);
    let rel = f - center;

    // Anisotropic ribbon cross-section (slender blade profile instead of round pillar)
    let along = dot(rel, lean) * 0.78;
    let across = dot(rel, perp) * 1.48;
    let d = length(vec2<f32>(along, across));

    let max_h = 0.42 + 0.58 * hue;
    let h_frac = clamp(h / max(max_h, 0.05), 0.0, 1.0);
    // Broaden slightly at low grazing angles to seal horizontal gaps between slices
    let grazing_fill = grazing * (1.0 - h_frac) * 0.14;
    let radius = mix(0.52, 0.04, pow(h_frac, taper)) + grazing_fill;

    // Analytical screen-space AA width + Nyquist distance transition (eliminates shimmer!)
    let cell_fp = fp * scale;
    let aa = max(cell_fp * 0.72, 0.065);
    let radial_cov = 1.0 - smoothstep(radius - aa, radius + aa, d);
    let tip_cov = 1.0 - smoothstep(max_h - 0.14, max_h + 0.04, h);
    let blade_cov = radial_cov * tip_cov;

    // When individual blades become sub-pixel in the distance, smoothly filter into
    // a soft continuous lush turf cover instead of high-frequency flickering dots.
    let nyq = smoothstep(0.32, 1.15, cell_fp);
    let avg_cov = clamp((1.0 - h * 0.88) * 0.78, 0.0, 1.0);
    return vec2<f32>(mix(blade_cov, avg_cov, nyq), hue);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Compute derivatives BEFORE any control flow or discard for clean uniform quads
    let fp = max(length(dpdx(in.base_xy)), length(dpdy(in.base_xy)));
    let tex = textureSample(tex0, samp0, in.uv0);

    let h = in.shell_info.x;
    let base_z = in.shell_info.y;
    let dist_fade = in.shell_info.z;
    if (dist_fade < 0.02) {
        discard;
    }

    let view = normalize(camera.eye.xyz - in.world);
    let n = normalize(in.normal);
    let ndv = clamp(abs(dot(n, view)), 0.0, 1.0);
    let grazing = 1.0 - smoothstep(0.14, 0.56, ndv);

    let is_velvet = shell_u.tip_velvet.w > 0.5;
    let density = shell_u.params.y;
    let taper = shell_u.params.z;
    var flatten = 0.0;
    var alpha = 1.0;
    var blade_hue = 0.5;

    if (is_velvet) {
        let p = in.base_xy * density;
        let cell = floor(p);
        let f = fract(p) - vec2<f32>(0.5);
        let fh = 0.45 + 0.55 * hash21(cell);
        let rad = mix(0.50, 0.12, pow(h, taper));
        let aa = max(fp * density * 0.7, 0.06);
        let cov = (1.0 - smoothstep(rad - aa, rad + aa, length(f))) * (1.0 - smoothstep(fh - 0.12, fh + 0.04, h));
        let nyq = smoothstep(0.35, 1.1, fp * density);
        alpha = mix(cov, 1.0 - h * 0.65, nyq) * dist_fade;
    } else {
        // Strict greenery mask: keep lush moss/turf ONLY on genuinely green texels so
        // stone flagstones, dirt paths, and wooden planks stay razor-sharp with zero fuzzy ghosting.
        let green_excess = tex.g - max(tex.r * 0.96, tex.b * 0.94);
        let turf_keep = smoothstep(0.015, 0.085, green_excess) * smoothstep(0.14, 0.30, tex.g);
        if (turf_keep < 0.05) {
            discard;
        }

        // Exact per-pixel circular Rayman footstep parting + helicopter-hair downdraft
        var sample_xy = in.base_xy;
        var h_scale = 1.0;
        if (shell_u.flags.x > 0.5) {
            let d_xy = in.base_xy - shell_u.player.xy;
            let r2 = dot(d_xy, d_xy);
            if (r2 < 18.5) {
                let r_xy = sqrt(r2);
                let rad_dir = select(vec2<f32>(1.0, 0.0), d_xy / max(r_xy, 1e-4), r_xy > 1e-3);
                let dz_foot = abs(base_z - shell_u.player.z);
                if (r_xy < 1.55 && dz_foot < 1.65) {
                    let z_w = 1.0 - smoothstep(0.65, 1.65, dz_foot);
                    let core_w = (1.0 - smoothstep(0.20, 0.58, r_xy)) * z_w;
                    let ring_w = (1.0 - smoothstep(0.32, 1.48, r_xy)) * z_w;
                    flatten = max(flatten, ring_w * 0.90);
                    h_scale = min(h_scale, clamp(1.0 - core_w * 0.96 - ring_w * 0.24, 0.02, 1.0));
                    let push = ring_w * (1.0 - core_w * 0.30) * h * shell_u.params.x * 1.75;
                    sample_xy -= rad_dir * push;
                }
                let heli = shell_u.player.w;
                let dz_heli = shell_u.player.z - base_z;
                if (heli > 0.05 && dz_heli > -0.4 && dz_heli < 5.2 && r_xy < 4.2) {
                    let h_fall = 1.0 - smoothstep(1.4, 5.2, max(dz_heli, 0.0));
                    let r_fall = (1.0 - smoothstep(0.4, 4.2, r_xy)) * smoothstep(0.05, 0.45, r_xy);
                    let blast = heli * h_fall * r_fall;
                    let swirl = vec2<f32>(-rad_dir.y, rad_dir.x);
                    let pulse = 0.78 + 0.22 * sin(camera.time.x * 18.0 - r_xy * 3.5);
                    flatten = max(flatten, blast * 0.72 * pulse);
                    h_scale = min(h_scale, clamp(1.0 - blast * 0.45 * pulse, 0.14, 1.0));
                    sample_xy -= (rad_dir * 0.82 + swirl * 0.58) * (blast * pulse * h * shell_u.params.x * 1.95);
                }
            }
        }

        // Modulate grass height naturally by texture greenery & soft macro meadow clumps
        let turf_mask = clamp((tex.g - max(tex.r, tex.b) * 0.68) * 2.8 + 0.58, 0.36, 1.08);
        let clump = 0.74 + 0.36 * noise2(sample_xy * 0.44);
        let h_eff = h / clamp(turf_mask * clump * h_scale, 0.03, 1.16);

        // Two rotated overlapping anti-aliased curved blade layers
        let b1 = blade_layer_aa(sample_xy, h_eff, taper, density * 0.54, fp, grazing);
        let rot = vec2<f32>(sample_xy.x * 0.8 - sample_xy.y * 0.6, sample_xy.x * 0.6 + sample_xy.y * 0.8);
        let b2 = blade_layer_aa(rot + vec2<f32>(11.3, 5.7), h_eff, taper, density * 0.82, fp, grazing);

        let blades = max(b1.x, b2.x * 0.94);
        blade_hue = select(b2.y, b1.y, b1.x >= b2.x * 0.94);
        // Subtle moss/turf undercoat on the lowest shell prevents sparse "floating stripe" gaps
        let undercoat = (1.0 - smoothstep(0.12, 0.34, h_eff)) * (0.48 + 0.32 * grazing);
        alpha = max(blades, undercoat) * turf_keep * dist_fade;
    }

    if (alpha < 0.05) {
        discard;
    }

    let sun_dir = normalize(shell_u.sun_sway.xyz);
    let baked_luma = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let shadow_vis = shadow_at(in.world, baked_luma);

    // Rich velvety root-to-tip AO & painterly warm/cool per-blade tinting
    let root_ao = mix(0.54, 1.24, pow(h, 0.68));
    let baked = max(in.color.rgb, vec3<f32>(0.22));
    var rgb = tex.rgb * baked * root_ao;

    if (is_velvet) {
        let sheen = pow(1.0 - ndv, 2.3) * 0.36 * (0.4 + 0.6 * h);
        rgb = rgb * mix(vec3<f32>(0.96), vec3<f32>(1.0) + (shell_u.tip_velvet.rgb - vec3<f32>(0.5)) * 0.45, h * 0.55) + tex.rgb * sheen;
    } else {
        // Subtle painterly blade variation (rich emerald shade vs sun-warmed golden tips)
        let hue_shift = mix(vec3<f32>(0.92, 1.02, 0.94), vec3<f32>(1.08, 1.03, 0.88), blade_hue);
        let tip_tint = mix(vec3<f32>(0.94, 0.98, 0.94), shell_u.tip_velvet.rgb, h * 0.72);
        let sun_wrap = clamp((dot(n, sun_dir) + 0.52) / 1.52, 0.0, 1.0);
        // Warm translucent backlit sun glow through curved grass tips
        let back_sun = pow(clamp(dot(-view, sun_dir), 0.0, 1.0), 3.0) * h * 0.42 * shadow_vis;
        let rim = pow(1.0 - ndv, 2.5) * 0.14 * h;
        let trample_shade = mix(1.0, 0.76, flatten * (1.0 - h * 0.4));
        rgb = rgb * hue_shift * tip_tint * trample_shade * (0.82 + 0.24 * sun_wrap)
            + rgb * (back_sun + rim) * vec3<f32>(1.18, 1.14, 0.72);
    }

    rgb *= shadow_vis;
    let fog = fog_amount(in.world);
    rgb = mix(rgb, camera.fog_color.rgb, fog);
    // Output smooth anti-aliased coverage in `alpha` for 4× MSAA alpha-to-coverage
    return vec4<f32>(rgb, clamp(alpha, 0.0, 1.0));
}
