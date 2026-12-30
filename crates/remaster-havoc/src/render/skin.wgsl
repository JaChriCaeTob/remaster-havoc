// GPU Compute Character Skinning (`skin.wgsl`).
//
// Skins and lights rigid, LBS, and volume-preserving Dual-Quaternion-Skinned
// (DQS) character triangles directly from static rest-pose storage buffers into
// `LevelScene::dynamic_buffer` (`GpuVertex`, 56 bytes = 14 u32s) in a single
// compute dispatch — eliminating per-frame CPU vertex skinning, vertex lighting,
// vertex packing, and multi-megabyte PCIe uploads.

struct SkinUniform {
    // x: total_tris, y: draw_count, z/w: unused
    counts: vec4<u32>,
};

struct SkinRestVert {
    pos: vec3<f32>,
    bones_packed: u32,
    normal: vec3<f32>,
    detail: f32,
    weights: vec4<f32>,
};

struct SkinRestCorner {
    vert_idx: u32,
    _pad: u32,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
};

struct GpuSkinBone {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    qr: vec4<f32>,
    qd: vec4<f32>,
    // x: uniform_scale, y: dq_valid (1.0 or 0.0)
    info: vec4<f32>,
};

struct GpuSkinDraw {
    // x: tri_prefix_end, y: corner_base, z: out_base_vert, w: flags
    // flags: bit0=mirrored, bit1=unlit_additive, bit2=use_dqs, bit3=is_skinned,
    //        bit4=is_liquid_glass, bit5=use_vertex_detail
    range: vec4<u32>,
    // x: bone_base, y: bone_count, z: parallel_count, w: point_count
    counts: vec4<u32>,
    diffuse: vec4<f32>,
    // xyz: emissive ambient, w: dim multiplier (1.0 normally)
    ambient: vec4<f32>,
    char_extra: vec4<f32>,
    // xyz: liquid vessel center, w: inv_half_h
    liquid_center_inv_h: vec4<f32>,
    // xy: wobble, z: agitation
    liquid_slosh: vec4<f32>,
    lit_ambient: vec4<f32>,
    lit_par_dir: array<vec4<f32>, 6>,
    lit_par_col: array<vec4<f32>, 6>,
    lit_pt_pos_reach: array<vec4<f32>, 4>,
    lit_pt_col: array<vec4<f32>, 4>,
};

@group(0) @binding(0) var<uniform> params: SkinUniform;
@group(0) @binding(1) var<storage, read> rest_verts: array<SkinRestVert>;
@group(0) @binding(2) var<storage, read> rest_corners: array<SkinRestCorner>;
@group(0) @binding(3) var<storage, read> bones: array<GpuSkinBone>;
@group(0) @binding(4) var<storage, read> draws: array<GpuSkinDraw>;
// Matches `render::level::GpuVertex` (14 u32s = 56 bytes per vertex).
@group(0) @binding(5) var<storage, read_write> out_verts: array<u32>;

fn transform_pos(b: GpuSkinBone, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(b.row0.xyz, v) + b.row0.w,
        dot(b.row1.xyz, v) + b.row1.w,
        dot(b.row2.xyz, v) + b.row2.w,
    );
}

fn transform_vec(b: GpuSkinBone, n: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(b.row0.xyz, n),
        dot(b.row1.xyz, n),
        dot(b.row2.xyz, n),
    );
}

fn safe_normalize_z(v: vec3<f32>) -> vec3<f32> {
    let l2 = dot(v, v);
    if (l2 > 1e-12) {
        return v * inverseSqrt(l2);
    }
    return vec3<f32>(0.0, 0.0, 1.0);
}

fn quat_rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

fn shade_lit(d: GpuSkinDraw, p: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light = d.lit_ambient.xyz;
    let n_par = d.counts.z;
    for (var i = 0u; i < n_par; i++) {
        let ndl = max(dot(normal, d.lit_par_dir[i].xyz), 0.0);
        light += d.lit_par_col[i].xyz * ndl;
    }
    let n_pt = d.counts.w;
    for (var i = 0u; i < n_pt; i++) {
        let pr = d.lit_pt_pos_reach[i];
        let to = pr.xyz - p;
        let len2 = dot(to, to);
        let facing = select(max(dot(normal, to) * inverseSqrt(len2), 0.0), 1.0, len2 < 1e-6);
        light += d.lit_pt_col[i].xyz * (pr.w * facing);
    }
    light = max(light, vec3<f32>(0.0));
    let peak = max(light.x, max(light.y, light.z));
    if (peak > 1.0) {
        let ratio = light / peak;
        let desat = clamp((peak - 1.0) / (peak + 1.5), 0.0, 0.45);
        return clamp(mix(ratio, vec3<f32>(1.0), desat), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return light;
}

fn write_gpu_vertex(
    vi: u32,
    p: vec3<f32>,
    n: vec3<f32>,
    c: vec4<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    wind: vec4<f32>,
) {
    let b = vi * 14u;
    out_verts[b + 0u] = bitcast<u32>(p.x);
    out_verts[b + 1u] = bitcast<u32>(p.y);
    out_verts[b + 2u] = bitcast<u32>(p.z);
    out_verts[b + 3u] = pack2x16float(c.xy);
    out_verts[b + 4u] = pack2x16float(c.zw);
    out_verts[b + 5u] = bitcast<u32>(uv0.x);
    out_verts[b + 6u] = bitcast<u32>(uv0.y);
    out_verts[b + 7u] = bitcast<u32>(uv1.x);
    out_verts[b + 8u] = bitcast<u32>(uv1.y);
    out_verts[b + 9u] = pack2x16float(vec2<f32>(1.0, 1.0));
    out_verts[b + 10u] = pack2x16float(wind.xy);
    out_verts[b + 11u] = pack2x16float(wind.zw);
    out_verts[b + 12u] = pack2x16snorm(n.xy);
    out_verts[b + 13u] = pack2x16snorm(vec2<f32>(n.z, 0.0));
}

fn skin_and_emit(d: GpuSkinDraw, corner: SkinRestCorner, out_vi: u32) {
    let v = rest_verts[corner.vert_idx];
    let flags = d.range.w;
    let is_skinned = (flags & 8u) != 0u;
    let use_dqs = (flags & 4u) != 0u;
    let bone_base = d.counts.x;
    let bone_max = max(d.counts.y, 1u) - 1u;

    var p = vec3<f32>(0.0);
    var n = vec3<f32>(0.0, 0.0, 1.0);

    if (!is_skinned || v.weights.x <= 0.0) {
        let bm = bones[bone_base];
        p = transform_pos(bm, v.pos);
        n = safe_normalize_z(transform_vec(bm, v.normal));
    } else if (v.weights.y <= 0.0) {
        let b0 = min(v.bones_packed & 0xFFu, bone_max);
        let bm = bones[bone_base + b0];
        p = transform_pos(bm, v.pos);
        n = safe_normalize_z(transform_vec(bm, v.normal));
    } else {
        let b0 = min(v.bones_packed & 0xFFu, bone_max);
        let b1 = min((v.bones_packed >> 8u) & 0xFFu, bone_max);
        let b2 = min((v.bones_packed >> 16u) & 0xFFu, bone_max);
        let b3 = min((v.bones_packed >> 24u) & 0xFFu, bone_max);
        let m0 = bones[bone_base + b0];
        let m1 = bones[bone_base + b1];
        let w = v.weights;

        let s0 = m0.info.x;
        var dqs_ok = use_dqs
            && (m0.info.y > 0.5)
            && (m1.info.y > 0.5)
            && (abs(m1.info.x - s0) <= max(s0, m1.info.x) * 0.005);
        var m2 = m0;
        var m3 = m0;
        if (w.z > 0.0) {
            m2 = bones[bone_base + b2];
            dqs_ok = dqs_ok
                && (m2.info.y > 0.5)
                && (abs(m2.info.x - s0) <= max(s0, m2.info.x) * 0.005);
        }
        if (w.w > 0.0) {
            m3 = bones[bone_base + b3];
            dqs_ok = dqs_ok
                && (m3.info.y > 0.5)
                && (abs(m3.info.x - s0) <= max(s0, m3.info.x) * 0.005);
        }

        if (dqs_ok) {
            let r0 = m0.qr;
            var qr = r0 * w.x;
            var qd = m0.qd * w.x;
            var sc = m0.info.x * w.x;

            let s1 = select(w.y, -w.y, dot(r0, m1.qr) < 0.0);
            qr += m1.qr * s1;
            qd += m1.qd * s1;
            sc += m1.info.x * w.y;

            if (w.z > 0.0) {
                let s2 = select(w.z, -w.z, dot(r0, m2.qr) < 0.0);
                qr += m2.qr * s2;
                qd += m2.qd * s2;
                sc += m2.info.x * w.z;
            }
            if (w.w > 0.0) {
                let s3 = select(w.w, -w.w, dot(r0, m3.qr) < 0.0);
                qr += m3.qr * s3;
                qd += m3.qd * s3;
                sc += m3.info.x * w.w;
            }

            let len2 = dot(qr, qr);
            if (len2 > 1e-12) {
                let inv = inverseSqrt(len2);
                qr *= inv;
                qd *= inv;
                let t = 2.0 * (qr.w * qd.xyz - qd.w * qr.xyz + cross(qr.xyz, qd.xyz));
                p = quat_rotate(qr, v.pos * sc) + t;
                n = safe_normalize_z(quat_rotate(qr, v.normal));
            } else {
                dqs_ok = false;
            }
        }
        if (!dqs_ok) {
            var pa = transform_pos(m0, v.pos) * w.x + transform_pos(m1, v.pos) * w.y;
            var na = transform_vec(m0, v.normal) * w.x + transform_vec(m1, v.normal) * w.y;
            if (w.z > 0.0) {
                pa += transform_pos(m2, v.pos) * w.z;
                na += transform_vec(m2, v.normal) * w.z;
            }
            if (w.w > 0.0) {
                pa += transform_pos(m3, v.pos) * w.w;
                na += transform_vec(m3, v.normal) * w.w;
            }
            p = pa;
            n = safe_normalize_z(na);
        }
    }

    let dim = d.ambient.w;
    var color: vec4<f32>;
    if ((flags & 2u) != 0u) {
        color = vec4<f32>(dim, dim, dim, d.diffuse.w);
    } else {
        let light = shade_lit(d, p, n);
        color = vec4<f32>(
            min(d.diffuse.x * light.x + d.ambient.x, 1.45) * dim,
            min(d.diffuse.y * light.y + d.ambient.y, 1.45) * dim,
            min(d.diffuse.z * light.z + d.ambient.z, 1.45) * dim,
            d.diffuse.w,
        );
    }

    var wind = d.char_extra;
    if ((flags & 16u) != 0u) {
        let inv_h = d.liquid_center_inv_h.w;
        let h_norm = clamp((p.z - d.liquid_center_inv_h.z) * inv_h, -1.0, 1.0);
        let slosh_dz = ((p.x - d.liquid_center_inv_h.x) * d.liquid_slosh.x
            + (p.y - d.liquid_center_inv_h.y) * d.liquid_slosh.y) * inv_h;
        wind = vec4<f32>(h_norm, slosh_dz, d.liquid_slosh.z, 1.0);
    } else if ((flags & 32u) != 0u) {
        wind = vec4<f32>(d.char_extra.x, v.detail, d.char_extra.z, d.char_extra.w);
    }

    write_gpu_vertex(out_vi, p, n, color, corner.uv0, corner.uv1, wind);
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ti = gid.x;
    if (ti >= params.counts.x || params.counts.y == 0u) {
        return;
    }
    // Binary search cumulative triangle prefix to locate this triangle's draw.
    var lo = 0u;
    var hi = params.counts.y - 1u;
    while (lo < hi) {
        let mid = (lo + hi) >> 1u;
        if (draws[mid].range.x <= ti) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let d = draws[lo];
    let tri_start = select(0u, draws[lo - 1u].range.x, lo > 0u);
    let local_tri = ti - tri_start;
    let c_base = d.range.y + local_tri * 3u;
    let o_base = d.range.z + local_tri * 3u;
    let mirrored = (d.range.w & 1u) != 0u;

    let c0 = rest_corners[c_base + 0u];
    let c1 = rest_corners[c_base + 1u];
    let c2 = rest_corners[c_base + 2u];
    skin_and_emit(d, c0, o_base + 0u);
    if (mirrored) {
        skin_and_emit(d, c2, o_base + 1u);
        skin_and_emit(d, c1, o_base + 2u);
    } else {
        skin_and_emit(d, c1, o_base + 1u);
        skin_and_emit(d, c2, o_base + 2u);
    }
}
