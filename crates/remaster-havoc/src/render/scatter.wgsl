// Material-driven procedural 3D surface scatter (tufts, pebbles/rocks, forest
// mushrooms, crystal/ice shards). Renders inside the existing opaque MSAA pass
// so SSAO, directional character shadows, point lights, wind sway, and fog all
// integrate seamlessly with zero extra render-pass overhead.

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
    water_boxes: array<vec4<f32>, 4>,
    water_zs: vec4<f32>,
};

struct Shadow {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
    sun: vec4<f32>,
    world_view_proj: mat4x4<f32>,
    world_params: vec4<f32>,
};

struct LightGrid {
    origin_cell: vec4<f32>,
    dims: vec4<u32>,
    look: vec4<f32>,
};

struct PointLight {
    position_near: vec4<f32>,
    color_far: vec4<f32>,
    lo_intensity: vec4<f32>,
    hi: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;

@group(1) @binding(0) var<uniform> shadow: Shadow;
@group(1) @binding(1) var shadow_map: texture_depth_2d;
@group(1) @binding(2) var shadow_sampler: sampler_comparison;
@group(1) @binding(6) var world_shadow_map: texture_depth_2d;

@group(2) @binding(0) var<uniform> light_grid: LightGrid;
@group(2) @binding(1) var<storage, read> point_lights: array<PointLight>;
@group(2) @binding(2) var<storage, read> light_cells: array<vec2<u32>>;
@group(2) @binding(3) var<storage, read> light_indices: array<u32>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // x: tip/cap tint blend (0..1), y: root AO (0.45..1.0), z: wind flex (0..1), w: crystal sheen (0..1)
    @location(2) props: vec4<f32>,
};

struct InstanceIn {
    // xyz: world anchor, w: uniform scale
    @location(3) pos_scale: vec4<f32>,
    // xyz: local up axis (unit), w: yaw angle (radians)
    @location(4) up_yaw: vec4<f32>,
    // rgb: host baked light * surface albedo, a: per-instance phase seed
    @location(5) base_color: vec4<f32>,
    // rgb: tip / mushroom cap / crystal highlight color, a: emissive hint (0..1)
    @location(6) tip_color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) albedo: vec3<f32>,
    // x: root AO, y: crystal sheen, z: emissive hint, w: distance visibility
    @location(3) params: vec4<f32>,
};

fn build_basis(up_in: vec3<f32>, yaw: f32) -> mat3x3<f32> {
    let up = normalize(up_in);
    let ref_v = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(up.z) > 0.94);
    let t0 = normalize(cross(ref_v, up));
    let b0 = cross(up, t0);
    let c = cos(yaw);
    let s = sin(yaw);
    let right = t0 * c + b0 * s;
    let fwd = b0 * c - t0 * s;
    return mat3x3<f32>(right, fwd, up);
}

@vertex
fn vs_main(v: VertexIn, inst: InstanceIn) -> VertexOut {
    var out: VertexOut;
    let anchor = inst.pos_scale.xyz;
    let dist = distance(anchor, camera.eye.xyz);
    // Smooth scale-in from 52u -> 36u so distant scatter dissolves cleanly without popping.
    let fade = 1.0 - smoothstep(36.0, 52.0, dist);
    let scale = inst.pos_scale.w * fade;

    let basis = build_basis(inst.up_yaw.xyz, inst.up_yaw.w);
    var local_p = v.position * scale;

    // Gentle wind sway on flexible blades / fern fronds (`props.z > 0`).
    if (v.props.z > 0.01 && fade > 0.01) {
        let t = camera.time.x;
        let phase = inst.base_color.a * 6.283185;
        let wind_dir = select(vec2<f32>(0.85, 0.52), camera.wind_steady.xy, camera.wind_steady.w > 0.5 && length(camera.wind_steady.xy) > 0.01);
        let wind_amp = select(0.16, 0.14 + camera.wind_steady.z * 0.34, camera.wind_steady.w > 0.5);
        let sway = sin(t * 2.15 + phase + anchor.x * 0.31 + anchor.y * 0.27) * 0.65
            + sin(t * 4.10 + phase * 1.7 + anchor.y * 0.43) * 0.35;
        let push = sway * wind_amp * v.props.z * scale;
        let world_sway = vec3<f32>(wind_dir.x * push, wind_dir.y * push, -abs(push) * 0.18);
        local_p = basis * local_p + world_sway;
    } else {
        local_p = basis * local_p;
    }

    let world = anchor + local_p;
    let wn = normalize(basis * v.normal);

    out.clip = camera.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = wn;
    out.albedo = mix(inst.base_color.rgb, inst.tip_color.rgb, v.props.x);
    out.params = vec4<f32>(v.props.y, v.props.w, inst.tip_color.a, fade);
    return out;
}

fn directional_shadow(world: vec3<f32>, n: vec3<f32>) -> f32 {
    var vis = 1.0;
    if (shadow.params.x > 0.0) {
        let clip = shadow.view_proj * vec4<f32>(world + n * 0.05, 1.0);
        let ndc = clip.xyz / max(clip.w, 1e-5);
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (uv.x >= 0.01 && uv.x <= 0.99 && uv.y >= 0.01 && uv.y <= 0.99 && ndc.z > 0.0 && ndc.z < 1.0) {
            let d = clamp(ndc.z - shadow.params.z, 0.0, 1.0);
            let lit = textureSampleCompareLevel(shadow_map, shadow_sampler, uv, d);
            vis = min(vis, mix(1.0 - shadow.params.x, 1.0, lit));
        }
    }
    let ws = shadow.world_params.x;
    if (ws > 0.001) {
        let wp = shadow.world_view_proj * vec4<f32>(world + n * 0.22, 1.0);
        let wuv = vec2<f32>(wp.x * 0.5 + 0.5, 0.5 - wp.y * 0.5);
        let wedge = min(min(wuv.x, 1.0 - wuv.x), min(wuv.y, 1.0 - wuv.y));
        if (wedge > 0.0 && wp.z > 0.0 && wp.z < 1.0) {
            let rz = clamp(wp.z - shadow.world_params.z, 0.0, 1.0);
            let lit = textureSampleCompareLevel(world_shadow_map, shadow_sampler, wuv, rz);
            vis = min(vis, 1.0 - ws * (1.0 - lit) * smoothstep(0.0, 0.12, wedge));
        }
    }
    return vis;
}

fn eval_point_lights(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if (light_grid.look.x <= 0.001 || light_grid.dims.x == 0u) {
        return vec3<f32>(0.0);
    }
    let cell_f = (world - light_grid.origin_cell.xyz) / max(light_grid.origin_cell.w, 1e-3);
    let ci = vec3<i32>(floor(cell_f));
    if (ci.x < 0 || ci.y < 0 || ci.z < 0 ||
        u32(ci.x) >= light_grid.dims.x || u32(ci.y) >= light_grid.dims.y || u32(ci.z) >= light_grid.dims.z) {
        return vec3<f32>(0.0);
    }
    let flat = (u32(ci.z) * light_grid.dims.y + u32(ci.y)) * light_grid.dims.x + u32(ci.x);
    let span = light_cells[flat];
    var acc = vec3<f32>(0.0);
    let n_lights = min(span.y, 8u);
    for (var i = 0u; i < n_lights; i++) {
        let li = light_indices[span.x + i];
        let l = point_lights[li];
        let to_l = l.position_near.xyz - world;
        let dist = length(to_l);
        if (dist >= l.color_far.w) {
            continue;
        }
        let ldir = to_l / max(dist, 1e-4);
        let ndl = max(dot(n, ldir), 0.15);
        let att = 1.0 - smoothstep(l.position_near.w, l.color_far.w, dist);
        acc += l.color_far.rgb * (att * att * l.lo_intensity.w * ndl * 0.45);
    }
    return acc * light_grid.look.x;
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
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (in.params.w < 0.02) {
        discard;
    }
    if (dot(camera.clip.xyz, camera.clip.xyz) > 0.0 && dot(camera.clip.xyz, in.world) < camera.clip.w) {
        discard;
    }

    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let view = normalize(camera.eye.xyz - in.world);
    let sun_dir = normalize(select(vec3<f32>(0.35, 0.25, 0.90), -shadow.sun.xyz, length(shadow.sun.xyz) > 0.01));

    // Stylized wrap-Lambert directional + hemisphere shading matching Rayman 3's warm/cool balance.
    let ndl = dot(n, sun_dir);
    let wrap = clamp((ndl + 0.42) / 1.42, 0.0, 1.0);
    let hemi = mix(0.76, 1.12, n.z * 0.5 + 0.5);
    let sh = directional_shadow(in.world, n);
    let pt_light = eval_point_lights(in.world, n);

    var lit = in.albedo * in.params.x * (hemi * (0.72 + 0.36 * wrap * sh) + pt_light);

    // Specular / fresnel glaze on crystal & ice shards (`params.y > 0.5`) or subtle organic rim.
    let ndv = clamp(dot(n, view), 0.0, 1.0);
    let fres = pow(1.0 - ndv, 3.0);
    let half_v = normalize(sun_dir + view);
    let crystal = in.params.y;
    if (crystal > 0.1) {
        let spec = pow(max(dot(n, half_v), 0.0), 42.0) * 0.85 * sh;
        let rim = fres * 0.55;
        lit += (in.albedo * 0.35 + vec3<f32>(0.65, 0.82, 1.0) * 0.65) * (spec + rim) * crystal;
        lit += in.albedo * (in.params.z * 0.22 * crystal);
    } else {
        // Subtle organic rim / backlit grass translucency
        let rim = fres * 0.12 * (0.4 + 0.6 * wrap);
        lit += in.albedo * rim;
    }

    let fog = fog_amount(in.world);
    let rgb = mix(lit, camera.fog_color.rgb, fog);
    return vec4<f32>(rgb, 1.0);
}
