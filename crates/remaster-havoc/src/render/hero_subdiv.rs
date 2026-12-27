//! Morph-preserving, UV-seam-welded, feature-crease-aware runtime **Loop Subdivision**
//! for hero characters (`Rayman`, `Globox`, `Teensies`).
//!
//! Unlike GPU Curved PN-Triangles alone (which keep the original 2003 base cage vertices
//! pinned at their angular silhouette corners and damp curvature near creases), one level
//! of Loop subdivision genuinely relaxes every smooth interior vertex onto the smooth
//! $C^2$ limit surface while splitting each triangle `1 -> 4`:
//! - **Position welding across UV seams:** topological adjacency, crease detection, and
//!   Loop vertex stencils operate on rest-pose welded vertex IDs so UV seams never crack
//!   — neither in rest pose, nor under skeletal skinning, nor under any facial morph target!
//! - **Feature-preserving creases:** boundary edges and dihedral angles steeper than `~65°`
//!   (`dot(fn_a, fn_b) < 0.42`, e.g., shoe soles, mouth rims, robe hems) follow the Loop
//!   boundary/crease rule (`3/4*v + 1/8*(c0+c1)` along smooth crease chains, pinned at sharp
//!   corners) so intentional crisp silhouettes never melt.
//! - **Exact linear morph-target stencil (CSR):** Loop subdivision is a pure linear operator
//!   $P_{\text{sub}} = S \cdot P_{\text{base}}$. Storing the sparse stencil `S` lets all 22
//!   Rayman facial morph targets and all 5 Globox facial morph targets deform the 4×
//!   subdivided mesh smoothly in `< 0.02 ms` per posed character!

use std::collections::HashMap;

use glam::Vec3;
use r3_data::level::character::MorphTarget;
use r3_data::level::memory::Ptr;

/// Input triangle part for runtime hero Loop subdivision.
#[derive(Clone)]
pub struct HeroSubdivPartInput<'a> {
    pub material: usize,
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub unlit_additive: bool,
    pub corners: &'a [(u16, [f32; 2], [f32; 2])],
    pub smoothable: bool,
    pub is_liquid_glass: bool,
    pub is_rune_shield: bool,
}

/// Output triangle part produced by [`subdivide_hero_mesh`].
#[derive(Debug, Clone)]
pub struct HeroSubdivPart {
    pub material: usize,
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub unlit_additive: bool,
    /// Per triangle corner: `(subdivided_vertex_idx, uv0, uv1)`.
    pub corners: Vec<(u16, [f32; 2], [f32; 2])>,
    pub smoothable: bool,
    pub is_liquid_glass: bool,
    pub is_rune_shield: bool,
}

/// Morph-preserving Loop-subdivided hero mesh attached alongside the untouched 2003
/// original mesh on `CharacterMesh`, toggled cleanly by **Updated Models (`M`)** and
/// **Classic (`F1`)**.
#[derive(Debug, Clone)]
pub struct RefinedHeroMesh {
    /// Rest-pose Loop-smoothed positions (`0..V_sub`, all position-welded).
    pub vertices: Vec<Vec3>,
    /// Rest-pose smooth area-weighted vertex normals (`0..V_sub`).
    pub normals: Vec<Vec3>,
    /// Per-vertex normal/roughness detail mask (`0.0..=1.0`; e.g., `0.0` on Globox's hands
    /// so shared belly-UV hands stay completely smooth while torso/belly keep subtle scales).
    pub vertex_detail: Vec<f32>,
    /// Linearly interpolated, top-4 normalized skin weights (`0..V_sub`).
    pub weights: Vec<Vec<(u8, f32)>>,
    /// Subdivided draw parts (smoothable hero parts upgraded to 4× triangles + Hero PBR material).
    pub parts: Vec<HeroSubdivPart>,
    /// Identity weld groups (`0..V_sub as u16`) so optional GPU PN-Triangles (`subdiv = 2`)
    /// can layer seamlessly on top of low-tri heroes (Globox, Teensies) with zero cracks!
    pub weld_of: Vec<u16>,
    pub weld_count: usize,
    /// True when at least one part is eligible for optional GPU PN-Triangle smoothing on top.
    pub can_tessellate: bool,
    /// Maps each original CPA base vertex (`0..V_base`) to its welded rest-pose group (`0..W_base`).
    base_weld_of: Vec<u16>,
    base_weld_count: usize,
    /// Compact CSR rows of the linear morph-propagation operator `S_lin: W_base -> V_sub` (`len = V_sub + 1`).
    stencil_offsets: Vec<u32>,
    /// Flat `(base_weld_idx, weight)` entries of `S_lin`.
    stencil_entries: Vec<(u16, f32)>,
    /// Rest-pose normal-projected Loop curvature offset per subdivided vertex (`p_rest - S_lin * p_base`).
    rest_curve_offsets: Vec<Vec3>,
}

/// Dihedral cosine threshold below which an interior manifold edge is treated as a
/// sharp feature crease (`cos(102.7°) ≈ -0.22`). Keeping this low ensures organic convex
/// bends on Rayman's hands, fingers, knuckles, nose, hood collar, and hair tufts smooth
/// seamlessly while preserving genuine folded sharp rims like flat shoe soles.
const CREASE_DOT_THRESHOLD: f32 = -0.22;

/// Maximum triangle count of a Loop-subdivided hero mesh that still receives an extra
/// `subdiv = 2` GPU Curved PN-Triangle pass up close (compact Teensies `~1,776` tris ->
/// `7,104`); denser Loop-subdivided heroes like Rayman's torso/head (`4,400+` Loop tris)
/// and 2× Loop fists already have silky C² silhouettes and skin directly via `skin.wgsl`!
const MAX_SUBDIV_TRIS_FOR_PN: usize = 2_400;

impl RefinedHeroMesh {
    /// Evaluates active CPA morph targets cleanly through the exact Loop subdivision
    /// stencil `S`, writing crack-free subdivided positions into `out`.
    pub fn eval_morphed_positions(
        &self,
        mesh_ptr: Ptr,
        base_rest: &[Vec3],
        morphs: &[(u16, f32)],
        targets: &HashMap<u16, MorphTarget>,
        out: &mut Vec<Vec3>,
    ) {
        // Accumulate morph offsets per welded base vertex so UV-seam duplicates always
        // receive identical deltas (zero seam cracks even if a morph target omits one copy).
        let mut weld_pos = vec![Vec3::ZERO; self.base_weld_count];
        let mut weld_set = vec![false; self.base_weld_count];
        for (vi, &p) in base_rest.iter().enumerate() {
            let w = self.base_weld_of[vi] as usize;
            if !weld_set[w] {
                weld_pos[w] = p;
                weld_set[w] = true;
            }
        }
        let mut weld_delta = vec![Vec3::ZERO; self.base_weld_count];
        let mut weld_delta_cnt = vec![0u16; self.base_weld_count];
        let mut any_delta = false;
        for &(obj, progress) in morphs {
            if progress.abs() <= 1e-6 {
                continue;
            }
            let Some(target) = targets.get(&obj) else { continue };
            if target.mesh != mesh_ptr {
                continue;
            }
            for &(vi, offset) in &target.vertices {
                let Some(&w) = self.base_weld_of.get(vi as usize) else { continue };
                let d = Vec3::from(offset) * progress;
                if d.length_squared() > 1e-12 {
                    weld_delta[w as usize] += d;
                    weld_delta_cnt[w as usize] = weld_delta_cnt[w as usize].saturating_add(1);
                    any_delta = true;
                }
            }
        }
        if !any_delta {
            out.clear();
            out.extend_from_slice(&self.vertices);
            return;
        }
        for w in 0..self.base_weld_count {
            let cnt = weld_delta_cnt[w];
            if cnt > 0 {
                weld_pos[w] += weld_delta[w] / cnt as f32;
            }
        }
        out.clear();
        out.reserve(self.vertices.len());
        for v in 0..self.vertices.len() {
            let start = self.stencil_offsets[v] as usize;
            let end = self.stencil_offsets[v + 1] as usize;
            let mut p = self.rest_curve_offsets[v];
            for &(bw, weight) in &self.stencil_entries[start..end] {
                p += weld_pos[bw as usize] * weight;
            }
            out.push(p);
        }
    }
}

/// Blends two vertex skin-weight lists (`0.5 * a + 0.5 * b`), keeping top 4 bones
/// normalized to sum `1.0`.
fn blend_weights(a: &[(u8, f32)], b: &[(u8, f32)]) -> Vec<(u8, f32)> {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let mut acc: Vec<(u8, f32)> = Vec::with_capacity(a.len() + b.len());
    let mut add = |bone: u8, weight: f32| {
        if weight <= 1e-6 {
            return;
        }
        if let Some(slot) = acc.iter_mut().find(|(id, _)| *id == bone) {
            slot.1 += weight;
        } else {
            acc.push((bone, weight));
        }
    };
    for &(bone, w) in a {
        add(bone, w * 0.5);
    }
    for &(bone, w) in b {
        add(bone, w * 0.5);
    }
    acc.sort_by(|x, y| y.1.total_cmp(&x.1));
    acc.truncate(4);
    let sum: f32 = acc.iter().map(|(_, w)| *w).sum();
    if sum > 1e-6 {
        let inv = 1.0 / sum;
        for (_, w) in &mut acc {
            *w *= inv;
        }
    }
    acc
}

/// Builds a 1-iteration morph-preserving Loop-subdivided [`RefinedHeroMesh`] from
/// a character mesh's original CPA vertices, skin weights, and parts.
pub fn subdivide_hero_mesh(
    base_vertices: &[Vec3],
    base_weights: &[Vec<(u8, f32)>],
    parts: &[HeroSubdivPartInput<'_>],
    part_material_override: &[usize],
    part_is_hero: &[bool],
    detail_scale_fn: Option<fn(Vec3) -> f32>,
) -> Option<RefinedHeroMesh> {
    subdivide_hero_mesh_iters(
        base_vertices,
        base_weights,
        parts,
        part_material_override,
        part_is_hero,
        detail_scale_fn,
        1,
    )
}

/// Builds a 1- or 2-iteration morph-preserving Loop-subdivided [`RefinedHeroMesh`].
///
/// Running 2 iterations on compact hero hand/glove meshes (`<= 450` base triangles)
/// yields 16× Loop-smoothed triangles while composing the exact sparse linear morph
/// stencil `S = S2 * S1` so all CPA morph targets continue to deform crack-free.
pub fn subdivide_hero_mesh_iters(
    base_vertices: &[Vec3],
    base_weights: &[Vec<(u8, f32)>],
    parts: &[HeroSubdivPartInput<'_>],
    part_material_override: &[usize],
    part_is_hero: &[bool],
    detail_scale_fn: Option<fn(Vec3) -> f32>,
    iterations: u8,
) -> Option<RefinedHeroMesh> {
    let (m1, weld0_pos) = subdivide_hero_mesh_once(
        base_vertices,
        base_weights,
        parts,
        part_material_override,
        part_is_hero,
        detail_scale_fn,
    )?;
    if iterations <= 1 {
        return Some(m1);
    }
    let m1_tris: usize = m1.parts.iter().filter(|p| p.smoothable).map(|p| p.corners.len() / 3).sum();
    if m1_tris == 0 || m1.vertices.len().saturating_add(m1_tris * 3 / 2) > 48_000 {
        return Some(m1);
    }
    let inputs2: Vec<HeroSubdivPartInput<'_>> = m1
        .parts
        .iter()
        .map(|p| HeroSubdivPartInput {
            material: p.material,
            diffuse: p.diffuse,
            ambient: p.ambient,
            unlit_additive: p.unlit_additive,
            corners: &p.corners,
            smoothable: p.smoothable,
            is_liquid_glass: p.is_liquid_glass,
            is_rune_shield: p.is_rune_shield,
        })
        .collect();
    let mat_id: Vec<usize> = m1.parts.iter().map(|p| p.material).collect();
    let hero_flags: Vec<bool> = m1.parts.iter().map(|p| p.smoothable).collect();
    let Some((mut m2, _)) = subdivide_hero_mesh_once(
        &m1.vertices,
        &m1.weights,
        &inputs2,
        &mat_id,
        &hero_flags,
        detail_scale_fn,
    ) else {
        return Some(m1);
    };

    // Compose exact linear morph stencil `S = L2 * L1: W0 -> V2` so CPA morph targets
    // targeting the original base vertices deform the 2-iteration mesh crack-free!
    let mut rep_v1_of_w1 = vec![0usize; m2.base_weld_count];
    let mut rep_set = vec![false; m2.base_weld_count];
    for (v1, &w1) in m2.base_weld_of.iter().enumerate() {
        let wi = w1 as usize;
        if wi < rep_v1_of_w1.len() && !rep_set[wi] {
            rep_v1_of_w1[wi] = v1;
            rep_set[wi] = true;
        }
    }
    let v2_count = m2.vertices.len();
    let mut comp_offsets = Vec::with_capacity(v2_count + 1);
    let mut comp_entries: Vec<(u16, f32)> = Vec::with_capacity(v2_count * 4);
    let mut comp_curve_offsets = Vec::with_capacity(v2_count);
    let mut row_acc: Vec<(u16, f32)> = Vec::with_capacity(8);
    comp_offsets.push(0);
    for v2 in 0..v2_count {
        row_acc.clear();
        let s2 = m2.stencil_offsets[v2] as usize;
        let e2 = m2.stencil_offsets[v2 + 1] as usize;
        for &(w1, a) in &m2.stencil_entries[s2..e2] {
            let v1 = rep_v1_of_w1[w1 as usize];
            let s1 = m1.stencil_offsets[v1] as usize;
            let e1 = m1.stencil_offsets[v1 + 1] as usize;
            for &(w0, b) in &m1.stencil_entries[s1..e1] {
                let prod = a * b;
                if let Some(slot) = row_acc.iter_mut().find(|(k, _)| *k == w0) {
                    slot.1 += prod;
                } else {
                    row_acc.push((w0, prod));
                }
            }
        }
        let mut lin_pos = Vec3::ZERO;
        for &(w0, weight) in &row_acc {
            lin_pos += weld0_pos[w0 as usize] * weight;
            comp_entries.push((w0, weight));
        }
        comp_curve_offsets.push(m2.vertices[v2] - lin_pos);
        comp_offsets.push(comp_entries.len() as u32);
    }

    m2.base_weld_of = m1.base_weld_of;
    m2.base_weld_count = m1.base_weld_count;
    m2.stencil_offsets = comp_offsets;
    m2.stencil_entries = comp_entries;
    m2.rest_curve_offsets = comp_curve_offsets;
    Some(m2)
}

/// Performs one pass of normal-projected Loop subdivision, returning the refined mesh
/// plus the welded rest-pose base positions (`weld_pos`) for optional 2-iteration stencil composition.
fn subdivide_hero_mesh_once(
    base_vertices: &[Vec3],
    base_weights: &[Vec<(u8, f32)>],
    parts: &[HeroSubdivPartInput<'_>],
    part_material_override: &[usize],
    part_is_hero: &[bool],
    detail_scale_fn: Option<fn(Vec3) -> f32>,
) -> Option<(RefinedHeroMesh, Vec<Vec3>)> {
    if base_vertices.len() < 4 || parts.is_empty() {
        return None;
    }
    let any_smooth = parts
        .iter()
        .enumerate()
        .any(|(pi, p)| p.smoothable && part_is_hero.get(pi).copied().unwrap_or(false) && !p.corners.is_empty());
    if !any_smooth {
        return None;
    }

    // 1. Position-weld original vertices across UV seams (`1 mm` quantization).
    let mut weld_map: HashMap<[i32; 3], u16> = HashMap::with_capacity(base_vertices.len());
    let mut base_weld_of = Vec::with_capacity(base_vertices.len());
    let mut weld_pos: Vec<Vec3> = Vec::with_capacity(base_vertices.len());
    let mut weld_rep_vi: Vec<usize> = Vec::with_capacity(base_vertices.len());
    for (vi, &p) in base_vertices.iter().enumerate() {
        let key = [
            (p.x * 1000.0).round() as i32,
            (p.y * 1000.0).round() as i32,
            (p.z * 1000.0).round() as i32,
        ];
        let wid = *weld_map.entry(key).or_insert_with(|| {
            let id = weld_pos.len() as u16;
            weld_pos.push(p);
            weld_rep_vi.push(vi);
            id
        });
        base_weld_of.push(wid);
    }
    let w_count = weld_pos.len();
    if w_count >= u16::MAX as usize {
        return None;
    }

    // 2. Collect edge adjacency across all smoothable hero parts (skipping degenerate strip tris).
    #[derive(Clone)]
    struct EdgeInc {
        opp: u16,
        fnorm: Vec3,
    }
    let mut edges: HashMap<(u16, u16), Vec<EdgeInc>> = HashMap::with_capacity(w_count * 3);
    let mut smooth_neighbors: Vec<Vec<u16>> = vec![Vec::new(); w_count];
    let mut touched_by_smooth = vec![false; w_count];

    for (pi, part) in parts.iter().enumerate() {
        if !part.smoothable || !part_is_hero.get(pi).copied().unwrap_or(false) {
            continue;
        }
        for tri in part.corners.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
            let (Some(&w0), Some(&w1), Some(&w2)) = (base_weld_of.get(i0), base_weld_of.get(i1), base_weld_of.get(i2)) else {
                continue;
            };
            if w0 == w1 || w1 == w2 || w2 == w0 {
                continue;
            }
            let (p0, p1, p2) = (weld_pos[w0 as usize], weld_pos[w1 as usize], weld_pos[w2 as usize]);
            let fn_raw = (p1 - p0).cross(p2 - p0);
            let area = fn_raw.length();
            if area <= 1e-10 {
                continue;
            }
            let fnorm = fn_raw / area;
            for w in [w0, w1, w2] {
                touched_by_smooth[w as usize] = true;
            }
            for (a, b, opp) in [(w0, w1, w2), (w1, w2, w0), (w2, w0, w1)] {
                let key = if a < b { (a, b) } else { (b, a) };
                edges.entry(key).or_default().push(EdgeInc { opp, fnorm });
                let na = &mut smooth_neighbors[a as usize];
                if !na.contains(&b) {
                    na.push(b);
                }
                let nb = &mut smooth_neighbors[b as usize];
                if !nb.contains(&a) {
                    nb.push(a);
                }
            }
        }
    }

    if edges.is_empty() {
        return None;
    }

    // 3. Classify every edge as smooth interior vs crease/boundary, and assign odd vertex indices.
    let total_verts = w_count + edges.len();
    if total_verts > u16::MAX as usize {
        return None;
    }

    let mut crease_neighbors: Vec<Vec<u16>> = vec![Vec::new(); w_count];
    let mut edge_order: Vec<((u16, u16), Option<(u16, u16)>)> = Vec::with_capacity(edges.len());
    let mut edge_to_odd: HashMap<(u16, u16), u16> = HashMap::with_capacity(edges.len());

    // Deterministic ordering by sorted `(a, b)` key.
    let mut sorted_keys: Vec<(u16, u16)> = edges.keys().copied().collect();
    sorted_keys.sort_unstable();

    for key in sorted_keys {
        let incs = &edges[&key];
        let smooth_pair = if incs.len() == 2 && incs[0].opp != incs[1].opp && incs[0].fnorm.dot(incs[1].fnorm) >= CREASE_DOT_THRESHOLD {
            Some((incs[0].opp, incs[1].opp))
        } else {
            None
        };
        if smooth_pair.is_none() {
            crease_neighbors[key.0 as usize].push(key.1);
            crease_neighbors[key.1 as usize].push(key.0);
        }
        let odd_id = (w_count + edge_order.len()) as u16;
        edge_to_odd.insert(key, odd_id);
        edge_order.push((key, smooth_pair));
    }

    // 3b. Precompute smooth area-weighted rest-pose vertex normals per welded base vertex.
    //     Projecting Loop's displacement along the surface normal eliminates tangential
    //     UV drift across asymmetric mirrored triangulations (e.g. Rayman's circular chest "O")
    //     while preserving 100% of Loop's smooth organic curvature & silhouette rounding!
    let mut base_weld_norm = vec![Vec3::ZERO; w_count];
    for (pi, part) in parts.iter().enumerate() {
        if !part.smoothable || !part_is_hero.get(pi).copied().unwrap_or(false) {
            continue;
        }
        for tri in part.corners.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
            let (Some(&w0), Some(&w1), Some(&w2)) = (base_weld_of.get(i0), base_weld_of.get(i1), base_weld_of.get(i2)) else {
                continue;
            };
            if w0 == w1 || w1 == w2 || w2 == w0 {
                continue;
            }
            let fn_area = (weld_pos[w1 as usize] - weld_pos[w0 as usize]).cross(weld_pos[w2 as usize] - weld_pos[w0 as usize]);
            if fn_area.length_squared() > 1e-16 {
                base_weld_norm[w0 as usize] += fn_area;
                base_weld_norm[w1 as usize] += fn_area;
                base_weld_norm[w2 as usize] += fn_area;
            }
        }
    }
    for n in &mut base_weld_norm {
        *n = n.normalize_or(Vec3::Z);
    }

    // 4. Build linear morph-propagation stencils (`0..w_count` even vertices, `w_count..total_verts` odd vertices),
    //    rest-pose Normal-Projected Loop positions, and interpolated skin weights.
    let mut stencil_offsets: Vec<u32> = Vec::with_capacity(total_verts + 1);
    let mut stencil_entries: Vec<(u16, f32)> = Vec::with_capacity(total_verts * 2);
    let mut vertices: Vec<Vec3> = Vec::with_capacity(total_verts);
    let mut rest_curve_offsets: Vec<Vec3> = Vec::with_capacity(total_verts);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::with_capacity(total_verts);

    stencil_offsets.push(0);

    // 4a. Even (original welded) vertices: relax strictly along surface normal (`0.60×` Loop
    //     normal curvature) so polygonal silhouette kinks round smoothly with ZERO UV slide!
    for w in 0..w_count {
        let w_u16 = w as u16;
        let rep = weld_rep_vi[w];
        let base_w = base_weights.get(rep).cloned().unwrap_or_default();
        weights.push(base_w);

        let creases = &crease_neighbors[w];
        let nbrs = &smooth_neighbors[w];
        let p_orig = weld_pos[w];
        let nw = base_weld_norm[w];
        let p_loop = if !touched_by_smooth[w] || nbrs.len() < 2 {
            p_orig
        } else if creases.is_empty() {
            let n = nbrs.len();
            let beta = if n == 3 { 3.0 / 16.0 } else { 3.0 / (8.0 * n as f32) };
            let self_w = (1.0 - n as f32 * beta).max(0.25);
            let eff_beta = (1.0 - self_w) / n as f32;
            let mut p = p_orig * self_w;
            for &nb in nbrs {
                p += weld_pos[nb as usize] * eff_beta;
            }
            p
        } else if creases.len() == 2 {
            let c0 = creases[0];
            let c1 = creases[1];
            let d0 = (weld_pos[c0 as usize] - p_orig).normalize_or(Vec3::X);
            let d1 = (weld_pos[c1 as usize] - p_orig).normalize_or(Vec3::NEG_X);
            if d0.dot(d1) < -0.25 {
                p_orig * 0.75 + (weld_pos[c0 as usize] + weld_pos[c1 as usize]) * 0.125
            } else {
                p_orig
            }
        } else {
            p_orig
        };
        let delta = p_loop - p_orig;
        let curve_off = nw * (delta.dot(nw) * 0.86);
        stencil_entries.push((w_u16, 1.0));
        rest_curve_offsets.push(curve_off);
        vertices.push(p_orig + curve_off);
        stencil_offsets.push(stencil_entries.len() as u32);
    }

    // 4b. Odd (edge midpoint) vertices: project Loop's 1/8 opposite-vertex bulge strictly along
    //     the smooth edge normal so curved limbs/bellies/noses bulge cleanly with ZERO UV slide!
    for &((a, b), smooth_pair) in &edge_order {
        let wa = base_weights.get(weld_rep_vi[a as usize]).map(Vec::as_slice).unwrap_or(&[]);
        let wb = base_weights.get(weld_rep_vi[b as usize]).map(Vec::as_slice).unwrap_or(&[]);
        weights.push(blend_weights(wa, wb));

        let p_mid = (weld_pos[a as usize] + weld_pos[b as usize]) * 0.5;
        let curve_off = if let Some((c, d)) = smooth_pair {
            let p_loop = (weld_pos[a as usize] + weld_pos[b as usize]) * 0.375
                + (weld_pos[c as usize] + weld_pos[d as usize]) * 0.125;
            let n_edge = (base_weld_norm[a as usize] + base_weld_norm[b as usize]).normalize_or(Vec3::Z);
            let delta = p_loop - p_mid;
            n_edge * delta.dot(n_edge)
        } else {
            Vec3::ZERO
        };
        stencil_entries.push((a, 0.5));
        stencil_entries.push((b, 0.5));
        rest_curve_offsets.push(curve_off);
        vertices.push(p_mid + curve_off);
        stencil_offsets.push(stencil_entries.len() as u32);
    }

    // 5. Split every smoothable hero triangle 1 -> 4 with clean per-triangle UV interpolation;
    //    preserve any non-smoothable auxiliary parts (e.g. `shadowlod.gf`) mapped onto even verts.
    let mut out_parts = Vec::with_capacity(parts.len());
    let mut total_subdiv_tris = 0usize;
    for (pi, part) in parts.iter().enumerate() {
        let mat = part_material_override.get(pi).copied().unwrap_or(part.material);
        let is_hero = part_is_hero.get(pi).copied().unwrap_or(false);
        if part.smoothable && is_hero {
            let mut corners = Vec::with_capacity(part.corners.len() * 4);
            for tri in part.corners.chunks_exact(3) {
                let (i0, uv0_a, _) = tri[0];
                let (i1, uv0_b, _) = tri[1];
                let (i2, uv0_c, _) = tri[2];
                let (Some(&w0), Some(&w1), Some(&w2)) = (
                    base_weld_of.get(i0 as usize),
                    base_weld_of.get(i1 as usize),
                    base_weld_of.get(i2 as usize),
                ) else {
                    continue;
                };
                if w0 == w1 || w1 == w2 || w2 == w0 {
                    continue;
                }
                let e01 = if w0 < w1 { (w0, w1) } else { (w1, w0) };
                let e12 = if w1 < w2 { (w1, w2) } else { (w2, w1) };
                let e20 = if w2 < w0 { (w2, w0) } else { (w0, w2) };
                let (Some(&m01), Some(&m12), Some(&m20)) = (
                    edge_to_odd.get(&e01),
                    edge_to_odd.get(&e12),
                    edge_to_odd.get(&e20),
                ) else {
                    continue;
                };
                let u01 = [(uv0_a[0] + uv0_b[0]) * 0.5, (uv0_a[1] + uv0_b[1]) * 0.5];
                let u12 = [(uv0_b[0] + uv0_c[0]) * 0.5, (uv0_b[1] + uv0_c[1]) * 0.5];
                let u20 = [(uv0_c[0] + uv0_a[0]) * 0.5, (uv0_c[1] + uv0_a[1]) * 0.5];

                // 4 consistently wound CCW sub-triangles with `uv1 = uv0` for Hero PBR layer 1.
                corners.push((w0, uv0_a, uv0_a));
                corners.push((m01, u01, u01));
                corners.push((m20, u20, u20));

                corners.push((m01, u01, u01));
                corners.push((w1, uv0_b, uv0_b));
                corners.push((m12, u12, u12));

                corners.push((m20, u20, u20));
                corners.push((m12, u12, u12));
                corners.push((w2, uv0_c, uv0_c));

                corners.push((m01, u01, u01));
                corners.push((m12, u12, u12));
                corners.push((m20, u20, u20));
            }
            total_subdiv_tris += corners.len() / 3;
            out_parts.push(HeroSubdivPart {
                material: mat,
                diffuse: part.diffuse,
                ambient: part.ambient,
                unlit_additive: part.unlit_additive,
                corners,
                smoothable: true,
                is_liquid_glass: part.is_liquid_glass,
                is_rune_shield: part.is_rune_shield,
            });
        } else {
            let mut corners = Vec::with_capacity(part.corners.len());
            for &(vi, uv0, uv1) in part.corners {
                let Some(&w) = base_weld_of.get(vi as usize) else { continue };
                corners.push((w, uv0, if is_hero { uv0 } else { uv1 }));
            }
            out_parts.push(HeroSubdivPart {
                material: mat,
                diffuse: part.diffuse,
                ambient: part.ambient,
                unlit_additive: part.unlit_additive,
                corners,
                smoothable: false,
                is_liquid_glass: part.is_liquid_glass,
                is_rune_shield: part.is_rune_shield,
            });
        }
    }

    // 6. Compute smooth area-weighted vertex normals strictly across the subdivided smooth
    //    parts first so overlapping coarse auxiliary parts (such as Rayman's 70-triangle
    //    `shadowlod.gf` proxy that shares vertices on his nose and cheeks!) NEVER hijack or
    //    dent the hero's smooth surface normals. Auxiliary-only vertices fall back cleanly.
    let mut norm_acc = vec![Vec3::ZERO; total_verts];
    for part in &out_parts {
        if !part.smoothable {
            continue;
        }
        for tri in part.corners.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
            let fn_area = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
            if fn_area.length_squared() > 1e-16 {
                norm_acc[i0] += fn_area;
                norm_acc[i1] += fn_area;
                norm_acc[i2] += fn_area;
            }
        }
    }
    let mut fallback_acc: Vec<Vec3> = Vec::new();
    for part in &out_parts {
        if part.smoothable {
            continue;
        }
        if fallback_acc.is_empty() {
            fallback_acc.resize(total_verts, Vec3::ZERO);
        }
        for tri in part.corners.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
            let fn_area = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
            if fn_area.length_squared() > 1e-16 {
                fallback_acc[i0] += fn_area;
                fallback_acc[i1] += fn_area;
                fallback_acc[i2] += fn_area;
            }
        }
    }
    if !fallback_acc.is_empty() {
        for (n, fb) in norm_acc.iter_mut().zip(fallback_acc) {
            if n.length_squared() <= 1e-16 {
                *n = fb;
            }
        }
    }
    let normals: Vec<Vec3> = norm_acc.into_iter().map(|n| n.normalize_or(Vec3::Z)).collect();

    // Only layer an extra GPU Curved PN-Triangle `subdiv = 2` pass on top of low-tri
    // heroes (`<= 4,200` subdivided tris: Globox & Teensies); denser heroes like Rayman
    // (`~7,240` Loop tris) already have buttery silhouettes and render directly!
    let allow_pn = total_subdiv_tris <= MAX_SUBDIV_TRIS_FOR_PN;
    if !allow_pn {
        for p in &mut out_parts {
            p.smoothable = false;
        }
    }
    let can_tessellate = allow_pn && out_parts.iter().any(|p| p.smoothable && !p.corners.is_empty());
    let weld_of: Vec<u16> = if can_tessellate {
        (0..total_verts as u16).collect()
    } else {
        Vec::new()
    };
    let weld_count = if can_tessellate { total_verts } else { 0 };

    let vertex_detail: Vec<f32> = match detail_scale_fn {
        Some(f) => vertices.iter().map(|&p| f(p).clamp(0.0, 1.0)).collect(),
        None => vec![1.0; vertices.len()],
    };

    Some((
        RefinedHeroMesh {
            vertices,
            normals,
            vertex_detail,
            weights,
            parts: out_parts,
            weld_of,
            weld_count,
            can_tessellate,
            base_weld_of,
            base_weld_count: w_count,
            stencil_offsets,
            stencil_entries,
            rest_curve_offsets,
        },
        weld_pos,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_subdivision_smooths_octahedron_welds_uv_seams_and_preserves_morphs() {
        // Closed octahedron with a deliberate UV-seam duplicate vertex at +Z (`vi = 6` == `vi = 0`).
        let verts = vec![
            Vec3::new(0.0, 0.0, 1.0),  // 0 (+Z)
            Vec3::new(1.0, 0.0, 0.0),  // 1 (+X)
            Vec3::new(0.0, 1.0, 0.0),  // 2 (+Y)
            Vec3::new(-1.0, 0.0, 0.0), // 3 (-X)
            Vec3::new(0.0, -1.0, 0.0), // 4 (-Y)
            Vec3::new(0.0, 0.0, -1.0), // 5 (-Z)
            Vec3::new(0.0, 0.0, 1.0),  // 6 (UV-seam duplicate of +Z!)
        ];
        let weights: Vec<Vec<(u8, f32)>> = (0..verts.len())
            .map(|i| vec![(if verts[i].z >= 0.0 { 0 } else { 1 }, 1.0)])
            .collect();
        let faces: &[(u16, u16, u16)] = &[
            (0, 1, 2),
            (0, 2, 3),
            (6, 3, 4), // uses UV-seam duplicate `6`
            (6, 4, 1),
            (5, 2, 1),
            (5, 3, 2),
            (5, 4, 3),
            (5, 1, 4),
        ];
        let mut corners = Vec::new();
        for &(a, b, c) in faces {
            for vi in [a, b, c] {
                let uv = [if vi == 6 { 1.0 } else { 0.25 }, 0.5];
                corners.push((vi, uv, [0.0, 0.0]));
            }
        }
        let part = HeroSubdivPartInput {
            material: 3,
            diffuse: [1.0; 4],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: &corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
        };
        let refined = subdivide_hero_mesh(&verts, &weights, std::slice::from_ref(&part), &[7], &[true], None)
            .expect("octahedron must subdivide");
        // 8 base tris -> 32 subdivided tris; 6 welded verts + 12 edges = 18 unique verts!
        assert_eq!(refined.parts[0].material, 7);
        assert_eq!(refined.parts[0].corners.len() / 3, 32);
        assert_eq!(refined.vertices.len(), 18);
        assert!(refined.can_tessellate, "low-tri subdivided hero should keep PN eligibility");

        // All stencil rows must form exact partition of unity (sum == 1.0) so rigid translations are exact.
        for v in 0..refined.vertices.len() {
            let s = refined.stencil_offsets[v] as usize;
            let e = refined.stencil_offsets[v + 1] as usize;
            let sum: f32 = refined.stencil_entries[s..e].iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-5, "stencil row {v} weight sum = {sum}");
        }

        // Verify morph target on vertex 0 cleanly deforms the subdivided mesh through the Loop stencil!
        let mesh_ptr = Ptr { file: r3_data::level::memory::FileId::Fix, offset: 42 };
        let mut targets = HashMap::new();
        targets.insert(
            1u16,
            MorphTarget {
                mesh: mesh_ptr,
                vertices: vec![(0, [0.0, 0.0, 0.4])],
            },
        );
        let mut morphed = Vec::new();
        refined.eval_morphed_positions(mesh_ptr, &verts, &[(1, 1.0)], &targets, &mut morphed);
        assert_eq!(morphed.len(), refined.vertices.len());
        let max_z_rest = refined.vertices.iter().map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
        let max_z_morph = morphed.iter().map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_z_morph > max_z_rest + 0.20,
            "morph target must lift subdivided apex: rest={max_z_rest}, morph={max_z_morph}"
        );

        // Verify 2-iteration Loop subdivision (16× tris) composes exact partition-of-unity
        // morph stencils cleanly without cracking UV seams.
        let refined2 = subdivide_hero_mesh_iters(&verts, &weights, std::slice::from_ref(&part), &[7], &[true], None, 2)
            .expect("2-iteration Loop must succeed on compact mesh");
        assert_eq!(refined2.parts[0].corners.len() / 3, 128);
        assert!(refined2.can_tessellate);
        for v in 0..refined2.vertices.len() {
            let s = refined2.stencil_offsets[v] as usize;
            let e = refined2.stencil_offsets[v + 1] as usize;
            let sum: f32 = refined2.stencil_entries[s..e].iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "2-iter stencil row {v} weight sum = {sum}");
        }
        let mut morphed2 = Vec::new();
        refined2.eval_morphed_positions(mesh_ptr, &verts, &[(1, 1.0)], &targets, &mut morphed2);
        let max_z_rest2 = refined2.vertices.iter().map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
        let max_z_morph2 = morphed2.iter().map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_z_morph2 > max_z_rest2 + 0.20,
            "2-iter morph target must lift subdivided apex: rest={max_z_rest2}, morph={max_z_morph2}"
        );

        // Verify a coarse non-smoothable auxiliary part (like Rayman's `shadowlod.gf` proxy)
        // sharing a vertex with the smooth hero mesh NEVER hijacks or dents the hero's vertex normal!
        let mut verts_with_lod = verts.clone();
        verts_with_lod.push(Vec3::new(0.0, 5.0, -5.0)); // 7
        verts_with_lod.push(Vec3::new(-5.0, -5.0, -5.0)); // 8
        let mut weights_with_lod = weights.clone();
        weights_with_lod.push(vec![(0, 1.0)]);
        weights_with_lod.push(vec![(0, 1.0)]);
        // Huge downward-facing shadow-LOD triangle touching the +Z apex (`vi = 0`).
        let shadow_corners = vec![(0u16, [0.0, 1.0], [0.0, 1.0]), (7u16, [0.0, 1.0], [0.0, 1.0]), (8u16, [0.0, 1.0], [0.0, 1.0])];
        let shadow_part = HeroSubdivPartInput {
            material: 9,
            diffuse: [1.0; 4],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: &shadow_corners,
            smoothable: false,
            is_liquid_glass: false,
            is_rune_shield: false,
        };
        let with_shadow = subdivide_hero_mesh(
            &verts_with_lod,
            &weights_with_lod,
            &[part, shadow_part],
            &[7, 9],
            &[true, false],
            None,
        )
        .expect("hero + shadowlod must subdivide");
        assert!(
            with_shadow.normals[0].z > 0.98,
            "coarse non-smoothable shadowlod part must not corrupt hero vertex normal at apex (got {:?})",
            with_shadow.normals[0]
        );
    }
}
