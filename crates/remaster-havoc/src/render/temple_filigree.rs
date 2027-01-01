//! Surface-conforming 3D sculpted Art-Nouveau filigree grille replacement for
//! Rayman 3's Teensie Temple & Menu architectural metalwork/carved-limestone
//! alpha-cutout cards (24 non-reflection static draws + 1 mirror reflection copy
//! across 4 levels: `flash_10`, `flash_20`, `flash_30`, `menu_20`):
//! - `templeptz/ptz_grid.gf` (128×128, 11 non-refl + 1 refl draws across
//!   `flash_10(4)`, `flash_20(4+1R)`, `flash_30(3)`): carved golden-limestone &
//!   antique-bronze Art-Nouveau spiral scroll lattice with grand upper & lower
//!   volutes and seamless ogival ribs. Also preserves `flash_20`'s solid carved
//!   stone molding sills (`node=79/155`) that share the texture's solid stone patch.
//! - `templeptz/ptzblue_grid.gf` (256×256, 10 draws in `menu_20`): delicate
//!   blackened wrought-iron & burnished-bronze Parisian Art-Nouveau archway grille
//!   with continuous frame/mullion bars, sweeping whiplash arches, curled spiral
//!   volutes, and burnished bronze node cabochons.
//! - `templeptz/ptz_grid01.gf` (256×256, 3 draws across `flash_10(2)`, `flash_20(1)`):
//!   ornate hammered antique golden-bronze spiral vine screen with unbroken
//!   undulating vertical trunks and lush logarithmic spiral volutes.
//!
//! Replaces Ubisoft's flat 2D alpha-cutout screens with genuine watertight 3D
//! swept Art-Nouveau relief in Modern + Updated Models mode while leaving
//! Classic 2003 (`F1`) and Original Models (`M`) geometry 100% untouched:
//! - **Exact UV-to-3D surface conforming**: smooth welded normals & UV-consistent
//!   tangents across flat arched portals, triangular rosette wedges (`menu_20`),
//!   multi-panel halls, and angled walls; opposite-facing back-to-back card
//!   deduplication; solid carved-trim patch preservation (`flash_20` stone sills);
//!   coplanar quad merging; exact 2D Cyrus-Beck UV clipping with flush open-boundary
//!   miter clamping and 2-triangle watertight end caps.
//! - **Authentic Art-Nouveau sculpted relief & lean poly budgets**:
//!   - 4-sided smooth-beveled swept tubes with seamless mitered curve joins and
//!     strictly staggered layer depths (`1.08 / 1.00 / 0.94 / 0.84`) so crossing
//!     scrolls fuse cleanly with zero z-fighting.
//!   - Sculpted 6-sided (4-sided in Mega LOD) double-sided spiral eye & node
//!     rosette bosses backed by baked hemispherical + chased spiral normal relief.
//!   - Automatic 3-tier adaptive LOD (`Hero / Medium / Mega`) calibrated per preset
//!     so normal draws sit cleanly in `~900–3,500` tris and even massive 26-tile
//!     multi-quad halls (`flash_10` node 157) stay comfortably under `8,000` tris.
//! - **Pure-Rust 512×512 `OnceLock`-cached 4-band procedural PBR atlas**
//!   (`repeat_u: true, repeat_v: false`, `AlphaUse::None`, `ModernLook::PbrCharacter`
//!   with `emissive_boost: 0.65`, `A = 0` non-emissive): carved warm honey-limestone
//!   & rubbed antique gilt (`Band 0`), blackened wrought-iron & burnished bronze
//!   bevel ridges (`Band 1`), hammered antique gold-bronze filigree (`Band 2`),
//!   and 3 matched isotropic rosette medallion bosses & watertight caps (`Band 3`).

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

/// Resolution of the shared procedural 4-band PBR Teensie Temple filigree atlas.
pub const TEMPLE_FILIGREE_ATLAS_SIZE: u32 = 512;

const FILIGREE_ALBEDO_TEX_PATH: &str = "procedural/temple_filigree_albedo.gf";
const FILIGREE_PBR_TEX_PATH: &str = "procedural/temple_filigree_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `factory_railing.rs` & `tower_grate.rs`).
const WELD_SCALE: f32 = 100.0;

/// Quantization scale for rosette/finial boss deduplication across shared internal edges (`0.05u`).
const BOSS_DEDUP_SCALE: f32 = 20.0;

/// Smooth crease threshold for welding angled/curved filigree screens (`cos(70°) ≈ 0.342`).
const SMOOTH_NORMAL_COS: f32 = 0.342;

/// Lean 4-sided smooth-beveled swept Art-Nouveau tube cross-section (`8 tris` per segment).
const TUBE_SIDES: usize = 4;

/// Axial texture repeats per world unit along swept filigree ribs.
const RIB_UV_PER_WORLD_UNIT: f32 = 0.65;

/// Architectural preset for Rayman 3's Teensie Temple & Menu Art-Nouveau filigree grilles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FiligreeKind {
    /// `templeptz/ptz_grid.gf` (128×128): carved warm golden-limestone & antique-bronze
    /// Art-Nouveau spiral scroll lattice (`flash_10`, `flash_20`, `flash_30`).
    LimestoneScroll,
    /// `templeptz/ptzblue_grid.gf` (256×256): delicate blackened wrought-iron & burnished
    /// bronze Parisian Art-Nouveau spiral archway grille (`menu_20`).
    WroughtIronArch,
    /// `templeptz/ptz_grid01.gf` (256×256): ornate hammered antique golden-bronze spiral
    /// vine filigree screen (`flash_10`, `flash_20`).
    GoldenSwirl,
}

impl FiligreeKind {
    /// Safe `[v_lo, v_hi]` strip inside the 512×512 atlas for this preset's swept ribs.
    #[inline]
    fn rib_v_band(self) -> (f32, f32) {
        match self {
            Self::LimestoneScroll => (0.024, 0.226), // Band 0: carved honey-limestone & gilt
            Self::WroughtIronArch => (0.274, 0.476), // Band 1: blackened wrought-iron & burnished bronze
            Self::GoldenSwirl => (0.524, 0.726),     // Band 2: hammered antique gold-bronze
        }
    }

    /// Isotropic medallion boss center `u` inside Band 3 (`v_center = 0.875`, `UV_R = 0.092`).
    #[inline]
    fn boss_u_center(self) -> f32 {
        match self {
            Self::LimestoneScroll => 85.0 / 512.0,
            Self::WroughtIronArch => 256.0 / 512.0,
            Self::GoldenSwirl => 427.0 / 512.0,
        }
    }

    /// Characteristic out-of-plane half-thickness relative to local UV-tile world scale.
    #[inline]
    fn base_depth_ratio(self) -> (f32, f32, f32) {
        // (ratio_of_tile, min_world, max_world)
        match self {
            Self::LimestoneScroll => (0.032, 0.018, 0.145),
            Self::WroughtIronArch => (0.015, 0.012, 0.088),
            Self::GoldenSwirl => (0.024, 0.015, 0.115),
        }
    }

    /// Normal bevel balance `(side_weight, normal_weight)` for the 4-sided swept tube profile.
    #[inline]
    fn bevel_weights(self) -> (f32, f32) {
        match self {
            Self::LimestoneScroll => (0.58, 0.81), // sculpted rounded limestone rib
            Self::WroughtIronArch => (0.52, 0.85), // crisp forged flat-oval iron bar
            Self::GoldenSwirl => (0.62, 0.78),     // lush rounded chased gold-bronze vine
        }
    }
}

/// Identifies whether `path` is one of Rayman 3's Teensie Temple Art-Nouveau
/// filigree grille textures (`templeptz/ptz_grid.gf`, `templeptz/ptzblue_grid.gf`,
/// or `templeptz/ptz_grid01.gf`, plus `.tga`, case- and slash-insensitive).
///
/// Deliberately excludes Knaaren grates (`tower/tow_grid*.gf`), factory metalwork
/// (`factory/fac_*.gf`), wicker trellises (`maraisbego/mar_grid1.gf`), and all
/// other non-filigree textures.
pub fn filigree_kind(path: &str) -> Option<FiligreeKind> {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    if has_tail("templeptz", "ptz_grid.gf") || has_tail("templeptz", "ptz_grid.tga") {
        return Some(FiligreeKind::LimestoneScroll);
    }
    if has_tail("templeptz", "ptzblue_grid.gf") || has_tail("templeptz", "ptzblue_grid.tga") {
        return Some(FiligreeKind::WroughtIronArch);
    }
    if has_tail("templeptz", "ptz_grid01.gf") || has_tail("templeptz", "ptz_grid01.tga") {
        return Some(FiligreeKind::GoldenSwirl);
    }
    None
}

/// Returns `true` when `path` is any supported 3D Teensie Temple filigree texture.
#[cfg(test)]
pub fn is_temple_filigree_texture(path: &str) -> bool {
    filigree_kind(path).is_some()
}

/// Diagnostics & triangle-budget metrics produced by [`build_temple_filigree_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TempleFiligreeStats {
    pub input_triangles: usize,
    pub deduped_backfaces: usize,
    pub solid_trim_triangles: usize,
    pub merged_faces: usize,
    pub curve_segments: usize,
    pub bosses: usize,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 PBR atlas for 3D Teensie Temple Art-Nouveau filigree:
/// - `albedo_emissive`: `RGB = carved limestone / wrought iron / antique gold albedo`,
///   `A = 0` (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic`, `A = roughness`
#[derive(Clone)]
pub struct TempleFiligreePbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedFiligreeTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_filigree_textures() -> &'static BakedFiligreeTextures {
    static CACHE: OnceLock<BakedFiligreeTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_temple_filigree_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("temple filigree procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("temple filigree procedural normal/metallic/roughness atlas");
        BakedFiligreeTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-warms the `OnceLock`-cached 512×512 Art-Nouveau filigree PBR atlas and its
/// full 10-level mip chain on the background startup prewarm thread so entering
/// Teensie Temple or Menu levels incurs zero texture synthesis hitch.
pub fn prewarm() {
    let _ = baked_filigree_textures();
}

/// Registers (or reuses) the shared 512×512 PBR material slot for 3D Teensie
/// Temple Art-Nouveau filigree grilles in `scene`, sharing both GPU textures
/// across all 3 presets and all sectors while preserving each draw's `sector_fog`.
pub(super) fn get_or_register_temple_filigree_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == FILIGREE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == FILIGREE_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_filigree_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: FILIGREE_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: TEMPLE_FILIGREE_ATLAS_SIZE,
                height: TEMPLE_FILIGREE_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == FILIGREE_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_filigree_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: FILIGREE_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: TEMPLE_FILIGREE_ATLAS_SIZE,
                height: TEMPLE_FILIGREE_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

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
        // (full normal/metallic/roughness response with `albedo.a == 0` = zero emissive).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength: 1.30,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates a surface-conforming 3D sculpted Art-Nouveau filigree grille mesh
/// for the static draw `range`, appends its vertices to `scene.vertices`,
/// registers (or reuses) the shared 512×512 PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[range]` 100% untouched so Classic 2003 (`F1`) and
/// Original Models (`M`) render the original 2D filigree cleanly.
pub(super) fn append_temple_filigree_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    kind: FiligreeKind,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_temple_filigree_mesh(&scene.vertices[start..end], kind);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_temple_filigree_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Surface Parameterization, Solid-Trim Detection, Welding & Coplanar Quads
// =============================================================================

#[inline]
fn vkey(p: Vec3) -> [i32; 3] {
    [
        (p.x * WELD_SCALE).round() as i32,
        (p.y * WELD_SCALE).round() as i32,
        (p.z * WELD_SCALE).round() as i32,
    ]
}

#[inline]
fn ekey(a: [i32; 3], b: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    if a < b { (a, b) } else { (b, a) }
}

/// Detects solid 3D trim/sill triangles whose UVs are collapsed or tightly packed
/// onto a tiny opaque limestone/iron patch of the filigree texture (such as
/// `flash_20` node 79/155's carved stone molding ledges under the filigree frieze,
/// which map `u ∈ [0.065..0.208], v ∈ [0.640..0.845]` with `|detUV| ≈ 0.011`).
#[inline]
fn is_solid_trim_uv(uv: [Vec2; 3], det_uv: f32, kind: FiligreeKind) -> bool {
    let ulo = uv[0].x.min(uv[1].x).min(uv[2].x);
    let uhi = uv[0].x.max(uv[1].x).max(uv[2].x);
    let vlo = uv[0].y.min(uv[1].y).min(uv[2].y);
    let vhi = uv[0].y.max(uv[1].y).max(uv[2].y);
    let u_span = uhi - ulo;
    let v_span = vhi - vlo;
    let avg = (uv[0] + uv[1] + uv[2]) / 3.0;
    let um = avg.x.rem_euclid(1.0);
    let vm = avg.y.rem_euclid(1.0);

    // Tiny stretched UV patch (`|det_uv| < 0.025`, narrow span) or degenerate UV
    if det_uv.abs() >= 0.025 || (u_span > 0.24 && v_span > 0.24) {
        return false;
    }
    match kind {
        // `ptz_grid.gf`: solid stone ribs cover diagonal/frame regions including `[0.04..0.26, 0.56..0.98]`
        FiligreeKind::LimestoneScroll => {
            (um <= 0.30 && vm >= 0.44)
                || (vm <= 0.12 || vm >= 0.88)
                || ((vm - 0.48).abs() <= 0.10)
        }
        // `ptzblue_grid.gf`: solid iron frame bars along `u ∈ {0, 0.5, 1}` and `v ∈ {0, 1}`
        FiligreeKind::WroughtIronArch => {
            um <= 0.06 || um >= 0.94 || (um - 0.50).abs() <= 0.05 || vm <= 0.06 || vm >= 0.94
        }
        // `ptz_grid01.gf`: solid vertical golden trunks at `u ≈ 0.17, 0.50, 0.87`
        FiligreeKind::GoldenSwirl => {
            (um - 0.17).abs() <= 0.09 || (um - 0.50).abs() <= 0.09 || (um - 0.87).abs() <= 0.09
        }
    }
}

#[derive(Clone, Copy)]
struct TriSurf {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    color: [[f32; 4]; 3],
    n_smooth: [Vec3; 3],
    tu_smooth: [Vec3; 3],
    tv_smooth: [Vec3; 3],
    fn_unit: Vec3,
    area: f32,
    centroid: Vec3,
    uv_lo: Vec2,
    uv_hi: Vec2,
    dp_du: Vec3,
    dp_dv: Vec3,
    du1: Vec2,
    du2: Vec2,
    det_uv: f32,
    keys: [[i32; 3]; 3],
}

impl TriSurf {
    #[inline]
    fn bary(&self, q: Vec2) -> [f32; 3] {
        let d = q - self.uv[0];
        let inv = 1.0 / self.det_uv;
        let w1 = (d.x * self.du2.y - d.y * self.du2.x) * inv;
        let w2 = (self.du1.x * d.y - self.du1.y * d.x) * inv;
        [1.0 - w1 - w2, w1, w2]
    }

    #[inline]
    fn eval(&self, q: Vec2, kind: FiligreeKind) -> SurfSample {
        let w = self.bary(q);
        let pos = self.p[0] * w[0] + self.p[1] * w[1] + self.p[2] * w[2];
        let n = (self.n_smooth[0] * w[0] + self.n_smooth[1] * w[1] + self.n_smooth[2] * w[2])
            .normalize_or(self.fn_unit);
        let mut tu = self.tu_smooth[0] * w[0] + self.tu_smooth[1] * w[1] + self.tu_smooth[2] * w[2];
        let mut tv = self.tv_smooth[0] * w[0] + self.tv_smooth[1] * w[1] + self.tv_smooth[2] * w[2];
        tu -= n * tu.dot(n);
        tv -= n * tv.dot(n);
        if tu.length_squared() < 1e-8 {
            tu = self.dp_du - n * self.dp_du.dot(n);
        }
        if tv.length_squared() < 1e-8 {
            tv = self.dp_dv - n * self.dp_dv.dot(n);
        }
        let mut color = [0.0f32; 4];
        for c in 0..3 {
            let v = self.color[0][c] * w[0] + self.color[1][c] * w[1] + self.color[2][c] * w[2];
            color[c] = v.clamp(0.42, 1.25);
        }
        // Keep `GoldenSwirl` (`ptz_grid01.gf` in `Flash_20`/`flash_10`) gleaming like
        // warm antique hammered gold even under cool cyan-green alcove bounce RLI,
        // while preserving 100% of the baked luminance gradient.
        if kind == FiligreeKind::GoldenSwirl {
            let lum = color[0] * 0.299 + color[1] * 0.587 + color[2] * 0.114;
            let warm = [
                (lum * 1.08).clamp(0.45, 1.28),
                (lum * 0.96).clamp(0.42, 1.22),
                (lum * 0.78).clamp(0.36, 1.10),
            ];
            for c in 0..3 {
                color[c] = color[c] * 0.42 + warm[c] * 0.58;
            }
        }
        color[3] = 1.0;

        let du_len = tu.length().clamp(0.40, 14.0);
        let dv_len = tv.length().clamp(0.40, 14.0);
        let iso_scale = (du_len * dv_len).sqrt();
        let (ratio, d_min, d_max) = kind.base_depth_ratio();
        let base_depth = (iso_scale * ratio).clamp(d_min, d_max);
        SurfSample { pos, n, tu, tv, color, iso_scale, base_depth }
    }
}

#[derive(Clone, Copy)]
struct SurfSample {
    pos: Vec3,
    n: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    iso_scale: f32,
    base_depth: f32,
}

#[derive(Clone, Copy)]
struct ClipEdge {
    uv_a: Vec2,
    uv_inward: Vec2,
    is_boundary: bool,
    world_p: Vec3,
    world_inward: Vec3,
}

struct PlanarFace {
    tris: [usize; 2],
    tri_count: usize,
    edges: Vec<ClipEdge>,
    uv_lo: Vec2,
    uv_hi: Vec2,
}

impl PlanarFace {
    #[inline]
    fn eval(&self, tris: &[TriSurf], q: Vec2, kind: FiligreeKind) -> SurfSample {
        if self.tri_count == 1 {
            return tris[self.tris[0]].eval(q, kind);
        }
        let t0 = &tris[self.tris[0]];
        let b0 = t0.bary(q);
        let min0 = b0[0].min(b0[1]).min(b0[2]);
        let t1 = &tris[self.tris[1]];
        let b1 = t1.bary(q);
        let min1 = b1[0].min(b1[1]).min(b1[2]);
        if min0 >= min1 { t0.eval(q, kind) } else { t1.eval(q, kind) }
    }

    #[inline]
    fn contains_uv(&self, q: Vec2, eps: f32) -> bool {
        self.edges.iter().all(|e| (q - e.uv_a).dot(e.uv_inward) >= -eps)
    }

    /// Exact 2D Cyrus-Beck clipping of segment `a -> b` against this convex UV polygon.
    fn clip_segment(&self, a: Vec2, b: Vec2) -> Option<(f32, f32, Option<usize>, Option<usize>)> {
        let d = b - a;
        let mut t0 = 0.0f32;
        let mut t1 = 1.0f32;
        let mut enter_edge = None;
        let mut exit_edge = None;
        for (ei, e) in self.edges.iter().enumerate() {
            let num = (a - e.uv_a).dot(e.uv_inward);
            let denom = d.dot(e.uv_inward);
            if denom.abs() < 1e-8 {
                if num < -1e-6 {
                    return None;
                }
                continue;
            }
            let t = -num / denom;
            if denom > 0.0 {
                if t > t0 {
                    t0 = t;
                    enter_edge = Some(ei);
                }
            } else if t < t1 {
                t1 = t;
                exit_edge = Some(ei);
            }
            if t0 > t1 + 1e-6 {
                return None;
            }
        }
        if t1 <= t0 + 1e-5 {
            return None;
        }
        Some((t0.clamp(0.0, 1.0), t1.clamp(0.0, 1.0), enter_edge, exit_edge))
    }

    /// Softly clamps a world-space point inside open boundary half-planes so sculpted
    /// scrolls and rosette bosses sit flush against temple archways and stone jambs.
    #[inline]
    fn clamp_to_open_boundaries(&self, mut p: Vec3) -> Vec3 {
        for e in &self.edges {
            if !e.is_boundary {
                continue;
            }
            let signed = (p - e.world_p).dot(e.world_inward);
            if signed < 0.0 {
                p -= e.world_inward * signed;
            }
        }
        p
    }
}

fn build_clip_edge(
    pa: Vec3,
    pb: Vec3,
    uva: Vec2,
    uvb: Vec2,
    uv_centroid: Vec2,
    world_centroid: Vec3,
    fn_unit: Vec3,
    is_boundary: bool,
) -> Option<ClipEdge> {
    let duv = uvb - uva;
    let len_uv = duv.length();
    if len_uv < 1e-7 {
        return None;
    }
    let mut uv_inward = Vec2::new(-duv.y, duv.x) / len_uv;
    if (uv_centroid - uva).dot(uv_inward) < 0.0 {
        uv_inward = -uv_inward;
    }
    let ew = pb - pa;
    let mut world_inward = fn_unit.cross(ew).normalize_or_zero();
    if (world_centroid - pa).dot(world_inward) < 0.0 {
        world_inward = -world_inward;
    }
    Some(ClipEdge { uv_a: uva, uv_inward, is_boundary, world_p: pa, world_inward })
}

fn build_planar_faces(
    tris: &[TriSurf],
    edge_counts: &HashMap<([i32; 3], [i32; 3]), u16>,
) -> Vec<PlanarFace> {
    let mut edge_to_tris: HashMap<([i32; 3], [i32; 3]), Vec<(usize, usize)>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        for ei in 0..3 {
            let k = ekey(t.keys[ei], t.keys[(ei + 1) % 3]);
            edge_to_tris.entry(k).or_default().push((ti, ei));
        }
    }

    let mut paired = vec![false; tris.len()];
    let mut faces = Vec::with_capacity(tris.len());

    for ti in 0..tris.len() {
        if paired[ti] {
            continue;
        }
        let ta = &tris[ti];
        let mut merged = None;
        for ea in 0..3 {
            let ka = ta.keys[ea];
            let kb = ta.keys[(ea + 1) % 3];
            let key = ekey(ka, kb);
            let Some(inc) = edge_to_tris.get(&key) else { continue };
            if inc.len() != 2 {
                continue;
            }
            let (tj, eb) = if inc[0].0 == ti { inc[1] } else { inc[0] };
            if tj <= ti || paired[tj] {
                continue;
            }
            let tb = &tris[tj];
            if ta.fn_unit.dot(tb.fn_unit) < 0.996 {
                continue;
            }
            if ta.det_uv.signum() != tb.det_uv.signum() {
                continue;
            }
            let du_ref = ta.dp_du.length().max(1e-4);
            let dv_ref = ta.dp_dv.length().max(1e-4);
            if (ta.dp_du - tb.dp_du).length() > du_ref * 0.08
                || (ta.dp_dv - tb.dp_dv).length() > dv_ref * 0.08
            {
                continue;
            }
            let a0 = ea;
            let a1 = (ea + 1) % 3;
            let a_opp = (ea + 2) % 3;
            let b0 = eb;
            let b1 = (eb + 1) % 3;
            let b_opp = (eb + 2) % 3;
            let (b_match_a0, b_match_a1) = if tb.keys[b0] == ka && tb.keys[b1] == kb {
                (b0, b1)
            } else if tb.keys[b1] == ka && tb.keys[b0] == kb {
                (b1, b0)
            } else {
                continue;
            };
            if (ta.uv[a0] - tb.uv[b_match_a0]).length_squared() > 2e-3
                || (ta.uv[a1] - tb.uv[b_match_a1]).length_squared() > 2e-3
            {
                continue;
            }

            let qp = [ta.p[a_opp], ta.p[a0], tb.p[b_opp], ta.p[a1]];
            let quv = [ta.uv[a_opp], ta.uv[a0], tb.uv[b_opp], ta.uv[a1]];
            let qk = [ta.keys[a_opp], ta.keys[a0], tb.keys[b_opp], ta.keys[a1]];

            let mut sign = 0.0f32;
            let mut convex = true;
            for k in 0..4 {
                let e1 = quv[(k + 1) % 4] - quv[k];
                let e2 = quv[(k + 2) % 4] - quv[(k + 1) % 4];
                let c = e1.perp_dot(e2);
                if c.abs() < 1e-6 {
                    convex = false;
                    break;
                }
                if sign == 0.0 {
                    sign = c.signum();
                } else if c.signum() != sign {
                    convex = false;
                    break;
                }
            }
            if !convex {
                continue;
            }

            let uv_centroid = (quv[0] + quv[1] + quv[2] + quv[3]) * 0.25;
            let w_centroid = (qp[0] + qp[1] + qp[2] + qp[3]) * 0.25;
            let mut edges = Vec::with_capacity(4);
            let mut ok = true;
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let is_bnd = edge_counts.get(&ekey(qk[k], qk[kn])).copied().unwrap_or(1) == 1;
                if let Some(ce) = build_clip_edge(
                    qp[k], qp[kn], quv[k], quv[kn], uv_centroid, w_centroid, ta.fn_unit, is_bnd,
                ) {
                    edges.push(ce);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                let mut uv_lo = Vec2::splat(f32::INFINITY);
                let mut uv_hi = Vec2::splat(f32::NEG_INFINITY);
                for q in quv {
                    uv_lo = uv_lo.min(q);
                    uv_hi = uv_hi.max(q);
                }
                paired[ti] = true;
                paired[tj] = true;
                merged = Some(PlanarFace {
                    tris: [ti, tj],
                    tri_count: 2,
                    edges,
                    uv_lo,
                    uv_hi,
                });
                break;
            }
        }
        if let Some(face) = merged {
            faces.push(face);
        }
    }

    for (ti, t) in tris.iter().enumerate() {
        if paired[ti] {
            continue;
        }
        let uv_centroid = (t.uv[0] + t.uv[1] + t.uv[2]) / 3.0;
        let w_centroid = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        let mut edges = Vec::with_capacity(3);
        for k in 0..3 {
            let kn = (k + 1) % 3;
            let is_bnd = edge_counts.get(&ekey(t.keys[k], t.keys[kn])).copied().unwrap_or(1) == 1;
            if let Some(ce) = build_clip_edge(
                t.p[k], t.p[kn], t.uv[k], t.uv[kn], uv_centroid, w_centroid, t.fn_unit, is_bnd,
            ) {
                edges.push(ce);
            }
        }
        if edges.len() == 3 {
            let uv_lo = t.uv[0].min(t.uv[1]).min(t.uv[2]);
            let uv_hi = t.uv[0].max(t.uv[1]).max(t.uv[2]);
            faces.push(PlanarFace { tris: [ti, ti], tri_count: 1, edges, uv_lo, uv_hi });
        }
    }
    faces
}

// =============================================================================
// Low-Level Winding-Safe Geometry Primitives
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
fn grid_hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

// =============================================================================
// Art-Nouveau Curve Primitives & Exact Per-Preset Scroll Networks
// =============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum FiligreeLod {
    /// Full sculptural Catmull-Rom scrolls, secondary tendrils, and 6-sided rosettes.
    Hero,
    /// Crisp primary Art-Nouveau scrolls & smooth logarithmic spirals (`menu_20`, tall columns).
    Medium,
    /// Lean primary bold scrolls & 4-sided finials for massive multi-quad halls (`flash_10 #06`).
    Mega,
}

struct FiligreeStroke {
    /// Smooth curve points `(u, v, width_uv)` inside tile space `[0, 1]^2`.
    pts: Vec<[f32; 3]>,
    /// Depth multiplier relative to preset's `base_depth` (staggered so crossings never z-fight).
    depth_mult: f32,
    /// Whether start/end are free sculptural tips (capped watertight when unclipped).
    cap_start: bool,
    cap_end: bool,
}

#[derive(Clone, Copy)]
struct BossSpec {
    uv: [f32; 2],
    radius_uv: f32,
    depth_mult: f32,
}

/// Centripetal Catmull-Rom subdivision of `(u, v, w)` control knots for silky Art-Nouveau arcs.
fn catmull_rom_subdiv(ctrl: &[[f32; 3]], steps_per_seg: usize) -> Vec<[f32; 3]> {
    if ctrl.len() < 2 || steps_per_seg <= 1 {
        return ctrl.to_vec();
    }
    let n = ctrl.len();
    let mut out = Vec::with_capacity((n - 1) * steps_per_seg + 1);
    for i in 0..(n - 1) {
        let p0 = ctrl[i.saturating_sub(1)];
        let p1 = ctrl[i];
        let p2 = ctrl[i + 1];
        let p3 = ctrl[(i + 2).min(n - 1)];
        for s in 0..steps_per_seg {
            let t = s as f32 / steps_per_seg as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let mut row = [0.0f32; 3];
            for k in 0..3 {
                row[k] = 0.5
                    * ((2.0 * p1[k])
                        + (-p0[k] + p2[k]) * t
                        + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2
                        + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * t3);
            }
            out.push(row);
        }
    }
    out.push(ctrl[n - 1]);
    out
}

/// Generates a true logarithmic Art-Nouveau spiral volute `(u, v, w)` from outer shoulder
/// radius `r0` curling smoothly inward to finial eye radius `r1`.
#[allow(clippy::too_many_arguments)]
fn build_spiral_pts(
    cx: f32,
    cy: f32,
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
    steps: usize,
    w0: f32,
    w1: f32,
) -> Vec<[f32; 3]> {
    let n = steps.max(3);
    let ratio = (r1 / r0.max(1e-4)).max(1e-3);
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let r = r0 * ratio.powf(t);
        let a = a0 + (a1 - a0) * t;
        let w = w0 + (w1 - w0) * t;
        let (sa, ca) = a.sin_cos();
        out.push([cx + r * ca, cy + r * sa, w]);
    }
    out
}

/// Builds the exact per-tile Art-Nouveau stroke network & rosette boss list for `(kind, lod)`.
/// All seam-crossing strokes share exact matching coordinates across `u = 0 <-> 1` and
/// `v = 0 <-> 1` so multi-tile temple screens flow 100% seamlessly without breaks.
fn build_tile_motif(kind: FiligreeKind, lod: FiligreeLod) -> (Vec<FiligreeStroke>, Vec<BossSpec>) {
    let mut strokes = Vec::with_capacity(20);
    let mut bosses = Vec::with_capacity(8);

    match kind {
        // ---------------------------------------------------------------------
        // `templeptz/ptz_grid.gf`: Carved golden-limestone & antique-bronze
        // Art-Nouveau spiral scroll lattice (11 non-refl + 1 refl draws).
        // ---------------------------------------------------------------------
        FiligreeKind::LimestoneScroll => {
            let sub = match lod {
                FiligreeLod::Hero | FiligreeLod::Medium => 2,
                FiligreeLod::Mega => 1,
            };
            // 1. Centerpiece big upper clockwise spiral volute
            let upper_ctrl: &[[f32; 3]] = if lod == FiligreeLod::Mega {
                &[
                    [0.24, 0.50, 0.088],
                    [0.54, 0.43, 0.084],
                    [0.71, 0.21, 0.080],
                    [0.54, 0.02, 0.080],
                    [0.29, 0.12, 0.074],
                    [0.36, 0.31, 0.068],
                    [0.54, 0.23, 0.060],
                    [0.45, 0.17, 0.052],
                ]
            } else {
                &[
                    [0.24, 0.50, 0.086],
                    [0.48, 0.45, 0.084],
                    [0.64, 0.36, 0.082],
                    [0.71, 0.21, 0.080],
                    [0.64, 0.05, 0.080],
                    [0.46, 0.01, 0.080],
                    [0.30, 0.08, 0.076],
                    [0.27, 0.21, 0.072],
                    [0.37, 0.32, 0.068],
                    [0.51, 0.30, 0.064],
                    [0.55, 0.19, 0.060],
                    [0.47, 0.14, 0.056],
                    [0.42, 0.19, 0.052],
                    [0.46, 0.22, 0.048],
                ]
            };
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(upper_ctrl, sub),
                depth_mult: 1.08,
                cap_start: false,
                cap_end: true,
            });

            // 2. Lower counter-spiral volute + seamless vertical base stem (v=1 <-> v=0)
            let lower_ctrl: &[[f32; 3]] = if lod == FiligreeLod::Mega {
                &[
                    [0.31, 1.00, 0.074],
                    [0.30, 0.78, 0.072],
                    [0.27, 0.58, 0.074],
                    [0.48, 0.62, 0.070],
                    [0.44, 0.79, 0.062],
                    [0.37, 0.72, 0.052],
                ]
            } else {
                &[
                    [0.31, 1.00, 0.074],
                    [0.31, 0.84, 0.072],
                    [0.24, 0.72, 0.072],
                    [0.29, 0.58, 0.074],
                    [0.44, 0.58, 0.072],
                    [0.51, 0.69, 0.068],
                    [0.45, 0.79, 0.064],
                    [0.35, 0.79, 0.058],
                    [0.35, 0.71, 0.054],
                    [0.40, 0.72, 0.048],
                ]
            };
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(lower_ctrl, sub),
                depth_mult: 1.00,
                cap_start: false,
                cap_end: true,
            });
            strokes.push(FiligreeStroke {
                pts: vec![[0.31, 0.00, 0.074], [0.30, 0.08, 0.076]],
                depth_mult: 1.00,
                cap_start: false,
                cap_end: false,
            });

            // 3. Sweeping main ogival diagonal arch (wraps u=0 <-> u=1 at v=0.96)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.00, 0.96, 0.080],
                        [0.08, 0.84, 0.078],
                        [0.16, 0.66, 0.080],
                        [0.24, 0.50, 0.084],
                        [0.48, 0.45, 0.084],
                        [0.72, 0.52, 0.080],
                        [0.85, 0.68, 0.078],
                        [0.93, 0.88, 0.080],
                        [1.00, 0.96, 0.080],
                    ],
                    sub,
                ),
                depth_mult: 0.94,
                cap_start: false,
                cap_end: false,
            });

            // 4. Lower-right rising arch (wraps v=1 <-> v=0 at u=0.58 and u=1 <-> u=0 at v=0.44)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.58, 1.00, 0.080],
                        [0.56, 0.82, 0.078],
                        [0.64, 0.64, 0.078],
                        [0.76, 0.49, 0.080],
                        [0.92, 0.42, 0.078],
                        [1.00, 0.44, 0.078],
                    ],
                    sub,
                ),
                depth_mult: 1.02,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[[0.00, 0.44, 0.078], [0.12, 0.47, 0.080], [0.24, 0.50, 0.082]],
                    sub,
                ),
                depth_mult: 1.02,
                cap_start: false,
                cap_end: false,
            });

            // 5. Upper-right descending arch & upper-left wrap arch
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.58, 0.00, 0.080],
                        [0.74, 0.09, 0.078],
                        [0.86, 0.21, 0.076],
                        [0.93, 0.33, 0.076],
                        [0.92, 0.42, 0.078],
                    ],
                    sub,
                ),
                depth_mult: 0.96,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.00, 0.25, 0.076],
                        [0.08, 0.17, 0.076],
                        [0.16, 0.08, 0.078],
                        [0.24, 0.00, 0.078],
                    ],
                    sub,
                ),
                depth_mult: 0.96,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[[0.86, 0.21, 0.076], [0.94, 0.23, 0.076], [1.00, 0.25, 0.076]],
                    sub,
                ),
                depth_mult: 0.96,
                cap_start: false,
                cap_end: false,
            });

            // 6. Lower horizontal sill arch tying lower stems cleanly across tile seam
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.24, 1.00, 0.076],
                        [0.31, 0.96, 0.076],
                        [0.58, 0.96, 0.078],
                        [0.78, 0.92, 0.078],
                        [0.93, 0.88, 0.078],
                    ],
                    sub,
                ),
                depth_mult: 0.90,
                cap_start: false,
                cap_end: false,
            });

            // Carved limestone rosette finials at spiral eyes + main branch saddles
            bosses.push(BossSpec { uv: [0.46, 0.21], radius_uv: 0.044, depth_mult: 1.14 });
            bosses.push(BossSpec { uv: [0.40, 0.72], radius_uv: 0.040, depth_mult: 1.08 });
            if lod == FiligreeLod::Hero {
                bosses.push(BossSpec { uv: [0.24, 0.50], radius_uv: 0.052, depth_mult: 1.14 });
                bosses.push(BossSpec { uv: [0.76, 0.49], radius_uv: 0.048, depth_mult: 1.10 });
            }
        }

        // ---------------------------------------------------------------------
        // `templeptz/ptzblue_grid.gf`: Delicate blackened wrought-iron &
        // burnished bronze Parisian Art-Nouveau archway grille (`menu_20`).
        // Note: Outer frame (`u=0, v=0`) & central mullion (`u=0.5`) are emitted
        // once per face line as continuous straight iron rails for lean tris!
        // ---------------------------------------------------------------------
        FiligreeKind::WroughtIronArch => {
            let sub = match lod {
                FiligreeLod::Hero | FiligreeLod::Medium => 2,
                FiligreeLod::Mega => 1,
            };
            let sp_hi = match lod {
                FiligreeLod::Hero => 14,
                FiligreeLod::Medium => 11,
                FiligreeLod::Mega => 9,
            };
            let sp_md = match lod {
                FiligreeLod::Hero => 11,
                FiligreeLod::Medium => 8,
                FiligreeLod::Mega => 7,
            };
            let sp_sm = match lod {
                FiligreeLod::Hero => 8,
                FiligreeLod::Medium => 6,
                FiligreeLod::Mega => 5,
            };

            // Left bay diagonal sweeping rib: (0,0) -> (0.31,0.32) -> (0.50,0.52)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.00, 0.00, 0.026],
                        [0.16, 0.16, 0.025],
                        [0.31, 0.32, 0.026],
                        [0.43, 0.45, 0.026],
                        [0.50, 0.52, 0.026],
                    ],
                    sub,
                ),
                depth_mult: 1.00,
                cap_start: false,
                cap_end: false,
            });
            // Left bay upper counter-arch: (0.49,0.01) -> (0.31,0.32) -> (0.16,0.57)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.49, 0.01, 0.026],
                        [0.41, 0.20, 0.025],
                        [0.31, 0.32, 0.026],
                        [0.24, 0.45, 0.024],
                        [0.16, 0.57, 0.024],
                    ],
                    sub,
                ),
                depth_mult: 0.94,
                cap_start: false,
                cap_end: false,
            });
            // Left bay grand concave C-arch: (0.49,0.48) -> (0.26,0.86) -> (0.04,1.00)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.49, 0.48, 0.027],
                        [0.41, 0.69, 0.026],
                        [0.26, 0.86, 0.026],
                        [0.04, 1.00, 0.027],
                    ],
                    sub,
                ),
                depth_mult: 1.02,
                cap_start: false,
                cap_end: false,
            });
            // Left bay mid-left arch: (0.00,0.49) -> (0.14,0.55) -> (0.28,0.84)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.00, 0.49, 0.025],
                        [0.14, 0.55, 0.024],
                        [0.23, 0.69, 0.023],
                        [0.28, 0.84, 0.024],
                    ],
                    sub,
                ),
                depth_mult: 0.92,
                cap_start: false,
                cap_end: false,
            });
            // Left bay upper-left spiral volute attached cleanly at (0.31, 0.32)
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.20, 0.22, 0.145, 0.022, 0.72, 0.72 + 5.7, sp_md, 0.022, 0.014),
                depth_mult: 0.88,
                cap_start: false,
                cap_end: true,
            });
            // Left bay mid-right delicate curl + lower-left double curl (attached cleanly onto mid-arch!)
            if sp_sm > 0 {
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.37, 0.36, 0.068, 0.015, 1.85, 1.85 - 4.7, sp_sm, 0.019, 0.013),
                    depth_mult: 0.86,
                    cap_start: false,
                    cap_end: true,
                });
                // Attached right onto mid-left arch around (0.23, 0.73)
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.14, 0.74, 0.092, 0.017, -0.10, -0.10 - 5.2, sp_sm + 1, 0.019, 0.013),
                    depth_mult: 0.86,
                    cap_start: false,
                    cap_end: true,
                });
                if lod == FiligreeLod::Hero {
                    strokes.push(FiligreeStroke {
                        pts: build_spiral_pts(0.18, 0.85, 0.068, 0.014, -0.12, -0.12 - 4.6, sp_sm, 0.017, 0.012),
                        depth_mult: 0.84,
                        cap_start: false,
                        cap_end: true,
                    });
                }
            }

            // Right bay sweeping arch R1: (0.50,0.02) -> (0.83,0.44) -> (1.00,0.49)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.50, 0.02, 0.027],
                        [0.56, 0.20, 0.025],
                        [0.68, 0.34, 0.026],
                        [0.83, 0.44, 0.027],
                        [1.00, 0.49, 0.026],
                    ],
                    sub,
                ),
                depth_mult: 1.00,
                cap_start: false,
                cap_end: false,
            });
            // Right bay grand rising arch R2 flowing into signature big upper-right spiral!
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.51, 0.99, 0.027],
                        [0.62, 0.86, 0.026],
                        [0.74, 0.68, 0.026],
                        [0.83, 0.44, 0.027],
                        [0.93, 0.28, 0.025],
                        [0.98, 0.14, 0.023],
                    ],
                    sub,
                ),
                depth_mult: 1.04,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.84, 0.13, 0.140, 0.018, 0.07, 0.07 - 7.3, sp_hi, 0.023, 0.013),
                depth_mult: 0.96,
                cap_start: false,
                cap_end: true,
            });
            // Right bay descending lower rib R3: (0.50,0.45) -> (0.69,0.82) -> (1.00,1.00)
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[
                        [0.50, 0.45, 0.026],
                        [0.57, 0.65, 0.025],
                        [0.69, 0.82, 0.026],
                        [0.84, 0.94, 0.026],
                        [1.00, 1.00, 0.026],
                    ],
                    sub,
                ),
                depth_mult: 0.94,
                cap_start: false,
                cap_end: false,
            });
            // Right bay mid-right transverse rib + inner spiral volute
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(
                    &[[0.50, 0.72, 0.022], [0.61, 0.62, 0.022], [0.75, 0.56, 0.022]],
                    sub,
                ),
                depth_mult: 0.90,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.78, 0.64, 0.095, 0.016, -1.9, -1.9 + 6.4, sp_md, 0.021, 0.013),
                depth_mult: 0.88,
                cap_start: false,
                cap_end: true,
            });
            // Right bay upper-center delicate spiral hook springing off central mullion
            if sp_sm > 0 {
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.57, 0.42, 0.088, 0.015, 2.38, 2.38 + 5.1, sp_sm, 0.019, 0.013),
                    depth_mult: 0.86,
                    cap_start: false,
                    cap_end: true,
                });
            }

            // Burnished bronze highlight junction cabochons matching the glowing nodes of `ptzblue_grid.gf`
            bosses.push(BossSpec { uv: [0.50, 0.48], radius_uv: 0.026, depth_mult: 1.24 });
            bosses.push(BossSpec { uv: [0.83, 0.44], radius_uv: 0.024, depth_mult: 1.18 });
            if lod == FiligreeLod::Hero {
                bosses.push(BossSpec { uv: [0.31, 0.32], radius_uv: 0.023, depth_mult: 1.16 });
                bosses.push(BossSpec { uv: [0.69, 0.82], radius_uv: 0.022, depth_mult: 1.14 });
                bosses.push(BossSpec { uv: [0.84, 0.13], radius_uv: 0.020, depth_mult: 1.12 });
            }
        }

        // ---------------------------------------------------------------------
        // `templeptz/ptz_grid01.gf`: Ornate hammered antique golden-bronze
        // spiral vine filigree screen (`flash_10`, `flash_20`).
        // ---------------------------------------------------------------------
        FiligreeKind::GoldenSwirl => {
            let sub = match lod {
                FiligreeLod::Hero | FiligreeLod::Medium => 2,
                FiligreeLod::Mega => 1,
            };
            let sp_main = match lod {
                FiligreeLod::Hero => 14,
                FiligreeLod::Medium => 11,
                FiligreeLod::Mega => 8,
            };

            // 3 unbroken undulating vertical golden-bronze vine trunks (seamless v=0 <-> v=1!)
            let t1_ctrl: &[[f32; 3]] = if lod == FiligreeLod::Mega {
                &[
                    [0.17, 0.00, 0.056],
                    [0.23, 0.34, 0.056],
                    [0.16, 0.68, 0.056],
                    [0.17, 1.00, 0.056],
                ]
            } else {
                &[
                    [0.17, 0.00, 0.056],
                    [0.14, 0.16, 0.056],
                    [0.24, 0.34, 0.056],
                    [0.15, 0.52, 0.056],
                    [0.24, 0.70, 0.056],
                    [0.14, 0.86, 0.056],
                    [0.17, 1.00, 0.056],
                ]
            };
            let t2_ctrl: &[[f32; 3]] = if lod == FiligreeLod::Mega {
                &[
                    [0.50, 0.00, 0.060],
                    [0.41, 0.35, 0.062],
                    [0.52, 0.70, 0.060],
                    [0.50, 1.00, 0.060],
                ]
            } else {
                &[
                    [0.50, 0.00, 0.060],
                    [0.46, 0.16, 0.060],
                    [0.40, 0.35, 0.062],
                    [0.49, 0.52, 0.062],
                    [0.53, 0.70, 0.060],
                    [0.46, 0.86, 0.060],
                    [0.50, 1.00, 0.060],
                ]
            };
            let t3_ctrl: &[[f32; 3]] = if lod == FiligreeLod::Mega {
                &[
                    [0.86, 0.00, 0.058],
                    [0.84, 0.38, 0.058],
                    [0.90, 0.74, 0.058],
                    [0.86, 1.00, 0.058],
                ]
            } else {
                &[
                    [0.86, 0.00, 0.058],
                    [0.91, 0.18, 0.058],
                    [0.83, 0.38, 0.058],
                    [0.92, 0.56, 0.058],
                    [0.85, 0.74, 0.058],
                    [0.90, 0.90, 0.058],
                    [0.86, 1.00, 0.058],
                ]
            };
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(t1_ctrl, sub),
                depth_mult: 1.08,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(t2_ctrl, sub),
                depth_mult: 1.12,
                cap_start: false,
                cap_end: false,
            });
            strokes.push(FiligreeStroke {
                pts: catmull_rom_subdiv(t3_ctrl, sub),
                depth_mult: 1.08,
                cap_start: false,
                cap_end: false,
            });

            // Organic sweeping S-vine bridges (seamless u=0 <-> u=1)
            if lod != FiligreeLod::Mega {
                strokes.push(FiligreeStroke {
                    pts: catmull_rom_subdiv(
                        &[
                            [0.00, 0.38, 0.050],
                            [0.24, 0.34, 0.052],
                            [0.46, 0.16, 0.052],
                        ],
                        sub,
                    ),
                    depth_mult: 0.94,
                    cap_start: false,
                    cap_end: false,
                });
                strokes.push(FiligreeStroke {
                    pts: catmull_rom_subdiv(
                        &[
                            [0.49, 0.52, 0.052],
                            [0.72, 0.54, 0.052],
                            [1.00, 0.38, 0.050],
                        ],
                        sub,
                    ),
                    depth_mult: 0.94,
                    cap_start: false,
                    cap_end: false,
                });
            }
            if lod == FiligreeLod::Hero {
                strokes.push(FiligreeStroke {
                    pts: catmull_rom_subdiv(
                        &[
                            [0.00, 0.70, 0.050],
                            [0.24, 0.70, 0.052],
                            [0.49, 0.52, 0.052],
                        ],
                        sub,
                    ),
                    depth_mult: 0.92,
                    cap_start: false,
                    cap_end: false,
                });
                strokes.push(FiligreeStroke {
                    pts: catmull_rom_subdiv(
                        &[
                            [0.53, 0.70, 0.052],
                            [0.76, 0.76, 0.052],
                            [1.00, 0.70, 0.050],
                        ],
                        sub,
                    ),
                    depth_mult: 0.92,
                    cap_start: false,
                    cap_end: false,
                });
            }

            // Iconic bold hammered-gold spiral volutes anchored smoothly to the 3 vine trunks!
            // 1. Centerpiece grand spiral (sprouting cleanly from Trunk 2 at ~(0.42, 0.36))
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.58, 0.40, 0.165, 0.026, 2.90, 2.90 + 7.4, sp_main + 1, 0.062, 0.036),
                depth_mult: 1.00,
                cap_start: false,
                cap_end: true,
            });
            // 2. Upper-left bold spiral (anchored to Trunk 1 at ~(0.15, 0.17))
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.28, 0.17, 0.132, 0.024, 3.05, 3.05 + 7.0, sp_main, 0.056, 0.034),
                depth_mult: 0.98,
                cap_start: false,
                cap_end: true,
            });
            // 3. Upper-right big spiral (anchored to Trunk 3 at ~(0.91, 0.18))
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.79, 0.19, 0.128, 0.024, -0.08, -0.08 - 7.1, sp_main, 0.056, 0.034),
                depth_mult: 0.98,
                cap_start: false,
                cap_end: true,
            });
            // 4. Lower-center big spiral (anchored to Trunk 2 at ~(0.52, 0.72))
            strokes.push(FiligreeStroke {
                pts: build_spiral_pts(0.60, 0.78, 0.135, 0.024, 2.65, 2.65 + 7.0, sp_main, 0.056, 0.034),
                depth_mult: 0.98,
                cap_start: false,
                cap_end: true,
            });
            // 5..7 Additional lush spirals on Medium & Hero
            if lod != FiligreeLod::Mega {
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.26, 0.54, 0.130, 0.024, -2.95, -2.95 - 7.0, sp_main, 0.054, 0.034),
                    depth_mult: 0.96,
                    cap_start: false,
                    cap_end: true,
                });
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.79, 0.67, 0.122, 0.022, -0.15, -0.15 - 6.8, sp_main, 0.052, 0.034),
                    depth_mult: 0.96,
                    cap_start: false,
                    cap_end: true,
                });
            }
            if lod == FiligreeLod::Hero {
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.26, 0.87, 0.122, 0.022, 3.05, 3.05 + 6.8, sp_main, 0.052, 0.032),
                    depth_mult: 0.96,
                    cap_start: false,
                    cap_end: true,
                });
                // Hero-only delicate secondary golden filigree tendrils
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.56, 0.14, 0.078, 0.014, 2.95, 2.95 + 6.4, 8, 0.022, 0.014),
                    depth_mult: 0.84,
                    cap_start: false,
                    cap_end: true,
                });
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.08, 0.42, 0.072, 0.014, 0.15, 0.15 + 6.2, 8, 0.024, 0.014),
                    depth_mult: 0.84,
                    cap_start: false,
                    cap_end: true,
                });
                strokes.push(FiligreeStroke {
                    pts: build_spiral_pts(0.84, 0.43, 0.068, 0.014, -0.40, -0.40 - 6.2, 8, 0.022, 0.014),
                    depth_mult: 0.84,
                    cap_start: false,
                    cap_end: true,
                });
            }

            // Hammered antique gold spiral eye medallions
            bosses.push(BossSpec { uv: [0.58, 0.40], radius_uv: 0.042, depth_mult: 1.14 });
            if lod != FiligreeLod::Mega {
                bosses.push(BossSpec { uv: [0.28, 0.17], radius_uv: 0.036, depth_mult: 1.10 });
            }
            if lod == FiligreeLod::Hero {
                bosses.push(BossSpec { uv: [0.79, 0.19], radius_uv: 0.036, depth_mult: 1.10 });
                bosses.push(BossSpec { uv: [0.60, 0.78], radius_uv: 0.038, depth_mult: 1.10 });
                bosses.push(BossSpec { uv: [0.26, 0.54], radius_uv: 0.036, depth_mult: 1.08 });
            }
        }
    }

    (strokes, bosses)
}

// =============================================================================
// 4-Sided Smooth-Beveled Swept Tube Ring & Mitered Polyline Emitter
// =============================================================================

struct TubeRing {
    verts: [Vec3; TUBE_SIDES],
    norms: [Vec3; TUBE_SIDES],
    color: [f32; 4],
    dir: Vec3,
    u_tex: f32,
}

#[allow(clippy::too_many_arguments)]
fn build_tube_ring(
    face: &PlanarFace,
    tris: &[TriSurf],
    q: Vec2,
    duv_tangent: Vec2,
    uv_width: f32,
    miter_scale: f32,
    depth_mult: f32,
    kind: FiligreeKind,
    boundary_edge: Option<usize>,
    u_tex: f32,
) -> TubeRing {
    let s = face.eval(tris, q, kind);
    let raw_dir = s.tu * duv_tangent.x + s.tv * duv_tangent.y;
    let dir = raw_dir.normalize_or(s.tu.normalize_or(Vec3::X));
    let ref_a = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let side = s.n.cross(dir).normalize_or(ref_a.cross(dir).normalize_or(Vec3::Y));

    // Local perpendicular UV-to-world scale so curved ribs stay consistent thickness
    // even on non-square aspect panels.
    let duv_len = duv_tangent.length().max(1e-5);
    let uv_perp = Vec2::new(-duv_tangent.y, duv_tangent.x) / duv_len;
    let perp_world = (s.tu * uv_perp.x + s.tv * uv_perp.y).length().clamp(0.40, 14.0);

    let r_side = (0.5 * uv_width * perp_world * miter_scale).clamp(0.008, 0.34);
    let r_depth = (s.base_depth * depth_mult * (0.72 + 0.28 * (uv_width / 0.065).clamp(0.45, 1.35)))
        .clamp(0.007, 0.165);

    let (ns_w, nn_w) = kind.bevel_weights();
    const CORNERS: [(f32, f32); TUBE_SIDES] = [
        (1.0, 1.0),   // 0: front-right
        (-1.0, 1.0),  // 1: front-left
        (-1.0, -1.0), // 2: back-left
        (1.0, -1.0),  // 3: back-right
    ];

    let mut verts = [Vec3::ZERO; TUBE_SIDES];
    let mut norms = [Vec3::Z; TUBE_SIDES];
    for (k, &(sx, sy)) in CORNERS.iter().enumerate() {
        let mut p = s.pos + side * (sx * r_side) + s.n * (sy * r_depth);
        let n_local = (side * (sx * ns_w) + s.n * (sy * nn_w)).normalize_or(s.n * sy);

        if let Some(ei) = boundary_edge {
            let edge = &face.edges[ei];
            if edge.is_boundary {
                let signed = (p - edge.world_p).dot(edge.world_inward);
                if signed < 0.0 {
                    let denom = dir.dot(edge.world_inward);
                    if denom.abs() > 0.22 {
                        let shift = (-signed / denom).clamp(-r_side * 1.6, r_side * 1.6);
                        p += dir * shift;
                    }
                    let rem = (p - edge.world_p).dot(edge.world_inward);
                    if rem < 0.0 {
                        p -= edge.world_inward * rem;
                    }
                }
            }
        }
        p = face.clamp_to_open_boundaries(p);
        verts[k] = p;
        norms[k] = n_local;
    }

    TubeRing { verts, norms, color: s.color, dir, u_tex }
}

/// Emits a watertight 2-triangle quad cap closing a 4-sided swept filigree tube at
/// an open boundary or free spiral finial tip, mapped into Band 3's matched zone.
fn emit_tube_cap(out: &mut Vec<Vertex>, ring: &TubeRing, outward_dir: Vec3, kind: FiligreeKind) {
    let n = outward_dir.normalize_or(ring.dir);
    let col = [ring.color[0] * 0.86, ring.color[1] * 0.85, ring.color[2] * 0.84, 1.0];
    let cx = kind.boss_u_center();
    const CY: f32 = 0.875;
    const R: f32 = 0.045;
    let v0 = make_vertex(ring.verts[0], n, [cx - R, CY - R], col);
    let v1 = make_vertex(ring.verts[1], n, [cx + R, CY - R], col);
    let v2 = make_vertex(ring.verts[2], n, [cx + R, CY + R], col);
    let v3 = make_vertex(ring.verts[3], n, [cx - R, CY + R], col);
    push_quad_oriented(out, v0, v1, v2, v3, n);
}

#[allow(clippy::too_many_arguments)]
fn emit_tube_segment(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    uv_a: Vec2,
    uv_b: Vec2,
    tan_a_hint: Vec2,
    tan_b_hint: Vec2,
    w_a: f32,
    w_b: f32,
    miter_a: f32,
    miter_b: f32,
    depth_mult: f32,
    kind: FiligreeKind,
    cap_unclipped_start: bool,
    cap_unclipped_end: bool,
    u_tex_start: f32,
) -> Option<f32> {
    let lo = uv_a.min(uv_b);
    let hi = uv_a.max(uv_b);
    if hi.x < face.uv_lo.x - 1e-4
        || lo.x > face.uv_hi.x + 1e-4
        || hi.y < face.uv_lo.y - 1e-4
        || lo.y > face.uv_hi.y + 1e-4
    {
        return None;
    }
    let (t_enter, t_exit, enter_edge, exit_edge) = face.clip_segment(uv_a, uv_b)?;
    if t_exit - t_enter < 1e-4 {
        return None;
    }

    let seg_duv = uv_b - uv_a;
    let qa = uv_a + seg_duv * t_enter;
    let qb = uv_a + seg_duv * t_exit;
    let sa = face.eval(tris, qa, kind);
    let sb = face.eval(tris, qb, kind);
    let world_len = (sb.pos - sa.pos).length();
    if world_len < 0.012 {
        return None;
    }

    let wa_clip = w_a + (w_b - w_a) * t_enter;
    let wb_clip = w_a + (w_b - w_a) * t_exit;

    // Preserve continuous miter tangent & miter scale at unclipped polyline interior knots
    // so consecutive segments produce bit-for-bit identical cross-section rings (zero cracks!).
    let (tan_a, ma) = if enter_edge.is_none() { (tan_a_hint, miter_a) } else { (seg_duv, 1.0) };
    let (tan_b, mb) = if exit_edge.is_none() { (tan_b_hint, miter_b) } else { (seg_duv, 1.0) };
    let enter_bnd = enter_edge.filter(|&ei| face.edges[ei].is_boundary);
    let exit_bnd = exit_edge.filter(|&ei| face.edges[ei].is_boundary);

    let u_tex_a = u_tex_start;
    let u_tex_b = u_tex_a + world_len * RIB_UV_PER_WORLD_UNIT;

    let r0 = build_tube_ring(face, tris, qa, tan_a, wa_clip, ma, depth_mult, kind, enter_bnd, u_tex_a);
    let r1 = build_tube_ring(face, tris, qb, tan_b, wb_clip, mb, depth_mult, kind, exit_bnd, u_tex_b);

    let (v_lo, v_hi) = kind.rib_v_band();
    for k in 0..TUBE_SIDES {
        let kn = (k + 1) % TUBE_SIDES;
        let is_flank = (k & 1) == 1;
        let ao = if is_flank { 0.86 } else { 1.0 };
        let c0 = [r0.color[0] * ao, r0.color[1] * ao, r0.color[2] * ao, 1.0];
        let c1 = [r1.color[0] * ao, r1.color[1] * ao, r1.color[2] * ao, 1.0];
        let (va, vb) = if is_flank {
            let vm0 = v_lo + (v_hi - v_lo) * 0.22;
            let vm1 = v_lo + (v_hi - v_lo) * 0.78;
            (vm0, vm1)
        } else {
            (v_lo, v_hi)
        };
        let p00 = make_vertex(r0.verts[k], r0.norms[k], [r0.u_tex, va], c0);
        let p10 = make_vertex(r1.verts[k], r1.norms[k], [r1.u_tex, va], c1);
        let p11 = make_vertex(r1.verts[kn], r1.norms[kn], [r1.u_tex, vb], c1);
        let p01 = make_vertex(r0.verts[kn], r0.norms[kn], [r0.u_tex, vb], c0);
        let hint = (r0.norms[k] + r0.norms[kn] + r1.norms[k] + r1.norms[kn]).normalize_or(r0.norms[k]);
        push_quad_oriented(out, p00, p10, p11, p01, hint);
    }

    if enter_bnd.is_some() || (enter_edge.is_none() && cap_unclipped_start) {
        emit_tube_cap(out, &r0, -r0.dir, kind);
    }
    if exit_bnd.is_some() || (exit_edge.is_none() && cap_unclipped_end) {
        emit_tube_cap(out, &r1, r1.dir, kind);
    }
    Some(u_tex_b)
}

/// Emits an entire smooth mitered Art-Nouveau polyline shifted into tile `(tu, tv)`.
fn emit_stroke_polyline(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    stroke: &FiligreeStroke,
    tu: i32,
    tv: i32,
    kind: FiligreeKind,
    u_phase: f32,
) -> usize {
    let n = stroke.pts.len();
    if n < 2 {
        return 0;
    }
    let off = Vec2::new(tu as f32, tv as f32);

    // Quick AABB reject against this face's UV bounds.
    let mut slo = Vec2::splat(f32::INFINITY);
    let mut shi = Vec2::splat(f32::NEG_INFINITY);
    for p in &stroke.pts {
        let q = Vec2::new(p[0], p[1]) + off;
        slo = slo.min(q);
        shi = shi.max(q);
    }
    if shi.x < face.uv_lo.x - 1e-3
        || slo.x > face.uv_hi.x + 1e-3
        || shi.y < face.uv_lo.y - 1e-3
        || slo.y > face.uv_hi.y + 1e-3
    {
        return 0;
    }

    // Precompute exact miter tangents and clamped miter width factors at every vertex.
    let mut emitted = 0usize;
    let mut u_cursor = u_phase;
    for i in 0..(n - 1) {
        let qa = Vec2::new(stroke.pts[i][0], stroke.pts[i][1]) + off;
        let qb = Vec2::new(stroke.pts[i + 1][0], stroke.pts[i + 1][1]) + off;
        let d_cur = (qb - qa).normalize_or(Vec2::X);

        let (tan_a, miter_a) = if i > 0 {
            let q_prev = Vec2::new(stroke.pts[i - 1][0], stroke.pts[i - 1][1]) + off;
            let d_prev = (qa - q_prev).normalize_or(d_cur);
            let sum = d_prev + d_cur;
            if sum.length_squared() > 1e-4 {
                let t = sum.normalize();
                let cos_half = t.dot(d_cur).clamp(0.68, 1.0);
                (t, (1.0 / cos_half).min(1.38))
            } else {
                (d_cur, 1.0)
            }
        } else {
            (d_cur, 1.0)
        };

        let (tan_b, miter_b) = if i + 2 < n {
            let q_next = Vec2::new(stroke.pts[i + 2][0], stroke.pts[i + 2][1]) + off;
            let d_next = (q_next - qb).normalize_or(d_cur);
            let sum = d_cur + d_next;
            if sum.length_squared() > 1e-4 {
                let t = sum.normalize();
                let cos_half = t.dot(d_cur).clamp(0.68, 1.0);
                (t, (1.0 / cos_half).min(1.38))
            } else {
                (d_cur, 1.0)
            }
        } else {
            (d_cur, 1.0)
        };

        if let Some(u_next) = emit_tube_segment(
            out,
            face,
            tris,
            qa,
            qb,
            tan_a,
            tan_b,
            stroke.pts[i][2],
            stroke.pts[i + 1][2],
            miter_a,
            miter_b,
            stroke.depth_mult,
            kind,
            i == 0 && stroke.cap_start,
            i + 2 == n && stroke.cap_end,
            u_cursor,
        ) {
            u_cursor = u_next;
            emitted += 1;
        }
    }
    emitted
}

// =============================================================================
// Sculpted Double-Sided Art-Nouveau Rosette / Cabochon Finial Bosses
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn emit_rosette_boss_pair(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    radius_world: f32,
    depth_mult: f32,
    kind: FiligreeKind,
    sides: usize,
    rot_angle: f32,
) {
    let n = s.n;
    let t_iso_x = s.tu.normalize_or(Vec3::X);
    let mut t_iso_y = n.cross(t_iso_x).normalize_or(Vec3::Y);
    if t_iso_y.dot(s.tv) < 0.0 {
        t_iso_y = -t_iso_y;
    }

    let r_boss = radius_world.clamp(0.015, 0.24);
    let base_h_abs = (s.base_depth * depth_mult * 0.72).clamp(0.008, 0.14);
    let dome_h = (r_boss * 0.56).clamp(0.010, 0.12);

    let cx = kind.boss_u_center();
    const CY: f32 = 0.875;
    const UV_R: f32 = 0.092;

    let c_base = [s.color[0] * 0.86, s.color[1] * 0.85, s.color[2] * 0.83, 1.0];
    let c_apex = [
        (s.color[0] * 1.12).min(1.25),
        (s.color[1] * 1.10).min(1.25),
        (s.color[2] * 1.06).min(1.25),
        1.0,
    ];

    let count = sides.clamp(4, 6);
    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        let base_h = base_h_abs * side_sign;
        let peak_h = (base_h_abs + dome_h) * side_sign;

        let apex_p = face.clamp_to_open_boundaries(s.pos + n * peak_h);
        let apex_v = make_vertex(apex_p, n_side, [cx, CY], c_apex);

        let mut ring = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; 6];

        for (k, slot) in ring.iter_mut().enumerate().take(count) {
            let ang = (k as f32 / count as f32) * TAU + rot_angle;
            let (sa, ca) = ang.sin_cos();
            let rad_dir = (t_iso_x * ca + t_iso_y * sa).normalize_or(t_iso_x);
            let bp = face.clamp_to_open_boundaries(s.pos + rad_dir * r_boss + n * base_h);
            let bn = (rad_dir * 0.74 + n_side * 0.67).normalize_or(n_side);
            let buv = [cx + ca * UV_R, CY + sa * UV_R];
            *slot = make_vertex(bp, bn, buv, c_base);
        }

        for k in 0..count {
            let kn = (k + 1) % count;
            push_tri_oriented(out, ring[k], ring[kn], apex_v, n_side);
        }
    }
}

/// Preserves solid 3D carved limestone/iron trim triangles (e.g. `flash_20` node 79's
/// carved stone molding sills underneath the filigree frieze) mapped onto our PBR atlas.
fn emit_solid_trim_tri(
    out: &mut Vec<Vertex>,
    p: [Vec3; 3],
    fn_unit: Vec3,
    colors: [[f32; 4]; 3],
    kind: FiligreeKind,
) {
    let (v_lo, v_hi) = kind.rib_v_band();
    let v_mid = 0.5 * (v_lo + v_hi);
    let v_half = (v_hi - v_lo) * 0.42;

    // Build clean local planar tangent basis along the triangle's longest edge for stretch-free UVs.
    let e01 = p[1] - p[0];
    let t_x = e01.normalize_or(Vec3::X);
    let t_y = fn_unit.cross(t_x).normalize_or(Vec3::Y);
    let mut verts = [Vertex {
        position: [0.0; 3],
        color: [1.0; 4],
        uv0: [0.0; 2],
        uv1: [0.0; 2],
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: [0.0, 0.0, 1.0],
    }; 3];
    for k in 0..3 {
        let rel = p[k] - p[0];
        let u = rel.dot(t_x) * RIB_UV_PER_WORLD_UNIT;
        let v_off = (rel.dot(t_y) * 1.6).clamp(-1.0, 1.0);
        let v = (v_mid + v_off * v_half).clamp(v_lo, v_hi);
        let col = [
            colors[k][0].clamp(0.42, 1.25),
            colors[k][1].clamp(0.42, 1.25),
            colors[k][2].clamp(0.42, 1.25),
            1.0,
        ];
        verts[k] = make_vertex(p[k], fn_unit, [u, v], col);
    }
    push_tri_oriented(out, verts[0], verts[1], verts[2], fn_unit);
}

// =============================================================================
// Top-Level Surface-Conforming 3D Teensie Temple Filigree Mesh Generator
// =============================================================================

/// Generates the full surface-conforming 3D sculpted Art-Nouveau filigree grille
/// mesh for an input triangle list `orig_verts` (e.g. a static `DrawData`'s vertices).
///
/// Automatically handles flat temple portals (`flash_10`, `flash_20`, `flash_30`),
/// triangular rosette wedges (`menu_20`), tall multi-tile columns & multi-quad halls
/// (`ptz_grid01.gf`), carved solid stone trim ledges (`flash_20` node 79/155),
/// opposite-facing back-to-back card pairs, and UV wrap seams with adaptive LOD.
pub fn build_temple_filigree_mesh(
    orig_verts: &[Vertex],
    kind: FiligreeKind,
) -> (Vec<Vertex>, TempleFiligreeStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), TempleFiligreeStats::default());
    }

    // 1. Parse valid triangles, separate solid 3D trim/sill triangles, and collapse
    //    coincident opposite-facing back-to-back filigree card pairs.
    let mut tris: Vec<TriSurf> = Vec::with_capacity(input_triangles);
    let mut solid_trim_tris: Vec<([Vec3; 3], Vec3, [[f32; 4]; 3])> = Vec::new();
    let mut deduped_backfaces = 0usize;

    for tri in orig_verts.chunks_exact(3) {
        let p = [
            Vec3::from(tri[0].position),
            Vec3::from(tri[1].position),
            Vec3::from(tri[2].position),
        ];
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        let e1 = p[1] - p[0];
        let e2 = p[2] - p[0];
        let face_n = e1.cross(e2);
        let area2 = face_n.length();
        if area2 < 1e-6 {
            continue;
        }
        let fn_unit = face_n / area2;
        let area = area2 * 0.5;
        let centroid = (p[0] + p[1] + p[2]) / 3.0;

        let uv = [
            Vec2::from(tri[0].uv0),
            Vec2::from(tri[1].uv0),
            Vec2::from(tri[2].uv0),
        ];
        if !uv[0].is_finite() || !uv[1].is_finite() || !uv[2].is_finite() {
            continue;
        }
        let du1 = uv[1] - uv[0];
        let du2 = uv[2] - uv[0];
        let det_uv = du1.x * du2.y - du1.y * du2.x;
        let colors = [tri[0].color, tri[1].color, tri[2].color];

        // Preserve solid carved stone/iron trim sills BEFORE backface dedup so thin 3D
        // architectural moldings never lose their back faces!
        if is_solid_trim_uv(uv, det_uv, kind) {
            solid_trim_tris.push((p, fn_unit, colors));
            continue;
        }
        if det_uv.abs() < 1e-7 {
            continue;
        }

        let inv_det = 1.0 / det_uv;
        let dp_du = (e1 * du2.y - e2 * du1.y) * inv_det;
        let dp_dv = (e2 * du1.x - e1 * du2.x) * inv_det;
        if !dp_du.is_finite() || !dp_dv.is_finite() {
            continue;
        }
        let uv_lo = uv[0].min(uv[1]).min(uv[2]);
        let uv_hi = uv[0].max(uv[1]).max(uv[2]);

        let is_backface_dup = tris.iter().any(|prev| {
            prev.fn_unit.dot(fn_unit) < -0.92
                && (prev.centroid - centroid).length_squared() < 0.0625
                && (prev.area - area).abs() <= 0.18 * prev.area.max(area)
                && prev.uv_lo.x <= uv_hi.x + 0.25
                && prev.uv_hi.x >= uv_lo.x - 0.25
                && prev.uv_lo.y <= uv_hi.y + 0.25
                && prev.uv_hi.y >= uv_lo.y - 0.25
        });
        if is_backface_dup {
            deduped_backfaces += 1;
            continue;
        }

        let keys = [vkey(p[0]), vkey(p[1]), vkey(p[2])];
        tris.push(TriSurf {
            p,
            uv,
            color: colors,
            n_smooth: [fn_unit; 3],
            tu_smooth: [dp_du; 3],
            tv_smooth: [dp_dv; 3],
            fn_unit,
            area,
            centroid,
            uv_lo,
            uv_hi,
            dp_du,
            dp_dv,
            du1,
            du2,
            det_uv,
            keys,
        });
    }

    if tris.is_empty() && solid_trim_tris.is_empty() {
        return (
            Vec::new(),
            TempleFiligreeStats { input_triangles, deduped_backfaces, ..Default::default() },
        );
    }

    // 2. Build spatial adjacency & weld smooth normals + UV-consistent smooth tangents.
    let mut edge_counts: HashMap<([i32; 3], [i32; 3]), u16> = HashMap::with_capacity(tris.len() * 2);
    let mut vert_tris: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(tris.len());
    let mut total_uv_area = 0.0f32;

    for (ti, t) in tris.iter().enumerate() {
        total_uv_area += 0.5 * t.det_uv.abs();
        for k in 0..3 {
            let kn = (k + 1) % 3;
            if t.keys[k] != t.keys[kn] {
                *edge_counts.entry(ekey(t.keys[k], t.keys[kn])).or_insert(0) += 1;
            }
            vert_tris.entry(t.keys[k]).or_default().push(ti);
        }
    }

    let mut smooth_n = vec![[Vec3::Z; 3]; tris.len()];
    let mut smooth_tu = vec![[Vec3::X; 3]; tris.len()];
    let mut smooth_tv = vec![[Vec3::Y; 3]; tris.len()];
    for (ti, t) in tris.iter().enumerate() {
        let du_len = t.dp_du.length().max(1e-5);
        let dv_len = t.dp_dv.length().max(1e-5);
        for k in 0..3 {
            let mut n_acc = Vec3::ZERO;
            let mut tu_acc = Vec3::ZERO;
            let mut tv_acc = Vec3::ZERO;
            let mut t_wsum = 0.0f32;
            if let Some(nbrs) = vert_tris.get(&t.keys[k]) {
                for &ni in nbrs {
                    let nb = &tris[ni];
                    if nb.fn_unit.dot(t.fn_unit) > SMOOTH_NORMAL_COS {
                        n_acc += nb.fn_unit * nb.area;
                        let n_du_len = nb.dp_du.length().max(1e-5);
                        let n_dv_len = nb.dp_dv.length().max(1e-5);
                        if nb.dp_du.dot(t.dp_du) > 0.30 * n_du_len * du_len
                            && nb.dp_dv.dot(t.dp_dv) > 0.30 * n_dv_len * dv_len
                        {
                            tu_acc += nb.dp_du * nb.area;
                            tv_acc += nb.dp_dv * nb.area;
                            t_wsum += nb.area;
                        }
                    }
                }
            }
            smooth_n[ti][k] = n_acc.normalize_or(t.fn_unit);
            if t_wsum > 1e-6 {
                smooth_tu[ti][k] = tu_acc / t_wsum;
                smooth_tv[ti][k] = tv_acc / t_wsum;
            } else {
                smooth_tu[ti][k] = t.dp_du;
                smooth_tv[ti][k] = t.dp_dv;
            }
        }
    }
    for (ti, t) in tris.iter_mut().enumerate() {
        t.n_smooth = smooth_n[ti];
        t.tu_smooth = smooth_tu[ti];
        t.tv_smooth = smooth_tv[ti];
    }

    // 3. Merge coplanar triangle pairs into convex quads & choose adaptive preset LOD.
    let faces = build_planar_faces(&tris, &edge_counts);
    let lod = match kind {
        FiligreeKind::LimestoneScroll => {
            if total_uv_area > 14.0 {
                FiligreeLod::Mega
            } else if total_uv_area > 5.0 {
                FiligreeLod::Medium
            } else {
                FiligreeLod::Hero
            }
        }
        FiligreeKind::WroughtIronArch => {
            if total_uv_area > 12.0 {
                FiligreeLod::Mega
            } else if total_uv_area > 3.5 {
                FiligreeLod::Medium
            } else {
                FiligreeLod::Hero
            }
        }
        FiligreeKind::GoldenSwirl => {
            if total_uv_area > 14.0 {
                FiligreeLod::Mega
            } else if total_uv_area > 4.5 {
                FiligreeLod::Medium
            } else {
                FiligreeLod::Hero
            }
        }
    };

    let (motif_strokes, motif_bosses) = build_tile_motif(kind, lod);
    let boss_sides = if lod == FiligreeLod::Mega { 4 } else { 6 };

    let mut out: Vec<Vertex> = Vec::with_capacity(
        ((total_uv_area * 1200.0) as usize).clamp(512, 24_000) + solid_trim_tris.len() * 3,
    );
    let mut emitted_bosses: HashSet<[i32; 3]> = HashSet::with_capacity(128);
    let mut curve_segments = 0usize;

    // 4. Emit swept Art-Nouveau curve strokes & deduplicated rosette bosses per face.
    for face in &faces {
        let tu_min = face.uv_lo.x.floor() as i32;
        let tu_max = (face.uv_hi.x - 1e-4).floor() as i32;
        let tv_min = face.uv_lo.y.floor() as i32;
        let tv_max = (face.uv_hi.y - 1e-4).floor() as i32;

        // Guard against corrupt/extreme UV spans.
        if (tu_max - tu_min) > 80 || (tv_max - tv_min) > 80 {
            continue;
        }

        // For `WroughtIronArch` (`ptzblue_grid.gf`), emit continuous face-spanning
        // straight wrought-iron frame bars (`u = k`, `v = k`) and central mullions
        // (`u = k + 0.5`) so long triangular wedges (`menu_20`) use only 8 tris per line!
        if kind == FiligreeKind::WroughtIronArch {
            for tu in tu_min..=(tu_max + 1) {
                for &(u_off, w_uv, d_mult) in &[(0.0f32, 0.025f32, 1.12f32), (0.5f32, 0.028f32, 1.15f32)] {
                    let u_line = tu as f32 + u_off;
                    if u_line < face.uv_lo.x - 0.02 || u_line > face.uv_hi.x + 0.02 {
                        continue;
                    }
                    let qa = Vec2::new(u_line, face.uv_lo.y - 0.05);
                    let qb = Vec2::new(u_line, face.uv_hi.y + 0.05);
                    let phase = grid_hash(tu * 2 + (u_off > 0.25) as i32, 0, 313);
                    if emit_tube_segment(
                        &mut out, face, &tris, qa, qb, Vec2::Y, Vec2::Y, w_uv, w_uv, 1.0, 1.0,
                        d_mult, kind, false, false, phase,
                    )
                    .is_some()
                    {
                        curve_segments += 1;
                    }
                }
            }
            for tv in tv_min..=(tv_max + 1) {
                let v_line = tv as f32;
                if v_line < face.uv_lo.y - 0.02 || v_line > face.uv_hi.y + 0.02 {
                    continue;
                }
                let qa = Vec2::new(face.uv_lo.x - 0.05, v_line);
                let qb = Vec2::new(face.uv_hi.x + 0.05, v_line);
                let phase = grid_hash(0, tv, 419);
                if emit_tube_segment(
                    &mut out, face, &tris, qa, qb, Vec2::X, Vec2::X, 0.025, 0.025, 1.0, 1.0, 1.05,
                    kind, false, false, phase,
                )
                .is_some()
                {
                    curve_segments += 1;
                }
            }
        }

        // Emit sculpted Art-Nouveau spiral volutes & sweeping arches per UV tile.
        for tv in tv_min..=tv_max {
            for tu in tu_min..=tu_max {
                for (si, stroke) in motif_strokes.iter().enumerate() {
                    let phase = grid_hash(tu * 17 + si as i32, tv * 13, 709);
                    curve_segments +=
                        emit_stroke_polyline(&mut out, face, &tris, stroke, tu, tv, kind, phase);
                }

                // Deduplicated sculpted rosette/cabochon bosses
                for (bi, boss) in motif_bosses.iter().enumerate() {
                    let q = Vec2::new(tu as f32 + boss.uv[0], tv as f32 + boss.uv[1]);
                    if q.x < face.uv_lo.x - 1e-4
                        || q.x > face.uv_hi.x + 1e-4
                        || q.y < face.uv_lo.y - 1e-4
                        || q.y > face.uv_hi.y + 1e-4
                        || !face.contains_uv(q, 1e-4)
                    {
                        continue;
                    }
                    let sample = face.eval(&tris, q, kind);
                    let bkey = [
                        (sample.pos.x * BOSS_DEDUP_SCALE).round() as i32,
                        (sample.pos.y * BOSS_DEDUP_SCALE).round() as i32,
                        (sample.pos.z * BOSS_DEDUP_SCALE).round() as i32,
                    ];
                    if emitted_bosses.insert(bkey) {
                        let r_world = boss.radius_uv * sample.iso_scale;
                        let rot = grid_hash(tu * 7 + bi as i32, tv * 11, 977) * TAU;
                        emit_rosette_boss_pair(
                            &mut out,
                            face,
                            &sample,
                            r_world,
                            boss.depth_mult,
                            kind,
                            boss_sides,
                            rot,
                        );
                    }
                }
            }
        }
    }

    // 5. Emit preserved solid 3D trim/sill triangles (`flash_20` node 79/155 carved stone sills).
    for &(p, fn_unit, colors) in &solid_trim_tris {
        emit_solid_trim_tri(&mut out, p, fn_unit, colors, kind);
    }

    let stats = TempleFiligreeStats {
        input_triangles,
        deduped_backfaces,
        solid_trim_triangles: solid_trim_tris.len(),
        merged_faces: faces.len(),
        curve_segments,
        bosses: emitted_bosses.len(),
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Band Procedural PBR Art-Nouveau Filigree Atlas
//   Band 0 [y =   0..128]: Carved Warm Honey-Limestone & Rubbed Antique Gilt (`ptz_grid.gf`)
//   Band 1 [y = 128..256]: Blackened Wrought-Iron & Burnished Bronze Ridges (`ptzblue_grid.gf`)
//   Band 2 [y = 256..384]: Hammered Antique Gold-Bronze Botanical Filigree (`ptz_grid01.gf`)
//   Band 3 [y = 384..512]: 3 Isotropic Rosette / Spiral Finial Bosses & Watertight Caps
// =============================================================================

#[inline]
fn vnoise_periodic(x: f32, y: f32, period_x: i32, period_y: i32, seed: u32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let x0 = ix.rem_euclid(period_x);
    let x1 = (ix + 1).rem_euclid(period_x);
    let y0 = iy.rem_euclid(period_y);
    let y1 = (iy + 1).rem_euclid(period_y);
    let c00 = grid_hash(x0, y0, seed);
    let c10 = grid_hash(x1, y0, seed);
    let c01 = grid_hash(x0, y1, seed);
    let c11 = grid_hash(x1, y1, seed);
    let a = c00 + (c10 - c00) * sx;
    let b = c01 + (c11 - c01) * sx;
    a + (b - a) * sy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut fx = freq_x;
    let mut fy = freq_y;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * fx as f32, v * fy as f32, fx, fy, seed + oct * 53) * amp;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-6)
}

#[inline]
fn hammer_cells(u: f32, v: f32, cells_x: i32, cells_y: i32, seed: u32) -> f32 {
    let px = u * cells_x as f32;
    let py = v * cells_y as f32;
    let gx = px.floor() as i32;
    let gy = py.floor() as i32;
    let mut min_d2 = 4.0f32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let cx = gx + ox;
            let cy = gy + oy;
            let wx = cx.rem_euclid(cells_x);
            let wy = cy.rem_euclid(cells_y);
            let jx = cx as f32 + 0.16 + 0.68 * grid_hash(wx, wy, seed);
            let jy = cy as f32 + 0.16 + 0.68 * grid_hash(wx, wy, seed + 29);
            let dx = px - jx;
            let dy = py - jy;
            let d2 = dx * dx + dy * dy;
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    min_d2.sqrt().min(1.0)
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

/// Band 0: Carved warm honey-limestone & rubbed antique-bronze/gilt scroll ribs
/// matched to `templeptz/ptz_grid.gf` (rounded carved arch profile, subtle diagonal
/// Art-Nouveau stone-carved bands, weathered stone pores, and gilt-rubbed crests).
fn eval_limestone_scroll(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let stone_macro = fbm_periodic(lu, lv, 8, 4, 4, 31);
    let stone_grain = fbm_periodic(lu, lv, 24, 14, 3, 73);
    let micro_pore = fbm_periodic(lu, lv, 48, 24, 2, 113);

    // Sculpted rounded-arch cross-section with delicate carved side flutes along `lv`
    let dc = (lv - 0.5) * 2.0; // [-1, 1]
    let arch_dome = (1.0 - (dc * 0.92).powi(2)).max(0.0).sqrt();
    let flute_groove = (1.0 - smoothstep(0.0, 0.10, (dc.abs() - 0.66).abs())) * 0.42;

    // Subtle periodic diagonal carved ring-bands visible along `ptz_grid.gf` ribs!
    let band_phase = ((lu * 6.0 + lv * 0.42) * TAU).sin();
    let chisel_band = (band_phase * 0.5 + 0.5).powf(6.0) * 0.24;

    let pore_pit = smoothstep(0.64, 0.84, stone_grain * 0.60 + (1.0 - micro_pore) * 0.40);
    let h = 1.45 * arch_dome - 0.36 * flute_groove - 0.22 * chisel_band + 0.18 * stone_macro
        - 0.20 * pore_pit
        + 0.08 * micro_pore;

    // Palette matched to measured `templeptz/ptz_grid.gf` RGB!
    let shadow_stone = [0.290, 0.265, 0.215];
    let warm_limestone = [0.510, 0.460, 0.370];
    let sunlit_sandstone = [0.735, 0.665, 0.525];
    let rubbed_gilt = [0.845, 0.735, 0.510];
    let crevice_patina = [0.205, 0.188, 0.155];

    let mut col = mix3(
        shadow_stone,
        warm_limestone,
        smoothstep(0.15, 0.85, arch_dome * 0.65 + stone_macro * 0.35),
    );
    let crest = smoothstep(0.55, 0.96, arch_dome) * (0.55 + 0.45 * stone_macro);
    col = mix3(col, sunlit_sandstone, crest * 0.72);
    // Subtle antique gilt/bronze sheen rubbed onto high sculpted crests
    let gilt_wear = smoothstep(0.72, 0.98, arch_dome) * smoothstep(0.42, 0.78, stone_macro) * (1.0 - pore_pit);
    col = mix3(col, rubbed_gilt, gilt_wear * 0.55);
    col = mix3(col, crevice_patina, (flute_groove * 0.75 + chisel_band * 0.65 + pore_pit * 0.50).min(0.85));

    // Mostly carved stone (`0.10–0.20`), rising to rubbed antique gilt (`0.48`) along crests
    let metallic = (0.12 + gilt_wear * 0.38 - pore_pit * 0.08).clamp(0.06, 0.52);
    let roughness = (0.64 - gilt_wear * 0.24 + pore_pit * 0.16 + flute_groove * 0.14 + (1.0 - micro_pore) * 0.08)
        .clamp(0.36, 0.86);
    (h, col, metallic, roughness)
}

/// Band 1: Blackened Parisian wrought-iron & gleaming burnished bronze bevel ridges
/// matched to `templeptz/ptzblue_grid.gf`.
fn eval_wrought_iron_arch(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let patina = fbm_periodic(lu, lv, 10, 4, 4, 191);
    let forged = fbm_periodic(lu, lv, 8, 16, 3, 229);
    let h_raw = hammer_cells(lu, lv, 20, 6, 271);
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 40, 16, 2, 311);

    let dc = (lv - 0.5) * 2.0;
    let abs_dc = dc.abs();
    // Sculpted central spine ridge + outer chamfer edges catching burnished bronze light!
    let center_ridge = (1.0 - smoothstep(0.0, 0.28, abs_dc)).powf(1.4);
    let outer_bevel = smoothstep(0.56, 0.86, abs_dc) * (1.0 - smoothstep(0.86, 1.0, abs_dc));
    let dome = (1.0 - (abs_dc * 0.90).powi(2)).max(0.0).sqrt();

    let h = 1.20 * dome + 0.42 * center_ridge + 0.24 * outer_bevel + 0.18 * hammer + 0.12 * forged
        + 0.08 * micro;

    // Deep blackened wrought-iron core + rich burnished warm bronze specular highlights!
    let blackened_iron = [0.095, 0.075, 0.062];
    let aged_iron = [0.215, 0.165, 0.120];
    let burnished_bronze = [0.715, 0.535, 0.325];
    let bright_gold_glint = [0.895, 0.720, 0.455];

    let bronze_mask = ((center_ridge * 0.85 + outer_bevel * 0.78) * (0.58 + 0.42 * patina)).clamp(0.0, 1.0);
    let mut col = mix3(blackened_iron, aged_iron, smoothstep(0.20, 0.82, forged * 0.55 + hammer * 0.45));
    col = mix3(col, burnished_bronze, smoothstep(0.22, 0.78, bronze_mask) * 0.88);
    col = mix3(col, bright_gold_glint, smoothstep(0.62, 0.96, bronze_mask) * 0.72);

    let metallic = (0.74 + bronze_mask * 0.18 - (1.0 - hammer) * 0.08).clamp(0.60, 0.93);
    let roughness = (0.50 - bronze_mask * 0.26 + (1.0 - micro) * 0.08).clamp(0.20, 0.62);
    (h, col, metallic, roughness)
}

/// Band 2: Hammered antique golden-bronze botanical filigree matched to `templeptz/ptz_grid01.gf`.
fn eval_golden_swirl(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let patina = fbm_periodic(lu, lv, 8, 4, 4, 389);
    let chased = fbm_periodic(lu, lv, 10, 14, 3, 431);
    let h_raw = hammer_cells(lu, lv, 18, 6, 467);
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 36, 16, 2, 509);

    let dc = (lv - 0.5) * 2.0;
    let abs_dc = dc.abs();
    let vine_round = (1.0 - (abs_dc * 0.94).powi(2)).max(0.0).sqrt();
    // Delicate chased double-flute along the golden vine ribbon
    let flute = (1.0 - smoothstep(0.0, 0.12, (abs_dc - 0.52).abs())) * 0.34;
    let edge_darken = smoothstep(0.76, 0.98, abs_dc);

    let h = 1.55 * vine_round - 0.32 * flute + 0.22 * hammer + 0.16 * chased + 0.08 * micro;

    // Rich, saturated antique hammered golden-bronze matching our Metal Gong standard
    // so cool temple sky IBL never washes the gilded vines into pale silver-green!
    let deep_bronze = [0.240, 0.110, 0.025];
    let antique_bronze = [0.640, 0.385, 0.095];
    let hammered_gold = [0.915, 0.625, 0.165];
    let bright_champagne = [1.000, 0.805, 0.295];

    let mut col = mix3(
        antique_bronze,
        hammered_gold,
        smoothstep(0.20, 0.84, vine_round * 0.65 + hammer * 0.35),
    );
    let crest = smoothstep(0.58, 0.98, vine_round) * (0.55 + 0.45 * patina);
    col = mix3(col, bright_champagne, crest * 0.74);
    col = mix3(col, deep_bronze, (flute * 0.76 + edge_darken * 0.68).min(0.86));

    let crevice = (flute * 0.68 + edge_darken * 0.62).min(1.0);
    // Keep metallic high enough for warm gold specular sheen (`F0 = warm gold`) while
    // retaining ~30-40% rich warm diffuse against `Flash_20`'s cyan hemisphere IBL.
    let metallic = (0.64 + crest * 0.14 - crevice * 0.28).clamp(0.32, 0.78);
    let roughness = (0.34 - crest * 0.10 + crevice * 0.28 + (1.0 - micro) * 0.07).clamp(0.22, 0.66);
    (h, col, metallic, roughness)
}

/// Band 3: 3 isotropic circular sculpted Art-Nouveau rosette / spiral medallion bosses
/// (Left = carved limestone rosette, Center = burnished bronze-on-iron cabochon,
/// Right = hammered antique gold spiral boss) with zero cross-zone bleed.
fn eval_rosette_boss(x: usize, y: usize, band_h: usize) -> (f32, [f32; 3], f32, f32) {
    let zone = if x < 170 { 0 } else if x < 341 { 1 } else { 2 };
    let cx_px = match zone {
        0 => 85.0f32,
        1 => 256.0f32,
        _ => 427.0f32,
    };
    let cy_px = band_h as f32 * 0.5;
    let rad_px = 47.0f32; // matches `UV_R = 0.092` (47.1 / 512) 1:1

    let dx = (x as f32 + 0.5 - cx_px) / rad_px;
    let dy = (y as f32 + 0.5 - cy_px) / rad_px;
    let r = dx.hypot(dy);
    let ang = dy.atan2(dx);

    let lu = ((x % 170) as f32 + 0.5) / 170.0;
    let lv = (y as f32 + 0.5) / band_h as f32;
    let grain = fbm_periodic(lu, lv, 8, 6, 3, 601 + zone as u32 * 41);
    let micro = fbm_periodic(lu, lv, 20, 14, 2, 653 + zone as u32 * 37);

    let r_c = (r * 0.90).min(1.0);
    let dome = (1.0 - r_c * r_c).max(0.0).sqrt();

    // Sculpted Art-Nouveau spiral/petal rosette relief baked into dome heightfield!
    let spiral_ridge = ((r * 10.5 - ang * 1.0).sin() * 0.5 + 0.5) * (1.0 - smoothstep(0.65, 0.95, r));
    let petal_ring = ((ang * 6.0).cos() * 0.5 + 0.5) * smoothstep(0.25, 0.55, r) * (1.0 - smoothstep(0.65, 0.92, r));
    let collar_ao = 1.0 - 0.60 * smoothstep(0.74, 1.02, r);

    let (relief, base_col, hi_col, dark_col, met_base, rgh_base) = match zone {
        0 => (
            // Carved limestone spiral rosette
            0.38 * spiral_ridge + 0.16 * petal_ring,
            [0.54, 0.48, 0.38],
            [0.84, 0.75, 0.56],
            [0.24, 0.22, 0.18],
            0.26f32,
            0.52f32,
        ),
        1 => (
            // Burnished bronze cabochon stud in wrought-iron collar
            0.18 * petal_ring + 0.22 * (1.0 - smoothstep(0.0, 0.42, r)),
            [0.68, 0.50, 0.30],
            [0.92, 0.76, 0.49],
            [0.12, 0.09, 0.07],
            0.86f32,
            0.26f32,
        ),
        _ => (
            // Hammered antique gold chased spiral medallion
            0.40 * spiral_ridge + 0.18 * petal_ring,
            [0.76, 0.50, 0.13],
            [1.00, 0.80, 0.29],
            [0.24, 0.11, 0.025],
            0.70f32,
            0.28f32,
        ),
    };

    let h = 2.25 * dome + relief + 0.12 * grain + 0.06 * micro - 0.24 * smoothstep(0.78, 0.98, r);
    let mut col = mix3(base_col, hi_col, smoothstep(0.25, 0.92, dome * 0.68 + relief * 0.65));
    col = mix3(col, dark_col, smoothstep(0.72, 0.98, r) * 0.72);
    for c in &mut col {
        *c = (*c * collar_ao).clamp(0.04, 0.96);
    }

    let grime = smoothstep(0.72, 0.98, r);
    let metallic = (met_base - grime * 0.34).clamp(0.10, 0.92);
    let roughness = (rgh_base + grime * 0.32 + (1.0 - micro) * 0.08).clamp(0.22, 0.82);
    (h, col, metallic, roughness)
}

/// Synthesizes the 512×512 pure-Rust 4-band PBR albedo and DirectX `-Y` Sobel
/// tangent-space normal + metallic + roughness atlas for 3D Teensie Temple filigree.
pub fn build_temple_filigree_pbr_textures() -> TempleFiligreePbrTextures {
    let size = TEMPLE_FILIGREE_ATLAS_SIZE as usize;
    let band_h = size / 4; // 128 px per band

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * band_h];
    let mut metals = vec![0.0f32; size * band_h];
    let mut roughs = vec![0.0f32; size * band_h];

    let pad = 6.0f32;
    let inner_h = band_h as f32 - 2.0 * pad;

    for band in 0..4usize {
        let y0 = band * band_h;
        let wrap_u = band < 3; // Bands 0, 1, 2 tile seamlessly along curve length U!

        for y in 0..band_h {
            let lv = ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0);
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = match band {
                    0 => eval_limestone_scroll(lu, lv),
                    1 => eval_wrought_iron_arch(lu, lv),
                    2 => eval_golden_swirl(lu, lv),
                    _ => eval_rosette_boss(x, y, band_h),
                };
                let li = y * size + x;
                heights[li] = h;
                metals[li] = met;
                roughs[li] = rgh;

                let gi = ((y0 + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive (`PbrCharacter` baked mode)
            }
        }

        // DirectX `-Y` Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`).
        let strength = match band {
            0 => 4.2, // carved honey-limestone flute relief
            1 => 4.4, // wrought-iron central spine & burnished bronze bevels
            2 => 4.5, // chased antique golden-bronze vine fluting
            _ => 4.6, // sculpted rosette & spiral cabochon domes
        };

        for y in 0..band_h {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(band_h - 1);
            for x in 0..size {
                let (xm, xp) = if wrap_u {
                    (if x == 0 { size - 1 } else { x - 1 }, if x + 1 == size { 0 } else { x + 1 })
                } else {
                    // Isolate Band 3's 3 medallion zones `[0..170)`, `[170..341)`, `[341..512)`
                    let (lo_x, hi_x) = if x < 170 {
                        (0, 169)
                    } else if x < 341 {
                        (170, 340)
                    } else {
                        (341, size - 1)
                    };
                    (if x <= lo_x { lo_x } else { x - 1 }, if x >= hi_x { hi_x } else { x + 1 })
                };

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

                let mut n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();
                let xy2 = n.x * n.x + n.y * n.y;
                if xy2 > 0.88 {
                    let s = (0.88 / xy2).sqrt();
                    let nx = n.x * s;
                    let ny = n.y * s;
                    n = Vec3::new(nx, ny, (1.0 - nx * nx - ny * ny).max(0.0).sqrt());
                }

                let li = y * size + x;
                let gi = ((y0 + y) * size + x) * 4;
                pbr[gi] = to_u8(n.x * 0.5 + 0.5);
                pbr[gi + 1] = to_u8(n.y * 0.5 + 0.5);
                pbr[gi + 2] = to_u8(metals[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    TempleFiligreePbrTextures {
        albedo_emissive: Image {
            width: TEMPLE_FILIGREE_ATLAS_SIZE,
            height: TEMPLE_FILIGREE_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: TEMPLE_FILIGREE_ATLAS_SIZE,
            height: TEMPLE_FILIGREE_ATLAS_SIZE,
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
            color: [0.95, 0.92, 0.86, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize().into(),
        }
    }

    fn build_panel(u_tiles: f32, v_tiles: f32, w: f32, h: f32) -> Vec<Vertex> {
        let p00 = Vec3::new(0.0, 0.0, 0.0);
        let p10 = Vec3::new(w, 0.0, 0.0);
        let p11 = Vec3::new(w, 0.0, h);
        let p01 = Vec3::new(0.0, 0.0, h);
        let n = Vec3::Y;
        vec![
            mk_vert(p00, [0.0, 0.0], n),
            mk_vert(p10, [u_tiles, 0.0], n),
            mk_vert(p11, [u_tiles, v_tiles], n),
            mk_vert(p00, [0.0, 0.0], n),
            mk_vert(p11, [u_tiles, v_tiles], n),
            mk_vert(p01, [0.0, v_tiles], n),
        ]
    }

    fn assert_valid_filigree_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32) {
        assert!(!mesh.is_empty(), "expected non-empty generated 3D filigree mesh");
        assert_eq!(mesh.len() % 3, 0, "vertex count must be a multiple of 3");
        let pad_v = Vec3::splat(pad);
        let mut flipped = 0usize;
        for v in mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite vertex position: {p:?}");
            assert!(n.is_finite(), "non-finite vertex normal: {n:?}");
            assert!(
                (n.length() - 1.0).abs() < 1e-3,
                "non-unit vertex normal len={}",
                n.length()
            );
            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
            assert!(
                (0.01..=0.99).contains(&v.uv0[1]),
                "atlas V coordinate escaped safe band margin: {:?}",
                v.uv0
            );
            assert!(
                p.cmpge(src_lo - pad_v).all() && p.cmple(src_hi + pad_v).all(),
                "vertex {p:?} escaped surface bounds ({src_lo:?}..{src_hi:?}) + {pad}"
            );
        }
        for tri in mesh.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate output triangle");
            let avg_n = (Vec3::from(tri[0].normal)
                + Vec3::from(tri[1].normal)
                + Vec3::from(tri[2].normal))
            .normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn texture_matcher_identifies_all_three_temple_filigrees_only() {
        assert_eq!(filigree_kind("templeptz/ptz_grid.gf"), Some(FiligreeKind::LimestoneScroll));
        assert_eq!(filigree_kind("TEMPLEPTZ\\PTZ_GRID.TGA"), Some(FiligreeKind::LimestoneScroll));
        assert_eq!(filigree_kind("textures/templeptz/ptz_grid.gf"), Some(FiligreeKind::LimestoneScroll));
        assert_eq!(filigree_kind("templeptz/ptzblue_grid.gf"), Some(FiligreeKind::WroughtIronArch));
        assert_eq!(filigree_kind("TEMPLEPTZ\\PTZBLUE_GRID.TGA"), Some(FiligreeKind::WroughtIronArch));
        assert_eq!(filigree_kind("templeptz/ptz_grid01.gf"), Some(FiligreeKind::GoldenSwirl));
        assert_eq!(filigree_kind("TEMPLEPTZ\\PTZ_GRID01.TGA"), Some(FiligreeKind::GoldenSwirl));
        assert!(is_temple_filigree_texture("templeptz/ptz_grid.gf"));
        assert!(is_temple_filigree_texture("templeptz/ptzblue_grid.gf"));
        assert!(is_temple_filigree_texture("templeptz/ptz_grid01.gf"));

        // Non-filigree grates, railings, trellises, and look-alikes must NOT match.
        assert!(!is_temple_filigree_texture("templeptz/ptz_grid02.gf"));
        assert!(!is_temple_filigree_texture("maraisbego/mar_grid1.gf"));
        assert!(!is_temple_filigree_texture("tower/tow_grid.gf"));
        assert!(!is_temple_filigree_texture("tower/tow_grid2.gf"));
        assert!(!is_temple_filigree_texture("factory/fac_railings.gf"));
        assert!(!is_temple_filigree_texture("other/ptz_grid.gf"));
    }

    #[test]
    fn limestone_scroll_mesh_is_valid_outward_wound_and_in_budget() {
        // Mirrors `flash_10 #01` (`2.0 × 1.0` UV tiles, `14.0 × 7.0` world units).
        let src = build_panel(2.0, 1.0, 14.0, 7.0);
        let (mesh, stats) = build_temple_filigree_mesh(&src, FiligreeKind::LimestoneScroll);
        assert_eq!(stats.input_triangles, 2);
        assert_eq!(stats.merged_faces, 1);
        assert!(stats.bosses >= 4, "expected sculpted limestone spiral bosses, got {}", stats.bosses);
        assert!(
            (1_000..=3_200).contains(&stats.output_triangles),
            "expected lean Hero limestone scroll panel, got {} tris",
            stats.output_triangles
        );
        assert_valid_filigree_mesh(&mesh, Vec3::ZERO, Vec3::new(14.0, 0.0, 7.0), 0.30);
    }

    #[test]
    fn wrought_iron_arch_menu20_wedge_is_valid_and_in_budget() {
        // Mirrors `menu_20` single-triangle rosette wedge (`uvArea ≈ 6.21`, `tile = 5.4u`).
        let n = Vec3::Y;
        let src = vec![
            mk_vert(Vec3::new(0.0, 0.0, 0.0), [0.0, 0.0], n),
            mk_vert(Vec3::new(18.0, 0.0, 0.0), [3.33, 0.0], n),
            mk_vert(Vec3::new(9.0, 0.0, 20.1), [1.66, 3.73], n),
        ];
        let (mesh, stats) = build_temple_filigree_mesh(&src, FiligreeKind::WroughtIronArch);
        assert_eq!(stats.input_triangles, 1);
        assert_eq!(stats.merged_faces, 1);
        assert!(
            (2_500..=7_500).contains(&stats.output_triangles),
            "expected smooth Medium wrought-iron menu_20 wedge, got {} tris",
            stats.output_triangles
        );
        assert_valid_filigree_mesh(&mesh, Vec3::ZERO, Vec3::new(18.0, 0.0, 20.1), 0.25);
    }

    #[test]
    fn golden_swirl_tall_column_and_mega_hall_stay_under_budget() {
        // Tall column (`flash_10 #05`, `1.5 × 6.0` = 9.0 tiles -> Medium LOD)
        let col_src = build_panel(1.5, 6.0, 4.8, 22.0);
        let (col_mesh, col_stats) = build_temple_filigree_mesh(&col_src, FiligreeKind::GoldenSwirl);
        assert!(
            (3_000..=9_500).contains(&col_stats.output_triangles),
            "expected smooth Medium golden swirl column, got {} tris",
            col_stats.output_triangles
        );
        assert_valid_filigree_mesh(&col_mesh, Vec3::ZERO, Vec3::new(4.8, 0.0, 22.0), 0.25);

        // Massive 26-tile hall (`flash_10 #06` -> Mega LOD strictly < 12,000 tris!)
        let hall_src = build_panel(6.5, 4.0, 20.0, 12.0);
        let (hall_mesh, hall_stats) = build_temple_filigree_mesh(&hall_src, FiligreeKind::GoldenSwirl);
        assert!(
            hall_stats.output_triangles < 12_000,
            "expected Mega-LOD 26-tile hall < 12,000 tris, got {}",
            hall_stats.output_triangles
        );
        assert_valid_filigree_mesh(&hall_mesh, Vec3::ZERO, Vec3::new(20.0, 0.0, 12.0), 0.25);
    }

    #[test]
    fn back_to_back_cards_are_deduplicated_and_solid_sill_preserved() {
        let mut src = build_panel(1.0, 1.0, 5.0, 5.0);
        // Add coincident reversed back-face card 3 cm away
        let off = Vec3::new(0.0, 0.03, 0.0);
        src.extend_from_slice(&[
            mk_vert(Vec3::new(0.0, 0.0, 0.0) + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(5.0, 0.0, 5.0) + off, [1.0, 1.0], -Vec3::Y),
            mk_vert(Vec3::new(5.0, 0.0, 0.0) + off, [1.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(0.0, 0.0, 0.0) + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(0.0, 0.0, 5.0) + off, [0.0, 1.0], -Vec3::Y),
            mk_vert(Vec3::new(5.0, 0.0, 5.0) + off, [1.0, 1.0], -Vec3::Y),
        ]);
        // Add a solid stone sill triangle (`flash_20` node 79 UV patch `[0.08..0.20, 0.65..0.82]`)
        src.extend_from_slice(&[
            mk_vert(Vec3::new(0.0, 0.0, -0.15), [0.08, 0.65], Vec3::Z),
            mk_vert(Vec3::new(5.0, 0.0, -0.15), [0.20, 0.66], Vec3::Z),
            mk_vert(Vec3::new(5.0, 0.2, -0.15), [0.19, 0.80], Vec3::Z),
        ]);

        let (mesh, stats) = build_temple_filigree_mesh(&src, FiligreeKind::LimestoneScroll);
        assert_eq!(stats.deduped_backfaces, 2);
        assert_eq!(stats.solid_trim_triangles, 1);
        assert_valid_filigree_mesh(&mesh, Vec3::new(0.0, 0.0, -0.15), Vec3::new(5.0, 0.2, 5.0), 0.30);
    }

    #[test]
    fn pbr_atlas_has_10_mips_zero_emissive_valid_normals_and_material_contrast() {
        let tex = build_temple_filigree_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, TEMPLE_FILIGREE_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, TEMPLE_FILIGREE_ATLAS_SIZE);
        let px_count = (TEMPLE_FILIGREE_ATLAS_SIZE * TEMPLE_FILIGREE_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10);
        assert_eq!(td1.mips.len(), 10);

        let mut tilted = 0usize;
        let mut high_metal = 0usize;
        let mut stone_low_metal = 0usize;
        let mut min_rough = 255u8;
        let mut max_rough = 0u8;

        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            assert_eq!(a[3], 0, "filigree albedo alpha (emissive mask) must be 0");
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            assert!(nx * nx + ny * ny < 0.95, "invalid tangent-space normal");
            if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                tilted += 1;
            }
            if p[2] > 150 {
                high_metal += 1;
            }
            if p[2] < 80 {
                stone_low_metal += 1;
            }
            min_rough = min_rough.min(p[3]);
            max_rough = max_rough.max(p[3]);
        }

        assert!(tilted > 60_000, "expected rich sculpted normal relief, got {tilted}");
        assert!(high_metal > 80_000, "expected metallic iron/gold bands, got {high_metal}");
        assert!(stone_low_metal > 40_000, "expected matte limestone band, got {stone_low_metal}");
        assert!(max_rough - min_rough >= 100, "expected strong roughness contrast: {min_rough}..{max_rough}");
    }
}
