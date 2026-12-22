// GPU Distance-Adaptive Static Geometry Normal Displacement Tessellator.
//
// Dispatched with 1 workgroup (64 threads) per nearby qualifying high-relief
// base triangle. Each triangle expands to a crack-free canonical edge-snapped
// `m × m` barycentric grid (`m <= 12`, up to 144 sub-tris, `~0.22u` spacing),
// sampling `tex0` directly on the GPU via `@group(1)` (`Material` bind group)
// to physically sculpt individual bricks, stone blocks, mortar seams, carvings,
// cobblestones, bark ridges, and wooden planks along welded smooth normals —
// with zero cracks, zero T-junctions, and smooth world-space fade to `0` at
// creases, UV/material seams, and the distance LOD boundary (`13..20u`).

struct DispInputTri {
    // xyz: position, w: v_lock (1.0 locked to 0 disp, 0.0 free)
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    // Packed snorm16 normals + edge locks:
    // wn01: [wn0.xy, (wn0.z, el01), wn1.xy, (wn1.z, el12)]
    wn01: vec4<u32>,
    // wn2_sn0: [wn2.xy, (wn2.z, el20), sn0.xy, (sn0.z, 0)]
    wn2_sn0: vec4<u32>,
    // sn12: [sn1.xy, (sn1.z, 0), sn2.xy, (sn2.z, 0)]
    sn12: vec4<u32>,
    // [alt0, alt1, alt2, amp_world]
    alts_amp: vec4<f32>,
    // xy: uv0, zw: uv1
    uv0: vec4<f32>,
    uv1: vec4<f32>,
    uv2: vec4<f32>,
    // Packed RGBA f16 colors: (r,g), (b,a) for v0, v1
    col01: vec4<u32>,
    // xy: packed RGBA f16 col2, z: packed f16 (w0_0, w1_0), w: packed f16 (w0_1, w1_1)
    col2_w01: vec4<u32>,
    // x: packed f16 (w0_2, w1_2), y: output base vertex offset inside chunk,
    // z: s01 | (s12 << 8) | (s20 << 16) | (m << 24), w: reserved
    w2_info: vec4<u32>,
};

struct DispParams {
    // xyz: camera eye world position, w: fade_end (e.g. 20.0)
    eye_fade: vec4<f32>,
    // x: fade_start (e.g. 13.0), y: seam_taper_world (e.g. 0.24), z: normal_gain, w: unused
    taper: vec4<f32>,
    // x: input tri start index in in_tris, y: input tri count, z: output base vertex offset in out_verts, w: max output verts
    counts: vec4<u32>,
};

// Reuses the exact renderer `@group(1)` material bind group (`tex0` + `samp0`).
struct Material {
    scroll: vec4<f32>,
    params: vec4<u32>,
    water: vec4<f32>,
    water2: vec4<f32>,
    wind: vec4<f32>,
    offset: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: DispParams;
@group(0) @binding(1) var<storage, read> in_tris: array<DispInputTri>;
// Matches `render::level::GpuVertex` (14 u32s = 56 bytes per vertex).
@group(0) @binding(2) var<storage, read_write> out_verts: array<u32>;

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var tex0: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;

struct DispSample {
    p: vec3<f32>,
    n: vec3<f32>,
    c: vec4<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    w: vec2<f32>,
};

// Maximum barycentric grid vertices for `m <= 12`: (13 * 14) / 2 = 91.
var<workgroup> wg_grid: array<DispSample, 91>;

fn p_lt(a: vec3<f32>, b: vec3<f32>) -> bool {
    if (a.x != b.x) { return a.x < b.x; }
    if (a.y != b.y) { return a.y < b.y; }
    return a.z < b.z;
}

fn row_start(j: u32, m: u32) -> u32 {
    return (j * (2u * m + 3u - j)) >> 1u;
}

fn sample_luma(uv: vec2<f32>, lod: f32) -> f32 {
    let rgb = textureSampleLevel(tex0, samp0, uv, lod).rgb;
    let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
    return clamp((luma - 0.14) * 1.24, 0.0, 1.0);
}

fn unpack_col(lo: u32, hi: u32) -> vec4<f32> {
    let rg = unpack2x16float(lo);
    let ba = unpack2x16float(hi);
    return vec4<f32>(rg.x, rg.y, ba.x, ba.y);
}

fn unpack_n4(lo: u32, hi: u32) -> vec4<f32> {
    let xy = unpack2x16snorm(lo);
    let zw = unpack2x16snorm(hi);
    let n = vec3<f32>(xy.x, xy.y, zw.x);
    let nl = length(n);
    return vec4<f32>(select(vec3<f32>(0.0, 0.0, 1.0), n / nl, nl > 1e-5), zw.y);
}

fn write_gpu_vertex(vi: u32, s: DispSample) {
    let b = vi * 14u;
    out_verts[b + 0u] = bitcast<u32>(s.p.x);
    out_verts[b + 1u] = bitcast<u32>(s.p.y);
    out_verts[b + 2u] = bitcast<u32>(s.p.z);
    out_verts[b + 3u] = pack2x16float(s.c.xy);
    out_verts[b + 4u] = pack2x16float(s.c.zw);
    out_verts[b + 5u] = bitcast<u32>(s.uv0.x);
    out_verts[b + 6u] = bitcast<u32>(s.uv0.y);
    out_verts[b + 7u] = bitcast<u32>(s.uv1.x);
    out_verts[b + 8u] = bitcast<u32>(s.uv1.y);
    out_verts[b + 9u] = pack2x16float(s.w);
    out_verts[b + 10u] = 0u;
    out_verts[b + 11u] = 0u;
    out_verts[b + 12u] = pack2x16snorm(s.n.xy);
    out_verts[b + 13u] = pack2x16snorm(vec2<f32>(s.n.z, 0.0));
}

// Computes exact dual tangent vectors `(grad_u, grad_v)` on the base triangle
// so displaced vertex normals match the physical 3D slope even on stretched UVs.
fn tri_dual_basis(
    p0: vec3<f32>,
    p1: vec3<f32>,
    p2: vec3<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    n_ref: vec3<f32>,
) -> mat2x3<f32> {
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let d1 = uv1 - uv0;
    let d2 = uv2 - uv0;
    let det_uv = d1.x * d2.y - d1.y * d2.x;
    if (abs(det_uv) < 1e-8) {
        return mat2x3<f32>(vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let inv_det = 1.0 / det_uv;
    let t_raw = (e1 * d2.y - e2 * d1.y) * inv_det;
    let b_raw = (e2 * d1.x - e1 * d2.x) * inv_det;
    let t_ortho = t_raw - n_ref * dot(t_raw, n_ref);
    let b_ortho = b_raw - n_ref * dot(b_raw, n_ref);
    let g00 = dot(t_ortho, t_ortho);
    let g01 = dot(t_ortho, b_ortho);
    let g11 = dot(b_ortho, b_ortho);
    let gdet = g00 * g11 - g01 * g01;
    if (g00 < 1e-5 || g11 < 1e-5 || gdet < max(g00 * g11 * 0.02, 1e-7)) {
        return mat2x3<f32>(vec3<f32>(0.0), vec3<f32>(0.0));
    }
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
    return mat2x3<f32>(grad_u, grad_v);
}

@compute @workgroup_size(64)
fn cs_main(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let local_ti = wid.x;
    if (local_ti >= params.counts.y) {
        return;
    }
    let tri = in_tris[params.counts.x + local_ti];
    let packed_s = tri.w2_info.z;
    let s01 = max(packed_s & 0xffu, 1u);
    let s12 = max((packed_s >> 8u) & 0xffu, 1u);
    let s20 = max((packed_s >> 16u) & 0xffu, 1u);
    let m_req = max((packed_s >> 24u) & 0xffu, 1u);
    let m = min(max(max(s01, s12), max(s20, m_req)), 12u);

    let p0 = tri.p0.xyz;
    let p1 = tri.p1.xyz;
    let p2 = tri.p2.xyz;
    let vl0 = tri.p0.w;
    let vl1 = tri.p1.w;
    let vl2 = tri.p2.w;

    let wn0_e = unpack_n4(tri.wn01.x, tri.wn01.y);
    let wn1_e = unpack_n4(tri.wn01.z, tri.wn01.w);
    let wn2_e = unpack_n4(tri.wn2_sn0.x, tri.wn2_sn0.y);
    let wn0 = wn0_e.xyz;
    let wn1 = wn1_e.xyz;
    let wn2 = wn2_e.xyz;
    let el01 = wn0_e.w;
    let el12 = wn1_e.w;
    let el20 = wn2_e.w;

    let sn0 = unpack_n4(tri.wn2_sn0.z, tri.wn2_sn0.w).xyz;
    let sn1 = unpack_n4(tri.sn12.x, tri.sn12.y).xyz;
    let sn2 = unpack_n4(tri.sn12.z, tri.sn12.w).xyz;
    let alt0 = tri.alts_amp.x;
    let alt1 = tri.alts_amp.y;
    let alt2 = tri.alts_amp.z;
    let amp_base = tri.alts_amp.w;

    let c0 = unpack_col(tri.col01.x, tri.col01.y);
    let c1 = unpack_col(tri.col01.z, tri.col01.w);
    let c2 = unpack_col(tri.col2_w01.x, tri.col2_w01.y);
    let w0 = unpack2x16float(tri.col2_w01.z);
    let w1 = unpack2x16float(tri.col2_w01.w);
    let w2 = unpack2x16float(tri.w2_info.x);

    let uv0_0 = tri.uv0.xy;
    let uv0_1 = tri.uv1.xy;
    let uv0_2 = tri.uv2.xy;
    let uv1_0 = tri.uv0.zw;
    let uv1_1 = tri.uv1.zw;
    let uv1_2 = tri.uv2.zw;

    let fn_raw = cross(p1 - p0, p2 - p0);
    let fn_len = length(fn_raw);
    let fn_n = select(vec3<f32>(0.0, 0.0, 1.0), fn_raw / fn_len, fn_len > 1e-6);
    let dual = tri_dual_basis(p0, p1, p2, uv0_0, uv0_1, uv0_2, fn_n);
    let grad_u = dual[0];
    let grad_v = dual[1];

    let tex_sz = max(vec2<f32>(textureDimensions(tex0)), vec2<f32>(1.0));
    let sample_lod = 0.80;
    let step_uv = clamp((exp2(sample_lod) * 1.15) / tex_sz, vec2<f32>(0.0015), vec2<f32>(0.035));

    let eye = params.eye_fade.xyz;
    let fade_start = params.taper.x;
    let fade_end = params.eye_fade.w;
    let seam_taper = params.taper.y;
    let normal_gain = params.taper.z;

    // Phase 1: Evaluate all `(m+1)*(m+2)/2` unique grid vertices in parallel into workgroup shared memory.
    let num_verts = ((m + 1u) * (m + 2u)) >> 1u;
    for (var vi = lid.x; vi < num_verts; vi += 64u) {
        let vrem = num_verts - 1u - vi;
        var vr = u32(floor((sqrt(f32(8u * vrem + 1u)) - 1.0) * 0.5));
        if (((vr + 1u) * (vr + 2u)) >> 1u <= vrem) {
            vr += 1u;
        }
        if ((vr * (vr + 1u)) >> 1u > vrem) {
            vr -= 1u;
        }
        let j = m - vr;
        let i = vrem - ((vr * (vr + 1u)) >> 1u);
        let k = m - i - j;

        var pos: vec3<f32>;
        var wn: vec3<f32>;
        var sn: vec3<f32>;
        var col: vec4<f32>;
        var uv0_v: vec2<f32>;
        var uv1_v: vec2<f32>;
        var lw: vec2<f32>;
        var mask = 1.0;

        if (i == 0u && j == 0u) {
            pos = p0; wn = wn0; sn = sn0; col = c0; uv0_v = uv0_0; uv1_v = uv1_0; lw = w0;
            mask = select(1.0, 0.0, vl0 > 0.5);
        } else if (i == m && j == 0u) {
            pos = p1; wn = wn1; sn = sn1; col = c1; uv0_v = uv0_1; uv1_v = uv1_1; lw = w1;
            mask = select(1.0, 0.0, vl1 > 0.5);
        } else if (i == 0u && j == m) {
            pos = p2; wn = wn2; sn = sn2; col = c2; uv0_v = uv0_2; uv1_v = uv1_2; lw = w2;
            mask = select(1.0, 0.0, vl2 > 0.5);
        } else if (j == 0u) {
            let fwd = p_lt(p0, p1);
            let idx = select(m - i, i, fwd);
            let q = (idx * s01 + (m >> 1u)) / m;
            let t = f32(q) / f32(s01);
            let pa = select(p1, p0, fwd);
            let pb = select(p0, p1, fwd);
            let wna = select(wn1, wn0, fwd);
            let wnb = select(wn0, wn1, fwd);
            let sna = select(sn1, sn0, fwd);
            let snb = select(sn0, sn1, fwd);
            let ca = select(c1, c0, fwd);
            let cb = select(c0, c1, fwd);
            let uva = select(uv0_1, uv0_0, fwd);
            let uvb = select(uv0_0, uv0_1, fwd);
            let uv1a = select(uv1_1, uv1_0, fwd);
            let uv1b = select(uv1_0, uv1_1, fwd);
            let lwa = select(w1, w0, fwd);
            let lwb = select(w0, w1, fwd);
            let vla = select(vl1, vl0, fwd);
            let vlb = select(vl0, vl1, fwd);
            pos = mix(pa, pb, t);
            let wn_m = mix(wna, wnb, t);
            wn = select(wna, normalize(wn_m), length(wn_m) > 1e-5);
            let sn_m = mix(sna, snb, t);
            sn = select(sna, normalize(sn_m), length(sn_m) > 1e-5);
            col = mix(ca, cb, t);
            uv0_v = mix(uva, uvb, t);
            uv1_v = mix(uv1a, uv1b, t);
            lw = mix(lwa, lwb, t);
            if (el01 > 0.5) {
                mask = 0.0;
            } else {
                let elen = length(pb - pa);
                if (vla > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, t * elen)); }
                if (vlb > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, (1.0 - t) * elen)); }
            }
        } else if (k == 0u) {
            let fwd = p_lt(p1, p2);
            let idx = select(m - j, j, fwd);
            let q = (idx * s12 + (m >> 1u)) / m;
            let t = f32(q) / f32(s12);
            let pa = select(p2, p1, fwd);
            let pb = select(p1, p2, fwd);
            let wna = select(wn2, wn1, fwd);
            let wnb = select(wn1, wn2, fwd);
            let sna = select(sn2, sn1, fwd);
            let snb = select(sn1, sn2, fwd);
            let ca = select(c2, c1, fwd);
            let cb = select(c1, c2, fwd);
            let uva = select(uv0_2, uv0_1, fwd);
            let uvb = select(uv0_1, uv0_2, fwd);
            let uv1a = select(uv1_2, uv1_1, fwd);
            let uv1b = select(uv1_1, uv1_2, fwd);
            let lwa = select(w2, w1, fwd);
            let lwb = select(w1, w2, fwd);
            let vla = select(vl2, vl1, fwd);
            let vlb = select(vl1, vl2, fwd);
            pos = mix(pa, pb, t);
            let wn_m = mix(wna, wnb, t);
            wn = select(wna, normalize(wn_m), length(wn_m) > 1e-5);
            let sn_m = mix(sna, snb, t);
            sn = select(sna, normalize(sn_m), length(sn_m) > 1e-5);
            col = mix(ca, cb, t);
            uv0_v = mix(uva, uvb, t);
            uv1_v = mix(uv1a, uv1b, t);
            lw = mix(lwa, lwb, t);
            if (el12 > 0.5) {
                mask = 0.0;
            } else {
                let elen = length(pb - pa);
                if (vla > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, t * elen)); }
                if (vlb > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, (1.0 - t) * elen)); }
            }
        } else if (i == 0u) {
            let fwd = p_lt(p2, p0);
            let idx = select(m - k, k, fwd);
            let q = (idx * s20 + (m >> 1u)) / m;
            let t = f32(q) / f32(s20);
            let pa = select(p0, p2, fwd);
            let pb = select(p2, p0, fwd);
            let wna = select(wn0, wn2, fwd);
            let wnb = select(wn2, wn0, fwd);
            let sna = select(sn0, sn2, fwd);
            let snb = select(sn2, sn0, fwd);
            let ca = select(c0, c2, fwd);
            let cb = select(c2, c0, fwd);
            let uva = select(uv0_0, uv0_2, fwd);
            let uvb = select(uv0_2, uv0_0, fwd);
            let uv1a = select(uv1_0, uv1_2, fwd);
            let uv1b = select(uv1_2, uv1_0, fwd);
            let lwa = select(w0, w2, fwd);
            let lwb = select(w2, w0, fwd);
            let vla = select(vl0, vl2, fwd);
            let vlb = select(vl2, vl0, fwd);
            pos = mix(pa, pb, t);
            let wn_m = mix(wna, wnb, t);
            wn = select(wna, normalize(wn_m), length(wn_m) > 1e-5);
            let sn_m = mix(sna, snb, t);
            sn = select(sna, normalize(sn_m), length(sn_m) > 1e-5);
            col = mix(ca, cb, t);
            uv0_v = mix(uva, uvb, t);
            uv1_v = mix(uv1a, uv1b, t);
            lw = mix(lwa, lwb, t);
            if (el20 > 0.5) {
                mask = 0.0;
            } else {
                let elen = length(pb - pa);
                if (vla > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, t * elen)); }
                if (vlb > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, (1.0 - t) * elen)); }
            }
        } else {
            let inv_m = 1.0 / f32(m);
            let b0 = f32(k) * inv_m;
            let b1 = f32(i) * inv_m;
            let b2 = f32(j) * inv_m;
            pos = p0 * b0 + p1 * b1 + p2 * b2;
            let wn_m = wn0 * b0 + wn1 * b1 + wn2 * b2;
            wn = select(wn0, normalize(wn_m), length(wn_m) > 1e-5);
            let sn_m = sn0 * b0 + sn1 * b1 + sn2 * b2;
            sn = select(sn0, normalize(sn_m), length(sn_m) > 1e-5);
            col = c0 * b0 + c1 * b1 + c2 * b2;
            uv0_v = uv0_0 * b0 + uv0_1 * b1 + uv0_2 * b2;
            uv1_v = uv1_0 * b0 + uv1_1 * b1 + uv1_2 * b2;
            lw = w0 * b0 + w1 * b1 + w2 * b2;
            if (el01 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, b2 * alt2)); }
            if (el12 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, b0 * alt0)); }
            if (el20 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, b1 * alt1)); }
            if (vl0 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, length(pos - p0))); }
            if (vl1 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, length(pos - p1))); }
            if (vl2 > 0.5) { mask = min(mask, smoothstep(0.0, seam_taper, length(pos - p2))); }
        }

        // Smooth world-space distance taper: guarantees zero displacement along the
        // `fade_end` outer ring where displaced chunks meet static distant chunks.
        let dist_eye = length(pos - eye);
        let dist_fade = 1.0 - smoothstep(fade_start, fade_end, dist_eye);
        let floor_scale = 1.0 - 0.35 * smoothstep(0.65, 0.90, abs(wn.z));
        let eff_amp = amp_base * mask * dist_fade * floor_scale;

        var n_out = sn;
        if (eff_amp > 1e-4) {
            let uv_s = uv0_v + material.offset.xy;
            let hc = sample_luma(uv_s, sample_lod);
            let hup = sample_luma(uv_s + vec2<f32>(step_uv.x, 0.0), sample_lod);
            let hum = sample_luma(uv_s - vec2<f32>(step_uv.x, 0.0), sample_lod);
            let hvp = sample_luma(uv_s + vec2<f32>(0.0, step_uv.y), sample_lod);
            let hvm = sample_luma(uv_s - vec2<f32>(0.0, step_uv.y), sample_lod);
            let h_smooth = hc * 0.40 + (hup + hum + hvp + hvm) * 0.15;
            pos += wn * ((h_smooth - 0.5) * eff_amp);

            let dh_du = (hup - hum) / (2.0 * step_uv.x);
            let dh_dv = (hvp - hvm) / (2.0 * step_uv.y);
            let slope = (grad_u * dh_du + grad_v * dh_dv) * (eff_amp * normal_gain);
            let slen = length(slope);
            let clamped = select(slope, slope * (0.85 / slen), slen > 0.85);
            n_out = normalize(sn - clamped);
        }

        wg_grid[row_start(j, m) + i] = DispSample(pos, n_out, col, uv0_v, uv1_v, lw);
    }

    workgroupBarrier();

    // Phase 2: Emit `m * m` sub-triangles in parallel into `out_verts`.
    let sub_tris = m * m;
    let out_base = params.counts.z + tri.w2_info.y;
    for (var st = lid.x; st < sub_tris; st += 64u) {
        let out_v = out_base + st * 3u;
        if (out_v + 3u > params.counts.w) {
            continue;
        }
        let rem = sub_tris - 1u - st;
        var r = u32(floor(sqrt(f32(rem) + 0.001)));
        if ((r + 1u) * (r + 1u) <= rem) {
            r += 1u;
        }
        if (r * r > rem) {
            r -= 1u;
        }
        let j = m - 1u - r;
        let local = rem - r * r;
        let i = local >> 1u;
        let is_down = (local & 1u) == 1u;

        let r0 = row_start(j, m);
        let r1 = row_start(j + 1u, m);
        var a: DispSample;
        var b: DispSample;
        var c: DispSample;
        if (!is_down) {
            a = wg_grid[r0 + i];
            b = wg_grid[r0 + i + 1u];
            c = wg_grid[r1 + i];
        } else {
            a = wg_grid[r0 + i + 1u];
            b = wg_grid[r1 + i + 1u];
            c = wg_grid[r1 + i];
        }
        write_gpu_vertex(out_v + 0u, a);
        write_gpu_vertex(out_v + 1u, b);
        write_gpu_vertex(out_v + 2u, c);
    }
}
