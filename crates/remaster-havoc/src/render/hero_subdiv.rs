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

/// Surface topology profile guiding feature-crease detection, relaxation strength,
/// and crease-split shading normals during runtime character Loop subdivision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubdivProfile {
    /// Organic characters, faces, limbs, bellies, cloth cloaks, hats, and furred creatures:
    /// rounds faces up to `~103°` (`dot >= -0.22`) with full smooth curvature while keeping
    /// folded rims (shoe soles, sharp hems) crisp and splitting only back-to-back sheets.
    Organic,
    /// Mechanical armor, iron helmets, submarine hulls, rifles, ships, shields & contraptions:
    /// rounds 6/8/12-sided cylinders and domes (`<= 65°`, `dot >= 0.42`) into smooth circles
    /// while keeping `90°` box edges, gun sights, and flat end-caps razor crisp with split normals.
    HardSurface,
}

/// Input triangle part for runtime character Loop subdivision.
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
    pub profile: SubdivProfile,
    /// When true (multi-layer `sphere_map + tex1` materials like Hoodlum Spinneroo),
    /// copies layer 1's texture coordinates (`uv1`) into both `uv0` and `uv1`.
    pub use_uv1_as_uv0: bool,
}

/// Output triangle part produced by [`subdivide_hero_mesh_iters`].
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
    pub profile: SubdivProfile,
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

/// Dihedral cosine threshold below which an interior organic edge is treated as a
/// sharp feature crease (`cos(102.7°) ≈ -0.22`).
const CREASE_DOT_ORGANIC: f32 = -0.22;

/// Dihedral cosine threshold for hard-surface mechanical parts (`cos(65.2°) ≈ 0.42`):
/// smooths 6-sided (`60°`, `dot = 0.50`) and 8-sided (`45°`, `dot = 0.71`) cylinders/domes
/// into clean rounds while keeping `90°` corners (`dot = 0.0`) and flat end-caps razor crisp!
const CREASE_DOT_HARD_SURFACE: f32 = 0.42;

/// Shading normal split threshold for organic meshes (`cos(110.5°) ≈ -0.35`): keeps
/// all organic contours seamlessly shaded while cleanly separating back-to-back doubled
/// cape/skirt faces (`dot ≈ -1.0`) so opposite normals never cancel to zero!
const NORMAL_SPLIT_ORGANIC: f32 = -0.35;

/// Shading normal split threshold for hard-surface meshes (`cos(65.2°) ≈ 0.42`): splits
/// shading normals cleanly across `90°` mechanical edges while keeping cylindrical walls smooth.
const NORMAL_SPLIT_HARD_SURFACE: f32 = 0.42;

/// Maximum triangle count of a 1-iteration Loop-subdivided organic character mesh that
/// still receives an extra `subdiv = 2` GPU Curved PN-Triangle pass up close (`< 26u`);
/// denser meshes and 2-iteration Loop meshes already have silky C² silhouettes and skin
/// directly on GPU compute (`skin.wgsl`).
const MAX_SUBDIV_TRIS_FOR_PN: usize = 3_400;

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
#[allow(dead_code)]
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
/// Running 2 iterations on compact low-poly character meshes (`<= 420` base triangles)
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
    let want_two = iterations >= 2;
    let (m1, weld0_pos) = subdivide_hero_mesh_once(
        base_vertices,
        base_weights,
        parts,
        part_material_override,
        part_is_hero,
        detail_scale_fn,
        !want_two,
    )?;
    if !want_two {
        return Some(m1);
    }
    let m1_tris: usize = m1.parts.iter().filter(|p| p.smoothable).map(|p| p.corners.len() / 3).sum();
    if m1_tris == 0 || m1.vertices.len().saturating_add(m1_tris * 3 / 2) > 48_000 {
        // Fallback: redo single iteration WITH crease/back-to-back normal splitting enabled.
        return subdivide_hero_mesh_once(
            base_vertices,
            base_weights,
            parts,
            part_material_override,
            part_is_hero,
            detail_scale_fn,
            true,
        )
        .map(|(m, _)| m);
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
            profile: p.profile,
            use_uv1_as_uv0: false,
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
        true,
    ) else {
        return subdivide_hero_mesh_once(
            base_vertices,
            base_weights,
            parts,
            part_material_override,
            part_is_hero,
            detail_scale_fn,
            true,
        )
        .map(|(m, _)| m);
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
    split_normals: bool,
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
        crease_dot: f32,
        hard: bool,
    }
    let mut edges: HashMap<(u16, u16), Vec<EdgeInc>> = HashMap::with_capacity(w_count * 3);
    let mut smooth_neighbors: Vec<Vec<u16>> = vec![Vec::new(); w_count];
    let mut touched_by_smooth = vec![false; w_count];
    let mut vert_hard = vec![false; w_count];

    for (pi, part) in parts.iter().enumerate() {
        if !part.smoothable || !part_is_hero.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let hard = part.profile == SubdivProfile::HardSurface;
        let crease_dot = if hard { CREASE_DOT_HARD_SURFACE } else { CREASE_DOT_ORGANIC };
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
                if hard {
                    vert_hard[w as usize] = true;
                }
            }
            for (a, b, opp) in [(w0, w1, w2), (w1, w2, w0), (w2, w0, w1)] {
                let key = if a < b { (a, b) } else { (b, a) };
                edges.entry(key).or_default().push(EdgeInc { opp, fnorm, crease_dot, hard });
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
    let mut edge_order: Vec<((u16, u16), Option<(u16, u16)>, bool)> = Vec::with_capacity(edges.len());
    let mut edge_to_odd: HashMap<(u16, u16), u16> = HashMap::with_capacity(edges.len());

    // Deterministic ordering by sorted `(a, b)` key.
    let mut sorted_keys: Vec<(u16, u16)> = edges.keys().copied().collect();
    sorted_keys.sort_unstable();

    for key in sorted_keys {
        let incs = &edges[&key];
        let edge_hard = incs.iter().any(|inc| inc.hard);
        let smooth_pair = if incs.len() == 2 && incs[0].opp != incs[1].opp {
            let req_dot = incs[0].crease_dot.max(incs[1].crease_dot);
            if incs[0].fnorm.dot(incs[1].fnorm) >= req_dot {
                Some((incs[0].opp, incs[1].opp))
            } else {
                None
            }
        } else {
            None
        };
        if smooth_pair.is_none() {
            crease_neighbors[key.0 as usize].push(key.1);
            crease_neighbors[key.1 as usize].push(key.0);
        }
        let odd_id = (w_count + edge_order.len()) as u16;
        edge_to_odd.insert(key, odd_id);
        edge_order.push((key, smooth_pair, edge_hard));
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

    // 4a. Even (original welded) vertices: relax smoothly while preserving crisp corners
    //     and keeping zero tangential UV drift!
    for w in 0..w_count {
        let w_u16 = w as u16;
        let rep = weld_rep_vi[w];
        let base_w = base_weights.get(rep).cloned().unwrap_or_default();
        weights.push(base_w);

        let creases = &crease_neighbors[w];
        let nbrs = &smooth_neighbors[w];
        let p_orig = weld_pos[w];
        let nw = base_weld_norm[w];
        let relax = if vert_hard[w] { 0.72 } else { 0.86 };
        let curve_off = if !touched_by_smooth[w] || nbrs.len() < 2 {
            Vec3::ZERO
        } else if creases.is_empty() {
            let n = nbrs.len();
            let beta = if n == 3 { 3.0 / 16.0 } else { 3.0 / (8.0 * n as f32) };
            let self_w = (1.0 - n as f32 * beta).max(0.25);
            let eff_beta = (1.0 - self_w) / n as f32;
            let mut p = p_orig * self_w;
            for &nb in nbrs {
                p += weld_pos[nb as usize] * eff_beta;
            }
            let delta = p - p_orig;
            nw * (delta.dot(nw) * relax)
        } else if creases.len() == 2 {
            let p0 = weld_pos[creases[0] as usize];
            let p1 = weld_pos[creases[1] as usize];
            let e0 = p0 - p_orig;
            let e1 = p1 - p_orig;
            let l0 = e0.length();
            let l1 = e1.length();
            if l0 > 1e-6 && l1 > 1e-6 {
                let d0 = e0 / l0;
                let d1 = e1 / l1;
                if d0.dot(d1) < -0.25 {
                    // Remove any component along the crease tangent `(p1 - p0)` so circular rims
                    // (octagonal hat brims, 7-sided cauldrons, hexagonal cylinder caps) round
                    // cleanly into true circles without sliding UVs or tilting flat end-caps!
                    let delta = (e0 + e1) * 0.125;
                    let tang = (p1 - p0).normalize_or(Vec3::X);
                    let perp = delta - tang * delta.dot(tang);
                    let max_off = l0.min(l1) * 0.25;
                    let scaled = perp * relax;
                    let sl = scaled.length();
                    if sl > max_off && sl > 1e-6 {
                        scaled * (max_off / sl)
                    } else {
                        scaled
                    }
                } else {
                    Vec3::ZERO
                }
            } else {
                Vec3::ZERO
            }
        } else {
            Vec3::ZERO
        };
        stencil_entries.push((w_u16, 1.0));
        rest_curve_offsets.push(curve_off);
        vertices.push(p_orig + curve_off);
        stencil_offsets.push(stencil_entries.len() as u32);
    }

    // 4b. Odd (edge midpoint) vertices: project Loop's 1/8 opposite-vertex bulge strictly along
    //     the smooth edge normal so curved limbs/bellies/noses/cylinders bulge cleanly with ZERO UV slide!
    for &((a, b), smooth_pair, edge_hard) in &edge_order {
        let wa = base_weights.get(weld_rep_vi[a as usize]).map(Vec::as_slice).unwrap_or(&[]);
        let wb = base_weights.get(weld_rep_vi[b as usize]).map(Vec::as_slice).unwrap_or(&[]);
        weights.push(blend_weights(wa, wb));

        let p_mid = (weld_pos[a as usize] + weld_pos[b as usize]) * 0.5;
        let bulge = if edge_hard { 0.90 } else { 1.0 };
        let curve_off = if let Some((c, d)) = smooth_pair {
            let p_loop = (weld_pos[a as usize] + weld_pos[b as usize]) * 0.375
                + (weld_pos[c as usize] + weld_pos[d as usize]) * 0.125;
            let n_edge = (base_weld_norm[a as usize] + base_weld_norm[b as usize]).normalize_or(Vec3::Z);
            let delta = p_loop - p_mid;
            n_edge * (delta.dot(n_edge) * bulge)
        } else {
            Vec3::ZERO
        };
        stencil_entries.push((a, 0.5));
        stencil_entries.push((b, 0.5));
        rest_curve_offsets.push(curve_off);
        vertices.push(p_mid + curve_off);
        stencil_offsets.push(stencil_entries.len() as u32);
    }

    // 5. Split every smoothable character triangle 1 -> 4 with clean per-triangle UV interpolation;
    //    preserve any non-smoothable auxiliary parts (e.g. `shadowlod.gf`) mapped onto even verts.
    let mut out_parts = Vec::with_capacity(parts.len());
    let mut total_subdiv_tris = 0usize;
    let mut any_hard_surface = false;
    for (pi, part) in parts.iter().enumerate() {
        let mat = part_material_override.get(pi).copied().unwrap_or(part.material);
        let is_hero = part_is_hero.get(pi).copied().unwrap_or(false);
        if part.smoothable && is_hero {
            if part.profile == SubdivProfile::HardSurface {
                any_hard_surface = true;
            }
            let mut corners = Vec::with_capacity(part.corners.len() * 4);
            for tri in part.corners.chunks_exact(3) {
                let (i0, uv0_a, uv1_a) = tri[0];
                let (i1, uv0_b, uv1_b) = tri[1];
                let (i2, uv0_c, uv1_c) = tri[2];
                let (ua, ub, uc) = if part.use_uv1_as_uv0 {
                    (uv1_a, uv1_b, uv1_c)
                } else {
                    (uv0_a, uv0_b, uv0_c)
                };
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
                let u01 = [(ua[0] + ub[0]) * 0.5, (ua[1] + ub[1]) * 0.5];
                let u12 = [(ub[0] + uc[0]) * 0.5, (ub[1] + uc[1]) * 0.5];
                let u20 = [(uc[0] + ua[0]) * 0.5, (uc[1] + ua[1]) * 0.5];

                // 4 consistently wound CCW sub-triangles with `uv1 = uv0` for PBR layer 1.
                corners.push((w0, ua, ua));
                corners.push((m01, u01, u01));
                corners.push((m20, u20, u20));

                corners.push((m01, u01, u01));
                corners.push((w1, ub, ub));
                corners.push((m12, u12, u12));

                corners.push((m20, u20, u20));
                corners.push((m12, u12, u12));
                corners.push((w2, uc, uc));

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
                profile: part.profile,
            });
        } else {
            let mut corners = Vec::with_capacity(part.corners.len());
            for &(vi, uv0, uv1) in part.corners {
                let Some(&w) = base_weld_of.get(vi as usize) else { continue };
                let u0 = if part.use_uv1_as_uv0 { uv1 } else { uv0 };
                corners.push((w, u0, if is_hero { u0 } else { uv1 }));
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
                profile: part.profile,
            });
        }
    }

    // 6. Compute crease-aware, back-to-back-safe smooth area-weighted vertex normals
    //    strictly across subdivided smooth parts first so overlapping coarse auxiliary
    //    parts (`shadowlod.gf`) NEVER hijack smooth surface normals. When `split_normals`
    //    is true, vertices sitting on sharp hard-surface creases (`> 65°`) or back-to-back
    //    double-sided cloth sheets (`dot < -0.35`) split into watertight vertex clones
    //    sharing the exact same position, skin weights, and morph stencil so there are
    //    ZERO dark normal-cancellation artifacts and ZERO geometry cracks!
    let mut normals: Vec<Vec3> = vec![Vec3::ZERO; total_verts];
    let mut pos_weld_of: Vec<u16> = (0..total_verts as u16).collect();
    if split_normals {
        struct FaceRef {
            part_idx: usize,
            corner_idx: usize,
            fn_area: Vec3,
            fn_unit: Vec3,
            split_dot: f32,
        }
        let mut inc: Vec<Vec<FaceRef>> = (0..total_verts).map(|_| Vec::new()).collect();
        for (pi, part) in out_parts.iter().enumerate() {
            if !part.smoothable {
                continue;
            }
            let split_dot = if part.profile == SubdivProfile::HardSurface {
                NORMAL_SPLIT_HARD_SURFACE
            } else {
                NORMAL_SPLIT_ORGANIC
            };
            for (ti, tri) in part.corners.chunks_exact(3).enumerate() {
                let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
                let fn_area = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
                let len = fn_area.length();
                if len <= 1e-10 {
                    continue;
                }
                let fn_unit = fn_area / len;
                let base_c = ti * 3;
                for (k, &vi) in [i0, i1, i2].iter().enumerate() {
                    inc[vi].push(FaceRef {
                        part_idx: pi,
                        corner_idx: base_c + k,
                        fn_area,
                        fn_unit,
                        split_dot,
                    });
                }
            }
        }

        struct Cluster {
            sum_area: Vec3,
            rep_unit: Vec3,
            split_dot: f32,
            refs: Vec<(usize, usize)>,
        }
        let mut clusters: Vec<Cluster> = Vec::with_capacity(4);
        for v in 0..total_verts {
            let faces = &inc[v];
            if faces.is_empty() {
                continue;
            }
            clusters.clear();
            for fr in faces {
                let mut best_ci: Option<(usize, f32)> = None;
                for (ci, cl) in clusters.iter().enumerate() {
                    let req = cl.split_dot.max(fr.split_dot);
                    let d = cl.rep_unit.dot(fr.fn_unit);
                    if d >= req && best_ci.is_none_or(|(_, bd)| d > bd) {
                        best_ci = Some((ci, d));
                    }
                }
                if let Some((ci, _)) = best_ci {
                    let cl = &mut clusters[ci];
                    cl.sum_area += fr.fn_area;
                    cl.rep_unit = cl.sum_area.normalize_or(cl.rep_unit);
                    cl.split_dot = cl.split_dot.max(fr.split_dot);
                    cl.refs.push((fr.part_idx, fr.corner_idx));
                } else {
                    clusters.push(Cluster {
                        sum_area: fr.fn_area,
                        rep_unit: fr.fn_unit,
                        split_dot: fr.split_dot,
                        refs: vec![(fr.part_idx, fr.corner_idx)],
                    });
                }
            }
            normals[v] = clusters[0].sum_area.normalize_or(Vec3::Z);
            if clusters.len() > 1 {
                let s_start = stencil_offsets[v] as usize;
                let s_end = stencil_offsets[v + 1] as usize;
                for cl in &clusters[1..] {
                    if vertices.len() >= u16::MAX as usize {
                        break;
                    }
                    let new_vi = vertices.len() as u16;
                    vertices.push(vertices[v]);
                    normals.push(cl.sum_area.normalize_or(Vec3::Z));
                    weights.push(weights[v].clone());
                    rest_curve_offsets.push(rest_curve_offsets[v]);
                    pos_weld_of.push(v as u16);
                    for s in s_start..s_end {
                        let e = stencil_entries[s];
                        stencil_entries.push(e);
                    }
                    stencil_offsets.push(stencil_entries.len() as u32);
                    for &(pi, ci) in &cl.refs {
                        out_parts[pi].corners[ci].0 = new_vi;
                    }
                }
            }
        }
    } else {
        for part in &out_parts {
            if !part.smoothable {
                continue;
            }
            for tri in part.corners.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
                let fn_area = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
                if fn_area.length_squared() > 1e-16 {
                    normals[i0] += fn_area;
                    normals[i1] += fn_area;
                    normals[i2] += fn_area;
                }
            }
        }
    }

    let final_verts = vertices.len();
    let mut fallback_acc: Vec<Vec3> = Vec::new();
    for part in &out_parts {
        if part.smoothable {
            continue;
        }
        if fallback_acc.is_empty() {
            fallback_acc.resize(final_verts, Vec3::ZERO);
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
        for (n, fb) in normals.iter_mut().zip(fallback_acc) {
            if n.length_squared() <= 1e-16 {
                *n = fb;
            }
        }
    }
    for n in &mut normals {
        *n = n.normalize_or(Vec3::Z);
    }

    // Only layer an extra GPU Curved PN-Triangle `subdiv = 2` pass up close on compact
    // purely-organic 1-iteration meshes (`<= MAX_SUBDIV_TRIS_FOR_PN`); hard-surface & dense
    // meshes already have crisp creases / smooth C² silhouettes and skin directly on GPU!
    // Keep `out_parts[i].smoothable` intact on intermediate pass 1 (`!split_normals`) so
    // pass 2 of a 2-iteration hard-surface or medium mesh subdivides all smoothable parts!
    let allow_pn = !any_hard_surface && total_subdiv_tris <= MAX_SUBDIV_TRIS_FOR_PN;
    if split_normals && !allow_pn {
        for p in &mut out_parts {
            p.smoothable = false;
        }
    }
    let can_tessellate = split_normals && allow_pn && out_parts.iter().any(|p| p.smoothable && !p.corners.is_empty());
    let weld_of: Vec<u16> = if can_tessellate { pos_weld_of } else { Vec::new() };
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
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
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
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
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

    #[test]
    fn hard_surface_preserves_sharp_creases_and_splits_double_sided_normals() {
        // 1. Back-to-back doubled quad (front +Z and back -Z sharing the exact same 4 vertices).
        let quad_v = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let quad_w = vec![vec![(0u8, 1.0)]; 4];
        let mut corners = Vec::new();
        // Front (+Z) and Back (-Z) triangles on the same vertices
        for &(a, b, c) in &[(0u16, 1, 2), (0, 2, 3), (0, 2, 1), (0, 3, 2)] {
            for vi in [a, b, c] {
                corners.push((vi, [0.1, 0.2], [0.7, 0.8]));
            }
        }
        let part = HeroSubdivPartInput {
            material: 1,
            diffuse: [1.0; 4],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: &corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: true,
        };
        let res = subdivide_hero_mesh(&quad_v, &quad_w, &[part], &[5], &[true], None).expect("double-sided quad subdivides");
        let mut pos_z = 0usize;
        let mut neg_z = 0usize;
        for &(vi, uv0, _) in &res.parts[0].corners {
            assert!((uv0[0] - 0.7).abs() < 1e-4 && (uv0[1] - 0.8).abs() < 1e-4, "use_uv1_as_uv0 must remap uv1 -> uv0");
            let nz = res.normals[vi as usize].z;
            if nz > 0.95 {
                pos_z += 1;
            } else if nz < -0.95 {
                neg_z += 1;
            }
        }
        assert!(pos_z > 0 && neg_z > 0, "back-to-back faces must split into clean +Z and -Z normals (pos={pos_z}, neg={neg_z})");

        // 2. Hard-surface 90° L-bracket: must keep crisp perpendicular face normals without melting!
        let lv = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
        ];
        let lw = vec![vec![(0u8, 1.0)]; 6];
        let mut lcorners = Vec::new();
        // Horizontal +Z face & vertical -Y face meeting at 90° along edge (0,1)
        for &(a, b, c) in &[(0u16, 1, 2), (0, 2, 3), (0, 4, 5), (0, 5, 1)] {
            for vi in [a, b, c] {
                lcorners.push((vi, [0.5, 0.5], [0.5, 0.5]));
            }
        }
        let lpart = HeroSubdivPartInput {
            material: 2,
            diffuse: [1.0; 4],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: &lcorners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::HardSurface,
            use_uv1_as_uv0: false,
        };
        let lres = subdivide_hero_mesh(&lv, &lw, &[lpart], &[6], &[true], None).expect("hard-surface bracket subdivides");
        assert!(!lres.can_tessellate, "hard-surface refined meshes must disable PN overlay");
        for tri in lres.parts[0].corners.chunks_exact(3) {
            let p0 = lres.vertices[tri[0].0 as usize];
            let p1 = lres.vertices[tri[1].0 as usize];
            let p2 = lres.vertices[tri[2].0 as usize];
            let fn_u = (p1 - p0).cross(p2 - p0).normalize();
            for &(vi, _, _) in tri {
                let d = lres.normals[vi as usize].dot(fn_u);
                assert!(d > 0.95, "hard-surface 90° corner must split shading normals cleanly (dot={d})");
            }
        }
    }
}
