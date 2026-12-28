// Secret Finder 3D glowing outline & through-wall X-ray silhouette shader.
//
// Renders three lightweight passes over uncollected Matuvus, Tribelles,
// Teensie Cages, and stage secrets (including breakable secret doors & beacons):
//   1. `fs_xray`: occluded through-wall Fresnel silhouette (depth_compare = Less)
//   2. `vs_hull` + `fs_hull`: visible inverted-hull outer glowing contour
//   3. `fs_rim`: visible front-surface Fresnel magic aura (seals hard-edge corners)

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

struct MoverTransform {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
};

struct OutlineParams {
    // rgb = HDR glow color (> 1.0 feeds bloom), a = outline thickness multiplier
    color: vec4<f32>,
    // xyz = world center (for smooth distance attenuation), w = beacon/pulse phase
    center_phase: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> movers: array<MoverTransform>;
@group(1) @binding(0) var<uniform> outline: OutlineParams;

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
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

fn world_pos_norm(v: VertexIn, inst: u32) -> array<vec3<f32>, 2> {
    var pos = v.position;
    var norm = v.normal;
    if (inst > 0u) {
        let mv = movers[inst];
        pos = (mv.model * vec4<f32>(pos, 1.0)).xyz;
        if (dot(norm, norm) > 1e-8) {
            let wn = (mv.normal * vec4<f32>(norm, 0.0)).xyz;
            let wn2 = dot(wn, wn);
            norm = select(vec3<f32>(0.0, 0.0, 1.0), wn * inverseSqrt(wn2), wn2 > 1e-8);
        }
    }
    let n2 = dot(norm, norm);
    let n = select(normalize(pos - outline.center_phase.xyz + vec3<f32>(1e-4, 0.0, 0.0)), norm * inverseSqrt(n2), n2 > 1e-6);
    return array<vec3<f32>, 2>(pos, n);
}

@vertex
fn vs_surface(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    let pn = world_pos_norm(v, inst);
    var out: VertexOut;
    out.world = pn[0];
    out.normal = pn[1];
    out.clip = camera.view_proj * vec4<f32>(pn[0], 1.0);
    return out;
}

@vertex
fn vs_dark_hull(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    let pn = world_pos_norm(v, inst);
    let pos = pn[0];
    let n = pn[1];
    let dist = distance(pos, camera.eye.xyz);
    // Wider outer obsidian rim frames the glowing hull so silhouettes pop cleanly
    // against blinding snow, sunlit grass, and bright skies.
    let thickness = clamp(dist * 0.0112, 0.032, 0.19) * max(outline.color.a, 0.5);
    let extruded = pos + n * thickness;
    var out: VertexOut;
    out.world = extruded;
    out.normal = n;
    out.clip = camera.view_proj * vec4<f32>(extruded, 1.0);
    return out;
}

@vertex
fn vs_hull(v: VertexIn, @builtin(instance_index) inst: u32) -> VertexOut {
    let pn = world_pos_norm(v, inst);
    let pos = pn[0];
    let n = pn[1];
    let dist = distance(pos, camera.eye.xyz);
    // Distance-compensated outward extrusion so silhouettes read consistently crisp
    // both up close (2m) and across large rooms (45m+).
    let thickness = clamp(dist * 0.0072, 0.020, 0.13) * max(outline.color.a, 0.5);
    let extruded = pos + n * thickness;
    var out: VertexOut;
    out.world = extruded;
    out.normal = n;
    out.clip = camera.view_proj * vec4<f32>(extruded, 1.0);
    return out;
}

@fragment
fn fs_xray_dark(in: VertexOut) -> @location(0) vec4<f32> {
    let to_eye = camera.eye.xyz - in.world;
    let dist = length(to_eye);
    let view = to_eye / max(dist, 1e-4);
    let n = normalize(in.normal);
    let ndv = abs(dot(n, view));
    let rim = pow(clamp(1.0 - ndv, 0.0, 1.0), 1.45);
    let dist_fade = smoothstep(155.0, 26.0, dist);
    let alpha = clamp((rim * 0.58 + 0.24) * dist_fade, 0.0, 0.68);
    if (alpha < 0.01) {
        discard;
    }
    let dark = vec3<f32>(0.014, 0.010, 0.028);
    return vec4<f32>(dark * alpha, alpha);
}

@fragment
fn fs_xray(in: VertexOut) -> @location(0) vec4<f32> {
    let to_eye = camera.eye.xyz - in.world;
    let dist = length(to_eye);
    let view = to_eye / max(dist, 1e-4);
    let n = normalize(in.normal);
    let ndv = abs(dot(n, view));
    let rim = pow(clamp(1.0 - ndv, 0.0, 1.0), 1.85);
    let pulse = 0.80 + 0.20 * sin(camera.time.x * 3.4 + outline.center_phase.w);
    let dist_fade = smoothstep(155.0, 26.0, dist);
    let intensity = (rim * 0.86 + 0.14) * pulse * dist_fade;
    if (intensity < 0.01) {
        discard;
    }
    return vec4<f32>(outline.color.rgb * intensity, clamp(intensity, 0.0, 0.88));
}

@fragment
fn fs_dark_hull(in: VertexOut) -> @location(0) vec4<f32> {
    let dist = distance(camera.eye.xyz, in.world);
    let dist_fade = smoothstep(168.0, 24.0, dist);
    let alpha = clamp(0.92 * dist_fade, 0.0, 0.94);
    if (alpha < 0.01) {
        discard;
    }
    let dark = vec3<f32>(0.012, 0.008, 0.024);
    return vec4<f32>(dark * alpha, alpha);
}

@fragment
fn fs_hull(in: VertexOut) -> @location(0) vec4<f32> {
    let dist = distance(camera.eye.xyz, in.world);
    let pulse = 0.84 + 0.16 * sin(camera.time.x * 3.4 + outline.center_phase.w);
    let dist_fade = smoothstep(160.0, 24.0, dist);
    let rgb = outline.color.rgb * (pulse * dist_fade * 1.15);
    let alpha = clamp(0.92 * dist_fade, 0.0, 0.96);
    if (alpha < 0.01) {
        discard;
    }
    return vec4<f32>(rgb * alpha, alpha);
}

@fragment
fn fs_rim(in: VertexOut) -> @location(0) vec4<f32> {
    let to_eye = camera.eye.xyz - in.world;
    let dist = length(to_eye);
    let view = to_eye / max(dist, 1e-4);
    let n = normalize(in.normal);
    let ndv = abs(dot(n, view));
    let rim = pow(clamp(1.0 - ndv, 0.0, 1.0), 3.0);
    let pulse = 0.82 + 0.18 * sin(camera.time.x * 3.4 + outline.center_phase.w);
    let dist_fade = smoothstep(155.0, 24.0, dist);
    let intensity = rim * pulse * dist_fade * 0.48;
    if (intensity < 0.01) {
        discard;
    }
    return vec4<f32>(outline.color.rgb * intensity, 0.0);
}
