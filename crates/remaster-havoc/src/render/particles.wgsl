// 100% GPU Compute Atmospheric Particles (`render/particles.rs`).
//
// Biome archetypes (u.up_kind.w):
//   0 = Fireflies & forest spores (Intro, Wood, Swamp, Moor)
//   1 = Golden crypt / temple dust motes (Knaaren, Tower, Fairy Council)
//   2 = Rising molten lava embers & ash (Factory)
//   3 = Swirling alpine snow flurries (Mountain, Leptys)
//   4 = Luminous underwater plankton & micro-bubbles (submerged / Sea)

struct Particle {
    // xyz = world position, w = individual seed/phase
    pos_phase: vec4<f32>,
    // xyz = velocity, w = base billboard radius
    vel_size: vec4<f32>,
};

struct ParticleUniform {
    view_proj: mat4x4<f32>,
    // xyz = camera eye, w = dt seconds
    eye_dt: vec4<f32>,
    // xyz = camera right, w = elapsed time
    right_time: vec4<f32>,
    // xyz = camera up, w = archetype id (0..4)
    up_kind: vec4<f32>,
    // xy = wind push xy, z = box half-extent XY, w = box half-extent Z
    wind_box: vec4<f32>,
    // rgb = primary HDR color, a = overall intensity
    color_a: vec4<f32>,
    // rgb = secondary HDR accent color, a = 1.0 on level init/reset
    color_b: vec4<f32>,
};

@group(0) @binding(0) var<uniform> pu: ParticleUniform;
@group(0) @binding(1) var<storage, read_write> particles_rw: array<Particle>;
@group(0) @binding(2) var<storage, read> particles_ro: array<Particle>;

fn hash_u32(x: u32) -> f32 {
    var v = x * 747796405u + 2891336453u;
    v = ((v >> ((v >> 28u) + 4u)) ^ v) * 277803737u;
    v = (v >> 22u) ^ v;
    return f32(v) * (1.0 / 4294967296.0);
}

fn wrap_coord(val: f32, center: f32, half_ext: f32) -> f32 {
    let span = half_ext * 2.0;
    let rel = val - (center - half_ext);
    let m = rel - floor(rel / span) * span;
    return (center - half_ext) + m;
}

@compute @workgroup_size(64, 1, 1)
fn cs_step(@builtin(global_invocation_id) id: vec3<u32>) {
    let idx = id.x;
    if (idx >= arrayLength(&particles_rw)) {
        return;
    }

    let eye = pu.eye_dt.xyz;
    let dt = clamp(pu.eye_dt.w, 0.0, 0.06);
    let time = pu.right_time.w;
    let kind = i32(round(pu.up_kind.w));
    let half_xy = pu.wind_box.z;
    let half_z = pu.wind_box.w;

    var p = particles_rw[idx];
    if (pu.color_b.a > 0.5) {
        let rx = hash_u32(idx * 4u + 1u) * 2.0 - 1.0;
        let ry = hash_u32(idx * 4u + 2u) * 2.0 - 1.0;
        let rz = hash_u32(idx * 4u + 3u) * 2.0 - 1.0;
        let rp = hash_u32(idx * 4u + 4u);
        p.pos_phase = vec4<f32>(
            eye.x + rx * half_xy,
            eye.y + ry * half_xy,
            eye.z + rz * half_z,
            rp * 6.2831853,
        );
        p.vel_size = vec4<f32>(0.0, 0.0, 0.0, 0.55 + 0.90 * hash_u32(idx * 7u + 19u));
        particles_rw[idx] = p;
        return;
    }

    var pos = p.pos_phase.xyz;
    let phase = p.pos_phase.w;
    let size_seed = p.vel_size.w;

    // Smooth divergence-free curl-like 3D turbulence
    let freq = 0.22;
    let t = time * 0.55 + phase;
    let curl = vec3<f32>(
        sin(pos.y * freq + t) + cos(pos.z * freq * 1.3 - t * 0.8),
        cos(pos.x * freq - t * 0.9) + sin(pos.z * freq * 1.1 + t * 0.7),
        sin(pos.x * freq * 0.8 + pos.y * freq * 0.9 + t * 1.1),
    ) * 0.5;

    let wind = pu.wind_box.xy;
    var vel = vec3<f32>(0.0);
    if (kind == 0) {
        // Fireflies & forest spores: lazy meandering + gentle bob
        vel = vec3<f32>(wind * 0.55, 0.0) + curl * 0.85 + vec3<f32>(0.0, 0.0, sin(time * 1.6 + phase * 3.0) * 0.32);
    } else if (kind == 1) {
        // Crypt / temple dust motes: almost weightless slow drift
        vel = vec3<f32>(wind * 0.20, -0.08) + curl * 0.32;
    } else if (kind == 2) {
        // Molten furnace embers: brisk thermal updraft + swirling eddies
        let rise = 1.45 + 1.55 * fract(phase * 1.73);
        vel = vec3<f32>(wind * 0.75, rise) + curl * 1.55;
    } else if (kind == 3) {
        // Alpine snow flurries: wind-driven diagonal fall + soft flutter
        let fall = -(2.0 + 1.4 * fract(phase * 2.17));
        let flutter = vec2<f32>(sin(time * 2.1 + phase * 5.0), cos(time * 1.8 + phase * 4.0)) * 0.55;
        vel = vec3<f32>(wind * 2.6 + flutter, fall) + curl * 0.65;
    } else {
        // Underwater plankton & tiny rising micro-bubbles
        let is_bubble = fract(phase * 3.7) > 0.65;
        let vz = select(sin(time * 0.8 + phase) * 0.14, 0.95 + 0.65 * fract(phase * 1.9), is_bubble);
        vel = vec3<f32>(curl.xy * 0.35, vz);
    }

    pos += vel * dt;
    pos.x = wrap_coord(pos.x, eye.x, half_xy);
    pos.y = wrap_coord(pos.y, eye.y, half_xy);
    pos.z = wrap_coord(pos.z, eye.z, half_z);

    p.pos_phase = vec4<f32>(pos, phase);
    p.vel_size = vec4<f32>(vel, size_seed);
    particles_rw[idx] = p;
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    // x = alpha (0 = pure additive glow, >0 = premultiplied snow/dust), y = kind
    @location(2) info: vec2<f32>,
};

@vertex
fn vs_render(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> VsOut {
    var out: VsOut;
    let p = particles_ro[iid];
    let pos = p.pos_phase.xyz;
    let phase = p.pos_phase.w;
    let size_seed = p.vel_size.w;

    let eye = pu.eye_dt.xyz;
    let time = pu.right_time.w;
    let kind = i32(round(pu.up_kind.w));
    let half_xy = pu.wind_box.z;
    let half_z = pu.wind_box.w;

    let rel = pos - eye;
    let dist = length(rel);
    // Fade cleanly near camera lens and at the wrapping box border
    let near_fade = smoothstep(1.3, 3.6, dist);
    let edge_x = 1.0 - smoothstep(half_xy * 0.72, half_xy * 0.98, abs(rel.x));
    let edge_y = 1.0 - smoothstep(half_xy * 0.72, half_xy * 0.98, abs(rel.y));
    let edge_z = 1.0 - smoothstep(half_z * 0.68, half_z * 0.98, abs(rel.z));
    let box_fade = near_fade * edge_x * edge_y * edge_z;

    if (box_fade <= 0.005 || pu.color_a.a <= 0.005) {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.uv = vec2<f32>(0.0);
        out.color = vec3<f32>(0.0);
        out.info = vec2<f32>(0.0);
        return out;
    }

    // Quad corners (-1..1)
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vid];

    var base_r = 0.065 * size_seed;
    var pulse = 1.0;
    var alpha_mode = 0.0; // 0 = additive HDR glow
    if (kind == 0) {
        // Fireflies pulse organically in and out
        base_r = 0.085 * size_seed;
        pulse = 0.25 + 0.95 * pow(0.5 + 0.5 * sin(time * 2.1 + phase * 4.0), 2.2);
    } else if (kind == 1) {
        // Subtle tiny crypt dust motes
        base_r = 0.048 * size_seed;
        pulse = 0.45 + 0.55 * sin(time * 1.1 + phase * 3.0);
    } else if (kind == 2) {
        // Crackling lava embers
        base_r = 0.072 * size_seed;
        pulse = 0.55 + 0.75 * pow(0.5 + 0.5 * sin(time * 7.5 + phase * 6.0), 1.6);
    } else if (kind == 3) {
        // Crisp snowflakes (semi-opaque premultiplied alpha so visible against sky)
        base_r = 0.075 * size_seed;
        pulse = 0.78 + 0.22 * sin(time * 3.2 + phase * 5.0);
        alpha_mode = 0.82;
    } else {
        // Underwater plankton & micro-bubbles
        base_r = 0.058 * size_seed;
        pulse = 0.50 + 0.50 * sin(time * 1.9 + phase * 4.0);
        alpha_mode = 0.22;
    }

    let tint_mix = fract(phase * 5.13);
    let col = mix(pu.color_a.rgb, pu.color_b.rgb, tint_mix) * (pulse * box_fade * pu.color_a.a);

    // Subtle velocity stretch for fast embers & falling snow
    let right = pu.right_time.xyz;
    let up = pu.up_kind.xyz;
    let world_p = pos + (right * corner.x + up * corner.y) * base_r;

    out.clip = pu.view_proj * vec4<f32>(world_p, 1.0);
    out.uv = corner;
    out.color = col;
    out.info = vec2<f32>(alpha_mode * box_fade, f32(kind));
    return out;
}

@fragment
fn fs_render(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    if (r2 >= 1.0) {
        discard;
    }
    let kind = i32(round(in.info.y));
    var shape = 0.0;
    if (kind == 0 || kind == 2) {
        // Hot glowing pinpoint core + soft halo (fireflies & embers)
        let core = exp(-r2 * 11.0);
        let halo = pow(1.0 - r2, 2.2) * 0.42;
        shape = core + halo;
    } else if (kind == 3) {
        // Soft crystalline snowflake disc
        shape = smoothstep(1.0, 0.15, sqrt(r2));
    } else {
        // Soft bokeh dust mote / underwater speck
        shape = pow(1.0 - r2, 1.8);
    }
    let rgb = in.color * shape;
    let a = clamp(in.info.x * shape, 0.0, 0.92);
    return vec4<f32>(rgb, a);
}
