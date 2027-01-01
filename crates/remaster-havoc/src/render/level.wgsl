// Static level geometry: up to two texture layers, baked per-vertex light.
// Colours are combined in gamma space, as the original renderer did.

struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // x: seconds since the level was shown
    time: vec4<f32>,
    // rgb: fog colour, a: 1 with fog
    fog_color: vec4<f32>,
    // near, far, amount at near, amount from far on
    fog: vec4<f32>,
    background: vec4<f32>,
    // xyz: normal, w: distance; points with dot(normal, p) < distance are
    // cut away (reflection pass); a zero normal keeps everything
    clip: vec4<f32>,
    // The wind (wind.rs). steady: xy direction, z strength, w 1 when blowing.
    // extra: x turbulence. gusts: per gust two vectors; xy centre of the
    // front, z amplitude, w direction (radians); x length, y width, z seed
    wind_steady: vec4<f32>,
    wind_extra: vec4<f32>,
    wind_gusts: array<vec4<f32>, 16>,
    // Up to 4 nearby visible non-lava/non-acid water XY footprints [lo.x, lo.y, hi.x, hi.y]
    // and their surface heights `water_zs` (< -1e8 means unused).
    water_boxes: array<vec4<f32>, 4>,
    water_zs: vec4<f32>,
    // Exact triangle-rasterized horizontal water coverage SDF bounds [min_x, min_y, inv_span_x, inv_span_y].
    water_mask_rect: vec4<f32>,
};

struct Material {
    // xy: layer 0 scroll per second (u, v), zw: layer 1
    scroll: vec4<f32>,
    // x: layer count, y: layer 1 operation,
    // z: blending (0 none or cut-out, 1 additive, 2 alpha), w: 1 when the
    // surface takes no shadows (characters)
    params: vec4<u32>,
    // modern water (see water.wgsl)
    water: vec4<f32>,
    water2: vec4<f32>,
    // plants: x how far they bend, y how much the leaves shake; 0 = still
    wind: vec4<f32>,
    // xy: where a script put layer 0's texture (FixeDecalageTexture),
    // z: snow sparkle, w: Modern reflection-mask scale (`1.0` default, `< 1.0` rough stone)
    offset: vec4<f32>,
    // Per-sector fog override: rgb = sector fog colour,
    // a = 0.0 inherit camera fog, > 0.5 use this sector's fog, < -0.5 disable fog (virtual skybox).
    fog_color: vec4<f32>,
    // near, far, blend_near, blend_far when fog_color.a > 0.5
    fog_params: vec4<f32>,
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

// Shadows of characters & static world/foliage (shadow.rs)
struct Shadow {
    view_proj: mat4x4<f32>,
    // x: how much light a character shadow takes away (0: none), y: one texel, z: bias
    params: vec4<f32>,
    // xyz: sun travel direction, w: depth span (far - near) in world units
    sun: vec4<f32>,
    // Static world + wind-swaying foliage sun shadow cascade
    world_view_proj: mat4x4<f32>,
    // x: world shadow strength (0: off), y: 1 / WORLD_MAP_SIZE, z: depth bias, w: depth span
    world_params: vec4<f32>,
};
@group(2) @binding(0) var<uniform> shadow: Shadow;
@group(2) @binding(1) var shadow_map: texture_depth_2d;
@group(2) @binding(2) var shadow_sampler: sampler_comparison;
// Interactive snow / sand / mud deformation heightfield & non-permanent cobweb tears (deform.rs)
struct DeformInfo {
    // xy = field world min corner, z = world span, w = 1 when active else 0
    rect: vec4<f32>,
    // Up to 8 active cobweb tears/pushes: xyz = world pos, w = strength (0..1, slowly self-heals)
    tear_pos: array<vec4<f32>, 8>,
    // xyz = push velocity direction, w = tear radius
    tear_dir: array<vec4<f32>, 8>,
    // Up to 2 bouncy spider-web trampoline radial waves: xyz = impact pos, w = age_secs (< 0 inactive)
    web_wave_pos: array<vec4<f32>, 2>,
    // x = amplitude, y = radius, zw = unused
    web_wave_amp: array<vec4<f32>, 2>,
};
@group(2) @binding(3) var<uniform> deform_info: DeformInfo;
@group(2) @binding(4) var deform_tex: texture_2d<f32>;
@group(2) @binding(5) var deform_samp: sampler;
@group(2) @binding(6) var world_shadow_map: texture_depth_2d;
// World-space CPU-baked sky-exposure heightmap for sky-occluded rain puddles & wet stone (rain.rs)
struct RainInfo {
    rect: vec4<f32>,
    params: vec4<f32>,
};
@group(2) @binding(7) var<uniform> rain_info: RainInfo;
@group(2) @binding(8) var rain_map: texture_2d<f32>;
// Exact triangle-rasterized signed shoreline distance field for horizontal liquid water (level.rs)
@group(2) @binding(9) var water_mask: texture_2d<f32>;

// The levels' point lights (lights.rs): a grid of cells that list the lights
// reaching them, and the shadow maps of the nearest few (light_pass.rs)
struct LightGrid {
    // xyz: the grid's low corner, w: a cell's width
    origin_cell: vec4<f32>,
    // xyz: cells in each direction
    dims: vec4<u32>,
    // x: how strongly the lights shine (0: off), y: the share of baked light that stays
    look: vec4<f32>,
};
struct PointLight {
    // xyz: where, w: radius of full strength
    position_near: vec4<f32>,
    // rgb: colour, w: reach
    color_far: vec4<f32>,
    // xyz: low corner of its sector's box, w: intensity
    lo_intensity: vec4<f32>,
    hi: vec4<f32>,
};
struct PointShadows {
    // per slot: x the light's index, y smooth shadow weight (0..1)
    slots: array<vec4<f32>, 12>,
    // per slot six faces: +x -x +y -y +z -z
    faces: array<mat4x4<f32>, 72>,
    // Up to 4 transient real-time dynamic lights (explosions, shockwaves, shield flares):
    // xyz = world position, w = reach radius (<= 0 off)
    dyn_pos_radius: array<vec4<f32>, 4>,
    // rgb = HDR colour, w = intensity
    dyn_color_intensity: array<vec4<f32>, 4>,
};
@group(3) @binding(0) var<uniform> light_grid: LightGrid;
@group(3) @binding(1) var<storage, read> point_lights: array<PointLight>;
@group(3) @binding(2) var<storage, read> light_cells: array<vec2<u32>>;
@group(3) @binding(3) var<storage, read> light_indices: array<u32>;
@group(3) @binding(4) var<uniform> point_shadows: PointShadows;
@group(3) @binding(5) var point_shadow_maps: texture_depth_2d_array;
@group(3) @binding(6) var point_shadow_sampler: sampler_comparison;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    // how much of layer 0 and layer 1 shows at this vertex
    @location(4) weights: vec2<f32>,
    // plants in the wind (foliage.rs): height 0..1, height in units, piece
    // seed, distance from the piece's centre
    @location(5) wind: vec4<f32>,
    // smooth world-space vertex normal (zero falls back to geometric face normal)
    @location(6) normal: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) weights: vec2<f32>,
    @location(4) world: vec3<f32>,
    @location(5) normal: vec3<f32>,
    // characters: x = dynamic wetness (0..1), y = skin/fabric SSS hint
    // cobwebs: [free_left, free_right, free_bottom, free_top] (1 = floating in mid-air, 0 = anchored to wall)
    @location(6) extra: vec4<f32>,
};

// ---- wind -----------------------------------------------------------------
// No sine waves: gusts that roll over the land, steady wind that drifts in
// patches, and noise. Nothing is stored per plant; where a gust is decides how
// a point moves.

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn hash2(p: vec2<i32>) -> f32 {
    return f32(pcg(u32(p.x) + pcg(u32(p.y)))) / 4294967295.0;
}

// Smooth random numbers (value noise), 0..1.
fn noise2(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<i32>(1, 0)), u.x), mix(hash2(i + vec2<i32>(0, 1)), hash2(i + vec2<i32>(1, 1)), u.x), u.y);
}

// How the wind pushes plants & grass at `p` (shared identically with `scatter.wgsl`,
// `shells.wgsl`, and `wind.rs` so foliage, grass tufts, shell turf, and cloth move in unison):
// xy is the horizontal push, z is local wind speed for gentle leaf rustle.
// All spatial wave coordinates use the constant per-level mean axes (`wind_extra.w`)
// and CPU-integrated smooth advection (`wind_extra.yz`) so plants far from the world
// origin never suffer phase-whip jitter when the wind gently turns.
fn wind_at(p: vec2<f32>, time: f32) -> vec3<f32> {
    let dir = camera.wind_steady.xy;
    let side = vec2<f32>(-dir.y, dir.x);
    let steady = camera.wind_steady.z;
    let turbulence = camera.wind_extra.x;
    let travel = camera.wind_extra.yz;
    let mean_angle = camera.wind_extra.w;
    let md = vec2<f32>(cos(mean_angle), sin(mean_angle));
    let ms = vec2<f32>(-md.y, md.x);
    let q = p - travel;
    let along_q = dot(q, md);
    let across_q = dot(q, ms);
    let breeze = 0.74 + 0.52 * noise2(q * 0.011);
    let swell_a = sin(along_q * 0.085 + across_q * 0.022 - time * 0.65);
    let swell_b = sin(along_q * 0.145 - across_q * 0.045 - time * 1.05 + 1.4);
    let swell = 0.92 + 0.34 * (swell_a * 0.68 + swell_b * 0.32);
    var push = dir * (steady * breeze * swell);
    let cross_wave = sin(across_q * 0.065 + along_q * 0.025 - time * 0.52) * 0.65
        + sin(along_q * 0.045 - time * 0.34 + 2.1) * 0.35;
    push += side * (cross_wave * steady * (0.05 + 0.14 * turbulence));
    var blow = steady * breeze * swell;
    for (var i = 0u; i < 8u; i++) {
        let a = camera.wind_gusts[i * 2u];
        if (a.z <= 0.0) {
            continue;
        }
        let b = camera.wind_gusts[i * 2u + 1u];
        let d = p - a.xy;
        let gdir = vec2<f32>(cos(a.w), sin(a.w));
        let gside = vec2<f32>(-gdir.y, gdir.x);
        let u = -dot(d, gdir) / max(b.x, 0.1);
        if (u <= -0.50 || u >= 6.0) {
            continue;
        }
        let c = dot(d, gside) / max(b.y, 0.1);
        let rag = 0.80 + 0.32 * noise2(vec2<f32>(c * 0.9 + b.z, b.z * 0.7));
        let across_env = exp(-c * c) * rag;
        // C^2-continuous asymmetric Erlang-3 gust pulse (zero discontinuity at leading edge).
        let s = clamp((u + 0.50) / 0.28, 0.0, 24.0);
        let profile = (s * s * s / 27.0) * exp(3.0 - s);
        let g = a.z * across_env * profile;
        push += gdir * g;
        blow += g;
    }
    let soft = push / (1.0 + 0.55 * length(push));
    return vec3<f32>(soft, clamp(blow, 0.0, 1.5));
}

fn wind_offset(pos: vec3<f32>, wind: vec4<f32>) -> vec3<f32> {
    let time = camera.time.x;
    let w = wind_at(pos.xy, time);
    let push = w.xy;
    let strength = length(push);
    let dir = camera.wind_steady.xy;
    let dir_side = vec2<f32>(-dir.y, dir.x);
    let lean = select(dir, push / strength, strength > 1e-4);
    // Constant per-level axes so spatial phases never whip when the wind gently turns.
    let mean_angle = camera.wind_extra.w;
    let md = vec2<f32>(cos(mean_angle), sin(mean_angle));
    let ms = vec2<f32>(-md.y, md.x);
    let q = pos.xy - camera.wind_extra.yz;
    let t = pow(clamp(wind.x, 0.0, 1.0), 1.65);
    // Smooth, arc-length-preserving bend rooted strictly at the base (`wind.x == 0 -> offset == 0`),
    // unified with 3D grass tufts (`scatter.wgsl`) and shell turf (`shells.wgsl`).
    let lever = min(abs(wind.y), 5.8);
    let theta = min(strength * material.wind.x * 0.44 * t, 0.70);
    let along = lever * sin(theta);
    // Gentle figure-8 lateral sway proportional to wind strength (zero when calm,
    // no per-card random phase that would shear overlapping fronds apart).
    let across = lever * t * material.wind.x * 0.042 * strength
        * sin(dot(q, ms) * 0.075 + dot(q, md) * 0.025 - time * 0.68);
    var offset = vec3<f32>(
        lean * along + dir_side * across,
        select(lever, -lever, wind.y < 0.0) * (cos(theta) - 1.0),
    );
    // Subtle, spatially coherent leaf-tip breath (slow organic drift, zero buzzing
    // and zero per-piece seed splitting between touching leaf cards).
    let phase = dot(q, md) * 0.14 + dot(q, ms) * 0.09 + pos.z * 0.18;
    let breath_a = sin(phase - time * 1.15);
    let breath_b = sin(phase * 1.43 - time * 1.75 + 1.1);
    let breath_amp = material.wind.y * clamp(w.z, 0.0, 1.2) * min(wind.w, 1.6) * t * 0.012;
    offset += vec3<f32>(
        dir * (breath_a * 0.65 + breath_b * 0.35) + dir_side * (breath_b * 0.40),
        breath_a * 0.18,
    ) * breath_amp;
    return offset;
}

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    var out: VertexOut;
    var position = v.position;
    var normal = v.normal;
    if (inst > 0u) {
        let mv = movers[inst];
        position = (mv.model * vec4<f32>(position, 1.0)).xyz;
        if (dot(normal, normal) > 1e-8) {
            let wn = (mv.normal * vec4<f32>(normal, 0.0)).xyz;
            let wn2 = dot(wn, wn);
            normal = select(vec3<f32>(0.0), wn * inverseSqrt(wn2), wn2 > 1e-8);
        }
    }
    var trampoline_wave_energy = 0.0;
    if (material.wind.x > 0.0 && camera.wind_steady.w > 0.0) {
        position += wind_offset(position, v.wind);
    } else if (camera.time.y > 0.5 && material.water2.x > 8.5 && material.water2.x < 9.5 && material.water.w < -0.5 && material.water.w > -1.5) {
        // Smooth 60+ fps animated cloth wave flutter for Hoodlum Ship Flags (`Bay #38 MAT_mFlag`):
        // mast edge (`u = 0`) stays rigidly pinned while travelling sea-breeze waves ripple
        // organically to the free tattered fly edge (`u = 1`) with analytical normal tilt!
        let t = camera.time.x;
        let u = clamp(v.uv0.x, 0.0, 1.0);
        let vc = clamp(v.uv0.y, 0.0, 1.0);
        let pin = pow(smoothstep(0.02, 0.96, u), 1.25);
        let wphase = position.z * 0.85 + position.x * 0.25 + position.y * 0.25;
        let w1 = sin(u * 7.6 - t * 6.4 + wphase);
        let w2 = sin(u * 13.8 + vc * 4.2 - t * 10.6 + wphase * 1.3);
        let w3 = cos(vc * 5.6 - t * 4.1 + u * 3.2);
        let amp = (w1 * 0.20 + w2 * 0.072 + w3 * 0.028) * pin;
        let dw_du = (cos(u * 7.6 - t * 6.4 + wphase) * 7.6 * 0.20
                   + cos(u * 13.8 + vc * 4.2 - t * 10.6 + wphase * 1.3) * 13.8 * 0.072) * pin;
        let n_len = length(normal);
        let n_dir = select(vec3<f32>(0.0, -1.0, 0.0), normal / n_len, n_len > 1e-4);
        let up_ax = vec3<f32>(0.0, 0.0, 1.0);
        let tang_raw = cross(up_ax, n_dir);
        let tang_len = length(tang_raw);
        let tang = select(vec3<f32>(1.0, 0.0, 0.0), tang_raw / tang_len, tang_len > 1e-4);
        position += n_dir * amp + up_ax * (w2 * 0.026 * pin);
        normal = normalize(n_dir + tang * clamp(dw_du * 0.26, -0.75, 0.75));
    } else if (material.params.z != 1u && material.params.z != 3u && material.water2.x > 3.5 && material.water2.x < 4.5 && material.water2.y > 0.5) {
        // Horizontal bouncy spider-web trampoline (`wood/wood_spyderfil2.gf`):
        // outer borders stay anchored to wooden branches (`pin_w = v.wind.w = 0`), while
        // jumping on the web triggers a damped outward-propagating radial elastic wave!
        let t = camera.time.x;
        let pin_w = clamp(v.wind.w, 0.0, 1.0);
        var dz = sin(t * 1.45 + position.x * 0.35 + position.y * 0.28) * 0.035 * pin_w;
        var dxy_pull = vec2<f32>(0.0);
        var grad_xy = vec2<f32>(0.0);
        for (var wi = 0u; wi < 2u; wi = wi + 1u) {
            let wp = deform_info.web_wave_pos[wi];
            let age = wp.w;
            if (age >= 0.0 && age < 2.8) {
                let amp = deform_info.web_wave_amp[wi].x;
                let dxy = position.xy - wp.xy;
                let r = length(dxy);
                let rdir = select(vec2<f32>(1.0, 0.0), dxy / max(r, 0.001), r > 0.001);
                let wave_front = age * 11.5;
                let front_env = smoothstep(wave_front + 0.85, wave_front - 1.35, r);
                let decay = exp(-age * 1.55) * exp(-r * 0.13);
                let k = 2.65;
                let phase = r * k - age * 18.5;
                // Dramatic elastic trampoline depression + traveling circular wave ripple!
                let dip = -1.25 * exp(-r * r * 0.22) * exp(-age * 3.4) * cos(age * 10.5);
                let ripple = sin(phase) * 0.78 * front_env;
                let d_local = (dip + ripple) * amp * decay * pin_w;
                dz += d_local;
                // In-plane radial membrane stretch pulls threads visibly outward/inward as rings pass!
                dxy_pull += rdir * (0.34 * cos(phase) * front_env * amp * decay * pin_w);
                let d_dr = (cos(phase) * k * 0.78 * front_env + 0.55 * r * exp(-r * r * 0.22) * exp(-age * 3.4)) * amp * decay * pin_w;
                grad_xy += rdir * d_dr;
                trampoline_wave_energy = max(
                    trampoline_wave_energy,
                    clamp(ripple * amp * decay * pin_w * 1.45 + abs(d_local) * 0.65, -1.0, 1.5),
                );
            }
        }
        position.x += dxy_pull.x;
        position.y += dxy_pull.y;
        position.z += dz;
        normal = normalize(vec3<f32>(-grad_xy.x, -grad_xy.y, 1.0));
    } else if (material.params.z != 1u && material.params.z != 3u && material.water2.x > 3.5 && material.water2.x < 4.5 && material.water.y > 0.0) {
        // Gentle cave-draft billow + interactive character cloth push on hanging cobweb curtains:
        // anchored wall/rafter borders stay pinned while free drapes sway and billow when Rayman
        // or a thrown fist brushes/tears through them!
        let t = camera.time.x;
        let hang = clamp(v.uv1.y, 0.0, 1.0);
        let sway_w = hang * hang * material.water.y;
        let gust = sin(t * 0.95 + position.x * 0.19 + position.y * 0.13) * 0.65
            + sin(t * 1.75 + position.y * 0.27 - position.x * 0.11) * 0.35;
        let cross_w = cos(t * 0.72 + position.x * 0.15 - position.z * 0.18);
        var web_off = vec3<f32>(gust * 0.18 * sway_w, cross_w * 0.14 * sway_w, sin(t * 1.3 + position.x * 0.2) * 0.05 * sway_w);
        // Pin slightly less along free interiors when a character/fist sweeps through the web
        let anchor_free = clamp(0.25 + 0.75 * max(hang, max(v.wind.x * (1.0 - v.uv1.x), v.wind.y * v.uv1.x)), 0.15, 1.0);
        for (var ti = 0u; ti < 8u; ti = ti + 1u) {
            let tp = deform_info.tear_pos[ti];
            if (tp.w > 0.01) {
                let td = deform_info.tear_dir[ti];
                let rel = position - tp.xyz;
                let rad = max(td.w, 0.6) * 2.2;
                let dist = length(rel);
                if (dist < rad) {
                    let fall = pow(1.0 - dist / rad, 1.6) * tp.w;
                    let flutter = 1.0 + 0.22 * sin(t * 9.5 + position.x * 2.1 + f32(ti) * 1.7) * tp.w;
                    let radial_dir = select(vec3<f32>(0.0, 0.0, -1.0), rel / max(dist, 0.01), dist > 0.05);
                    web_off += (td.xyz * 0.58 + radial_dir * 0.22) * (fall * anchor_free * flutter);
                }
            }
        }
        position += web_off;
    } else if ((u32(round(max(camera.time.y, 0.0))) & 8u) != 0u && material.water.w > 0.01 && deform_info.rect.w > 0.5 && normal.z > 0.48 && v.wind.w > 0.01) {
        // Physical snow / sand / mud vertex depression into carved footprint tracks + raised displaced rim.
        // `v.wind.w` is pinned to 0.0 along non-deformable material/sector/wall boundaries so snow
        // footprints never tear open seams next to ice floors or cliffs.
        let duv = (position.xy - deform_info.rect.xy) / max(deform_info.rect.z, 1.0);
        if (duv.x > 0.02 && duv.x < 0.98 && duv.y > 0.02 && duv.y < 0.98) {
            let def = textureSampleLevel(deform_tex, deform_samp, duv, 0.0);
            let edge = smoothstep(0.02, 0.10, min(min(duv.x, 1.0 - duv.x), min(duv.y, 1.0 - duv.y)));
            let dz = (-def.r * 0.24 + def.g * 0.08) * material.water.w * edge * v.wind.w;
            position.z += dz;
        }
    }
    out.clip = camera.view_proj * vec4<f32>(position, 1.0);
    out.color = v.color;
    let t = camera.time.x;
    out.uv0 = v.uv0 + material.scroll.xy * t + material.offset.xy;
    out.uv1 = v.uv1 + material.scroll.zw * t;
    out.weights = v.weights;
    out.world = position;
    out.normal = normal;
    // Characters pack `(wetness, sss_hint)` in `v.wind.xy`; cobwebs pack free-air edge flags in `v.wind`
    // (or trampoline webs pack `[pin_w, wave_energy]` in `.zw`).
    let is_web_vs = material.params.z != 1u && material.params.z != 3u && material.water2.x > 3.5 && material.water2.x < 4.5;
    let is_tramp_vs = is_web_vs && material.water2.y > 0.5;
    out.extra = select(
        select(vec4<f32>(0.0), vec4<f32>(v.wind.xy, 0.0, 0.0), (material.params.w & 1u) != 0u),
        select(v.wind, vec4<f32>(v.wind.w, trampoline_wave_energy, 0.0, 0.0), is_tramp_vs),
        is_web_vs,
    );
    return out;
}

struct Shaded {
    color: vec4<f32>,
    // Reflective surfaces: rgb is what the surface turns towards, a how
    // much of what lies behind it (the mirrored copy of the scene that the
    // levels build under such surfaces) shows through.
    reflection: vec4<f32>,
};

fn shade(in: VertexOut, t0: vec4<f32>, t1: vec4<f32>, color: vec4<f32>) -> Shaded {
    let base = color * t0;
    // Avoid squaring `in.weights.x` (`w²`) on blended/additive draws:
    // - additive (`params.z == 1`): premultiply layer 0 once (`rgb * a * w0`) so
    //   additive layer 1 (`t1.rgb * t1.a * w1`) contributes independently even
    //   where `w0 == 0` (e.g. `sk8_00` `node 241` warp/galaxy nebula).
    // - single-layer alpha (`params.z == 2, params.x <= 1`): scale only alpha by
    //   `w0` because the final premultiply (`rgb * c.a`) applies alpha once.
    // - opaque / multi-layer blended: preserve original `mix(0, base, w0)`.
    var c: vec4<f32>;
    if (material.params.z == 1u) {
        c = vec4<f32>(base.rgb * (base.a * in.weights.x), 1.0);
    } else if (material.params.z == 2u && material.params.x <= 1u) {
        c = vec4<f32>(base.rgb, base.a * in.weights.x);
    } else {
        c = mix(vec4<f32>(0.0), base, in.weights.x);
    }
    var reflection = vec4<f32>(0.0);
    if (material.params.x > 1u) {
        let w = in.weights.y;
        switch material.params.y {
            // additive
            case 1u: { c = c + vec4<f32>(t1.rgb * t1.a * w, 0.0); }
            // alpha-blended over layer 0 (e.g. crevice/detail overlays like `charact/pickup.gf`
            // over `sfx/gold02_txy_reflect.gf` crowns or chrome armor trim)
            case 3u: { c = vec4<f32>(mix(c.rgb, (color * t1).rgb, t1.a * w), c.a); }
            // multiply
            case 4u: { c = c * mix(vec4<f32>(1.0), vec4<f32>(t1.rgb, 1.0), t1.a * w); }
            // lightmap
            case 6u: { c = c + vec4<f32>(t1.rgb * w, 0.0); }
            // reflection mask: the texture's alpha is the reflection strength
            case 9u: { reflection = vec4<f32>(t1.rgb, t1.a * w); }
            // blended over the layer below
            default: { c = mix(c, color * t1, w); }
        }
    }
    return Shaded(c, reflection);
}

// How much of the sector's fog + subtle low-altitude valley mist covers this point (0..1).
fn fog_amount(world: vec3<f32>, d: f32) -> f32 {
    if (material.fog_color.a < -0.5) {
        return 0.0;
    }
    let use_mat = material.fog_color.a > 0.5;
    if (!use_mat && camera.fog_color.a == 0.0) {
        return 0.0;
    }
    let f = select(camera.fog, material.fog_params, use_mat);
    var t = select(0.0, 1.0, d >= f.x);
    if (f.y > f.x) {
        t = clamp((d - f.x) / (f.y - f.x), 0.0, 1.0);
    }
    var amount = mix(f.z, f.w, t);
    // Subtle modern aerial depth: gently enriches low-altitude valley mist while
    // strictly respecting the sector's authored far distance and maximum fog
    // density (`f.w`) so distant landmarks (e.g. `moor_19` Céloche & hills) and
    // skybox domes never wash out into flat solid silhouettes.
    if (camera.time.y > 0.5 && f.w > 0.01) {
        let ray_up = (world.z - camera.eye.z) / max(d, 0.001);
        let sky_clear = 1.0 - smoothstep(0.08, 0.36, ray_up);
        let far_ref = max(f.y, 120.0);
        let dist_mist = smoothstep(max(f.x, 24.0), far_ref, d);
        let below_eye = clamp((camera.eye.z - world.z + 4.0) / 36.0, 0.0, 1.0);
        let valley_mist = dist_mist * below_eye * sky_clear * (0.18 * f.w);
        amount = min(amount + valley_mist * (1.0 - amount), max(f.w, 0.85));
    }
    return amount;
}

// Blend fog colour smoothly toward non-black sky clear colours near the sector's
// authored far distance (never darkening black-background outdoor skybox domes
// or leaking an indoor camera sector's background onto distant outdoor sectors).
fn fog_tint(d: f32) -> vec3<f32> {
    let use_mat = material.fog_color.a > 0.5;
    let base_rgb = select(camera.fog_color.rgb, material.fog_color.rgb, use_mat);
    let same_zone = !use_mat || length(material.fog_color.rgb - camera.fog_color.rgb) < 0.04;
    if (camera.time.y > 0.5 && same_zone && camera.background.a > 0.5) {
        let bg_luma = dot(camera.background.rgb, vec3<f32>(0.299, 0.587, 0.114));
        if (bg_luma > 0.04) {
            let f = select(camera.fog, material.fog_params, use_mat);
            let far_ref = max(f.y, 120.0);
            return mix(base_rgb, camera.background.rgb, smoothstep(far_ref * 0.55, far_ref * 1.15, d) * 0.65);
        }
    }
    return base_rgb;
}

// How much light reaches a point after the characters' shadows (0..1). Edges
// are soft (nine taps), fade out towards the map's border, and attenuate by
// caster-to-receiver distance and surface facing so character shadows never
// punch through solid floors onto lower walls or double up on undersides.
// Static world + wind-swaying foliage dappled sun shadows (Modern mode only).
// Uses normal-offset bias (zero shadow acne on sculpted/curved meshes), 9-tap
// rotated soft PCF, and baked-luminance gating so indoor caves and already-dark
// artist shadows never double-darken to black.
fn world_shadow_light(world: vec3<f32>, n_geo: vec3<f32>, baked_luma: f32, dynamic_luma: f32, is_char: bool) -> f32 {
    let strength = shadow.world_params.x;
    if (strength <= 0.001) {
        return 1.0;
    }
    let sun_facing = smoothstep(0.06, 0.36, dot(n_geo, -shadow.sun.xyz));
    if (sun_facing <= 0.001) {
        return 1.0;
    }
    // Only apply world sun shadow to sunlit surfaces (keeps baked cave/shade intact)
    let sunlit_gate = select(smoothstep(0.28, 0.72, baked_luma), 1.0, is_char);
    if (sunlit_gate <= 0.001) {
        return 1.0;
    }
    let p = shadow.world_view_proj * vec4<f32>(world + n_geo * 0.22 - shadow.sun.xyz * 0.14, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0 || p.z <= 0.0 || p.z >= 1.0) {
        return 1.0;
    }
    let ref_z = clamp(p.z - shadow.world_params.z, 0.0, 1.0);
    let step = shadow.world_params.y * 1.05;
    // Smooth 9-tap 3×3 Gaussian-tent PCF (hardware 2×2 bilinear comparison sampler
    // yields continuous C²-smooth 4×4 texel support with zero cross/checkerboard gaps).
    let lit = (
          textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), ref_z) * 4.0
        + ( textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>( step, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>(-step, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>(0.0,  step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>(0.0, -step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z) ) * 2.0
        + ( textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>( step,  step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>(-step,  step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>( step, -step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z)
          + textureSampleCompareLevel(world_shadow_map, shadow_sampler, clamp(uv + vec2<f32>(-step, -step), vec2<f32>(0.0), vec2<f32>(1.0)), ref_z) )
    ) * (1.0 / 16.0);
    let occl = 1.0 - lit;
    let fade = smoothstep(0.0, 0.12, edge);
    let local_soften = 1.0 - 0.60 * smoothstep(0.18, 0.85, dynamic_luma);
    return 1.0 - strength * occl * fade * sun_facing * sunlit_gate * local_soften;
}

fn shadow_light(world: vec3<f32>, n_geo: vec3<f32>, dynamic_luma: f32) -> f32 {
    if (shadow.params.x <= 0.0 || (material.params.w & 1u) != 0u) {
        return 1.0;
    }
    let sun_facing = smoothstep(0.05, 0.35, dot(n_geo, -shadow.sun.xyz));
    if (sun_facing <= 0.001) {
        return 1.0;
    }
    let p = shadow.view_proj * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    // outside the map there is no shadow
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0 || p.z >= 1.0) {
        return 1.0;
    }
    let dims = vec2<i32>(textureDimensions(shadow_map));
    let max_coord = dims - vec2<i32>(1);
    let depth_span = max(shadow.sun.w, 1.0);
    let sun_z = max(abs(shadow.sun.z), 0.30);
    // Smooth 9-tap 3×3 Gaussian-tent PCF at 1.0-texel spacing (hardware 2×2 bilinear
    // comparison sampler yields seamless C²-smooth edges with zero cross/checkerboard
    // gaps). Defer `textureLoad(shadow_map)` and `world_shadow_map` lookup lazily to
    // only shadowed taps (`sample_lit < 0.999`), skipping depth loads on ~96% of pixels.
    let offs = array<vec3<f32>, 9>(
        vec3<f32>( 0.0,  0.0, 0.2500),
        vec3<f32>( 1.0,  0.0, 0.1250),
        vec3<f32>(-1.0,  0.0, 0.1250),
        vec3<f32>( 0.0,  1.0, 0.1250),
        vec3<f32>( 0.0, -1.0, 0.1250),
        vec3<f32>( 1.0,  1.0, 0.0625),
        vec3<f32>(-1.0,  1.0, 0.0625),
        vec3<f32>( 1.0, -1.0, 0.0625),
        vec3<f32>(-1.0, -1.0, 0.0625),
    );
    var checked_world = false;
    var has_world_depth = false;
    var world_dist = 0.0;
    let ref_z = p.z - shadow.params.z;
    var occl = 0.0;
    for (var i = 0; i < 9; i = i + 1) {
        let at = clamp(uv + offs[i].xy * shadow.params.y, vec2<f32>(0.0), vec2<f32>(1.0));
        let sample_lit = textureSampleCompareLevel(shadow_map, shadow_sampler, at, ref_z);
        if (sample_lit >= 0.999) {
            continue;
        }
        if (!checked_world) {
            checked_world = true;
            if (shadow.world_params.x > 0.001) {
                let wp = shadow.world_view_proj * vec4<f32>(world, 1.0);
                let wuv = vec2<f32>(wp.x * 0.5 + 0.5, 0.5 - wp.y * 0.5);
                let wedge = min(min(wuv.x, 1.0 - wuv.x), min(wuv.y, 1.0 - wuv.y));
                if (wedge > 0.02 && wp.z > 0.0 && wp.z < 1.0) {
                    let wdims = vec2<i32>(textureDimensions(world_shadow_map));
                    let wcoord = clamp(vec2<i32>(wuv * vec2<f32>(wdims)), vec2<i32>(0), wdims - vec2<i32>(1));
                    let w_caster_z = textureLoad(world_shadow_map, wcoord, 0);
                    if (w_caster_z < 0.999) {
                        has_world_depth = true;
                        world_dist = max((wp.z - w_caster_z) * max(shadow.world_params.w, 1.0), 0.0);
                    }
                }
            }
        }
        let coord = clamp(vec2<i32>(at * vec2<f32>(dims)), vec2<i32>(0), max_coord);
        let caster_z = textureLoad(shadow_map, coord, 0);
        let drop_dist = max((p.z - caster_z) * depth_span, 0.0);
        let drop_z = drop_dist * sun_z;
        var drop_fade = 1.0 - smoothstep(16.0, 26.0, drop_z);
        if (has_world_depth && world_dist > 1.5 && world_dist < drop_dist - 0.6) {
            let floor_block = smoothstep(1.5, 2.5, world_dist) * smoothstep(0.6, 1.4, drop_dist - world_dist);
            drop_fade *= (1.0 - floor_block);
        }
        occl += (1.0 - sample_lit) * drop_fade * offs[i].z;
    }
    if (occl <= 0.0005) {
        return 1.0;
    }
    let fade = clamp(edge / 0.05, 0.0, 1.0);
    // Soften sun shadow where strong local point lights already illuminate the
    // surface (and cast their own point-light shadows), avoiding harsh double shadows.
    let local_soften = 1.0 - 0.55 * smoothstep(0.18, 0.85, dynamic_luma);
    return 1.0 - shadow.params.x * occl * fade * sun_facing * local_soften;
}

// How much of a point light's light reaches a point (0..1): the 768² shadow map
// of the face that looks at it, filtered with a spatially-rotated 12-tap Vogel
// disk PCF (temporally rock-steady via screen-space IGN) and contact-grounded
// slope bias so thin fireplace grates, railings, and chandeliers cast crisp,
// soft-edged shadows without staircase aliasing or peter-panning.
fn point_shadow(slot: u32, light: PointLight, world: vec3<f32>, normal: vec3<f32>, clip_xy: vec2<f32>) -> f32 {
    let to = world - light.position_near.xyz;
    let a = abs(to);
    var face = 5u;
    if (a.x >= a.y && a.x >= a.z) {
        face = select(1u, 0u, to.x > 0.0);
    } else if (a.y >= a.z) {
        face = select(3u, 2u, to.y > 0.0);
    } else {
        face = select(5u, 4u, to.z > 0.0);
    }
    let depth = max(a.x, max(a.y, a.z));
    let texel = 2.0 * depth / 768.0;
    let p = point_shadows.faces[slot * 6u + face] * vec4<f32>(world + normal * (texel * 1.15), 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    // depth is not linear: convert a small world-space contact bias into depth-buffer space
    let near = 0.15;
    let far = light.color_far.w;
    let slope = far * near / ((far - near) * depth * depth);
    let ldir = -to / max(length(to), 1e-4);
    let ndl = clamp(dot(normal, ldir), 0.0, 1.0);
    let reference = ndc.z - slope * (0.014 + texel * (0.35 + 0.55 * (1.0 - ndl)));
    let layer = i32(slot * 6u + face);

    // Spatially-stable IGN rotation angle (zero frame-to-frame shimmer when standing still).
    let ign = fract(52.9829189 * fract(dot(floor(clip_xy), vec2<f32>(0.06711056, 0.00583715))));
    let base_angle = ign * 6.2831853;
    // Distance-adaptive penumbra: crisp contact shadows close to grates/furniture,
    // smoothly softer across wider rooms.
    let filter_r = (1.75 / 768.0) * clamp(0.85 + 0.055 * depth, 0.85, 1.75);
    let uv_min = vec2<f32>(0.5 / 768.0);
    let uv_max = vec2<f32>(1.0 - 0.5 / 768.0);

    var lit = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let r = sqrt((f32(i) + 0.5) / 12.0) * filter_r;
        let theta = f32(i) * 2.3999632 + base_angle;
        let off = vec2<f32>(cos(theta), sin(theta)) * r;
        let suv = clamp(uv + off, uv_min, uv_max);
        lit += textureSampleCompareLevel(point_shadow_maps, point_shadow_sampler, suv, layer, reference);
    }
    return lit * (1.0 / 12.0);
}

struct DynamicLight {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
    /// Shadow occlusion (`0..1`) specifically from shadowed point lights whose
    /// real geometry blocks this pixel, weighted by local light dominance so
    /// baked 2003 radiosity never fills back in inside real cast shadows.
    shadow_occl: f32,
    /// Unshadowed point-light peak so RT-GI `hotspot` suppression stays steady
    /// across lit and shadowed regions instead of popping bright inside shadows.
    unshadowed_peak: f32,
};

// The diffuse and specular light the level's point lights add at a point on a
// surface facing `n`.
fn dynamic_light(world: vec3<f32>, n: vec3<f32>, view: vec3<f32>, gloss: f32, clip_xy: vec2<f32>) -> DynamicLight {
    let c = floor((world - light_grid.origin_cell.xyz) / light_grid.origin_cell.w);
    if (any(c < vec3<f32>(0.0)) || any(c >= vec3<f32>(light_grid.dims.xyz))) {
        return DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    }
    let ci = vec3<u32>(c);
    let cell = light_cells[(ci.z * light_grid.dims.y + ci.y) * light_grid.dims.x + ci.x];
    var diff_sum = vec3<f32>(0.0);
    var unsh_sum = vec3<f32>(0.0);
    var sh_blocked = 0.0;
    var sh_total = 0.0;
    var spec_sum = vec3<f32>(0.0);
    for (var k = 0u; k < cell.y; k++) {
        let index = light_indices[cell.x + k];
        let l = point_lights[index];
        if (l.lo_intensity.w <= 0.0) {
            continue;
        }
        let to = l.position_near.xyz - world;
        let d2 = dot(to, to);
        let far = l.color_far.w;
        if (d2 >= far * far) {
            continue;
        }
        // a light shines inside its sector's box, fading out over the last units
        let e = min(world - l.lo_intensity.xyz, l.hi.xyz - world);
        let inside = clamp(min(e.x, min(e.y, e.z)) * 0.5, 0.0, 1.0);
        if (inside <= 0.001) {
            continue;
        }
        let d = sqrt(d2);
        let near = l.position_near.w;
        // full strength near the light, nothing at its reach; a gentle wrap
        // avoids hard polygonal faceting on curved low-poly terrain
        let reach = 1.0 - smoothstep(near * 0.5, far, d);
        let ldir = to / max(d, 1e-4);
        let ndl = dot(n, ldir);
        let facing = clamp((ndl + 0.5) * (1.0 / 1.5), 0.0, 1.0);
        let strength = l.lo_intensity.w * reach * facing * inside;
        if (strength <= 0.002) {
            continue;
        }
        var visible = 1.0;
        var has_sh = 0.0;
        for (var s = 0u; s < 12u; s++) {
            let slot = point_shadows.slots[s];
            if (slot.y > 0.001 && u32(slot.x) == index) {
                visible = mix(1.0, point_shadow(s, l, world, n, clip_xy), slot.y);
                has_sh = slot.y;
                break;
            }
        }
        let col = max(l.color_far.rgb, vec3<f32>(0.0));
        let raw_c = col * strength;
        unsh_sum += raw_c;
        diff_sum += raw_c * visible;
        let lum = dot(raw_c, vec3<f32>(0.299, 0.587, 0.114));
        sh_total += lum;
        sh_blocked += lum * (1.0 - visible) * has_sh;
        if (gloss > 0.01 && ndl > 0.0) {
            let half_v = normalize(ldir + view);
            let ndh = max(dot(n, half_v), 0.0);
            let p2 = ndh * ndh;
            let p4 = p2 * p2;
            let p8 = p4 * p4;
            let spec = (p8 * p8 * p4) * gloss * reach * inside * visible * l.lo_intensity.w;
            spec_sum += col * spec;
        }
    }
    // strong lights (some are four times brighter than white) bend over
    // instead of burning out to white
    let s = diff_sum * light_grid.look.x;
    let diff = s / (1.0 + 0.75 * max(s, vec3<f32>(0.0)));
    let su = unsh_sum * light_grid.look.x;
    let unsh_diff = su / (1.0 + 0.75 * max(su, vec3<f32>(0.0)));
    let unsh_peak = max(unsh_diff.r, max(unsh_diff.g, unsh_diff.b));
    let shadow_cov = smoothstep(0.08, 0.55, sh_total * light_grid.look.x);
    let shadow_occl = clamp(sh_blocked / max(sh_total, 1e-4), 0.0, 1.0) * shadow_cov;
    let sp = spec_sum * light_grid.look.x * 0.32;
    let spec = sp / (1.0 + 0.5 * sp);
    return DynamicLight(diff, spec, shadow_occl, unsh_peak);
}

// Real-time transient point lights (missile explosions, shockwaves, boss shield flares).
// Evaluated independently of the static sector grid so open boss arenas like `lept_15`
// receive crisp per-pixel fiery flash illumination & glossy floor reflections.
fn transient_dynamic_light(world: vec3<f32>, n: vec3<f32>, view: vec3<f32>, gloss: f32) -> DynamicLight {
    // Active transient lights are packed starting at slot 0; early-out skips loop on 99%+ of frames.
    if (point_shadows.dyn_pos_radius[0].w <= 0.01) {
        return DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    }
    var diff_sum = vec3<f32>(0.0);
    var spec_sum = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i = i + 1u) {
        let pr = point_shadows.dyn_pos_radius[i];
        let ci = point_shadows.dyn_color_intensity[i];
        if (pr.w <= 0.01 || ci.w <= 0.001) {
            continue;
        }
        let to = pr.xyz - world;
        let d2 = dot(to, to);
        if (d2 >= pr.w * pr.w) {
            continue;
        }
        let d = sqrt(d2);
        let u = 1.0 - clamp(d / pr.w, 0.0, 1.0);
        let atten = u * u * (3.0 - 2.0 * u) * (1.0 / (1.0 + d2 * 0.0045));
        let ldir = to / max(d, 1e-4);
        let ndl = dot(n, ldir);
        let facing = clamp((ndl + 0.42) / 1.42, 0.0, 1.0);
        let strength = ci.w * atten * facing;
        diff_sum += ci.rgb * strength;
        if (gloss > 0.01 && ndl > 0.0) {
            let half_v = normalize(ldir + view);
            let ndh = max(dot(n, half_v), 0.0);
            let p2 = ndh * ndh;
            let p4 = p2 * p2;
            let p8 = p4 * p4;
            let spec = (p8 * p8 * p2) * gloss * atten * ci.w * 0.85;
            spec_sum += ci.rgb * spec;
        }
    }
    let diff = diff_sum / (1.0 + 0.35 * max(diff_sum, vec3<f32>(0.0)));
    let spec = spec_sum / (1.0 + 0.30 * max(spec_sum, vec3<f32>(0.0)));
    return DynamicLight(diff, spec, 0.0, 0.0);
}

// Procedural screen-space bump perturbation from texture luminance derivatives
// (Mikkelsen surface-gradient bump mapping, zero extra texture fetches).
struct MicroDetail {
    albedo_mul: f32,
    normal: vec3<f32>,
};

// Analytical value noise + 2D derivatives (1 evaluation instead of 3 finite differences).
fn noise2_grad(p: vec2<f32>) -> vec3<f32> {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash2(i);
    let b = hash2(i + vec2<i32>(1, 0));
    let c = hash2(i + vec2<i32>(0, 1));
    let d = hash2(i + vec2<i32>(1, 1));
    let k0 = a;
    let k1 = b - a;
    let k2 = c - a;
    let k3 = a - b - c + d;
    let val = k0 + k1 * u.x + k2 * u.y + k3 * u.x * u.y;
    let dxy = du * vec2<f32>(k1 + k3 * u.y, k2 + k3 * u.x);
    return vec3<f32>(val, dxy.x, dxy.y);
}

// Footprint-filtered micro-grain & micro-normal synthesis for nearby static
// surfaces (< 16u). Uses analytical 2D value-noise derivatives along the dominant
// world projection (4× faster than 3-axis finite-difference tri-planar) while
// smoothly fading out before Nyquist so distant surfaces never shimmer.
fn eval_micro_detail(world: vec3<f32>, n_in: vec3<f32>, n_geo: vec3<f32>, world_fp: f32, dist_eye: f32) -> MicroDetail {
    let fp_fade = 1.0 - smoothstep(0.014, 0.088, world_fp);
    let dist_fade = 1.0 - smoothstep(9.0, 16.5, dist_eye);
    let w = fp_fade * dist_fade;
    if (w <= 0.005) {
        return MicroDetail(1.0, n_in);
    }
    let an = abs(n_geo);
    var plane_uv = world.xy;
    if (an.x >= an.y && an.x >= an.z) {
        plane_uv = world.yz;
    } else if (an.y >= an.z) {
        plane_uv = world.xz;
    }

    let g1 = noise2_grad(plane_uv * 8.5);
    let n2 = noise2(plane_uv * 21.0 + vec2<f32>(7.3, -4.1));
    let grain = (g1.x * 0.62 + n2 * 0.38) - 0.5;

    let up_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_in.z) > 0.92);
    let t_ax = normalize(cross(up_ref, n_in));
    let b_ax = cross(n_in, t_ax);
    let n_out = normalize(n_in + (t_ax * g1.y + b_ax * g1.z) * (0.20 * w));
    let albedo_mul = clamp(1.0 + grain * (0.16 * w), 0.90, 1.10);
    return MicroDetail(albedo_mul, n_out);
}

fn perturb_normal(n_geo: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, dhx: f32, dhy: f32, dist_eye: f32) -> vec3<f32> {
    let world_fp = max(length(dx), length(dy));
    let fp_aa = 1.0 - smoothstep(0.055, 0.26, world_fp);
    let fade = (1.0 - smoothstep(14.0, 52.0, dist_eye)) * fp_aa;
    if (fade <= 0.005) {
        return n_geo;
    }
    let r1 = cross(dy, n_geo);
    let r2 = cross(n_geo, dx);
    let det = dot(dx, r1);
    if (abs(det) < 1e-7) {
        return n_geo;
    }
    let grad = (r1 * dhx + r2 * dhy) / det;
    let glen = length(grad);
    let clamped = select(grad, grad * (1.15 / glen), glen > 1.15);
    return normalize(n_geo - clamped * (0.15 * fade));
}

// ---- procedural cave cobwebs (Knaar_30 / Knaar_69) ------------------------
// Completely replaces legacy broken multiply sheets (`kna_spider_mul_effect.gf`)
// with multi-layered backlit silk orb-webs, draped catenary festoons, and
// tattered translucent gossamer curtains with zero straight box edges.

fn fbm2(p: vec2<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var freq = 1.0;
    for (var i = 0u; i < 4u; i++) {
        sum += amp * noise2(p * freq);
        freq = freq * 2.07 + 0.13;
        amp *= 0.5;
    }
    return sum;
}

fn orb_web_layer(p: vec2<f32>, center: vec2<f32>, radius: f32, spokes: f32, rings: f32, seed: f32, aa: f32) -> f32 {
    let d = p - center;
    let r = length(d);
    if (r > radius * 1.15) {
        return 0.0;
    }
    let ang = atan2(d.y, d.x) + seed * 0.73;
    let wob = (noise2(d * 9.0 + vec2<f32>(seed, seed * 1.7)) - 0.5) * 0.048;
    let rw = max(r + wob * r, 0.001);
    // Keep spider silk airy & hair-thin at every distance (sub-pixel dimming instead of chalky thick lines)
    let fine_cov = clamp(0.00145 / max(aa, 0.00145), 0.68, 1.0);

    // Radial anchor spokes from the hub outward (crisp delicate gossamer silk width)
    let sp_raw = fract((ang / 6.2831853) * spokes + 0.5 + wob * 0.35) - 0.5;
    let spoke_dist = abs(sp_raw) * 6.2831853 * max(r, 0.032) / spokes;
    let spoke_w = max(0.00080 + 0.00035 * (1.0 - clamp(r / radius, 0.0, 1.0)), aa * 0.58);
    let spoke = (1.0 - smoothstep(spoke_w * 0.45, spoke_w * 1.92, spoke_dist))
        * (1.0 - smoothstep(radius * 0.72, radius * 1.05, r));

    // Concentric silk capture spirals with authentic catenary sag between spokes
    let sag = (0.5 - abs(sp_raw)) * 0.34;
    let ring_coord = (rw / radius) * rings + sag;
    let ring_dist = abs(fract(ring_coord) - 0.5) * (radius / rings);
    let ring_w = max(0.00068, aa * 0.52);
    let ring = (1.0 - smoothstep(ring_w * 0.45, ring_w * 1.92, ring_dist))
        * smoothstep(0.022, 0.068, r)
        * (1.0 - smoothstep(radius * 0.78, radius, r));

    // Organic ancient tears so webs feel weathered rather than stamped circles
    let tear = smoothstep(0.22, 0.52, fbm2(p * 5.2 + vec2<f32>(seed * 3.1, 2.3)));
    return clamp(max(spoke * 0.94, ring * 0.86) * tear * fine_cov, 0.0, 1.0);
}

fn catenary_strand(u: f32, v: f32, span_freq: f32, phase: f32, top_y: f32, sag: f32, thickness: f32, wobble: f32, aa: f32) -> f32 {
    let x = fract(u * span_freq + phase);
    // Smooth cosine-draped catenary swag (zero harsh upward V-cusp spikes in mid-air!)
    let arch = 0.5 - 0.5 * cos(x * 6.2831853);
    let curve_y = top_y + sag * arch + wobble;
    let d = abs(v - curve_y);
    let fine_cov = clamp(0.00155 / max(aa, 0.00155), 0.72, 1.0);
    let tw = max(thickness, aa * 0.60);
    let main_thread = 1.0 - smoothstep(tw * 0.45, tw * 1.95, d);
    // Delicate secondary cobweb filament clinging slightly beneath the main cord
    let sub_d = abs(v - (curve_y + 0.015 + 0.010 * arch));
    let sub_w = max(thickness * 0.65, aa * 0.48);
    let sub_thread = (1.0 - smoothstep(sub_w * 0.45, sub_w * 1.85, sub_d)) * 0.54;
    // Gently break strands near upper anchor inflection points so webs look naturally torn
    let anchor_soft = 0.45 + 0.55 * smoothstep(0.0, 0.14, min(x, 1.0 - x));
    return max(main_thread, sub_thread) * anchor_soft * fine_cov;
}

// High-resolution procedural bouncy spider-web trampoline (`wood/wood_spyderfil2.gf`):
// fine multi-ply braided radial anchor cables, delicate scalloped concentric orb-web
// capture spirals, secondary capture filaments, sparkling morning dewdrops, organic
// scalloped open borders (anchored firmly to the wooden branches), and sunlit elastic
// wave-crest shimmer whenever Rayman jumps across the web.
fn shade_trampoline_web(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dl: DynamicLight, modern: bool) -> vec4<f32> {
    let uv = clamp(in.uv1, vec2<f32>(0.0), vec2<f32>(1.0));
    let q = (uv - vec2<f32>(0.5)) * 2.0; // [-1, 1]^2 centered at web hub
    let r = length(q);
    let ang = atan2(q.y, q.x);
    let aa = clamp(max(length(vec2<f32>(dpdx(q.x), dpdy(q.x))), length(vec2<f32>(dpdx(q.y), dpdy(q.y)))), 0.0010, 0.0065);

    // Organic curved boundary mask: connects cleanly to the wooden anchor branches on the
    // left/right sides while forming graceful concave spider-web anchor scallops on open edges!
    let arch_u = 1.0 - 0.14 * (1.0 - q.x * q.x);
    let arch_v = 1.0 - 0.14 * (1.0 - q.y * q.y);
    let web_wob = (noise2(uv * 10.5 + vec2<f32>(1.7, -3.1)) - 0.5) * 0.04;
    let bound_x = smoothstep(arch_v + 0.03 + web_wob, arch_v - 0.02 + web_wob, abs(q.x));
    let bound_y = smoothstep(arch_u + 0.03 + web_wob, arch_u - 0.02 + web_wob, abs(q.y));
    let organic_bound = bound_x * bound_y;

    // 1. 18 fine braided radial tension cables spanning cleanly from hub to outer branch anchors
    let spoke_count = 18.0;
    let sect = 6.2831853 / spoke_count;
    let a_warp = ang + 0.014 * sin(r * 8.5 + ang * 3.0) + (noise2(q * 5.2) - 0.5) * 0.018;
    let a_cell = (fract(a_warp / sect + 0.5) - 0.5) * sect;
    let d_spoke = abs(a_cell) * max(r, 0.035);
    let spoke_w = max(mix(0.0056, 0.0040, clamp(r, 0.0, 1.0)), aa * 0.70);
    let spoke_cov = 1.0 - smoothstep(spoke_w * 0.30, spoke_w * 1.55, d_spoke);
    let braid_s = 0.82 + 0.18 * sin(r * 95.0 + a_cell * 60.0);

    // 2. 14 delicate taut scalloped concentric elastic capture spirals sagging inward between spokes
    let norm_a = abs(a_cell) / (sect * 0.5);
    let scallop = (1.0 - norm_a * norm_a) * 0.044 * smoothstep(0.06, 0.88, r);
    let r_sc = max(r + scallop, 0.0);
    let ring_freq = 14.0;
    let ring_pos = r_sc * ring_freq;
    let ring_id = floor(ring_pos + 0.5);
    let ring_jitter = (hash2(vec2<i32>(i32(ring_id), 19)) - 0.5) * 0.16;
    let d_ring = abs(fract(ring_pos + 0.5 + ring_jitter) - 0.5) / ring_freq;
    let ring_w = max(mix(0.0036, 0.0046, clamp(r, 0.0, 1.0)), aa * 0.65);
    let ring_mask = smoothstep(0.055, 0.12, r) * (1.0 - smoothstep(1.08, 1.30, r));
    let ring_cov = (1.0 - smoothstep(ring_w * 0.28, ring_w * 1.55, d_ring)) * ring_mask;

    // 3. Ultra-fine secondary sticky cross-silk & delicate center hub knot weave
    let fine_pos = r_sc * 28.0;
    let d_fine = abs(fract(fine_pos + 0.5) - 0.5) / 28.0;
    let fine_cov = (1.0 - smoothstep(aa * 0.38, max(0.0022, aa * 1.20), d_fine)) * 0.28 * ring_mask;
    let hub_rings = (1.0 - smoothstep(0.0025, 0.0085, abs(r - 0.055))) * 0.65
        + (1.0 - smoothstep(0.02, 0.11, r)) * (0.28 + 0.30 * fbm2(q * 22.0));

    // 4. Curved scalloped outer perimeter guy-line framing the organic concave edge cleanly
    let d_edge_x = abs(abs(q.x) - (arch_v + web_wob));
    let d_edge_y = abs(abs(q.y) - (arch_u + web_wob));
    let d_frame = min(d_edge_x, d_edge_y);
    let frame_w = max(0.0065, aa * 0.85);
    let frame_cable = (1.0 - smoothstep(frame_w * 0.35, frame_w * 1.65, d_frame)) * 0.85;

    // 5. Crisp sparkling morning dewdrops beaded along silk strands
    let dew_cell = vec2<f32>(floor(a_warp / sect * 2.0), floor(ring_pos));
    let dew_h = hash2(vec2<i32>(i32(dew_cell.x * 7.0) + 13, i32(dew_cell.y * 11.0) + 29));
    let dew_phase = fract(r * 14.0 + dew_h * 0.85) - 0.5;
    let dew_dist = length(vec2<f32>(d_spoke * 28.0, dew_phase * 2.8));
    let dew_drop = smoothstep(0.28, 0.05, dew_dist) * step(0.56, dew_h) * ring_mask;

    let raw_silk = clamp(max(max(spoke_cov * braid_s, ring_cov), max(frame_cable, max(fine_cov, hub_rings))), 0.0, 1.0);
    // Very faint sheer dusty-silk tension sheen near the hub (leaves open gaps truly transparent!)
    let gossamer = fbm2(uv * 13.0 + vec2<f32>(2.4, -1.7)) * 0.09 * (1.0 - smoothstep(0.32, 0.92, r));
    let alpha = clamp((raw_silk * 0.84 + gossamer * 0.26 + dew_drop * 0.52) * material.water.x * organic_bound, 0.0, 0.92);
    if (alpha < 0.015) {
        return vec4<f32>(0.0);
    }

    // Physical sunlit forest silk + dynamic wave-crest tension sheen & ripple relief!
    let wave_energy = in.extra.y;
    let s_raw = -shadow.sun.xyz;
    let sun_dir = select(normalize(vec3<f32>(0.30, 0.40, 0.86)), normalize(s_raw), dot(s_raw, s_raw) > 1e-4);
    let half_v = normalize(sun_dir + view);
    let n_silk = normalize(n_geo);
    let ndh = max(dot(n_silk, half_v), 0.0);
    let spec_silk = pow(ndh, 32.0) * (0.40 + 0.70 * raw_silk + 1.15 * max(wave_energy, 0.0));
    let spec_dew = pow(ndh, 110.0) * dew_drop * 2.8;
    let rim = pow(1.0 - abs(dot(n_silk, view)), 2.2);

    let silk_col = mix(vec3<f32>(0.80, 0.79, 0.70), vec3<f32>(0.97, 0.96, 0.90), raw_silk);
    let wave_mod = clamp(1.0 + wave_energy * 0.32, 0.74, 1.48);
    let ambient = max(in.color.rgb, vec3<f32>(0.40, 0.42, 0.36));
    let sun_lit = max(dot(n_silk, sun_dir), 0.0) * 0.52 + 0.48;
    let lit = silk_col * (ambient * sun_lit * wave_mod + dl.diffuse * 0.65)
        + vec3<f32>(1.0, 0.98, 0.90) * (spec_silk * 0.72 + spec_dew + rim * 0.24)
        + vec3<f32>(0.88, 1.0, 0.94) * (max(wave_energy, 0.0) * 0.28 * raw_silk);

    let dist_w = distance(in.world, camera.eye.xyz);
    let fog = fog_amount(in.world, dist_w);
    let rgb = mix(lit, fog_tint(dist_w), fog);
    return vec4<f32>(rgb * alpha, alpha);
}

fn shade_cobweb(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dl: DynamicLight, modern: bool) -> vec4<f32> {
    if (material.water2.y > 0.5) {
        return shade_trampoline_web(in, n_geo, view, dl, modern);
    }
    let t = camera.time.x;
    // Use geometry-normalized sheet coordinates (`in.uv1 in [0..1]^2`) so webs whose
    // authored `uv0.y` starts negative or exceeds 1.0 NEVER clamp into a flat straight
    // horizontal streak across mid-air!
    let raw_u = in.uv1.x;
    let v = clamp(in.uv1.y, 0.0, 1.0);
    let du_dx = dpdx(raw_u);
    let du_dy = dpdy(raw_u);
    let dv_dx = dpdx(in.uv1.y);
    let dv_dy = dpdy(in.uv1.y);
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);

    // Derive true physical world-space aspect ratio (`|dP/du| / |dP/dv|`) via the 2×2 UV Jacobian
    // so orb webs are ALWAYS true circular webs tiled/scaled cleanly across narrow doorways,
    // wide mansion rafters, and repeating UV curtains — never squished ovals or stretched bands!
    let det_uv = du_dx * dv_dy - du_dy * dv_dx;
    var aspect = 1.45;
    if (abs(det_uv) > 1e-8) {
        let inv_det = 1.0 / det_uv;
        let dp_du = (dx * dv_dy - dy * dv_dx) * inv_det;
        let dp_dv = (dy * du_dx - dx * du_dy) * inv_det;
        let span_u = length(dp_du);
        let span_v = length(dp_dv);
        if (span_u > 0.05 && span_v > 0.05) {
            aspect = clamp(span_u / span_v, 0.55, 5.5);
        }
    }

    // Metric-space horizontal coordinate: 1.0 unit of `xm` equals 1.0 unit of `v` in world space!
    let xm_raw = raw_u * aspect;
    let aa_x = length(vec2<f32>(dpdx(xm_raw), dpdy(xm_raw)));
    let aa_y = length(vec2<f32>(dv_dx, dv_dy));
    let uv_aa = clamp(0.5 * (aa_x + aa_y), 0.00045, 0.0022);

    // Seamless per-location variation so every corridor & rafter cobweb looks unique
    let wseed = vec2<f32>(in.world.x * 0.065 + in.world.y * 0.045, in.world.z * 0.05);
    let draft = (noise2(vec2<f32>(xm_raw * 2.4 + wseed.x, t * 0.42 + wseed.y)) - 0.5) * 0.028 * v * material.water.y;
    let xm = xm_raw + draft;
    let p = vec2<f32>(xm, v);

    // Geometry-aware normalized sheet bounds (`in.uv1 in [0..1]^2`) & free-air edge flags
    // (`in.extra = [free_left, free_right, free_bottom, free_top]`) so cobwebs anchored to
    // wooden beams/walls attach cleanly while edges floating in mid-air dissolve into
    // ragged organic spider-silk fringes with ZERO straight scissor cutoffs!
    let u_norm = clamp(in.uv1.x, 0.0, 1.0);
    let v_norm = clamp(in.uv1.y, 0.0, 1.0);
    let free_l = in.extra.x;
    let free_r = in.extra.y;
    let free_b = in.extra.z;
    let free_t = in.extra.w;
    let edge_tatter_l = fbm2(vec2<f32>(v_norm * 5.8 + wseed.y, wseed.x * 1.7 + 1.3));
    let edge_tatter_r = fbm2(vec2<f32>(v_norm * 5.8 - wseed.x, wseed.y * 1.7 + 4.9));
    let edge_tatter_t = fbm2(vec2<f32>(xm * 4.4 + wseed.x, wseed.y + 7.1));
    let top_sag = 0.08 * sin(u_norm * 3.1415927);
    let left_cut = mix(0.015, 0.22 + 0.16 * edge_tatter_l, free_l);
    let right_cut = mix(0.015, 0.22 + 0.16 * edge_tatter_r, free_r);
    let top_cut = mix(0.0, 0.06 + 0.08 * edge_tatter_t + top_sag, free_t);
    let left_guard = smoothstep(0.01, left_cut + 0.12 * free_l, u_norm);
    let right_guard = smoothstep(0.01, right_cut + 0.12 * free_r, 1.0 - u_norm);
    let top_guard = smoothstep(0.015 * free_t, top_cut + 0.075 * free_t, v_norm);
    let side_guard = left_guard * right_guard * top_guard;

    // Ragged scalloped hanging silhouette: deeper near anchor ends, arched smoothly across spans,
    // with zero hard bottom box edge and soft organic taper along every free-air boundary.
    let single_u = u_norm;
    let edge_hang = 0.18 * pow(abs(single_u * 2.0 - 1.0), 1.65) * (1.0 - 0.55 * max(free_l, free_r));
    let scallop_a = 0.14 * abs(sin(xm * 3.1415927 + 0.55));
    let scallop_b = 0.08 * abs(sin(xm * 5.236 + 1.45));
    let tatter = 0.18 * fbm2(vec2<f32>(xm * 4.2 + wseed.x * 1.4, wseed.y * 1.4 + 2.1));
    let max_v = clamp(0.48 + edge_hang + scallop_a + scallop_b + tatter, 0.28, 0.88);
    let bottom_guard = 1.0 - smoothstep(mix(0.84, 0.72, free_b), 0.96, v_norm);
    let curtain_mask = (1.0 - smoothstep(max_v - 0.22, max_v, v_norm)) * bottom_guard * side_guard;

    // Non-permanent interactive cobweb tearing & parting when Rayman or a thrown fist
    // moves through a cobweb: snaps a jagged ragged hole, elastically recoils the torn
    // spider-web threads outward, and trembles crisp frayed silk fibers along the rim
    // (zero foggy white halo) before slowly knitting back together over ~9 seconds.
    var tear_keep = 1.0;
    var tear_rim = 0.0;
    var tear_warp = vec2<f32>(0.0);
    for (var ti = 0u; ti < 8u; ti = ti + 1u) {
        let tp = deform_info.tear_pos[ti];
        if (tp.w > 0.01) {
            let td = deform_info.tear_dir[ti];
            let delta = in.world - tp.xyz;
            let d_tear = length(delta);
            let max_r = max(td.w, 0.55) * (0.45 + 0.72 * tp.w);
            if (d_tear < max_r * 1.85) {
                let tn = fbm2(vec2<f32>(xm * 7.5 + f32(ti) * 3.1, v * 7.5 - t * 0.38 * tp.w));
                let ragged_r = max_r * (0.66 + 0.48 * tn);
                let hole = smoothstep(ragged_r * 0.76, ragged_r * 1.14, d_tear);
                tear_keep = min(tear_keep, hole);
                let rim_band = smoothstep(ragged_r * 0.74, ragged_r * 1.04, d_tear)
                    * (1.0 - smoothstep(ragged_r * 1.08, ragged_r * 1.65, d_tear));
                // Elastic silk recoil pulls surviving strands slightly outward & droops them
                let push_u = clamp((delta.x + delta.y) / max(d_tear, 0.25), -1.0, 1.0);
                let flutter = sin(t * 7.2 + xm * 14.0 + v * 11.0 + f32(ti)) * 0.018 * tp.w;
                tear_warp += vec2<f32>(push_u * 0.075 + flutter, 0.055 + flutter * 0.6) * (rim_band * tp.w);
                tear_rim = max(tear_rim, rim_band * tp.w);
            }
        }
    }
    let xm_t = xm - tear_warp.x;
    let v_t = clamp(v - tear_warp.y, 0.0, 1.0);
    let p_t = vec2<f32>(xm_t, v_t);

    // 1. Aspect-correct seamlessly tiled circular spider orb-webs (each metric tile ~0.78 wide).
    //    Checking current cell + 2 immediate neighbors allows organic overlap with zero clipping seams!
    let tile_w = 0.78;
    let base_cell = floor(xm_t / tile_w);
    var orbs = 0.0;
    for (var dc = -1; dc <= 1; dc = dc + 1) {
        let cid = base_cell + f32(dc);
        let h0 = hash2(vec2<i32>(i32(cid), 17));
        let h1 = hash2(vec2<i32>(i32(cid) * 3 + 11, 41));
        let h2 = hash2(vec2<i32>(i32(cid) * 7 + 5, 73));
        let cx = (cid + 0.22 + 0.56 * h0) * tile_w;
        let cy = 0.12 + 0.16 * h1;
        let rad = 0.34 + 0.18 * h2;
        let spokes = 12.0 + floor(h0 * 5.0);
        let rings = 10.0 + floor(h1 * 6.0);
        orbs = max(orbs, orb_web_layer(p_t, vec2<f32>(cx, cy), rad, spokes, rings, 1.7 + cid * 2.9, uv_aa));
    }

    // 2. Metric-scaled sweeping catenary silk festoons (scaled to real span width — zero vertical streaks!)
    let wob1 = (noise2(vec2<f32>(xm_t * 7.5 + wseed.x, v_t * 7.0 + 3.1)) - 0.5) * 0.022;
    let wob2 = (noise2(vec2<f32>(xm_t * 11.5 - wseed.y, v_t * 10.0 + 9.4)) - 0.5) * 0.014;
    var festoons = 0.0;
    festoons = max(festoons, catenary_strand(xm_t, v_t, 0.76, 0.05, 0.04, 0.36, 0.00120, wob1, uv_aa));
    festoons = max(festoons, catenary_strand(xm_t, v_t, 1.32, 0.27, 0.03, 0.42, 0.00105, wob2, uv_aa));
    festoons = max(festoons, catenary_strand(xm_t, v_t, 2.05, 0.61, 0.07, 0.28, 0.00095, wob1 * 0.8, uv_aa));
    festoons = max(festoons, catenary_strand(xm_t, v_t, 1.02, 0.78, 0.11, 0.44, 0.00100, wob2, uv_aa));

    // 3. Torn dusty gossamer silk membrane concentrated near ceiling anchor & corners
    let veil_n = fbm2(vec2<f32>(xm_t * 3.6 + wseed.x, v_t * 5.6 + wseed.y));
    let holes = fbm2(vec2<f32>(xm_t * 8.5 - wseed.y, v_t * 10.2 + 4.7));
    let top_drape = (1.0 - smoothstep(0.08, 0.58, v_norm)) * (1.0 - 0.85 * free_t);
    let corner_drape = pow(abs(single_u * 2.0 - 1.0), 1.9) * (1.0 - smoothstep(0.25, 0.76, v_norm)) * (1.0 - 0.70 * max(free_l, free_r));
    let tattered = smoothstep(0.36, 0.68, veil_n) * smoothstep(0.32, 0.62, holes);
    let gossamer = tattered * clamp(top_drape * 0.82 + corner_drape * 0.58 + 0.14, 0.0, 1.0) * curtain_mask * tear_keep;

    // Fine dusty micro-filaments + crisp frayed silk threads along the torn hole rim (zero blurry haze!)
    let micro_s = smoothstep(0.68, 0.92, noise2(vec2<f32>(xm_t * 20.0 + wob1 * 10.0, v_t * 23.0 + wseed.x)));
    let raw_strands = max(orbs, festoons);
    let fray_hair = 1.0 - smoothstep(0.001, 0.032, abs(fract(xm_t * 9.5 + noise2(vec2<f32>(xm_t * 8.0, v_t * 11.0 - t * 1.4)) * 0.55) - 0.5));
    let torn_strands = (raw_strands * 0.55 + fray_hair * 0.35 * smoothstep(0.38, 0.82, holes)) * tear_rim * tear_keep * curtain_mask;
    let threads = clamp(
        (raw_strands * (0.48 + 0.52 * curtain_mask) + micro_s * gossamer * 0.45) * tear_keep + torn_strands,
        0.0,
        1.0,
    ) * bottom_guard * side_guard;

    let alpha = clamp((threads * 0.78 + gossamer * 0.26) * material.water.x, 0.0, 0.80);
    if (alpha < 0.015) {
        return vec4<f32>(0.0);
    }

    // Backlit dusty-ivory silk shading: picks up cave/mansion ambient + nearby warm torch lights
    let rim = pow(1.0 - abs(dot(n_geo, view)), 2.0);
    let silk_base = mix(vec3<f32>(0.72, 0.70, 0.65), vec3<f32>(0.90, 0.87, 0.82), threads);
    let ambient = max(in.color.rgb, vec3<f32>(0.34, 0.32, 0.30));
    let torch_scatter = dl.diffuse * 0.88;
    let backlight = select(vec3<f32>(0.0), vec3<f32>(0.22, 0.21, 0.19) * rim + torch_scatter * (0.34 + 0.40 * rim), modern);
    var rgb = silk_base * (ambient * 0.84 + torch_scatter * 0.54) + backlight * (0.42 + 0.52 * threads);

    let dist_cb = distance(in.world, camera.eye.xyz);
    let fog = fog_amount(in.world, dist_cb);
    let fog_rgb = fog_tint(dist_cb);
    rgb = mix(rgb, fog_rgb, fog);
    return vec4<f32>(rgb * alpha, alpha);
}

// World-space metric-tangent Steep Parallax Occlusion Mapping (POM):
// mid-plane zero-mean centering, offset limiting + grazing-angle & crease-edge
// fade, fixed 12-step march + 4-step binary search refinement on a pre-smoothed
// height mip (zero step popping, zero stretched-UV sideways sliding), plus
// aligned central-difference world-space normal mapping and cavity self-shadowing.
struct PomResult {
    albedo: vec4<f32>,
    normal: vec3<f32>,
    self_shadow: f32,
};

struct SurfaceMetricBasis {
    valid: bool,
    // Dual tangent vectors `∇_world u` and `∇_world v` (units: 1 / world_unit).
    // Satisfies: `Δu = dot(w, grad_u)`, `Δv = dot(w, grad_v)` for any tangent vector `w`,
    // and `∇_world h = grad_u * (∂h/∂u) + grad_v * (∂h/∂v)` even on stretched or skewed UVs.
    grad_u: vec3<f32>,
    grad_v: vec3<f32>,
    pom_lod: f32,
    tex_sz: vec2<f32>,
};

fn pom_height_lod(uv: vec2<f32>, lod: f32) -> f32 {
    let rgb = textureSampleLevel(tex0, samp0, uv, lod).rgb;
    let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
    return clamp((luma - 0.14) * 1.24, 0.0, 1.0);
}

fn build_surface_metric_basis(
    n_geo: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    duvx_raw: vec2<f32>,
    duvy_raw: vec2<f32>,
    duvx_grad: vec2<f32>,
    duvy_grad: vec2<f32>,
) -> SurfaceMetricBasis {
    let det_uv = duvx_raw.x * duvy_raw.y - duvx_raw.y * duvx_raw.x;
    if (abs(det_uv) < 1e-8) {
        return SurfaceMetricBasis(false, vec3<f32>(0.0), vec3<f32>(0.0), 0.0, vec2<f32>(1.0));
    }
    let inv_det = 1.0 / det_uv;
    // World-space Jacobian columns `T = ∂P/∂u`, `B = ∂P/∂v` projected onto tangent plane.
    let t_raw = (dx * duvy_raw.y - dy * duvx_raw.y) * inv_det;
    let b_raw = (dy * duvx_raw.x - dx * duvy_raw.x) * inv_det;
    let t_ortho = t_raw - n_geo * dot(t_raw, n_geo);
    let b_ortho = b_raw - n_geo * dot(b_raw, n_geo);
    let g00 = dot(t_ortho, t_ortho);
    let g01 = dot(t_ortho, b_ortho);
    let g11 = dot(b_ortho, b_ortho);
    let gdet = g00 * g11 - g01 * g01;
    // Reject degenerate / nearly-collinear UV triangles so dual basis never blows up.
    if (g00 < 1e-5 || g11 < 1e-5 || gdet < max(g00 * g11 * 0.02, 1e-7)) {
        return SurfaceMetricBasis(false, vec3<f32>(0.0), vec3<f32>(0.0), 0.0, vec2<f32>(1.0));
    }
    let inv_gdet = 1.0 / gdet;
    var grad_u = (t_ortho * g11 - b_ortho * g01) * inv_gdet;
    var grad_v = (b_ortho * g00 - t_ortho * g01) * inv_gdet;
    // Clamp max UV-per-world density (prevents spikes on tiny degenerate triangles).
    let gu_len = length(grad_u);
    let gv_len = length(grad_v);
    if (gu_len > 3.5) {
        grad_u *= 3.5 / gu_len;
    }
    if (gv_len > 3.5) {
        grad_v *= 3.5 / gv_len;
    }

    let tex_sz = max(vec2<f32>(textureDimensions(tex0)), vec2<f32>(1.0));
    let tx_dx = duvx_grad * tex_sz;
    let tx_dy = duvy_grad * tex_sz;
    let pom_lod = 0.5 * log2(max(max(dot(tx_dx, tx_dx), dot(tx_dy, tx_dy)), 1.0));
    return SurfaceMetricBasis(true, grad_u, grad_v, pom_lod, tex_sz);
}

// 4-tap central-difference world-space normal map + view-invariant directional cavity shadow.
fn eval_metric_normal_and_shadow(
    uv_base: vec2<f32>,
    n_geo: vec3<f32>,
    key_dir: vec3<f32>,
    basis: SurfaceMetricBasis,
    world_depth: f32,
    normal_fade: f32,
    shadow_fade: f32,
    normal_gain: f32,
) -> vec4<f32> {
    let n_lod = basis.pom_lod + 0.35;
    let texel_uv = clamp(exp2(n_lod) / basis.tex_sz, vec2<f32>(0.0008), vec2<f32>(0.025));
    let hu_p = pom_height_lod(uv_base + vec2<f32>(texel_uv.x, 0.0), n_lod);
    let hu_m = pom_height_lod(uv_base - vec2<f32>(texel_uv.x, 0.0), n_lod);
    let hv_p = pom_height_lod(uv_base + vec2<f32>(0.0, texel_uv.y), n_lod);
    let hv_m = pom_height_lod(uv_base - vec2<f32>(0.0, texel_uv.y), n_lod);
    let dh_du = (hu_p - hu_m) / (2.0 * texel_uv.x);
    let dh_dv = (hv_p - hv_m) / (2.0 * texel_uv.y);

    // Physical slope = world-space height gradient × relief amplitude (scale-invariant across UV densities).
    let bump_h = clamp(world_depth * normal_gain, 0.022, 0.085);
    let slope = (basis.grad_u * dh_du + basis.grad_v * dh_dv) * bump_h;
    let slen = length(slope);
    let clamped_slope = select(slope, slope * (0.90 / slen), slen > 0.90);
    let n_out = normalize(n_geo - clamped_slope * normal_fade);

    // 1-tap directional cavity self-shadowing along `key_dir` projected into UV space.
    var self_shadow = 1.0;
    if (shadow_fade > 0.01) {
        let s_lod = basis.pom_lod + 0.65;
        let h_center = pom_height_lod(uv_base, s_lod);
        var l_shift = vec2<f32>(dot(key_dir, basis.grad_u), dot(key_dir, basis.grad_v)) * (world_depth * 0.52);
        let l_len = length(l_shift);
        if (l_len > 0.036) {
            l_shift *= 0.036 / l_len;
        }
        let h_lit = pom_height_lod(uv_base + l_shift, s_lod);
        self_shadow = 1.0 - clamp((h_lit - h_center - 0.04) * 1.65, 0.0, 0.42) * shadow_fade;
    }
    return vec4<f32>(n_out, self_shadow);
}

// Stabilized world-space Steep Parallax Occlusion Mapping (POM).
// Rich 3D relief with zero view-angle swimming or step popping:
// - Exact 2×2 metric tangent Jacobian keeps UV shift collinear with the 3D view ray even on stretched UVs
// - Mid-plane centering (`uv0 + 0.5*shift -> uv0 - 0.5*shift`) pins average stone dead-still at `uv0`
// - Offset-limited depth + smooth grazing-angle (`0.12..0.38`) & crease-edge taper
// - Fixed 12-step march + 4-step binary search (192 effective layers) + secant finish on pre-filtered mip
fn eval_steep_pom(
    uv0: vec2<f32>,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    key_dir: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    duvx_raw: vec2<f32>,
    duvy_raw: vec2<f32>,
    duvx_grad: vec2<f32>,
    duvy_grad: vec2<f32>,
    depth: f32,
    dist_eye: f32,
    n_edge: f32,
) -> PomResult {
    let world_fp = max(length(dx), length(dy));
    let fp_aa = 1.0 - smoothstep(0.065, 0.28, world_fp);
    let normal_fade = (1.0 - smoothstep(22.0, 42.0, dist_eye)) * fp_aa;
    if (normal_fade <= 0.01) {
        return PomResult(t0_raw, n_geo, 1.0);
    }
    let basis = build_surface_metric_basis(n_geo, dx, dy, duvx_raw, duvy_raw, duvx_grad, duvy_grad);
    if (!basis.valid) {
        return PomResult(t0_raw, n_geo, 1.0);
    }
    let world_depth = clamp(depth * 11.5, 0.08, 0.42);
    let dist_fade = (1.0 - smoothstep(18.0, 32.0, dist_eye)) * fp_aa;
    let ndv = clamp(dot(view, n_geo), 0.0, 1.0);
    // Keep full punchy 3D depth across normal viewing angles while smoothly tapering before extreme grazing silhouettes.
    let angle_fade = smoothstep(0.12, 0.38, ndv);
    let crease_fade = 1.0 - smoothstep(0.10, 0.30, n_edge);
    let pom_fade = dist_fade * angle_fade * crease_fade;

    if (pom_fade <= 0.01) {
        let ns = eval_metric_normal_and_shadow(uv0, n_geo, key_dir, basis, world_depth * 0.65, normal_fade, dist_fade, 0.36);
        return PomResult(t0_raw, ns.xyz, ns.w);
    }

    // Exact world-to-UV projection with smooth offset limiting (no `1 / ndv` blowup at silhouettes).
    let vz = mix(max(ndv, 0.48), 1.0, 0.25);
    let eff_world_depth = world_depth * pom_fade;
    var total_shift = vec2<f32>(dot(view, basis.grad_u), dot(view, basis.grad_v)) * (eff_world_depth / vz);
    let max_uv_shift = min(depth * 1.95, 0.058) * pom_fade;
    let shift_len = length(total_shift);
    if (shift_len > max_uv_shift && shift_len > 1e-6) {
        total_shift *= max_uv_shift / shift_len;
    }

    // Slightly pre-filtered mip keeps mortar seams crisp while filtering 1-texel speckles.
    let search_lod = basis.pom_lod + 0.35;
    let steps = 12u;
    let layer_step = 1.0 / f32(steps);
    let delta_uv = total_shift * layer_step;

    // Mid-plane centered march: layer 1.0 (+0.5*shift) down to layer 0.0 (-0.5*shift)
    // so average height `0.5` remains pinned dead-still at `uv0` across all viewing angles.
    var cur_uv = uv0 + total_shift * 0.5;
    var cur_layer = 1.0;
    var cur_h = pom_height_lod(cur_uv, search_lod);
    var prev_uv = cur_uv;
    var prev_layer = cur_layer;
    var prev_h = cur_h;
    var hit_step = 0u;

    for (var i = 0u; i < 12u; i++) {
        if (cur_h >= cur_layer) {
            break;
        }
        prev_uv = cur_uv;
        prev_layer = cur_layer;
        prev_h = cur_h;
        cur_uv -= delta_uv;
        cur_layer -= layer_step;
        cur_h = pom_height_lod(cur_uv, search_lod);
        hit_step = i + 1u;
    }

    var uv_pom = cur_uv;
    if (hit_step > 0u) {
        // 4-step binary search bisection + final secant refinement (192 effective layers, zero stair-stepping).
        var lo_uv = prev_uv;
        var hi_uv = cur_uv;
        var lo_layer = prev_layer;
        var hi_layer = cur_layer;
        var lo_h = prev_h;
        var hi_h = cur_h;
        for (var b = 0u; b < 4u; b++) {
            let mid_uv = 0.5 * (lo_uv + hi_uv);
            let mid_layer = 0.5 * (lo_layer + hi_layer);
            let mid_h = pom_height_lod(mid_uv, search_lod);
            if (mid_h >= mid_layer) {
                hi_uv = mid_uv;
                hi_layer = mid_layer;
                hi_h = mid_h;
            } else {
                lo_uv = mid_uv;
                lo_layer = mid_layer;
                lo_h = mid_h;
            }
        }
        let after = max(hi_h - hi_layer, 0.0);
        let before = max(lo_layer - lo_h, 0.0);
        let w = after / max(after + before, 1e-5);
        uv_pom = mix(hi_uv, lo_uv, w);
    }

    let albedo = textureSampleGrad(tex0, samp0, uv_pom, duvx_grad, duvy_grad);
    let ns = eval_metric_normal_and_shadow(uv_pom, n_geo, key_dir, basis, world_depth * 0.65, normal_fade, dist_fade, 0.38);
    return PomResult(albedo, ns.xyz, ns.w);
}

// Dual-layer animated Voronoi/interference caustics projected onto submerged
// surfaces (`world.z < water_z`). Zero texture fetches; only evaluated underwater.
fn caustic_wave(p: vec2<f32>, t: f32) -> f32 {
    var uv = p;
    var acc = 0.0;
    let w1 = sin(uv.x * 1.45 + t * 1.35 + cos(uv.y * 1.25 - t * 1.05));
    let w2 = cos(uv.y * 1.65 - t * 1.15 + sin(uv.x * 1.35 + t * 0.92));
    uv += vec2<f32>(w1, w2) * 0.42;
    let c1 = abs(sin(uv.x * 2.1 + uv.y * 1.3 + t * 1.6) + cos(uv.y * 2.3 - uv.x * 1.5 - t * 1.3));
    let c2 = abs(sin(uv.x * 3.1 - uv.y * 2.4 - t * 1.9) + cos(uv.x * 1.8 + uv.y * 2.9 + t * 1.5));
    let ridge1 = pow(clamp(1.0 - c1 * 0.55, 0.0, 1.0), 4.0);
    let ridge2 = pow(clamp(1.0 - c2 * 0.55, 0.0, 1.0), 4.5);
    acc = ridge1 * 0.65 + ridge2 * 0.55;
    return clamp(acc, 0.0, 1.4);
}

// Exact bilinear signed world-unit distance to this level's horizontal liquid water
// triangle shoreline (> 0 strictly inside water, <= 0 on dry land / tunnels / bridges).
fn water_mask_sdf(xy: vec2<f32>) -> f32 {
    if (camera.water_mask_rect.z <= 0.0) {
        return 4.0;
    }
    let u = (xy.x - camera.water_mask_rect.x) * camera.water_mask_rect.z;
    let v = (xy.y - camera.water_mask_rect.y) * camera.water_mask_rect.w;
    if (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0) {
        return -4.0;
    }
    let s = textureSampleLevel(water_mask, deform_samp, vec2<f32>(u, v), 0.0).r;
    return (s - 0.5) * 8.0;
}

// Finds the lowest active water volume strictly above `world.z` whose XY footprint
// contains `world.xy`, returning `vec2(water_z, smooth_edge_weight)`. Combines sector-
// culled `water_boxes` with the exact triangle-SDF `water_mask` so curved shorelines
// and narrow dry tunnels/bridges inside large water meshes never receive caustics.
fn water_above(world: vec3<f32>) -> vec2<f32> {
    var best_z = 1e9;
    var best_w = 0.0;
    var sampled_mask = false;
    var mask_dist = 4.0;
    for (var i = 0; i < 4; i = i + 1) {
        let wz = camera.water_zs[i];
        if (wz < -1e8 || world.z >= wz) {
            continue;
        }
        let b = camera.water_boxes[i];
        var edge = min(min(world.x - b.x, b.z - world.x), min(world.y - b.y, b.w - world.y));
        if (edge <= 0.0) {
            continue;
        }
        if (!sampled_mask) {
            mask_dist = water_mask_sdf(world.xy);
            sampled_mask = true;
        }
        edge = min(edge, mask_dist);
        if (edge > 0.0) {
            let w = smoothstep(0.0, 0.45, edge);
            if (wz < best_z - 0.05) {
                best_z = wz;
                best_w = w;
            } else if (abs(wz - best_z) <= 0.05) {
                best_w = max(best_w, w);
            }
        }
    }
    return vec2<f32>(best_z, best_w);
}

// Capillary shoreline wetness strictly along the exact curved banks of nearby active water pools.
fn shoreline_wetness(world: vec3<f32>, n_geo: vec3<f32>) -> f32 {
    var best = 0.0;
    var sampled_mask = false;
    var mask_dist = 4.0;
    for (var i = 0; i < 4; i = i + 1) {
        let wz = camera.water_zs[i];
        if (wz < -1e8) {
            continue;
        }
        let above_w = world.z - wz;
        if (above_w <= -0.55 || above_w >= 1.15) {
            continue;
        }
        let b = camera.water_boxes[i];
        var edge = min(min(world.x - b.x, b.z - world.x), min(world.y - b.y, b.w - world.y));
        if (edge <= -1.35) {
            continue;
        }
        if (!sampled_mask) {
            mask_dist = water_mask_sdf(world.xy);
            sampled_mask = true;
        }
        edge = min(edge, mask_dist);
        if (edge <= -1.35) {
            continue;
        }
        let xy_w = smoothstep(-1.35, -0.05, edge);
        let band_h = 0.68 + 0.28 * noise2(world.xy * 0.62);
        let w = (1.0 - smoothstep(0.04, band_h, above_w))
            * smoothstep(-0.55, -0.08, above_w)
            * smoothstep(-0.35, 0.15, n_geo.z + 0.35)
            * xy_w;
        best = max(best, w);
    }
    return best;
}

fn underwater_caustics(world: vec3<f32>, n_geo: vec3<f32>, dist_eye: f32) -> vec3<f32> {
    if (dist_eye >= 60.0) {
        return vec3<f32>(0.0);
    }
    let wa = water_above(world);
    if (wa.y <= 0.001) {
        return vec3<f32>(0.0);
    }
    let sub_depth = wa.x - world.z;
    if (sub_depth <= 0.0) {
        return vec3<f32>(0.0);
    }
    let up_facing = smoothstep(-0.25, 0.42, n_geo.z);
    if (up_facing <= 0.01) {
        return vec3<f32>(0.0);
    }
    let dist_fade = 1.0 - smoothstep(34.0, 60.0, dist_eye);
    let surface_fade = smoothstep(0.0, 0.28, sub_depth);
    // Shallow riverbeds stay brightest; deep underwater arenas (like moor_19) retain lively caustic light.
    let depth_fade = 0.28 + 0.72 * exp(-sub_depth * 0.048);
    let t = camera.time.x;
    // Slight directional refraction slant along key sunlight + RGB prism dispersion
    let p_base = (world.xy + vec2<f32>(0.22, 0.18) * min(sub_depth, 18.0)) * 0.56;
    let disp = clamp(0.05 + sub_depth * 0.012, 0.05, 0.17);
    let cr = caustic_wave(p_base + vec2<f32>(disp, 0.0), t);
    let cg = caustic_wave(p_base, t);
    let cb = caustic_wave(p_base - vec2<f32>(disp, disp * 0.6), t);
    let chroma = vec3<f32>(cr * 0.85, cg * 1.08, cb * 1.24);
    return chroma * (up_facing * surface_fade * depth_fade * dist_fade * wa.y * 0.68);
}

// View-dependent 3D pinpoint micro-facet crystal glitter for alpine snow & glacial ice.
// Uses a 3D cell lattice with radial pinpoint kernels so slopes never show stripes/blocks.
fn snow_sparkle(world: vec3<f32>, n_geo: vec3<f32>, view: vec3<f32>, key_dir: vec3<f32>, dist_eye: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.01 || dist_eye >= 28.0) {
        return vec3<f32>(0.0);
    }
    // Only sparkle on snow-covered upward-to-gently-sloped terrain (never steep cliffs),
    // damped by pixel footprint so distant snow slopes never shimmer/alias.
    let world_fp = max(length(dpdx(world)), length(dpdy(world)));
    let fp_aa = 1.0 - smoothstep(0.025, 0.11, world_fp);
    let fade = (1.0 - smoothstep(10.0, 26.0, dist_eye)) * smoothstep(0.42, 0.80, n_geo.z) * fp_aa;
    if (fade <= 0.01) {
        return vec3<f32>(0.0);
    }
    let half_v = normalize(key_dir + view);
    var glint = 0.0;
    for (var layer = 0; layer < 2; layer = layer + 1) {
        let scale = select(26.0, 44.0, layer == 1);
        let wp = world * scale + vec3<f32>(f32(layer) * 19.3, f32(layer) * 7.1, f32(layer) * 13.7);
        let cell = floor(wp);
        let f = fract(wp);
        let ci = vec2<i32>(i32(cell.x) + i32(cell.z) * 53, i32(cell.y) + i32(cell.z) * 97);
        let h1 = hash2(ci + vec2<i32>(11, 3));
        let h2 = hash2(ci + vec2<i32>(29, 17));
        let h3 = hash2(ci + vec2<i32>(53, 7));
        let h4 = hash2(ci + vec2<i32>(71, 43));
        let center = vec3<f32>(0.2 + 0.6 * h1, 0.2 + 0.6 * h2, 0.2 + 0.6 * h4);
        let dot_mask = smoothstep(0.26, 0.04, length(f - center));
        let mn = normalize(n_geo + vec3<f32>(h1 - 0.5, h2 - 0.5, 0.35) * 0.85);
        let align = pow(max(dot(mn, half_v), 0.0), 120.0);
        let sparse = smoothstep(0.70, 0.98, h3);
        glint += dot_mask * align * sparse * select(1.0, 0.75, layer == 1);
    }
    return vec3<f32>(1.10, 1.32, 1.75) * (glint * amount * fade * 1.85);
}

struct DeformDetail {
    normal: vec3<f32>,
    depression: f32,
    rim: f32,
};

// High-resolution finite-difference footprint & snowball-trench normal + recess AO
// from the sliding 512x512 deform heightfield so trails stay crisp across the full slope.
fn eval_deform_detail(world: vec3<f32>, n_in: vec3<f32>, deform_strength: f32, dist_eye: f32) -> DeformDetail {
    var res = DeformDetail(n_in, 0.0, 0.0);
    if (deform_strength <= 0.01 || deform_info.rect.w < 0.5 || dist_eye >= 72.0) {
        return res;
    }
    let span = max(deform_info.rect.z, 1.0);
    let duv = (world.xy - deform_info.rect.xy) / span;
    if (duv.x <= 0.02 || duv.x >= 0.98 || duv.y <= 0.02 || duv.y >= 0.98) {
        return res;
    }
    let edge = smoothstep(0.02, 0.08, min(min(duv.x, 1.0 - duv.x), min(duv.y, 1.0 - duv.y)));
    let dist_fade = 1.0 - smoothstep(50.0, 72.0, dist_eye);
    let w = edge * dist_fade * deform_strength;
    let c = textureSampleLevel(deform_tex, deform_samp, duv, 0.0);
    let e = 1.25 / f32(textureDimensions(deform_tex).x);
    let xp = textureSampleLevel(deform_tex, deform_samp, duv + vec2<f32>(e, 0.0), 0.0);
    let xm = textureSampleLevel(deform_tex, deform_samp, duv - vec2<f32>(e, 0.0), 0.0);
    let yp = textureSampleLevel(deform_tex, deform_samp, duv + vec2<f32>(0.0, e), 0.0);
    let ym = textureSampleLevel(deform_tex, deform_samp, duv - vec2<f32>(0.0, e), 0.0);
    let h_at = vec4<f32>(
        xp.r - xp.g * 0.35,
        xm.r - xm.g * 0.35,
        yp.r - yp.g * 0.35,
        ym.r - ym.g * 0.35,
    );
    // Positive depression slopes downward (-Z), so gradient points inward toward track rim
    let gx = (h_at.x - h_at.y) * (1.55 * w);
    let gy = (h_at.z - h_at.w) * (1.55 * w);
    res.normal = normalize(n_in + vec3<f32>(gx, gy, 0.0));
    res.depression = clamp(c.r * w, 0.0, 1.0);
    res.rim = clamp(c.g * w, 0.0, 1.0);
    return res;
}

fn rain_sky_z_at(xy: vec2<f32>) -> f32 {
    let u = (xy.x - rain_info.rect.x) * rain_info.rect.z;
    let v = (xy.y - rain_info.rect.y) * rain_info.rect.w;
    if (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0) {
        return -1.0e6;
    }
    let sz = i32(round(rain_info.params.z));
    let px = clamp(vec2<i32>(i32(u * rain_info.params.z), i32(v * rain_info.params.z)), vec2<i32>(0), vec2<i32>(sz - 1));
    return textureLoad(rain_map, px, 0).r;
}

// Smooth 5-tap sky exposure (`0` under cave ceilings/roofs/scaffolds or outside the
// playable `SkyHeightMap` footprint, `1` open to sky) so rain puddles and wetness dry
// naturally across cave mouths/roof eaves and never paint distant black backdrop skirts.
fn rain_sky_exposure(world: vec3<f32>) -> f32 {
    if (rain_info.params.x <= 0.005 && rain_info.params.y <= 0.005) {
        return 0.0;
    }
    let z0 = rain_sky_z_at(world.xy);
    if (z0 < -5.0e5) {
        return 0.0;
    }
    let e0 = 1.0 - smoothstep(0.38, 1.35, z0 - world.z);
    let e1 = 1.0 - smoothstep(0.38, 1.35, rain_sky_z_at(world.xy + vec2<f32>(0.65, 0.0)) - world.z);
    let e2 = 1.0 - smoothstep(0.38, 1.35, rain_sky_z_at(world.xy - vec2<f32>(0.65, 0.0)) - world.z);
    let e3 = 1.0 - smoothstep(0.38, 1.35, rain_sky_z_at(world.xy + vec2<f32>(0.0, 0.65)) - world.z);
    let e4 = 1.0 - smoothstep(0.38, 1.35, rain_sky_z_at(world.xy - vec2<f32>(0.0, 0.65)) - world.z);
    return e0 * 0.40 + (e1 + e2 + e3 + e4) * 0.15;
}

// Organic rotated multi-octave rain puddle basin field (`0..1`, matched in `ao.wgsl`).
fn rain_puddle_field(xy: vec2<f32>) -> f32 {
    let r1 = vec2<f32>(xy.x * 0.8746 - xy.y * 0.4848, xy.x * 0.4848 + xy.y * 0.8746);
    let r2 = vec2<f32>(xy.x * 0.2924 - xy.y * 0.9563, xy.x * 0.9563 + xy.y * 0.2924);
    let warp = vec2<f32>(noise2(r1 * 0.11 + vec2<f32>(2.3, 6.7)) - 0.5, noise2(r2 * 0.11 + vec2<f32>(9.1, 1.4)) - 0.5) * 2.2;
    let p = xy + warp;
    let q1 = vec2<f32>(p.x * 0.8746 - p.y * 0.4848, p.x * 0.4848 + p.y * 0.8746);
    let q2 = vec2<f32>(p.x * 0.2924 - p.y * 0.9563, p.x * 0.9563 + p.y * 0.2924);
    let macro_n = noise2(q1 * 0.135 + vec2<f32>(4.1, 11.7));
    let mid_n = noise2(q2 * 0.34 + vec2<f32>(17.3, 5.2));
    let fine_n = noise2(q1 * 0.82 + vec2<f32>(23.8, 19.4));
    return macro_n * 0.56 + mid_n * 0.31 + fine_n * 0.13;
}

// Concentric animated raindrop ripples perturbing flat puddle water normals.
fn rain_ripple_layer(xy: vec2<f32>, time: f32, scale: f32, seed_off: vec2<i32>) -> vec2<f32> {
    let p = xy * scale;
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let h0 = hash2(cell + seed_off);
    let h1 = hash2(cell + seed_off + vec2<i32>(37, 91));
    let h2 = hash2(cell + seed_off + vec2<i32>(73, 19));
    let center = vec2<f32>(0.22 + 0.56 * h0, 0.22 + 0.56 * h1);
    let age = fract(time * (0.78 + 0.32 * h2) + h0 * 3.7 + h1 * 1.9);
    let rel = f - center;
    let d = length(rel);
    let r = age * 0.46;
    let dist_ring = d - r;
    let wave = sin(dist_ring * 36.0) * exp(-abs(dist_ring) * 15.0);
    let env = smoothstep(0.0, 0.08, age) * (1.0 - smoothstep(0.35, 1.0, age)) * smoothstep(0.48, 0.12, d);
    let dir = rel / max(d, 1e-3);
    return dir * (wave * env);
}

fn rain_ripple_normal(xy: vec2<f32>, time: f32, dist_eye: f32) -> vec2<f32> {
    let fade = 1.0 - smoothstep(14.0, 28.0, dist_eye);
    if (fade <= 0.01) {
        return vec2<f32>(0.0);
    }
    let a = rain_ripple_layer(xy, time, 0.85, vec2<i32>(11, 29));
    let b = rain_ripple_layer(xy + vec2<f32>(0.41, 0.67), time * 1.13 + 1.7, 1.32, vec2<i32>(53, 87));
    return (a + b * 0.85) * (0.24 * fade);
}

// ---- Moor_60 spectral chamber shaders (blinking lights, ghost architecture, light shafts) ----

fn hash33(p: vec3<f32>) -> vec3<f32> {
    let q = vec3<f32>(
        dot(p, vec3<f32>(127.1, 311.7, 74.7)),
        dot(p, vec3<f32>(269.5, 183.3, 246.1)),
        dot(p, vec3<f32>(113.5, 271.9, 124.6)),
    );
    return fract(sin(q) * 43758.5453123);
}

fn spectral_star_layer(wp: vec3<f32>, cell_size: f32, t: f32, drift: f32, seed_off: vec3<f32>, star_rad: f32, density: f32) -> vec3<f32> {
    let p = (wp + vec3<f32>(0.0, 0.0, -t * drift)) / cell_size + seed_off;
    let cell = floor(p);
    let f = fract(p);
    let rnd = hash33(cell);
    // Keep star centers safely inside [0.22..0.78] so bokeh glows never clip at cell boundaries.
    let present = smoothstep(density, density + 0.06, fract(rnd.x * 19.37 + rnd.y * 7.13 + rnd.z * 3.91));
    if (present < 0.001) {
        return vec3<f32>(0.0);
    }
    let center = vec3<f32>(0.22) + rnd * 0.56;
    let delta = f - center;
    let d = length(delta);

    // Individual organic twinkling / blinking phase & speed per light
    let freq = 0.75 + rnd.y * 2.45;
    let phase = rnd.x * 6.2831853 + rnd.z * 11.7;
    let blink_wave = 0.5 + 0.5 * sin(t * freq + phase);
    let twinkle = mix(0.14, 1.0, pow(blink_wave, 2.35));

    // Crisp incandescent core + silky Gaussian bokeh halo
    let core = exp(-pow(d / max(star_rad * 0.22, 0.012), 2.0));
    let halo = exp(-pow(d / max(star_rad * 0.78, 0.035), 2.0)) * 0.46;
    let edge_fade = 1.0 - smoothstep(star_rad * 1.12, 0.215, d);

    // Delicate 4-point star flare on the brightest twinkling stars
    let cross_x = exp(-abs(delta.x) * 48.0) * exp(-length(delta.yz) * 14.0);
    let cross_z = exp(-abs(delta.z) * 48.0) * exp(-length(delta.xy) * 14.0);
    let spike = (cross_x + cross_z) * smoothstep(0.60, 0.94, rnd.z) * pow(blink_wave, 2.6) * 0.75;

    // Ethereal celestial color variety: icy starlight cyan, moonlight silver, soft spirit-violet, rare pale gold
    let hue_sel = fract(rnd.x * 5.7 + rnd.z * 2.3);
    var col = vec3<f32>(0.42, 0.86, 1.0); // ethereal cyan-blue
    if (hue_sel > 0.78) {
        col = vec3<f32>(1.0, 0.90, 0.68); // rare warm moonlight gold
    } else if (hue_sel > 0.48) {
        col = vec3<f32>(0.74, 0.54, 1.0); // astral spirit-violet
    } else if (hue_sel > 0.26) {
        col = vec3<f32>(0.88, 0.96, 1.0); // starlight silver-white
    }

    let bright = (core * 1.85 + halo + spike) * edge_fade * twinkle * present;
    let hot_core = vec3<f32>(1.0, 0.99, 1.0) * (core * twinkle * present * 0.85);
    return col * bright + hot_core;
}

// Mode 5 (`lande/lan_effetour02.gf`, additive): multi-layer 3D world-space twinkling celestial lights
// replacing pixelated 128x128 tiled blinking dot textures in `moor_60`'s ghost chamber.
fn shade_ghost_lights(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dist_eye: f32) -> vec4<f32> {
    let t = camera.time.x;
    let shell_id = material.water2.y;
    let seed_base = select(vec3<f32>(1.3, 4.7, 2.1), vec3<f32>(19.7, 8.3, 13.5), shell_id > 0.5);
    let drift_mul = select(1.0, 1.45, shell_id > 0.5);

    // Gentle parallax sway so the two chamber shells drift gracefully past one another
    let sway = vec3<f32>(sin(t * 0.28 + in.world.z * 0.04) * 0.35, cos(t * 0.23 + in.world.z * 0.03) * 0.35, 0.0);
    let wp = in.world + sway * select(1.0, -1.25, shell_id > 0.5);

    // 3 scales of crisp twinkling stars & luminous spirit motes (zero UV tiling seams!)
    let s_fine = spectral_star_layer(wp, 2.25, t, 0.42 * drift_mul, seed_base, 0.140, 0.42);
    let s_med = spectral_star_layer(wp, 4.35, t, 0.78 * drift_mul, seed_base + vec3<f32>(7.1, 3.3, 5.9), 0.172, 0.50);
    let s_hero = spectral_star_layer(wp, 8.00, t, 0.26 * drift_mul, seed_base + vec3<f32>(14.2, 11.8, 2.4), 0.192, 0.62);

    // Subtle deep twilight shimmer only at grazing vault curves (keeps star contrast razor-sharp)
    let veil_a = sin(wp.x * 0.07 + wp.z * 0.06 - t * 0.32) * cos(wp.y * 0.08 - wp.z * 0.04 + t * 0.25);
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let aurora = vec3<f32>(0.10, 0.22, 0.46) * (smoothstep(0.0, 0.9, veil_a) * 0.022 * pow(1.0 - ndv, 1.8));

    // Respect authored chamber vertex light gradient while preserving vivid jewel-like star contrast
    let chamber_mask = clamp(in.color.rgb, vec3<f32>(0.24), vec3<f32>(1.15));
    let dist_soft = smoothstep(0.6, 3.2, dist_eye);
    let stars = (s_fine * 0.88 + s_med * 1.12 + s_hero * 1.40) * (0.72 + 0.28 * dist_soft);
    let rgb = (stars + aurora) * chamber_mask * select(0.95, 0.78, shell_id > 0.5);
    return vec4<f32>(rgb, 1.0);
}

// Mode 6 (`lande/lan_tourchrome.gf`, additive): luminous ectoplasmic spectral-crystal shader
// replacing flat translucent ghost stairs, pillars & ghost walls in `moor_60`.
fn shade_ghost_arch(
    in: VertexOut,
    luma: f32,
    n_geo: vec3<f32>,
    n_edge: f32,
    view: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    dhx: f32,
    dhy: f32,
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;

    // Derive crisp etched architectural stone & gothic border relief from tex0 gradients
    let eps = max(max(length(duvx), length(duvy)) * 1.25, 0.0025);
    let hu = dot(textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(eps, 0.0), duvx, duvy).rgb, vec3<f32>(0.299, 0.587, 0.114)) - luma;
    let hv = dot(textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(0.0, eps), duvx, duvy).rgb, vec3<f32>(0.299, 0.587, 0.114)) - luma;
    let etch_edge = clamp(length(vec2<f32>(hu, hv)) * 5.8, 0.0, 1.0);

    // Subtle procedural spectral surface normal so ghost crystal facets catch specular glints
    let n_etched = perturb_normal(n_geo, dx, dy, dhx, dhy, dist_eye);
    let ndv = clamp(abs(dot(n_etched, view)), 0.0, 1.0);
    let fresnel = pow(1.0 - ndv, 2.25);

    // Sharp geometric edge highlight picks out every floating stair tread edge, step riser & pillar cornice
    let geom_edge = smoothstep(0.030, 0.22, n_edge);
    let is_tread = smoothstep(0.55, 0.85, abs(n_geo.z));

    // Smooth, silky volumetric ectoplasmic mist waves drifting gently upward (no thin iso-contour lines)
    let wp = in.world;
    let w1 = 0.5 + 0.5 * sin(wp.z * 0.24 - t * 0.85 + sin(wp.x * 0.14 + wp.y * 0.12 + t * 0.30) * 1.6);
    let w2 = 0.5 + 0.5 * cos((wp.x - wp.y) * 0.18 + wp.z * 0.36 - t * 1.15);
    let wisp = smoothstep(0.10, 0.92, w1 * 0.58 + w2 * 0.42);

    // Spectral palette: crystalline ice-cyan treads & rims, deep ethereal sapphire-violet walls
    let ice_cyan = vec3<f32>(0.34, 0.86, 1.00);
    let spirit_violet = vec3<f32>(0.54, 0.42, 0.98);
    let frost_white = vec3<f32>(0.90, 0.97, 1.00);

    let tint_mix = clamp(0.32 + 0.52 * wisp - 0.30 * is_tread, 0.0, 1.0);
    let body_hue = mix(ice_cyan, spirit_violet, tint_mix);

    // Keep distant chamber walls delicately gossamer-translucent so the night sky & twinkling
    // stars shine cleanly through, while foreground ghost stairs & carved stone blocks gleam crisply!
    let far_wall = smoothstep(22.0, 68.0, dist_eye) * (1.0 - is_tread);
    let stone_pattern = mix(0.24, 0.92, smoothstep(0.08, 0.54, luma));
    let interior_gain = mix(0.085, 0.032, far_wall);
    let interior_glow = body_hue * (interior_gain + 0.082 * stone_pattern * mix(1.0, 0.45, far_wall) + 0.075 * is_tread) * (0.65 + 0.45 * wisp);
    let rim_glow = mix(ice_cyan, frost_white, 0.45) * (fresnel * mix(0.48, 0.22, far_wall) * (0.78 + 0.26 * wisp));
    let etch_glow = mix(ice_cyan, frost_white, 0.28) * (etch_edge * (0.24 + 0.18 * (1.0 - ndv)) * mix(1.0, 0.65, far_wall));
    let step_edge_glow = frost_white * (geom_edge * (0.34 + 0.32 * is_tread));

    // Crisp crystalline specular shimmer across faceted spectral stonework & stair treads
    let key_dir = normalize(vec3<f32>(0.28, 0.20, 0.94));
    let h_key = normalize(key_dir + view);
    let spec = frost_white * pow(max(abs(dot(n_etched, h_key)), 0.0), 68.0) * (0.32 + 0.24 * is_tread) * mix(1.0, 0.45, far_wall);

    let v_lit = clamp(in.color.rgb, vec3<f32>(0.30), vec3<f32>(0.94));
    let rgb = (interior_glow + rim_glow + etch_glow + step_edge_glow + spec) * v_lit;
    return vec4<f32>(rgb, 1.0);
}

// Mode 7 (`templeptz/game_shootingstar1.gf`, additive): razor-smooth volumetric shimmering light
// shafts replacing pixelated 128x128 streaked beams in `moor_60`'s ghost chamber & portals.
fn shade_light_shaft(in: VertexOut, tex_luma: f32, n_geo: vec3<f32>, view: vec3<f32>, dist_eye: f32) -> vec4<f32> {
    let t = camera.time.x;

    // `game_shootingstar1.gf` packs violet shaft in u in [0, 0.5) and warm amber-gold shaft in [0.5, 1.0)
    let u_wrap = fract(in.uv0.x);
    let is_gold = u_wrap >= 0.5;
    let u_local = fract(u_wrap * 2.0);
    let r = abs(u_local - 0.5) * 2.0; // 0 at beam axis, 1 at quad edge
    let v_clamped = clamp(in.uv0.y, 0.0, 1.0);

    // Smooth dual-Gaussian volumetric column + soft starburst crown near the top
    let core = exp(-r * r * 54.0);
    let aura = exp(-r * r * 6.8) * 0.44;
    let edge_cut = 1.0 - smoothstep(0.72, 0.99, r);
    let v_fade = smoothstep(0.0, 0.06, v_clamped) * (1.0 - smoothstep(0.86, 1.0, v_clamped));

    // Gentle upward-flowing volumetric light shimmer + sparkling dust motes inside the shaft
    let flow = 0.84 + 0.16 * sin(in.world.z * 0.35 - t * 2.4 + r * 3.5);
    let mote_p = vec3<f32>(in.world.x * 1.4, in.world.y * 1.4, in.world.z * 0.9 - t * 3.8);
    let mc = floor(mote_p);
    let mf = fract(mote_p);
    let mr = hash33(mc);
    let md = length(mf - (vec3<f32>(0.25) + mr * 0.5));
    let mote = (1.0 - smoothstep(0.04, 0.16, md)) * step(0.62, mr.x) * exp(-r * r * 14.0) * 0.75;

    let core_col = select(vec3<f32>(0.90, 0.92, 1.0), vec3<f32>(1.0, 0.97, 0.88), is_gold);
    let aura_col = select(vec3<f32>(0.42, 0.24, 1.0), vec3<f32>(1.0, 0.46, 0.12), is_gold);

    // Preserve top flare accent when UV maps near the starburst cap while keeping the beam smooth
    let cap_flare = smoothstep(0.18, 0.02, v_clamped) * tex_luma * 0.85;
    // Softly fade ultra-grazing crossed cards so intersecting beam quads have no hard seam
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let card_soft = smoothstep(0.06, 0.32, ndv) * smoothstep(0.5, 2.5, dist_eye);

    let shaft_rgb = (core_col * (core * 1.05 + mote) + aura_col * (aura * flow + cap_flare)) * edge_cut * v_fade * card_soft;
    let rgb = shaft_rgb * clamp(in.color.rgb, vec3<f32>(0.35), vec3<f32>(1.15));
    return vec4<f32>(rgb, 1.0);
}

// Mode 8 (`lande/lan_dallemagic.gf`, `lande/lan_balconad.gf`, `concile/con_jumpad.gf`,
// `concile/con_fairylumad.gf`, `knagrott/beam_symb.gf`, `knagrott/beam_symb2.gf`, additive):
// animated pulsing HDR bioluminescent runes & hieroglyphs. Pure-black AND alpha=0 texels
// output exact `0.0` so carved stone POM relief underneath stays razor-crisp with zero
// dark patches, while rune grooves pulse with scrolling plasma & rising sparks tinted
// cleanly by `material.water2.yzw` (cyan-violet / emerald-teal / golden-amber).
fn shade_spectral_runes(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));

    // Crisp 4-tap carved-groove relief & soft outer rune aura using precomputed derivatives
    // (safe in any control flow; zero implicit derivatives; premultiplied by `.a` for
    // alpha-masked textures like `knagrott/beam_symb.gf`).
    let eps = clamp(max(length(duvx), length(duvy)) * 1.65, 0.003, 0.014);
    let sr_s = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>( eps, 0.0), duvx, duvy);
    let sl_s = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(-eps, 0.0), duvx, duvy);
    let su_s = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(0.0,  eps), duvx, duvy);
    let sd_s = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(0.0, -eps), duvx, duvy);
    let sr = sr_s.rgb * sr_s.a;
    let sl = sl_s.rgb * sl_s.a;
    let su = su_s.rgb * su_s.a;
    let sd = sd_s.rgb * sd_s.a;
    let pr = max(sr.r, max(sr.g, sr.b));
    let pl = max(sl.r, max(sl.g, sl.b));
    let pu = max(su.r, max(su.g, su.b));
    let pd = max(sd.r, max(sd.g, sd.b));
    let p_avg = (pr + pl + pu + pd) * 0.25;
    let p_max = max(peak0, p_avg);

    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (p_max <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let grad_mag = length(vec2<f32>(pr - pl, pu - pd));
    let rune_core = smoothstep(0.06, 0.56, peak0);
    let rune_halo = smoothstep(0.012, 0.34, max(peak0, p_avg * 0.90));
    let groove_bevel = clamp(grad_mag * 0.65, 0.0, 0.55) * rune_core;
    let hot_ridge = smoothstep(0.46, 0.95, peak0);

    // Organic dual-wave bioluminescent breathing pulse across world slabs & pictograms
    let wp = in.world;
    let pulse_a = 0.5 + 0.5 * sin(t * 1.85 + wp.x * 0.22 + wp.y * 0.19 - wp.z * 0.14);
    let pulse_b = 0.5 + 0.5 * sin(t * 3.05 - in.uv0.x * 8.4 + in.uv0.y * 5.2 + sin(wp.x * 0.32 + wp.y * 0.26) * 1.6);
    let breath = 0.76 + 0.26 * pulse_a + 0.18 * (pulse_b * pulse_b);

    // Subtle flowing ectoplasmic plasma shimmer strictly inside the carved pictogram grooves
    let pf1 = in.uv0 * 10.5 + vec2<f32>(t * 0.44, -t * 0.68) + wp.xy * 0.07;
    let n1 = noise2(pf1);
    let pf2 = in.uv0 * 21.0 + vec2<f32>(-t * 0.82, -t * 1.12) + vec2<f32>(n1 * 1.55, -n1 * 0.95);
    let plasma = smoothstep(0.22, 0.88, n1 * 0.54 + noise2(pf2) * 0.46);
    let vein = plasma * plasma * rune_core;

    // Tint-aware rune palette: exact original cyan-violet for `lan_dallemagic`/`lan_balconad`,
    // emerald-cyan for `con_jumpad`, and solar gold/molten amber for `beam_symb*`/`con_fairylumad`.
    let tint_in = material.water2.yzw;
    let has_tint = dot(tint_in, vec3<f32>(1.0)) > 0.01;
    let warm_w = select(0.0, smoothstep(0.08, 0.38, tint_in.r - tint_in.b), has_tint);
    let teal_w = select(0.0, smoothstep(0.04, 0.22, tint_in.g - tint_in.b) * (1.0 - warm_w), has_tint);

    let cool_primary = mix(vec3<f32>(0.10, 0.92, 1.24), vec3<f32>(0.12, 1.14, 0.94), teal_w);
    let cool_secondary = mix(vec3<f32>(0.54, 0.30, 1.28), vec3<f32>(0.14, 0.68, 1.22), teal_w);
    let cool_hot = mix(vec3<f32>(0.84, 0.99, 1.32), vec3<f32>(0.82, 1.26, 1.14), teal_w);

    let warm_tint_norm = tint_in / max(max(tint_in.r, max(tint_in.g, tint_in.b)), 0.08);
    let warm_primary = mix(vec3<f32>(1.24, 0.78, 0.16), warm_tint_norm * 1.22, 0.48);
    let warm_secondary = mix(vec3<f32>(1.14, 0.34, 0.05), warm_tint_norm * vec3<f32>(1.04, 0.46, 0.16), 0.38);
    let warm_hot = vec3<f32>(1.36, 1.18, 0.68);

    let rune_primary = mix(cool_primary, warm_primary, warm_w);
    let rune_secondary = mix(cool_secondary, warm_secondary, warm_w);
    let rune_hot = mix(cool_hot, warm_hot, warm_w);

    let hue_wave = 0.5 + 0.5 * sin(t * 1.35 + wp.x * 0.24 - wp.y * 0.20 + plasma * 2.8);
    let sec_mix = clamp(0.16 + 0.46 * (1.0 - rune_core) + 0.34 * hue_wave, 0.0, 0.82);
    let chroma_fallback = mix(vec3<f32>(0.35, 0.88, 1.0), vec3<f32>(1.0, 0.74, 0.24), warm_w);
    let tex_chroma = mix(chroma_fallback, c0 / max(peak0, 0.08), 0.55);
    let energy_col = mix(rune_primary, rune_secondary, sec_mix) * mix(vec3<f32>(1.0), tex_chroma, 0.36);

    // Subtle grazing Fresnel lift so angled rune flagstones & bands still shimmer cleanly
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let fres_lift = 1.0 + pow(1.0 - ndv, 2.4) * 0.28;

    // Gentle rising bioluminescent spark motes strictly confined to the carved rune aura
    let mote_dist = 1.0 - smoothstep(26.0, 62.0, dist_eye);
    let mp = wp * 3.6 + vec3<f32>(0.0, 0.0, -t * 0.62);
    let mc = floor(mp);
    let mf = fract(mp);
    let mr = hash33(mc);
    let md = length(mf - (vec3<f32>(0.24) + mr * 0.52));
    let m_twinkle = 0.5 + 0.5 * sin(t * (3.2 + mr.y * 3.8) + mr.z * 6.2831853);
    let mote = (1.0 - smoothstep(0.03, 0.14, md)) * step(0.70, mr.x) * (m_twinkle * m_twinkle) * rune_halo * mote_dist;
    let mote_col = mix(rune_hot, rune_secondary * 1.25, mr.z * 0.45) * (mote * 1.35);

    // Respect authored sector/script vertex color brightness while keeping hue vivid
    let v_raw = max(in.color.rgb, vec3<f32>(0.0));
    let v_peak = max(v_raw.r, max(v_raw.g, v_raw.b));
    let v_tint = mix(vec3<f32>(v_peak), v_raw, 0.55);
    let v_gain = clamp(v_tint, vec3<f32>(0.0), vec3<f32>(1.25));

    let body = energy_col * (rune_halo * 0.26 + rune_core * (0.74 + 0.54 * vein)) * breath * fres_lift;
    let hot_core = rune_hot * ((hot_ridge * 0.62 + groove_bevel * 0.46) * (0.72 + 0.36 * plasma) * breath);
    // Stacked golden boss-arena glyph shells (`Knaar_60` `beam_symb*`) layer 2–4 deep additively;
    // trim warm-palette gain slightly so overlapping glyphs stay rich amber-gold without whiteout.
    let stack_trim = mix(1.0, 0.58, warm_w);
    let raw_rgb = (body + hot_core + mote_col) * v_gain * (fade_w * stack_trim);
    // Smooth HDR soft-knee cap: feeds crisp bloom without ever blowing out to flat white
    let knee = mix(1.28, 0.88, warm_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(knee), vec3<f32>(0.0)) * 0.65);
    return vec4<f32>(rgb, 1.0);
}

// Mode 9 (`lande/lan_magicdoor02.gf`, additive): glowing ethereal cyan-violet swirling
// rune portal streaks in `moor_60` doorways with counter-rotating spiral tendrils,
// smooth radial & Fresnel edge falloff, breathing energy pulse, and astral spark motes.
fn shade_magic_portal_door(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    let p = in.uv0 - vec2<f32>(0.5, 0.5);
    let r = length(p);
    let outer_feather = 1.0 - smoothstep(0.36, 0.495, r);
    if (outer_feather <= 0.002 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let ang = atan2(p.y, p.x);

    // Dual counter-swirling texture samples around portal center (using precomputed gradients)
    let rot_a = t * 0.68 + (0.48 - r) * 0.72;
    let ca = cos(rot_a);
    let sa = sin(rot_a);
    let uv_a = clamp(vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca) + vec2<f32>(0.5), vec2<f32>(0.01), vec2<f32>(0.99));

    let rot_b = -t * 1.05 - r * 1.10;
    let cb = cos(rot_b);
    let sb = sin(rot_b);
    let uv_b = clamp(vec2<f32>(p.x * cb - p.y * sb, p.x * sb + p.y * cb) + vec2<f32>(0.5), vec2<f32>(0.01), vec2<f32>(0.99));

    let ta = textureSampleGrad(tex0, samp0, uv_a, duvx, duvy).rgb;
    let tb = textureSampleGrad(tex0, samp0, uv_b, duvx, duvy).rgb;
    let tex_swirl = max(max(ta.r, max(ta.g, ta.b)), max(t0_raw.g, t0_raw.b) * 0.45) * 0.72
                  + max(tb.r, max(tb.g, tb.b)) * 0.42;

    // Analytical multi-arm logarithmic vortex streaks (razor-smooth at 4K, zero 128px blockiness)
    let eye_cut = smoothstep(0.055, 0.21, r);
    let ring_env = eye_cut * outer_feather;
    let log_r = log(max(r, 0.035));
    let arm1 = 0.5 + 0.5 * sin(ang * 5.0 - log_r * 8.2 - t * 2.55);
    let arm2 = 0.5 + 0.5 * sin(ang * 8.0 - log_r * 13.0 + t * 3.25 + arm1 * 1.15);
    let streaks = pow(arm1, 3.0) * 0.68 + pow(arm2, 4.4) * 0.48;

    // Glowing inner mystic portal rim + smooth breathing energy pulse
    let inner_rim = exp(-pow((r - 0.19) * 14.5, 2.0)) * outer_feather;
    let breath = 0.80 + 0.20 * sin(t * 2.35 - r * 9.5);

    // Orbiting ethereal spark motes caught in the swirling doorway vortex
    let mote_ang = ang + t * 1.35 + log_r * 2.2;
    let m_cell = floor(vec2<f32>(mote_ang * 4.5, r * 26.0));
    let m_frac = fract(vec2<f32>(mote_ang * 4.5, r * 26.0));
    let mh = hash2(vec2<i32>(i32(m_cell.x), i32(m_cell.y)));
    let mh2 = hash2(vec2<i32>(i32(m_cell.x) + 31, i32(m_cell.y) + 17));
    let m_dist = length(m_frac - vec2<f32>(0.25 + 0.5 * mh, 0.25 + 0.5 * mh2));
    let m_spark = (1.0 - smoothstep(0.05, 0.19, m_dist)) * step(0.68, mh) * ring_env * (0.55 + 0.45 * sin(t * 5.0 + mh2 * 6.283));

    // Soft Fresnel grazing falloff (avoids razor-flat quad edges at steep angles) + astral rim tint
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let fres_fade = smoothstep(0.05, 0.32, ndv) * smoothstep(0.4, 2.0, dist_eye);
    let fres_violet = pow(1.0 - ndv, 2.1);

    let cyan_col = vec3<f32>(0.18, 0.94, 1.26);
    let violet_col = vec3<f32>(0.58, 0.28, 1.28);
    let star_white = vec3<f32>(0.90, 0.99, 1.34);

    let swirl_hue = mix(cyan_col, violet_col, clamp(smoothstep(0.18, 0.46, r) * 0.65 + fres_violet * 0.42, 0.0, 0.88));
    let vortex_body = swirl_hue * (tex_swirl * 0.78 + streaks * ring_env * 0.86) * breath;
    let vortex_core = star_white * ((inner_rim * 0.68 + pow(arm1 * arm2, 2.2) * ring_env * 0.75 + m_spark * 1.15) * breath);

    // Honor vertex luminance/fades without letting warm wall light turn the cyan portal muddy
    let v_raw = max(in.color.rgb, vec3<f32>(0.0));
    let v_luma = clamp(dot(v_raw, vec3<f32>(0.299, 0.587, 0.114)), 0.0, 1.15);
    let v_gain = mix(vec3<f32>(v_luma), v_raw, 0.28);
    let raw_rgb = (vortex_body + vortex_core) * max(v_gain, vec3<f32>(0.35) * step(0.01, v_luma)) * (fres_fade * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.35), vec3<f32>(0.0)) * 0.58);
    return vec4<f32>(rgb, 1.0);
}

// Mode 10 (`sfx/ringofpower_fix.gf` & `sfx/ringofpower_slide.gf`, additive):
// Dynamic arc-plasma charge & tornado energy rings for Rayman (all 60 levels, slots 8–16
// & 31–33) and Razoff's harpoon energy streak (`NIN_m_Harpoon` slot 0). Preserves exact
// `FixeDecalageTexture` charge-slide progression via `t0_raw`'s authored envelope and exact
// Rayman powerup/charge hue via `in.color.rgb`, while adding multi-frequency harmonic plasma
// lightning arcs, soft polygon-strip edge feathering, and subtle Doppler ripple pulses.
fn shade_power_ring(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    is_slide: bool,
) -> vec4<f32> {
    let t = camera.time.x;
    let peak0 = max(t0_raw.r, max(t0_raw.g, t0_raw.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    // Normalize authored brightness (`ringofpower_fix.gf` peaks at ~0.47, `ringofpower_slide.gf` at ~0.96)
    let peak_norm = clamp(peak0 / select(0.46, 0.92, is_slide), 0.0, 1.0);
    if (peak_norm <= 0.012 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    // Soft envelope strictly gated by `t0_raw` (honors `FixeDecalageTexture` charge slide!)
    // plus soft leading-edge V feather & view-grazing card soften so 2D ribbon strips have
    // ZERO hard polygon borders from any angle.
    let v_span = clamp(in.uv0.y, 0.0, 1.0);
    let edge_v = smoothstep(0.0, 0.075, v_span) * (1.0 - smoothstep(0.92, 1.0, v_span) * 0.45);
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let graze_soft = mix(0.46, 1.0, smoothstep(0.02, 0.24, ndv));
    let env = smoothstep(0.018, 0.34, peak_norm) * edge_v * graze_soft * smoothstep(0.18, 0.75, dist_eye);

    // Integer-harmonic azimuthal waves (`3, 7, 13` cycles per UV unit -> 100% seam-free wrap!)
    let u_arc = in.uv0.x * 6.2831853;
    let speed = select(1.0, 1.28, is_slide);
    let flow_a = sin(u_arc * 3.0 - t * 14.5 * speed + v_span * 5.4);
    let flow_b = sin(u_arc * 7.0 + t * 21.5 * speed - v_span * 8.8 + flow_a * 1.35);
    let flow_c = sin(u_arc * 13.0 - t * 29.0 * speed + v_span * 13.5 + flow_b * 0.90);
    let plasma_band = smoothstep(-0.22, 0.92, flow_a * 0.46 + flow_b * 0.34 + flow_c * 0.20);

    // Twin crackling harmonic arc-lightning filaments streaming around the energy ring
    let v_bolt1 = 0.26 + 0.15 * sin(u_arc * 4.0 - t * 18.0 * speed) + 0.085 * sin(u_arc * 11.0 + t * 27.0 * speed) + 0.04 * sin(u_arc * 19.0 - t * 35.0 * speed);
    let bolt1 = exp(-pow((v_span - v_bolt1) / 0.072, 2.0)) * (0.52 + 0.48 * smoothstep(-0.15, 0.80, flow_b));
    let v_bolt2 = 0.44 + 0.14 * cos(u_arc * 5.0 + t * 15.5 * speed) + 0.07 * sin(u_arc * 14.0 - t * 24.5 * speed);
    let bolt2 = exp(-pow((v_span - v_bolt2) / 0.056, 2.0)) * (0.42 + 0.58 * smoothstep(-0.10, 0.85, flow_c));

    // Subtle Doppler ripple energy pulse sweeping around the spinning ring
    let doppler_phase = sin(u_arc * 2.0 - t * 18.5 * speed + v_span * 5.8);
    let doppler_pulse = 0.84 + 0.24 * doppler_phase;
    let doppler_shift = clamp(doppler_phase * 0.5 + 0.5, 0.0, 1.0);

    // Shimmering golden-cyan (`ringofpower_fix.gf`) vs blazing solar-orange-gold (`ringofpower_slide.gf`)
    // synced directly to `in.color.rgb` so Rayman's exact powerup/charge tint is preserved!
    let core_col = select(vec3<f32>(1.18, 0.98, 0.56), vec3<f32>(1.34, 1.06, 0.44), is_slide);
    let arc_col = select(vec3<f32>(0.34, 0.94, 1.32), vec3<f32>(1.32, 0.56, 0.10), is_slide);
    let wake_col = select(vec3<f32>(1.04, 0.62, 0.18), vec3<f32>(1.02, 0.24, 0.05), is_slide);
    let hot_col = select(vec3<f32>(1.28, 1.24, 1.06), vec3<f32>(1.42, 1.24, 0.78), is_slide);

    let ribbon_col = mix(wake_col, mix(core_col, arc_col, doppler_shift * 0.65), smoothstep(0.15, 0.85, peak_norm * 0.68 + plasma_band * 0.42));
    let arc_energy = arc_col * (bolt1 * 0.95) + mix(hot_col, arc_col, 0.42) * (bolt2 * 0.72);
    let body_energy = ribbon_col * (0.48 + 0.66 * peak_norm + 0.46 * plasma_band) + hot_col * (pow(peak_norm, 2.2) * 0.45);

    let raw_rgb = (body_energy + arc_energy) * max(in.color.rgb, vec3<f32>(0.0)) * (env * doppler_pulse * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.42), vec3<f32>(0.0)) * 0.54);
    return vec4<f32>(rgb, 1.0);
}

// Mode 11 (`water2.x in [10.5..11.5)`, additive): Procedural volcanic magma-fire &
// ember shock-ring shader for `Knaar_60` Reflux magma waves / fire snakes / meteors
// (`sfx/biground.gf`) and `Tower_40` fireball impact bursts (`sfx/eclat2_impact.gf`,
// `sfx/countdown.gf`). Combines dual-scale world-space convective FBM magma with
// seam-free polar-UV fire filaments, glowing volcanic ember sparks, and soft turbulent
// radial edge falloff so giant 123m fire rings look richly molten instead of stretched
// 128x128 blurry blotches.
fn shade_volcanic_magma_vfx(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let peak0 = max(t0_raw.r, max(t0_raw.g, t0_raw.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.008 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    // Polar UV coordinates around texture center `(0.5, 0.5)` for radial edge feathering
    // and integer-harmonic fire streams (100% seam-free 360-degree wrap!).
    let p_uv = in.uv0 - vec2<f32>(0.5, 0.5);
    let r_uv = length(p_uv);
    let ang = atan2(p_uv.y, p_uv.x);

    // Dual-scale world-space domain-warped volcanic magma FBM (keeps giant 123m rings
    // razor-crisp with meter-scale boiling magma tendrils instead of pixelated blobs).
    let wp = in.world.xy * 0.28 + vec2<f32>(in.world.z * 0.20, -in.world.z * 0.16);
    let w_flow = fbm2(wp + vec2<f32>(t * 0.95, -t * 1.15));
    let w_warp = vec2<f32>(
        w_flow - 0.5,
        fbm2(wp * 1.72 + vec2<f32>(-t * 1.35, t * 0.85)) - 0.5,
    );
    let w_magma = fbm2(wp * 2.15 + w_warp * 1.75 + vec2<f32>(0.0, -t * 1.65));
    let w_fine = fbm2(wp * 4.40 - w_warp * 1.25 + vec2<f32>(t * 1.45, -t * 2.10));

    // Swirling radial plasma filaments & turbulent licking flame tongues
    let swirl_a = sin(ang * 6.0 - t * 6.2 + r_uv * 16.0 + w_flow * 2.8);
    let swirl_b = sin(ang * 13.0 + t * 9.4 - r_uv * 28.0 + swirl_a * 1.25);
    let radial_fil = pow(clamp(0.5 + 0.5 * (swirl_a * 0.55 + swirl_b * 0.45), 0.0, 1.0), 2.1);

    // Sharp glowing incandescent golden magma veins carving through turbulent crimson-orange plasma
    let magma_ridge = pow(clamp(1.0 - abs(w_magma * 2.0 - 1.0), 0.0, 1.0), 2.35);
    let fine_vein = pow(clamp(1.0 - abs(w_fine * 2.0 - 1.0), 0.0, 1.0), 2.8) * 0.55;
    let filaments = clamp(magma_ridge * 0.78 + fine_vein * 0.42 + radial_fil * 0.48, 0.0, 1.25);

    // Soft turbulent radial outer-edge falloff eliminates 128x128 square-corner blotches
    let edge_turb = (w_flow - 0.5) * 0.048 + swirl_b * 0.012;
    let radial_soft = 1.0 - smoothstep(0.415, 0.496, r_uv + edge_turb);
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let graze_soft = mix(0.55, 1.0, smoothstep(0.02, 0.22, ndv));
    let env = smoothstep(0.012, 0.34, peak0) * radial_soft * graze_soft * smoothstep(0.18, 0.75, dist_eye);
    if (env <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    // Floating volcanic ember sparks drifting upward through the magma wave
    let ember_dist = 1.0 - smoothstep(42.0, 110.0, dist_eye);
    let ep = in.world * 1.55 + vec3<f32>(w_warp.x * 0.65, w_warp.y * 0.65, -t * 2.65);
    let ec = floor(ep);
    let ef = fract(ep);
    let er = hash33(ec);
    let ed = length(ef - (vec3<f32>(0.22) + er * 0.56));
    let e_flicker = 0.5 + 0.5 * sin(t * (7.5 + er.y * 6.5) + er.z * 6.2831853);
    let ember_spark = (1.0 - smoothstep(0.03, 0.14, ed)) * step(0.66, er.x) * (e_flicker * e_flicker) * ember_dist;

    // Fiery volcanic magma color ramp: deep crimson-red -> molten orange -> solar amber -> white-gold veins
    let heat = clamp(peak0 * 0.58 + w_magma * 0.46 + filaments * 0.34, 0.0, 1.25);
    let pulse = 0.88 + 0.12 * sin(t * 9.0 - r_uv * 12.0 + w_flow * 3.5);
    let col_crimson = vec3<f32>(0.82, 0.10, 0.015);
    let col_magma = vec3<f32>(1.38, 0.38, 0.04);
    let col_amber = vec3<f32>(1.62, 0.90, 0.16);
    let col_hot = vec3<f32>(1.82, 1.50, 0.82);

    var plasma_col = mix(col_crimson, col_magma, smoothstep(0.14, 0.52, heat));
    plasma_col = mix(plasma_col, col_amber, smoothstep(0.48, 0.86, heat));
    let hot_fil = col_hot * (pow(clamp(filaments, 0.0, 1.0), 1.85) * 0.58 + ember_spark * 1.45);
    let wave_energy = (plasma_col * (0.52 + 0.68 * peak0 + 0.42 * w_magma) + hot_fil) * pulse;

    let raw_rgb = wave_energy * max(in.color.rgb, vec3<f32>(0.0)) * (env * fade_w);
    // Smooth HDR soft-knee cap keeps giant fire waves vivid and molten without whiteout
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.45), vec3<f32>(0.0)) * 0.58);
    return vec4<f32>(rgb, 1.0);
}

// Mode 12 (`effect = 'energy_curtain'`, additive): volumetric rising/drifting arcane
// energy curtains, sky-rifts, storm veils & light shafts (`beam_socle02/03`, `lep_breche`,
// `tow_power3`, `lan_glow`, `mo_lightswitch`). Strictly proportional to authored `t0_raw`
// intensity (preserving `0.0` at soft UV borders and preventing whiteout on stacked
// `Knaar_60` pedestal curtains) while adding silky upward wisps, glowing filaments,
// rising spark motes, and grazing-card softness.
fn shade_energy_curtain(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let card_soft = mix(0.42, 1.0, smoothstep(0.03, 0.28, ndv)) * smoothstep(0.35, 1.8, dist_eye);

    let wp = in.world;
    let p_curt = vec2<f32>(wp.x * 0.16 + wp.y * 0.16, wp.z * 0.18 - t * 1.15);
    let w1 = fbm2(p_curt + vec2<f32>(sin(t * 0.45 + wp.z * 0.08) * 0.45, 0.0));
    let w2 = fbm2(p_curt * 2.15 + vec2<f32>(w1 * 1.15, -t * 0.95));
    let streaks = smoothstep(0.16, 0.88, w1 * 0.56 + w2 * 0.44);
    let filament = pow(clamp(1.0 - abs(w2 * 2.0 - 1.0), 0.0, 1.0), 2.8);
    let shimmer = 0.74 + 0.34 * streaks + 0.28 * filament;

    let tint_in = material.water2.yzw;
    let has_tint = dot(tint_in, vec3<f32>(1.0)) > 0.01;
    let tex_hue = c0 / max(peak0, 0.05);
    let base_hue = select(tex_hue, mix(tex_hue, tint_in, 0.42), has_tint);
    let hot_col = mix(base_hue, vec3<f32>(1.0, 0.96, 0.88), 0.34);

    let mote_dist = 1.0 - smoothstep(32.0, 88.0, dist_eye);
    let mp = wp * 1.65 + vec3<f32>(0.0, 0.0, -t * 1.65);
    let mc = floor(mp);
    let mf = fract(mp);
    let mr = hash33(mc);
    let md = length(mf - (vec3<f32>(0.24) + mr * 0.52));
    let m_twinkle = 0.5 + 0.5 * sin(t * (3.8 + mr.y * 4.2) + mr.z * 6.2831853);
    let mote = (1.0 - smoothstep(0.03, 0.14, md)) * step(0.72, mr.x) * (m_twinkle * m_twinkle) * mote_dist;

    let base_energy = (base_hue * (peak0 * (0.54 * shimmer))
        + hot_col * (peak0 * (filament * 0.22 + smoothstep(0.50, 0.96, peak0) * 0.14 + mote * 0.58)));

    let raw_rgb = base_energy * max(in.color.rgb, vec3<f32>(0.0)) * (card_soft * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(0.76), vec3<f32>(0.0)) * 0.72);
    return vec4<f32>(rgb, 1.0);
}

// Mode 13 (`effect = 'arcane_plasma'`, additive): shape-faithful HDR arcane plasma,
// shockwaves, starbursts & comet streaks (`beam_reflet*`, `beam_twist`, `shockwave00`,
// `onde_sol`, `centreatk`, `con_lightning`, `tow_shootingstars`). Strictly preserves
// every texture's authored UV silhouette & multi-hue artwork (zero forced UV center crop)
// while infusing crisp dual-scale plasma veining, incandescent hot cores & ember sparks.
fn shade_arcane_plasma(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let graze_soft = mix(0.54, 1.0, smoothstep(0.02, 0.24, ndv)) * smoothstep(0.22, 0.95, dist_eye);

    let wp = in.world;
    let p_w = wp.xy * 0.26 + vec2<f32>(wp.z * 0.22, -wp.z * 0.16);
    let n1 = fbm2(p_w + in.uv0 * 4.5 + vec2<f32>(t * 1.15, -t * 1.35));
    let n2 = fbm2(p_w * 2.05 - in.uv0 * 7.5 + vec2<f32>(n1 * 1.35 - t * 1.45, n1 * 0.95 + t * 1.20));
    let ridge = pow(clamp(1.0 - abs(n2 * 2.0 - 1.0), 0.0, 1.0), 2.5);
    let pulse = 0.84 + 0.16 * sin(t * 4.6 + wp.x * 0.18 - wp.y * 0.15 + n1 * 3.2);

    // Enrich matching hue softly while keeping multi-hue atlases (e.g. `tow_shootingstars.gf`
    // violet+crimson, cobalt `beam_reflet2.gf`) 100% faithful to their original artwork.
    let tex_hue = c0 / max(peak0, 0.05);
    let tint_in = material.water2.yzw;
    let has_tint = dot(tint_in, vec3<f32>(1.0)) > 0.01;
    let tex_len = max(length(tex_hue), 1e-4);
    let tint_len = max(length(tint_in), 1e-4);
    let tint_align = select(0.0, smoothstep(0.65, 0.92, dot(tex_hue / tex_len, tint_in / tint_len)), has_tint);
    let base_hue = mix(tex_hue, tint_in, 0.26 * tint_align);
    let hot_col = mix(base_hue, vec3<f32>(1.0, 0.96, 0.88), 0.42);

    let spark_dist = 1.0 - smoothstep(30.0, 82.0, dist_eye);
    let sp = wp * 2.2 + vec3<f32>(0.0, 0.0, -t * 1.9);
    let sc = floor(sp);
    let sf = fract(sp);
    let sr = hash33(sc);
    let sd = length(sf - (vec3<f32>(0.24) + sr * 0.52));
    let s_twinkle = 0.5 + 0.5 * sin(t * (6.0 + sr.y * 5.5) + sr.z * 6.2831853);
    let spark = (1.0 - smoothstep(0.03, 0.14, sd)) * step(0.72, sr.x) * (s_twinkle * s_twinkle) * spark_dist;

    let core_boost = smoothstep(0.42, 0.94, peak0);
    let plasma_energy = (base_hue * (peak0 * (0.54 + 0.22 * n1 + 0.22 * ridge))
        + hot_col * (peak0 * (core_boost * 0.24 + ridge * 0.20 + spark * 0.62))) * pulse;

    let raw_rgb = plasma_energy * max(in.color.rgb, vec3<f32>(0.0)) * (graze_soft * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(0.84), vec3<f32>(0.0)) * 0.72);
    return vec4<f32>(rgb, 1.0);
}

// Mode 14 (`effect = 'electric_arc'`, additive): high-voltage crackling electric cyan-violet
// lightning arc ribbons for `lept_15` Final Battle (`leptys/lep_etinc.gf`). Strictly gated by
// `t0_raw` so black borders stay exact `0.0` while bolts crackle with blazing cyan-white cores
// and ionized cobalt-violet plasma halos.
fn shade_electric_arc(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let wp = in.world;
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let graze_soft = mix(0.55, 1.0, smoothstep(0.02, 0.22, ndv)) * smoothstep(0.25, 1.0, dist_eye);

    let arc_core = smoothstep(0.36, 0.90, peak0);
    let arc_halo = smoothstep(0.02, 0.44, peak0) * (1.0 - arc_core * 0.50);

    // High-voltage crackle flicker + traveling electric surge pulse
    let jitter = fbm2(vec2<f32>(in.uv0.x * 16.0 - t * 14.0, in.uv0.y * 8.0 + wp.z * 0.12));
    let crackle = 0.72 + 0.32 * sin(in.uv0.x * 25.1327 - t * 28.0 + jitter * 4.5) * 0.5 + 0.34 * jitter;
    let surge = pow(0.5 + 0.5 * sin(in.uv0.x * 12.5664 - t * 11.5 + wp.z * 0.08), 3.2);

    let cyan_col = vec3<f32>(0.20, 0.82, 1.32);
    let violet_corona = vec3<f32>(0.48, 0.34, 1.30);
    let arc_white = vec3<f32>(0.92, 0.99, 1.40);

    let corona = mix(violet_corona, cyan_col, 0.48 + 0.36 * jitter) * (arc_halo * (0.62 + 0.48 * surge));
    let spine = mix(cyan_col, arc_white, arc_core) * (peak0 * (0.92 + 0.45 * surge) * crackle);

    let raw_rgb = (corona + spine) * max(in.color.rgb, vec3<f32>(0.0)) * (graze_soft * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.36), vec3<f32>(0.0)) * 0.56);
    return vec4<f32>(rgb, 1.0);
}

// Mode 15 (`effect = 'energy_cascade'`, additive): shimmering cyan-sapphire spectral caustic
// energy waterfall for `lept_15` Final Battle (`leptys/lep_waterfall.gf`, up to 440m tall).
// Pairs the scrolling caustic texture with dual-layer flowing procedural spectral caustics
// and violet Fresnel rim depth so colossal energy cascades look crystalline at 4K without whiteout.
fn shade_energy_cascade(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let wp = in.world;
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let fres = pow(1.0 - ndv, 2.2);
    let card_soft = mix(0.45, 1.0, smoothstep(0.02, 0.24, ndv)) * smoothstep(0.4, 2.2, dist_eye);

    let p1 = vec2<f32>(in.uv0.x * 5.0 + wp.x * 0.032, in.uv0.y * 5.0 + wp.z * 0.042 + t * 1.45);
    let f1 = fbm2(p1);
    let caust_a = pow(clamp(1.0 - abs(f1 * 2.0 - 1.0), 0.0, 1.0), 2.8);
    let p2 = vec2<f32>(in.uv0.x * 9.5 - wp.y * 0.048, in.uv0.y * 9.5 + wp.z * 0.072 + t * 2.25);
    let f2 = fbm2(p2 + vec2<f32>(f1 * 0.9, -f1 * 0.6));
    let caust_b = pow(clamp(1.0 - abs(f2 * 2.0 - 1.0), 0.0, 1.0), 3.0);
    let caustics = clamp(caust_a * 0.65 + caust_b * 0.55, 0.0, 1.15);

    let sapphire = vec3<f32>(0.09, 0.36, 0.86);
    let aqua = vec3<f32>(0.20, 0.88, 1.16);
    let violet = vec3<f32>(0.52, 0.38, 1.20);
    let crest = vec3<f32>(0.88, 0.98, 1.28);

    let body_col = mix(sapphire, aqua, smoothstep(0.18, 0.78, peak0 * 0.65 + caust_a * 0.45));
    let rim_col = mix(body_col, violet, clamp(fres * 0.65, 0.0, 0.65));
    let cascade = rim_col * (peak0 * (0.68 + 0.38 * caust_a))
        + crest * (peak0 * (caustics * 0.48 + smoothstep(0.72, 0.98, peak0) * 0.32));

    let raw_rgb = cascade * max(in.color.rgb, vec3<f32>(0.0)) * (card_soft * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(1.12), vec3<f32>(0.0)) * 0.62);
    return vec4<f32>(rgb, 1.0);
}

// Mode 16 (`effect = 'neon_ribbon'`, additive): Teensie Highway 70s disco bokeh circles
// & scrolling neon tunnel bands (`sk8/sk8_fx1.gf`, `sk8_fx8.gf`, `sk8_fx9.gf`). Calibrated
// tightly to their intentionally low-luminance stacked textures (`0.11..0.22`) so 9–10
// overlapping speed-tunnel layers stay groovy, crisp, and saturated with zero whiteout.
fn shade_neon_ribbon(
    in: VertexOut,
    t0_raw: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    dist_eye: f32,
) -> vec4<f32> {
    let t = camera.time.x;
    let c0 = t0_raw.rgb * t0_raw.a;
    let peak0 = max(c0.r, max(c0.g, c0.b));
    let fade_w = clamp(in.color.a * in.weights.x, 0.0, 1.0);
    if (peak0 <= 0.004 || fade_w <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    // Crisp luminous neon rim around bokeh circles & ribbon crests using precomputed gradients
    let eps = clamp(max(length(duvx), length(duvy)) * 1.8, 0.004, 0.018);
    let sr = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>( eps, 0.0), duvx, duvy).rgb;
    let sl = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(-eps, 0.0), duvx, duvy).rgb;
    let su = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(0.0,  eps), duvx, duvy).rgb;
    let sd = textureSampleGrad(tex0, samp0, in.uv0 + vec2<f32>(0.0, -eps), duvx, duvy).rgb;
    let pr = max(sr.r, max(sr.g, sr.b));
    let pl = max(sl.r, max(sl.g, sl.b));
    let pu = max(su.r, max(su.g, su.b));
    let pd = max(sd.r, max(sd.g, sd.b));
    let neon_rim = clamp(length(vec2<f32>(pr - pl, pu - pd)) * 2.8, 0.0, 0.55);

    let wp = in.world;
    let disco_wave = 0.84 + 0.28 * (0.5 + 0.5 * sin(wp.x * 0.045 + wp.y * 0.045 - wp.z * 0.035 - t * 3.8));
    let ndv = clamp(abs(dot(n_geo, view)), 0.0, 1.0);
    let graze_soft = mix(0.55, 1.0, smoothstep(0.02, 0.22, ndv)) * smoothstep(0.35, 1.6, dist_eye);

    // Preserve authored multi-band hue (e.g. amber+teal `sk8_fx9.gf`) while boosting vibrancy cleanly
    let luma0 = dot(c0, vec3<f32>(0.299, 0.587, 0.114));
    let vivid = clamp(mix(vec3<f32>(luma0), c0, 1.32), vec3<f32>(0.0), vec3<f32>(1.0));
    let tex_hue = vivid / max(peak0, 0.04);

    // Subtle shimmering disco starlight motes strictly confined inside the colored bokeh/bands
    let spark_dist = 1.0 - smoothstep(45.0, 130.0, dist_eye);
    let sp = wp * 0.42 + vec3<f32>(0.0, 0.0, -t * 1.4);
    let sc = floor(sp);
    let sf = fract(sp);
    let srnd = hash33(sc);
    let sd_m = length(sf - (vec3<f32>(0.24) + srnd * 0.52));
    let twinkle = 0.5 + 0.5 * sin(t * (4.5 + srnd.y * 4.5) + srnd.z * 6.2831853);
    let sparkle = (1.0 - smoothstep(0.03, 0.14, sd_m)) * step(0.76, srnd.x) * (twinkle * twinkle) * spark_dist;

    let body = vivid * (1.18 * disco_wave) + tex_hue * (peak0 * neon_rim * 0.75 + peak0 * sparkle * 1.10);
    let raw_rgb = body * max(in.color.rgb, vec3<f32>(0.0)) * (graze_soft * fade_w);
    let rgb = raw_rgb / (vec3<f32>(1.0) + max(raw_rgb - vec3<f32>(0.95), vec3<f32>(0.0)) * 0.65);
    return vec4<f32>(rgb, 1.0);
}

// Thin-film iridescent soap-bubble shader for planar water reflections (`params.z == 3`,
// `water2.x == 2`). Renders transparent glassy centers and rainbow iridescent rims with
// premultiplied alpha instead of falling back to opaque purple chrome.
fn bubble_irid_refl(opd_nm: f32) -> vec3<f32> {
    let phase = 6.2831853 * opd_nm / vec3<f32>(650.0, 532.0, 460.0);
    let raw = 0.5 + 0.5 * cos(phase);
    let luma = dot(raw, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(luma), raw, 1.48), vec3<f32>(0.04), vec3<f32>(1.15));
}

fn shade_bubble_reflection(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dist_eye: f32) -> vec4<f32> {
    let t = camera.time.x;
    let ndv = clamp(dot(n_geo, view), 0.0, 1.0);
    let is_arcane = material.water2.y > 0.5;
    let irid_strength = clamp(material.water.y, 0.0, 2.0);
    let spec_strength = material.water.w;

    let swirl_speed = select(1.0, 1.65, is_arcane);
    let swirl_a = sin(n_geo.x * 4.2 + n_geo.z * 3.1 + t * 1.15 * swirl_speed) * cos(n_geo.y * 3.7 - t * 0.85 * swirl_speed);
    let swirl_b = sin((n_geo.x - n_geo.y) * 6.5 - n_geo.z * 4.8 + t * 1.65 * swirl_speed) * 0.55;
    let film_nm = 420.0 + swirl_a * 165.0 + swirl_b * 95.0;
    let n_film = 1.38;
    let cos_t = sqrt(max(1.0 - (1.0 - ndv * ndv) / (n_film * n_film), 0.04));
    let opd = 2.0 * n_film * film_nm * cos_t;
    let oil_film = mix(bubble_irid_refl(opd), bubble_irid_refl(opd * 1.37 + 140.0), 0.35);

    let rim = pow(1.0 - ndv, 2.4);
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.26, 0.30, 0.42));
    let key_dir = normalize(vec3<f32>(0.32, 0.24, 0.92));
    let h_key = normalize(key_dir + view);
    let spec = pow(max(dot(n_geo, h_key), 0.0), 180.0) * 2.2 * spec_strength;
    let spec_col = mix(vec3<f32>(1.0), oil_film, 0.22) * spec;

    let film_col = mix(sky_base * 0.9 + vec3<f32>(0.12), oil_film * 1.35, clamp(irid_strength * 0.80, 0.0, 1.0));
    let alpha = clamp(0.05 + rim * 0.64 + clamp(spec * 0.35, 0.0, 0.28), 0.0, 0.88);
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    let premul = mix(film_col * alpha + spec_col * (1.0 - fog), fog_rgb * alpha, fog * 0.65);
    return vec4<f32>(premul, alpha);
}

fn shade_glass_reflection(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dist_eye: f32) -> vec4<f32> {
    let ndv = clamp(dot(n_geo, view), 0.0, 1.0);
    let rim = pow(1.0 - ndv, 3.0);
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.32, 0.42, 0.56));
    let key_dir = normalize(vec3<f32>(0.32, 0.24, 0.92));
    let h_key = normalize(key_dir + view);
    let spec = pow(max(dot(n_geo, h_key), 0.0), 120.0) * 1.3;
    let alpha = clamp(0.10 + rim * 0.48 + clamp(spec * 0.25, 0.0, 0.22), 0.0, 0.72);
    let col = mix(vec3<f32>(0.78, 0.90, 1.0), sky_base * 1.15, 0.45);
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    return vec4<f32>(mix(col * alpha + vec3<f32>(spec), fog_rgb * alpha, fog * 0.65), alpha);
}

// 3D Voronoi crystal cell evaluation for `Tower_40` Phase 3 disappearing platforms:
// returns `(min_dist, edge_dist, cell_hash, cell_tilt_angle)` in world space.
fn voronoi3_crystal(p: vec3<f32>) -> vec4<f32> {
    let base = floor(p);
    let frac = p - base;
    var f1 = 8.0;
    var f2 = 8.0;
    var best_rnd = vec3<f32>(0.5);
    for (var dz = -1; dz <= 1; dz++) {
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let cell = base + vec3<f32>(f32(dx), f32(dy), f32(dz));
                let rnd = hash33(cell);
                let pt = vec3<f32>(f32(dx), f32(dy), f32(dz)) + (vec3<f32>(0.15) + rnd * 0.70) - frac;
                let d = dot(pt, pt);
                if (d < f1) {
                    f2 = f1;
                    f1 = d;
                    best_rnd = rnd;
                } else if (d < f2) {
                    f2 = d;
                }
            }
        }
    }
    let d1 = sqrt(f1);
    let d2 = sqrt(f2);
    return vec4<f32>(d1, d2 - d1, best_rnd.x, best_rnd.y * 6.2831853);
}

// Mode 8 (`sfx/gradiant.gf` & `sfx/pafgradiant.gf` in `Tower_40` Phase 3):
// Two-act Leptys Arcane Crystal-to-Plasma Dissolve shader:
// - Act 1 (crystallize): sweeps a refractive faceted amethyst-crystal glass wave
//   across the stone block with chromatic RGB Fresnel dispersion & crisp facet glints.
// - Act 2 (shatter-dissolve): once the stone disappears underneath, fractures and
//   dissolves the crystalline shell along 3D Voronoi facets with a blazing HDR
//   white-cyan -> electric violet-magenta plasma burn frontier.
fn shade_arcane_dissolve(in: VertexOut, n_geo: vec3<f32>, view: vec3<f32>, dist_eye: f32) -> vec4<f32> {
    let t = camera.time.x;
    let is_bridge = material.water2.y > 0.5;
    let offset_mag = abs(material.offset.y);
    let stage = material.offset.z; // 1.0 = crystallize, 2.0 = shatter-dissolve

    let vor = voronoi3_crystal(in.world * 0.52);
    let edge_dist = vor.y;
    let cell_hash = vor.z;
    let cell_ang = vor.w;
    let frac_fbm = fbm2(in.world.xy * 0.55 + vec2<f32>(in.world.z * 0.38, -t * 0.12));
    let fracture = cell_hash * 0.64 + frac_fbm * 0.36;

    // Faceted crystal normal per Voronoi shard so every fragment glints like cut glass.
    let ref_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n_geo.z) > 0.90);
    let tang_u = normalize(cross(ref_up, n_geo));
    let tang_v = cross(n_geo, tang_u);
    let facet_n = normalize(n_geo + (tang_u * cos(cell_ang) + tang_v * sin(cell_ang)) * 0.36);

    let ndv = clamp(abs(dot(facet_n, view)), 0.0, 1.0);
    let fresnel = pow(1.0 - ndv, 2.6);
    let crack = smoothstep(0.14, 0.015, edge_dist);

    // Optical amethyst-violet refractive crystal glass + chromatic RGB prism sheen.
    let opd = 380.0 + (1.0 - ndv) * 340.0 + cell_hash * 220.0 + sin(t * 2.2 + in.world.z * 0.7) * 55.0;
    let prism = bubble_irid_refl(opd);
    let key_dir = normalize(vec3<f32>(0.34, 0.28, 0.90));
    let fill_dir = normalize(vec3<f32>(-0.55, -0.35, 0.75));
    let spec1 = pow(max(abs(dot(facet_n, normalize(key_dir + view))), 0.0), 140.0) * 2.4;
    let spec2 = pow(max(abs(dot(facet_n, normalize(fill_dir + view))), 0.0), 48.0) * 0.85;
    let crystal_body = mix(vec3<f32>(0.20, 0.10, 0.46), vec3<f32>(0.42, 0.24, 0.82), 0.35 + 0.65 * cell_hash);
    let glass_rgb = crystal_body * (0.65 + 0.35 * ndv)
        + prism * (0.28 + fresnel * 1.15)
        + vec3<f32>(0.55, 0.88, 1.0) * (crack * 0.48 + spec2 * 0.55)
        + vec3<f32>(1.45, 1.25, 1.85) * spec1;

    var burn_band = 0.0;
    var alpha = 0.0;
    var seam_boost = 0.0;

    if (is_bridge) {
        // Phase 2/3 energy bridge (`pafgradiant`): smooth crystalline materialize/dematerialize.
        // Zero `discard` in `shade_fragment` (returns premultiplied 0 no-op) so Early-Z stays active.
        let p = clamp(offset_mag / 0.80, 0.0, 1.0);
        if (p < 0.01) {
            return vec4<f32>(0.0);
        }
        let wave = p * 1.22 - (fracture * 0.55 + clamp(in.uv0.y, 0.0, 1.0) * 0.45);
        if (wave < 0.0) {
            return vec4<f32>(0.0);
        }
        burn_band = 1.0 - smoothstep(0.0, 0.18, wave);
        alpha = clamp(0.42 + fresnel * 0.46 + crack * 0.22 + burn_band * 0.55, 0.0, 0.96) * smoothstep(0.0, 0.08, p);
        seam_boost = crack * 0.65;
    } else if (stage >= 1.5 || offset_mag > 0.96) {
        // Act 2: Solid stone is gone — shatter & dissolve the floating crystal shell!
        let d = clamp(1.0 - offset_mag / 2.0, 0.0, 1.0);
        let thresh = d * 1.20 - 0.06;
        let remain = fracture - thresh;
        if (remain < 0.0) {
            return vec4<f32>(0.0);
        }
        burn_band = 1.0 - smoothstep(0.0, 0.20, remain);
        let hot_crack = crack * smoothstep(0.45, 0.0, remain);
        seam_boost = crack * 0.55 + hot_crack * 1.65;
        let tail_fade = 1.0 - smoothstep(0.86, 1.0, d);
        alpha = clamp((0.52 + fresnel * 0.44 + crack * 0.20 + burn_band * 0.55) * tail_fade, 0.0, 0.98);
    } else {
        // Act 1: Crystallize stone block -> gleaming translucent faceted amethyst glass!
        let c = clamp(offset_mag / 0.90, 0.0, 1.0);
        if (c < 0.01) {
            return vec4<f32>(0.0);
        }
        let sweep = c * 1.24 - (fracture * 0.58 + clamp(in.uv0.y, 0.0, 1.0) * 0.42);
        if (sweep < 0.0) {
            return vec4<f32>(0.0);
        }
        burn_band = 1.0 - smoothstep(0.0, 0.19, sweep);
        seam_boost = crack * (0.45 + 0.65 * c);
        alpha = clamp(0.38 + c * 0.34 + fresnel * 0.36 + burn_band * 0.48, 0.0, 0.95);
    }

    // Blazing HDR plasma edge along the crystallization / dissolve frontier (drives bloom).
    let edge_core = pow(burn_band, 2.2);
    let burn_col = mix(vec3<f32>(2.45, 0.38, 3.85), vec3<f32>(3.20, 3.75, 4.85), edge_core) * burn_band * 1.25;
    let crack_glow = mix(vec3<f32>(1.15, 0.32, 2.45), vec3<f32>(0.42, 2.10, 3.25), 0.5 + 0.5 * sin(t * 5.0 + cell_hash * 9.0)) * seam_boost;

    var rgb = glass_rgb + burn_col + crack_glow;
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    rgb = mix(rgb, fog_rgb, fog * 0.72);
    return vec4<f32>(rgb, alpha);
}

struct FragOut {
    @location(0) color: vec4<f32>,
    @location(1) mat: vec4<f32>,
};

// Opaque cast-bronze / burnished-brass / gold metallic PBR shader for architectural
// statues (`water2.x > 10.5`, e.g. Count Razoff's statues in `Swamp_50`). Renders in
// the main opaque pass so statues retain full collision, 360° point-light shadows,
// RT-GI bounce, and RT Reflections while gleaming as authentic reflective brushed metal.
fn shade_static_metal(
    in: VertexOut,
    t0: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    dx: vec3<f32>,
    dy: vec3<f32>,
    dhx: f32,
    dhy: f32,
) -> FragOut {
    let base_tint = material.water.rgb;
    let spec_mul = max(material.water.w, 0.5);
    let polish = clamp(material.water2.y, 0.1, 0.98);
    let patina = clamp(material.water2.z, 0.0, 1.0);

    // Use crease-aware smooth vertex normal `n_geo` directly (ZERO bumpy noise wobble!)
    // so curved bronze contours reflect smoothly and flat pedestals/plinths/rifle faces
    // stay razor-flat mirror-bronze.
    var n = n_geo;
    if (dot(n, view) < 0.04) {
        n = normalize(mix(n_geo, view, 0.08));
    }

    let ndv = clamp(dot(n, view), 0.0, 1.0);
    let om = 1.0 - ndv;
    let fres5 = om * om * om * om * om;

    // Separate raised burnished bronze highlights from darkened aged-bronze crevices using `t0` luminance
    let tex_luma = dot(t0.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let raised = smoothstep(0.10, 0.62, tex_luma);
    let metallic = mix(1.0 - patina * 0.22, 0.99, raised);
    let base_rough = clamp(mix(0.20, 0.04, polish * (0.62 + 0.38 * raised)) + patina * (1.0 - raised) * 0.08, 0.04, 0.34);
    let dn_x = dpdx(n);
    let dn_y = dpdy(n);
    let n_var = clamp(dot(dn_x, dn_x) + dot(dn_y, dn_y), 0.0, 1.0);
    let eff_rough = clamp(sqrt(base_rough * base_rough + n_var * 0.20), 0.04, 0.62);
    let spec_aa = 1.0 / (1.0 + n_var * 6.5);
    let gloss = 1.0 - eff_rough;

    // Conductor F0: preserve sculpted texture character while infusing rich polished antique bronze/brass hue
    let bronze_dark = base_tint * vec3<f32>(0.36, 0.28, 0.18);
    let bronze_bright = mix(base_tint, vec3<f32>(1.0, 0.90, 0.58), 0.34);
    let metal_col = mix(bronze_dark, bronze_bright, clamp(tex_luma * 1.15 + 0.16, 0.0, 1.0)) * mix(vec3<f32>(1.0), t0.rgb / max(tex_luma, 0.18), 0.22);
    let f0 = mix(vec3<f32>(0.04), metal_col, metallic);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * fres5;

    // Live sector point lights (with real 360° shadow cubemaps!) + transient lights + shadows
    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    if (has_lights) {
        dl = dynamic_light(in.world, n, view, max(gloss, 0.78), in.clip.xy);
    }
    let tdl = transient_dynamic_light(in.world, n, view, max(gloss, 0.78));
    dl.specular += tdl.specular;

    let dl_luma = dot(dl.diffuse, vec3<f32>(0.299, 0.587, 0.114));
    let baked_luma = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let rt_gi_replace = point_shadows.slots[0].z > 0.5;
    let rt_shadows_on = point_shadows.slots[0].w > 0.5;
    let char_sh = shadow_light(in.world, n_geo, dl_luma);
    let world_sh_raw = world_shadow_light(in.world, n_geo, baked_luma, dl_luma, false);
    let world_sh = select(world_sh_raw, mix(world_sh_raw, 1.0, 0.45), rt_shadows_on);
    let shadow_vis = min(char_sh, world_sh);

    let room_lit_std = max(in.color.rgb * 0.68, vec3<f32>(0.16, 0.12, 0.09)) + dl.diffuse * 0.85 + tdl.diffuse;
    let room_lit_rt = vec3<f32>(0.18, 0.13, 0.10) + dl.diffuse * 0.95 + tdl.diffuse + in.color.rgb * 0.24;
    let room_lit = select(room_lit_std, room_lit_rt, rt_gi_replace);
    let room_lit_clamped = room_lit / (vec3<f32>(1.0) + max(room_lit - vec3<f32>(1.15), vec3<f32>(0.0)) * 0.55);

    // Sharp mirror-bronze reflection dome tinted by room lighting (real RT Reflections layer cleanly on top!)
    let refl = reflect(-view, n);
    let env_tint = max(mix(camera.fog_color.rgb, room_lit_clamped, 0.72), vec3<f32>(0.24, 0.16, 0.12));
    let env_sharp = pbr_studio_env(refl, env_tint);
    let env_soft = mix(env_tint * 0.55, vec3<f32>(0.96, 0.78, 0.50), 0.35 + 0.35 * clamp(refl.z * 0.5 + 0.5, 0.0, 1.0));
    let env_refl = mix(env_sharp, env_soft, eff_rough * eff_rough);

    // Crisp candle-key & fill specular highlights across Razoff's sculpted bronze nose, hat brim, and rifle
    let key_dir = select(normalize(vec3<f32>(0.36, -0.28, 0.88)), normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
    let h_key = normalize(key_dir + view);
    let ndl_key = clamp((dot(n, key_dir) + 0.22) / 1.22, 0.0, 1.0);
    let spec_exp = mix(48.0, 280.0, gloss * gloss);
    let key_spec = pow(max(dot(n, h_key), 0.0), spec_exp) * (0.40 + 0.95 * gloss) * spec_mul * spec_aa * shadow_vis;

    let diffuse = metal_col * (1.0 - metallic) * room_lit_clamped * (0.38 + 0.58 * ndl_key * shadow_vis);
    let metal_body = metal_col * metallic * room_lit_clamped * (0.14 + 0.24 * ndl_key * shadow_vis);
    let ibl_refl = env_refl * fresnel * mix(vec3<f32>(0.34, 0.26, 0.18), room_lit_clamped, 0.60) * (0.34 + 0.42 * gloss) * spec_aa;
    let point_spec = dl.specular * metal_col * (0.88 * spec_mul * spec_aa) * shadow_vis;
    let key_spec_rgb = mix(metal_col, vec3<f32>(1.0, 0.95, 0.82), 0.42) * key_spec * room_lit_clamped;
    let rim = bronze_bright * (pow(om, 2.8) * 0.24 * (0.45 + 0.55 * gloss)) * room_lit_clamped;

    var rgb = (diffuse + metal_body) * shadow_vis + ibl_refl + point_spec + key_spec_rgb + rim;
    // Soft highlight compression keeps cast bronze rich and glossy without blowing out into neon orange.
    rgb = rgb / (vec3<f32>(1.0) + max(rgb - vec3<f32>(1.05), vec3<f32>(0.0)) * 0.55);
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    rgb = mix(rgb, fog_rgb, fog);
    let mat_refl = clamp(mix(0.72, 0.98, gloss * metallic), 0.55, 0.98);
    // Pack exact crease-aware smooth world normal in RGB and metallic reflectivity in A (`0.06..0.45`),
    // unambiguously tagging `is_metal_smooth_normal` for `ao.wgsl::fs_ssr` so bronze statues get
    // crisp, smooth-on-curves, razor-flat-on-planes full-res reflections with zero triangle faceting!
    let packed_a = clamp(0.45 - mat_refl * 0.38, 0.06, 0.45);
    return FragOut(vec4<f32>(rgb, t0.a * in.color.a), vec4<f32>(n * 0.5 + vec3<f32>(0.5), packed_a));
}

// Static DX8 sphere-map chrome -> RT-reflected PBR conductor/dielectric composite:
// - `chrome_mode == 0u`: 2-layer `sphere0 && !sphere1 && op1 == 3` alpha-masked metal over chrome
//   (316 static draws: Factory boilers/pipes, Forest machines, Ship brass trim, Breakable doors).
// - `chrome_mode == 1u`: 1-layer `sphere0 && !sphere1` bare chrome knobs/pipes (`wood_chrome01.gf`,
//   6 draws in `Sea_10`, `flash_10`, `ballmap`, zero UVs).
// - `chrome_mode == 2u`: 2-layer `!sphere0 && sphere1 && op1 == 1` additive bronze sheen over
//   diffuse/riveted metal (`sfx/bronze.gf`, 6 draws across `lan_temple01`, `ptz_*`, `tow_machine_chrome`).
fn shade_static_chrome_pbr(
    in: VertexOut,
    t0: vec4<f32>,
    t1: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    dx: vec3<f32>,
    dy: vec3<f32>,
    du0x_raw: vec2<f32>,
    du0y_raw: vec2<f32>,
    du1x_raw: vec2<f32>,
    du1y_raw: vec2<f32>,
    grad_scale: f32,
    in_reflection_pass: bool,
    chrome_mode: u32,
) -> FragOut {
    let is_single_chrome = chrome_mode == 1u;
    let is_l1_bronze = chrome_mode == 2u;
    let w1 = clamp(in.weights.y, 0.0, 1.0);
    let diff_tex = select(select(t1, vec4<f32>(0.55, 0.55, 0.55, 0.0), is_single_chrome), t0, is_l1_bronze);
    let diff_luma = dot(diff_tex.rgb, vec3<f32>(0.299, 0.587, 0.114));

    var chrome_mask: f32;
    var metallic: f32;
    if (is_single_chrome) {
        chrome_mask = 1.0;
        metallic = 1.0;
    } else if (is_l1_bronze) {
        let alpha_metal = 1.0 - t0.a;
        let has_alpha_mask = 1.0 - smoothstep(0.92, 0.995, t0.a);
        let luma_glaze = smoothstep(0.14, 0.72, diff_luma) * 0.56 + 0.16;
        chrome_mask = clamp(max(alpha_metal * 0.92 + 0.24 * has_alpha_mask, luma_glaze) * w1, 0.0, 0.92);
        metallic = smoothstep(0.06, 0.62, chrome_mask);
    } else {
        let dielec_cov = clamp(t1.a * w1, 0.0, 1.0);
        chrome_mask = clamp(1.0 - dielec_cov, 0.0, 1.0);
        metallic = smoothstep(0.04, 0.48, chrome_mask);
    }

    // Smooth conductor hue from the sphere-map layer's 1×1 average mip (zero blurry matcap dot;
    // peak-normalized so even low-average `sfx/bronze.gf` preserves warm antique bronze).
    let sphere_avg = select(
        textureSampleLevel(tex0, samp0, vec2<f32>(0.5, 0.5), 10.0).rgb,
        textureSampleLevel(tex1, samp1, vec2<f32>(0.5, 0.5), 10.0).rgb,
        is_l1_bronze,
    );
    let t0_peak = max(sphere_avg.r, max(sphere_avg.g, sphere_avg.b));
    let t0_hue_raw = sphere_avg / max(t0_peak, 0.02);
    let t0_hue_luma = dot(t0_hue_raw, vec3<f32>(0.299, 0.587, 0.114));
    let t0_hue = mix(vec3<f32>(t0_hue_luma), t0_hue_raw, 0.78);
    let t0_val = clamp(t0_peak * 1.35 + 0.38, 0.56, 0.95);
    let t0_metal = clamp(t0_hue * t0_val, vec3<f32>(0.36), vec3<f32>(0.96));

    let diff_peak = max(diff_tex.r, max(diff_tex.g, diff_tex.b));
    let diff_hue = diff_tex.rgb / max(diff_peak, 0.08);
    let diff_val = clamp(diff_peak * 0.95 + 0.22, 0.38, 0.95);
    let diff_metal = clamp(mix(diff_hue, t0_hue, select(0.28, 0.42, is_l1_bronze)) * diff_val, vec3<f32>(0.24), vec3<f32>(0.95));

    let metal_f0 = select(
        mix(diff_metal, t0_metal, smoothstep(0.18, 0.88, chrome_mask) * select(1.0, 0.55, is_l1_bronze)),
        t0_metal,
        is_single_chrome,
    );
    let f0_hue = metal_f0 / max(max(metal_f0.r, max(metal_f0.g, metal_f0.b)), 0.08);
    let crevice_ao = select(
        mix(mix(0.64, 1.0, smoothstep(0.05, 0.38, diff_luma)), 1.0, smoothstep(0.55, 0.92, chrome_mask) * select(1.0, 0.45, is_l1_bronze)),
        1.0,
        is_single_chrome,
    );

    // Scale-invariant 4-tap central-difference normal relief from the painted detail layer
    // (`tex1` in mode 0, `tex0` in mode 2; skipped for zero-UV bare chrome mode 1).
    let world_fp = max(length(dx), length(dy));
    let fp_aa = 1.0 - smoothstep(0.055, 0.24, world_fp);
    let normal_fade = (1.0 - smoothstep(20.0, 48.0, dist_eye)) * fp_aa;

    var n = n_geo;
    if (!is_single_chrome && normal_fade > 0.005) {
        let uv_b = select(in.uv1, in.uv0, is_l1_bronze);
        let dux_b = select(du1x_raw, du0x_raw, is_l1_bronze);
        let duy_b = select(du1y_raw, du0y_raw, is_l1_bronze);
        let det_uv = dux_b.x * duy_b.y - dux_b.y * duy_b.x;
        if (abs(det_uv) > 1e-8) {
            let inv_det = 1.0 / det_uv;
            let t_raw = (dx * duy_b.y - dy * dux_b.y) * inv_det;
            let b_raw = (dy * dux_b.x - dx * duy_b.x) * inv_det;
            let t_ortho = t_raw - n_geo * dot(t_raw, n_geo);
            let b_ortho = b_raw - n_geo * dot(b_raw, n_geo);
            let g00 = dot(t_ortho, t_ortho);
            let g01 = dot(t_ortho, b_ortho);
            let g11 = dot(b_ortho, b_ortho);
            let gdet = g00 * g11 - g01 * g01;
            if (g00 > 1e-5 && g11 > 1e-5 && gdet > max(g00 * g11 * 0.02, 1e-7)) {
                let inv_gdet = 1.0 / gdet;
                var grad_u = (t_ortho * g11 - b_ortho * g01) * inv_gdet;
                var grad_v = (b_ortho * g00 - t_ortho * g01) * inv_gdet;
                let gu_len = length(grad_u);
                let gv_len = length(grad_v);
                if (gu_len > 3.5) {
                    grad_u *= 3.5 / gu_len;
                }
                if (gv_len > 3.5) {
                    grad_v *= 3.5 / gv_len;
                }
                let tex_b_sz = max(
                    select(vec2<f32>(textureDimensions(tex1)), vec2<f32>(textureDimensions(tex0)), is_l1_bronze),
                    vec2<f32>(1.0),
                );
                let tx_dx = dux_b * grad_scale * tex_b_sz;
                let tx_dy = duy_b * grad_scale * tex_b_sz;
                let lod_b = 0.5 * log2(max(max(dot(tx_dx, tx_dx), dot(tx_dy, tx_dy)), 1.0));
                let n_lod = lod_b + 0.25;
                let step_uv = clamp(exp2(n_lod) / tex_b_sz, vec2<f32>(0.0012), vec2<f32>(0.024));

                var su_p: vec4<f32>;
                var su_m: vec4<f32>;
                var sv_p: vec4<f32>;
                var sv_m: vec4<f32>;
                if (is_l1_bronze) {
                    su_p = textureSampleLevel(tex0, samp0, uv_b + vec2<f32>(step_uv.x, 0.0), n_lod);
                    su_m = textureSampleLevel(tex0, samp0, uv_b - vec2<f32>(step_uv.x, 0.0), n_lod);
                    sv_p = textureSampleLevel(tex0, samp0, uv_b + vec2<f32>(0.0, step_uv.y), n_lod);
                    sv_m = textureSampleLevel(tex0, samp0, uv_b - vec2<f32>(0.0, step_uv.y), n_lod);
                } else {
                    su_p = textureSampleLevel(tex1, samp1, uv_b + vec2<f32>(step_uv.x, 0.0), n_lod);
                    su_m = textureSampleLevel(tex1, samp1, uv_b - vec2<f32>(step_uv.x, 0.0), n_lod);
                    sv_p = textureSampleLevel(tex1, samp1, uv_b + vec2<f32>(0.0, step_uv.y), n_lod);
                    sv_m = textureSampleLevel(tex1, samp1, uv_b - vec2<f32>(0.0, step_uv.y), n_lod);
                }
                let a_bump = select(0.34, 0.24, is_l1_bronze);
                let hu_p = dot(su_p.rgb, vec3<f32>(0.299, 0.587, 0.114)) * 0.78 + (1.0 - su_p.a) * a_bump;
                let hu_m = dot(su_m.rgb, vec3<f32>(0.299, 0.587, 0.114)) * 0.78 + (1.0 - su_m.a) * a_bump;
                let hv_p = dot(sv_p.rgb, vec3<f32>(0.299, 0.587, 0.114)) * 0.78 + (1.0 - sv_p.a) * a_bump;
                let hv_m = dot(sv_m.rgb, vec3<f32>(0.299, 0.587, 0.114)) * 0.78 + (1.0 - sv_m.a) * a_bump;
                let dh_du = (hu_p - hu_m) / (2.0 * step_uv.x);
                let dh_dv = (hv_p - hv_m) / (2.0 * step_uv.y);

                let bump_h = mix(0.036, 0.048, metallic);
                let slope = (grad_u * dh_du + grad_v * dh_dv) * bump_h;
                let slen = length(slope);
                let clamped_slope = select(slope, slope * (0.72 / slen), slen > 0.72);
                n = normalize(n_geo - clamped_slope * normal_fade);
            }
        }
    }

    // Subtle close-up footprint-filtered micro-grain (delicate hammered grain on metal, wood grain on planks).
    var micro_albedo = 1.0;
    if (dist_eye < 16.5) {
        let md = eval_micro_detail(in.world, n, n_geo, world_fp, dist_eye);
        n = normalize(mix(n, md.normal, mix(0.85, 0.35, metallic)));
        micro_albedo = mix(md.albedo_mul, mix(1.0, md.albedo_mul, 0.35), metallic);
    }
    if (dot(n, view) < 0.04) {
        n = normalize(mix(n_geo, n, 0.40));
    }

    // Toksvig normal-variance AA prevents specular twinkling across rivets and panel seams.
    let dn_x = dpdx(n);
    let dn_y = dpdy(n);
    let n_var = clamp(dot(dn_x, dn_x) + dot(dn_y, dn_y), 0.0, 1.0);
    let spec_aa = 1.0 / (1.0 + n_var * 8.0);

    // Open-sky rain & shoreline wetness (strictly 0 indoors; dampens wood & subtly polishes wet metal).
    let baked_luma_in = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let baked_peak_in = max(in.color.r, max(in.color.g, in.color.b));
    let pitch_black_gate = smoothstep(0.004, 0.055, baked_peak_in);
    let dark_room_gate = smoothstep(0.002, 0.032, baked_peak_in);
    var rain_damp = 0.0;
    let rain_dist_fade = 1.0 - smoothstep(55.0, 95.0, dist_eye);
    if (n_geo.z > 0.22 && rain_dist_fade > 0.01 && pitch_black_gate > 0.01 && rain_info.params.x > 0.005) {
        let sky_exp = rain_sky_exposure(in.world) * rain_dist_fade * pitch_black_gate;
        rain_damp = sky_exp * rain_info.params.x * smoothstep(0.22, 0.84, n_geo.z);
    }
    var shore_wet = 0.0;
    if (camera.time.w > 0.5) {
        shore_wet = shoreline_wetness(in.world, n_geo);
    }
    let dielec_wet = clamp(max(shore_wet, rain_damp * 0.30), 0.0, 1.0);
    let wetness = dielec_wet * (1.0 - metallic);

    // Physically plausible per-texel roughness: brushed/hammered metal ~0.21..0.39, matte wood/paint ~0.77..0.88.
    let metal_rough_raw = clamp(
        mix(0.39, 0.21, smoothstep(0.22, 0.90, chrome_mask)) - (diff_luma - 0.45) * 0.05,
        0.19,
        0.42,
    ) * mix(1.0, 0.84, rain_damp);
    let dielec_rough_raw = mix(clamp(0.87 - diff_luma * 0.09, 0.77, 0.88), 0.28, wetness * 0.75);
    let base_rough = mix(dielec_rough_raw, metal_rough_raw, metallic);
    let eff_rough = clamp(sqrt(base_rough * base_rough + n_var * 0.22), 0.16, 0.96);
    let gloss = 1.0 - eff_rough;

    // Sector point lights (with real 360° shadow cubemaps) + transient blast/bolt lights
    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    let dyn_gloss = mix(clamp(0.14 + wetness * 0.55, 0.10, 0.75), max(gloss, 0.64), metallic);
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    if (has_lights) {
        dl = dynamic_light(in.world, n, view, dyn_gloss, in.clip.xy);
    }
    let tdl = transient_dynamic_light(in.world, n, view, max(dyn_gloss, 0.35));
    dl.specular += tdl.specular;

    let key_dir = normalize(vec3<f32>(0.26, 0.22, 0.94));
    let sun_len = length(shadow.sun.xyz);
    let sun_dir = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && sun_len > 0.1);
    let sky_luma = dot(camera.background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let outdoor_w = smoothstep(0.08, 0.30, sky_luma);

    // Match standard Modern / RT-GI static illumination so dielectric wood matches adjacent 1-layer wood 1:1.
    let rt_gi_replace = !in_reflection_pass && point_shadows.slots[0].z > 0.5;
    let rt_dist_w = 1.0 - smoothstep(75.0, 125.0, dist_eye);
    let baked = in.color.rgb;
    let room = 1.0 - 0.65 * clamp(baked_luma_in, 0.0, 1.0);
    let baked_sh = 1.0 - 0.54 * dl.shadow_occl;
    let std_base = select(
        baked,
        max(baked * (light_grid.look.y * baked_sh) + dl.diffuse * (mix(room, 1.0, 0.35 * (1.0 - dl.shadow_occl)) * pitch_black_gate), vec3<f32>(0.0)),
        has_lights,
    ) + tdl.diffuse * pitch_black_gate;

    var base_lit = std_base;
    if (rt_gi_replace && rt_dist_w > 0.005) {
        let art_tint = mix(vec3<f32>(1.0), baked / max(baked_peak_in, 0.08), 0.76);
        let ndl_sun_rt = max(dot(n, sun_dir), 0.0);
        let baked_sun_mask = smoothstep(0.28, 0.88, baked_peak_in);
        let dl_scale = mix(0.88, 0.60, outdoor_w);
        let dl_rt = select(vec3<f32>(0.0), dl.diffuse * dl_scale, has_lights);
        let unsh_peak_rt = select(0.0, dl.unshadowed_peak * dl_scale, has_lights);
        let direct_sun = vec3<f32>(0.98, 0.92, 0.80) * (ndl_sun_rt * outdoor_w * baked_sun_mask * 0.54 * (1.0 - clamp(unsh_peak_rt * 0.45, 0.0, 0.40)));
        let hotspot = baked * (smoothstep(0.68, 1.25, baked_peak_in) * mix(0.42, 0.20, outdoor_w) * (1.0 - clamp(unsh_peak_rt * 0.90, 0.0, 0.82)) * (1.0 - 0.65 * dl.shadow_occl));
        let ambient_floor = mix(
            mix(0.18, 0.40, smoothstep(0.08, 0.72, baked_peak_in)),
            mix(0.18, 0.28, smoothstep(0.08, 0.72, baked_peak_in)),
            outdoor_w,
        ) * (1.0 - 0.48 * dl.shadow_occl) * pitch_black_gate;
        let rt_raw = art_tint * (ambient_floor + direct_sun * pitch_black_gate) + hotspot + dl_rt * pitch_black_gate + tdl.diffuse * (0.95 * pitch_black_gate);
        let rt_base = rt_raw / (vec3<f32>(1.0) + max(rt_raw - vec3<f32>(0.88), vec3<f32>(0.0)) * 0.75);
        base_lit = mix(std_base, rt_base, rt_dist_w);
    }

    let dl_luma = dot(dl.diffuse, vec3<f32>(0.299, 0.587, 0.114));
    let char_sh = shadow_light(in.world, n_geo, dl_luma);
    let world_sh = world_shadow_light(in.world, n_geo, baked_luma_in, dl_luma, false);
    let shadow_vis = min(char_sh, world_sh);

    let ndv = clamp(dot(n, view), 0.001, 1.0);
    let om = 1.0 - ndv;
    let fres5 = om * om * om * om * om;
    let f0 = mix(vec3<f32>(0.04), metal_f0, metallic);
    let fresnel_ibl = f0 + (max(vec3<f32>(1.0 - eff_rough), f0) - f0) * fres5;

    let metal_lit_gate = max(dark_room_gate, clamp(dl_luma * 4.0, 0.0, 1.0));
    let room_lit_metal = max(base_lit, vec3<f32>(0.08, 0.068, 0.060) * dark_room_gate);
    let room_lit_clamped = room_lit_metal / (vec3<f32>(1.0) + max(room_lit_metal - vec3<f32>(1.04), vec3<f32>(0.0)) * 0.65);

    // Normalized studio/sky environment dome at unit radiance (neutral studio white indoors
    // and gently sky-tinted outdoors) so `env_light_mod` (`room_lit_clamped`) applies the
    // room's lighting color ONCE — never squaring chromatic saturation on indoor copper
    // boilers (`Fact_50`) or dimming indoor steel rings (`snipe_00`).
    let sky_dome = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.45), vec3<f32>(0.22, 0.26, 0.34));
    let sky_peak = max(sky_dome.r, max(sky_dome.g, sky_dome.b));
    let sky_unit = mix(vec3<f32>(1.0), sky_dome / max(sky_peak, 0.25), 0.35);
    let env_tint_unit = mix(vec3<f32>(1.0), sky_unit, outdoor_w);
    let refl = reflect(-view, n);
    let env_sharp = pbr_studio_env(refl, env_tint_unit);
    let up_t = clamp(refl.z * 0.5 + 0.5, 0.0, 1.0);
    let env_soft = mix(env_tint_unit * 0.58, env_tint_unit * 1.22 + vec3<f32>(0.06), up_t);
    let env_refl = mix(env_sharp, env_soft, clamp(eff_rough * 1.20, 0.0, 1.0));
    let env_light_mod = mix(
        room_lit_clamped * 0.92 + vec3<f32>(0.10) * metal_lit_gate,
        max(room_lit_clamped, vec3<f32>(0.48) * metal_lit_gate),
        outdoor_w,
    );

    // Matte dielectric diffuse + subtle grazing on wooden planks, painted hulls, and glowing cauldron base.
    let relief = dot(n - n_geo, key_dir) * 0.34;
    let relief_scale = clamp(1.0 + relief, 0.72, 1.28);
    let wet_darken = mix(1.0, 0.78, wetness);
    let dielec_diffuse = diff_tex.rgb * (1.0 - metallic) * base_lit * (shadow_vis * relief_scale * wet_darken * micro_albedo);
    let dielec_grazing = env_soft * room_lit_clamped * fresnel_ibl * clamp(baked_luma_in + 0.22, 0.0, 1.0) * ((1.0 - metallic) * (0.14 + 0.38 * wetness) * pitch_black_gate);

    // Energy-conserving PBR conductor core + single-modulated roughness-filtered environment IBL.
    let ndl = clamp(dot(n, sun_dir), 0.0, 1.0);
    let ndl_key = clamp((dot(n, sun_dir) + 0.24) / 1.24, 0.0, 1.0);
    let metal_body = metal_f0 * metallic * room_lit_clamped * (0.28 + 0.26 * ndl_key * shadow_vis) * crevice_ao * micro_albedo;
    let metal_ibl = env_refl * fresnel_ibl * env_light_mod * (metallic * (0.48 + 0.36 * gloss) * crevice_ao * spec_aa);

    // Cook-Torrance Trowbridge-Reitz GGX direct sun/key specular lobe.
    var direct_ggx = vec3<f32>(0.0);
    if (ndl > 0.001) {
        let h_raw = sun_dir + view;
        let h_len2 = dot(h_raw, h_raw);
        let h_vec = select(n, h_raw * inverseSqrt(max(h_len2, 1e-8)), h_len2 > 1e-6);
        let ndh = clamp(dot(n, h_vec), 0.0, 1.0);
        let vdh = clamp(dot(view, h_vec), 0.0, 1.0);
        let ggx_a = max(eff_rough * eff_rough, 0.035);
        let a2 = ggx_a * ggx_a;
        let denom = ndh * ndh * (a2 - 1.0) + 1.0;
        let d_ggx = a2 / max(3.1415927 * denom * denom, 1e-5);
        let k_g = (eff_rough + 1.0) * (eff_rough + 1.0) * 0.125;
        let g_v = ndv / (ndv * (1.0 - k_g) + k_g);
        let g_l = ndl / (ndl * (1.0 - k_g) + k_g);
        let vis = (g_v * g_l) / max(4.0 * ndv * ndl, 0.002);
        let om_vdh = clamp(1.0 - vdh, 0.0, 1.0);
        let om_vdh2 = om_vdh * om_vdh;
        let f_spec = f0 + (vec3<f32>(1.0) - f0) * (om_vdh2 * om_vdh2 * om_vdh);
        let sun_col = mix(
            room_lit_clamped * 0.90,
            vec3<f32>(1.02, 0.96, 0.86) * max(room_lit_clamped, vec3<f32>(0.52)),
            outdoor_w,
        );
        let raw_ggx = f_spec * (d_ggx * vis * ndl * mix(0.26, 0.88, metallic) * spec_aa * crevice_ao) * sun_col * shadow_vis;
        direct_ggx = raw_ggx / (vec3<f32>(1.0) + raw_ggx * 0.58);
    }

    // Point-light and transient-blast specular tinted by conductor F0 on bare metal.
    let point_spec = dl.specular
        * mix(vec3<f32>(1.0), metal_f0 * 1.12, metallic)
        * mix(1.0 + 0.75 * wetness, 1.30, metallic)
        * (shadow_vis * spec_aa * crevice_ao * metal_lit_gate);

    // Underwater caustics strictly when submerged.
    var caustics = vec3<f32>(0.0);
    if (camera.time.w > 0.5) {
        caustics = underwater_caustics(in.world, n_geo, dist_eye) * shadow_vis;
    }
    let caustic_rgb = mix(diff_tex.rgb * 0.85 + vec3<f32>(0.12, 0.20, 0.24), metal_f0 * 0.95, metallic) * caustics;

    var rgb = dielec_diffuse + dielec_grazing + metal_body + metal_ibl + direct_ggx + point_spec + caustic_rgb;
    // Soft highlight knee strictly on metallic regions so bright outdoor brass (`Sea_10`)
    // and factory specular glints stay saturated and crisp with zero white blowout.
    let metal_knee = rgb / (vec3<f32>(1.0) + max(rgb - vec3<f32>(1.02), vec3<f32>(0.0)) * 0.58);
    rgb = mix(rgb, metal_knee, metallic);

    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    rgb = mix(rgb, fog_rgb, fog);

    // Route bare metal (`metallic > 0.36`) into `ao.wgsl::fs_ssr`'s smooth-normal metallic
    // reflection path (`sm.a in [0.30..0.40]` -> `mat_refl in [0.16..0.38]`) so curved boilers,
    // copper pipes, brass ship trim, and steel machines pick up crisp, authentic brushed-metal
    // RT/SSR reflections with zero triangle faceting while preserving their bright conductor
    // F0 hue & PBR shading (never overwriting golden knobs or indoor rings with dark mirrors).
    let dielec_refl = clamp(wetness * 1.05, 0.0, 0.72);
    var out_mat = vec4<f32>(dielec_refl, metallic * 0.85, clamp(eff_rough, 0.72, 0.94), 1.0);
    if (metallic > 0.36) {
        let n_refl = normalize(mix(n_geo, n, 0.44));
        let warm_metal = smoothstep(0.06, 0.26, f0_hue.r - f0_hue.b);
        let max_m_refl = mix(0.28, 0.38, warm_metal);
        let mat_refl = clamp(
            mix(0.16, max_m_refl, smoothstep(0.36, 0.92, metallic) * (0.40 + 0.60 * gloss)),
            0.16,
            max_m_refl,
        );
        let packed_a = clamp(0.45 - mat_refl * 0.38, 0.28, 0.41);
        out_mat = vec4<f32>(n_refl * 0.5 + vec3<f32>(0.5), packed_a);
    }

    let out_alpha = select(t0.a, 1.0, is_l1_bronze) * in.color.a;
    return FragOut(vec4<f32>(rgb, out_alpha), out_mat);
}

// Single-pass baked PBR metallic-roughness + tangent-space normal + HDR emissive shader
// (`is_character && material.water2.x > 8.5`, e.g. the Shock Rocket reworked model).
// `tex0`: rgb = albedo, a = emissive mask (0..1); `tex1`: rg = tangent-space normal xy,
// b = metallic (0..1), a = roughness (0..1).
fn pbr_studio_env(dir: vec3<f32>, sky_base: vec3<f32>) -> vec3<f32> {
    let up = dir.z;
    let ground = sky_base * 0.20 + vec3<f32>(0.05, 0.06, 0.09);
    let horizon = mix(sky_base * 0.92 + vec3<f32>(0.22, 0.26, 0.32), vec3<f32>(1.02, 1.00, 0.96), 0.42);
    let zenith = mix(sky_base * 0.60, vec3<f32>(0.42, 0.58, 0.88), 0.48);
    var col = select(
        mix(ground, horizon, smoothstep(-0.52, 0.04, up)),
        mix(horizon, zenith, smoothstep(0.0, 0.66, up)),
        up > 0.0,
    );
    let k1 = normalize(vec3<f32>(0.36, -0.26, 0.89));
    let k2 = normalize(vec3<f32>(-0.62, 0.46, 0.63));
    let k3 = normalize(vec3<f32>(0.20, 0.78, 0.59));
    col += vec3<f32>(1.55, 1.48, 1.38) * pow(max(dot(dir, k1), 0.0), 42.0);
    col += vec3<f32>(0.90, 1.06, 1.34) * pow(max(dot(dir, k2), 0.0), 28.0);
    col += vec3<f32>(1.00, 0.88, 0.76) * pow(max(dot(dir, k3), 0.0), 24.0);
    return col;
}

// Exact continuous inverse octahedral projection (`[0, 1]^2 -> unit sphere S^2`) for Bay #108
// Giant Rolling Snowballs (`SET_mGenSnowBall` / `mountain/snowball.gf`). Uses smooth mirror-fold
// wrapping outside `[0, 1]^2` so it is an exact identity on `[0, 1]^2` (zero seams across all 8
// octants) and still rolls cleanly on classic tiled UVs when Updated Models (`M`) is off.
fn snowball_oct_decode(uv: vec2<f32>) -> vec3<f32> {
    let e = vec2<f32>(1.0) - abs(fract(uv * 0.5) * 2.0 - vec2<f32>(1.0)) * 2.0;
    var v = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-v.z, 0.0);
    v.x += select(t, -t, v.x >= 0.0);
    v.y += select(t, -t, v.y >= 0.0);
    return normalize(v);
}

fn shade_pbr_character(
    in: VertexOut,
    t0: vec4<f32>,
    t1: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    dx: vec3<f32>,
    dy: vec3<f32>,
    duvx_raw: vec2<f32>,
    duvy_raw: vec2<f32>,
) -> FragOut {
    let emissive_boost = max(material.water2.y, 0.0);
    let normal_strength = clamp(material.water2.z, 0.0, 2.0);
    let installed_albedo_mode = emissive_boost <= 0.001;
    let is_ship_flag_pbr = material.water.w < -0.5 && material.water.w > -1.5;
    let is_snowball_pbr = material.water.w <= -1.5;
    let is_poing_vortex = installed_albedo_mode && material.water.x < -0.5 && material.water.w >= -0.1 && in.extra.y < 0.88;
    // Per-vertex detail mask packed in `in.extra.y` on installed-albedo heroes (`1.0` default;
    // smoothly `0.0` on Globox's hands so shared belly UVs never add lizard scales to his hands).
    // On `YAM_Poing slot 2` (`is_poing_vortex`), `in.extra.y` carries the per-part UV repair tag,
    // so keep full `1.0` PBR detail & normal strength.
    let vert_detail = select(1.0, select(clamp(in.extra.y, 0.0, 1.0), 1.0, is_poing_vortex), installed_albedo_mode);

    var albedo = t0.rgb;
    // In installed-albedo mode, `t1.a < 0.045` is a reserved emissive tag (no physical
    // surface has roughness < 0.04; even mirror eyes use >= 0.08) with `t1.b` carrying
    // emissive intensity (used for glowing Hoodlum eyes, arcane runes, fairy glow, gauges),
    // leaving `t0.a` 100% free for alpha-cutout and alpha-blend character silhouettes!
    let installed_glow = select(
        0.0,
        smoothstep(0.045, 0.015, t1.a) * clamp(t1.b, 0.28, 1.0),
        installed_albedo_mode,
    );
    let emissive_mask = select(t0.a, installed_glow, installed_albedo_mode);
    let metallic = select(clamp(t1.b, 0.0, 1.0), 0.0, (installed_albedo_mode && t1.a < 0.045) || is_snowball_pbr);
    var roughness = clamp(select(t1.a, max(t1.a, 0.16), installed_albedo_mode && t1.a < 0.045), 0.08, 0.96);
    if (installed_albedo_mode) {
        roughness = mix(0.74, roughness, vert_detail);
    }
    // Support dynamic water wetness (`in.extra.x`) on installed-albedo heroes (e.g. Rayman stepping out of water).
    if (installed_albedo_mode && (material.params.w & 1u) != 0u && !is_snowball_pbr) {
        let wetness = clamp(in.extra.x, 0.0, 1.0);
        albedo *= 1.0 - wetness * 0.16;
        roughness = mix(roughness, 0.14, wetness * 0.62);
    }

    // Reconstruct scale-invariant tangent-space basis via exact 2×2 UV Jacobian (Cramer's rule).
    // Pre-scaling derivatives avoids f32 squared-magnitude underflow when viewing the rocket close-up.
    let dp1 = (dx - n_geo * dot(dx, n_geo)) * 1024.0;
    let dp2 = (dy - n_geo * dot(dy, n_geo)) * 1024.0;
    let du1 = duvx_raw * 1024.0;
    let du2 = duvy_raw * 1024.0;
    let det_uv = du1.x * du2.y - du1.y * du2.x;
    let det_sign = select(1.0, -1.0, det_uv < 0.0);
    let raw_t = (dp1 * du2.y - dp2 * du1.y) * det_sign;
    let raw_b = (dp2 * du1.x - dp1 * du2.x) * det_sign;
    let t_len2 = dot(raw_t, raw_t);
    let b_len2 = dot(raw_b, raw_b);
    let uv_valid = select(0.0, 1.0, abs(det_uv) > 1e-8 && t_len2 > 1e-10 && b_len2 > 1e-10);
    let t_uv = raw_t * inverseSqrt(max(t_len2, 1e-16));
    let b_uv = raw_b * inverseSqrt(max(b_len2, 1e-16));

    let nm_xy = (t1.rg * 2.0 - vec2<f32>(1.0)) * (normal_strength * uv_valid * vert_detail);
    var nm_z = sqrt(max(1.0 - dot(nm_xy, nm_xy), 0.08));
    var n = normalize(t_uv * nm_xy.x + b_uv * nm_xy.y + n_geo * nm_z);

    // Dedicated Object-Space Triplanar Sparkly Fluffy Snowball Surface (`Bay #108 SET_mGenSnowBall`):
    // 100% 3D object-space triplanar snow clumps, bumpy normal relief & Frostbite crystal glitter
    // decoded continuously from octahedral `uv0` so the entire snow surface rolls rigidly with the
    // snowball (ZERO world-space locking, ZERO UV poles, ZERO octant seams!).
    var snow_cavity = 1.0;
    var snow_p_obj = vec3<f32>(0.0, 0.0, 1.0);
    var snow_p_local = vec3<f32>(0.0);
    var snow_fp = 0.01;
    var snow_t_obj = vec3<f32>(1.0, 0.0, 0.0);
    var snow_b_obj = vec3<f32>(0.0, 1.0, 0.0);
    var snow_t_w = vec3<f32>(1.0, 0.0, 0.0);
    var snow_b_w = vec3<f32>(0.0, 1.0, 0.0);
    var snow_basis_valid = 0.0;
    if (is_snowball_pbr) {
        // Recover raw vertex octahedral UV0 (immune to any runtime scroll/offset) and decode exact S^2 direction.
        let raw_snow_uv = in.uv0 - material.scroll.xy * camera.time.x - material.offset.xy;
        let p_obj = snowball_oct_decode(raw_snow_uv);
        // Reference radius (~5.7u matches Giant Rolling Snowball) preserves clump, crust & glitter scale.
        let p_snow = p_obj * 5.7;
        let dpx = dpdx(p_obj);
        let dpy = dpdy(p_obj);
        snow_p_obj = p_obj;
        snow_p_local = p_snow;
        snow_fp = max(length(dpx), length(dpy)) * 5.7;

        // Build exact orthonormal object-space tangent frame `(t_obj, b_obj, p_obj)` and map it into
        // world space `(t_w, b_w, n_geo)` via the 2x2 surface Jacobian `(dpx, dpy) -> (dx, dy)`.
        // Because `p_obj` is continuous in value and 1st derivative across all 8 octant boundaries,
        // both the bumpy snow normal and glitter micro-crystal facets rotate 100% seamlessly with the ball!
        let ref_axis = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(p_obj.z) > 0.85);
        let t_obj = normalize(cross(ref_axis, p_obj));
        let b_obj = cross(p_obj, t_obj);
        let e1_o = (dpx - p_obj * dot(dpx, p_obj)) * 1024.0;
        let e2_o = (dpy - p_obj * dot(dpy, p_obj)) * 1024.0;
        let e1_w = (dx - n_geo * dot(dx, n_geo)) * 1024.0;
        let e2_w = (dy - n_geo * dot(dy, n_geo)) * 1024.0;
        let u1 = cross(e2_o, p_obj);
        let u2 = cross(p_obj, e1_o);
        let det_o = dot(e1_o, u1);
        let s_det = select(1.0, -1.0, det_o < 0.0);
        let raw_tw = (dot(t_obj, u1) * e1_w + dot(t_obj, u2) * e2_w) * s_det;
        let raw_bw = (dot(b_obj, u1) * e1_w + dot(b_obj, u2) * e2_w) * s_det;
        let tw_len2 = dot(raw_tw, raw_tw);
        let t_w = raw_tw * inverseSqrt(max(tw_len2, 1e-16));
        let bw_orth = raw_bw - t_w * dot(raw_bw, t_w);
        let bw_len2 = dot(bw_orth, bw_orth);
        let b_w = bw_orth * inverseSqrt(max(bw_len2, 1e-16));
        let basis_ok = select(0.0, 1.0, abs(det_o) > 1e-9 && tw_len2 > 1e-12 && bw_len2 > 1e-12);
        snow_t_obj = t_obj;
        snow_b_obj = b_obj;
        snow_t_w = t_w;
        snow_b_w = b_w;
        snow_basis_valid = basis_ok;

        // Object-space triplanar blend weights locked strictly to `p_obj` (never shift while rolling!)
        let tw_raw = pow(abs(p_obj), vec3<f32>(4.0));
        let tw = tw_raw / max(tw_raw.x + tw_raw.y + tw_raw.z, 1e-4);
        let p_c = p_snow * 1.15;
        let p_f = p_snow * 4.85;
        // Triplanar 2-octave packed-snow clumps + fine powder grain (100% object-space!)
        let c_xy = noise2(p_c.xy);
        let c_yz = noise2(p_c.yz);
        let c_xz = noise2(p_c.xz);
        let clump = c_xy * tw.z + c_yz * tw.x + c_xz * tw.y;

        let f_xy = noise2(p_f.xy + vec2<f32>(11.3, 4.7));
        let f_yz = noise2(p_f.yz + vec2<f32>(5.1, 17.9));
        let f_xz = noise2(p_f.xz + vec2<f32>(19.2, 8.3));
        let grain = f_xy * tw.z + f_yz * tw.x + f_xz * tw.y;

        // Analytical finite-difference object-space triplanar snow bump gradient (2-octave clump + powder crust,
        // seamless 360°) rotated into world space via `(t_obj, b_obj) -> (t_w, b_w)`.
        let eps_s = 0.08;
        let gx_n = (noise2((p_snow.xy + vec2<f32>(eps_s, 0.0)) * 2.2) - noise2((p_snow.xy - vec2<f32>(eps_s, 0.0)) * 2.2)) * tw.z
                 + (noise2((p_snow.xz + vec2<f32>(eps_s, 0.0)) * 2.2) - noise2((p_snow.xz - vec2<f32>(eps_s, 0.0)) * 2.2)) * tw.y
                 + 0.42 * ((noise2((p_snow.xy + vec2<f32>(eps_s * 0.5, 0.0)) * 6.4) - noise2((p_snow.xy - vec2<f32>(eps_s * 0.5, 0.0)) * 6.4)) * tw.z
                         + (noise2((p_snow.xz + vec2<f32>(eps_s * 0.5, 0.0)) * 6.4) - noise2((p_snow.xz - vec2<f32>(eps_s * 0.5, 0.0)) * 6.4)) * tw.y);
        let gy_n = (noise2((p_snow.xy + vec2<f32>(0.0, eps_s)) * 2.2) - noise2((p_snow.xy - vec2<f32>(0.0, eps_s)) * 2.2)) * tw.z
                 + (noise2((p_snow.yz + vec2<f32>(eps_s, 0.0)) * 2.2) - noise2((p_snow.yz - vec2<f32>(eps_s, 0.0)) * 2.2)) * tw.x
                 + 0.42 * ((noise2((p_snow.xy + vec2<f32>(0.0, eps_s * 0.5)) * 6.4) - noise2((p_snow.xy - vec2<f32>(0.0, eps_s * 0.5)) * 6.4)) * tw.z
                         + (noise2((p_snow.yz + vec2<f32>(eps_s * 0.5, 0.0)) * 6.4) - noise2((p_snow.yz - vec2<f32>(eps_s * 0.5, 0.0)) * 6.4)) * tw.x);
        let gz_n = (noise2((p_snow.yz + vec2<f32>(0.0, eps_s)) * 2.2) - noise2((p_snow.yz - vec2<f32>(0.0, eps_s)) * 2.2)) * tw.x
                 + (noise2((p_snow.xz + vec2<f32>(0.0, eps_s)) * 2.2) - noise2((p_snow.xz - vec2<f32>(0.0, eps_s)) * 2.2)) * tw.y
                 + 0.42 * ((noise2((p_snow.yz + vec2<f32>(0.0, eps_s * 0.5)) * 6.4) - noise2((p_snow.yz - vec2<f32>(0.0, eps_s * 0.5)) * 6.4)) * tw.x
                         + (noise2((p_snow.xz + vec2<f32>(0.0, eps_s * 0.5)) * 6.4) - noise2((p_snow.xz - vec2<f32>(0.0, eps_s * 0.5)) * 6.4)) * tw.y);
        let tri_grad_obj = vec3<f32>(gx_n, gy_n, gz_n);
        let surf_grad_w = (t_w * dot(tri_grad_obj, t_obj) + b_w * dot(tri_grad_obj, b_obj)) * basis_ok;
        n = normalize(n_geo - surf_grad_w * 1.18);
        nm_z = 1.0;

        // Fresh alpine snow powder palette (rich tactile snow-clump relief & cool glacier-blue pockets
        // staying well below ACES clip so Frostbite micro-crystal pinpoints sparkle sharply on top!)
        let snow_bright = vec3<f32>(0.80, 0.86, 0.93);
        let snow_dimple = vec3<f32>(0.54, 0.67, 0.84);
        albedo = mix(snow_dimple, snow_bright, clamp(clump * 0.64 + grain * 0.36, 0.0, 1.0));
        roughness = clamp(0.80 + (1.0 - grain) * 0.12, 0.72, 0.94);
        snow_cavity = 0.78 + 0.22 * clump;
    }
    if (dot(n, view) < 0.04) {
        n = normalize(mix(n_geo, n, 0.45));
    }
    let ndv = clamp(dot(n, view), 0.0, 1.0);

    // Gentle Toksvig specular AA: prevents distant aliasing without flattening close-up rivet domes.
    let dn_x = dpdx(n);
    let dn_y = dpdy(n);
    let n_var = clamp(dot(dn_x, dn_x) + dot(dn_y, dn_y), 0.0, 1.0);
    let eff_rough = clamp(sqrt(roughness * roughness + n_var * 0.20), 0.08, 0.98);
    let spec_aa = 1.0 / (1.0 + n_var * 3.2);
    let gloss = 1.0 - eff_rough;

    // Sample sector dynamic point lights + transient explosion/bolt lights + sun shadows.
    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    var tdl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    if (has_lights) {
        dl = dynamic_light(in.world, n, view, gloss, in.clip.xy);
    }
    tdl = transient_dynamic_light(in.world, n, view, max(gloss, 0.35));
    dl.specular += tdl.specular;
    let dl_luma = dot(dl.diffuse, vec3<f32>(0.299, 0.587, 0.114));
    let baked_luma = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let rt_gi_replace = point_shadows.slots[0].z > 0.5;
    let rt_shadows_on = point_shadows.slots[0].w > 0.5;
    let world_sh_raw = world_shadow_light(in.world, n_geo, baked_luma, dl_luma, true);
    let world_sh = select(world_sh_raw, mix(world_sh_raw, 1.0, 0.55), rt_shadows_on);

    let sun_len = length(shadow.sun.xyz);
    let key_dir = select(normalize(vec3<f32>(0.30, -0.22, 0.92)), normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && sun_len > 0.1);
    let ndl_key = clamp((dot(n, key_dir) + 0.14) / 1.14, 0.0, 1.0);
    // Secondary directional fill aligned with upper-right of camera so baked rivets, louvers,
    // and panel bevels always catch crisp 3D relief shading even indoors with low sun.
    let cam_r_raw = vec3<f32>(camera.view_proj[0].x, camera.view_proj[1].x, camera.view_proj[2].x);
    let cam_u_raw = vec3<f32>(camera.view_proj[0].y, camera.view_proj[1].y, camera.view_proj[2].y);
    let cam_r = cam_r_raw * inverseSqrt(max(dot(cam_r_raw, cam_r_raw), 1e-12));
    let cam_u = cam_u_raw * inverseSqrt(max(dot(cam_u_raw, cam_u_raw), 1e-12));
    let fill_dir = normalize(view + cam_u * 0.56 + cam_r * 0.38);
    let ndl_fill = clamp((dot(n, fill_dir) + 0.10) / 1.10, 0.0, 1.0);
    let std_sector_lit = max(in.color.rgb, vec3<f32>(0.28)) + select(vec3<f32>(0.0), dl.diffuse * 0.42, has_lights) + tdl.diffuse * 0.78;
    let sky_luma_ch = dot(camera.background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let outdoor_ch = smoothstep(0.08, 0.30, sky_luma_ch);
    let rt_sector_raw = vec3<f32>(0.26) + vec3<f32>(0.98, 0.92, 0.82) * (outdoor_ch * 0.44)
        + select(vec3<f32>(0.0), dl.diffuse * mix(0.55, 0.40, outdoor_ch), has_lights) + tdl.diffuse * 0.85;
    let rt_sector_lit = rt_sector_raw / (vec3<f32>(1.0) + max(rt_sector_raw - vec3<f32>(0.92), vec3<f32>(0.0)) * 0.65);
    let sector_lit = select(std_sector_lit, rt_sector_lit, rt_gi_replace);
    let relief_lit = select(
        0.28 + 0.54 * ndl_key * world_sh + 0.32 * ndl_fill,
        0.24 + 0.68 * ndl_key * world_sh + 0.10 * ndl_fill,
        rt_gi_replace,
    );

    // Physical Schlick Fresnel (`F0 = 0.04` dielectric clearcoat, `F0 = albedo` conductor).
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let om = 1.0 - ndv;
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * (om * om * om * om * om);

    // High-contrast studio/sky reflection dome modulated cleanly by sector luminance.
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.24, 0.30, 0.42));
    let refl_dir = reflect(-view, n);
    let env_sharp = pbr_studio_env(refl_dir, sky_base);
    let env_soft = mix(sky_base * 0.55 + vec3<f32>(0.16), vec3<f32>(0.72, 0.78, 0.88), 0.35 + 0.35 * clamp(refl_dir.z * 0.5 + 0.5, 0.0, 1.0));
    let env_refl = mix(env_sharp, env_soft, eff_rough * eff_rough);
    let env_floor = mix(vec3<f32>(0.18), vec3<f32>(0.42), metallic);
    let env_lit_scale = mix(env_floor, clamp(sector_lit, vec3<f32>(0.16), vec3<f32>(1.28)), mix(0.72, 0.58, metallic));

    // Diffuse enamel/matte + directional metallic core + glossy clearcoat & conductor IBL.
    // In installed-albedo character PBR mode, scale dielectric IBL by `gloss * gloss` so matte
    // skin, hair, cloth, and plush cotton gloves NEVER show sweaty plastic studio-spotlight glare
    // in dim rooms, while mirror-wet eyes (`gloss ~ 0.92`) and brushed metals stay dazzling!
    let micro_cavity = select(1.0, mix(0.84, 1.0, nm_z), installed_albedo_mode);
    let spec_cavity = select(1.0, mix(0.56, 1.0, nm_z), installed_albedo_mode);
    let diffuse = albedo * (1.0 - metallic) * sector_lit * relief_lit * micro_cavity;
    let metal_core = albedo * metallic * (0.16 + 0.38 * relief_lit) * sector_lit * mix(0.84, 1.0, nm_z);
    let ibl_spec_cap = select(1.0, mix(0.42, 1.0, metallic), installed_albedo_mode);
    let ibl_gloss_w = select(0.35 + 0.65 * gloss, mix(gloss * gloss * 0.72, 0.35 + 0.65 * gloss, metallic), installed_albedo_mode);
    let ibl_spec = env_refl * fresnel * env_lit_scale * mix(0.45, 1.15, metallic) * ibl_gloss_w * ibl_spec_cap * spec_cavity;

    // Organic Beer-Lambert Subsurface Scattering (`material.water.w` = strength, `xyz` = optional custom tint).
    // Combines sun wrap + back-lit transmission + dynamic point-light wrap so standing near
    // torches, glowing Lums, or blasts warmly illuminates Rayman, Globox, Murfy, Teensies, Fairies & Knaaren!
    var sss_contrib = vec3<f32>(0.0);
    let sss_strength = select(
        select(clamp(material.water.w, 0.0, 1.5), 0.42, is_ship_flag_pbr),
        0.82,
        is_snowball_pbr,
    );
    if (sss_strength > 0.001) {
        let sss_custom = material.water.xyz;
        let auto_tint_raw = pow(max(albedo, vec3<f32>(0.015)), vec3<f32>(0.56)) * vec3<f32>(1.24, 1.10, 0.96);
        let alb_luma = dot(albedo, vec3<f32>(0.299, 0.587, 0.114));
        let hero_sss_tint = mix(auto_tint_raw, albedo * vec3<f32>(1.06, 0.96, 0.84), 0.34)
            * (1.0 - 0.58 * smoothstep(0.62, 0.94, alb_luma));
        let auto_tint = select(auto_tint_raw, hero_sss_tint, installed_albedo_mode);
        let sss_tint = select(auto_tint, sss_custom, dot(sss_custom, sss_custom) > 0.001);
        let wrap = 0.52 * min(sss_strength, 1.0);
        let ndl_wrap = clamp((dot(n, key_dir) + wrap) / (1.0 + wrap), 0.0, 1.0);
        let terminator_band = max(ndl_wrap - ndl_key, 0.0);
        let back_key = pow(clamp(dot(view, -key_dir + n * 0.44), 0.0, 1.0), 3.0) * (0.55 + 0.45 * world_sh);
        let back_fill = pow(clamp(dot(view, -fill_dir + n * 0.38), 0.0, 1.0), 2.6) * 0.32;
        let edge_scatter = pow(om, 2.25) * (0.28 + 0.72 * ndl_wrap);
        let dyn_wrap = dot(dl.diffuse + tdl.diffuse, vec3<f32>(0.333)) * (0.34 + 0.46 * om);
        let eye_gate = smoothstep(0.10, 0.22, roughness);
        let cloth_gate = select(1.0, 1.0 - 0.78 * smoothstep(0.86, 0.93, roughness), installed_albedo_mode && !is_snowball_pbr && !is_ship_flag_pbr);
        let sss_amount = (terminator_band * 0.82 + back_key * 0.95 + back_fill + edge_scatter * 0.48 + dyn_wrap)
            * sss_strength
            * (1.0 - metallic)
            * eye_gate
            * cloth_gate;
        sss_contrib = sss_tint * sector_lit * sss_amount;
    }

    // 360° Fluffy Powder Rim-Fuzz & Frostbite Micro-Crystalline Snow Glitter (`Bay #108`):
    var snow_fx = vec3<f32>(0.0);
    if (is_snowball_pbr) {
        // Fluffy fresh-powder grazing rim fuzz (Oren-Nayar velvet scatter brightening silhouettes!)
        let ndl_s = clamp((dot(n, key_dir) + 0.45) / 1.45, 0.0, 1.0);
        let powder_fuzz = pow(om, 2.35) * (0.30 + 0.70 * ndl_s * world_sh);
        let fluff_col = mix(vec3<f32>(0.72, 0.88, 1.04), vec3<f32>(0.94, 0.98, 1.05), ndl_s);
        snow_fx += fluff_col * sector_lit * (powder_fuzz * 0.24 * snow_cavity);

        // Authentic DICE Frostbite (BF1 / Star Wars Battlefront Hoth) pixel-crisp stochastic
        // micro-crystal snow glitter: object-space 3D micro-facet voxels (`snow_p_local`) with
        // world-rotated facet normals stay razor-sharp (~1-2 pixels) from macro close-up to 45m
        // AND physically roll & twinkle across the sun as the snowball tumbles!
        let dist_sp = 1.0 - smoothstep(32.0, 78.0, dist_eye);
        if (dist_sp > 0.01) {
            let h_s1 = normalize(key_dir + view);
            let h_s2 = normalize(fill_dir + view);
            // Lock micro-crystal voxel scale to ~1.5 screen pixels across distance via smooth octave MIP crossfade.
            let log_oct = clamp(-log2(max(snow_fp, 0.0012) * 26.0), 0.0, 5.5);
            let oct0 = floor(log_oct);
            let oct_t = fract(log_oct);
            let sun_gate = 0.20 + 0.80 * ndl_s * world_sh;

            var sparkle_rgb = vec3<f32>(0.0);
            var shimmer_acc = 0.0;
            for (var oi = 0; oi < 2; oi = oi + 1) {
                let oct_w = select(1.0 - oct_t, oct_t, oi == 1);
                let freq_base = exp2(oct0 + f32(oi)) * 16.0;
                for (var ly = 0; ly < 2; ly = ly + 1) {
                    let freq = freq_base * select(1.0, 1.63, ly == 1);
                    let seed_off = select(vec3<f32>(0.0), vec3<f32>(31.7, 17.3, 43.1), ly == 1);
                    let cell = floor(snow_p_local * freq + seed_off);
                    let rnd = hash33(cell);
                    let rnd2 = hash33(cell + vec3<f32>(53.1, 19.7, 89.3));

                    // Random 3D ice micro-crystal facet orientation in object space, transformed into
                    // world space so each frozen ice crystal glints dynamically as the snowball rolls!
                    let jitter_obj = normalize(rnd * 2.0 - vec3<f32>(1.0) + vec3<f32>(1e-4));
                    let jitter_w = select(
                        jitter_obj,
                        snow_t_w * dot(jitter_obj, snow_t_obj)
                            + snow_b_w * dot(jitter_obj, snow_b_obj)
                            + n_geo * dot(jitter_obj, snow_p_obj),
                        snow_basis_valid > 0.5,
                    );
                    let mn = normalize(n + jitter_w * 0.96);
                    let d_sun = max(dot(mn, h_s1), 0.0);
                    let d_fill = max(dot(mn, h_s2), 0.0);

                    // Razor-sharp pinpoint micro-facet reflection spike (only exact specular-aligned crystals flash!)
                    let spike = pow(d_sun, 250.0) * 4.4 + pow(d_fill, 195.0) * 2.1;
                    let rarity = smoothstep(0.30, 0.92, rnd2.z);
                    // Subtle Frostbite diamond chromatic dispersion (cool glacier blue / pure ice white / faint sun gold)
                    let c_cool = vec3<f32>(0.72, 0.95, 1.32);
                    let c_white = vec3<f32>(1.08, 1.09, 1.12);
                    let c_warm = vec3<f32>(1.24, 1.08, 0.86);
                    let prism_tint = select(
                        mix(c_white, c_warm, smoothstep(0.55, 0.98, rnd2.x)),
                        mix(c_cool, c_white, smoothstep(0.02, 0.55, rnd2.x)),
                        rnd2.x < 0.55,
                    );
                    let ly_w = select(1.0, 0.75, ly == 1);
                    sparkle_rgb += prism_tint * (spike * rarity * oct_w * ly_w);

                    // Delicate fine-grain crystalline frost shimmer catching sunlight across snow clumps
                    let micro_sheen = (pow(d_sun, 52.0) * 0.70 + pow(d_fill, 42.0) * 0.35) * smoothstep(0.28, 0.90, rnd2.y);
                    shimmer_acc += micro_sheen * oct_w * ly_w;
                }
            }
            let frost_shimmer = vec3<f32>(0.84, 0.94, 1.08) * (shimmer_acc * 0.11 * sun_gate * snow_cavity);
            snow_fx += (sparkle_rgb * (2.35 * sun_gate) + frost_shimmer) * dist_sp;
        }
    }

    // Physical Fabric / Burlap / Velvet Microfiber Sheen (Estevez-Kulla Charlie NDF + grazing fuzz)
    // on high-roughness non-metallic woven cloth (`roughness > 0.72`, `metallic < 0.14`) so
    // Hoodlum sackcloth cloaks, velvet robes, witch dresses, and Rayman's hoodie read as real textiles.
    let h_key = normalize(key_dir + view);
    let h_fill = normalize(fill_dir + view);
    var cloth_sheen = vec3<f32>(0.0);
    if (installed_albedo_mode) {
        let cloth_w = (1.0 - smoothstep(0.06, 0.16, metallic)) * smoothstep(0.76, 0.88, eff_rough);
        if (cloth_w > 0.005) {
            let ndh_c = clamp(dot(n, h_key), 0.0, 1.0);
            let sin2_h = max(1.0 - ndh_c * ndh_c, 0.0);
            let inv_r = 1.0 / max(eff_rough * 0.72, 0.35);
            let charlie = (2.0 + inv_r) * pow(sin2_h, inv_r * 0.5) * 0.052;
            let sheen_col = mix(albedo * 1.24 + vec3<f32>(0.04), sector_lit, 0.22);
            let graze_fuzz = pow(om, 2.85) * (0.28 + 0.72 * ndl_key * world_sh) * 0.24;
            let charlie_key = charlie * (0.35 + 0.65 * ndl_key) * world_sh * 0.26;
            cloth_sheen = sheen_col * sector_lit * ((graze_fuzz + charlie_key) * cloth_w);
        }
    }

    // Multi-lobe key + view-fill specular highlights + subtle anisotropic brushed-metal/hair sheen
    // + wet cornea twin catchlights on mirror eyes + delicate pearlescent chitin iridescence!
    let spec_exp = mix(18.0, 240.0, gloss * gloss);
    let dielec_gloss_t = smoothstep(0.16, 0.72, gloss);
    let spec_scale = mix(mix(0.02, 1.0, dielec_gloss_t * dielec_gloss_t), 1.0, metallic);
    let hero_spec_cap = select(1.0, mix(0.24, 1.0, metallic), installed_albedo_mode);
    let fill_dielec_damp = select(1.0, mix(0.28, 1.0, metallic), installed_albedo_mode);
    let spec_key = pow(max(dot(n, h_key), 0.0), spec_exp) * (0.55 + 1.55 * gloss) * spec_scale * hero_spec_cap * world_sh;
    let spec_fill = pow(max(dot(n, h_fill), 0.0), spec_exp * 0.65) * (0.32 + 0.85 * gloss) * spec_scale * hero_spec_cap * fill_dielec_damp;

    // Dual-light anisotropic tangent-stretched glint on brushed conductors & combed silky hair.
    var aniso_spec_rgb = vec3<f32>(0.0);
    if (installed_albedo_mode && uv_valid > 0.5) {
        let metal_aniso = smoothstep(0.45, 0.78, metallic);
        let hair_aniso = (1.0 - smoothstep(0.04, 0.12, metallic)) * smoothstep(0.56, 0.65, eff_rough) * (1.0 - smoothstep(0.72, 0.80, eff_rough)) * 0.22;
        let ht_k = dot(h_key, t_uv);
        let ndh_k = max(dot(n, h_key), 0.0);
        let ht_f = dot(h_fill, t_uv);
        let ndh_f = max(dot(n, h_fill), 0.0);
        let metal_lobe = exp(-ht_k * ht_k * 7.5) * pow(ndh_k, 16.0) * (0.34 * metal_aniso * world_sh)
            + exp(-ht_f * ht_f * 7.0) * pow(ndh_f, 14.0) * (0.20 * metal_aniso);
        let hair_lobe = exp(-ht_k * ht_k * 5.2) * pow(ndh_k, 12.0) * (0.24 * hair_aniso * world_sh);
        let hair_tint = mix(albedo * 1.15, vec3<f32>(1.0, 0.96, 0.88), 0.28);
        aniso_spec_rgb = mix(albedo, vec3<f32>(1.0), 0.50) * metal_lobe + hair_tint * hair_lobe * sector_lit;
    }

    // Wet eye cornea clearcoat + crisp twin catchlights on mirror-smooth eyes (`eff_rough < 0.13`),
    // PLUS automotive candy-lacquer / metallic-enamel clearcoat on glossy metallic armor
    // (Heavy Metal forged crimson/chrome gauntlets, Vortex metallic emerald carapace, Razoff rifle, etc.).
    let coat_scale = select(0.65, 0.55 * smoothstep(0.16, 0.09, eff_rough), installed_albedo_mode);
    let eye_wet = select(0.0, smoothstep(0.12, 0.07, eff_rough) * (1.0 - smoothstep(0.02, 0.08, metallic)), installed_albedo_mode);
    let eye_catchlight = (pow(max(dot(n, h_key), 0.0), 360.0) * 0.72 * world_sh + pow(max(dot(n, h_fill), 0.0), 220.0) * 0.36) * eye_wet;
    let armor_coat_w = select(0.0, smoothstep(0.38, 0.62, metallic) * (1.0 - smoothstep(0.18, 0.32, eff_rough)), installed_albedo_mode);
    let armor_clearcoat = (pow(max(dot(n, h_key), 0.0), 128.0) * 0.52 * world_sh
        + pow(max(dot(n, h_fill), 0.0), 84.0) * 0.28) * armor_coat_w;
    let clearcoat = (1.0 - metallic) * pow(max(dot(n, h_key), 0.0), 96.0) * (coat_scale * gloss * gloss) * spec_scale * world_sh
        + eye_catchlight + armor_clearcoat;

    let spec_tint = mix(vec3<f32>(1.0, 0.99, 0.97), mix(albedo, vec3<f32>(1.0), 0.50), metallic);
    var direct_spec = (spec_tint * (spec_key + spec_fill) + aniso_spec_rgb + vec3<f32>(clearcoat)) * spec_aa * spec_cavity
        + dl.specular * (0.65 + 0.85 * gloss) * spec_scale * hero_spec_cap * spec_cavity * mix(vec3<f32>(1.0), albedo, metallic * 0.6);
    if (armor_coat_w > 0.005) {
        // Grazing automotive clearcoat sky Fresnel glint on lacquered metallic armor
        let coat_fresnel = 0.04 + 0.96 * (om * om * om * om * om);
        direct_spec += env_sharp * (coat_fresnel * 0.38 * armor_coat_w * spec_cavity) * env_lit_scale;
    }

    // Subtle pearlescent thin-film iridescence + wet calcified clearcoat glint on organic
    // chitin shells, crab carapaces, fish scales & ice crystals (`metallic` in `0.05..0.15`).
    if (installed_albedo_mode && metallic > 0.045 && metallic < 0.16 && eff_rough < 0.50) {
        let chitin_w = smoothstep(0.045, 0.075, metallic) * (1.0 - smoothstep(0.115, 0.16, metallic)) * (1.0 - smoothstep(0.36, 0.50, eff_rough));
        let opd = 410.0 + 235.0 * ndv + 75.0 * sin(in.uv0.x * 16.0 + in.uv0.y * 12.0);
        let irid = bubble_irid_refl(opd);
        let wet_shell_w = chitin_w * (1.0 - smoothstep(0.24, 0.38, eff_rough));
        let wet_coat = (pow(max(dot(n, h_key), 0.0), 190.0) * 0.68 * world_sh
            + pow(max(dot(n, h_fill), 0.0), 120.0) * 0.32) * wet_shell_w;
        direct_spec += (irid * sector_lit * (pow(om, 1.85) * 0.38 * chitin_w)
            + vec3<f32>(1.0, 0.96, 0.92) * wet_coat) * spec_cavity;
    }

    // Subtle grazing rim scaled cleanly by room luminance & gloss so matte skin stays organic in dim rooms!
    let rim_cap = select(1.0, mix(0.26, 1.0, metallic), installed_albedo_mode);
    let rim_col = select(max(sky_base, vec3<f32>(0.30, 0.40, 0.58)), mix(sky_base, sector_lit, 0.58) * clamp(dot(sector_lit, vec3<f32>(0.333)), 0.24, 1.15), installed_albedo_mode);
    let rim = rim_col * (pow(om, 3.2) * (0.05 + 0.24 * gloss * gloss) * rim_cap);

    // Underwater caustics when flying near/under water.
    var caustics = vec3<f32>(0.0);
    if (camera.time.w > 0.5) {
        caustics = underwater_caustics(in.world, n_geo, dist_eye) * world_sh;
    }

    // Blazing HDR self-emissive afterburner cores & cyan optical seeker/vent accents (unaffected by shadow!),
    // plus warm HDR bloom on glowing Hoodlum eyes, arcane runes, and fairy bioluminescence in installed-albedo mode.
    let eff_emissive_boost = select(emissive_boost, 2.25, installed_albedo_mode);
    let emissive = albedo * (emissive_mask * emissive_mask * eff_emissive_boost);

    var rgb = diffuse + metal_core + sss_contrib + snow_fx + cloth_sheen + ibl_spec + direct_spec + rim + albedo * caustics * 0.65 + emissive;
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    rgb = mix(rgb, fog_rgb, fog * (1.0 - clamp(emissive_mask * 0.75, 0.0, 0.75)));
    let char_refl = select(
        0.0,
        clamp((1.0 - eff_rough) * (1.0 - eff_rough) * (0.28 + 0.72 * metallic), 0.0, 0.94),
        eff_rough < 0.44 || metallic > 0.35,
    );
    let char_mat = vec4<f32>(char_refl, metallic, eff_rough, 1.0);
    if (installed_albedo_mode) {
        let out_alpha = clamp(t0.a * in.color.a, 0.0, 1.0);
        if (material.params.z == 2u) {
            return FragOut(vec4<f32>(rgb * out_alpha, out_alpha), char_mat);
        }
        return FragOut(vec4<f32>(rgb, out_alpha), char_mat);
    }
    return FragOut(vec4<f32>(rgb, 1.0), char_mat);
}

// Mode 10 (`ModernLook::PbrInsectWing`): translucent ladybug / dragonfly / fairy chitin wings
// rendered via premultiplied `Blend::Alpha`. Supports both 2-layer baked PBR wing atlases
// (Murfy, André, Black Lum, Tribelle) and 1-layer classic 2003 wing cards (`ludi_wing.gf`,
// `lumgen_wing_adnzw.gf`), combining translucent tinted membranes, denser sculpted chitin veins,
// warm backlit sunlight transmission, and delicate thin-film grazing iridescence.
fn shade_pbr_insect_wing(
    in: VertexOut,
    t0: vec4<f32>,
    t1: vec4<f32>,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    dx: vec3<f32>,
    dy: vec3<f32>,
    duvx_raw: vec2<f32>,
    duvy_raw: vec2<f32>,
) -> vec4<f32> {
    let base_opacity = clamp(material.water.x, 0.12, 0.85);
    let vein_opacity = clamp(material.water.y, 0.0, 0.75);
    let irid_strength = clamp(material.water.z, 0.0, 1.5);
    let has_pbr = material.water.w > 0.5;
    let normal_strength = clamp(material.water2.z, 0.0, 2.0);

    var albedo = t0.rgb;
    var n = n_geo;
    var roughness = 0.22;
    var vein_relief = 0.0;
    var wing_mask = 1.0;

    if (has_pbr) {
        // Reconstruct scale-invariant tangent-space basis for sculpted wing veins & leading spars.
        let dp1 = (dx - n_geo * dot(dx, n_geo)) * 1024.0;
        let dp2 = (dy - n_geo * dot(dy, n_geo)) * 1024.0;
        let du1 = duvx_raw * 1024.0;
        let du2 = duvy_raw * 1024.0;
        let det_uv = du1.x * du2.y - du1.y * du2.x;
        let det_sign = select(1.0, -1.0, det_uv < 0.0);
        let raw_t = (dp1 * du2.y - dp2 * du1.y) * det_sign;
        let raw_b = (dp2 * du1.x - dp1 * du2.x) * det_sign;
        let t_len2 = dot(raw_t, raw_t);
        let b_len2 = dot(raw_b, raw_b);
        let uv_valid = select(0.0, 1.0, abs(det_uv) > 1e-8 && t_len2 > 1e-10 && b_len2 > 1e-10);
        let t_uv = raw_t * inverseSqrt(max(t_len2, 1e-16));
        let b_uv = raw_b * inverseSqrt(max(b_len2, 1e-16));

        let raw_nm = t1.rg * 2.0 - vec2<f32>(1.0);
        let nm_xy = raw_nm * (normal_strength * uv_valid);
        let nm_z = sqrt(max(1.0 - dot(nm_xy, nm_xy), 0.08));
        n = normalize(t_uv * nm_xy.x + b_uv * nm_xy.y + n_geo * nm_z);
        if (dot(n, view) < 0.04) {
            n = normalize(mix(n_geo, n, 0.45));
        }
        roughness = clamp(t1.a, 0.14, 0.56);
        let luma = dot(albedo, vec3<f32>(0.299, 0.587, 0.114));
        let dark_rib = smoothstep(0.46, 0.14, luma) * 0.48;
        vein_relief = clamp(max(length(raw_nm) * 2.10, dark_rib), 0.0, 1.0);
    } else {
        // Original 2003 single-layer wing cards (`ludi_wing.gf`, `lumgen_wing_adnzw.gf`):
        // black exterior around the oval wing silhouette keys cleanly to zero alpha,
        // enriched with delicate procedural fairy-gossamer vein shimmer & iridescence!
        let peak = max(t0.r, max(t0.g, t0.b));
        wing_mask = t0.a * smoothstep(0.03, 0.15, peak);
        albedo = clamp(t0.rgb * 1.62, vec3<f32>(0.0), vec3<f32>(1.0));
        let gossamer = 0.5 + 0.5 * sin(in.uv0.x * 38.0 + sin(in.uv0.y * 22.0) * 1.4);
        vein_relief = clamp(smoothstep(0.16, 0.48, peak) + pow(gossamer, 5.0) * 0.24, 0.0, 1.0);
        roughness = 0.15;
    }

    let ndv = clamp(abs(dot(n, view)), 0.0, 1.0);
    let om = 1.0 - ndv;
    let fresnel_rim = pow(om, 2.15);
    let schlick = 0.05 + 0.95 * pow(om, 4.2);

    // Ladybug-wing optical thickness: delicate see-through membrane cells + denser chitin veins + grazing Fresnel edge.
    let raw_alpha = clamp(base_opacity + vein_opacity * vein_relief + fresnel_rim * 0.34, 0.18, 0.93);
    let alpha = raw_alpha * wing_mask;

    // Subtle pearlescent thin-film ladybug/dragonfly chitin iridescence (shifts softly with view angle & camber).
    let opd = 380.0 + 245.0 * ndv + 90.0 * sin(in.uv0.x * 14.0 + in.uv0.y * 11.0 + dot(in.world, vec3<f32>(1.2, 1.6, 1.0)));
    let irid = bubble_irid_refl(opd);

    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    var tdl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    let gloss = 1.0 - roughness;
    if (has_lights) {
        dl = dynamic_light(in.world, n, view, gloss, in.clip.xy);
    }
    tdl = transient_dynamic_light(in.world, n, view, max(gloss, 0.45));
    dl.specular += tdl.specular;

    let sector_lit = max(in.color.rgb, vec3<f32>(0.34))
        + select(vec3<f32>(0.0), dl.diffuse * 0.40, has_lights)
        + tdl.diffuse * 0.72;
    let sun_len = length(shadow.sun.xyz);
    let key_dir = select(normalize(vec3<f32>(0.30, -0.22, 0.92)), normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && sun_len > 0.1);
    let ndl_key = clamp((abs(dot(n, key_dir)) + 0.18) / 1.18, 0.0, 1.0);

    let cam_r_raw = vec3<f32>(camera.view_proj[0].x, camera.view_proj[1].x, camera.view_proj[2].x);
    let cam_u_raw = vec3<f32>(camera.view_proj[0].y, camera.view_proj[1].y, camera.view_proj[2].y);
    let cam_r = cam_r_raw * inverseSqrt(max(dot(cam_r_raw, cam_r_raw), 1e-12));
    let cam_u = cam_u_raw * inverseSqrt(max(dot(cam_u_raw, cam_u_raw), 1e-12));
    let fill_dir = normalize(view + cam_u * 0.56 + cam_r * 0.38);
    let ndl_fill = clamp((abs(dot(n, fill_dir)) + 0.14) / 1.14, 0.0, 1.0);

    // Diffuse membrane pigment + warm backlit sunlight transmission through the translucent cells.
    let membrane_diffuse = albedo * sector_lit * (0.40 + 0.46 * ndl_key + 0.28 * ndl_fill);
    let back_key = pow(clamp(dot(view, -key_dir + n * 0.35), 0.0, 1.0), 2.2);
    let back_fill = pow(clamp(dot(view, -fill_dir + n * 0.30), 0.0, 1.0), 2.0);
    let membrane_clear = 1.0 - vein_relief * 0.52;
    let backlit = albedo * vec3<f32>(1.18, 1.13, 1.00) * sector_lit * (0.26 + 0.58 * back_key + 0.26 * back_fill) * membrane_clear;

    // Crisp chitin specular glints + subtle pearlescent iridescent reflection layered additively over transparent membrane.
    let sky_base = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.26, 0.32, 0.44));
    let refl_dir = reflect(-view, n);
    let env_refl = pbr_studio_env(refl_dir, sky_base);
    let irid_eff = select(irid_strength, min(irid_strength * 1.42, 1.45), !has_pbr);
    let irid_tint = mix(vec3<f32>(1.0), irid * 1.28, clamp(irid_eff * 0.72, 0.0, 0.90));
    let ibl_sheen = env_refl * irid_tint * (schlick * (0.34 + 0.44 * gloss));

    let h_key = normalize(key_dir + view);
    let h_fill = normalize(fill_dir + view);
    let spec_exp = mix(28.0, 165.0, gloss * gloss);
    let spec_key = pow(max(abs(dot(n, h_key)), 0.0), spec_exp) * (0.48 + 0.95 * gloss);
    let spec_fill = pow(max(abs(dot(n, h_fill)), 0.0), spec_exp * 0.65) * (0.26 + 0.52 * gloss);
    let direct_spec = mix(vec3<f32>(1.0, 0.99, 0.97), irid, clamp(irid_eff * 0.45, 0.0, 0.58)) * (spec_key + spec_fill)
        + dl.specular * (0.55 + 0.65 * gloss);
    let rim_irid = mix(sky_base * 0.95, irid * 1.22, clamp(irid_eff * 0.68, 0.0, 0.88)) * (fresnel_rim * select(0.28, 0.44, !has_pbr));

    // Subtle soft sparkle on Tribelle's golden spots if `has_pbr` carries emissive in `t0.a`.
    let spot_glow = select(vec3<f32>(0.0), albedo * (t0.a * t0.a * 0.65), has_pbr);

    let premul_rgb = (membrane_diffuse + backlit) * alpha + (ibl_sheen + direct_spec + rim_irid + spot_glow) * wing_mask;
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    return vec4<f32>(mix(premul_rgb, fog_rgb * alpha, fog), alpha);
}

// Mode 12 (`ModernLook::Displacement`): True Physical Heightfield Steep Parallax Occlusion
// Mapping (POM) + Baked DirectX Tangent-Space Normals + Per-Texel Wood-vs-Glass PBR Roughness.
// - ZERO extra geometry: all 3D crate recess depth, beveled inner frame walls, floating diagonal
//   brace planks, and deep recessed glossy purple plum-juice glass jugs come purely from raymarching
//   the baked physical height map (`tex1.b`).
// - Top-plane pinned (`height = 1.0` -> `Δuv = 0`): outer wooden perimeter frame stays locked dead-still
//   to 3D box corners with ZERO edge tearing, and overlaid decals (`fac_stickers.gf`) never clip/sink.
// - Exact signed-determinant metric tangent Jacobian handles normal, 90°-rotated, stretched, and
//   mirrored UVs (`det_uv < 0`) with zero sideways sliding or inverted normals.
fn shade_physical_displacement(
    in: VertexOut,
    n_geo: vec3<f32>,
    view: vec3<f32>,
    dist_eye: f32,
    dx: vec3<f32>,
    dy: vec3<f32>,
    duvx_raw: vec2<f32>,
    duvy_raw: vec2<f32>,
    duvx: vec2<f32>,
    duvy: vec2<f32>,
    n_edge: f32,
    modern: bool,
    in_reflection_pass: bool,
) -> FragOut {
    let disp_depth = clamp(material.water.x, 0.01, 0.14);
    let normal_strength = clamp(material.water.y, 0.0, 2.0);
    let self_shadow_str = clamp(material.water.z, 0.0, 1.0);
    let key_dir = normalize(vec3<f32>(0.26, 0.22, 0.94));

    // Exact signed-determinant metric tangent basis (100% invariant across mirrored & stretched UVs).
    let det_uv = duvx_raw.x * duvy_raw.y - duvx_raw.y * duvy_raw.x;
    var basis_ok = abs(det_uv) > 1e-8;
    var t_uv = vec3<f32>(1.0, 0.0, 0.0);
    var b_uv = vec3<f32>(0.0, 1.0, 0.0);
    var grad_u = vec3<f32>(0.0);
    var grad_v = vec3<f32>(0.0);
    if (basis_ok) {
        let inv_det = 1.0 / det_uv;
        let t_raw = (dx * duvy_raw.y - dy * duvx_raw.y) * inv_det;
        let b_raw = (dy * duvx_raw.x - dx * duvy_raw.x) * inv_det;
        let t_ortho = t_raw - n_geo * dot(t_raw, n_geo);
        let b_ortho = b_raw - n_geo * dot(b_raw, n_geo);
        let g00 = dot(t_ortho, t_ortho);
        let g01 = dot(t_ortho, b_ortho);
        let g11 = dot(b_ortho, b_ortho);
        let gdet = g00 * g11 - g01 * g01;
        if (g00 > 1e-5 && g11 > 1e-5 && gdet > max(g00 * g11 * 0.02, 1e-7)) {
            let inv_gdet = 1.0 / gdet;
            grad_u = (t_ortho * g11 - b_ortho * g01) * inv_gdet;
            grad_v = (b_ortho * g00 - t_ortho * g01) * inv_gdet;
            let gu_len = length(grad_u);
            let gv_len = length(grad_v);
            if (gu_len > 3.5) {
                grad_u *= 3.5 / gu_len;
            }
            if (gv_len > 3.5) {
                grad_v *= 3.5 / gv_len;
            }
            t_uv = t_ortho * inverseSqrt(g00);
            let b_gs = b_ortho - t_uv * dot(b_ortho, t_uv);
            let b_gs2 = dot(b_gs, b_gs);
            b_uv = select(b_ortho * inverseSqrt(g11), b_gs * inverseSqrt(b_gs2), b_gs2 > 1e-8);
        } else {
            basis_ok = false;
        }
    }

    let world_fp = max(length(dx), length(dy));
    let fp_aa = 1.0 - smoothstep(0.08, 0.34, world_fp);
    let normal_fade = (1.0 - smoothstep(55.0, 95.0, dist_eye)) * fp_aa;
    let dist_fade = (1.0 - smoothstep(38.0, 68.0, dist_eye)) * fp_aa;
    let ndv_geo = clamp(dot(view, n_geo), 0.0, 1.0);
    // Smooth grazing-angle taper eliminates floor grazing stepping while keeping 100% deep
    // parallax across all wall & oblique viewing angles (>= 30 deg).
    let angle_fade = smoothstep(0.22, 0.50, ndv_geo);
    let crease_fade = 1.0 - smoothstep(0.14, 0.36, n_edge);
    let pom_fade = select(0.0, dist_fade * angle_fade * crease_fade, basis_ok);

    let tex_sz = max(vec2<f32>(textureDimensions(tex1)), vec2<f32>(1.0));
    let tx_dx = duvx * tex_sz;
    let tx_dy = duvy * tex_sz;
    let pom_lod = max(0.5 * log2(max(max(dot(tx_dx, tx_dx), dot(tx_dy, tx_dy)), 1.0)), 0.0);

    var uv_pom = in.uv0;
    var h_hit = textureSampleLevel(tex1, samp1, in.uv0, pom_lod).b;

    // Top-plane pinned Steep POM raymarch: early-outs immediately on the flush outer wooden frame
    // (`h >= 0.985`), and marches deeply inward across slats and packed purple plum-juice jugs!
    if (pom_fade > 0.01 && h_hit < 0.985) {
        let gu_len = max(length(grad_u), 1e-4);
        let gv_len = max(length(grad_v), 1e-4);
        let face_scale = 1.0 / max(sqrt(gu_len * gv_len), 0.06);
        let world_depth = disp_depth * face_scale * pom_fade;
        let vz = max(ndv_geo, 0.42);
        var total_shift = vec2<f32>(dot(view, grad_u), dot(view, grad_v)) * (world_depth / vz);
        let max_uv_shift = min(disp_depth * 1.55, 0.106) * pom_fade;
        let shift_len = length(total_shift);
        if (shift_len > max_uv_shift && shift_len > 1e-6) {
            total_shift *= max_uv_shift / shift_len;
        }

        let steps_f = mix(20.0, 10.0, smoothstep(0.36, 0.88, ndv_geo)) * mix(0.65, 1.0, dist_fade);
        let steps = clamp(u32(round(steps_f)), 8u, 20u);
        let layer_step = 1.0 / f32(steps);
        let delta_uv = total_shift * layer_step;

        var cur_uv = in.uv0;
        var cur_layer = 1.0;
        var cur_h = h_hit;
        var prev_uv = cur_uv;
        var prev_layer = cur_layer;
        var prev_h = cur_h;
        var hit = false;

        for (var i = 0u; i < 20u; i = i + 1u) {
            if (i >= steps) {
                break;
            }
            prev_uv = cur_uv;
            prev_layer = cur_layer;
            prev_h = cur_h;
            cur_uv -= delta_uv;
            cur_layer -= layer_step;
            cur_h = textureSampleLevel(tex1, samp1, cur_uv, pom_lod).b;
            if (cur_h >= cur_layer) {
                hit = true;
                break;
            }
        }

        if (hit) {
            // 4-step binary search refinement (up to 320 effective depth layers) + secant finish.
            var lo_uv = prev_uv;
            var hi_uv = cur_uv;
            var lo_layer = prev_layer;
            var hi_layer = cur_layer;
            var lo_h = prev_h;
            var hi_h = cur_h;
            for (var b = 0u; b < 4u; b = b + 1u) {
                let mid_uv = 0.5 * (lo_uv + hi_uv);
                let mid_layer = 0.5 * (lo_layer + hi_layer);
                let mid_h = textureSampleLevel(tex1, samp1, mid_uv, pom_lod).b;
                if (mid_h >= mid_layer) {
                    hi_uv = mid_uv;
                    hi_layer = mid_layer;
                    hi_h = mid_h;
                } else {
                    lo_uv = mid_uv;
                    lo_layer = mid_layer;
                    lo_h = mid_h;
                }
            }
            let after = max(hi_h - hi_layer, 0.0);
            let before = max(lo_layer - lo_h, 0.0);
            let w = after / max(after + before, 1e-5);
            uv_pom = mix(hi_uv, lo_uv, w);
            h_hit = mix(hi_h, lo_h, w);
        } else {
            uv_pom = cur_uv;
            h_hit = cur_h;
        }
    }

    // 4-step soft heightfield parallax self-shadowing (frame lip & diagonal brace cast crisp shadows
    // onto the recessed vertical slats and glossy purple glass jugs behind them).
    var pom_shadow = 1.0;
    if (pom_fade > 0.01 && self_shadow_str > 0.01 && h_hit < 0.94) {
        let sun_l = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
        let overhead_front = normalize(n_geo * 0.62 + vec3<f32>(0.24, -0.18, 0.74));
        let l_sh = normalize(mix(overhead_front, sun_l, smoothstep(0.05, 0.45, dot(n_geo, sun_l)) * 0.60));
        let l_nd = max(dot(l_sh, n_geo), 0.36);
        let gu_len_s = max(length(grad_u), 1e-4);
        let gv_len_s = max(length(grad_v), 1e-4);
        let face_scale_s = 1.0 / max(sqrt(gu_len_s * gv_len_s), 0.06);
        let world_depth_s = disp_depth * face_scale_s;
        var l_shift = vec2<f32>(dot(l_sh, grad_u), dot(l_sh, grad_v)) * (world_depth_s / l_nd);
        let l_max = min(disp_depth * 1.40, 0.098);
        let l_len = length(l_shift);
        if (l_len > l_max && l_len > 1e-6) {
            l_shift *= l_max / l_len;
        }
        let sh_lod = pom_lod + 0.35;
        let remaining_h = max(1.0 - h_hit, 0.02);
        let fracs = array<f32, 4>(0.16, 0.38, 0.64, 0.92);
        var max_occ = 0.0;
        for (var s = 0u; s < 4u; s = s + 1u) {
            let frac = fracs[s];
            let ray_h = h_hit + remaining_h * frac;
            let sample_h = textureSampleLevel(tex1, samp1, uv_pom + l_shift * (remaining_h * frac), sh_lod).b;
            let diff = sample_h - ray_h;
            if (diff > 0.0) {
                max_occ = max(max_occ, diff * (1.85 - 0.80 * frac));
            }
        }
        pom_shadow = 1.0 - clamp(max_occ * 2.05, 0.0, 0.64) * self_shadow_str * pom_fade;
    }

    // Anisotropic-filtered final albedo & baked normal/height/roughness at raymarched `uv_pom`.
    let t0_pom = textureSampleGrad(tex0, samp0, uv_pom, duvx, duvy);
    let t1_pom = textureSampleGrad(tex1, samp1, uv_pom, duvx, duvy);
    let raw_albedo = t0_pom.rgb;
    let raw_rough = clamp(t1_pom.a, 0.10, 0.95);
    let glass_mask = smoothstep(0.36, 0.20, raw_rough);
    let nail_mask = smoothstep(0.62, 0.44, raw_rough) * (1.0 - glass_mask);

    // Physical cavity chiaroscuro + authentic deep royal-plum blown glass richness:
    // - Flush outer perimeter frame (`h ~ 1.0`) gets full exterior light (`1.00`)
    // - Diagonal brace (`h ~ 0.82`) & recessed vertical slats (`h ~ 0.72`) step subtly darker (`0.93 -> 0.84`)
    // - Deep interior wicker & dark crate cavity (`h < 0.55`) sit naturally shadowed (`0.34..0.64`)
    // - Purple plum-juice glass bottles deepen into rich royal-eggplant blown glass so bright glossy
    //   specular highlights & Fresnel clearcoat pop dramatically out of the moody crate interior!
    let cavity_ao = mix(0.32, 1.00, smoothstep(0.06, 0.94, h_hit));
    let deep_glass = pow(max(raw_albedo, vec3<f32>(0.005)), vec3<f32>(1.50)) * vec3<f32>(0.68, 0.50, 0.76);
    let albedo = mix(raw_albedo, deep_glass, glass_mask);

    // Unpack DirectX tangent-space normal (`R = POS_X`, `G = NEG_Y` -> `+t_uv`, `+b_uv`).
    let nm_xy = (t1_pom.rg * 2.0 - vec2<f32>(1.0)) * (normal_strength * normal_fade * select(0.0, 1.0, basis_ok));
    let nm_z = sqrt(max(1.0 - dot(nm_xy, nm_xy), 0.12));
    var n = normalize(t_uv * nm_xy.x + b_uv * nm_xy.y + n_geo * nm_z);
    if (dot(n, view) < 0.05) {
        n = normalize(mix(n_geo, n, 0.45));
    }

    // Toksvig specular AA (computed in uniform control flow across the displacement draw).
    let dn_x = dpdx(n);
    let dn_y = dpdy(n);
    let n_var = clamp(dot(dn_x, dn_x) + dot(dn_y, dn_y), 0.0, 1.0);
    let eff_rough = clamp(sqrt(raw_rough * raw_rough + n_var * 0.24), 0.10, 0.96);
    let spec_aa = 1.0 / (1.0 + n_var * 4.5);
    let gloss = 1.0 - eff_rough;

    // Full lighting integration matching static opaque surfaces (dynamic point lights,
    // transient blasts, RT-GI lighting replacement, character/world sun shadows, fog).
    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    var tdl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    let light_gloss = clamp(0.10 + glass_mask * 0.82 + nail_mask * 0.34, 0.08, 0.94);
    if (has_lights) {
        dl = dynamic_light(in.world, n, view, light_gloss, in.clip.xy);
    }
    tdl = transient_dynamic_light(in.world, n, view, max(light_gloss, 0.22));
    dl.specular += tdl.specular;

    let baked = in.color.rgb;
    let baked_luma_in = dot(baked, vec3<f32>(0.299, 0.587, 0.114));
    let baked_peak_in = max(baked.r, max(baked.g, baked.b));
    let pitch_black_gate = smoothstep(0.004, 0.055, baked_peak_in);
    let rt_gi_replace = modern && !in_reflection_pass && point_shadows.slots[0].z > 0.5;
    let rt_dist_w = 1.0 - smoothstep(75.0, 125.0, dist_eye);
    let room = 1.0 - 0.65 * clamp(baked_luma_in, 0.0, 1.0);
    let baked_sh = 1.0 - 0.54 * dl.shadow_occl;
    let std_base = select(
        baked,
        max(baked * (light_grid.look.y * baked_sh) + dl.diffuse * (mix(room, 1.0, 0.35 * (1.0 - dl.shadow_occl)) * pitch_black_gate), vec3<f32>(0.0)),
        has_lights,
    ) + tdl.diffuse * pitch_black_gate;

    var vertex_lit = std_base;
    if (rt_gi_replace && rt_dist_w > 0.005) {
        let art_tint = mix(vec3<f32>(1.0), baked / max(baked_peak_in, 0.08), 0.76);
        let sun_l = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
        let sky_luma = dot(camera.background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let outdoor_sun = smoothstep(0.08, 0.30, sky_luma);
        let ndl_sun = max(dot(n, sun_l), 0.0);
        let baked_sun_mask = smoothstep(0.28, 0.88, baked_peak_in);
        let dl_scale = mix(0.88, 0.60, outdoor_sun);
        let dl_rt = select(vec3<f32>(0.0), dl.diffuse * dl_scale, has_lights);
        let unsh_peak_rt = select(0.0, dl.unshadowed_peak * dl_scale, has_lights);
        let direct_sun = vec3<f32>(0.98, 0.92, 0.80) * (ndl_sun * outdoor_sun * baked_sun_mask * 0.54 * (1.0 - clamp(unsh_peak_rt * 0.45, 0.0, 0.40)));
        let hotspot = baked * (smoothstep(0.68, 1.25, baked_peak_in) * mix(0.42, 0.20, outdoor_sun) * (1.0 - clamp(unsh_peak_rt * 0.90, 0.0, 0.82)) * (1.0 - 0.65 * dl.shadow_occl));
        let ambient_floor = mix(
            mix(0.18, 0.40, smoothstep(0.08, 0.72, baked_peak_in)),
            mix(0.18, 0.28, smoothstep(0.08, 0.72, baked_peak_in)),
            outdoor_sun,
        ) * (1.0 - 0.48 * dl.shadow_occl) * pitch_black_gate;
        let rt_raw = art_tint * (ambient_floor + direct_sun * pitch_black_gate) + hotspot + dl_rt * pitch_black_gate + tdl.diffuse * (0.95 * pitch_black_gate);
        let rt_base = rt_raw / (vec3<f32>(1.0) + max(rt_raw - vec3<f32>(0.88), vec3<f32>(0.0)) * 0.75);
        vertex_lit = mix(std_base, rt_base, rt_dist_w);
    }

    let dl_luma = dot(dl.diffuse, vec3<f32>(0.299, 0.587, 0.114));
    let char_sh = shadow_light(in.world, n_geo, dl_luma);
    let world_sh = world_shadow_light(in.world, n_geo, baked_luma_in, dl_luma, false);
    let shadow_vis = min(char_sh, world_sh);

    // Tactile directional relief from baked tangent normals (sculpts beveled frame edges,
    // wood grain grooves, woven wicker strands, and curved bottle shoulders cleanly!).
    let sun_key = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
    let cam_r_raw = vec3<f32>(camera.view_proj[0].x, camera.view_proj[1].x, camera.view_proj[2].x);
    let cam_u_raw = vec3<f32>(camera.view_proj[0].y, camera.view_proj[1].y, camera.view_proj[2].y);
    let cam_r = cam_r_raw * inverseSqrt(max(dot(cam_r_raw, cam_r_raw), 1e-12));
    let cam_u = cam_u_raw * inverseSqrt(max(dot(cam_u_raw, cam_u_raw), 1e-12));
    let fill_dir = normalize(view + cam_u * 0.52 + cam_r * 0.34);
    let relief_key = dot(n - n_geo, sun_key) * 0.38 + dot(n - n_geo, fill_dir) * 0.24;
    let relief_scale = clamp(1.0 + relief_key, 0.66, 1.36);

    // Crisp wood-vs-glass PBR specular & Fresnel separation:
    // - Matte timber / cork / wicker (`roughness 0.72..0.88`) stays authentically matte rough wood
    // - Glossy purple plum-juice glass jugs (`roughness 0.12..0.22`) flash with crisp specular highlights,
    //   Fresnel clearcoat reflections, and rich internal violet-plum sheen!
    let ndv = clamp(dot(n, view), 0.0, 1.0);
    let om = 1.0 - ndv;
    let fres5 = om * om * om * om * om;
    let h_key = normalize(sun_key + view);
    let h_fill = normalize(fill_dir + view);
    let spec_exp = mix(20.0, 150.0, gloss * gloss);
    let lit_scale = clamp(dot(vertex_lit, vec3<f32>(0.299, 0.587, 0.114)) + 0.15, 0.15, 1.35) * pitch_black_gate;

    let glass_spec_key = pow(max(dot(n, h_key), 0.0), spec_exp) * (1.45 * glass_mask * shadow_vis);
    let glass_spec_fill = pow(max(dot(n, h_fill), 0.0), spec_exp * 0.65) * (0.78 * glass_mask);
    let nail_spec = (pow(max(dot(n, h_key), 0.0), 34.0) * 0.30 * shadow_vis + pow(max(dot(n, h_fill), 0.0), 24.0) * 0.16) * nail_mask;
    let wood_micro_spec = pow(max(dot(n, h_key), 0.0), 14.0) * 0.030 * (1.0 - glass_mask) * shadow_vis;

    // Glass Fresnel environment reflection (modulated by room lighting & parallax shadow!)
    let sky_tint = max(mix(camera.background.rgb, camera.fog_color.rgb, camera.fog_color.a * 0.5), vec3<f32>(0.22, 0.28, 0.40));
    let refl_dir = reflect(-view, n);
    let env_glass = pbr_studio_env(refl_dir, sky_tint);
    let glass_fresnel = (0.048 + 0.952 * fres5) * glass_mask;
    let glass_ibl = env_glass * glass_fresnel * clamp(vertex_lit * 1.15 + vec3<f32>(0.08), vec3<f32>(0.06), vec3<f32>(1.25)) * (0.64 * pom_shadow);
    // Subtle internal plum-juice violet caustic/rim glow inside thick curved bottle shoulders
    let plum_rim = vec3<f32>(0.58, 0.20, 0.88) * albedo * (pow(om, 2.0) * 0.48 * glass_mask * lit_scale * pom_shadow);

    let spec_tint = mix(vec3<f32>(1.0, 0.96, 0.92), vec3<f32>(0.94, 0.82, 1.0), glass_mask);
    let direct_spec = (spec_tint * (glass_spec_key + glass_spec_fill) + vec3<f32>(nail_spec + wood_micro_spec))
        * (spec_aa * lit_scale * pom_shadow)
        + dl.specular * (shadow_vis * spec_aa * pom_shadow * pitch_black_gate * mix(0.18, 1.55, glass_mask));

    let depth_ao = mix(cavity_ao, 0.55 + 0.45 * cavity_ao, glass_mask);
    var lit_rgb = albedo * vertex_lit * (shadow_vis * pom_shadow * depth_ao * relief_scale) + plum_rim + glass_ibl + direct_spec;
    let fog = fog_amount(in.world, dist_eye);
    let fog_rgb = fog_tint(dist_eye);
    lit_rgb = mix(lit_rgb, fog_rgb, fog);

    let gbuf_refl = clamp(glass_mask * (0.50 + 0.34 * gloss) * pom_shadow, 0.0, 0.86);
    let gbuf_mat = vec4<f32>(gbuf_refl, nail_mask * 0.30, eff_rough, 1.0);
    return FragOut(vec4<f32>(lit_rgb, in.color.a), gbuf_mat);
}

fn shade_fragment(in: VertexOut) -> FragOut {
    let matte_mat = vec4<f32>(0.0, 0.0, 0.92, 1.0);
    // derivatives need every pixel of a quad: before anything is discarded
    let mip_bias = camera.eye.w;
    let grad_scale = exp2(mip_bias);
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);

    let mode_bits = u32(round(max(camera.time.y, 0.0)));
    let modern = (mode_bits & 1u) != 0u;
    let in_reflection_pass = (mode_bits & 2u) != 0u;
    let tex_detail = (mode_bits & 4u) != 0u;
    let env_deform = (mode_bits & 8u) != 0u;
    let is_character = (material.params.w & 1u) != 0u;
    let sphere0 = (material.params.w & 2u) != 0u;
    let sphere1 = (material.params.w & 4u) != 0u;
    let is_additive = material.params.z == 1u;
    let is_crystal_refl = material.params.z == 3u;
    let is_skybox = material.fog_color.a < -0.5;
    let is_cobweb = !is_additive && !is_crystal_refl && material.water2.x > 3.5 && material.water2.x < 4.5;
    let is_glitch_wall = modern && !is_character && !is_additive && !is_crystal_refl && material.water2.x > 1.5 && material.water2.x < 2.5;
    let is_arcane_dissolve = modern && !is_character && !is_additive && !is_crystal_refl && material.water2.x > 7.5 && material.water2.x < 8.5;
    let to_eye = camera.eye.xyz - in.world;
    let dist_eye = length(to_eye);
    let view = to_eye / max(dist_eye, 1e-4);
    let key_dir = normalize(vec3<f32>(0.26, 0.22, 0.94));

    // Smooth interpolated vertex normal when provided, falling back to the
    // geometric screen-derivative normal for meshes/billboards without normals.
    let vn_len = length(in.normal);
    var n_geo: vec3<f32>;
    if (vn_len > 1e-4) {
        n_geo = in.normal / vn_len;
        // Only flip true back-faces (double-sided foliage/cloth), not gently
        // grazing smooth normals near curved character silhouettes.
        if (dot(n_geo, view) < -0.25) {
            n_geo = -n_geo;
        }
    } else {
        n_geo = cross(dx, dy);
        let nlen = length(n_geo);
        n_geo = select(vec3<f32>(0.0, 0.0, 1.0), n_geo / max(nlen, 1e-12), nlen > 1e-9);
        if (dot(n_geo, view) < 0.0) {
            n_geo = -n_geo;
        }
    }

    // DirectX 8 camera-space normal sphere mapping (`Rayman3.exe` `0x47f8db`:
    // `uv_map == 4` sets `D3DTSS_TCI_CAMERASPACENORMAL` with `0.5 * N_cam + 0.5`).
    // Gives Classic 2003 gems, crowns, bubbles, and chrome trim their authentic
    // shiny reflections instead of sampling degenerate `(0, 0)` UVs.
    let cam_r_raw = vec3<f32>(camera.view_proj[0].x, camera.view_proj[1].x, camera.view_proj[2].x);
    let cam_u_raw = vec3<f32>(camera.view_proj[0].y, camera.view_proj[1].y, camera.view_proj[2].y);
    let cam_r = cam_r_raw * inverseSqrt(max(dot(cam_r_raw, cam_r_raw), 1e-12));
    let cam_u = cam_u_raw * inverseSqrt(max(dot(cam_u_raw, cam_u_raw), 1e-12));
    let sphere_uv = clamp(
        vec2<f32>(dot(n_geo, cam_r) * 0.5 + 0.5, 0.5 - dot(n_geo, cam_u) * 0.5),
        vec2<f32>(0.002),
        vec2<f32>(0.998),
    );
    var uv0_eff = select(in.uv0, sphere_uv, sphere0);
    // Exact UV repair for `YAM_Poing slot 2` (Bay #07 Thrown Vortex Tornado Fist):
    // Ubisoft left `YAM_Poing slot 2` mapped to an obsolete prototype layout that hits the red
    // gloves & top-right black void on the carapace and collapses all fingers onto a green pixel,
    // whereas Rayman's worn Vortex gauntlets (`slot 36`, `in.extra.y == 1.0`) match the final
    // `charact/rayhands_tornado.gf` layout. Remap strictly when `in.extra.y < 0.88`!
    if (modern && material.water2.x > 8.5 && material.water2.y <= 0.001 && material.water.x < -0.5 && material.water.w >= -0.1) {
        if (in.extra.y < 0.88) {
            let u_in = in.uv0.x;
            let v_in = in.uv0.y;
            let is_finger_uv = in.extra.y < 0.35
                && u_in > 0.452 && u_in < 0.478
                && v_in > 0.456 && v_in < 0.476;
            let is_chrome_bar = in.extra.y > 0.65;
            let is_rear_cap = abs(u_in - 0.5355) < 0.015 && abs(v_in - 0.038) < 0.015;
            let is_rear_check = !is_chrome_bar && v_in > 0.805;
            if (is_finger_uv) {
                // Supple pebbled crimson racing leather gloves (`[0.06..0.34, 0.06..0.32]`)
                uv0_eff = vec2<f32>(
                    clamp(0.20 + (u_in - 0.465) * 14.0, 0.06, 0.34),
                    clamp(0.18 + (v_in - 0.465) * 14.0, 0.06, 0.32),
                );
            } else if (is_chrome_bar) {
                // Underside brushed mirror-chrome trim bar & octagonal hub (`[0.272..0.442, 0.922..0.992]`)
                let tu = clamp((u_in - 0.728) / 0.258, 0.0, 1.0);
                let tv = clamp((v_in - 0.928) / 0.072, 0.0, 1.0);
                uv0_eff = vec2<f32>(mix(0.272, 0.442, tu), mix(0.922, 0.992, tv));
            } else if (is_rear_cap) {
                // Glossy dark-chrome turbine exhaust cap at rear tip
                uv0_eff = vec2<f32>(0.352, 0.878);
            } else if (is_rear_check) {
                // Gloss ceramic-enamel black-and-white checkered racing turbine collar (`[0.0..0.26, 0.835..0.992]`)
                let tile_u = fract(max(u_in - 0.17, 0.0) * 2.4) * 0.258;
                uv0_eff = vec2<f32>(clamp(tile_u, 0.004, 0.260), clamp(v_in, 0.835, 0.992));
            } else {
                // Metallic emerald carapace + glowing red/gold cyclone medallion centered cleanly on top-outer back!
                // Smooth monotonic C-infinity tanh curve keeps the medallion round with ZERO seams & ZERO black void!
                let x_th = clamp((u_in - 0.68) * 4.6, -6.0, 6.0);
                let e2x = exp(2.0 * x_th);
                let th = (e2x - 1.0) / (e2x + 1.0);
                let ru = clamp(0.242 + 0.162 * th, 0.025, 0.405);
                let rv = mix(0.456, 0.804, clamp(v_in / 0.818, 0.0, 1.0));
                uv0_eff = vec2<f32>(ru, rv);
            }
        }
    }
    let uv1_eff = select(select(in.uv1, sphere_uv, sphere1), uv0_eff, material.water2.x > 8.5);

    let duvx_raw = dpdx(uv0_eff);
    let duvy_raw = dpdy(uv0_eff);
    let du1x_raw = dpdx(uv1_eff);
    let du1y_raw = dpdy(uv1_eff);
    let duvx = duvx_raw * grad_scale;
    let duvy = duvy_raw * grad_scale;
    let n_edge = length(fwidth(in.normal));

    // Uniform fast-path dispatch for physical heightfield Steep POM displacement materials:
    // avoids wasting an un-raymarched `t0_raw` anisotropic texture fetch before `uv_pom` is known.
    if (tex_detail && !is_additive && !is_crystal_refl && material.water2.x > 11.5) {
        return shade_physical_displacement(in, n_geo, view, dist_eye, dx, dy, duvx_raw, duvy_raw, duvx, duvy, n_edge, modern, in_reflection_pass);
    }

    let t0_raw = textureSampleBias(tex0, samp0, uv0_eff, mip_bias);
    // Gate layer-1 texture fetch under uniform `material.params.x > 1u` (skips tex1 on ~85% of draws
    // and eliminates the duplicate moss-detection sample later in `shade_fragment`).
    var t1_raw = vec4<f32>(0.0);
    if (material.params.x > 1u) {
        t1_raw = textureSampleBias(tex1, samp1, uv1_eff, mip_bias);
    }
    let h0 = dot(t0_raw.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let dhx = dpdx(h0);
    let dhy = dpdy(h0);

    // Translucent `Blend::Crystal` soap bubbles and clear diamond glass rendered inside the
    // planar reflection pass (`params.z == 3`): preserve transparent rainbow iridescence
    // and Fresnel instead of solid blobs, while stained-glass windows (`water2.x == 1.0`)
    // fall through to solid opaque stained-glass shading so exterior void never bleeds through.
    if (modern && is_crystal_refl) {
        if (material.water2.x > 5.5) {
            return FragOut(vec4<f32>(0.0), matte_mat);
        }
        if (material.water2.x > 1.5 && material.water2.x < 2.5) {
            return FragOut(shade_bubble_reflection(in, n_geo, view, dist_eye), matte_mat);
        }
        if (material.water2.x > 4.5) {
            return FragOut(shade_glass_reflection(in, n_geo, view, dist_eye), matte_mat);
        }
    }

    // Modern procedural spectral & energy VFX shaders (`moor_60` ghost chamber, glowing
    // Teensie runes & magic portals, Rayman's arc-plasma power rings, and Wave 5 boss arena
    // arcane curtains, plasma bursts, electric arcs, energy cascades & neon tunnel ribbons).
    // Supports both `water2.x` (`5..16`, gated by `feat.modern_vfx`) and `materials.toml`
    // negative `water.y` sentinels (`-8..-16`) so upgrades work cleanly out-of-the-box.
    if (modern && is_additive) {
        if (material.water2.x > 4.5) {
            if (material.water2.x < 5.5) {
                return FragOut(shade_ghost_lights(in, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 6.5) {
                return FragOut(shade_ghost_arch(in, h0, n_geo, n_edge, view, dx, dy, dhx, dhy, duvx, duvy, dist_eye), matte_mat);
            }
            if (material.water2.x < 7.5) {
                return FragOut(shade_light_shaft(in, h0, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 8.5) {
                return FragOut(shade_spectral_runes(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
            }
            if (material.water2.x < 9.5) {
                return FragOut(shade_magic_portal_door(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
            }
            if (material.water2.x < 10.5) {
                return FragOut(shade_power_ring(in, t0_raw, n_geo, view, dist_eye, material.water2.y > 0.5), matte_mat);
            }
            if (material.water2.x < 11.5) {
                return FragOut(shade_volcanic_magma_vfx(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 12.5) {
                return FragOut(shade_energy_curtain(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 13.5) {
                return FragOut(shade_arcane_plasma(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 14.5) {
                return FragOut(shade_electric_arc(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 15.5) {
                return FragOut(shade_energy_cascade(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water2.x < 16.5) {
                return FragOut(shade_neon_ribbon(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
            }
            return FragOut(shade_power_ring(in, t0_raw, n_geo, view, dist_eye, material.water2.y > 0.5), matte_mat);
        }
        if (material.water.y < -7.5) {
            if (material.water.y > -8.5) {
                return FragOut(shade_spectral_runes(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
            }
            if (material.water.y > -9.5) {
                return FragOut(shade_magic_portal_door(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
            }
            if (material.water.y > -10.5) {
                return FragOut(shade_power_ring(in, t0_raw, n_geo, view, dist_eye, material.water.z > 0.5), matte_mat);
            }
            if (material.water.y > -12.5) {
                return FragOut(shade_energy_curtain(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water.y > -13.5) {
                return FragOut(shade_arcane_plasma(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water.y > -14.5) {
                return FragOut(shade_electric_arc(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            if (material.water.y > -15.5) {
                return FragOut(shade_energy_cascade(in, t0_raw, n_geo, view, dist_eye), matte_mat);
            }
            return FragOut(shade_neon_ribbon(in, t0_raw, n_geo, view, duvx, duvy, dist_eye), matte_mat);
        }
    }

    if (is_arcane_dissolve) {
        return FragOut(shade_arcane_dissolve(in, n_geo, view, dist_eye), matte_mat);
    }

    if (modern && !is_additive && !is_crystal_refl && material.water2.x > 10.5) {
        return shade_static_metal(in, t0_raw, n_geo, view, dist_eye, dx, dy, dhx, dhy);
    }

    if (modern && !is_additive && !is_crystal_refl && material.water2.x > 9.5) {
        return FragOut(shade_pbr_insect_wing(in, t0_raw, t1_raw, n_geo, view, dist_eye, dx, dy, duvx_raw, duvy_raw), matte_mat);
    }

    if (modern && !is_additive && !is_crystal_refl && material.water2.x > 8.5) {
        return shade_pbr_character(in, t0_raw, t1_raw, n_geo, view, dist_eye, dx, dy, duvx_raw, duvy_raw);
    }

    // Upgrade static DX8 sphere-map chrome materials to RT-reflected PBR conductors while
    // keeping Classic 2003 (`!modern`) and non-updated-texture modes 100% untouched:
    // - mode 0u: 2-layer `sphere0 && !sphere1 && op1 == 3` alpha-masked metal over chrome (316 draws)
    // - mode 1u: 1-layer `sphere0 && !sphere1` bare chrome knobs/pipes (`wood_chrome01.gf`, 6 draws)
    // - mode 2u: 2-layer `!sphere0 && sphere1 && op1 == 1` additive bronze sheen (`sfx/bronze.gf`, 6 draws)
    let is_layer1_chrome = (material.params.w & 8u) != 0u;
    if (modern && tex_detail && !is_character && !is_additive && !is_crystal_refl && !is_skybox
        && material.params.z == 0u && material.water2.x < 0.5) {
        let is_chrome_2l_op3 = sphere0 && !sphere1 && material.params.x > 1u && material.params.y == 3u;
        let is_chrome_1l = sphere0 && !sphere1 && material.params.x == 1u;
        let is_chrome_l1_bronze = !sphere0 && sphere1 && material.params.x > 1u && material.params.y == 1u && is_layer1_chrome;
        if (is_chrome_2l_op3 || is_chrome_1l || is_chrome_l1_bronze) {
            let chrome_mode = select(select(0u, 1u, is_chrome_1l), 2u, is_chrome_l1_bronze);
            return shade_static_chrome_pbr(
                in, t0_raw, t1_raw, n_geo, view, dist_eye, dx, dy, duvx_raw, duvy_raw, du1x_raw, du1y_raw, grad_scale, in_reflection_pass, chrome_mode,
            );
        }
    }

    // Glitchy chromatic aberration effect for no-collision illusory jump-through walls
    // (e.g. `Flash_30` Sector 121 `node=122`): horizontal reality-tear slices, bold RGB
    // chromatic channel splitting, and subtle holographic scanline flicker so the player
    // can immediately spot that the wall is not real.
    if (is_glitch_wall) {
        let t = camera.time.x;
        let ndv = clamp(dot(n_geo, view), 0.0, 1.0);
        let beat = fract(t * 0.55);
        let burst = smoothstep(0.0, 0.04, beat) * (1.0 - smoothstep(0.22, 0.34, beat))
            + smoothstep(0.56, 0.60, beat) * (1.0 - smoothstep(0.70, 0.78, beat)) * 0.70;

        // Horizontal glitch slices at two vertical frequencies (coarse blocks + fine scan tears)
        let tick1 = i32(floor(t * 3.5));
        let tick2 = i32(floor(t * 9.5));
        let row1 = i32(floor(in.world.z * 2.4));
        let row2 = i32(floor(in.world.z * 9.5));
        let h1 = hash2(vec2<i32>(row1, tick1));
        let h2 = hash2(vec2<i32>(row2, tick2 + 37));
        let h1_dir = hash2(vec2<i32>(row1 + 19, tick1 + 7)) * 2.0 - 1.0;
        let h2_dir = hash2(vec2<i32>(row2 + 53, tick2 + 13)) * 2.0 - 1.0;

        let slice1 = step(0.66 - burst * 0.24, h1);
        let slice2 = step(0.78 - burst * 0.20, h2);
        let tear_u = slice1 * h1_dir * (0.022 + 0.042 * burst)
            + slice2 * h2_dir * (0.014 + 0.032 * burst)
            + sin(in.world.z * 3.8 - t * 4.5) * 0.005;

        // Chromatic aberration RGB channel separation (always readable, stronger on tears & grazing edges)
        let ca_u = 0.016 + 0.018 * (1.0 - ndv) + (slice1 * 0.024 + slice2 * 0.018) * (0.65 + 0.65 * burst);
        let ca_v = 0.0045 + slice2 * 0.008 * h2_dir;
        let uv_g = in.uv0 + vec2<f32>(tear_u, 0.0);
        let uv_r = uv_g + vec2<f32>(ca_u, ca_v);
        let uv_b = uv_g - vec2<f32>(ca_u, ca_v * 0.75);

        let sr = textureSampleGrad(tex0, samp0, uv_r, duvx, duvy);
        let sg = textureSampleGrad(tex0, samp0, uv_g, duvx, duvy);
        let sb = textureSampleGrad(tex0, samp0, uv_b, duvx, duvy);
        var wall_rgb = vec3<f32>(sr.r, sg.g, sb.b) * in.color.rgb;

        // Prismatic RGB edge bleed wherever displaced R/B channels separate across stone relief
        let red_bleed = max(sr.r - sg.g, 0.0);
        let blue_bleed = max(sb.b - sg.g, 0.0);
        let chroma_fringe = vec3<f32>(red_bleed * 1.55, (red_bleed + blue_bleed) * 0.28, blue_bleed * 1.65)
            + vec3<f32>(0.95, 0.14, 0.52) * (slice1 * max(h1_dir, 0.0) * 0.24)
            + vec3<f32>(0.10, 0.88, 1.00) * (slice1 * max(-h1_dir, 0.0) * 0.26);

        // Moving subtle scanline shimmer + thin cyan/magenta phase lines + grazing hologram rim
        let scan = 0.90 + 0.10 * sin(in.world.z * 42.0 - t * 14.0);
        let phase_bar = pow(max(sin(in.world.z * 4.2 - t * 3.4), 0.0), 22.0) * (0.35 + 0.45 * burst);
        let rim = pow(1.0 - ndv, 2.2) * vec3<f32>(0.24, 0.76, 1.0) * 0.42;
        let pulse_tint = mix(vec3<f32>(0.16, 0.92, 1.0), vec3<f32>(1.0, 0.22, 0.72), 0.5 + 0.5 * sin(in.world.z * 2.1 + t * 5.0));

        wall_rgb = wall_rgb * scan + chroma_fringe * (0.65 + 0.45 * burst) + pulse_tint * (phase_bar * 0.45 + slice2 * 0.14) + rim;
        let fog = fog_amount(in.world, dist_eye);
        let fog_rgb = fog_tint(dist_eye);
        return FragOut(vec4<f32>(mix(wall_rgb, fog_rgb, fog), sg.a * in.color.a), matte_mat);
    }

    // Standard material surface tuning (POM depth, SSS intensity, wetness, snow/sand deform & sparkle).
    // Negative `material.water.y` (`-1.0` opaque lit cottage window, `-2.0` alpha-pane night window,
    // `-3.0` opaque pulsing emissive energy veins like `leptys/lep_veines.gf`) keeps blend modes intact.
    let pom_depth = select(0.0, material.water.x, tex_detail && !is_character && !is_additive && !is_cobweb && !sphere0);
    let mat_sss = select(0.0, max(material.water.y, 0.0), tex_detail && !is_character && !is_additive && !is_cobweb);
    let lit_window_mode = select(0.0, -material.water.y, tex_detail && !is_character && !is_additive && !is_cobweb && material.water.y < -0.5 && material.water.y > -2.5);
    let is_emissive_veins = tex_detail && !is_character && !is_additive && !is_cobweb && material.water.y < -2.5 && material.water.y > -3.5;
    let mat_wet = select(0.0, material.water.z, tex_detail && !is_character && !is_additive && !is_cobweb);
    let mat_deform = select(0.0, material.water.w, env_deform && !is_character && !is_additive && !is_cobweb);
    let mat_sparkle = select(0.0, material.offset.z, tex_detail && !is_character && !is_additive && !is_cobweb);
    let sss_tint = material.water2.yzw;

    // Stabilized world-space mid-plane-centered Steep POM on nearby opaque stone/brick/wood surfaces.
    var t0_eff = t0_raw;
    var pom_shadow = 1.0;
    var n = n_geo;
    if (pom_depth > 0.001 && dist_eye < 42.0) {
        let pom = eval_steep_pom(in.uv0, t0_raw, n_geo, view, key_dir, dx, dy, duvx_raw, duvy_raw, duvx, duvy, pom_depth, dist_eye, n_edge);
        t0_eff = pom.albedo;
        n = pom.normal;
        pom_shadow = pom.self_shadow;
    } else if (tex_detail && !is_character && !is_additive && !is_cobweb) {
        n = perturb_normal(n_geo, dx, dy, dhx, dhy, dist_eye);
    }

    // Interactive snow / sand / mud footprint heightfield normal & cavity darkening
    let def_detail = eval_deform_detail(in.world, n, select(0.0, mat_deform, n_geo.z > 0.45), dist_eye);
    n = def_detail.normal;

    // Close-up footprint-filtered tri-planar PBR micro-grain & micro-normal detail
    let world_fp = max(length(dx), length(dy));
    var micro_albedo = 1.0;
    if (tex_detail && !is_character && !is_additive && !is_cobweb && dist_eye < 16.5) {
        let md = eval_micro_detail(in.world, n, n_geo, world_fp, dist_eye);
        micro_albedo = md.albedo_mul;
        n = md.normal;
    }

    // Geometric/Toksvig screen-space normal-variance AA (prevents grazing specular twinkling)
    let dn_x = dpdx(n);
    let dn_y = dpdy(n);
    let n_var = clamp(dot(dn_x, dn_x) + dot(dn_y, dn_y), 0.0, 1.0);
    let spec_aa = 1.0 / (1.0 + n_var * 10.0);

    // Reuse `t1_raw` sampled once in uniform control flow for green-moss detection.
    var albedo_eff = t0_eff.rgb;
    if (tex_detail && !is_character && !is_additive && !is_cobweb && material.params.x > 1u) {
        let w1 = clamp(in.weights.y, 0.0, 1.0);
        switch material.params.y {
            case 1u, 6u, 9u: {}
            case 3u: { albedo_eff = mix(albedo_eff, t1_raw.rgb, t1_raw.a * w1); }
            case 4u: { albedo_eff = albedo_eff * mix(vec3<f32>(1.0), t1_raw.rgb, t1_raw.a * w1); }
            default: { albedo_eff = mix(albedo_eff, t1_raw.rgb, w1); }
        }
    }

    // Green moss mask on world surfaces (matches `shells.wgsl`): moss stays velvety
    // and matte with zero mirror reflection, zero puddles, zero wet plastic sheen, and low specular.
    let moss_excess = albedo_eff.g - max(albedo_eff.r * 0.96, albedo_eff.b * 0.94);
    let moss_mask = select(
        0.0,
        smoothstep(0.015, 0.085, moss_excess) * smoothstep(0.14, 0.30, albedo_eff.g),
        tex_detail && !is_character && !is_additive && !is_cobweb,
    );
    let refl_scale = select(1.0, material.offset.w, material.offset.w > 0.001);
    let is_rough_stone = tex_detail && !is_character && !is_additive && !is_cobweb && refl_scale < 0.99;
    let h_eff = dot(albedo_eff, vec3<f32>(0.299, 0.587, 0.114));
    let baked_luma_early = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));

    // Sky-occluded atmospheric rain wetness, organic rain puddles, and concentric rain ripples
    // strictly on open-sky upward-facing non-moss playable surfaces (completely dry inside caves,
    // under roofs, and on distant/pitch-black horizon backdrops).
    var puddle = 0.0;
    var puddle_apron = 0.0;
    var rain_damp = 0.0;
    let puddle_dist_fade = 1.0 - smoothstep(55.0, 95.0, dist_eye);
    let puddle_lit_gate = smoothstep(0.015, 0.085, baked_luma_early * max(h_eff, 0.06));
    if (tex_detail && !is_character && !is_additive && !is_cobweb && n_geo.z > 0.22 && puddle_dist_fade > 0.01 && puddle_lit_gate > 0.01 && (rain_info.params.x > 0.005 || rain_info.params.y > 0.005)) {
        let sky_exp = rain_sky_exposure(in.world) * puddle_dist_fade * puddle_lit_gate;
        if (sky_exp > 0.01) {
            let non_moss = 1.0 - moss_mask;
            rain_damp = sky_exp * rain_info.params.x * smoothstep(0.22, 0.84, n_geo.z) * non_moss;
            let flat_w = smoothstep(0.80, 0.94, n_geo.z);
            if (rain_info.params.y > 0.005 && flat_w > 0.01 && non_moss > 0.02) {
                // Pool naturally in slightly lower/darker stone hollows
                let pfield = rain_puddle_field(in.world.xy) + (0.52 - h_eff) * 0.16;
                puddle = smoothstep(0.51, 0.60, pfield) * sky_exp * flat_w * non_moss * rain_info.params.y;
                puddle_apron = smoothstep(0.39, 0.56, pfield) * sky_exp * flat_w * non_moss * rain_info.params.y;
                if (puddle > 0.03) {
                    let rip = rain_ripple_normal(in.world.xy, camera.time.x, dist_eye) * rain_info.params.x;
                    let water_n = normalize(vec3<f32>(rip.x, rip.y, 1.0));
                    n = normalize(mix(n, water_n, puddle * 0.95));
                }
            }
        }
    }

    // Capillary shoreline wetness strictly along the XY banks of nearby water pools.
    var shore_wet = 0.0;
    if (tex_detail && !is_character && !is_additive && !is_cobweb && camera.time.w > 0.5) {
        shore_wet = shoreline_wetness(in.world, n_geo);
    }
    let rain_wet = clamp(rain_damp * 0.24 + puddle_apron * 0.46 + puddle * 0.96, 0.0, 1.0);
    let raw_wetness = select(clamp(max(max(mat_wet, shore_wet), rain_wet), 0.0, 1.0), clamp(in.extra.x, 0.0, 1.0), is_character);
    let wetness = select(0.0, raw_wetness * (1.0 - moss_mask * 0.92), tex_detail);

    // surface gloss boosted smoothly by wetness and puddles; kept matte on moss & rough raised stone
    let base_gloss = clamp(0.16 + 0.34 * h_eff, 0.14, 0.48) * select(1.0, mix(0.52, 1.0, puddle), is_rough_stone);
    let gloss = select(0.0, clamp(base_gloss + wetness * 0.52, 0.10, 0.96) * (1.0 - moss_mask * 0.86), tex_detail && !is_additive);

    let has_lights = light_grid.look.x > 0.0 && light_grid.dims.x > 0u;
    var dl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    var tdl = DynamicLight(vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 0.0);
    if (!is_additive) {
        if (has_lights) {
            dl = dynamic_light(in.world, n, view, gloss, in.clip.xy);
        }
        if (modern) {
            tdl = transient_dynamic_light(in.world, n, view, max(gloss, 0.28));
            dl.specular += tdl.specular;
        }
    }

    if (is_cobweb) {
        return FragOut(shade_cobweb(in, n_geo, view, dl, modern), matte_mat);
    }

    var vertex_light = in.color;
    let baked_luma_in = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let rt_gi_replace = modern && !in_reflection_pass && point_shadows.slots[0].z > 0.5;
    let rt_shadows_on = modern && !in_reflection_pass && point_shadows.slots[0].w > 0.5;
    let rt_dist_w = select(1.0 - smoothstep(75.0, 125.0, dist_eye), 0.0, is_skybox);
    let baked_peak_in = max(in.color.r, max(in.color.g, in.color.b));
    let pitch_black_gate = smoothstep(0.004, 0.055, baked_peak_in);
    if (modern) {
        if (!is_character && !is_additive) {
            let baked = in.color.rgb;
            let room = 1.0 - 0.65 * clamp(baked_luma_in, 0.0, 1.0);
            // Attenuate unshadowed 2003 baked vertex radiosity where a real shadowed point light
            // (fireplace, torch, chandelier) is actively occluded by geometry so grates, railings,
            // and furniture cast crisp, believable shadows even over bright 2003 vertex colors.
            let baked_sh = 1.0 - 0.54 * dl.shadow_occl;
            let std_base = select(baked, max(baked * (light_grid.look.y * baked_sh) + dl.diffuse * (mix(room, 1.0, 0.35 * (1.0 - dl.shadow_occl)) * pitch_black_gate), vec3<f32>(0.0)), has_lights) + tdl.diffuse * pitch_black_gate;
            if (rt_gi_replace && rt_dist_w > 0.005) {
                // Full RT-GI Lighting Replacement: strip Rayman 3's flat 2003 baked ambient while
                // preserving artistic vertex surface hue, real outdoor directional sun, live
                // dynamic point lights, and bright self-lit hotspots (stained glass / torch walls).
                // All ambient fill, colored wall/moss/cliff/stained-glass bounce, and live torch
                // illumination are supplied by the full-res demodulated RT-GI pass!
                let baked_peak = max(baked.r, max(baked.g, baked.b));
                let art_tint = mix(vec3<f32>(1.0), baked / max(baked_peak, 0.08), 0.76);
                let sun_l = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
                let sky_luma = dot(camera.background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
                let outdoor_sun = smoothstep(0.08, 0.30, sky_luma);
                let ndl_sun = max(dot(n, sun_l), 0.0);
                let baked_sun_mask = smoothstep(0.28, 0.88, baked_peak);
                let dl_scale = mix(0.88, 0.60, outdoor_sun);
                let dl_rt = select(vec3<f32>(0.0), dl.diffuse * dl_scale, has_lights);
                let unsh_peak_rt = select(0.0, dl.unshadowed_peak * dl_scale, has_lights);
                let direct_sun = vec3<f32>(0.98, 0.92, 0.80) * (ndl_sun * outdoor_sun * baked_sun_mask * 0.54 * (1.0 - clamp(unsh_peak_rt * 0.45, 0.0, 0.40)));
                // Gate baked 2003 hotspot suppression on UNSHADOWED point-light reach (`unsh_peak_rt`)
                // and attenuate inside cast point shadows so fireplace grates & chandeliers never
                // have their shadows erased by baked 2003 vertex glow.
                let hotspot = baked * (smoothstep(0.68, 1.25, baked_peak) * mix(0.42, 0.20, outdoor_sun) * (1.0 - clamp(unsh_peak_rt * 0.90, 0.0, 0.82)) * (1.0 - 0.65 * dl.shadow_occl));
                // Preserve a sculptural trace of authored lighting contrast while stripping ~65% of flat
                // 2003 baked ambient so RT-GI dominates shadows and colored indirect bounce cleanly.
                // Respect intentionally pitch-black authored cavities (`pitch_black_gate`, e.g. peeking-eye
                // tree hollows in `intro_15`) so dark recesses stay truly pitch black!
                let ambient_floor = mix(
                    mix(0.18, 0.40, smoothstep(0.08, 0.72, baked_peak)),
                    mix(0.18, 0.28, smoothstep(0.08, 0.72, baked_peak)),
                    outdoor_sun,
                ) * (1.0 - 0.48 * dl.shadow_occl) * pitch_black_gate;
                let rt_raw = art_tint * (ambient_floor + direct_sun * pitch_black_gate) + hotspot + dl_rt * pitch_black_gate + tdl.diffuse * (0.95 * pitch_black_gate);
                let rt_base = rt_raw / (vec3<f32>(1.0) + max(rt_raw - vec3<f32>(0.88), vec3<f32>(0.0)) * 0.75);
                vertex_light = vec4<f32>(mix(std_base, rt_base, rt_dist_w), in.color.a);
            } else {
                vertex_light = vec4<f32>(std_base, in.color.a);
            }
        } else if (is_character && !is_additive) {
            // Characters pick up warm/cool glow from nearby static & transient dynamic lights;
            // in RT-GI mode, lower flat 2003 ambient so Rayman & enemies catch real world bounce!
            if (rt_gi_replace) {
                let sun_l = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && length(shadow.sun.xyz) > 0.1);
                let sky_luma = dot(camera.background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
                let outdoor_sun = smoothstep(0.08, 0.30, sky_luma);
                let static_b = select(vec3<f32>(0.0), dl.diffuse * mix(0.55, 0.40, outdoor_sun), has_lights);
                let ndl_c = clamp((dot(n_geo, sun_l) + 0.12) / 1.12, 0.0, 1.0);
                let rt_char_raw = vec3<f32>(0.26) + vec3<f32>(0.98, 0.92, 0.82) * (ndl_c * outdoor_sun * 0.48) + static_b + tdl.diffuse * 0.80;
                let rt_char_lit = rt_char_raw / (vec3<f32>(1.0) + max(rt_char_raw - vec3<f32>(0.92), vec3<f32>(0.0)) * 0.65);
                vertex_light = vec4<f32>(rt_char_lit, in.color.a);
            } else {
                let static_b = select(vec3<f32>(0.0), dl.diffuse * 0.36, has_lights);
                vertex_light = vec4<f32>(in.color.rgb + static_b + tdl.diffuse * 0.72, in.color.a);
            }
        }
    } else if (!is_additive) {
        // Authentic Classic 2003 shading (no normal maps, POM, PBR, SSAO, or shadow cubes):
        // uses original 2003 vertex normals (`n_geo`), baked RLI with MODULATE2X contrast/
        // overbright response, and lightweight unshadowed diffuse sector lights.
        let sun_len = length(shadow.sun.xyz);
        let c_sun = select(key_dir, normalize(-shadow.sun.xyz), shadow.sun.w > 0.01 && sun_len > 0.1);
        let c_ndl = dot(n_geo, c_sun);
        let c_hemi = n_geo.z * 0.5 + 0.5;
        if (!is_character) {
            let baked = in.color.rgb;
            let room = 1.0 - 0.65 * clamp(baked_luma_in, 0.0, 1.0);
            let base_lit = select(baked, max(baked * 0.90 + dl.diffuse * (room * 0.72), vec3<f32>(0.0)), has_lights);
            // Subtle vertex-normal directional form so moving SPOs (doors, bridges, altars)
            // and broad baked facets have genuine 3D shading instead of flat albedo.
            let c_flat = smoothstep(0.32, 0.92, baked_luma_in);
            let c_dir = mix(0.76, 1.15, clamp(c_ndl * 0.46 + c_hemi * 0.34 + 0.28, 0.0, 1.0));
            let c_form = mix(1.0, c_dir, 0.48 + 0.36 * c_flat);
            let c_shaped = pow(max(base_lit * c_form, vec3<f32>(0.0)), vec3<f32>(1.15)) * 1.08;
            vertex_light = vec4<f32>(c_shaped, in.color.a);
        } else if (sphere0) {
            // DirectX 8 fixed-function lighting saturates `D3DFVF_DIFFUSE` (`Emissive + Diffuse * Light`)
            // to `[0, 1]`: clamping Classic sphere-mapped gems, crowns, and chrome to `<= 1.0` keeps the
            // full dark-to-bright highlight contrast of `gold_txy_reflect*.gf` instead of blowing out to flat neon.
            let c_bounce = select(vec3<f32>(0.0), dl.diffuse * 0.20, has_lights);
            vertex_light = vec4<f32>(clamp(in.color.rgb + c_bounce, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
        } else {
            // Characters carry authentic `0xB1 & 0x02` Gouraud vertex lighting plus gentle
            // local diffuse point-light bounce and clean top-key legibility in dark alcoves.
            let c_bounce = select(vec3<f32>(0.0), dl.diffuse * 0.28, has_lights);
            let dark_room = 1.0 - clamp(baked_luma_in * 1.15, 0.0, 1.0);
            let c_fill = vec3<f32>(0.05 + 0.13 * clamp(c_ndl * 0.5 + 0.5, 0.0, 1.0)) * dark_room;
            vertex_light = vec4<f32>(max(in.color.rgb + c_bounce + c_fill, vec3<f32>(0.0)), in.color.a);
        }
    }

    let s = shade(in, t0_eff, t1_raw, vertex_light);
    var c = s.color;

    // additive things (glows) are light themselves; the rest receives shadows + modern surface response
    if (!is_additive) {
        let dl_luma = dot(dl.diffuse, vec3<f32>(0.299, 0.587, 0.114));
        let baked_luma = dot(in.color.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let char_sh = shadow_light(in.world, n_geo, dl_luma);
        let world_sh_raw = select(1.0, world_shadow_light(in.world, n_geo, baked_luma, dl_luma, is_character), modern);
        // Keep full geometric `world_shadow_map` crispness when RT Shadows is enabled
        // (paired with soft screen-space contact shadows in `ao.wgsl`, zero coarse surfel dots!).
        let world_sh = world_sh_raw;
        let shadow_vis = min(char_sh, world_sh);
        c = vec4<f32>(c.rgb * (shadow_vis * pom_shadow), c.a);

        if (tex_detail) {
            let sky_tint = max(camera.fog_color.rgb * 1.35, vec3<f32>(0.28, 0.38, 0.55));
            let ndv = clamp(dot(n, view), 0.0, 1.0);
            let om_ndv = 1.0 - ndv;
            let om2 = om_ndv * om_ndv;
            let fresnel = om2 * om_ndv;
            let wet_fresnel = om2 * om2 * wetness;
            // Realistic wet darkening (internal reflection inside thin water film)
            let wet_darken = mix(1.0, 0.78, wetness);
            // Projected chromatic underwater caustics strictly inside submerged water volumes
            var caustics = vec3<f32>(0.0);
            if (camera.time.w > 0.5) {
                caustics = underwater_caustics(in.world, n_geo, dist_eye) * shadow_vis;
            }

            if (is_character) {
                // Crisp fairy-tale rim light + directional specular + wet sheen + subtle warm SSS
                let half_k = normalize(key_dir + view);
                let spec_pow = mix(22.0, 52.0, wetness) * mix(1.0, 0.45, clamp(n_var * 3.0, 0.0, 1.0));
                let spec_mul = mix(0.16, 0.50, wetness) * spec_aa;
                let key_spec = pow(max(dot(n_geo, half_k), 0.0), spec_pow) * spec_mul;
                let rim = sky_tint * (fresnel * 0.34 + wet_fresnel * 0.42);
                // Soft warm wrap subsurface scatter across Rayman's nose, hands, and cheeks
                let wrap_sss = in.extra.y * smoothstep(-0.35, 0.55, dot(n_geo, key_dir)) * (1.0 - ndv * 0.55);
                let char_sss = vec3<f32>(1.0, 0.56, 0.40) * c.rgb * wrap_sss * 0.22;
                // Subtle plush Charlie/velvet grazing sheen on saturated fabrics (Rayman's hoodie & Hoodlum cloaks)
                let c_max = max(c.r, max(c.g, c.b));
                let c_min = min(c.r, min(c.g, c.b));
                let sat = (c_max - c_min) / max(c_max, 0.05);
                let velvet_sheen = c.rgb * pow(1.0 - ndv, 2.6) * (0.24 * sat * (1.0 - wetness));
                let luma_scale = 0.45 + 0.55 * dot(in.color.rgb, vec3<f32>(0.333));
                c = vec4<f32>(
                    c.rgb * wet_darken + c.rgb * caustics * 0.85 + char_sss + velvet_sheen + rim + dl.specular * (0.55 + 0.65 * wetness) + vec3<f32>(key_spec) * luma_scale,
                    c.a
                );
            } else {
                // Tactile micro-relief from POM/bump + deform cavity shading + point-light specular + wet sheen + backlit SSS + snow sparkle
                let relief_gain = select(0.34, 0.48, is_rough_stone);
                let relief = dot(n - n_geo, key_dir) * relief_gain;
                let relief_scale = clamp(1.0 + relief, 0.68, 1.32);
                // Inside depressed snow tracks shift slightly icy-blue shadowed; sand/mud darkens warmly
                let is_snow_track = mat_sparkle > 0.25;
                let track_tint = select(
                    mix(vec3<f32>(1.0), vec3<f32>(0.68, 0.64, 0.58), def_detail.depression),
                    mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.78, 0.96), def_detail.depression),
                    is_snow_track,
                );
                let rim_lift = 1.0 + def_detail.rim * 0.14;
                let half_k = normalize(key_dir + view);
                let wet_pow = mix(46.0, 14.0, clamp(n_var * 3.2, 0.0, 1.0));
                let wet_spec = pow(max(dot(n, half_k), 0.0), wet_pow) * (0.34 * wetness + 0.12 * def_detail.rim) * spec_aa * shadow_vis * (1.0 - moss_mask) * pitch_black_gate;
                let rough_grazing = select(1.0, 0.42, is_rough_stone) * (1.0 - moss_mask * 0.88) * pitch_black_gate * smoothstep(0.015, 0.085, h_eff);
                let grazing = sky_tint * (fresnel * 0.085 + wet_fresnel * 0.34) * clamp(dot(in.color.rgb, vec3<f32>(0.333)) + 0.25, 0.0, 1.0) * rough_grazing;
                // Soft velvety matte micro-fuzz grazing on green moss seams (organic moss, never glassy)
                let moss_velvet = c.rgb * moss_mask * pow(1.0 - ndv, 2.2) * 0.14;
                // Micro-facet diamond crystal glints across snowbanks & ice
                let sparkle = snow_sparkle(in.world, n, view, key_dir, dist_eye, mat_sparkle) * shadow_vis;
                // Backlit subsurface translucency for swamp mushrooms, forest foliage, slimes, and alpine snow;
                // on stone-with-moss paths (`pom_depth > 0.025` with green moss SSS tint), restrict SSS to moss seams.
                var sss_contrib = vec3<f32>(0.0);
                let green_moss_sss = pom_depth > 0.025 && sss_tint.g > sss_tint.r;
                let eff_sss = select(mat_sss, mat_sss * moss_mask, is_rough_stone || green_moss_sss);
                if (eff_sss > 0.01) {
                    let back_sun = pow(clamp(dot(view, normalize(-key_dir + n * 0.45)), 0.0, 1.0), 3.0) * shadow_vis;
                    let wrap_sun = clamp((dot(n, key_dir) + 0.55) / 1.55, 0.0, 1.0) * 0.35;
                    let torch_trans = dl.diffuse * (0.38 + 0.45 * fresnel);
                    let tint = select(vec3<f32>(0.75, 0.95, 0.30), sss_tint, dot(sss_tint, vec3<f32>(1.0)) > 0.01);
                    sss_contrib = c.rgb * tint * eff_sss * (back_sun * 0.55 + wrap_sun * 0.22 + dot(torch_trans, vec3<f32>(0.333)) * 0.65);
                }
                let rough_spec_mul = select(1.0, mix(0.45, 1.35, puddle), is_rough_stone) * (1.0 - moss_mask * 0.85);
                var lit_rgb = c.rgb * (relief_scale * wet_darken * mix(1.0, 0.64, puddle) * rim_lift * mix(micro_albedo, 1.0, puddle)) * track_tint
                    + (c.rgb * 0.85 + vec3<f32>(0.12, 0.20, 0.24)) * caustics
                    + sss_contrib
                    + moss_velvet
                    + sparkle
                    + dl.specular * (shadow_vis * spec_aa * rough_spec_mul * (1.0 + 0.85 * wetness + 0.95 * puddle) * pitch_black_gate)
                    + vec3<f32>(wet_spec)
                    + grazing;
                if (puddle > 0.01) {
                    // Rain puddle glassy Fresnel overcast-sky reflection + crisp rain-ripple specular glints
                    let puddle_fres = 0.08 + 0.92 * pow(1.0 - ndv, 3.4);
                    let puddle_sky = sky_tint * (0.62 + 0.48 * shadow_vis);
                    let ripple_glint = pow(max(dot(n, half_k), 0.0), 78.0) * puddle * 0.78 * spec_aa * (0.55 + 0.45 * shadow_vis);
                    lit_rgb = mix(lit_rgb, puddle_sky, puddle * puddle_fres * 0.74) + vec3<f32>(ripple_glint);
                }
                var out_a = c.a;
                if (lit_window_mode > 0.5) {
                    // Leaded Fairy Forest cottage windows (`wood_window02.gf` opaque, `wood_window_night.gf`
                    // alpha panes over real lit cottage interiors): crisp copper/leaded-iron frame specular
                    // contrast and warm/moonlit glowing leaded panes with zero void transparency!
                    let w_rgb = t0_eff.rgb;
                    let w_luma = dot(w_rgb, vec3<f32>(0.299, 0.587, 0.114));
                    let warm_tint = select(vec3<f32>(1.0, 0.75, 0.36), sss_tint, dot(sss_tint, vec3<f32>(1.0)) > 0.01);
                    let copper_frame = smoothstep(0.14, 0.34, w_rgb.r - w_rgb.b) * smoothstep(0.08, 0.22, w_rgb.r - w_rgb.g);
                    let iron_spec = pow(max(dot(n, half_k), 0.0), 46.0) * spec_aa;
                    let glass_spec = pow(max(dot(n_geo, half_k), 0.0), 84.0) * spec_aa;
                    if (lit_window_mode < 1.5) {
                        // Mode 1 (`wood/wood_window02.gf`, 100% opaque): isolate lit panes while keeping
                        // dark filigree lead cames & outer tree-bark wall strictly non-emissive.
                        let pane_mask = smoothstep(0.66, 0.80, w_luma)
                            * smoothstep(0.62, 0.74, w_rgb.g)
                            * (1.0 - smoothstep(0.20, 0.30, w_rgb.r - w_rgb.g));
                        let frame_mask = clamp(copper_frame * (1.0 - pane_mask), 0.0, 1.0);
                        let dark_mullion = smoothstep(0.56, 0.26, w_luma) * (1.0 - pane_mask) * smoothstep(0.04, 0.18, w_rgb.r - w_rgb.b + 0.06);
                        let candle = 0.94 + 0.06 * sin(camera.time.x * 2.3 + in.world.x * 0.17 + in.world.y * 0.13)
                            * cos(camera.time.x * 3.5 + in.world.z * 0.21);
                        let v_raw = max(in.color.rgb, vec3<f32>(0.0));
                        let v_peak = max(v_raw.r, max(v_raw.g, v_raw.b));
                        let v_hue = mix(vec3<f32>(1.0), v_raw / max(v_peak, 0.12), 0.74);
                        let pane_col = mix(warm_tint, w_rgb * 1.10, 0.45) * v_hue;
                        let pane_glow = pane_col * (pane_mask * (0.64 + 0.24 * om_ndv) * candle * pitch_black_gate)
                            + vec3<f32>(0.96, 0.94, 0.88) * (glass_spec * 0.28 * pane_mask * pitch_black_gate);
                        let metal_glint = mix(vec3<f32>(0.96, 0.70, 0.42), vec3<f32>(0.76, 0.78, 0.84), dark_mullion * 0.55)
                            * ((iron_spec * 0.52 + fresnel * 0.22) * (frame_mask + dark_mullion * 0.45) * pitch_black_gate);
                        let win_raw = lit_rgb + pane_glow + metal_glint;
                        lit_rgb = mix(win_raw, win_raw / (vec3<f32>(1.0) + max(win_raw - vec3<f32>(1.28), vec3<f32>(0.0)) * 0.52), pane_mask);
                    } else {
                        // Mode 2 (`wood/wood_window_night.gf`, Blend::Alpha over lit cottage interiors):
                        // burnished copper/iron mullion contrast, warm backlit inner-mullion rim glow,
                        // and subtle antique crown-glass grazing sheen without occluding the interior!
                        let solid_mask = smoothstep(0.30, 0.75, t0_eff.a);
                        let frame_mask = copper_frame * solid_mask;
                        let edge_rim = smoothstep(0.06, 0.45, t0_eff.a) * (1.0 - smoothstep(0.68, 0.96, t0_eff.a));
                        let pane_open = 1.0 - smoothstep(0.05, 0.22, t0_eff.a);
                        let metal_glint = vec3<f32>(0.96, 0.72, 0.44) * ((iron_spec * 0.55 + fresnel * 0.24) * frame_mask * pitch_black_gate);
                        let rim_bounce = warm_tint * (edge_rim * 0.45 * pitch_black_gate);
                        let glass_sheen_a = (0.04 + 0.11 * pow(om_ndv, 2.5)) * pane_open;
                        let glass_col = mix(sky_tint * 0.72, warm_tint * 0.85, 0.45) + vec3<f32>(glass_spec * 0.65);
                        lit_rgb = mix(lit_rgb + metal_glint + rim_bounce, glass_col, pane_open * 0.88);
                        out_a = clamp(max(out_a, glass_sheen_a), 0.0, 1.0);
                    }
                }
                if (is_emissive_veins) {
                    // Opaque pulsing cyan energy veins (`leptys/lep_veines.gf` in `lept_15`):
                    // strictly gated on bright cool-cyan texels of `albedo_eff` so dark volcanic rock
                    // and dark troughs stay natural and grounded while scrolling energy veins pulse crisply.
                    let v_luma = dot(albedo_eff, vec3<f32>(0.299, 0.587, 0.114));
                    let cool_chroma = smoothstep(0.02, 0.22, max(albedo_eff.b, albedo_eff.g) - albedo_eff.r * 0.85);
                    let vein_mask = smoothstep(0.26, 0.72, v_luma) * cool_chroma;
                    let vein_core = smoothstep(0.56, 0.88, v_luma) * cool_chroma;
                    if (vein_mask > 0.002) {
                        let t_v = camera.time.x;
                        let wp_v = in.world;
                        let flow_v = fbm2(wp_v.xy * 0.045 + vec2<f32>(wp_v.z * 0.045, -t_v * 0.85));
                        let ridge_v = pow(clamp(1.0 - abs(flow_v * 2.0 - 1.0), 0.0, 1.0), 2.4);
                        let pulse_v = 0.76 + 0.24 * sin(t_v * 2.35 + wp_v.z * 0.06 - wp_v.x * 0.04 + flow_v * 2.4);
                        let vein_tint = select(vec3<f32>(0.24, 0.94, 1.18), sss_tint * 1.15, dot(sss_tint, vec3<f32>(1.0)) > 0.01);
                        let vein_hot = vec3<f32>(0.84, 0.99, 1.24);
                        let vein_glow = (vein_tint * (vein_mask * (0.42 + 0.34 * ridge_v))
                            + vein_hot * (vein_core * (0.48 + 0.32 * ridge_v))) * pulse_v * (0.85 + 0.30 * om_ndv);
                        let vein_raw = lit_rgb + vein_glow * max(pitch_black_gate, 0.35);
                        lit_rgb = mix(lit_rgb, vein_raw / (vec3<f32>(1.0) + max(vein_raw - vec3<f32>(1.24), vec3<f32>(0.0)) * 0.58), vein_mask);
                    }
                }
                c = vec4<f32>(lit_rgb, out_a);
            }
        }
    }

    let surf_refl = select(
        select(
            clamp(s.reflection.a * 0.65, 0.0, 0.65),
            clamp(max(wetness * 1.15, puddle * 0.94) * (1.0 - moss_mask * 0.94), 0.0, 0.94),
            tex_detail,
        ),
        clamp(wetness * 0.45, 0.0, 0.45),
        is_character,
    );
    let surf_rough = clamp(0.92 - surf_refl * 0.82, 0.08, 0.95);
    let surf_mat = select(matte_mat, vec4<f32>(surf_refl, 0.0, surf_rough, 1.0), modern);

    switch material.params.z {
        // additive: `shade()` already scaled each layer once by its alpha & weight;
        // `Rayman3.exe` (`0x47f42e`) disables fog (`D3DRS_FOGENABLE = 0`) on additive
        // passes so distant stars, galaxies, flames, and neon highway rails glow cleanly.
        case 1u: {
            return FragOut(vec4<f32>(c.rgb, 1.0), matte_mat);
        }
        // alpha: premultiplied for the blend state
        case 2u: {
            let fog = fog_amount(in.world, dist_eye);
            let fog_rgb = fog_tint(dist_eye);
            var r = s.reflection;
            if (modern && r.a > 0.001) {
                let ndv_r = clamp(dot(n, view), 0.0, 1.0);
                let om_r = 1.0 - ndv_r;
                let fres_r = om_r * om_r * om_r;
                let rough_fres = select(1.0, mix(0.50, 1.35, fres_r), is_rough_stone);
                let r_base = r.a * refl_scale * rough_fres;
                // Open-sky rain puddles on rough cobblestone catch stronger lantern/sky reflections
                let r_puddle = max(r_base, r.a * (0.58 + 0.26 * fres_r));
                r.a = clamp(mix(r_base, r_puddle, puddle) * (1.0 - moss_mask), 0.0, 1.0);
            }
            let rgb = mix(mix(c.rgb, r.rgb, r.a), fog_rgb, fog);
            return FragOut(vec4<f32>(rgb * c.a, c.a * (1.0 - r.a)), matte_mat);
        }
        default: {
            let fog = fog_amount(in.world, dist_eye);
            let fog_rgb = fog_tint(dist_eye);
            return FragOut(vec4<f32>(mix(c.rgb, fog_rgb, fog), c.a), surf_mat);
        }
    }
}

// Main opaque-pass entry point (2 MRT targets: HDR color + material G-buffer).
// ZERO `discard` anywhere in `shade_fragment`'s call graph so Vulkan/DX12/Metal
// drivers enable full hardware Early-Z rejection on all opaque draws.
@fragment
fn fs_opaque(in: VertexOut) -> FragOut {
    return shade_fragment(in);
}

// Single-sample opaque cutout entry point (1× DLSS mode) writing color + material G-buffer.
@fragment
fn fs_opaque_cutout_1x(in: VertexOut) -> FragOut {
    let out = shade_fragment(in);
    if (out.color.a < 0.48) {
        discard;
    }
    return out;
}

// Single-target entry point for blended (`Alpha` / `Additive`) passes.
@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return shade_fragment(in).color;
}

// Planar-reflection entry point: enforces the reflection clip plane (`camera.clip`).
@fragment
fn fs_clipped(in: VertexOut) -> @location(0) vec4<f32> {
    let out = shade_fragment(in).color;
    if (dot(camera.clip.xyz, in.world) < camera.clip.w) {
        discard;
    }
    return out;
}

// Single-sample alpha-tested cutout entry point used for 1× non-MSAA rippled
// water reflections (replaces 4× MSAA alpha-to-coverage with crisp alpha-test).
@fragment
fn fs_cutout_1x(in: VertexOut) -> @location(0) vec4<f32> {
    let out = shade_fragment(in).color;
    if (dot(camera.clip.xyz, in.world) < camera.clip.w || out.a < 0.48) {
        discard;
    }
    return out;
}
