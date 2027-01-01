//! Procedural 3D multi-strand braided suspension rope & rigging cable replacement
//! for flat 2D ribbon strips, V-folded/crossed-X rope cards, and sharp 3-sided
//! triangular-prism ropes across Rayman 3:
//! - `mountain/mo_rope01.gf` (`mount_50` — 4 draws, 360 tris): alpha-cutout
//!   alpine rope ribbons, closed pulley hoist loops, and folded snow-bridge
//!   webbing → 3D braided snow-frosted golden alpine hemp cables.
//! - `factory/fac_rope.gf` (`Fact_40`, `Fact_50`, `Fact_22`, `Tower_20` — 31
//!   draws, 1,020 tris): razor-edged 3-sided/5-sided prism suspension ropes and
//!   V-folded cable ribbons → 3D oil-darkened tarred industrial hemp cables.
//! - `wood/wood_rope01.gf` (`Wood_19`, `Wood_50`, `intro_10`, `menumap` — 26
//!   draws, 1,348 tris): 3-sided triangular-prism catenaries and flat strips →
//!   3D braided golden-tan forest manila hemp cables.
//! - `lumsea/lum_rope.gf` (`Sea_10`, `flash_10`, `ballmap` — 6 draws, 5,519 tris
//!   across 308 warship stays, shrouds, and mast lashings): 3–5 sided prisms &
//!   flat stays → 3D sun-bleached sea-salted ivory naval hemp rigging (while
//!   preserving compact 3D mast knots & 4-sided mast-collar wraps cleanly!).
//! - `templeptz/ptz_rope.gf` (`flash_10` — 4 tall 3-sided prism temple ropes) →
//!   3D warm golden-amber ceremonial Teensie temple hemp cables.
//!
//! **Critical 3D Coil & Knot Safety Guard:**
//! Automatically detects and preserves already-3D solid rope geometry untouched
//! (`return None`), including globular 3D rope knots (`intro_10 node=128`,
//! `menumap node=88`) and all 12 giant 8-/12-sided coiled rope bands wrapped
//! around tree trunks (`Wood_19 nodes 286, 295, 297, 299, 334, 339, 348, 349,
//! 352, 356, 357, 359`), plus smoothly preserves 7-sided post-collar rings in
//! mixed draws (`Wood_19 node=327 part=7`).
//!
//! Replaces flat/triangular-prism ropes in Modern + Updated Models mode while
//! keeping Classic 2003 (`F1`) and Original Models (`M`) 100% untouched:
//! - **Unified Dual Topology Extractor**:
//!   - **Ring-Cycle Prism Extractor**: detects `3..5`-sided thin prism tube
//!     segments (`radius <= 0.34u`, `aspect >= 3.2`) by radial dihedral quad
//!     cycles regardless of UV rotation/wrapping (`U=242`, `V=-478`), cleanly
//!     separating prisms touching at shared corner vertices and rejecting all
//!     `N >= 6` cylindrical coils/post wraps.
//!   - **Ribbon / Crossed-X / V-Folded Strip Extractor**: pairs coplanar ribbon
//!     quads (including constant-V hoist-loop bridge quads), chains across UV
//!     seams, closes pulley loops, and collapses crossed-X / V-folded twin wings
//!     onto their exact centerline polyline.
//! - **Smooth C1 Hermite Braided Geometry**:
//!   - 6-sided hero (5-sided lean LOD) helical braided hemp tubes with subtle
//!     3-strand silhouette modulation on finely subdivided spans, C1 Hermite
//!     catenary smoothing (keeping sharp `> 55°` wraps crisp), wrapped endpoint
//!     whipping/binding collars, watertight end caps, and a hard `<= 7,200`
//!     tris/draw ceiling (handling 56-cable `Sea_10` warship masts with zero
//!     truncated stays).
//! - **Pure-Rust 512×512 5-Band `OnceLock`-Cached PBR Atlas**: snow-frosted
//!   golden alpine hemp (`mo_rope01`), oil-darkened tarred industrial hemp
//!   (`fac_rope`), sunlit golden-tan forest hemp (`wood_rope01`), sun-bleached
//!   sea-salted naval hemp (`lum_rope`), and warm golden temple hemp
//!   (`ptz_rope`), with DirectX `-Y` Sobel normals, fibrous micro-detail, and
//!   `albedo.a == 0`.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared procedural 5-band braided suspension-rope PBR atlas.
pub const ROPE_CABLE_ATLAS_SIZE: u32 = 512;

const ROPE_CABLE_ALBEDO_TEX_PATH: &str = "procedural/rope_cable_albedo.gf";
const ROPE_CABLE_PBR_TEX_PATH: &str = "procedural/rope_cable_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units).
const WELD_SCALE: f32 = 100.0;

/// Hero tube radial cross-section sides (`6` sides = crisp 3-strand braid silhouette).
const HERO_SIDES: usize = 6;

/// Lean tube radial cross-section sides (`5` sides) for dense multi-cable draws.
const LEAN_SIDES: usize = 5;

/// Triangle threshold above which a draw steps from 6-sided hero to 5-sided lean LOD.
const LEAN_LOD_TRI_THRESHOLD: usize = 3_600;

/// Hard per-draw triangle ceiling (`<= 7,200` tris/draw — scales cleanly across
/// 56-cable `Sea_10` & `ballmap` warship masts without truncating any stays or
/// preserved 3D mast-collar wraps).
const MAX_DRAW_TRIS: usize = 7_200;

/// Maximum cross-section radius for a thin `3..5`-sided prism to qualify as a rope cable.
const MAX_PRISM_RADIUS: f32 = 0.34;

/// Minimum `length / diameter` ratio for a `3..5`-sided prism to qualify as a suspension rope.
const MIN_PRISM_ASPECT: f32 = 3.2;

/// Material & visual family of a 3D braided suspension rope texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RopeCableKind {
    /// `mountain/mo_rope01.gf` (`64×64`, ARGB8888, 24% clear, `mount_50`):
    /// golden-ochre alpine hemp dusted with crisp mountain snow-frost.
    AlpineHemp,
    /// `factory/fac_rope.gf` (`64×64`, RGB888, `Fact_40`, `Fact_50`, `Fact_22`, `Tower_20`):
    /// oil-darkened tarred industrial hemp rigging cable.
    FactoryTarred,
    /// `wood/wood_rope01.gf` (`32×64`, RGB888, `Wood_19`, `Wood_50`, `intro_10`, `menumap`):
    /// sunlit warm golden-tan forest manila hemp cable.
    ForestGolden,
    /// `lumsea/lum_rope.gf` (`64×64`, RGB888, `Sea_10`, `flash_10`, `ballmap`):
    /// sun-bleached, sea-salted ivory-cream warship rigging hemp.
    NavalBleached,
    /// `templeptz/ptz_rope.gf` (`32×64`, RGB888, `flash_10`):
    /// warm golden-amber ceremonial Teensie temple hemp rope.
    TempleGold,
}

impl RopeCableKind {
    #[inline]
    fn atlas_v_band(self) -> [f32; 2] {
        // 5 equal bands across 512px (`0..102`, `102..205`, `205..307`, `307..410`, `410..512`)
        // with 8px periodic wrapped bleed top & bottom on each band.
        match self {
            Self::AlpineHemp => [8.0 / 512.0, 94.0 / 512.0],
            Self::FactoryTarred => [110.0 / 512.0, 197.0 / 512.0],
            Self::ForestGolden => [213.0 / 512.0, 299.0 / 512.0],
            Self::NavalBleached => [315.0 / 512.0, 402.0 / 512.0],
            Self::TempleGold => [418.0 / 512.0, 504.0 / 512.0],
        }
    }

    /// Fraction of the across-width UV tile occupied by opaque rope pixels.
    #[inline]
    fn opaque_width_frac(self) -> f32 {
        match self {
            // `mo_rope01.gf`: opaque x = 6..57 of 64 (~80% width, centered at u = 0.50).
            Self::AlpineHemp => 0.78,
            Self::FactoryTarred
            | Self::ForestGolden
            | Self::NavalBleached
            | Self::TempleGold => 1.0,
        }
    }
}

/// Identifies whether `path` is one of the 5 supported static suspension-rope
/// textures and returns its [`RopeCableKind`].
///
/// Matches (`.gf` or `.tga`, case-insensitive, forward or back slashes):
/// - `mountain/mo_rope01.gf` -> [`RopeCableKind::AlpineHemp`]
/// - `factory/fac_rope.gf` -> [`RopeCableKind::FactoryTarred`]
/// - `wood/wood_rope01.gf` -> [`RopeCableKind::ForestGolden`]
/// - `lumsea/lum_rope.gf` -> [`RopeCableKind::NavalBleached`]
/// - `templeptz/ptz_rope.gf` -> [`RopeCableKind::TempleGold`]
///
/// Deliberately rejects rope nets (`tow_net1`, `kna_cord1`, `lum_filet`,
/// `wood_filet`), metal hanging chains (`mar_chaine1`, `tow_chaine1`,
/// `ptz_chains`, `dead_chaine`), Knaaren bone garlands (`dead_chaine_2`),
/// grates, and railings.
pub fn rope_cable_kind(path: &str) -> Option<RopeCableKind> {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    if has_tail("mountain", "mo_rope01.gf") || has_tail("mountain", "mo_rope01.tga") {
        return Some(RopeCableKind::AlpineHemp);
    }
    if has_tail("factory", "fac_rope.gf") || has_tail("factory", "fac_rope.tga") {
        return Some(RopeCableKind::FactoryTarred);
    }
    if has_tail("wood", "wood_rope01.gf") || has_tail("wood", "wood_rope01.tga") {
        return Some(RopeCableKind::ForestGolden);
    }
    if has_tail("lumsea", "lum_rope.gf") || has_tail("lumsea", "lum_rope.tga") {
        return Some(RopeCableKind::NavalBleached);
    }
    if has_tail("templeptz", "ptz_rope.gf") || has_tail("templeptz", "ptz_rope.tga") {
        return Some(RopeCableKind::TempleGold);
    }
    None
}

/// Diagnostics and triangle-budget metrics produced by [`build_rope_cable_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RopeCableStats {
    pub input_triangles: usize,
    pub ribbon_cables: usize,
    pub prism_cables: usize,
    pub preserved_3d_components: usize,
    pub total_cables: usize,
    pub binding_collars: usize,
    pub used_lean_lod: bool,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 5-band braided hemp rope PBR atlas:
/// - `albedo_emissive`: `RGB = braided rope albedo`, `A = 0` (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`),
///   `B = metallic (0.00–0.04)`, `A = roughness`
#[derive(Clone)]
pub struct RopeCablePbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedRopeCableTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_rope_cable_textures() -> &'static BakedRopeCableTextures {
    static CACHE: OnceLock<BakedRopeCableTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_rope_cable_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("rope cable procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("rope cable procedural normal/metallic/roughness atlas");
        BakedRopeCableTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-synthesizes and caches the 512×512 5-band braided rope PBR atlas on a
/// background prewarm thread so level entry incurs zero hitch.
pub fn prewarm() {
    let _ = baked_rope_cable_textures();
}

/// Registers (or reuses) the shared 512×512 5-band PBR material slot for 3D
/// braided suspension ropes in `scene`, sharing both GPU textures across all
/// sectors and all five hemp variants while honoring each draw's `sector_fog`.
pub(super) fn get_or_register_rope_cable_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ROPE_CABLE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot =
        if let Some(slot) = scene.textures.iter().position(|t| t.path == ROPE_CABLE_ALBEDO_TEX_PATH) {
            slot
        } else {
            let baked = baked_rope_cable_textures();
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: ROPE_CABLE_ALBEDO_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: ROPE_CABLE_ATLAS_SIZE,
                    height: ROPE_CABLE_ATLAS_SIZE,
                    mips: baked.albedo_emissive_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        };

    let tex1_slot =
        if let Some(slot) = scene.textures.iter().position(|t| t.path == ROPE_CABLE_PBR_TEX_PATH) {
            slot
        } else {
            let baked = baked_rope_cable_textures();
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: ROPE_CABLE_PBR_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: ROPE_CABLE_ATLAS_SIZE,
                    height: ROPE_CABLE_ATLAS_SIZE,
                    mips: baked.normal_pbr_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        };

    // Seamless repeat along U (helical rope length), strictly clamped along V (3 isolated bands).
    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` mode on static geometry
        // (`albedo.a == 0` = strictly non-emissive, full 100% helical normal map relief).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.6,
            normal_strength: 1.35,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates 3D multi-strand braided hemp cables for static rope draw `range`,
/// appends the new vertices to `scene.vertices`, registers (or reuses) the
/// shared 512×512 5-band PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Cleanly returns `None` on already-3D coiled rope cylinders around posts /
/// tree trunks and 3D rope knots so their original geometry stays 100% untouched.
pub(super) fn append_rope_cable_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    kind: RopeCableKind,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_rope_cable_mesh(&scene.vertices[start..end], kind);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_rope_cable_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Input Parsing, Connected Components, Ring-Cycle Prism & Ribbon Extractors
// =============================================================================

type VertKey = [i32; 3];
type EdgeKey = (VertKey, VertKey);

#[inline]
fn vkey(p: Vec3) -> VertKey {
    [
        (p.x * WELD_SCALE).round() as i32,
        (p.y * WELD_SCALE).round() as i32,
        (p.z * WELD_SCALE).round() as i32,
    ]
}

#[inline]
fn ekey(a: VertKey, b: VertKey) -> EdgeKey {
    if a < b { (a, b) } else { (b, a) }
}

#[inline]
fn clamp_color(c: [f32; 4]) -> [f32; 4] {
    [
        c[0].clamp(0.42, 1.25),
        c[1].clamp(0.42, 1.25),
        c[2].clamp(0.42, 1.25),
        1.0,
    ]
}

#[inline]
fn lerp_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    clamp_color([
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        1.0,
    ])
}

#[derive(Clone, Copy)]
struct InputTri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    color: [[f32; 4]; 3],
    fn_unit: Vec3,
    area: f32,
    keys: [VertKey; 3],
}

#[derive(Clone, Copy)]
struct QuadVert {
    p: Vec3,
    uv: Vec2,
    color: [f32; 4],
    key: VertKey,
}

#[derive(Clone, Copy)]
struct SideQuad {
    /// Cyclic perimeter order `v0 -> v1 -> v2 -> v3`.
    v: [QuadVert; 4],
    normal: Vec3,
    tris: [usize; 2],
}

impl SideQuad {
    #[inline]
    fn edge_key(&self, e: usize) -> EdgeKey {
        ekey(self.v[e].key, self.v[(e + 1) & 3].key)
    }
}

struct CablePath {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    colors: Vec<[f32; 4]>,
    cum_lens: Vec<f32>,
    smooth_tangents: Vec<Option<Vec3>>,
    plane_hint: Vec3,
    total_len: f32,
    avg_radius: f32,
    is_loop: bool,
    from_prism: bool,
}

impl CablePath {
    fn from_samples(
        pts: Vec<Vec3>,
        radii: Vec<f32>,
        colors: Vec<[f32; 4]>,
        plane_hint: Vec3,
        from_prism: bool,
    ) -> Option<Self> {
        // Drop consecutive near-duplicate points while preserving closure test.
        let mut clean_pts = Vec::with_capacity(pts.len());
        let mut clean_r = Vec::with_capacity(radii.len());
        let mut clean_c = Vec::with_capacity(colors.len());
        for i in 0..pts.len() {
            if clean_pts.last().is_none_or(|&prev: &Vec3| (pts[i] - prev).length() > 1e-3) {
                clean_pts.push(pts[i]);
                clean_r.push(radii[i]);
                clean_c.push(colors[i]);
            }
        }
        if clean_pts.len() < 2 {
            return None;
        }
        let n = clean_pts.len();
        let is_loop = n >= 4 && (clean_pts[0] - clean_pts[n - 1]).length() < 0.25;
        let mut cum_lens = Vec::with_capacity(n);
        cum_lens.push(0.0);
        let mut total_len = 0.0f32;
        for i in 0..n - 1 {
            total_len += (clean_pts[i + 1] - clean_pts[i]).length();
            cum_lens.push(total_len);
        }
        if total_len < 0.12 {
            return None;
        }
        let avg_radius = clean_r.iter().copied().sum::<f32>() / n as f32;

        // C1 Hermite tangents along smooth catenaries (`cos(angle) > 0.55`); keep sharp
        // wraps (`> 56°`, e.g. pulley loops and beam corners) piecewise-linear with zero bulge.
        let mut smooth_tangents = vec![None; n];
        if n >= 3 {
            let seg_dirs: Vec<Vec3> = (0..n - 1)
                .map(|i| (clean_pts[i + 1] - clean_pts[i]).normalize_or(Vec3::Z))
                .collect();
            for k in 1..n - 1 {
                if seg_dirs[k - 1].dot(seg_dirs[k]) > 0.55 {
                    smooth_tangents[k] = Some((seg_dirs[k - 1] + seg_dirs[k]).normalize_or(seg_dirs[k]));
                }
            }
            if is_loop && seg_dirs[n - 2].dot(seg_dirs[0]) > 0.55 {
                let t = (seg_dirs[n - 2] + seg_dirs[0]).normalize_or(seg_dirs[0]);
                smooth_tangents[0] = Some(t);
                smooth_tangents[n - 1] = Some(t);
            } else {
                if smooth_tangents[1].is_some() {
                    smooth_tangents[0] = Some(seg_dirs[0]);
                }
                if smooth_tangents[n - 2].is_some() {
                    smooth_tangents[n - 1] = Some(seg_dirs[n - 2]);
                }
            }
        }

        Some(Self {
            pts: clean_pts,
            radii: clean_r,
            colors: clean_c,
            cum_lens,
            smooth_tangents,
            plane_hint: plane_hint.normalize_or(Vec3::Y),
            total_len,
            avg_radius,
            is_loop,
            from_prism,
        })
    }

    fn eval_seg(&self, seg: usize, u: f32) -> (Vec3, Vec3, f32, [f32; 4]) {
        let u = u.clamp(0.0, 1.0);
        let p0 = self.pts[seg];
        let p1 = self.pts[seg + 1];
        let h = (self.cum_lens[seg + 1] - self.cum_lens[seg]).max(1e-6);
        let chord_dir = (p1 - p0).normalize_or(Vec3::Z);
        let r = self.radii[seg] + (self.radii[seg + 1] - self.radii[seg]) * u;
        let col = lerp_color(self.colors[seg], self.colors[seg + 1], u);

        if let (Some(t0), Some(t1)) = (self.smooth_tangents[seg], self.smooth_tangents[seg + 1]) {
            let u2 = u * u;
            let u3 = u2 * u;
            let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
            let h10 = u3 - 2.0 * u2 + u;
            let h01 = -2.0 * u3 + 3.0 * u2;
            let h11 = u3 - u2;
            let m0 = t0 * h;
            let m1 = t1 * h;
            let pos = p0 * h00 + m0 * h10 + p1 * h01 + m1 * h11;
            let dh00 = 6.0 * u2 - 6.0 * u;
            let dh10 = 3.0 * u2 - 4.0 * u + 1.0;
            let dh01 = -6.0 * u2 + 6.0 * u;
            let dh11 = 3.0 * u2 - 2.0 * u;
            let deriv = p0 * dh00 + m0 * dh10 + p1 * dh01 + m1 * dh11;
            (pos, deriv.normalize_or(chord_dir), r, col)
        } else {
            (p0.lerp(p1, u), chord_dir, r, col)
        }
    }
}

fn split_components(tris: &[InputTri]) -> Vec<Vec<usize>> {
    let mut v2t: HashMap<VertKey, Vec<usize>> = HashMap::with_capacity(tris.len() * 2);
    for (ti, t) in tris.iter().enumerate() {
        for &k in &t.keys {
            v2t.entry(k).or_default().push(ti);
        }
    }
    let mut visited = vec![false; tris.len()];
    let mut comps = Vec::new();
    for start in 0..tris.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(u) = stack.pop() {
            comp.push(u);
            for &k in &tris[u].keys {
                if let Some(nbrs) = v2t.get(&k) {
                    for &v in nbrs {
                        if !visited[v] {
                            visited[v] = true;
                            stack.push(v);
                        }
                    }
                }
            }
        }
        comps.push(comp);
    }
    comps
}

/// Pairs coplanar / near-coplanar triangle pairs sharing a quad diagonal inside
/// `comp_indices` into convex cyclic-order [`SideQuad`]s.
fn pair_side_quads(tris: &[InputTri], comp_indices: &[usize]) -> Vec<SideQuad> {
    let mut edge_to_tris: HashMap<EdgeKey, Vec<(usize, usize)>> =
        HashMap::with_capacity(comp_indices.len() * 2);
    for (li, &ti) in comp_indices.iter().enumerate() {
        let t = &tris[ti];
        for ei in 0..3 {
            let ka = t.keys[ei];
            let kb = t.keys[(ei + 1) % 3];
            if ka != kb {
                edge_to_tris.entry(ekey(ka, kb)).or_default().push((li, ei));
            }
        }
    }

    let mut paired = vec![false; comp_indices.len()];
    let mut quads = Vec::with_capacity(comp_indices.len() / 2);

    for (li, &ti) in comp_indices.iter().enumerate() {
        if paired[li] {
            continue;
        }
        let ta = &tris[ti];
        let mut best: Option<(f32, usize, usize, usize, usize, usize)> = None;

        for ea in 0..3 {
            let ka = ta.keys[ea];
            let kb = ta.keys[(ea + 1) % 3];
            let Some(inc) = edge_to_tris.get(&ekey(ka, kb)) else { continue };
            for &(lj, eb) in inc {
                if lj <= li || paired[lj] {
                    continue;
                }
                let tb = &tris[comp_indices[lj]];
                let ndot = ta.fn_unit.dot(tb.fn_unit);
                if ndot < 0.80 {
                    continue;
                }
                let a0 = ea;
                let a1 = (ea + 1) % 3;
                let a_opp = (ea + 2) % 3;
                let b0 = eb;
                let b1 = (eb + 1) % 3;
                let b_opp = (eb + 2) % 3;
                if !((tb.keys[b0] == ka && tb.keys[b1] == kb) || (tb.keys[b1] == ka && tb.keys[b0] == kb)) {
                    continue;
                }
                if tb.keys[b_opp] == ta.keys[a_opp] {
                    continue;
                }
                // Verify diagonal splits a convex quad in 3D: opposite corners lie on opposite
                // sides of the shared diagonal vector.
                let diag = ta.p[a1] - ta.p[a0];
                let d_len = diag.length();
                if d_len < 1e-5 {
                    continue;
                }
                let c_a = diag.cross(ta.p[a_opp] - ta.p[a0]);
                let c_b = diag.cross(tb.p[b_opp] - ta.p[a0]);
                if c_a.dot(c_b) >= 0.0 {
                    continue;
                }
                // Prefer longest shared diagonal + most coplanar normal match + UV continuity.
                let len_a0 = (ta.p[a_opp] - ta.p[a0]).length();
                let len_a1 = (ta.p[a_opp] - ta.p[a1]).length();
                let diag_bonus = if d_len >= len_a0.max(len_a1) * 0.92 { 1.0 } else { 0.0 };
                let (bm0, bm1) = if tb.keys[b0] == ka { (b0, b1) } else { (b1, b0) };
                let uv_cont = if (ta.uv[a0] - tb.uv[bm0]).length_squared() < 0.04
                    && (ta.uv[a1] - tb.uv[bm1]).length_squared() < 0.04
                {
                    0.5
                } else {
                    0.0
                };
                let score = ndot * 2.0 + diag_bonus + uv_cont;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, lj, a0, a1, a_opp, b_opp));
                }
            }
        }

        if let Some((_, lj, a0, a1, a_opp, b_opp)) = best {
            let tb = &tris[comp_indices[lj]];
            paired[li] = true;
            paired[lj] = true;

            let qv = [
                QuadVert { p: ta.p[a_opp], uv: ta.uv[a_opp], color: ta.color[a_opp], key: ta.keys[a_opp] },
                QuadVert { p: ta.p[a0], uv: ta.uv[a0], color: ta.color[a0], key: ta.keys[a0] },
                QuadVert { p: tb.p[b_opp], uv: tb.uv[b_opp], color: tb.color[b_opp], key: tb.keys[b_opp] },
                QuadVert { p: ta.p[a1], uv: ta.uv[a1], color: ta.color[a1], key: ta.keys[a1] },
            ];
            let normal = (ta.fn_unit + tb.fn_unit).normalize_or(ta.fn_unit);
            quads.push(SideQuad {
                v: qv,
                normal,
                tris: [comp_indices[li], comp_indices[lj]],
            });
        }
    }

    quads
}

/// Extracts thin `3..5`-sided prism cables via radial dihedral quad-ring cycles AND
/// detects wide `N >= 6`-sided 3D coiled cylinders / tree-trunk rings so they are
/// strictly preserved untouched.
///
/// Returns `(prism_cables, consumed_prism_tris, preserved_3d_coil_tris)`.
fn extract_prism_cables_and_3d_coils(
    quads: &[SideQuad],
) -> (Vec<CablePath>, HashSet<usize>, HashSet<usize>) {
    let mut edge_to_quads: HashMap<EdgeKey, Vec<(usize, usize)>> =
        HashMap::with_capacity(quads.len() * 4);
    for (qi, q) in quads.iter().enumerate() {
        for ei in 0..4 {
            edge_to_quads.entry(q.edge_key(ei)).or_default().push((qi, ei));
        }
    }

    // For each side quad, decide which opposite edge pair `(0,2)` or `(1,3)` is its radial-seam
    // pair (shared with neighboring prism sides at a radial bend angle `18°..150°`).
    // Radial-seam adjacency links quads around the SAME cross-section ring!
    let mut radial_adj: Vec<Vec<usize>> = vec![Vec::new(); quads.len()];
    let mut quad_radial_pair: Vec<Option<usize>> = vec![None; quads.len()];

    for (qi, q) in quads.iter().enumerate() {
        let mut best_pair: Option<(f32, usize, [usize; 2])> = None;
        for pair in 0..2usize {
            let e_a = pair;
            let e_b = pair + 2;
            let find_radial_nbr = |ei: usize| -> Option<(usize, f32)> {
                let inc = edge_to_quads.get(&q.edge_key(ei))?;
                if inc.len() != 2 {
                    return None;
                }
                let (nq, _) = if inc[0].0 == qi { inc[1] } else { inc[0] };
                let dot = q.normal.dot(quads[nq].normal).clamp(-1.0, 1.0);
                let ang = dot.acos().to_degrees();
                if (18.0..=150.0).contains(&ang) {
                    Some((nq, ang))
                } else {
                    None
                }
            };
            if let (Some((na, ang_a)), Some((nb, ang_b))) = (find_radial_nbr(e_a), find_radial_nbr(e_b)) {
                if na != nb {
                    let avg_ang = 0.5 * (ang_a + ang_b);
                    if best_pair.is_none_or(|b| avg_ang > b.0) {
                        best_pair = Some((avg_ang, pair, [na, nb]));
                    }
                }
            }
        }
        if let Some((_, pair, [na, nb])) = best_pair {
            quad_radial_pair[qi] = Some(pair);
            radial_adj[qi].push(na);
            radial_adj[qi].push(nb);
        }
    }

    // Keep only mutual radial-seam links (ensures ring edges vs axial edges agree across neighbors).
    let mut mutual: Vec<Vec<usize>> = vec![Vec::new(); quads.len()];
    for qi in 0..quads.len() {
        for &nq in &radial_adj[qi] {
            if radial_adj[nq].contains(&qi) && !mutual[qi].contains(&nq) {
                mutual[qi].push(nq);
            }
        }
    }

    struct TubeRing {
        quad_indices: Vec<usize>,
        sides: usize,
        rk0: Vec<VertKey>,
        rk1: Vec<VertKey>,
        c0: Vec3,
        c1: Vec3,
        r0: f32,
        r1: f32,
        col0: [f32; 4],
        col1: [f32; 4],
        plane_hint: Vec3,
    }

    let mut visited = vec![false; quads.len()];
    let mut thin_rings: Vec<TubeRing> = Vec::new();
    let mut preserved_3d_tris: HashSet<usize> = HashSet::new();

    for start in 0..quads.len() {
        if visited[start] || mutual[start].len() != 2 {
            continue;
        }
        // Walk a closed radial cycle of side quads.
        let mut cycle = vec![start];
        visited[start] = true;
        let mut prev = start;
        let mut cur = mutual[start][0];
        let mut closed = false;
        while cycle.len() <= 64 {
            if cur == start {
                closed = true;
                break;
            }
            if visited[cur] || mutual[cur].len() != 2 {
                break;
            }
            visited[cur] = true;
            cycle.push(cur);
            let next = if mutual[cur][0] == prev { mutual[cur][1] } else { mutual[cur][0] };
            prev = cur;
            cur = next;
        }
        if !closed || cycle.len() < 3 {
            continue;
        }

        // Extract the two cross-section end vertex rings (`end0`, `end1`) from the cycle's
        // non-radial (ring) opposite edges!
        let mut ring0_map: HashMap<VertKey, (Vec3, [f32; 4])> = HashMap::new();
        let mut ring1_map: HashMap<VertKey, (Vec3, [f32; 4])> = HashMap::new();

        // Propagate consistent ring0/ring1 orientation around the cycle.
        let mut end0_keys: HashSet<VertKey> = HashSet::new();
        for (step, &qi) in cycle.iter().enumerate() {
            let q = &quads[qi];
            let rad_pair = quad_radial_pair[qi].unwrap();
            let ring_ea = (rad_pair + 1) & 3;
            let ring_eb = (rad_pair + 3) & 3;
            let va0 = q.v[ring_ea];
            let va1 = q.v[(ring_ea + 1) & 3];
            let vb0 = q.v[ring_eb];
            let vb1 = q.v[(ring_eb + 1) & 3];

            let a_is_ring0 = if step == 0 {
                true
            } else {
                end0_keys.contains(&va0.key) || end0_keys.contains(&va1.key)
            };
            let (r0_verts, r1_verts) = if a_is_ring0 {
                ([va0, va1], [vb0, vb1])
            } else {
                ([vb0, vb1], [va0, va1])
            };
            for v in r0_verts {
                end0_keys.insert(v.key);
                ring0_map.entry(v.key).or_insert((v.p, v.color));
            }
            for v in r1_verts {
                ring1_map.entry(v.key).or_insert((v.p, v.color));
            }
        }

        if ring0_map.len() < 3 || ring1_map.len() < 3 {
            continue;
        }
        let ring_stats = |m: &HashMap<VertKey, (Vec3, [f32; 4])>| -> (Vec<VertKey>, Vec3, f32, [f32; 4]) {
            let mut ks: Vec<VertKey> = m.keys().copied().collect();
            ks.sort_unstable();
            let n = m.len() as f32;
            let mut c = Vec3::ZERO;
            let mut col = [0.0f32; 3];
            for &(p, cl) in m.values() {
                c += p;
                col[0] += cl[0];
                col[1] += cl[1];
                col[2] += cl[2];
            }
            c /= n;
            let r = m.values().map(|&(p, _)| (p - c).length()).sum::<f32>() / n;
            (ks, c, r, clamp_color([col[0] / n, col[1] / n, col[2] / n, 1.0]))
        };

        let (rk0, c0, r0, col0) = ring_stats(&ring0_map);
        let (rk1, c1, r1, col1) = ring_stats(&ring1_map);
        let sides = cycle.len();

        // Reject flat/V-folded lattice hole cycles (e.g. `mount_50 node=370` bridge webbing where
        // all normals point downward and inner/outer rings share nearly the same centroid `c0 ≈ c1`).
        // A true closed 3D cylinder/prism wraps outward normals 360° around a non-zero axis (`c1 != c0`).
        let mean_norm_len = (cycle.iter().map(|&qi| quads[qi].normal).sum::<Vec3>() / sides as f32).length();
        let axis_len = (c1 - c0).length();
        let rings_disjoint = ring0_map.keys().all(|k| !ring1_map.contains_key(k));
        if mean_norm_len >= 0.55 || axis_len <= 0.04 || !rings_disjoint {
            continue;
        }

        // CRITICAL 3D COIL / TREE-TRUNK SAFETY GUARD:
        // Any cylindrical ring with `>= 6` radial sides OR wide cross-section radius is already
        // a 3D coiled rope cylinder / tree-trunk band / post collar -> PRESERVE!
        // Sharp 3-sided triangular prisms (`sides == 3`, e.g. `Wood_19 node=347 p=6`) are never
        // rounded coils, so allow up to `0.60u` radius (still gated by `MIN_PRISM_ASPECT`).
        let max_r = if sides == 3 { 0.60 } else { MAX_PRISM_RADIUS };
        if sides >= 6 || r0.max(r1) > max_r {
            for &qi in &cycle {
                preserved_3d_tris.insert(quads[qi].tris[0]);
                preserved_3d_tris.insert(quads[qi].tris[1]);
            }
            continue;
        }

        thin_rings.push(TubeRing {
            quad_indices: cycle.clone(),
            sides,
            rk0,
            rk1,
            c0,
            c1,
            r0,
            r1,
            col0,
            col1,
            plane_hint: quads[cycle[0]].normal,
        });
    }

    // Chain consecutive `3..5`-sided `TubeRing`s sharing an identical vertex ring key (`rk`).
    let mut ring_map: HashMap<Vec<VertKey>, Vec<usize>> = HashMap::with_capacity(thin_rings.len() * 2);
    for (ri, r) in thin_rings.iter().enumerate() {
        ring_map.entry(r.rk0.clone()).or_default().push(ri);
        ring_map.entry(r.rk1.clone()).or_default().push(ri);
    }

    let mut used = vec![false; thin_rings.len()];
    let mut cables = Vec::new();
    let mut consumed_prism_tris: HashSet<usize> = HashSet::new();

    let mut walk_chain = |start_ri: usize, start_at_rk0: bool, used: &mut [bool]| {
        let mut pts = Vec::with_capacity(4);
        let mut radii = Vec::with_capacity(4);
        let mut colors = Vec::with_capacity(4);
        let mut chain_rings = vec![start_ri];
        used[start_ri] = true;

        let r0 = &thin_rings[start_ri];
        let mut cur_rk = if start_at_rk0 {
            pts.push(r0.c0);
            radii.push(r0.r0);
            colors.push(r0.col0);
            pts.push(r0.c1);
            radii.push(r0.r1);
            colors.push(r0.col1);
            r0.rk1.clone()
        } else {
            pts.push(r0.c1);
            radii.push(r0.r1);
            colors.push(r0.col1);
            pts.push(r0.c0);
            radii.push(r0.r0);
            colors.push(r0.col0);
            r0.rk0.clone()
        };
        let plane_hint = r0.plane_hint;

        loop {
            let Some(inc) = ring_map.get(&cur_rk) else { break };
            let mut next_ri = None;
            for &ri in inc {
                if !used[ri] && thin_rings[ri].sides == r0.sides {
                    next_ri = Some(ri);
                    break;
                }
            }
            let Some(ri) = next_ri else { break };
            used[ri] = true;
            chain_rings.push(ri);
            let rr = &thin_rings[ri];
            if rr.rk0 == cur_rk {
                pts.push(rr.c1);
                radii.push(rr.r1);
                colors.push(rr.col1);
                cur_rk = rr.rk1.clone();
            } else {
                pts.push(rr.c0);
                radii.push(rr.r0);
                colors.push(rr.col0);
                cur_rk = rr.rk0.clone();
            }
        }

        if let Some(path) = CablePath::from_samples(pts, radii, colors, plane_hint, true) {
            let aspect = path.total_len / (2.0 * path.avg_radius).max(0.04);
            if path.total_len >= 0.45 && aspect >= MIN_PRISM_ASPECT {
                for ri in chain_rings {
                    for &qi in &thin_rings[ri].quad_indices {
                        consumed_prism_tris.insert(quads[qi].tris[0]);
                        consumed_prism_tris.insert(quads[qi].tris[1]);
                    }
                }
                cables.push(path);
                return;
            }
        }
        // Short stubby 3D prism failing cable aspect check stays preserved!
        for ri in chain_rings {
            for &qi in &thin_rings[ri].quad_indices {
                preserved_3d_tris.insert(quads[qi].tris[0]);
                preserved_3d_tris.insert(quads[qi].tris[1]);
            }
        }
    };

    for (ri, r) in thin_rings.iter().enumerate() {
        if used[ri] {
            continue;
        }
        if ring_map.get(&r.rk0).is_some_and(|v| v.len() == 1) {
            walk_chain(ri, true, &mut used);
        } else if ring_map.get(&r.rk1).is_some_and(|v| v.len() == 1) {
            walk_chain(ri, false, &mut used);
        }
    }
    for ri in 0..thin_rings.len() {
        if !used[ri] {
            walk_chain(ri, true, &mut used);
        }
    }

    (cables, consumed_prism_tris, preserved_3d_tris)
}

/// Checks whether a connected component is a compact globular 3D knot or tight
/// 3D post-collar ring (such as `intro_10 node=128`, `menumap node=88`, or
/// `Wood_19 node=327 part=7` collar rings) that should be preserved untouched.
fn is_compact_3d_knot(tris: &[InputTri], comp: &[usize]) -> bool {
    if comp.len() < 10 {
        return false;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut planes: Vec<Vec3> = Vec::new();
    for &ti in comp {
        let t = &tris[ti];
        for &p in &t.p {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        if !planes.iter().any(|n| n.dot(t.fn_unit) > 0.90) {
            planes.push(t.fn_unit);
        }
    }
    let sp = hi - lo;
    let mut s = [sp.x, sp.y, sp.z];
    s.sort_by(|a, b| a.total_cmp(b));
    planes.len() >= 6 && s[0] > 0.20 && s[2] <= 1.60 && s[2] < 2.2 * s[1].max(1e-4)
}

#[derive(Clone, Copy)]
struct RibbonQuad {
    ek0: EdgeKey,
    ek1: EdgeKey,
    c0: Vec3,
    c1: Vec3,
    r0: f32,
    r1: f32,
    col0: [f32; 4],
    col1: [f32; 4],
    seg_len: f32,
    normal: Vec3,
    is_half_wing: bool,
}

struct RawRibbon {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    colors: Vec<[f32; 4]>,
    plane_hint: Vec3,
    total_len: f32,
    avg_radius: f32,
    is_half_wing: bool,
}

impl RawRibbon {
    fn sample_at_frac(&self, t: f32) -> (Vec3, f32, [f32; 4]) {
        if self.pts.len() <= 1 || self.total_len <= 1e-6 {
            return (self.pts[0], self.radii[0], self.colors[0]);
        }
        let target = t.clamp(0.0, 1.0) * self.total_len;
        let mut acc = 0.0f32;
        for i in 0..self.pts.len() - 1 {
            let sl = (self.pts[i + 1] - self.pts[i]).length();
            if acc + sl >= target || i + 2 == self.pts.len() {
                let lt = if sl > 1e-6 { ((target - acc) / sl).clamp(0.0, 1.0) } else { 0.0 };
                return (
                    self.pts[i].lerp(self.pts[i + 1], lt),
                    self.radii[i] + (self.radii[i + 1] - self.radii[i]) * lt,
                    lerp_color(self.colors[i], self.colors[i + 1], lt),
                );
            }
            acc += sl;
        }
        let last = self.pts.len() - 1;
        (self.pts[last], self.radii[last], self.colors[last])
    }
}

/// Extracts flat 2D ribbon strips, closed hoist loops (`mount_50 node=330/350`),
/// crossed-X strips, and V-folded twin-wing rope ribbons (`mount_50 node=370`,
/// `Fact_40 node=192 comp[2]`) from remaining unpaired `SideQuad`s.
fn extract_ribbon_cables(quads: &[SideQuad], kind: RopeCableKind) -> Vec<CablePath> {
    let opaque_frac = kind.opaque_width_frac();
    let mut rquads: Vec<RibbonQuad> = Vec::with_capacity(quads.len());

    for q in quads {
        let mut corners = q.v;
        let u_min = corners.iter().map(|c| c.uv.x).fold(f32::INFINITY, f32::min);
        let u_max = corners.iter().map(|c| c.uv.x).fold(f32::NEG_INFINITY, f32::max);
        let v_min = corners.iter().map(|c| c.uv.y).fold(f32::INFINITY, f32::min);
        let v_max = corners.iter().map(|c| c.uv.y).fold(f32::NEG_INFINITY, f32::max);
        let u_span = u_max - u_min;
        let v_span = v_max - v_min;
        // Skip degenerate zero-UV-area anchor caps (`Wood_19 node=342` 3-tri end discs).
        if u_span < 0.04 && v_span < 0.04 {
            continue;
        }

        // Order quad corners into two cross-edges `(lo0, hi0)` and `(lo1, hi1)` where `U`
        // runs across rope width and `V` runs along rope length. Also cleanly handles
        // constant-V bridge quads (`mount_50 node=330/350` top roller quad where `v_span == 0`).
        let (lo0, hi0, lo1, hi1) = if u_span >= 0.05 {
            corners.sort_by(|a, b| a.uv.x.total_cmp(&b.uv.x));
            let (mut a0, mut a1) = (corners[0], corners[1]);
            let (mut b0, mut b1) = (corners[2], corners[3]);
            if v_span >= 0.04 {
                if a0.uv.y > a1.uv.y {
                    std::mem::swap(&mut a0, &mut a1);
                }
                if b0.uv.y > b1.uv.y {
                    std::mem::swap(&mut b0, &mut b1);
                }
            } else {
                // Constant-V bridge quad: match spatial pairing so cross-edges don't twist!
                let d_same = (a0.p - b0.p).length_squared() + (a1.p - b1.p).length_squared();
                let d_swap = (a0.p - b1.p).length_squared() + (a1.p - b0.p).length_squared();
                if d_swap < d_same {
                    std::mem::swap(&mut b0, &mut b1);
                }
            }
            (a0, b0, a1, b1)
        } else {
            continue;
        };

        // Detect half-width V-folded wings (`u ∈ [0..0.5]` or `[0.5..1.0]`, like `mount_50 node=370`
        // and `Fact_40 node=192 comp[2]`) vs standard full-width ribbons (`u_span >= 0.70`).
        let is_half_wing = u_span <= 0.62 && ((u_min - 0.5).abs() < 0.12 || (u_max - 0.5).abs() < 0.12);

        let eval_cross = |a: QuadVert, b: QuadVert| -> (Vec3, f32, [f32; 4]) {
            let raw_w = (b.p - a.p).length();
            let du = b.uv.x - a.uv.x;
            let du_abs = du.abs();
            let (t, diam) = if is_half_wing {
                // Center slightly toward the shared `u = 0.5` spine edge so twin V-wings merge cleanly.
                let t_spine = if (a.uv.x - 0.5).abs() < (b.uv.x - 0.5).abs() { 0.35 } else { 0.65 };
                (t_spine, raw_w * opaque_frac * 1.15)
            } else if matches!(kind, RopeCableKind::AlpineHemp) && du_abs > 1.15 {
                // Shifted clamped UVs (`mount_50 node=330/350`: `U ∈ [-0.5..1.0]` / `[-1.2..1.0]`):
                // opaque rope sits centered at `u = 0.50` with width `opaque_frac / u_span`.
                let t_center = ((0.50 - a.uv.x) / du).clamp(0.15, 0.85);
                let frac = (opaque_frac / du_abs).min(0.92);
                (t_center, raw_w * frac)
            } else {
                (0.5, raw_w * opaque_frac)
            };
            let radius = (diam * 0.5).clamp(0.032, 0.28);
            (a.p.lerp(b.p, t), radius, lerp_color(a.color, b.color, t))
        };

        let (c0, r0, col0) = eval_cross(lo0, hi0);
        let (c1, r1, col1) = eval_cross(lo1, hi1);
        let seg_len = (c1 - c0).length();
        if seg_len < 0.06 {
            continue;
        }
        rquads.push(RibbonQuad {
            ek0: ekey(lo0.key, hi0.key),
            ek1: ekey(lo1.key, hi1.key),
            c0,
            c1,
            r0,
            r1,
            col0,
            col1,
            seg_len,
            normal: q.normal,
            is_half_wing,
        });
    }

    // Deduplicate identical back-to-back double-sided quads.
    let mut seen: HashSet<(EdgeKey, EdgeKey)> = HashSet::with_capacity(rquads.len());
    rquads.retain(|q| {
        let qk = if q.ek0 < q.ek1 { (q.ek0, q.ek1) } else { (q.ek1, q.ek0) };
        seen.insert(qk)
    });
    if rquads.is_empty() {
        return Vec::new();
    }

    // Chain connected ribbon quads across UV seams, following only straight/gentle continuations
    // at multi-way grid junctions (keeps bridge lattices crisp without 90° zig-zag turns).
    let mut node_quads: HashMap<EdgeKey, Vec<usize>> = HashMap::with_capacity(rquads.len() * 2);
    for (qi, q) in rquads.iter().enumerate() {
        node_quads.entry(q.ek0).or_default().push(qi);
        node_quads.entry(q.ek1).or_default().push(qi);
    }

    let mut used = vec![false; rquads.len()];
    let mut raw_ribbons: Vec<RawRibbon> = Vec::new();

    let walk = |start_ek: EdgeKey, start_qi: usize, used: &mut [bool], out_r: &mut Vec<RawRibbon>| {
        let q0 = rquads[start_qi];
        used[start_qi] = true;
        let mut pts = Vec::with_capacity(4);
        let mut radii = Vec::with_capacity(4);
        let mut colors = Vec::with_capacity(4);
        let mut cur_ek = if q0.ek0 == start_ek {
            pts.push(q0.c0);
            radii.push(q0.r0);
            colors.push(q0.col0);
            pts.push(q0.c1);
            radii.push(q0.r1);
            colors.push(q0.col1);
            q0.ek1
        } else {
            pts.push(q0.c1);
            radii.push(q0.r1);
            colors.push(q0.col1);
            pts.push(q0.c0);
            radii.push(q0.r0);
            colors.push(q0.col0);
            q0.ek0
        };
        let mut total_len = q0.seg_len;

        loop {
            let Some(inc) = node_quads.get(&cur_ek) else { break };
            let prev_dir = (pts[pts.len() - 1] - pts[pts.len() - 2]).normalize_or(Vec3::Z);
            let mut best: Option<(f32, usize)> = None;
            for &qi in inc {
                if used[qi] {
                    continue;
                }
                let qq = rquads[qi];
                let next_c = if qq.ek0 == cur_ek { qq.c1 } else { qq.c0 };
                let dir = (next_c - pts[pts.len() - 1]).normalize_or(Vec3::Z);
                let dot = prev_dir.dot(dir);
                // At 3+/4-way junctions, require continuation along same line (`dot > 0.45`).
                if inc.len() > 2 && dot < 0.45 {
                    continue;
                }
                if best.is_none_or(|b| dot > b.0) {
                    best = Some((dot, qi));
                }
            }
            let Some((_, qi)) = best else { break };
            let qq = rquads[qi];
            used[qi] = true;
            if qq.ek0 == cur_ek {
                pts.push(qq.c1);
                radii.push(qq.r1);
                colors.push(qq.col1);
                cur_ek = qq.ek1;
            } else {
                pts.push(qq.c0);
                radii.push(qq.r0);
                colors.push(qq.col0);
                cur_ek = qq.ek0;
            }
            total_len += qq.seg_len;
        }

        let avg_radius = radii.iter().copied().sum::<f32>() / radii.len().max(1) as f32;
        out_r.push(RawRibbon {
            pts,
            radii,
            colors,
            plane_hint: q0.normal,
            total_len,
            avg_radius,
            is_half_wing: q0.is_half_wing,
        });
    };

    for (qi, q) in rquads.iter().enumerate() {
        if used[qi] {
            continue;
        }
        if node_quads.get(&q.ek0).is_some_and(|v| v.len() == 1) {
            walk(q.ek0, qi, &mut used, &mut raw_ribbons);
        } else if node_quads.get(&q.ek1).is_some_and(|v| v.len() == 1) {
            walk(q.ek1, qi, &mut used, &mut raw_ribbons);
        }
    }
    for (qi, q) in rquads.iter().enumerate() {
        if !used[qi] {
            walk(q.ek0, qi, &mut used, &mut raw_ribbons);
        }
    }

    // Collapse crossed-X, back-to-back, and V-folded twin-wing ribbons by 5-station centerline
    // similarity (averaging positions, radii, and vertex lighting cleanly).
    let mut merged_used = vec![false; raw_ribbons.len()];
    let mut cables = Vec::with_capacity(raw_ribbons.len());

    for i in 0..raw_ribbons.len() {
        if merged_used[i] {
            continue;
        }
        merged_used[i] = true;
        let ra = &raw_ribbons[i];
        let samples_a = [0.00f32, 0.25, 0.50, 0.75, 1.00].map(|t| ra.sample_at_frac(t).0);
        let mut members: Vec<(usize, bool)> = vec![(i, false)];

        for j in i + 1..raw_ribbons.len() {
            if merged_used[j] {
                continue;
            }
            let rb = &raw_ribbons[j];
            if (ra.total_len - rb.total_len).abs() > 0.16 * ra.total_len.max(rb.total_len) + 0.30 {
                continue;
            }
            let samples_b = [0.00f32, 0.25, 0.50, 0.75, 1.00].map(|t| rb.sample_at_frac(t).0);
            let mut d_fwd = 0.0f32;
            let mut d_rev = 0.0f32;
            for k in 0..5 {
                d_fwd = d_fwd.max((samples_a[k] - samples_b[k]).length());
                d_rev = d_rev.max((samples_a[k] - samples_b[4 - k]).length());
            }
            let base_r = ra.avg_radius.max(rb.avg_radius);
            let tol = if ra.is_half_wing || rb.is_half_wing {
                (base_r * 3.4).clamp(0.24, 0.65)
            } else {
                (base_r * 2.2).clamp(0.16, 0.75)
            };
            if d_fwd.min(d_rev) <= tol {
                merged_used[j] = true;
                members.push((j, d_rev < d_fwd));
            }
        }

        let &(rep_idx, rep_rev) = members
            .iter()
            .max_by_key(|&&(idx, _)| raw_ribbons[idx].pts.len())
            .unwrap();
        let rep = &raw_ribbons[rep_idx];
        let m_count = rep.pts.len();
        let mut rep_cum = Vec::with_capacity(m_count);
        rep_cum.push(0.0f32);
        for k in 0..m_count.saturating_sub(1) {
            rep_cum.push(rep_cum[k] + (rep.pts[k + 1] - rep.pts[k]).length());
        }
        let inv_tot = 1.0 / rep.total_len.max(1e-6);
        let inv_m = 1.0 / members.len() as f32;
        let radius_boost = if rep.is_half_wing && members.len() >= 2 { 1.12 } else { 1.0 };

        let mut avg_pts = Vec::with_capacity(m_count);
        let mut avg_r = Vec::with_capacity(m_count);
        let mut avg_c = Vec::with_capacity(m_count);
        for &cum in &rep_cum {
            let raw_t = (cum * inv_tot).clamp(0.0, 1.0);
            let canon_t = if rep_rev { 1.0 - raw_t } else { raw_t };
            let mut p_acc = Vec3::ZERO;
            let mut r_acc = 0.0f32;
            let mut c_acc = [0.0f32; 3];
            for &(idx, is_rev) in &members {
                let st = if is_rev { 1.0 - canon_t } else { canon_t };
                let (sp, sr, sc) = raw_ribbons[idx].sample_at_frac(st);
                p_acc += sp;
                r_acc += sr;
                c_acc[0] += sc[0];
                c_acc[1] += sc[1];
                c_acc[2] += sc[2];
            }
            avg_pts.push(p_acc * inv_m);
            avg_r.push((r_acc * inv_m * radius_boost).clamp(0.032, 0.28));
            avg_c.push(clamp_color([c_acc[0] * inv_m, c_acc[1] * inv_m, c_acc[2] * inv_m, 1.0]));
        }

        if let Some(path) = CablePath::from_samples(avg_pts, avg_r, avg_c, rep.plane_hint, false) {
            cables.push(path);
        }
    }

    cables
}

// =============================================================================
// Winding-Safe 3D Helical Braided Rope Tube & Binding Collar Builders
// =============================================================================

#[inline]
fn make_vertex(pos: Vec3, normal: Vec3, uv: [f32; 2], color: [f32; 4]) -> Vertex {
    let n = normal.normalize_or(Vec3::Z);
    Vertex {
        position: pos.into(),
        color,
        uv0: uv,
        uv1: uv,
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: n.into(),
    }
}

#[inline]
fn push_tri_oriented(out: &mut Vec<Vertex>, a: Vertex, b: Vertex, c: Vertex, out_hint: Vec3) {
    let pa = Vec3::from(a.position);
    let pb = Vec3::from(b.position);
    let pc = Vec3::from(c.position);
    let geo = (pb - pa).cross(pc - pa);
    if geo.length_squared() < 1e-12 {
        return;
    }
    let avg_n = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
    let orient = if avg_n.length_squared() > 1e-4 { avg_n } else { out_hint };
    if geo.dot(orient) >= 0.0 {
        out.push(a);
        out.push(b);
        out.push(c);
    } else {
        out.push(a);
        out.push(c);
        out.push(b);
    }
}

#[inline]
fn push_quad_oriented(
    out: &mut Vec<Vertex>,
    v0: Vertex,
    v1: Vertex,
    v2: Vertex,
    v3: Vertex,
    out_hint: Vec3,
) {
    push_tri_oriented(out, v0, v1, v2, out_hint);
    push_tri_oriented(out, v0, v2, v3, out_hint);
}

#[inline]
fn rope_hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

/// Emits a watertight wrapped rope binding/whipping collar around an open cable end
/// (`3 * sides * 2` tris: beveled lip -> tightened wrap band -> beveled lip).
#[allow(clippy::too_many_arguments)]
fn emit_binding_collar(
    out: &mut Vec<Vertex>,
    center: Vec3,
    tan: Vec3,
    frame_u: Vec3,
    frame_v: Vec3,
    base_r: f32,
    sides: usize,
    v_band: [f32; 2],
    base_color: [f32; 4],
) {
    let half_l = (base_r * 1.15).clamp(0.06, 0.28);
    let r_end = base_r * 1.02;
    let r_mid = base_r * 1.26;
    let z_offs = [-half_l, -half_l * 0.62, half_l * 0.62, half_l];
    let rads = [r_end, r_mid, r_mid, r_end];
    let shades = [0.76f32, 0.94, 0.94, 0.76];
    let us = [0.0f32, 0.14, 0.66, 0.80];

    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(4);
    let mut norms: Vec<Vec<Vec3>> = Vec::with_capacity(4);
    for ri in 0..4 {
        let c = center + tan * z_offs[ri];
        let mut rp = Vec::with_capacity(sides);
        let mut rn = Vec::with_capacity(sides);
        let tilt = match ri {
            0 => -0.35f32,
            3 => 0.35f32,
            _ => 0.0,
        };
        for k in 0..sides {
            let ang = (k as f32 / sides as f32) * TAU;
            let (sa, ca) = ang.sin_cos();
            let rad = (frame_u * ca + frame_v * sa).normalize_or(frame_u);
            rp.push(c + rad * rads[ri]);
            rn.push((rad + tan * tilt).normalize_or(rad));
        }
        rings.push(rp);
        norms.push(rn);
    }

    let [v_lo, v_hi] = v_band;
    for ri in 0..3 {
        let c0 = clamp_color([base_color[0] * shades[ri], base_color[1] * shades[ri], base_color[2] * shades[ri], 1.0]);
        let c1 = clamp_color([base_color[0] * shades[ri + 1], base_color[1] * shades[ri + 1], base_color[2] * shades[ri + 1], 1.0]);
        for k in 0..sides {
            let kn = (k + 1) % sides;
            let va = v_lo + (k as f32 / sides as f32) * (v_hi - v_lo);
            let vb = v_lo + ((k + 1) as f32 / sides as f32) * (v_hi - v_lo);
            let v00 = make_vertex(rings[ri][k], norms[ri][k], [us[ri], va], c0);
            let v10 = make_vertex(rings[ri + 1][k], norms[ri + 1][k], [us[ri + 1], va], c1);
            let v11 = make_vertex(rings[ri + 1][kn], norms[ri + 1][kn], [us[ri + 1], vb], c1);
            let v01 = make_vertex(rings[ri][kn], norms[ri][kn], [us[ri], vb], c0);
            let hint = (norms[ri][k] + norms[ri + 1][k] + norms[ri + 1][kn] + norms[ri][kn])
                .normalize_or(norms[ri][k]);
            push_quad_oriented(out, v00, v10, v11, v01, hint);
        }
    }
}

/// Emits one smooth helical braided 3D hemp rope along `cable`, with parallel-transported
/// cross-sections, watertight end caps, and optional endpoint binding collars.
#[allow(clippy::too_many_arguments)]
fn emit_braided_cable(
    out: &mut Vec<Vertex>,
    cable: &CablePath,
    sides: usize,
    sub_per_curved: usize,
    emit_collars: bool,
    v_band: [f32; 2],
    u_phase: f32,
) -> usize {
    let n_segs = cable.pts.len().saturating_sub(1);
    if n_segs == 0 {
        return 0;
    }

    // Build sampled stations along the cable (subdividing smooth curved Hermite segments).
    let mut pts: Vec<Vec3> = Vec::with_capacity(n_segs * sub_per_curved + 1);
    let mut tans: Vec<Vec3> = Vec::with_capacity(n_segs * sub_per_curved + 1);
    let mut rads: Vec<f32> = Vec::with_capacity(n_segs * sub_per_curved + 1);
    let mut cols: Vec<[f32; 4]> = Vec::with_capacity(n_segs * sub_per_curved + 1);
    let mut dists: Vec<f32> = Vec::with_capacity(n_segs * sub_per_curved + 1);

    let mut acc_s = 0.0f32;
    for seg in 0..n_segs {
        let is_curved = cable.smooth_tangents[seg].is_some() && cable.smooth_tangents[seg + 1].is_some();
        let seg_len = cable.cum_lens[seg + 1] - cable.cum_lens[seg];
        let subs = if is_curved && seg_len > 0.35 { sub_per_curved.max(1) } else { 1 };
        let start_k = if seg == 0 { 0 } else { 1 };
        for k in start_k..=subs {
            let u = k as f32 / subs as f32;
            let (p, t, r, c) = cable.eval_seg(seg, u);
            if let Some(&prev) = pts.last() {
                acc_s += (p - prev).length();
            }
            pts.push(p);
            tans.push(t);
            let max_r = if cable.from_prism { 0.58 } else { 0.28 };
            rads.push(r.clamp(0.030, max_r));
            cols.push(c);
            dists.push(acc_s);
        }
    }

    let n_rings = pts.len();
    if n_rings < 2 {
        return 0;
    }

    // Parallel-transport orthonormal cross-section frames `(frame_u, frame_v)`.
    let mut frame_u = cable.plane_hint - tans[0] * cable.plane_hint.dot(tans[0]);
    if frame_u.length_squared() < 1e-4 {
        let ref_a = if tans[0].z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
        frame_u = ref_a.cross(tans[0]);
    }
    frame_u = frame_u.normalize_or(Vec3::X);

    let uv_rate = 1.0 / (cable.avg_radius * 7.5).max(0.45);
    let avg_step = acc_s / (n_rings - 1) as f32;
    // Enable subtle 3-lobe helical silhouette modulation only on finely sampled 6-sided ropes!
    let braid_amp = if sides == HERO_SIDES && avg_step <= cable.avg_radius * 6.5 { 0.055 } else { 0.0 };

    let mut frame_us = Vec::with_capacity(n_rings);
    let mut frame_vs = Vec::with_capacity(n_rings);
    let mut ring_pos: Vec<Vec<Vec3>> = Vec::with_capacity(n_rings);
    let mut ring_nrm: Vec<Vec<Vec3>> = Vec::with_capacity(n_rings);

    for i in 0..n_rings {
        let tan = tans[i];
        frame_u -= tan * frame_u.dot(tan);
        if frame_u.length_squared() < 1e-5 {
            let ref_a = if tan.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
            frame_u = ref_a.cross(tan);
        }
        frame_u = frame_u.normalize_or(Vec3::X);
        let frame_v = tan.cross(frame_u).normalize_or(Vec3::Y);
        frame_us.push(frame_u);
        frame_vs.push(frame_v);

        let r_base = rads[i];
        let phase = (u_phase + dists[i] * uv_rate) * TAU;
        let mut rp = Vec::with_capacity(sides);
        let mut rn = Vec::with_capacity(sides);
        for k in 0..sides {
            let ang = (k as f32 / sides as f32) * TAU;
            let (sa, ca) = ang.sin_cos();
            let radial = (frame_u * ca + frame_v * sa).normalize_or(frame_u);
            let lobe = if braid_amp > 0.0 { 1.0 + braid_amp * (3.0 * ang + phase).cos() } else { 1.0 };
            rp.push(pts[i] + radial * (r_base * lobe));
            rn.push(radial);
        }
        ring_pos.push(rp);
        ring_nrm.push(rn);
    }

    // For closed loops (e.g. `mount_50 node=330/350`), snap the last ring cleanly onto ring 0
    // for zero crack along the loop join!
    if cable.is_loop {
        ring_pos[n_rings - 1] = ring_pos[0].clone();
        ring_nrm[n_rings - 1] = ring_nrm[0].clone();
    }

    let [v_lo, v_hi] = v_band;
    for i in 0..n_rings - 1 {
        let u0 = u_phase + dists[i] * uv_rate;
        let u1 = u_phase + dists[i + 1] * uv_rate;
        for k in 0..sides {
            let kn = (k + 1) % sides;
            let va = v_lo + (k as f32 / sides as f32) * (v_hi - v_lo);
            let vb = v_lo + ((k + 1) as f32 / sides as f32) * (v_hi - v_lo);
            let v00 = make_vertex(ring_pos[i][k], ring_nrm[i][k], [u0, va], cols[i]);
            let v10 = make_vertex(ring_pos[i + 1][k], ring_nrm[i + 1][k], [u1, va], cols[i + 1]);
            let v11 = make_vertex(ring_pos[i + 1][kn], ring_nrm[i + 1][kn], [u1, vb], cols[i + 1]);
            let v01 = make_vertex(ring_pos[i][kn], ring_nrm[i][kn], [u0, vb], cols[i]);
            let hint = (ring_nrm[i][k] + ring_nrm[i + 1][k] + ring_nrm[i + 1][kn] + ring_nrm[i][kn])
                .normalize_or(ring_nrm[i][k]);
            push_quad_oriented(out, v00, v10, v11, v01, hint);
        }
    }

    let mut collars = 0usize;
    if !cable.is_loop {
        // Watertight end caps (`sides - 2` tris each).
        let v_mid = 0.5 * (v_lo + v_hi);
        for (ei, outward) in [(0usize, -tans[0]), (n_rings - 1, tans[n_rings - 1])] {
            let n = outward.normalize_or(Vec3::Z);
            let c = clamp_color([cols[ei][0] * 0.78, cols[ei][1] * 0.78, cols[ei][2] * 0.78, 1.0]);
            let v0 = make_vertex(ring_pos[ei][0], n, [0.15, v_mid], c);
            for k in 1..sides - 1 {
                let vk = make_vertex(ring_pos[ei][k], n, [0.35, v_mid], c);
                let vkn = make_vertex(ring_pos[ei][k + 1], n, [0.55, v_mid], c);
                push_tri_oriented(out, v0, vk, vkn, n);
            }
        }

        // Wrapped binding collars seated cleanly inside both open endpoints on full-length cables.
        if emit_collars && acc_s >= (cable.avg_radius * 10.0).max(1.2) {
            let inset0 = (rads[0] * 1.45).min(acc_s * 0.15);
            let inset1 = (rads[n_rings - 1] * 1.45).min(acc_s * 0.15);
            let c0_pos = pts[0] + tans[0] * inset0;
            let c1_pos = pts[n_rings - 1] - tans[n_rings - 1] * inset1;
            emit_binding_collar(
                out,
                c0_pos,
                tans[0],
                frame_us[0],
                frame_vs[0],
                rads[0],
                sides,
                v_band,
                cols[0],
            );
            emit_binding_collar(
                out,
                c1_pos,
                tans[n_rings - 1],
                frame_us[n_rings - 1],
                frame_vs[n_rings - 1],
                rads[n_rings - 1],
                sides,
                v_band,
                cols[n_rings - 1],
            );
            collars = 2;
        }
    }
    collars
}

/// Cleanly re-emits preserved 3D post-collar triangles inside a mixed draw
/// (such as `Wood_19 node=327 part=7`) mapped into `v_band` with welded smooth normals.
fn emit_preserved_3d_passthrough(
    out: &mut Vec<Vertex>,
    tris: &[InputTri],
    tri_indices: &[usize],
    v_band: [f32; 2],
) {
    if tri_indices.is_empty() {
        return;
    }
    let mut vn_acc: HashMap<VertKey, Vec3> = HashMap::with_capacity(tri_indices.len());
    for &ti in tri_indices {
        let t = &tris[ti];
        for &k in &t.keys {
            *vn_acc.entry(k).or_insert(Vec3::ZERO) += t.fn_unit * t.area;
        }
    }
    let [v_lo, v_hi] = v_band;
    for &ti in tri_indices {
        let t = &tris[ti];
        let mut vs = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; 3];
        for k in 0..3 {
            let n = vn_acc
                .get(&t.keys[k])
                .copied()
                .unwrap_or(t.fn_unit)
                .normalize_or(t.fn_unit);
            // Remap original U -> atlas V band (periodic around strand) and V -> atlas U (along rope).
            let u_len = t.uv[k].y;
            let v_frac = t.uv[k].x.rem_euclid(1.0);
            let v_atlas = v_lo + v_frac * (v_hi - v_lo);
            vs[k] = make_vertex(t.p[k], n, [u_len, v_atlas], clamp_color(t.color[k]));
        }
        push_tri_oriented(out, vs[0], vs[1], vs[2], t.fn_unit);
    }
}

// =============================================================================
// Top-Level 3D Braided Suspension Rope Mesh Builder
// =============================================================================

/// Converts a static rope draw (`orig_verts`) of type [`RopeCableKind`] into
/// smooth 3D helical braided hemp cables while preserving already-3D coiled rope
/// bands around posts/tree trunks and 3D knots untouched (`empty` output).
pub fn build_rope_cable_mesh(
    orig_verts: &[Vertex],
    kind: RopeCableKind,
) -> (Vec<Vertex>, RopeCableStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), RopeCableStats::default());
    }

    let mut tris = Vec::with_capacity(input_triangles);
    for chunk in orig_verts.chunks_exact(3) {
        let p = [
            Vec3::from(chunk[0].position),
            Vec3::from(chunk[1].position),
            Vec3::from(chunk[2].position),
        ];
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        let g = (p[1] - p[0]).cross(p[2] - p[0]);
        let len2 = g.length();
        if len2 < 1e-6 {
            continue;
        }
        let uv = [
            Vec2::from(chunk[0].uv0),
            Vec2::from(chunk[1].uv0),
            Vec2::from(chunk[2].uv0),
        ];
        if !uv[0].is_finite() || !uv[1].is_finite() || !uv[2].is_finite() {
            continue;
        }
        tris.push(InputTri {
            p,
            uv,
            color: [chunk[0].color, chunk[1].color, chunk[2].color],
            fn_unit: g / len2,
            area: len2 * 0.5,
            keys: [vkey(p[0]), vkey(p[1]), vkey(p[2])],
        });
    }

    if tris.is_empty() {
        return (Vec::new(), RopeCableStats { input_triangles, ..Default::default() });
    }

    let comps = split_components(&tris);
    let mut cables: Vec<CablePath> = Vec::new();
    let mut all_ribbon_quads: Vec<SideQuad> = Vec::new();
    let mut preserved_3d_components = 0usize;
    let mut preserved_3d_tris_all: Vec<usize> = Vec::new();

    for comp in &comps {
        // Check compact 3D knots / tight post collars FIRST so the entire 3D solid component
        // is preserved cleanly without leaking individual knot triangles into ribbon extraction.
        if is_compact_3d_knot(&tris, comp) {
            preserved_3d_components += 1;
            preserved_3d_tris_all.extend_from_slice(comp);
            continue;
        }

        let side_quads = pair_side_quads(&tris, comp);
        let (prism_cables, consumed_prism, preserved_coil) =
            extract_prism_cables_and_3d_coils(&side_quads);

        let had_prism = !prism_cables.is_empty();
        let had_preserved_coil = !preserved_coil.is_empty();
        cables.extend(prism_cables);

        if !had_prism && had_preserved_coil && preserved_coil.len() * 2 >= comp.len() {
            preserved_3d_components += 1;
            preserved_3d_tris_all.extend_from_slice(comp);
            continue;
        }

        if had_preserved_coil {
            preserved_3d_components += 1;
            for &ti in comp {
                if preserved_coil.contains(&ti) {
                    preserved_3d_tris_all.push(ti);
                }
            }
        }

        // Remaining quads not part of a prism cable or preserved 3D coil -> collect into the
        // draw-wide ribbon pool so crossed-X / back-to-back disjoint planes collapse cleanly!
        let rem_quads: Vec<SideQuad> = side_quads
            .into_iter()
            .filter(|q| {
                !consumed_prism.contains(&q.tris[0])
                    && !consumed_prism.contains(&q.tris[1])
                    && !preserved_coil.contains(&q.tris[0])
                    && !preserved_coil.contains(&q.tris[1])
            })
            .collect();

        all_ribbon_quads.extend(rem_quads);
    }

    if !all_ribbon_quads.is_empty() {
        cables.extend(extract_ribbon_cables(&all_ribbon_quads, kind));
    }

    // If ZERO genuine rope cables were extracted (e.g. a pure 3D knot or tree-trunk coil draw),
    // return empty so `append_rope_cable_modern_geometry` returns `None` and original 3D geometry
    // + original material remain 100% untouched!
    if cables.is_empty() {
        return (
            Vec::new(),
            RopeCableStats {
                input_triangles,
                preserved_3d_components,
                ..Default::default()
            },
        );
    }

    let prism_cables = cables.iter().filter(|c| c.from_prism).count();
    let ribbon_cables = cables.len() - prism_cables;

    // Adaptive LOD planning keeping every draw strictly `<= MAX_DRAW_TRIS` (`5,800`).
    let estimate_tris = |sides: usize, sub_curved: usize, with_collars: bool| -> usize {
        let mut tot = preserved_3d_tris_all.len();
        for c in &cables {
            let n_segs = c.pts.len().saturating_sub(1);
            let mut spans = 0usize;
            for seg in 0..n_segs {
                let is_curved = c.smooth_tangents[seg].is_some() && c.smooth_tangents[seg + 1].is_some();
                let seg_len = c.cum_lens[seg + 1] - c.cum_lens[seg];
                spans += if is_curved && seg_len > 0.35 { sub_curved.max(1) } else { 1 };
            }
            tot += spans * sides * 2;
            if !c.is_loop {
                tot += (sides - 2) * 2; // end caps
                if with_collars && c.total_len >= (c.avg_radius * 10.0).max(1.2) {
                    tot += sides * 6 * 2; // 2 endpoint collars
                }
            }
        }
        tot
    };

    let mut sides = HERO_SIDES;
    let mut sub_curved = 3usize;
    let mut emit_collars = cables.len() <= 24;
    let mut use_lean_lod = false;

    if estimate_tris(sides, sub_curved, emit_collars) > LEAN_LOD_TRI_THRESHOLD {
        use_lean_lod = true;
        sides = LEAN_SIDES;
        sub_curved = 2;
    }
    if estimate_tris(sides, sub_curved, emit_collars) > MAX_DRAW_TRIS {
        sub_curved = 1;
    }
    if estimate_tris(sides, sub_curved, emit_collars) > MAX_DRAW_TRIS {
        emit_collars = false;
    }

    let est = estimate_tris(sides, sub_curved, emit_collars);
    let mut out = Vec::with_capacity(est * 3 + 64);
    let v_band = kind.atlas_v_band();
    let mut binding_collars = 0usize;

    for (ci, cable) in cables.iter().enumerate() {
        let sx = (cable.pts[0].x * 10.0).round() as i32;
        let sy = (cable.pts[0].y * 10.0).round() as i32 ^ (ci as i32 * 37);
        let u_phase = rope_hash(sx, sy, 811);
        binding_collars += emit_braided_cable(
            &mut out,
            cable,
            sides,
            sub_curved,
            emit_collars,
            v_band,
            u_phase,
        );
        if out.len() / 3 >= MAX_DRAW_TRIS {
            break;
        }
    }

    // In a mixed draw (e.g. `Wood_19 node=327 part=7`), keep preserved 3D post-collar rings intact!
    if !preserved_3d_tris_all.is_empty() && (out.len() / 3 + preserved_3d_tris_all.len()) <= MAX_DRAW_TRIS {
        emit_preserved_3d_passthrough(&mut out, &tris, &preserved_3d_tris_all, v_band);
    }

    let stats = RopeCableStats {
        input_triangles,
        ribbon_cables,
        prism_cables,
        preserved_3d_components,
        total_cables: cables.len(),
        binding_collars,
        used_lean_lod: use_lean_lod,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 5-Band Procedural Braided Suspension-Rope PBR Atlas
//   Band 0 [y =   0..102]: AlpineHemp    (`mountain/mo_rope01.gf`  — snow-frosted golden hemp)
//   Band 1 [y = 102..205]: FactoryTarred (`factory/fac_rope.gf`    — oil-darkened tarred hemp)
//   Band 2 [y = 205..307]: ForestGolden  (`wood/wood_rope01.gf`    — warm golden-tan forest hemp)
//   Band 3 [y = 307..410]: NavalBleached (`lumsea/lum_rope.gf`     — sun-bleached salted naval hemp)
//   Band 4 [y = 410..512]: TempleGold    (`templeptz/ptz_rope.gf`  — warm golden-amber temple hemp)
// =============================================================================

#[inline]
fn vnoise_periodic(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let x0 = ix.rem_euclid(px);
    let x1 = (ix + 1).rem_euclid(px);
    let y0 = iy.rem_euclid(py);
    let y1 = (iy + 1).rem_euclid(py);
    let c00 = rope_hash(x0, y0, seed);
    let c10 = rope_hash(x1, y0, seed);
    let c01 = rope_hash(x0, y1, seed);
    let c11 = rope_hash(x1, y1, seed);
    let a = c00 + (c10 - c00) * sx;
    let b = c01 + (c11 - c01) * sx;
    a + (b - a) * sy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, fx: i32, fy: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut cx = fx;
    let mut cy = fy;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * cx as f32, v * cy as f32, cx, cy, seed + oct * 41) * amp;
        norm += amp;
        amp *= 0.5;
        cx *= 2;
        cy *= 2;
    }
    sum / norm.max(1e-6)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Evaluates seamless 3-strand Z-laid helical braided rope height, albedo, metallic,
/// and roughness for band `0..5` (`lu, lv ∈ [0, 1)` periodic in BOTH axes!).
fn eval_braided_cable_band(band: usize, lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let seed = (band as u32 + 1) * 157;
    let macro_var = fbm_periodic(lu, lv, 6, 3, 3, seed + 13);
    let med_var = fbm_periodic(lu, lv, 12, 6, 2, seed + 37);

    // Seamless 3-strand helical braid (`6` twists per U tile, `3` strands around V circumference).
    let warp = (macro_var - 0.5) * 0.12 + (med_var - 0.5) * 0.045;
    let helix = (6.0 * lu + 3.0 * lv + warp).rem_euclid(1.0);
    let s = (helix - 0.5) * 2.0; // [-1, 1] across each twisted strand
    let dome = (1.0 - s * s).max(0.0).powf(0.70);

    // Spun plant fibers running longitudinally along each helical strand + counter-laid S-yarns.
    let along_u = (lu - 2.0 * lv).rem_euclid(1.0);
    let across_v = (2.0 * lu + lv).rem_euclid(1.0);
    let fiber_long = fbm_periodic(along_u, across_v, 6, 36, 3, seed + 67);
    let fiber_micro = fbm_periodic(along_u, across_v, 12, 72, 2, seed + 113);
    let sub_yarn = 0.5 + 0.5 * (TAU * (12.0 * lu - 6.0 * lv + (macro_var - 0.5) * 0.45)).sin();
    let fray_whisker = smoothstep(0.72, 0.92, fiber_micro * 0.65 + fiber_long * 0.35);

    let h = 0.55 * dome
        + 0.13 * sub_yarn * (0.28 + 0.72 * dome)
        + 0.20 * fiber_long
        + 0.12 * fiber_micro;

    let groove_ao = 0.36 + 0.64 * smoothstep(0.02, 0.46, dome);
    let ft = fiber_long * 0.64 + fiber_micro * 0.36;

    match band {
        // Band 0: AlpineHemp (`mountain/mo_rope01.gf`)
        // Warm golden-ochre alpine hemp dusted with crisp mountain frost/snow rime in crevices & tips.
        0 => {
            let crevice = [0.220, 0.145, 0.055];
            let dark = [0.470, 0.335, 0.125];
            let mid = [0.665, 0.500, 0.205];
            let ridge = [0.835, 0.680, 0.340];
            let snow_frost = [0.835, 0.885, 0.945];

            let mut col = mix3(dark, mid, smoothstep(0.16, 0.74, ft));
            col = mix3(col, ridge, smoothstep(0.32, 0.92, dome * 0.65 + ft * 0.35) * 0.78);
            col = mix3(crevice, col, smoothstep(0.0, 0.30, dome));
            let weather = 0.88 + 0.22 * macro_var;
            for c in &mut col {
                *c = (*c * groove_ao * weather).clamp(0.04, 0.95);
            }

            // Crisp alpine rime frost settled in windswept patches and strand shoulders.
            let frost_noise = fbm_periodic(lu, lv, 8, 8, 3, seed + 223);
            let frost_mask = smoothstep(0.56, 0.82, frost_noise * 0.72 + (1.0 - dome) * 0.28 + fray_whisker * 0.22);
            col = mix3(col, snow_frost, frost_mask * 0.52);

            let roughness = (0.935 - 0.075 * dome - 0.08 * frost_mask).clamp(0.78, 0.95);
            (h, col, 0.0, roughness)
        }
        // Band 1: FactoryTarred (`factory/fac_rope.gf`)
        // Oil-darkened tarred industrial hemp with dark grease crevices & abraded tan-grey fiber crests.
        1 => {
            let tar_crevice = [0.095, 0.082, 0.068];
            let tar_dark = [0.235, 0.208, 0.168];
            let ind_mid = [0.435, 0.395, 0.325];
            let abraded_ridge = [0.635, 0.585, 0.490];
            let grit_fleck = [0.745, 0.690, 0.580];

            let grease_pool = smoothstep(0.42, 0.78, (1.0 - dome) * 0.68 + (1.0 - macro_var) * 0.48);
            let mut col = mix3(tar_dark, ind_mid, smoothstep(0.18, 0.76, ft));
            col = mix3(col, abraded_ridge, smoothstep(0.36, 0.92, dome * 0.68 + ft * 0.32) * 0.78);
            col = mix3(col, grit_fleck, fray_whisker * dome * 0.40);
            col = mix3(tar_crevice, col, smoothstep(0.0, 0.32, dome));
            col = mix3(col, tar_crevice, grease_pool * 0.44);
            let weather = 0.85 + 0.24 * macro_var;
            for c in &mut col {
                *c = (*c * groove_ao * weather).clamp(0.025, 0.88);
            }

            // Tarred/oiled crevices show subtle industrial slickness (`0.68`), abraded hemp stays matte (`0.92`).
            let roughness = (0.91 - 0.18 * grease_pool - 0.05 * dome + 0.03 * fray_whisker).clamp(0.68, 0.93);
            let metallic = (0.035 * grease_pool).clamp(0.0, 0.04);
            (h, col, metallic, roughness)
        }
        // Band 2: ForestGolden (`wood/wood_rope01.gf`)
        // Sunlit warm golden-tan forest manila hemp matching `wood_rope01.gf`.
        2 => {
            let crevice = [0.215, 0.168, 0.105];
            let dark = [0.430, 0.365, 0.260];
            let mid = [0.605, 0.535, 0.395];
            let ridge = [0.795, 0.725, 0.565];
            let straw = [0.895, 0.835, 0.685];

            let mut col = mix3(dark, mid, smoothstep(0.16, 0.74, ft));
            col = mix3(col, ridge, smoothstep(0.32, 0.92, dome * 0.66 + ft * 0.34) * 0.80);
            col = mix3(col, straw, fray_whisker * dome * 0.52);
            col = mix3(crevice, col, smoothstep(0.0, 0.28, dome));
            let weather = 0.88 + 0.22 * macro_var;
            for c in &mut col {
                *c = (*c * groove_ao * weather).clamp(0.035, 0.96);
            }

            let roughness = (0.945 - 0.080 * dome - 0.018 * ft).clamp(0.84, 0.95);
            (h, col, 0.0, roughness)
        }
        // Band 3: NavalBleached (`lumsea/lum_rope.gf`)
        // Sun-bleached, sea-salted ivory-cream warship rigging hemp with subtle sandy crevices.
        3 => {
            let crevice = [0.325, 0.275, 0.210];
            let dark = [0.565, 0.510, 0.420];
            let mid = [0.760, 0.710, 0.610];
            let ridge = [0.895, 0.865, 0.790];
            let sea_salt = [0.955, 0.945, 0.905];

            let mut col = mix3(dark, mid, smoothstep(0.15, 0.72, ft));
            col = mix3(col, ridge, smoothstep(0.30, 0.90, dome * 0.66 + ft * 0.34) * 0.82);
            col = mix3(crevice, col, smoothstep(0.0, 0.28, dome));
            let weather = 0.90 + 0.18 * macro_var;
            for c in &mut col {
                *c = (*c * groove_ao * weather).clamp(0.06, 0.97);
            }

            // Sea-salt bleaching along sun-exposed strand crowns and frayed whiskers.
            let salt_noise = fbm_periodic(lu, lv, 8, 8, 3, seed + 251);
            let salt_mask = smoothstep(0.50, 0.80, salt_noise * 0.65 + dome * 0.35 + fray_whisker * 0.25);
            col = mix3(col, sea_salt, salt_mask * 0.42);

            let roughness = (0.945 - 0.070 * dome - 0.025 * salt_mask).clamp(0.84, 0.95);
            (h, col, 0.0, roughness)
        }
        // Band 4: TempleGold (`templeptz/ptz_rope.gf`)
        // Warm golden-amber ceremonial Teensie temple hemp matching `ptz_rope.gf`.
        _ => {
            let crevice = [0.245, 0.145, 0.045];
            let dark = [0.520, 0.355, 0.110];
            let mid = [0.745, 0.555, 0.185];
            let ridge = [0.915, 0.755, 0.310];
            let gold_sheen = [0.965, 0.855, 0.465];

            let mut col = mix3(dark, mid, smoothstep(0.16, 0.74, ft));
            col = mix3(col, ridge, smoothstep(0.32, 0.92, dome * 0.66 + ft * 0.34) * 0.82);
            col = mix3(col, gold_sheen, fray_whisker * dome * 0.48);
            col = mix3(crevice, col, smoothstep(0.0, 0.28, dome));
            let weather = 0.89 + 0.20 * macro_var;
            for c in &mut col {
                *c = (*c * groove_ao * weather).clamp(0.04, 0.97);
            }

            let roughness = (0.915 - 0.085 * dome - 0.020 * ft).clamp(0.79, 0.93);
            let metallic = (0.022 * dome).clamp(0.0, 0.03);
            (h, col, metallic, roughness)
        }
    }
}

/// Synthesizes the 512×512 pure-Rust 5-band braided suspension-rope PBR atlas
/// (`AlpineHemp`, `FactoryTarred`, `ForestGolden`, `NavalBleached`, `TempleGold`).
pub fn build_rope_cable_pbr_textures() -> RopeCablePbrTextures {
    let size = ROPE_CABLE_ATLAS_SIZE as usize;
    let bands: [(usize, usize); 5] = [
        (0, 102),
        (102, 205),
        (205, 307),
        (307, 410),
        (410, size),
    ];

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];

    for (band, &(y_start, y_end)) in bands.iter().enumerate() {
        let bh = y_end - y_start;
        let mut heights = vec![0.0f32; size * bh];
        let mut mets = vec![0.0f32; size * bh];
        let mut roughs = vec![0.0f32; size * bh];

        // 8px periodic wrapped bleed top & bottom so 360° circumference & mips never seam or leak!
        let pad = 8.0f32;
        let inner_h = (bh as f32 - 2.0 * pad).max(1.0);
        for y in 0..bh {
            let lv = ((y as f32 + 0.5 - pad) / inner_h).rem_euclid(1.0);
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = eval_braided_cable_band(band, lu, lv);
                let li = y * size + x;
                heights[li] = h;
                mets[li] = met;
                roughs[li] = rgh;

                let gi = ((y_start + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive opaque `PbrCharacter`
            }
        }

        // Bold DirectX `-Y` Sobel normals (`nx = -dH/du`, `ny = -dH/dv`), periodic along X.
        let strength = match band {
            0 => 6.4,
            1 => 6.6,
            2 => 6.2,
            3 => 6.2,
            _ => 6.4,
        };
        for y in 0..bh {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(bh - 1);
            for x in 0..size {
                let xm = if x == 0 { size - 1 } else { x - 1 };
                let xp = if x + 1 == size { 0 } else { x + 1 };

                let tl = heights[ym * size + xm];
                let t = heights[ym * size + x];
                let tr = heights[ym * size + xp];
                let l = heights[y * size + xm];
                let r = heights[y * size + xp];
                let bl = heights[yp * size + xm];
                let b = heights[yp * size + x];
                let br = heights[yp * size + xp];

                let dh_dx = ((tr + 2.0 * r + br) - (tl + 2.0 * l + bl)) * 0.125;
                let dh_dy = ((bl + 2.0 * b + br) - (tl + 2.0 * t + tr)) * 0.125;
                let n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();

                let li = y * size + x;
                let gi = ((y_start + y) * size + x) * 4;
                pbr[gi] = to_u8(n.x * 0.5 + 0.5);
                pbr[gi + 1] = to_u8(n.y * 0.5 + 0.5);
                pbr[gi + 2] = to_u8(mets[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    RopeCablePbrTextures {
        albedo_emissive: Image {
            width: ROPE_CABLE_ATLAS_SIZE,
            height: ROPE_CABLE_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: ROPE_CABLE_ATLAS_SIZE,
            height: ROPE_CABLE_ATLAS_SIZE,
            rgba: pbr,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_vert(p: Vec3, uv: [f32; 2], n: Vec3) -> Vertex {
        Vertex {
            position: p.into(),
            color: [0.95, 0.93, 0.88, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize_or(Vec3::Z).into(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        out: &mut Vec<Vertex>,
        p00: Vec3,
        p10: Vec3,
        p11: Vec3,
        p01: Vec3,
        uv00: [f32; 2],
        uv10: [f32; 2],
        uv11: [f32; 2],
        uv01: [f32; 2],
    ) {
        let n = (p10 - p00).cross(p11 - p00).normalize_or(Vec3::Y);
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p10, uv10, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p01, uv01, n));
    }

    fn build_prism_rope(pts: &[Vec3], r: f32, sides: usize) -> Vec<Vertex> {
        let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(pts.len());
        let d0 = (pts[1] - pts[0]).normalize();
        let ref_a = if d0.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
        let mut u = ref_a.cross(d0).normalize();
        for i in 0..pts.len() {
            let tan = if i == 0 {
                (pts[1] - pts[0]).normalize()
            } else if i + 1 == pts.len() {
                (pts[i] - pts[i - 1]).normalize()
            } else {
                ((pts[i + 1] - pts[i]).normalize() + (pts[i] - pts[i - 1]).normalize()).normalize()
            };
            u = (u - tan * u.dot(tan)).normalize_or(Vec3::X);
            let v = tan.cross(u).normalize();
            let mut ring = Vec::with_capacity(sides);
            for k in 0..sides {
                let a = (k as f32 / sides as f32) * TAU;
                ring.push(pts[i] + (u * a.cos() + v * a.sin()) * r);
            }
            rings.push(ring);
        }
        let mut out = Vec::new();
        for s in 0..pts.len() - 1 {
            for k in 0..sides {
                let kn = (k + 1) % sides;
                push_quad(
                    &mut out,
                    rings[s][k],
                    rings[s][kn],
                    rings[s + 1][kn],
                    rings[s + 1][k],
                    [k as f32 / sides as f32, -(s as f32) * 2.0],
                    [(k + 1) as f32 / sides as f32, -(s as f32) * 2.0],
                    [(k + 1) as f32 / sides as f32, -((s + 1) as f32) * 2.0],
                    [k as f32 / sides as f32, -((s + 1) as f32) * 2.0],
                );
            }
        }
        out
    }

    fn assert_valid_cable_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32, v_band: [f32; 2]) {
        assert!(!mesh.is_empty(), "expected non-empty 3D braided rope mesh");
        assert_eq!(mesh.len() % 3, 0);
        let pad_v = Vec3::splat(pad);
        let mut flipped = 0usize;
        for v in mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite pos {p:?}");
            assert!(n.is_finite(), "non-finite norm {n:?}");
            assert!((n.length() - 1.0).abs() < 1e-3, "non-unit normal len={}", n.length());
            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
            assert!(
                v.uv0[1] >= v_band[0] - 1e-4 && v.uv0[1] <= v_band[1] + 1e-4,
                "atlas V {} escaped band {:?}",
                v.uv0[1],
                v_band
            );
            assert!(
                p.cmpge(src_lo - pad_v).all() && p.cmple(src_hi + pad_v).all(),
                "vertex {p:?} escaped source bounds ({src_lo:?}..{src_hi:?}) + {pad}"
            );
        }
        for tri in mesh.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate triangle");
            let avg_n = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal))
                .normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn matcher_identifies_rope_cables_and_rejects_nets_and_chains() {
        assert_eq!(rope_cable_kind("mountain/mo_rope01.gf"), Some(RopeCableKind::AlpineHemp));
        assert_eq!(rope_cable_kind("MOUNTAIN\\MO_ROPE01.TGA"), Some(RopeCableKind::AlpineHemp));
        assert_eq!(rope_cable_kind("factory/fac_rope.gf"), Some(RopeCableKind::FactoryTarred));
        assert_eq!(rope_cable_kind("textures/factory/fac_rope.tga"), Some(RopeCableKind::FactoryTarred));
        assert_eq!(rope_cable_kind("wood/wood_rope01.gf"), Some(RopeCableKind::ForestGolden));
        assert_eq!(rope_cable_kind("WOOD\\WOOD_ROPE01.TGA"), Some(RopeCableKind::ForestGolden));
        assert_eq!(rope_cable_kind("lumsea/lum_rope.gf"), Some(RopeCableKind::NavalBleached));
        assert_eq!(rope_cable_kind("LUMSEA\\LUM_ROPE.TGA"), Some(RopeCableKind::NavalBleached));
        assert_eq!(rope_cable_kind("templeptz/ptz_rope.gf"), Some(RopeCableKind::TempleGold));
        assert_eq!(rope_cable_kind("TEMPLEPTZ\\PTZ_ROPE.TGA"), Some(RopeCableKind::TempleGold));

        assert_eq!(rope_cable_kind("tower/tow_net1.gf"), None);
        assert_eq!(rope_cable_kind("knagrott/kna_cord1.gf"), None);
        assert_eq!(rope_cable_kind("lumsea/lum_filet.gf"), None);
        assert_eq!(rope_cable_kind("wood/wood_filet.gf"), None);
        assert_eq!(rope_cable_kind("maraisbego/mar_chaine1.gf"), None);
        assert_eq!(rope_cable_kind("knagrott/dead_chaine_2.gf"), None);
    }

    #[test]
    fn coil_band_around_tree_trunk_and_solid_knot_pass_through_untouched() {
        // 1. 8-sided 3D coiled rope band wrapped around a tree trunk (`Wood_19 node=286`, `R = 1.6u`, `W = 0.45u`).
        let tree_band = build_prism_rope(&[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.45, 0.0)], 1.60, 8);
        let (mesh, stats) = build_rope_cable_mesh(&tree_band, RopeCableKind::ForestGolden);
        assert!(mesh.is_empty(), "8-sided 3D coiled tree-trunk band must return empty (untouched)");
        assert_eq!(stats.preserved_3d_components, 1);
        assert_eq!(stats.total_cables, 0);

        // 2. 6-sided 3D coiled rope cylinder around a wooden post (`R = 0.45u`, `H = 1.4u`).
        let post_coil = build_prism_rope(&[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.4)], 0.45, 6);
        let (pmesh, pstats) = build_rope_cable_mesh(&post_coil, RopeCableKind::FactoryTarred);
        assert!(pmesh.is_empty(), "6-sided 3D post-coil cylinder must return empty (untouched)");
        assert_eq!(pstats.preserved_3d_components, 1);

        // 3. Compact 3D rope knot icosa-like ball (`intro_10 node=128`, `0.45×0.45×0.45u`).
        let mut knot = Vec::new();
        let rings = 3usize;
        let segs = 6usize;
        for r in 0..rings {
            let t0 = (r as f32 / rings as f32) * std::f32::consts::PI;
            let t1 = ((r + 1) as f32 / rings as f32) * std::f32::consts::PI;
            for s in 0..segs {
                let p0 = (s as f32 / segs as f32) * TAU;
                let p1 = ((s + 1) as f32 / segs as f32) * TAU;
                let sph = |th: f32, ph: f32| Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()) * 0.24;
                let a = sph(t0, p0);
                let b = sph(t1, p0);
                let c = sph(t1, p1);
                let d = sph(t0, p1);
                if (b - a).cross(c - a).length() > 1e-4 {
                    knot.push(mk_vert(a, [0.2, 0.2], a.normalize_or(Vec3::Z)));
                    knot.push(mk_vert(b, [0.2, 0.8], b.normalize_or(Vec3::Z)));
                    knot.push(mk_vert(c, [0.8, 0.8], c.normalize_or(Vec3::Z)));
                }
                if (c - a).cross(d - a).length() > 1e-4 {
                    knot.push(mk_vert(a, [0.2, 0.2], a.normalize_or(Vec3::Z)));
                    knot.push(mk_vert(c, [0.8, 0.8], c.normalize_or(Vec3::Z)));
                    knot.push(mk_vert(d, [0.8, 0.2], d.normalize_or(Vec3::Z)));
                }
            }
        }
        let (kmesh, kstats) = build_rope_cable_mesh(&knot, RopeCableKind::ForestGolden);
        assert!(kmesh.is_empty(), "3D globular rope knot must return empty (untouched)");
        assert_eq!(kstats.total_cables, 0);
    }

    #[test]
    fn crossed_x_ribbon_and_3sided_catenary_prism_upgrade_cleanly_with_collars() {
        // 1. Crossed-X vertical alpine ribbon (`mo_rope01.gf`).
        let mut crossed = Vec::new();
        let hw = 0.14f32;
        push_quad(
            &mut crossed,
            Vec3::new(-hw, 0.0, 0.0),
            Vec3::new(hw, 0.0, 0.0),
            Vec3::new(hw, 0.0, 6.0),
            Vec3::new(-hw, 0.0, 6.0),
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, -5.0],
            [0.0, -5.0],
        );
        push_quad(
            &mut crossed,
            Vec3::new(0.0, -hw, 0.0),
            Vec3::new(0.0, hw, 0.0),
            Vec3::new(0.0, hw, 6.0),
            Vec3::new(0.0, -hw, 6.0),
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, -5.0],
            [0.0, -5.0],
        );
        let (cmesh, cstats) = build_rope_cable_mesh(&crossed, RopeCableKind::AlpineHemp);
        assert_eq!(cstats.ribbon_cables, 1, "crossed-X planes must collapse into 1 braided rope");
        assert_eq!(cstats.binding_collars, 2, "open rope should emit 2 endpoint binding collars");
        assert_valid_cable_mesh(
            &cmesh,
            Vec3::new(-hw, -hw, 0.0),
            Vec3::new(hw, hw, 6.0),
            0.22,
            RopeCableKind::AlpineHemp.atlas_v_band(),
        );

        // 2. Curved 6-segment 3-sided triangular-prism factory catenary (`fac_rope.gf`).
        let mut cat_pts = Vec::new();
        for k in 0..=6 {
            let t = k as f32 / 6.0;
            let x = t * 24.0;
            let z = 6.0 - 3.2 * (4.0 * t * (1.0 - t));
            cat_pts.push(Vec3::new(x, 0.0, z));
        }
        let prism = build_prism_rope(&cat_pts, 0.14, 3);
        let (src_lo, src_hi) = prism.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );
        let (pmesh, pstats) = build_rope_cable_mesh(&prism, RopeCableKind::FactoryTarred);
        assert_eq!(pstats.prism_cables, 1);
        assert_eq!(pstats.binding_collars, 2);
        assert!(pstats.output_triangles <= MAX_DRAW_TRIS);
        assert_valid_cable_mesh(&pmesh, src_lo, src_hi, 0.30, RopeCableKind::FactoryTarred.atlas_v_band());
    }

    #[test]
    fn dense_multi_cable_draw_triggers_lean_lod_and_caps_budget() {
        let mut many = Vec::new();
        for i in 0..36usize {
            let y = i as f32 * 2.0;
            let mut pts = Vec::new();
            for k in 0..=6 {
                let t = k as f32 / 6.0;
                pts.push(Vec3::new(t * 18.0, y, 4.0 - 2.0 * (4.0 * t * (1.0 - t))));
            }
            many.extend(build_prism_rope(&pts, 0.12, 3));
        }
        let (mesh, stats) = build_rope_cable_mesh(&many, RopeCableKind::ForestGolden);
        assert_eq!(stats.prism_cables, 36);
        assert!(stats.used_lean_lod, "dense 36-catenary draw must engage 5-sided lean LOD");
        assert!(
            stats.output_triangles <= MAX_DRAW_TRIS,
            "expected <= {MAX_DRAW_TRIS} tris, got {}",
            stats.output_triangles
        );
        assert!(!mesh.is_empty());
    }

    #[test]
    fn vfolded_lattice_thick_3sided_prism_and_mixed_post_collar_draw() {
        // 1. Horizontal downward-facing V-folded bridge-webbing hole (`mount_50 node=370` pattern):
        // 4 border strips around a square opening with all downward normals must NOT trigger the
        // 3D coil guard and must upgrade cleanly into 3D braided alpine cables!
        let mut lattice = Vec::new();
        let corners_out = [
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(2.0, 0.0, 10.0),
            Vec3::new(2.0, 2.0, 10.0),
            Vec3::new(0.0, 2.0, 10.0),
        ];
        let corners_in = [
            Vec3::new(0.24, 0.24, 10.14),
            Vec3::new(1.76, 0.24, 10.14),
            Vec3::new(1.76, 1.76, 10.14),
            Vec3::new(0.24, 1.76, 10.14),
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            push_quad(
                &mut lattice,
                corners_out[i],
                corners_in[i],
                corners_in[j],
                corners_out[j],
                [0.5, -1.0],
                [1.0, -1.0],
                [1.0, 1.0],
                [0.5, 1.0],
            );
        }
        let (lmesh, lstats) = build_rope_cable_mesh(&lattice, RopeCableKind::AlpineHemp);
        assert_eq!(lstats.preserved_3d_components, 0, "downward bridge webbing is not a 3D coil");
        assert!(lstats.ribbon_cables >= 1, "expected bridge webbing loop to upgrade");
        assert!(lstats.output_triangles >= 48, "expected full 4-side 3D braided loop");
        assert_valid_cable_mesh(
            &lmesh,
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(2.0, 2.0, 10.14),
            0.25,
            RopeCableKind::AlpineHemp.atlas_v_band(),
        );

        // 2. Mixed draw containing a thick 3-sided prism cable (`r=0.44u`, `len=14m`, like
        // `Wood_19 node=347 p=6`) AND a compact 7-sided post collar (`Wood_19 node=327 p=7`):
        // prism upgrades to 3D braided rope while the 7-sided collar passes through cleanly!
        let mut mixed = build_prism_rope(&[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 14.0)], 0.44, 3);
        mixed.extend(build_prism_rope(&[Vec3::new(4.0, 0.0, 2.0), Vec3::new(4.0, 0.0, 2.52)], 0.29, 7));
        let (mmesh, mstats) = build_rope_cable_mesh(&mixed, RopeCableKind::ForestGolden);
        assert_eq!(mstats.prism_cables, 1, "thick 3-sided prism must upgrade");
        assert_eq!(mstats.ribbon_cables, 0, "7-sided post collar must not leak into ribbons");
        assert_eq!(mstats.preserved_3d_components, 1, "7-sided post collar must be preserved");
        assert_valid_cable_mesh(
            &mmesh,
            Vec3::new(-0.46, -0.46, 0.0),
            Vec3::new(4.32, 0.46, 14.0),
            0.60,
            RopeCableKind::ForestGolden.atlas_v_band(),
        );
    }

    #[test]
    fn naval_warship_56_cable_mast_and_temple_gold_ropes_upgrade_within_budget() {
        // 1. Dense 56-cable warship mast (`Sea_10` / `ballmap` pattern: 5-sided stays + curved shrouds).
        let mut warship = Vec::new();
        for i in 0..42usize {
            let x = (i % 7) as f32 * 3.0;
            let y = (i / 7) as f32 * 3.0;
            let pts = [
                Vec3::new(x, y, 0.0),
                Vec3::new(x + 1.0, y + 6.0, 14.0),
                Vec3::new(x + 2.0, y + 12.0, 28.0),
            ];
            warship.extend(build_prism_rope(&pts, 0.11, 5));
        }
        let (wmesh, wstats) = build_rope_cable_mesh(&warship, RopeCableKind::NavalBleached);
        assert_eq!(wstats.prism_cables, 42, "all 42 5-sided warship stays must extract");
        assert!(
            wstats.output_triangles <= MAX_DRAW_TRIS,
            "warship rigging exceeded budget: {} > {MAX_DRAW_TRIS}",
            wstats.output_triangles
        );
        assert!(!wmesh.is_empty());

        // 2. Tall golden temple 3-sided prism rope (`flash_10` `templeptz/ptz_rope.gf` pattern).
        let temple = build_prism_rope(&[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.4, 2.0, 24.0)], 0.18, 3);
        let (tmesh, tstats) = build_rope_cable_mesh(&temple, RopeCableKind::TempleGold);
        assert_eq!(tstats.prism_cables, 1);
        assert_eq!(tstats.binding_collars, 2);
        assert_valid_cable_mesh(
            &tmesh,
            Vec3::new(-0.2, -0.2, 0.0),
            Vec3::new(0.6, 2.2, 24.0),
            0.35,
            RopeCableKind::TempleGold.atlas_v_band(),
        );
    }

    #[test]
    fn pbr_atlas_512_has_10_mips_zero_emissive_valid_normals_and_5_distinct_palettes() {
        prewarm();
        let pbr = build_rope_cable_pbr_textures();
        assert_eq!(pbr.albedo_emissive.width, 512);
        assert_eq!(pbr.albedo_emissive.height, 512);
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10);
        assert_eq!(td1.mips.len(), 10);

        assert!(pbr.albedo_emissive.rgba.chunks_exact(4).all(|px| px[3] == 0));
        assert!(pbr.normal_metallic_roughness.rgba.chunks_exact(4).all(|px| px[2] <= 12));

        let size = ROPE_CABLE_ATLAS_SIZE as usize;
        let bands = [(10usize, 92usize), (112, 195), (215, 297), (317, 400), (420, 502)];
        let mut mean_luma = [0.0f32; 5];
        for (bi, &(y0, y1)) in bands.iter().enumerate() {
            let mut sum_l = 0.0f64;
            let mut tilted = 0usize;
            let mut count = 0usize;
            for y in y0..y1 {
                for x in 0..size {
                    let i = (y * size + x) * 4;
                    let a = &pbr.albedo_emissive.rgba[i..i + 4];
                    let p = &pbr.normal_metallic_roughness.rgba[i..i + 4];
                    sum_l += a[0] as f64 * 0.299 + a[1] as f64 * 0.587 + a[2] as f64 * 0.114;
                    count += 1;
                    let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
                    let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
                    assert!(nx * nx + ny * ny < 0.998);
                    if (p[0] as i32 - 128).abs() > 12 || (p[1] as i32 - 128).abs() > 12 {
                        tilted += 1;
                    }
                    assert!(p[3] >= 170 && p[3] <= 246, "band {bi} roughness byte {} out of range", p[3]);
                }
            }
            mean_luma[bi] = (sum_l / count as f64) as f32;
            assert!(tilted > count / 3, "band {bi} expected bold helical normal relief, got {tilted}/{count}");
        }
        // Factory tarred rope (band 1) must be visibly darker than all other hemp variants,
        // and NavalBleached (band 3) must be visibly brighter than ForestGolden (band 2).
        assert!(
            mean_luma[1] + 15.0 < mean_luma[0]
                && mean_luma[1] + 15.0 < mean_luma[2]
                && mean_luma[1] + 25.0 < mean_luma[3]
                && mean_luma[1] + 15.0 < mean_luma[4],
            "expected FactoryTarred ({:.1}) visibly darker than all other bands ({mean_luma:.1?})",
            mean_luma[1],
        );
        assert!(
            mean_luma[3] > mean_luma[2] + 12.0,
            "expected NavalBleached ({:.1}) visibly brighter than ForestGolden ({:.1})",
            mean_luma[3],
            mean_luma[2]
        );
    }
}
