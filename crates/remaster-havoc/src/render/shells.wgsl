// 3D Instanced Shell Grass, Moss, & Plush Velvet (`render/shells.rs`).
//
// Extrudes upward-facing turf/carpet triangles along smooth normals into
// 3..8 adaptive instanced layers with wind gust waves, interactive Rayman foot
// trample + helicopter-hair radial downdraft, root-to-tip AO, backlit blade SSS,
// and dynamic character shadows.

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
};

struct ShellUniform {
    // x = max height, y = blade density, z = taper, w = active shell count (f32)
    params: vec4<f32>,
    // xyz = sunlit tip tint, w = velvet mode (1.0 = velvet carpet, 0.0 = grass/moss)
    tip_velvet: vec4<f32>,
    // xyz = player world pos, w = helicopter downdraft intensity (0..1)
    player: vec4<f32>,
    // xyz = sun to-light dir, w = sway * (player_active sign encoded? no: sway in z? let's use x/y/z = sun, w = sway)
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
        // Gentle idle meadow air drift even in calm climates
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

fn shadow_at(world: vec3<f32>) -> f32 {
    let strength = shadow.params.x;
    if (strength <= 0.0) {
        return 1.0;
    }
    let p = shadow.view_proj * vec4<f32>(world, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let depth = ndc.z - shadow.params.z;
    let inside = edge > 0.0 && ndc.z > 0.0 && ndc.z < 1.0;
    let lit = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), clamp(depth, 0.0, 1.0));
    let fade = smoothstep(0.0, 0.08, edge);
    let cover = select(0.0, (1.0 - lit) * fade * strength, inside);
    return 1.0 - cover;
}

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    var out: VertexOut;
    let shell_count = max(shell_u.params.w, 1.0);
    let h = (f32(inst) + 1.0) / shell_count;
    let max_height = shell_u.params.x;
    let is_velvet = shell_u.tip_velvet.w > 0.5;
    let sway = shell_u.sun_sway.w;

    let nlen = length(v.normal);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), v.normal / max(nlen, 1e-5), nlen > 1e-4);
    let dist_eye = length(camera.eye.xyz - v.position);
    let dist_fade = 1.0 - smoothstep(22.0, 36.0, dist_eye);
    let slope_w = select(smoothstep(0.68, 0.90, n.z), 1.0, is_velvet);

    var bend = vec2<f32>(0.0);
    let time = camera.time.x;

    if (!is_velvet && dist_fade > 0.001) {
        // Rolling macro wind gusts + gentle micro-flutter (smooth across coarse terrain triangles;
        // fine player footstep parting & helicopter downdraft run per-pixel in `fs_main` so
        // coarse terrain edges never create straight flattened strips or dead zones).
        let wp = wind_push(v.position.xy, time);
        let flutter = vec2<f32>(
            sin(time * 2.8 + v.position.x * 1.15 + v.position.y * 0.75),
            cos(time * 2.4 + v.position.y * 1.05 - v.position.x * 0.85),
        ) * 0.08;
        bend += (wp + flutter) * (sway * h * h * max_height * 1.9);
    }

    let lift = max_height * h * dist_fade * slope_w;
    let pos = v.position + n * lift + vec3<f32>(bend, 0.0);

    out.clip = camera.view_proj * vec4<f32>(pos, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0 + material.offset.xy;
    out.world = pos;
    // Keep blade pattern anchored to original world XY minus wind shear so blades bend smoothly
    out.base_xy = v.position.xy;
    out.normal = n;
    out.shell_info = vec3<f32>(h, v.position.z, dist_fade);
    return out;
}

// Evaluates one jittered multi-blade grass layer at world-space `xy`, returning max blade height (0..1).
fn blade_layer(xy: vec2<f32>, h: f32, taper: f32, scale: f32) -> f32 {
    let p = xy * scale;
    let cell = floor(p);
    let f = fract(p);
    let rnd = hash22(cell);
    // Jittered clump center inside each cell (prevents any visible grid)
    let center = vec2<f32>(0.22, 0.22) + rnd * 0.56;
    let d = length(f - center);
    // Random blade height & broad base tapering cleanly to a pointed tip
    let max_h = 0.36 + 0.64 * hash21(cell + vec2<f32>(19.7, 7.3));
    let radius = mix(0.46, 0.03, pow(clamp(h / max(max_h, 0.05), 0.0, 1.0), taper));
    return select(0.0, max_h, d < radius && h <= max_h);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let h = in.shell_info.x;
    let base_z = in.shell_info.y;
    let dist_fade = in.shell_info.z;
    if (dist_fade < 0.02) {
        discard;
    }

    let tex = textureSample(tex0, samp0, in.uv0);
    let is_velvet = shell_u.tip_velvet.w > 0.5;
    let density = shell_u.params.y;
    let taper = shell_u.params.z;
    var flatten = 0.0;

    if (is_velvet) {
        // Dense plush woven carpet fibers
        let p = in.base_xy * density;
        let cell = floor(p);
        let f = fract(p) - vec2<f32>(0.5);
        let fh = 0.45 + 0.55 * hash21(cell);
        let rad = mix(0.48, 0.10, pow(h, taper));
        if (length(f) > rad || h > fh) {
            discard;
        }
    } else {
        // Reject non-turf rock/cliff edges baked into blended ground textures
        if (tex.b > tex.g * 1.08 && tex.g < 0.45) {
            discard;
        }

        // Exact per-pixel circular Rayman footstep parting + helicopter-hair swirling downdraft.
        // Fast squared-distance early-out skips >95% of meadow pixels in 2 ALU ops.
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
                    // Directly under Rayman's shoes: crush blades cleanly to ground (no sneaker clipping)
                    let core_w = (1.0 - smoothstep(0.20, 0.58, r_xy)) * z_w;
                    // Circular parting collar: blades bend smoothly radially outward away from boots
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

        // Modulate grass height naturally by texture turf color so dirt patches stay shorter
        let turf_mask = clamp((tex.g - max(tex.r, tex.b) * 0.70) * 3.0 + 0.56, 0.34, 1.08);
        // Subtle macro clumpiness (patches of taller meadow tufts)
        let clump = 0.76 + 0.34 * noise2(sample_xy * 0.48);
        let h_eff = h / clamp(turf_mask * clump * h_scale, 0.02, 1.15);

        // Two rotated overlapping painterly blade layers for lush fullness
        let b1 = blade_layer(sample_xy, h_eff, taper, density * 0.58);
        let rot = vec2<f32>(sample_xy.x * 0.8 - sample_xy.y * 0.6, sample_xy.x * 0.6 + sample_xy.y * 0.8);
        let b2 = blade_layer(rot + vec2<f32>(11.3, 5.7), h_eff, taper, density * 0.86);
        if (max(b1, b2) <= 0.0) {
            discard;
        }
    }

    let view = normalize(camera.eye.xyz - in.world);
    let n = normalize(in.normal);
    let sun_dir = normalize(shell_u.sun_sway.xyz);
    let shadow_vis = shadow_at(in.world);

    // Match the rich luminance of `level.wgsl` terrain while preserving root-to-tip depth
    let root_ao = mix(0.68, 1.32, pow(h, 0.62));
    let baked = max(in.color.rgb, vec3<f32>(0.22));
    var rgb = tex.rgb * baked * root_ao;

    if (is_velvet) {
        // Charlie/velvet plush grazing sheen
        let ndv = clamp(dot(n, view), 0.0, 1.0);
        let sheen = pow(1.0 - ndv, 2.3) * 0.36 * (0.4 + 0.6 * h);
        rgb = rgb * mix(vec3<f32>(0.96), vec3<f32>(1.0) + (shell_u.tip_velvet.rgb - vec3<f32>(0.5)) * 0.45, h * 0.55) + tex.rgb * sheen;
    } else {
        // Sunlit luminous meadow tips (brighter than base turf, never darkening it!) + backlit SSS
        let tip_boost = mix(vec3<f32>(0.96, 1.00, 0.94), vec3<f32>(1.02, 1.04, 0.92) + shell_u.tip_velvet.rgb * 0.42, h * h);
        let back_sun = pow(clamp(dot(view, normalize(-sun_dir + n * 0.4)), 0.0, 1.0), 2.6) * shadow_vis;
        let top_sun = clamp(dot(n, sun_dir) * 0.5 + 0.5, 0.35, 1.0) * shadow_vis;
        let sss = tex.rgb * baked * shell_u.tip_velvet.rgb * (back_sun * 0.55 + 0.24 * top_sun) * (h * h);
        let trample_lift = 1.0 + flatten * 0.08;
        rgb = rgb * tip_boost * (0.86 + 0.22 * shadow_vis) * trample_lift + sss;
    }

    let fog = fog_amount(in.world);
    let fog_rgb = camera.fog_color.rgb;
    rgb = mix(rgb, fog_rgb, fog);
    return vec4<f32>(rgb, 1.0);
}
