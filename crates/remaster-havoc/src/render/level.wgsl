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
    // xy: where a script put layer 0's texture (FixeDecalageTexture)
    offset: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(1) @binding(3) var tex1: texture_2d<f32>;
@group(1) @binding(4) var samp1: sampler;

// Shadows of characters (shadow.rs): the sun's view of the world and its map
struct Shadow {
    view_proj: mat4x4<f32>,
    // x: how much light a shadow takes away (0: none), y: one texel, z: bias
    params: vec4<f32>,
};
@group(2) @binding(0) var<uniform> shadow: Shadow;
@group(2) @binding(1) var shadow_map: texture_depth_2d;
@group(2) @binding(2) var shadow_sampler: sampler_comparison;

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
    // per slot: x the light's index, y 1 when its map is ready
    slots: array<vec4<f32>, 6>,
    // per slot six faces: +x -x +y -y +z -z
    faces: array<mat4x4<f32>, 36>,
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
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) weights: vec2<f32>,
    @location(4) world: vec3<f32>,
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

// How the wind pushes plants at `p`: xy is the push (its direction is the way
// they lean, its length how far; opposite to a gust while they swing back),
// z how hard it blows there (for the rustling).
fn wind_at(p: vec2<f32>, time: f32) -> vec3<f32> {
    let dir = camera.wind_steady.xy;
    let side = vec2<f32>(-dir.y, dir.x);
    let steady = camera.wind_steady.z;
    let turbulence = camera.wind_extra.x;
    // steady wind in patches that drift along with it, stronger here, calmer there
    let gustiness = 0.45 + 1.1 * noise2((p - dir * time * 7.0) * 0.011);
    var push = dir * (steady * gustiness);
    // eddies: wobbles that travel with the wind, a second or two long; in
    // turbulent wind they are bigger and push sideways too
    let along = noise2(vec2<f32>(dot(p, dir) * 0.045 - time * 0.9, dot(p, side) * 0.06 + 11.3)) - 0.5;
    let across = noise2(vec2<f32>(dot(p, side) * 0.05 + time * 0.7, dot(p, dir) * 0.05 + 47.1)) - 0.5;
    push += dir * (along * 0.5 * (0.25 + steady) * (0.3 + 1.4 * turbulence));
    push += side * (across * (0.25 + steady) * (0.1 + 1.0 * turbulence));
    var blow = steady * gustiness;
    for (var i = 0u; i < 8u; i++) {
        let a = camera.wind_gusts[i * 2u];
        let b = camera.wind_gusts[i * 2u + 1u];
        if (a.z <= 0.0) {
            continue;
        }
        let d = p - a.xy;
        // each gust travels in its own direction
        let gdir = vec2<f32>(cos(a.w), sin(a.w));
        let gside = vec2<f32>(-gdir.y, gdir.x);
        // u: how far behind the gust's front this point is (negative: ahead of it)
        let u = -dot(d, gdir) / b.x;
        let c = dot(d, gside) / b.y;
        // the front is ragged across its width
        let rag = 0.55 + 0.9 * noise2(vec2<f32>(c * 2.2 + b.z, b.z * 0.7));
        let across = exp(-c * c) * rag;
        // a short push ahead of the front, then a steep rise and a long fade
        // behind it, then a rebound: plants swing back past upright
        let qa = u / 0.12;
        let ahead = 0.18 * exp(-qa * qa);
        let rise = (1.0 - exp(-max(u, 0.0) / 0.07)) * exp(-max(u, 0.0) / 0.5);
        let qr = (u - 0.95) / 0.3;
        let rebound = -0.4 * exp(-qr * qr);
        let profile = select(ahead, rise + rebound, u >= 0.0);
        push += gdir * (a.z * across * profile);
        blow += a.z * across * (ahead + rise);
    }
    // calm stays gentle, strong wind doesn't snap plants
    let soft = push / (1.0 + 0.55 * length(push));
    return vec3<f32>(soft, clamp(blow, 0.0, 1.6));
}

fn wind_offset(pos: vec3<f32>, wind: vec4<f32>) -> vec3<f32> {
    let time = camera.time.x;
    let w = wind_at(pos.xy, time);
    let push = w.xy;
    let strength = length(push);
    let lean = select(vec2<f32>(0.0), push / strength, strength > 1e-5);
    let side = vec2<f32>(-lean.y, lean.x);
    let t = pow(wind.x, 1.5);
    // the plant bends as a whole: a bend of angle theta about its base
    let theta = strength * material.wind.x * 0.9 * t;
    // the lever is negative for plants that hang from above
    let along = abs(wind.y) * sin(theta);
    // and sways a little across, not in step with the push
    let across = abs(wind.y) * t * material.wind.x * 0.16 * (noise2(pos.xy * 0.03 + vec2<f32>(time * 0.45, 3.7)) - 0.5) * (0.3 + strength);
    var offset = vec3<f32>(lean * along + side * across, wind.y * (cos(theta) - 1.0));
    // leaves flutter harder and quicker as the wind rises, each piece in its
    // own time: the wind picks between a slow flutter and a quicker one, each
    // at a fixed rate. (A rate that followed the wind, time × rate, would race
    // whenever the wind changed, the faster the longer the level has run.)
    let k = wind.z * 91.7;
    let ts = time * 0.8 + k;
    let tq = time * 1.9 + k;
    let slow = vec3<f32>(noise2(vec2<f32>(ts, k)), noise2(vec2<f32>(ts + 17.0, k)), noise2(vec2<f32>(ts + 41.0, k)));
    let quick = vec3<f32>(noise2(vec2<f32>(tq, k + 5.3)), noise2(vec2<f32>(tq + 17.0, k + 5.3)), noise2(vec2<f32>(tq + 41.0, k + 5.3)));
    let shake = mix(slow, quick, smoothstep(0.4, 1.4, w.z)) - 0.5;
    offset += shake * 2.0 * material.wind.y * pow(w.z, 1.4) * wind.w * 0.2;
    return offset;
}

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    var position = v.position;
    if (material.wind.x > 0.0 && camera.wind_steady.w > 0.0) {
        position += wind_offset(position, v.wind);
    }
    out.clip = camera.view_proj * vec4<f32>(position, 1.0);
    out.color = v.color;
    let t = camera.time.x;
    out.uv0 = v.uv0 + material.scroll.xy * t + material.offset.xy;
    out.uv1 = v.uv1 + material.scroll.zw * t;
    out.weights = v.weights;
    out.world = position;
    return out;
}

struct Shaded {
    color: vec4<f32>,
    // Reflective surfaces: rgb is what the surface turns towards, a how
    // much of what lies behind it (the mirrored copy of the scene that the
    // levels build under such surfaces) shows through.
    reflection: vec4<f32>,
};

fn shade(in: VertexOut, color: vec4<f32>) -> Shaded {
    let t0 = textureSample(tex0, samp0, in.uv0);
    let t1 = textureSample(tex1, samp1, in.uv1);
    var c = mix(vec4<f32>(0.0), color * t0, in.weights.x);
    var reflection = vec4<f32>(0.0);
    if (material.params.x > 1u) {
        let w = in.weights.y;
        switch material.params.y {
            // additive
            case 1u: { c = c + vec4<f32>(t1.rgb * t1.a * w, 0.0); }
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

// How much of the sector's fog covers this point (0..1).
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
    return mix(f.z, f.w, t);
}

// How much light reaches a point after the characters' shadows (0..1). Edges
// are soft (nine taps), and fade out towards the map's border.
fn shadow_light(world: vec3<f32>) -> f32 {
    if (shadow.params.x <= 0.0 || material.params.w != 0u) {
        return 1.0;
    }
    let p = shadow.view_proj * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    // outside the map there is no shadow
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if (edge <= 0.0 || p.z >= 1.0) {
        return 1.0;
    }
    var lit = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let at = uv + vec2<f32>(f32(dx), f32(dy)) * shadow.params.y * 1.5;
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, at, p.z - shadow.params.z);
        }
    }
    lit = lit / 9.0;
    let fade = clamp(edge / 0.05, 0.0, 1.0);
    return 1.0 - shadow.params.x * (1.0 - lit) * fade;
}

// How much of a point light's light reaches a point (0..1): the shadow map
// of the face that looks at it, with soft edges (nine taps). The surface leans
// away from the light a little, by about the size of a texel, so it doesn't
// shadow itself.
fn point_shadow(slot: u32, light: PointLight, world: vec3<f32>, normal: vec3<f32>) -> f32 {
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
    let texel = 2.0 * depth / 512.0;
    let p = point_shadows.faces[slot * 6u + face] * vec4<f32>(world + normal * (texel * 2.0), 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    // depth is not linear: a bias in units, turned into one in depth
    let near = 0.15;
    let far = light.color_far.w;
    let slope = far * near / ((far - near) * depth * depth);
    let reference = ndc.z - slope * (0.04 + texel);
    var lit = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let at = uv + vec2<f32>(f32(dx), f32(dy)) / 512.0;
            lit += textureSampleCompareLevel(point_shadow_maps, point_shadow_sampler, at, i32(slot * 6u + face), reference);
        }
    }
    return lit / 9.0;
}

// The light the level's point lights add at a point on a surface facing `n`.
fn dynamic_light(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let c = floor((world - light_grid.origin_cell.xyz) / light_grid.origin_cell.w);
    if (any(c < vec3<f32>(0.0)) || any(c >= vec3<f32>(light_grid.dims.xyz))) {
        return vec3<f32>(0.0);
    }
    let ci = vec3<u32>(c);
    let cell = light_cells[(ci.z * light_grid.dims.y + ci.y) * light_grid.dims.x + ci.x];
    var sum = vec3<f32>(0.0);
    for (var k = 0u; k < cell.y; k++) {
        let index = light_indices[cell.x + k];
        let l = point_lights[index];
        let to = l.position_near.xyz - world;
        let d = length(to);
        let near = l.position_near.w;
        let far = l.color_far.w;
        if (d >= far || l.lo_intensity.w <= 0.0) {
            continue;
        }
        // a light shines inside its sector's box, fading out over the last units
        let e = min(world - l.lo_intensity.xyz, l.hi.xyz - world);
        let inside = clamp(min(e.x, min(e.y, e.z)) / 2.0, 0.0, 1.0);
        // full strength near the light, nothing at its reach; a gentle wrap
        // avoids hard polygonal faceting on curved low-poly terrain
        let reach = 1.0 - smoothstep(near * 0.5, far, d);
        let facing = clamp((dot(n, to / max(d, 1e-4)) + 0.5) / 1.5, 0.0, 1.0);
        let strength = l.lo_intensity.w * reach * facing * inside;
        if (strength <= 0.002) {
            continue;
        }
        var visible = 1.0;
        for (var s = 0u; s < 6u; s++) {
            let slot = point_shadows.slots[s];
            if (slot.y > 0.5 && u32(slot.x) == index) {
                visible = point_shadow(s, l, world, n);
            }
        }
        sum += l.color_far.rgb * (strength * visible);
    }
    // strong lights (some are four times brighter than white) bend over
    // instead of burning out to white
    let s = sum * light_grid.look.x;
    return s / (1.0 + 0.8 * max(s, vec3<f32>(0.0)));
}

// The colour of the vertex's light after the level's lights: what is baked,
// slightly less (the lights are part of it), and what they add.
fn lit_color(in: VertexOut, dx: vec3<f32>, dy: vec3<f32>) -> vec4<f32> {
    // characters carry their own light, glows are light, and the lights may be off
    if (material.params.w != 0u || material.params.z == 1u || light_grid.look.x <= 0.0 || light_grid.dims.x == 0u) {
        return in.color;
    }
    // the surface's normal from its screen derivatives, turned to the eye
    var n = cross(dx, dy);
    let len = length(n);
    n = select(vec3<f32>(0.0, 0.0, 1.0), n / max(len, 1e-12), len > 1e-9);
    if (dot(n, camera.eye.xyz - in.world) < 0.0) {
        n = -n;
    }
    // what is already bright has little room left: the lights count most in the dark
    let baked = in.color.rgb;
    let room = 1.0 - 0.65 * clamp(dot(baked, vec3<f32>(0.299, 0.587, 0.114)), 0.0, 1.0);
    let added = dynamic_light(in.world, n) * room;
    return vec4<f32>(max(baked * light_grid.look.y + added, vec3<f32>(0.0)), in.color.a);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // derivatives need every pixel of a quad: before anything is discarded
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);
    if (dot(camera.clip.xyz, in.world) < camera.clip.w) {
        discard;
    }
    let s = shade(in, lit_color(in, dx, dy));
    var c = s.color;
    // additive things (glows) are light themselves; the rest is darkened in shadow
    if (material.params.z != 1u) {
        c = vec4<f32>(c.rgb * shadow_light(in.world), c.a);
        // soft highlight shoulder preserves Rayman 3's baked overbright pools
        // without harsh clipping
        let over = max(c.rgb - vec3<f32>(0.9), vec3<f32>(0.0));
        c = vec4<f32>(c.rgb / (vec3<f32>(1.0) + over * 0.25), c.a);
    }
    let fog = fog_amount(in.world);
    switch material.params.z {
        // additive: the blend state adds rgb; alpha scales it; fog hides it
        case 1u: { return vec4<f32>(c.rgb * c.a * (1.0 - fog), 1.0); }
        // alpha: premultiplied for the blend state
        case 2u: {
            let r = s.reflection;
            let rgb = mix(mix(c.rgb, r.rgb, r.a), camera.fog_color.rgb, fog);
            return vec4<f32>(rgb * c.a, c.a * (1.0 - r.a));
        }
        default: { return vec4<f32>(mix(c.rgb, camera.fog_color.rgb, fog), c.a); }
    }
}
