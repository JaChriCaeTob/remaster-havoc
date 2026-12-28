// Ripples: a height field around the focus (the camera, later Rayman),
// stepped with the wave equation at 60 steps a second. Each texel holds the
// height now (x) and one step ago (y). Drops push the surface down in a
// small round area; the field scrolls with its focus.

struct Sim {
    // texels the field moved since the last step (read from p + shift)
    shift: vec2<i32>,
    size: u32,
    drop_count: u32,
    // world position of texel (0, 0)'s corner, size of a texel in units
    origin: vec2<f32>,
    cell: f32,
    // squared wave speed in texels per step (below 0.5 for stability)
    c2: f32,
    // how much of its motion a texel keeps each step
    damping: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
    // xy: position, z: radius (units), w: depth pushed
    drops: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> sim: Sim;
@group(0) @binding(1) var previous: texture_2d<f32>;
@group(0) @binding(2) var next: texture_storage_2d<rgba16float, write>;

fn load4(p: vec2<i32>) -> vec4<f32> {
    let n = i32(sim.size);
    if (p.x < 0 || p.y < 0 || p.x >= n || p.y >= n) {
        return vec4<f32>(0.0);
    }
    return textureLoad(previous, p, 0);
}

@compute @workgroup_size(8, 8)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= sim.size || id.y >= sim.size) {
        return;
    }
    let p = vec2<i32>(id.xy);
    let q = p + sim.shift;
    let c4 = load4(q);
    let c = c4.xy;
    let r_n = load4(q + vec2<i32>(1, 0));
    let l_n = load4(q - vec2<i32>(1, 0));
    let u_n = load4(q + vec2<i32>(0, 1));
    let d_n = load4(q - vec2<i32>(0, 1));
    let ortho = r_n.xy + l_n.xy + u_n.xy + d_n.xy;
    let diag = load4(q + vec2<i32>(1, 1)).xy
        + load4(q + vec2<i32>(-1, 1)).xy
        + load4(q + vec2<i32>(1, -1)).xy
        + load4(q + vec2<i32>(-1, -1)).xy;
    // 9-point isotropic Laplacian on both current (.x) and previous (.y) heights:
    // adding Kelvin-Voigt velocity viscosity `nu * (lap.x - lap.y)` kills 2-texel
    // Nyquist checkerboard and zebra ringing within ~10 steps while keeping long
    // ripple rings crisp and smooth.
    let lap = ortho * 0.6 + diag * 0.15 - 3.0 * c;
    let viscosity = 0.08;
    var h = c.x + (c.x - c.y) * sim.damping + sim.c2 * lap.x + viscosity * (lap.x - lap.y);

    // Counter-Strike 2-style interactive parting froth/slush channels (`.z` = cleared parting
    // path `0..1`, `.w` = delicate churned splash/wake foam `0..1`): gently diffuse,
    // advect with wave slope, and slowly self-heal back over ~7-9 seconds.
    let nbr_part = (r_n.z + l_n.z + u_n.z + d_n.z) * 0.25;
    let nbr_froth = (r_n.w + l_n.w + u_n.w + d_n.w) * 0.25;
    var part = mix(c4.z, nbr_part, 0.075) * 0.9968;
    // Subtle outward push along wave crests so big splashes push floating froth back
    let grad_h = vec2<f32>(r_n.x - l_n.x, u_n.x - d_n.x);
    let wave_push = clamp(length(grad_h) * 1.4, 0.0, 0.08);
    part = clamp(part + wave_push * smoothstep(0.08, 0.42, nbr_part), 0.0, 1.0);
    // Wake foam disperses faster than the parted lane so cleared water stays crisp & glassy!
    var froth = mix(c4.w, nbr_froth, 0.09) * 0.986;

    let world = sim.origin + (vec2<f32>(p) + 0.5) * sim.cell;
    for (var i = 0u; i < sim.drop_count; i++) {
        let d = sim.drops[i];
        // Enforce >= 2.8 texel radius so drops stay smoothly resolved on the grid
        let rad = max(d.z, sim.cell * 2.8);
        let dist = distance(world, d.xy);
        let r = dist / rad;
        h -= d.w * exp(-r * r * 2.2);

        // Carve a soft, organic cleared wake path through floating froth/slush whenever
        // Rayman, footsteps, wakes, or splashes disturb the water (ignore tiny ambient drops).
        let mag = abs(d.w);
        if (mag > 0.042) {
            let r_part = dist / (rad * 2.15);
            let push = clamp(mag * 8.5, 0.40, 1.0);
            part = max(part, exp(-r_part * r_part * 1.65) * push);
            // Only strong footsteps / jump splashes churn localized foamy white bubbles;
            // gentle wading keeps the parted lane crystal-clear and glossy!
            let r_rim = abs(r_part - 0.85);
            let rim_churn = exp(-r_rim * r_rim * 6.5) * clamp((mag - 0.065) * 3.8, 0.0, 0.55);
            let splash_foam = exp(-r * r * 3.4) * clamp((mag - 0.11) * 4.5, 0.0, 0.78);
            froth = max(froth, max(rim_churn, splash_foam));
        }
    }
    // Absorb cleanly at the border on all 4 channels so scrolling the field with Rayman
    // never injects edge stripes.
    let n = f32(sim.size);
    let edge = min(min(f32(p.x), n - 1.0 - f32(p.x)), min(f32(p.y), n - 1.0 - f32(p.y)));
    let fade = smoothstep(0.0, 20.0, edge);
    h = clamp(h, -0.30, 0.30) * fade;
    let prev = clamp(c.x, -0.30, 0.30) * fade;
    part = clamp(part, 0.0, 1.0) * fade;
    froth = clamp(froth, 0.0, 1.0) * fade;
    textureStore(next, p, vec4<f32>(h, prev, part, froth));
}
