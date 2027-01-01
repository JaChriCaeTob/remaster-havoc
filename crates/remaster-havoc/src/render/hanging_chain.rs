//! Procedural 3D interlocking forged metal hanging chain replacement for flat 2D
//! alpha-cutout chain ribbons across Rayman 3:
//! - `maraisbego/mar_chaine1.gf` (`Swamp_50`, `raz_map`, `Swamp_51` static dungeon
//!   chains, `Swamp_60` outhouse/bridge chains — `Swamp_51` & `crush` Razoff wrecking
//!   ball `SPO[6]` cards are owned separately by `razoff_ball.rs`): dark weathered
//!   forged wrought-iron chain links with oxidized rust crevices and worn bare-steel
//!   inner contact highlights.
//! - `tower/tow_chaine1.gf` (`Tower_20` 356u suspended track/bridge chains, 100%
//!   pixel-identical to `mar_chaine1.gf`): dark weathered forged iron links.
//! - `templeptz/ptz_chains.gf` (`Flash_30`, `flash_10` angled V-suspended platform
//!   chains): chunky hand-hammered Teensie temple copper-bronze chain links with
//!   subtle verdigris crevice patina.
//! - `knagrott/dead_chaine.gf` (antique Knaaren brass horizontal/angled `U`-axis
//!   chains; cleanly skips non-ribbon 0-alpha void boxes such as `Knaar_10 node=253`).
//!
//! Replaces flat 2D alpha-cutout chain strips in Modern + Updated Models mode while
//! keeping Classic 2003 (`F1`) and Original Models (`M`) geometry 100% untouched:
//! - **Exact Ribbon Topology Collapse & Centerline Extraction**: pairs ribbon quads
//!   along coplanar UV-continuous diagonals, chains multi-segment ribbons across UV
//!   reset seams (e.g. `Tower_20` `v = -127 -> +1`), preserves curved 9-segment
//!   catenary arches (`Swamp_51 node=25`) and sharp 90° beam wraps (`Swamp_60 node=191`),
//!   and collapses crossed-X perpendicular planes and back-to-back double cards by
//!   centerline polyline similarity without falsely merging neighboring chains whose
//!   AABBs touch.
//! - **Interlocking Alternating 0°/90° 3D Forged Stadium-Torus Links**: exact link
//!   pitch (`~0.71 × link_len`) so adjacent orthogonal links physically interlock with
//!   zero floating gaps and clean side clearance, parallel-transported smoothly along
//!   curved catenaries with subtle deterministic `±5°` hand-forged roll jitter.
//! - **Adaptive Lean LOD**: `8 × 4 = 64 tris/link` on hero chains, automatically
//!   stepping to `6 × 4 = 48 tris/link` on chains `> 60` links or multi-chain draws
//!   `> 120` links, and capping link counts smoothly (`<= 120` links/chain, `<= 8,000`
//!   tris/draw) by elongating straight link shanks so even 356m bridge chains stay
//!   ultra-lean and tightly bounded.
//! - **Pure-Rust 512×512 3-Band `OnceLock`-Cached PBR Atlas**: hammered wrought iron,
//!   Teensie copper-bronze, and antique Knaaren gold-brass with DirectX `-Y` Sobel
//!   hammer-peen normals, inner-contact metallic wear, crevice rust/verdigris, and
//!   non-emissive `albedo.a == 0` opaque `PbrCharacter` shading.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared procedural 3-band forged metal PBR atlas.
pub const HANGING_CHAIN_ATLAS_SIZE: u32 = 512;

const CHAIN_ALBEDO_TEX_PATH: &str = "procedural/hanging_chain_albedo.gf";
const CHAIN_PBR_TEX_PATH: &str = "procedural/hanging_chain_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `tower_grate.rs` & `rope_net.rs`).
const WELD_SCALE: f32 = 100.0;

/// Hero tessellation: `8` stadium loop segments × `4` tube sides = `64` tris/link.
const HERO_LOOP_SEGS: usize = 8;

/// Lean tessellation for ultra-long or large multi-chain draws: `6 × 4 = 48` tris/link.
const LEAN_LOOP_SEGS: usize = 6;

/// Smooth-shaded 4-sided tube cross-section (zero UV seam via ping-pong `V` mapping).
const TUBE_SIDES: usize = 4;

const HERO_TRIS_PER_LINK: usize = HERO_LOOP_SEGS * TUBE_SIDES * 2;
const LEAN_TRIS_PER_LINK: usize = LEAN_LOOP_SEGS * TUBE_SIDES * 2;

/// Single-chain link threshold above which a draw switches to lean `6 × 4` links.
const HERO_CHAIN_LINK_LIMIT: usize = 60;

/// Total-draw link threshold above which a draw switches to lean `6 × 4` links.
const HERO_DRAW_LINK_LIMIT: usize = 120;

/// Maximum links emitted on any single ultra-long chain before gentle pitch elongation.
const MAX_CHAIN_LINKS: usize = 120;

/// Hard per-draw triangle ceiling across all chains in one static draw (`<= 8,000` tris).
const MAX_DRAW_TRIS: usize = 8_000;
const MAX_DRAW_LINKS: usize = MAX_DRAW_TRIS / LEAN_TRIS_PER_LINK;

/// Material & UV-orientation family of a 3D forged hanging chain texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChainKind {
    /// `maraisbego/mar_chaine1.gf` & `tower/tow_chaine1.gf` (`64×128`, `V`-axis):
    /// dark weathered forged wrought iron with oxidized rust crevices and worn steel wear.
    ForgedIron,
    /// `templeptz/ptz_chains.gf` (`64×64`, `V`-axis):
    /// chunky hand-hammered Teensie temple copper-bronze with subtle verdigris patina.
    TeensieCopper,
    /// `knagrott/dead_chaine.gf` (`128×128`, `U`-axis, opaque band `v ∈ [0.07..0.42]`):
    /// antique hammered Knaaren gold-brass chain links.
    KnaarenBrass,
}

#[derive(Clone, Copy)]
struct ChainSpec {
    /// Whether chain length runs along UV `U` (`true` for `dead_chaine.gf`) vs `V` (`false`).
    u_is_length: bool,
    /// Fraction of the texture's cross-axis width occupied by opaque chain metal.
    opaque_width_frac: f32,
    /// Cross-axis UV coordinate of the chain's centerline inside a `[0..1]` tile.
    opaque_across_center: f32,
    /// Forged rod radius as a fraction of link outer width `W`.
    wire_r_ratio: f32,
    /// Straight shank half-length as a fraction of link outer width `W`.
    straight_half_ratio: f32,
    /// Bleed-safe `[v_lo, v_hi]` UV range inside the 512×512 3-band atlas.
    atlas_v_band: [f32; 2],
}

impl ChainKind {
    #[inline]
    fn spec(self) -> ChainSpec {
        match self {
            // `mar_chaine1.gf` / `tow_chaine1.gf`: 46/64 opaque width centered at u = 0.50.
            // `wire_r = 0.130*W`, `bend_r = 0.370*W`, `straight_half = 0.380*W`:
            // `link_len = 1.76*W`, `inner_len = 1.24*W`, `pitch = 1.253*W` (`~0.712 * link_len`).
            Self::ForgedIron => ChainSpec {
                u_is_length: false,
                opaque_width_frac: 0.72,
                opaque_across_center: 0.50,
                wire_r_ratio: 0.130,
                straight_half_ratio: 0.380,
                atlas_v_band: [14.0 / 512.0, 156.0 / 512.0],
            },
            // `ptz_chains.gf`: 62/64 opaque width centered at u = 0.50, stout blocky links.
            // `wire_r = 0.145*W`, `bend_r = 0.355*W`, `straight_half = 0.340*W`:
            // `link_len = 1.68*W`, `inner_len = 1.10*W`, `pitch = 1.115*W` (`~0.664 * link_len`).
            Self::TeensieCopper => ChainSpec {
                u_is_length: false,
                opaque_width_frac: 0.90,
                opaque_across_center: 0.50,
                wire_r_ratio: 0.145,
                straight_half_ratio: 0.340,
                atlas_v_band: [184.0 / 512.0, 327.0 / 512.0],
            },
            // `dead_chaine.gf`: horizontal U-axis chain occupying y = 9..54 of 128
            // (`opaque_width_frac = 46/128 = 0.36`, centered at `v = 31.5/128 = 0.246`).
            // `wire_r = 0.125*W`, `bend_r = 0.375*W`, `straight_half = 0.420*W`:
            // `link_len = 1.84*W`, `inner_len = 1.34*W`, `pitch = 1.353*W` (`~0.735 * link_len`).
            Self::KnaarenBrass => ChainSpec {
                u_is_length: true,
                opaque_width_frac: 0.36,
                opaque_across_center: 0.246,
                wire_r_ratio: 0.125,
                straight_half_ratio: 0.420,
                atlas_v_band: [355.0 / 512.0, 498.0 / 512.0],
            },
        }
    }
}

/// Identifies whether `path` is one of the 4 supported static 2D hanging-chain
/// textures and returns its [`ChainKind`].
///
/// Matches (`.gf` or `.tga`, case-insensitive, forward or back slashes):
/// - `maraisbego/mar_chaine1.gf` -> [`ChainKind::ForgedIron`]
/// - `tower/tow_chaine1.gf` -> [`ChainKind::ForgedIron`]
/// - `templeptz/ptz_chains.gf` -> [`ChainKind::TeensieCopper`]
/// - `knagrott/dead_chaine.gf` -> [`ChainKind::KnaarenBrass`]
///
/// Deliberately rejects character grapple chains (`charact/chain_grapin.gf`),
/// Knaaren chained-wall tiles (`knagrott/dead_chaine_2.gf`), VFX strips
/// (`sfx/ray_chain.gf`), forged grates, rope nets, and hanging chain lanterns.
pub fn chain_kind(path: &str) -> Option<ChainKind> {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    if has_tail("maraisbego", "mar_chaine1.gf")
        || has_tail("maraisbego", "mar_chaine1.tga")
        || has_tail("tower", "tow_chaine1.gf")
        || has_tail("tower", "tow_chaine1.tga")
    {
        return Some(ChainKind::ForgedIron);
    }
    if has_tail("templeptz", "ptz_chains.gf") || has_tail("templeptz", "ptz_chains.tga") {
        return Some(ChainKind::TeensieCopper);
    }
    if has_tail("knagrott", "dead_chaine.gf") || has_tail("knagrott", "dead_chaine.tga") {
        return Some(ChainKind::KnaarenBrass);
    }
    None
}

/// Diagnostics and triangle-budget metrics produced by [`build_hanging_chain_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HangingChainStats {
    pub input_triangles: usize,
    pub ribbon_quads: usize,
    pub extracted_ribbons: usize,
    pub merged_chains: usize,
    pub total_links: usize,
    pub used_lean_lod: bool,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 3-band forged metal PBR atlas:
/// - `albedo_emissive`: `RGB = forged metal albedo`, `A = 0` (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic`, `A = roughness`
#[derive(Clone)]
pub struct HangingChainPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedHangingChainTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_hanging_chain_textures() -> &'static BakedHangingChainTextures {
    static CACHE: OnceLock<BakedHangingChainTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_hanging_chain_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("hanging chain procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("hanging chain procedural normal/metallic/roughness atlas");
        BakedHangingChainTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-synthesizes and caches the 512×512 3-band forged chain PBR atlas on a
/// background prewarm thread so level entry incurs zero hitch.
pub fn prewarm() {
    let _ = baked_hanging_chain_textures();
}

/// Registers (or reuses) the shared 512×512 3-band PBR material slot for 3D
/// forged hanging chains in `scene`, sharing the two GPU textures across all
/// sectors and all three metal bands while honoring each draw's `sector_fog`.
pub(super) fn get_or_register_hanging_chain_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == CHAIN_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == CHAIN_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_hanging_chain_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: CHAIN_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: HANGING_CHAIN_ATLAS_SIZE,
                height: HANGING_CHAIN_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == CHAIN_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_hanging_chain_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: CHAIN_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: HANGING_CHAIN_ATLAS_SIZE,
                height: HANGING_CHAIN_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    // Seamless repeat along U (around every link loop), strictly clamped along V (3 bands).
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
        // (full 100% normal map strength, metallic/roughness from `tex1.ba`, `albedo.a == 0` = zero emissive).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.5,
            normal_strength: 1.30,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates interlocking 3D forged metal chains for the static ribbon draw
/// `range`, appends the new vertices to `scene.vertices`, registers (or reuses)
/// the shared 512×512 3-band PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[range]` 100% untouched so Classic 2003 (`F1`) and
/// Original Models (`M`) render the original 2D alpha-cutout chains cleanly.
pub(super) fn append_hanging_chain_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    kind: ChainKind,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_hanging_chain_mesh(&scene.vertices[start..end], kind);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_hanging_chain_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Ribbon Quad Pairing, Centerline Extraction & Crossed-X Collapse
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
fn split_uv(uv: Vec2, spec: ChainSpec) -> (f32, f32) {
    if spec.u_is_length { (uv.x, uv.y) } else { (uv.y, uv.x) }
}

#[inline]
fn lerp_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    [
        (a[0] + (b[0] - a[0]) * k).clamp(0.42, 1.25),
        (a[1] + (b[1] - a[1]) * k).clamp(0.42, 1.25),
        (a[2] + (b[2] - a[2]) * k).clamp(0.42, 1.25),
        1.0,
    ]
}

#[derive(Clone, Copy)]
struct InputTri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    color: [[f32; 4]; 3],
    fn_unit: Vec3,
    keys: [VertKey; 3],
    along: [f32; 3],
    across: [f32; 3],
    along_lo: f32,
    along_hi: f32,
    across_lo: f32,
    across_hi: f32,
}

#[derive(Clone, Copy)]
struct QuadCorner {
    p: Vec3,
    along: f32,
    across: f32,
    color: [f32; 4],
    key: VertKey,
}

#[derive(Clone, Copy)]
struct RibbonQuad {
    ek0: EdgeKey,
    ek1: EdgeKey,
    c0: Vec3,
    c1: Vec3,
    w0: f32,
    w1: f32,
    col0: [f32; 4],
    col1: [f32; 4],
    seg_len: f32,
    normal: Vec3,
}

struct RibbonChain {
    pts: Vec<Vec3>,
    widths: Vec<f32>,
    colors: Vec<[f32; 4]>,
    plane_hint: Vec3,
    total_len: f32,
    avg_width: f32,
}

impl RibbonChain {
    /// Evaluates position, color, and physical width at normalized arc fraction `t ∈ [0, 1]`.
    fn sample_at_frac(&self, t: f32) -> (Vec3, [f32; 4], f32) {
        if self.pts.len() <= 1 || self.total_len <= 1e-6 {
            return (self.pts[0], self.colors[0], self.widths[0]);
        }
        let target = t.clamp(0.0, 1.0) * self.total_len;
        let mut acc = 0.0f32;
        for i in 0..self.pts.len() - 1 {
            let sl = (self.pts[i + 1] - self.pts[i]).length();
            if acc + sl >= target || i + 2 == self.pts.len() {
                let lt = if sl > 1e-6 { ((target - acc) / sl).clamp(0.0, 1.0) } else { 0.0 };
                let p = self.pts[i].lerp(self.pts[i + 1], lt);
                let c = lerp_color(self.colors[i], self.colors[i + 1], lt);
                let w = self.widths[i] + (self.widths[i + 1] - self.widths[i]) * lt;
                return (p, c, w);
            }
            acc += sl;
        }
        let last = self.pts.len() - 1;
        (self.pts[last], self.colors[last], self.widths[last])
    }
}

struct MergedChain {
    pts: Vec<Vec3>,
    cum_lens: Vec<f32>,
    /// Per-vertex Hermite tangents (`None` at sharp corners >= ~53° so beam wraps stay crisp).
    smooth_tangents: Vec<Option<Vec3>>,
    colors: Vec<[f32; 4]>,
    plane_hint: Vec3,
    total_len: f32,
    avg_width: f32,
}

impl MergedChain {
    fn from_samples(pts: Vec<Vec3>, colors: Vec<[f32; 4]>, avg_width: f32, plane_hint: Vec3) -> Self {
        let n = pts.len();
        let mut cum_lens = Vec::with_capacity(n);
        cum_lens.push(0.0);
        let mut total_len = 0.0f32;
        for i in 0..n.saturating_sub(1) {
            total_len += (pts[i + 1] - pts[i]).length();
            cum_lens.push(total_len);
        }

        // Compute smooth C1 tangents along gentle catenary curves (`cos(angle) > 0.60`),
        // leaving sharp corners (e.g. `Swamp_60` 73° beam wraps) piecewise-linear with zero bulge.
        let mut smooth_tangents = vec![None; n];
        if n >= 3 {
            let seg_dirs: Vec<Vec3> = (0..n - 1)
                .map(|i| (pts[i + 1] - pts[i]).normalize_or(Vec3::Z))
                .collect();
            for k in 1..n - 1 {
                if seg_dirs[k - 1].dot(seg_dirs[k]) > 0.60 {
                    smooth_tangents[k] = Some((seg_dirs[k - 1] + seg_dirs[k]).normalize_or(seg_dirs[k]));
                }
            }
            if smooth_tangents[1].is_some() {
                smooth_tangents[0] = Some(seg_dirs[0]);
            }
            if smooth_tangents[n - 2].is_some() {
                smooth_tangents[n - 1] = Some(seg_dirs[n - 2]);
            }
        }

        Self { pts, cum_lens, smooth_tangents, colors, plane_hint, total_len, avg_width }
    }

    /// Evaluates world position, unit tangent, and interpolated lighting color at arc distance `s`.
    fn eval(&self, s: f32) -> (Vec3, Vec3, [f32; 4]) {
        let n = self.pts.len();
        if n <= 1 || self.total_len <= 1e-6 {
            return (self.pts[0], Vec3::Z, self.colors[0]);
        }
        let s_clamped = s.clamp(0.0, self.total_len);
        let mut seg = n - 2;
        for i in 0..n - 1 {
            if s_clamped <= self.cum_lens[i + 1] {
                seg = i;
                break;
            }
        }
        let s0 = self.cum_lens[seg];
        let s1 = self.cum_lens[seg + 1];
        let h = (s1 - s0).max(1e-6);
        let u = ((s_clamped - s0) / h).clamp(0.0, 1.0);
        let p0 = self.pts[seg];
        let p1 = self.pts[seg + 1];
        let chord_dir = (p1 - p0).normalize_or(Vec3::Z);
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
            let tan = deriv.normalize_or(chord_dir);
            (pos, tan, col)
        } else {
            (p0.lerp(p1, u), chord_dir, col)
        }
    }
}

/// Checks whether `v_range = [v_lo, v_hi]` overlaps `dead_chaine.gf`'s opaque
/// horizontal chain band (`v ∈ [0.05..0.48]` modulo 1), cleanly rejecting dead
/// 0-alpha placeholder boxes such as `Knaar_10 node=253` (`v ∈ [0.63..1.00]`).
fn overlaps_dead_chaine_opaque_band(v_lo: f32, v_hi: f32) -> bool {
    if v_hi - v_lo >= 0.85 {
        return true;
    }
    let base = v_lo.floor();
    for step in 0..=1 {
        let k = base + step as f32;
        if v_lo.max(k + 0.05) <= v_hi.min(k + 0.48) {
            return true;
        }
    }
    false
}

fn cross_center_and_width(a: QuadCorner, b: QuadCorner, kind: ChainKind, spec: ChainSpec) -> (Vec3, f32, [f32; 4]) {
    let ac_delta = b.across - a.across;
    let ac_span = ac_delta.abs();
    let t = if matches!(kind, ChainKind::KnaarenBrass) && ac_span > 1e-5 {
        let tile = ((a.across + b.across) * 0.5).floor();
        let target_v = tile + spec.opaque_across_center;
        ((target_v - a.across) / ac_delta).clamp(0.10, 0.90)
    } else {
        0.5
    };
    let raw_w = (b.p - a.p).length();
    let phys_w = if matches!(kind, ChainKind::KnaarenBrass) {
        let frac = (spec.opaque_width_frac / ac_span.max(spec.opaque_width_frac)).min(0.95);
        raw_w * frac
    } else {
        raw_w * spec.opaque_width_frac
    };
    (a.p.lerp(b.p, t), phys_w, lerp_color(a.color, b.color, t))
}

fn extract_ribbon_quads(tris: &[InputTri], kind: ChainKind, spec: ChainSpec) -> Vec<RibbonQuad> {
    let mut edge_to_tris: HashMap<EdgeKey, Vec<(usize, usize)>> = HashMap::with_capacity(tris.len() * 2);
    for (ti, t) in tris.iter().enumerate() {
        for ei in 0..3 {
            let ka = t.keys[ei];
            let kb = t.keys[(ei + 1) % 3];
            if ka != kb {
                edge_to_tris.entry(ekey(ka, kb)).or_default().push((ti, ei));
            }
        }
    }

    let mut paired = vec![false; tris.len()];
    let mut raw_quads: Vec<RibbonQuad> = Vec::with_capacity(tris.len() / 2);

    for (ti, ta) in tris.iter().enumerate() {
        if paired[ti] {
            continue;
        }
        let mut best: Option<(f32, usize, usize, usize, usize, usize)> = None;
        for ea in 0..3 {
            let ka = ta.keys[ea];
            let kb = ta.keys[(ea + 1) % 3];
            let Some(inc) = edge_to_tris.get(&ekey(ka, kb)) else { continue };
            for &(tj, eb) in inc {
                if tj <= ti || paired[tj] {
                    continue;
                }
                let tb = &tris[tj];
                if ta.fn_unit.dot(tb.fn_unit) < 0.90 {
                    continue;
                }
                let a0 = ea;
                let a1 = (ea + 1) % 3;
                let a_opp = (ea + 2) % 3;
                let b0 = eb;
                let b1 = (eb + 1) % 3;
                let b_opp = (eb + 2) % 3;
                let (bm0, bm1) = if tb.keys[b0] == ka && tb.keys[b1] == kb {
                    (b0, b1)
                } else if tb.keys[b1] == ka && tb.keys[b0] == kb {
                    (b1, b0)
                } else {
                    continue;
                };
                // Shared quad diagonal must have continuous UVs (blocks merging across UV reset seams!).
                if (ta.uv[a0] - tb.uv[bm0]).length_squared() > 1e-2
                    || (ta.uv[a1] - tb.uv[bm1]).length_squared() > 1e-2
                {
                    continue;
                }
                let tri_ac_span = (ta.across_hi - ta.across_lo).max(tb.across_hi - tb.across_lo);
                let tri_al_span = (ta.along_hi - ta.along_lo).max(tb.along_hi - tb.along_lo);
                if tri_ac_span < 0.05 || tri_al_span < 0.05 {
                    continue;
                }
                // True diagonal spans BOTH across-width and along-length, and both triangles cover
                // the same along-length interval (cleanly rejecting cross-edges between coplanar quads!).
                let e_dac = (ta.across[a0] - ta.across[a1]).abs();
                let e_dal = (ta.along[a0] - ta.along[a1]).abs();
                if e_dac < 0.45 * tri_ac_span || e_dal < 0.45 * tri_al_span {
                    continue;
                }
                let overlap_al = ta.along_hi.min(tb.along_hi) - ta.along_lo.max(tb.along_lo);
                if overlap_al < 0.50 * tri_al_span {
                    continue;
                }
                let opp_dac = (ta.across[a_opp] - tb.across[b_opp]).abs();
                if opp_dac < 0.45 * tri_ac_span {
                    continue;
                }
                let score = (e_dac / tri_ac_span) + (e_dal / tri_al_span) + ta.fn_unit.dot(tb.fn_unit);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, tj, a0, a1, a_opp, b_opp));
                }
            }
        }

        if let Some((_, tj, a0, a1, a_opp, b_opp)) = best {
            let tb = &tris[tj];
            paired[ti] = true;
            paired[tj] = true;

            let mut corners = [
                QuadCorner { p: ta.p[a0], along: ta.along[a0], across: ta.across[a0], color: ta.color[a0], key: ta.keys[a0] },
                QuadCorner { p: ta.p[a1], along: ta.along[a1], across: ta.across[a1], color: ta.color[a1], key: ta.keys[a1] },
                QuadCorner { p: ta.p[a_opp], along: ta.along[a_opp], across: ta.across[a_opp], color: ta.color[a_opp], key: ta.keys[a_opp] },
                QuadCorner { p: tb.p[b_opp], along: tb.along[b_opp], across: tb.across[b_opp], color: tb.color[b_opp], key: tb.keys[b_opp] },
            ];
            corners.sort_by(|x, y| x.across.total_cmp(&y.across));
            let (lo0, lo1) = if corners[0].along <= corners[1].along {
                (corners[0], corners[1])
            } else {
                (corners[1], corners[0])
            };
            let (hi0, hi1) = if corners[2].along <= corners[3].along {
                (corners[2], corners[3])
            } else {
                (corners[3], corners[2])
            };

            let (c0, w0, col0) = cross_center_and_width(lo0, hi0, kind, spec);
            let (c1, w1, col1) = cross_center_and_width(lo1, hi1, kind, spec);
            let seg_len = (c1 - c0).length();
            if seg_len < 0.05 {
                continue;
            }
            let ek0 = ekey(lo0.key, hi0.key);
            let ek1 = ekey(lo1.key, hi1.key);
            let normal = (ta.fn_unit + tb.fn_unit).normalize_or(ta.fn_unit);
            raw_quads.push(RibbonQuad { ek0, ek1, c0, c1, w0, w1, col0, col1, seg_len, normal });
        }
    }

    // Collapse welded back-to-back double-sided quads sharing identical cross-edge endpoints.
    let mut seen: HashSet<(EdgeKey, EdgeKey)> = HashSet::with_capacity(raw_quads.len());
    let mut deduped = Vec::with_capacity(raw_quads.len());
    for q in raw_quads {
        let qk = if q.ek0 < q.ek1 { (q.ek0, q.ek1) } else { (q.ek1, q.ek0) };
        if seen.insert(qk) {
            deduped.push(q);
        }
    }
    deduped
}

fn chain_quads_into_ribbons(quads: &[RibbonQuad]) -> Vec<RibbonChain> {
    if quads.is_empty() {
        return Vec::new();
    }
    let mut node_quads: HashMap<EdgeKey, Vec<usize>> = HashMap::with_capacity(quads.len() * 2);
    for (qi, q) in quads.iter().enumerate() {
        node_quads.entry(q.ek0).or_default().push(qi);
        node_quads.entry(q.ek1).or_default().push(qi);
    }

    let mut used = vec![false; quads.len()];
    let mut ribbons = Vec::new();

    let walk = |start_ek: EdgeKey, start_qi: usize, used: &mut [bool], ribbons: &mut Vec<RibbonChain>| {
        let mut pts = Vec::with_capacity(4);
        let mut widths = Vec::with_capacity(4);
        let mut colors = Vec::with_capacity(4);
        let mut total_len = 0.0f32;

        let q0 = quads[start_qi];
        used[start_qi] = true;
        let (mut cur_ek, plane_hint) = if q0.ek0 == start_ek {
            pts.push(q0.c0);
            widths.push(q0.w0);
            colors.push(q0.col0);
            pts.push(q0.c1);
            widths.push(q0.w1);
            colors.push(q0.col1);
            (q0.ek1, q0.normal)
        } else {
            pts.push(q0.c1);
            widths.push(q0.w1);
            colors.push(q0.col1);
            pts.push(q0.c0);
            widths.push(q0.w0);
            colors.push(q0.col0);
            (q0.ek0, q0.normal)
        };
        total_len += q0.seg_len;

        loop {
            let Some(inc) = node_quads.get(&cur_ek) else { break };
            let prev_dir = (pts[pts.len() - 1] - pts[pts.len() - 2]).normalize_or(Vec3::Z);
            let mut best_qi: Option<(f32, usize)> = None;
            for &qi in inc {
                if used[qi] {
                    continue;
                }
                let qq = quads[qi];
                let next_c = if qq.ek0 == cur_ek { qq.c1 } else { qq.c0 };
                let dir = (next_c - pts[pts.len() - 1]).normalize_or(Vec3::Z);
                let dot = prev_dir.dot(dir);
                if best_qi.is_none_or(|b| dot > b.0) {
                    best_qi = Some((dot, qi));
                }
            }
            let Some((_, qi)) = best_qi else { break };
            let qq = quads[qi];
            used[qi] = true;
            if qq.ek0 == cur_ek {
                pts.push(qq.c1);
                widths.push(qq.w1);
                colors.push(qq.col1);
                cur_ek = qq.ek1;
            } else {
                pts.push(qq.c0);
                widths.push(qq.w0);
                colors.push(qq.col0);
                cur_ek = qq.ek0;
            }
            total_len += qq.seg_len;
        }

        let avg_width = widths.iter().copied().sum::<f32>() / widths.len().max(1) as f32;
        ribbons.push(RibbonChain { pts, widths, colors, plane_hint, total_len, avg_width });
    };

    // Walk open chains deterministically by scanning quad endpoints with degree == 1 first.
    for (qi, q) in quads.iter().enumerate() {
        if used[qi] {
            continue;
        }
        if node_quads.get(&q.ek0).is_some_and(|v| v.len() == 1) {
            walk(q.ek0, qi, &mut used, &mut ribbons);
        } else if node_quads.get(&q.ek1).is_some_and(|v| v.len() == 1) {
            walk(q.ek1, qi, &mut used, &mut ribbons);
        }
    }
    // Any remaining closed loops or multi-branch junctions.
    for (qi, q) in quads.iter().enumerate() {
        if !used[qi] {
            walk(q.ek0, qi, &mut used, &mut ribbons);
        }
    }

    ribbons
}

fn collapse_crossed_ribbons(ribbons: &[RibbonChain]) -> Vec<MergedChain> {
    let mut used = vec![false; ribbons.len()];
    let mut merged = Vec::with_capacity(ribbons.len());

    for (i, ra) in ribbons.iter().enumerate() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let samples_a: [Vec3; 5] = [
            ra.sample_at_frac(0.00).0,
            ra.sample_at_frac(0.25).0,
            ra.sample_at_frac(0.50).0,
            ra.sample_at_frac(0.75).0,
            ra.sample_at_frac(1.00).0,
        ];

        // Store `(ribbon_idx, reversed)` for every coinciding crossed-X / back-to-back partner.
        let mut members: Vec<(usize, bool)> = vec![(i, false)];
        for (j, rb) in ribbons.iter().enumerate().skip(i + 1) {
            if used[j] {
                continue;
            }
            if (ra.total_len - rb.total_len).abs() > 0.12 * ra.total_len.max(rb.total_len) + 0.25 {
                continue;
            }
            let samples_b: [Vec3; 5] = [
                rb.sample_at_frac(0.00).0,
                rb.sample_at_frac(0.25).0,
                rb.sample_at_frac(0.50).0,
                rb.sample_at_frac(0.75).0,
                rb.sample_at_frac(1.00).0,
            ];
            let mut d_fwd = 0.0f32;
            let mut d_rev = 0.0f32;
            for k in 0..5 {
                d_fwd = d_fwd.max((samples_a[k] - samples_b[k]).length());
                d_rev = d_rev.max((samples_a[k] - samples_b[4 - k]).length());
            }
            let tol = (0.65 * ra.avg_width.max(rb.avg_width)).clamp(0.15, 0.85);
            if d_fwd.min(d_rev) <= tol {
                used[j] = true;
                members.push((j, d_rev < d_fwd));
            }
        }

        // Pick the ribbon with the highest vertex resolution as the station template,
        // averaging every aligned partner's positions, colors, and widths cleanly.
        let &(rep_idx, rep_rev) = members
            .iter()
            .max_by_key(|&&(idx, _)| ribbons[idx].pts.len())
            .unwrap();
        let rep = &ribbons[rep_idx];
        let m_count = rep.pts.len();
        let mut rep_cum = Vec::with_capacity(m_count);
        rep_cum.push(0.0f32);
        for k in 0..m_count.saturating_sub(1) {
            let next = rep_cum[k] + (rep.pts[k + 1] - rep.pts[k]).length();
            rep_cum.push(next);
        }
        let inv_tot = 1.0 / rep.total_len.max(1e-6);
        let inv_m = 1.0 / members.len() as f32;

        let mut avg_pts = Vec::with_capacity(m_count);
        let mut avg_cols = Vec::with_capacity(m_count);
        let mut w_sum = 0.0f32;
        for &cum in &rep_cum {
            let raw_t = (cum * inv_tot).clamp(0.0, 1.0);
            let canonical_t = if rep_rev { 1.0 - raw_t } else { raw_t };
            let mut p_acc = Vec3::ZERO;
            let mut c_acc = [0.0f32; 3];
            for &(idx, is_rev) in &members {
                let sample_t = if is_rev { 1.0 - canonical_t } else { canonical_t };
                let (sp, sc, sw) = ribbons[idx].sample_at_frac(sample_t);
                p_acc += sp;
                c_acc[0] += sc[0];
                c_acc[1] += sc[1];
                c_acc[2] += sc[2];
                w_sum += sw;
            }
            avg_pts.push(p_acc * inv_m);
            avg_cols.push([
                (c_acc[0] * inv_m).clamp(0.42, 1.25),
                (c_acc[1] * inv_m).clamp(0.42, 1.25),
                (c_acc[2] * inv_m).clamp(0.42, 1.25),
                1.0,
            ]);
        }
        let avg_width = w_sum / (m_count * members.len()).max(1) as f32;
        merged.push(MergedChain::from_samples(avg_pts, avg_cols, avg_width, rep.plane_hint));
    }

    merged
}

// =============================================================================
// Winding-Safe 3D Interlocking Stadium-Torus Link Emission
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
fn link_hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

/// Emits one watertight smooth-shaded 3D forged stadium-torus chain link centered
/// at `center` in the orthonormal link frame `(plane_u, plane_v, plane_n)` where
/// `plane_v` points along the chain tangent and `plane_u` lies in the link plane.
#[allow(clippy::too_many_arguments)]
fn emit_stadium_link(
    out: &mut Vec<Vertex>,
    center: Vec3,
    plane_u: Vec3,
    plane_v: Vec3,
    plane_n: Vec3,
    bend_r: f32,
    straight_half: f32,
    wire_r: f32,
    loop_segs: usize,
    u_phase: f32,
    v_band: [f32; 2],
    base_color: [f32; 4],
) {
    // Build exact symmetrical stadium perimeter points `(local_u, local_v)` + outward
    // in-plane normals `(out_u, out_v)` with exact top & bottom interlocking apexes.
    let mut ring_pos = [Vec3::ZERO; HERO_LOOP_SEGS];
    let mut ring_out = [Vec3::X; HERO_LOOP_SEGS];
    let apex = straight_half + bend_r;

    if loop_segs == HERO_LOOP_SEGS {
        let sh_u = 0.80 * bend_r;
        let sh_v = straight_half + 0.60 * bend_r;
        let pts_2d: [(f32, f32, f32, f32); 8] = [
            (bend_r, 0.0, 1.0, 0.0),
            (sh_u, sh_v, 0.80, 0.60),
            (0.0, apex, 0.0, 1.0),
            (-sh_u, sh_v, -0.80, 0.60),
            (-bend_r, 0.0, -1.0, 0.0),
            (-sh_u, -sh_v, -0.80, -0.60),
            (0.0, -apex, 0.0, -1.0),
            (sh_u, -sh_v, 0.80, -0.60),
        ];
        for (k, &(lu, lv, ou, ov)) in pts_2d.iter().enumerate() {
            ring_pos[k] = center + plane_u * lu + plane_v * lv;
            ring_out[k] = (plane_u * ou + plane_v * ov).normalize_or(plane_u);
        }
    } else {
        // Lean 6-segment stadium with parallel straight sides + exact top/bottom apexes!
        let sh_v = straight_half * 0.72 + bend_r * 0.16;
        let pts_2d: [(f32, f32, f32, f32); 6] = [
            (bend_r, -sh_v, 0.94, -0.34),
            (bend_r, sh_v, 0.94, 0.34),
            (0.0, apex, 0.0, 1.0),
            (-bend_r, sh_v, -0.94, 0.34),
            (-bend_r, -sh_v, -0.94, -0.34),
            (0.0, -apex, 0.0, -1.0),
        ];
        for (k, &(lu, lv, ou, ov)) in pts_2d.iter().enumerate() {
            ring_pos[k] = center + plane_u * lu + plane_v * lv;
            ring_out[k] = (plane_u * ou + plane_v * ov).normalize_or(plane_u);
        }
    }

    // Ping-pong tube cross-section `V` mapping across `[v_lo, v_hi]`:
    //   s = 0 (+out, outer forged edge)  -> v_lo (dark forge scale / crevice patina)
    //   s = 1 (+plane_n, front flank)    -> v_mid (hammered forged metal body)
    //   s = 2 (-out, inner contact wear) -> v_hi (burnished bare metallic contact wear!)
    //   s = 3 (-plane_n, back flank)     -> v_mid (hammered forged metal body)
    let v_mid = 0.5 * (v_band[0] + v_band[1]);
    let tube_v = [v_band[0], v_mid, v_band[1], v_mid];
    let tube_shade = [0.92f32, 1.00, 1.06, 1.00];
    let tube_angles = [0.0f32, FRAC_PI_2, std::f32::consts::PI, 3.0 * FRAC_PI_2];
    let inv_segs = 1.0 / loop_segs as f32;

    for i in 0..loop_segs {
        let j = (i + 1) % loop_segs;
        let c0 = ring_pos[i];
        let c1 = ring_pos[j];
        let out0 = ring_out[i];
        let out1 = ring_out[j];
        // Continuous `repeat_u: true` wrap around link circumference (`0..2` repeats per link).
        let u0 = u_phase + (i as f32 * inv_segs) * 2.0;
        let u1 = u_phase + ((i + 1) as f32 * inv_segs) * 2.0;

        // Slight AO darkening right inside the top/bottom link interlocking cradles.
        let is_apex0 = i == 2 || (loop_segs == HERO_LOOP_SEGS && i == 6) || (loop_segs == LEAN_LOOP_SEGS && i == 5);
        let is_apex1 = j == 2 || (loop_segs == HERO_LOOP_SEGS && j == 6) || (loop_segs == LEAN_LOOP_SEGS && j == 5);
        let ao0 = if is_apex0 { 0.90 } else { 1.0 };
        let ao1 = if is_apex1 { 0.90 } else { 1.0 };

        for s in 0..TUBE_SIDES {
            let s1 = (s + 1) % TUBE_SIDES;
            let (sa0, ca0) = tube_angles[s].sin_cos();
            let (sa1, ca1) = tube_angles[s1].sin_cos();

            let n00 = (out0 * ca0 + plane_n * sa0).normalize_or(out0);
            let n01 = (out0 * ca1 + plane_n * sa1).normalize_or(out0);
            let n10 = (out1 * ca0 + plane_n * sa0).normalize_or(out1);
            let n11 = (out1 * ca1 + plane_n * sa1).normalize_or(out1);

            let p00 = c0 + n00 * wire_r;
            let p01 = c0 + n01 * wire_r;
            let p10 = c1 + n10 * wire_r;
            let p11 = c1 + n11 * wire_r;

            let shade_col = |ao: f32, side_s: f32| -> [f32; 4] {
                let k = ao * side_s;
                [
                    (base_color[0] * k).clamp(0.36, 1.32),
                    (base_color[1] * k).clamp(0.36, 1.32),
                    (base_color[2] * k).clamp(0.36, 1.32),
                    1.0,
                ]
            };

            let v00 = make_vertex(p00, n00, [u0, tube_v[s]], shade_col(ao0, tube_shade[s]));
            let v10 = make_vertex(p10, n10, [u1, tube_v[s]], shade_col(ao1, tube_shade[s]));
            let v11 = make_vertex(p11, n11, [u1, tube_v[s1]], shade_col(ao1, tube_shade[s1]));
            let v01 = make_vertex(p01, n01, [u0, tube_v[s1]], shade_col(ao0, tube_shade[s1]));
            let out_hint = (n00 + n10 + n11 + n01).normalize_or(out0);
            push_quad_oriented(out, v00, v10, v11, v01, out_hint);
        }
    }
}

/// Converts a static 2D hanging-chain draw (`orig_verts`) into interlocking 3D
/// forged metal chains, collapsing crossed-X and back-to-back ribbon pairs and
/// respecting adaptive LOD and hard per-draw triangle budgets (`<= 8,000` tris).
pub fn build_hanging_chain_mesh(
    orig_verts: &[Vertex],
    kind: ChainKind,
) -> (Vec<Vertex>, HangingChainStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), HangingChainStats::default());
    }

    let spec = kind.spec();
    let mut tris = Vec::with_capacity(input_triangles);
    let mut any_opaque_dead_chaine = !matches!(kind, ChainKind::KnaarenBrass);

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
        if g.length_squared() < 1e-10 {
            continue;
        }
        let fn_unit = g.normalize();
        let uv = [
            Vec2::from(chunk[0].uv0),
            Vec2::from(chunk[1].uv0),
            Vec2::from(chunk[2].uv0),
        ];
        if !uv[0].is_finite() || !uv[1].is_finite() || !uv[2].is_finite() {
            continue;
        }
        let (al0, ac0) = split_uv(uv[0], spec);
        let (al1, ac1) = split_uv(uv[1], spec);
        let (al2, ac2) = split_uv(uv[2], spec);
        let along = [al0, al1, al2];
        let across = [ac0, ac1, ac2];
        let along_lo = al0.min(al1).min(al2);
        let along_hi = al0.max(al1).max(al2);
        let across_lo = ac0.min(ac1).min(ac2);
        let across_hi = ac0.max(ac1).max(ac2);

        if matches!(kind, ChainKind::KnaarenBrass)
            && !any_opaque_dead_chaine
            && overlaps_dead_chaine_opaque_band(across_lo, across_hi)
        {
            any_opaque_dead_chaine = true;
        }

        tris.push(InputTri {
            p,
            uv,
            color: [chunk[0].color, chunk[1].color, chunk[2].color],
            fn_unit,
            keys: [vkey(p[0]), vkey(p[1]), vkey(p[2])],
            along,
            across,
            along_lo,
            along_hi,
            across_lo,
            across_hi,
        });
    }

    if tris.is_empty() || !any_opaque_dead_chaine {
        return (
            Vec::new(),
            HangingChainStats { input_triangles, ..Default::default() },
        );
    }

    let quads = extract_ribbon_quads(&tris, kind, spec);
    let ribbons = chain_quads_into_ribbons(&quads);
    let chains = collapse_crossed_ribbons(&ribbons);
    if chains.is_empty() {
        return (
            Vec::new(),
            HangingChainStats {
                input_triangles,
                ribbon_quads: quads.len(),
                extracted_ribbons: ribbons.len(),
                ..Default::default()
            },
        );
    }

    // Ideal interlocking pitch ratio: `inner_len + 0.10*wire_r` where
    // `bend_r = 0.5 - wire_r`, `inner_len = 2*(straight_half + bend_r - wire_r)`.
    let bend_r_ratio = 0.5 - spec.wire_r_ratio;
    let ideal_pitch_ratio =
        2.0 * (spec.straight_half_ratio + bend_r_ratio - spec.wire_r_ratio) + 0.10 * spec.wire_r_ratio;

    let mut ideal_counts: Vec<usize> = Vec::with_capacity(chains.len());
    for chain in &chains {
        let base_w = chain.avg_width.clamp(0.15, 0.72);
        let ideal_pitch = (ideal_pitch_ratio * base_w).max(0.08);
        let n = (chain.total_len / ideal_pitch).round() as usize;
        ideal_counts.push(n.max(2));
    }

    let total_ideal: usize = ideal_counts.iter().sum();
    let mut use_lean_lod =
        total_ideal > HERO_DRAW_LINK_LIMIT || ideal_counts.iter().any(|&n| n > HERO_CHAIN_LINK_LIMIT);

    let mut link_counts: Vec<usize> = ideal_counts.iter().map(|&n| n.min(MAX_CHAIN_LINKS)).collect();
    let tier_max = if use_lean_lod { MAX_DRAW_LINKS } else { HERO_DRAW_LINK_LIMIT };
    let capped_sum: usize = link_counts.iter().sum();
    if capped_sum > tier_max {
        use_lean_lod = true;
        let scale = MAX_DRAW_LINKS as f32 / capped_sum as f32;
        for n in &mut link_counts {
            *n = ((*n as f32 * scale).floor() as usize).max(2);
        }
        // Guarantee strict `<= MAX_DRAW_LINKS` even after per-chain `max(2)` clamping.
        let mut excess = link_counts.iter().sum::<usize>().saturating_sub(MAX_DRAW_LINKS);
        while excess > 0 {
            let mut trimmed = false;
            for n in &mut link_counts {
                if *n > 2 && excess > 0 {
                    *n -= 1;
                    excess -= 1;
                    trimmed = true;
                }
            }
            if !trimmed {
                break;
            }
        }
    }

    let loop_segs = if use_lean_lod { LEAN_LOOP_SEGS } else { HERO_LOOP_SEGS };
    let total_links: usize = link_counts.iter().sum();
    let tris_per_link = if use_lean_lod { LEAN_TRIS_PER_LINK } else { HERO_TRIS_PER_LINK };
    let mut out = Vec::with_capacity(total_links * tris_per_link * 3);

    for (ci, (chain, &n_links)) in chains.iter().zip(&link_counts).enumerate() {
        if chain.total_len < 0.05 || n_links == 0 {
            continue;
        }
        let base_w = chain.avg_width.clamp(0.15, 0.72);
        let ideal_pitch = (ideal_pitch_ratio * base_w).max(0.08);
        let wire_r_init = base_w * spec.wire_r_ratio;
        let raw_pitch = ((chain.total_len - 3.9 * wire_r_init) / n_links as f32)
            .max(chain.total_len / (n_links as f32 + 0.5));

        // On ultra-long capped chains (e.g. `Tower_20` 356u bridge chains), thicken outer width
        // gently (`<= 2.0×`, `<= 0.85u`) while elongating `straight_half` so links stay sturdy,
        // sleek, tightly bounded, and physically interlocking with zero floating gaps!
        let stretch = (raw_pitch / ideal_pitch).max(1.0);
        let w_eff = (base_w * stretch.powf(0.32).min(2.0)).min(0.85);
        let wire_r = (w_eff * spec.wire_r_ratio).clamp(0.018, 0.115);
        let bend_r = (0.5 * w_eff - wire_r).max(wire_r * 1.65);

        // Solve exact pitch & shank half-length so link `0` starts at `s = 0`, link `n-1` ends
        // at `s = total_len`, and consecutive links touch snugly (`P = inner_len + 0.10 * wire_r`).
        let pitch = ((chain.total_len - 3.9 * wire_r) / n_links as f32).max(wire_r * 4.4);
        let straight_half = (0.5 * pitch - bend_r + 0.95 * wire_r).max(0.05 * w_eff);
        let span_centers = (n_links.saturating_sub(1) as f32) * pitch;
        let s_start = (0.5 * (chain.total_len - span_centers)).max(0.0);

        // Initialize parallel-transport frame `(tangent, frame_u, frame_n)` aligned to ribbon plane.
        let (_, t0, _) = chain.eval(s_start);
        let mut frame_n = chain.plane_hint - t0 * chain.plane_hint.dot(t0);
        if frame_n.length_squared() < 1e-4 {
            let ref_axis = if t0.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
            frame_n = ref_axis.cross(t0);
        }
        frame_n = frame_n.normalize_or(Vec3::Y);
        let mut frame_u = t0.cross(frame_n).normalize_or(Vec3::X);

        let seed_x = (chain.pts[0].x * 10.0).round() as i32;
        let seed_y = (chain.pts[0].y * 10.0).round() as i32 ^ (ci as i32 * 31);

        for i in 0..n_links {
            let s = if n_links == 1 {
                0.5 * chain.total_len
            } else {
                (s_start + i as f32 * pitch).clamp(0.0, chain.total_len)
            };
            let (center, tan, lit_color) = chain.eval(s);

            // Parallel-transport `(frame_u, frame_n)` onto new tangent `tan` with zero Gimbal twist.
            frame_u -= tan * frame_u.dot(tan);
            if frame_u.length_squared() < 1e-6 {
                let ref_axis = if tan.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
                frame_u = ref_axis.cross(tan);
            }
            frame_u = frame_u.normalize_or(Vec3::X);
            frame_n = frame_u.cross(tan).normalize_or(Vec3::Y);

            // Alternating 0° / 90° interlocking orientation + deterministic `±5°` forge roll jitter.
            let base_roll = if i % 2 == 0 { 0.0 } else { FRAC_PI_2 };
            let jitter_rad = (link_hash(seed_x + i as i32, seed_y, 733) * 2.0 - 1.0) * 5.0_f32.to_radians();
            let (sr, cr) = (base_roll + jitter_rad).sin_cos();
            let link_u = (frame_u * cr + frame_n * sr).normalize_or(frame_u);
            let link_n = link_u.cross(tan).normalize_or(frame_n);

            let u_phase = link_hash(seed_x + i as i32 * 3, seed_y, 919);
            emit_stadium_link(
                &mut out,
                center,
                link_u,
                tan,
                link_n,
                bend_r,
                straight_half,
                wire_r,
                loop_segs,
                u_phase,
                spec.atlas_v_band,
                lit_color,
            );
        }
    }

    let stats = HangingChainStats {
        input_triangles,
        ribbon_quads: quads.len(),
        extracted_ribbons: ribbons.len(),
        merged_chains: chains.len(),
        total_links,
        used_lean_lod: use_lean_lod,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 3-Band Procedural Forged Metal PBR Atlas
//   Band 0 [y =   0..170]: ForgedIron    (`mar_chaine1` / `tow_chaine1`)
//   Band 1 [y = 170..341]: TeensieCopper (`ptz_chains`)
//   Band 2 [y = 341..512]: KnaarenBrass  (`dead_chaine`)
// =============================================================================

#[inline]
fn vnoise_periodic_u(x: f32, y: f32, period_x: i32, period_y: i32, seed: u32) -> f32 {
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
    let c00 = link_hash(x0, y0, seed);
    let c10 = link_hash(x1, y0, seed);
    let c01 = link_hash(x0, y1, seed);
    let c11 = link_hash(x1, y1, seed);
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
        sum += vnoise_periodic_u(u * fx as f32, v * fy as f32, fx, fy, seed + oct * 43) * amp;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-6)
}

/// Periodic Voronoi hammered-metal peen dimples: returns `(dimple_depth [0..1], edge_ridge [0..1])`.
#[inline]
fn hammer_voronoi_periodic(u: f32, v: f32, cells_x: i32, cells_y: i32, seed: u32) -> (f32, f32) {
    let gx = u * cells_x as f32;
    let gy = v * cells_y as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let mut d1 = 10.0f32;
    let mut d2 = 10.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = (ix + dx).rem_euclid(cells_x);
            let cy = (iy + dy).rem_euclid(cells_y);
            let jx = 0.14 + 0.72 * link_hash(cx, cy, seed);
            let jy = 0.14 + 0.72 * link_hash(cx, cy, seed + 17);
            let px = (ix + dx) as f32 + jx - gx;
            let py = (iy + dy) as f32 + jy - gy;
            let d = px * px + py * py;
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    let f1 = d1.sqrt().clamp(0.0, 1.0);
    let f2 = d2.sqrt().clamp(0.0, 1.0);
    let ridge = smoothstep(0.02, 0.24, f2 - f1);
    let bowl = (1.0 - f1 * 1.15).clamp(0.0, 1.0);
    (bowl, 1.0 - ridge)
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

/// Evaluates height, albedo RGB, metallic, and roughness for one pixel in band `band ∈ 0..3`.
/// `lu ∈ [0, 1)` wraps seamlessly around link circumference; `lv ∈ [0, 1]` maps
/// `0.0` (outer weathered rim) -> `0.5` (hammered flanks) -> `1.0` (burnished inner contact wear).
fn eval_forged_metal_band(band: usize, lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let seed = (band as u32 + 1) * 193;
    let (dimple_bowl, dimple_ridge) = match band {
        0 => hammer_voronoi_periodic(lu, lv, 14, 6, seed + 11),
        1 => hammer_voronoi_periodic(lu, lv, 10, 5, seed + 23), // broader Teensie hammer facets
        _ => hammer_voronoi_periodic(lu, lv, 16, 7, seed + 37), // crisp Knaaren chased brass dimples
    };
    let macro_n = fbm_periodic(lu, lv, 6, 3, 3, seed + 53);
    let med_n = fbm_periodic(lu, lv, 16, 8, 3, seed + 89);
    let grain = fbm_periodic(lu, lv, 8, 32, 2, seed + 127);
    // Subtle forged lap-weld seam across the link flank (`lu ≈ 0.50`).
    let weld_d = ((lu - 0.50).abs()).min(1.0 - (lu - 0.50).abs());
    let weld_scar = (1.0 - smoothstep(0.008, 0.032, weld_d)) * (0.55 + 0.45 * med_n);
    // Inner contact wear mask rises strongly toward `lv -> 1.0` (inner hole surface of link).
    let contact_wear = smoothstep(0.58, 0.96, lv + (macro_n - 0.5) * 0.22);
    // Crevice & outer forge-scale mask strongest near `lv -> 0.0` and inside deep hammer bowls.
    let crevice = ((1.0 - smoothstep(0.08, 0.55, lv)) * 0.65 + dimple_bowl * 0.45 + (1.0 - med_n) * 0.25)
        .clamp(0.0, 1.0);

    match band {
        // Band 0: ForgedIron (`mar_chaine1` / `tow_chaine1`)
        // Dark weathered forged wrought iron + oxidized swamp iron-oxide rust crevices +
        // worn metallic bare-steel highlights at inner link contact zones.
        0 => {
            let h = 0.44 * (1.0 - dimple_bowl * 0.72)
                + 0.22 * dimple_ridge
                + 0.16 * med_n
                + 0.10 * grain
                + 0.14 * weld_scar;

            let forge_scale = [0.135, 0.118, 0.108];
            let wrought_iron = [0.295, 0.258, 0.232];
            let rust_oxide = [0.435, 0.215, 0.110];
            let worn_steel = [0.585, 0.525, 0.465];

            let rust_mask = smoothstep(0.42, 0.80, crevice * 0.72 + (1.0 - macro_n) * 0.48)
                * (1.0 - contact_wear * 0.85);
            let mut col = mix3(forge_scale, wrought_iron, smoothstep(0.20, 0.78, h + 0.12 * macro_n));
            col = mix3(col, rust_oxide, rust_mask * 0.76);
            let bright_wear = (contact_wear * 0.82 + dimple_ridge * 0.28 * (1.0 - rust_mask)).clamp(0.0, 1.0);
            col = mix3(col, worn_steel, smoothstep(0.22, 0.88, bright_wear));
            let pit_ao = 0.72 + 0.28 * smoothstep(0.05, 0.65, 1.0 - dimple_bowl);
            for c in &mut col {
                *c = (*c * pit_ao).clamp(0.04, 0.90);
            }

            // Metallic 0.35 on forge scale / rust crevices -> 0.85+ on worn inner contact steel.
            let metallic = (0.34 + 0.54 * bright_wear - 0.16 * rust_mask + 0.08 * dimple_ridge)
                .clamp(0.28, 0.90);
            // Roughness 0.30 at burnished inner contact wear -> 0.72 on rusted forge scale.
            let roughness = (0.68 - 0.36 * bright_wear + 0.12 * rust_mask - 0.04 * grain)
                .clamp(0.29, 0.74);
            (h, col, metallic, roughness)
        }
        // Band 1: TeensieCopper (`ptz_chains`)
        // Warm hammered Teensie temple copper-bronze with subtle blue-green verdigris patina in crevices.
        1 => {
            let chased_groove = 0.5 + 0.5 * (TAU * (lv * 2.0)).cos();
            let h = 0.46 * (1.0 - dimple_bowl * 0.78)
                + 0.24 * dimple_ridge
                + 0.14 * med_n
                + 0.08 * grain
                + 0.08 * chased_groove
                + 0.10 * weld_scar;

            let dark_bronze = [0.225, 0.128, 0.072];
            let copper_mid = [0.565, 0.325, 0.175];
            let burnished_copper = [0.805, 0.525, 0.310];
            let verdigris = [0.235, 0.385, 0.315];

            let patina_mask = smoothstep(0.56, 0.86, crevice * 0.76 + macro_n * 0.42)
                * (1.0 - contact_wear * 0.90);
            let mut col = mix3(dark_bronze, copper_mid, smoothstep(0.18, 0.78, h));
            let shine = (contact_wear * 0.80 + dimple_ridge * 0.34).clamp(0.0, 1.0);
            col = mix3(col, burnished_copper, smoothstep(0.25, 0.88, shine));
            col = mix3(col, verdigris, patina_mask * 0.52);
            let pit_ao = 0.76 + 0.24 * smoothstep(0.05, 0.65, 1.0 - dimple_bowl);
            for c in &mut col {
                *c = (*c * pit_ao).clamp(0.05, 0.94);
            }

            let metallic = (0.88 - 0.32 * patina_mask + 0.04 * shine).clamp(0.54, 0.92);
            let roughness = (0.44 - 0.17 * shine + 0.14 * patina_mask + 0.03 * (1.0 - grain))
                .clamp(0.26, 0.54);
            (h, col, metallic, roughness)
        }
        // Band 2: KnaarenBrass (`dead_chaine`)
        // Aged antique Knaaren gold-brass with dark hammered dimples & burnished inner highlights.
        _ => {
            let h = 0.44 * (1.0 - dimple_bowl * 0.82)
                + 0.26 * dimple_ridge
                + 0.14 * med_n
                + 0.08 * grain
                + 0.10 * weld_scar;

            let dark_tarnish = [0.220, 0.175, 0.098];
            let antique_brass = [0.585, 0.485, 0.268];
            let burnished_gold = [0.815, 0.695, 0.405];

            let tarnish_mask = smoothstep(0.46, 0.84, crevice * 0.74 + (1.0 - macro_n) * 0.38)
                * (1.0 - contact_wear * 0.85);
            let mut col = mix3(dark_tarnish, antique_brass, smoothstep(0.20, 0.78, h));
            let shine = (contact_wear * 0.82 + dimple_ridge * 0.32).clamp(0.0, 1.0);
            col = mix3(col, burnished_gold, smoothstep(0.24, 0.88, shine));
            col = mix3(col, dark_tarnish, tarnish_mask * 0.48);
            let pit_ao = 0.74 + 0.26 * smoothstep(0.05, 0.65, 1.0 - dimple_bowl);
            for c in &mut col {
                *c = (*c * pit_ao).clamp(0.04, 0.94);
            }

            let metallic = (0.86 - 0.24 * tarnish_mask + 0.05 * shine).clamp(0.60, 0.91);
            let roughness = (0.48 - 0.19 * shine + 0.12 * tarnish_mask + 0.03 * (1.0 - grain))
                .clamp(0.28, 0.56);
            (h, col, metallic, roughness)
        }
    }
}

/// Synthesizes the 512×512 pure-Rust 3-band forged metal PBR atlas
/// (`ForgedIron`, `TeensieCopper`, `KnaarenBrass`).
pub fn build_hanging_chain_pbr_textures() -> HangingChainPbrTextures {
    let size = HANGING_CHAIN_ATLAS_SIZE as usize;
    let bands: [(usize, usize); 3] = [(0, 170), (170, 341), (341, size)];

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];

    for (band, &(y_start, y_end)) in bands.iter().enumerate() {
        let bh = y_end - y_start;
        let mut heights = vec![0.0f32; size * bh];
        let mut metallics = vec![0.0f32; size * bh];
        let mut roughs = vec![0.0f32; size * bh];

        // 12px clamped bleed margin on top & bottom of every band so mipmaps never leak.
        let pad = 12.0f32;
        let inner_h = (bh as f32 - 2.0 * pad).max(1.0);
        for y in 0..bh {
            let lv = ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0);
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = eval_forged_metal_band(band, lu, lv);
                let li = y * size + x;
                heights[li] = h;
                metallics[li] = met;
                roughs[li] = rgh;

                let gi = ((y_start + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive opaque `PbrCharacter`
            }
        }

        // Crisp Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`, DirectX `-Y`
        // matching `level.wgsl::shade_pbr_character`), seamlessly periodic along X (`U`).
        let strength = match band {
            0 => 5.6,
            1 => 5.2,
            _ => 5.4,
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
                pbr[gi + 2] = to_u8(metallics[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    HangingChainPbrTextures {
        albedo_emissive: Image {
            width: HANGING_CHAIN_ATLAS_SIZE,
            height: HANGING_CHAIN_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: HANGING_CHAIN_ATLAS_SIZE,
            height: HANGING_CHAIN_ATLAS_SIZE,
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
            color: [0.95, 0.92, 0.88, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize_or(Vec3::Z).into(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(out: &mut Vec<Vertex>, p00: Vec3, p10: Vec3, p11: Vec3, p01: Vec3, uv00: [f32; 2], uv10: [f32; 2], uv11: [f32; 2], uv01: [f32; 2]) {
        let n = (p10 - p00).cross(p11 - p00).normalize_or(Vec3::Y);
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p10, uv10, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p01, uv01, n));
    }

    /// Builds a vertical crossed-X chain matching `Swamp_50` / `Swamp_51` / `Flash_30` topology.
    fn build_crossed_x_vertical_chain(cx: f32, cy: f32, z0: f32, z1: f32, half_w: f32, v_span: f32) -> Vec<Vertex> {
        let mut verts = Vec::with_capacity(12);
        // Plane A (spanning X)
        push_quad(
            &mut verts,
            Vec3::new(cx - half_w, cy, z0),
            Vec3::new(cx + half_w, cy, z0),
            Vec3::new(cx + half_w, cy, z1),
            Vec3::new(cx - half_w, cy, z1),
            [0.0, v_span],
            [1.0, v_span],
            [1.0, 0.0],
            [0.0, 0.0],
        );
        // Plane B (perpendicular, spanning Y)
        push_quad(
            &mut verts,
            Vec3::new(cx, cy - half_w, z0),
            Vec3::new(cx, cy + half_w, z0),
            Vec3::new(cx, cy + half_w, z1),
            Vec3::new(cx, cy - half_w, z1),
            [0.0, v_span],
            [1.0, v_span],
            [1.0, 0.0],
            [0.0, 0.0],
        );
        verts
    }

    fn assert_valid_chain_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32, v_band: [f32; 2]) {
        assert!(!mesh.is_empty(), "expected non-empty 3D chain mesh");
        assert_eq!(mesh.len() % 3, 0);
        let pad_v = Vec3::splat(pad);
        let mut flipped = 0usize;
        for v in mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite position: {p:?}");
            assert!(n.is_finite(), "non-finite normal: {n:?}");
            assert!(
                (n.length() - 1.0).abs() < 1e-3,
                "expected unit normal, got len={}",
                n.length()
            );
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
            assert!(gn.length_squared() > 1e-12, "degenerate output triangle");
            let avg_n = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal))
                .normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn matcher_identifies_hanging_chains_and_rejects_others() {
        assert_eq!(chain_kind("maraisbego/mar_chaine1.gf"), Some(ChainKind::ForgedIron));
        assert_eq!(chain_kind("MARAISBEGO\\MAR_CHAINE1.TGA"), Some(ChainKind::ForgedIron));
        assert_eq!(chain_kind("tower/tow_chaine1.gf"), Some(ChainKind::ForgedIron));
        assert_eq!(chain_kind("textures/tower/tow_chaine1.tga"), Some(ChainKind::ForgedIron));
        assert_eq!(chain_kind("templeptz/ptz_chains.gf"), Some(ChainKind::TeensieCopper));
        assert_eq!(chain_kind("TEMPLEPTZ\\PTZ_CHAINS.TGA"), Some(ChainKind::TeensieCopper));
        assert_eq!(chain_kind("knagrott/dead_chaine.gf"), Some(ChainKind::KnaarenBrass));
        assert_eq!(chain_kind("KNAGROTT\\DEAD_CHAINE.TGA"), Some(ChainKind::KnaarenBrass));

        // Must reject character grapple chains, dead_chaine_2, VFX strips, grates, ropes, lamps.
        assert_eq!(chain_kind("charact/chain_grapin.gf"), None);
        assert_eq!(chain_kind("knagrott/dead_chaine_2.gf"), None);
        assert_eq!(chain_kind("sfx/ray_chain.gf"), None);
        assert_eq!(chain_kind("tower/tow_grid2.gf"), None);
        assert_eq!(chain_kind("tower/tow_grid.gf"), None);
        assert_eq!(chain_kind("tower/tow_net1.gf"), None);
        assert_eq!(chain_kind("lumsea/lum_filet.gf"), None);
        assert_eq!(chain_kind("lande/lan_caglampe.gf"), None);
        assert_eq!(chain_kind("charact/raz_ball.gf"), None);
    }

    #[test]
    fn crossed_x_and_single_strip_chains_are_valid_interlocking_and_lean() {
        // 1. Crossed-X vertical `ForgedIron` dungeon chain (`6.9u` tall, matching `Swamp_51`).
        let src = build_crossed_x_vertical_chain(3.3, 67.4, 0.2, 7.1, 0.43, 3.38);
        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );
        let (mesh, stats) = build_hanging_chain_mesh(&src, ChainKind::ForgedIron);
        assert_eq!(stats.input_triangles, 4);
        assert_eq!(stats.ribbon_quads, 2);
        assert_eq!(stats.extracted_ribbons, 2);
        assert_eq!(stats.merged_chains, 1, "crossed-X planes must collapse into 1 chain");
        assert!(!stats.used_lean_lod, "short hero chain should use 8x4 hero tessellation");
        assert!((8..=12).contains(&stats.total_links), "got {} links", stats.total_links);
        assert_eq!(stats.output_triangles, stats.total_links * HERO_TRIS_PER_LINK);
        assert_valid_chain_mesh(&mesh, src_lo, src_hi, 0.12, ChainKind::ForgedIron.spec().atlas_v_band);

        // Verify consecutive links physically overlap along Z (interlocking in either
        // walk direction!) and alternate 0°/90° orientation with proper pitch stepping.
        let verts_per_link = HERO_TRIS_PER_LINK * 3;
        let mut prev_z_lo = 0.0f32;
        let mut prev_z_hi = 0.0f32;
        let mut prev_z_mid = 0.0f32;
        let mut prev_wide_x = false;
        for li in 0..stats.total_links {
            let slice = &mesh[li * verts_per_link..(li + 1) * verts_per_link];
            let (mut llo, mut lhi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for v in slice {
                let p = Vec3::from(v.position);
                llo = llo.min(p);
                lhi = lhi.max(p);
            }
            let z_mid = 0.5 * (llo.z + lhi.z);
            let link_h = lhi.z - llo.z;
            let wide_x = (lhi.x - llo.x) > (lhi.y - llo.y);
            if li > 0 {
                assert!(
                    llo.z < prev_z_hi && lhi.z > prev_z_lo,
                    "link {li} Z-span ({:.3}..{:.3}) failed to interlock with link {} ({:.3}..{:.3})",
                    llo.z,
                    lhi.z,
                    li - 1,
                    prev_z_lo,
                    prev_z_hi
                );
                let step = (z_mid - prev_z_mid).abs();
                assert!(
                    step > 0.50 * link_h && step < 0.90 * link_h,
                    "expected interlocking pitch step ~0.71*link_h ({:.3}), got {:.3}",
                    link_h,
                    step
                );
                assert_ne!(wide_x, prev_wide_x, "consecutive links must alternate 0°/90° orientation");
            }
            prev_z_lo = llo.z;
            prev_z_hi = lhi.z;
            prev_z_mid = z_mid;
            prev_wide_x = wide_x;
        }

        // 2. Single-strip `TeensieCopper` chain (`6.0u` tall, 2 tris).
        let mut strip = Vec::new();
        push_quad(
            &mut strip,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.58, 0.0, 0.0),
            Vec3::new(0.58, 0.0, 6.0),
            Vec3::new(0.0, 0.0, 6.0),
            [0.0, 3.0],
            [1.0, 3.0],
            [1.0, 0.0],
            [0.0, 0.0],
        );
        let (strip_mesh, strip_stats) = build_hanging_chain_mesh(&strip, ChainKind::TeensieCopper);
        assert_eq!(strip_stats.merged_chains, 1);
        assert!(!strip_stats.used_lean_lod);
        assert_valid_chain_mesh(
            &strip_mesh,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.58, 0.0, 6.0),
            0.35,
            ChainKind::TeensieCopper.spec().atlas_v_band,
        );
    }

    #[test]
    fn curved_catenary_crossed_x_preserves_droop_without_merging_touching_vertical_chain() {
        // Mirrors `Swamp_51 node=25`: 1 vertical crossed-X chain touching 1 curved 9-segment
        // crossed-X catenary chain in the same draw (overlapping AABBs!).
        let mut src = build_crossed_x_vertical_chain(2.0, 59.1, 0.2, 7.1, 0.43, 3.38);
        let segs = 9usize;
        let half_w = 0.365f32;
        let mut center_pts = Vec::with_capacity(segs + 1);
        for k in 0..=segs {
            let t = k as f32 / segs as f32;
            let x = 1.9 + t * 9.5;
            let droop = 4.6 * (2.0 * t - 1.0).powi(2);
            let z = 0.2 + droop;
            center_pts.push(Vec3::new(x, 59.1, z));
        }
        // Compute smooth per-vertex cross-edge perpendiculars in XZ (matching real `Swamp_51`
        // catenary ribbons where consecutive quads share exact cross-edge vertices!).
        let mut perps_xz = Vec::with_capacity(segs + 1);
        for k in 0..=segs {
            let prev = center_pts[k.saturating_sub(1)];
            let next = center_pts[(k + 1).min(segs)];
            let d = (next - prev).normalize();
            perps_xz.push(Vec3::new(-d.z, 0.0, d.x).normalize() * half_w);
        }
        // Ribbon A: lies in XZ plane (width perpendicular to curve inside XZ)
        // Ribbon B: perpendicular along Y (`y ± half_w`)
        for k in 0..segs {
            let p0 = center_pts[k];
            let p1 = center_pts[k + 1];
            let perp0 = perps_xz[k];
            let perp1 = perps_xz[k + 1];
            let v0 = -7.0 + (k as f32 / segs as f32) * 8.0;
            let v1 = -7.0 + ((k + 1) as f32 / segs as f32) * 8.0;
            push_quad(&mut src, p0 - perp0, p0 + perp0, p1 + perp1, p1 - perp1, [0.0, v0], [1.0, v0], [1.0, v1], [0.0, v1]);
            let py = Vec3::new(0.0, half_w, 0.0);
            push_quad(&mut src, p0 - py, p0 + py, p1 + py, p1 - py, [0.0, v0], [1.0, v0], [1.0, v1], [0.0, v1]);
        }

        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );
        let (mesh, stats) = build_hanging_chain_mesh(&src, ChainKind::ForgedIron);
        assert_eq!(stats.merged_chains, 2, "vertical chain and touching catenary must stay 2 distinct chains");
        assert!(stats.total_links >= 26, "expected ~9 vertical + ~22 catenary links, got {}", stats.total_links);
        assert_valid_chain_mesh(&mesh, src_lo, src_hi, 0.35, ChainKind::ForgedIron.spec().atlas_v_band);

        // Verify vertices exist down near the catenary trough (`x ∈ [5.5..7.5], z < 1.0`).
        let trough_verts = mesh
            .iter()
            .filter(|v| v.position[0] > 5.5 && v.position[0] < 7.5 && v.position[2] < 1.0)
            .count();
        assert!(trough_verts > 60, "expected links tracing curved catenary sag trough, got {trough_verts} verts");
    }

    #[test]
    fn horizontal_dead_chaine_u_axis_and_dead_box_rejection() {
        // 1. Genuine horizontal U-axis `dead_chaine.gf` ribbon (`8u` long along X, `v ∈ [0..1]`).
        let mut src = Vec::new();
        push_quad(
            &mut src,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(8.0, 0.0, 1.0),
            Vec3::new(8.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [0.0, 1.0],
        );
        let (mesh, stats) = build_hanging_chain_mesh(&src, ChainKind::KnaarenBrass);
        assert_eq!(stats.merged_chains, 1);
        assert!((14..=20).contains(&stats.total_links), "got {} links", stats.total_links);
        assert_valid_chain_mesh(
            &mesh,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(8.0, 0.0, 1.0),
            0.30,
            ChainKind::KnaarenBrass.spec().atlas_v_band,
        );
        // Centerline must sit near `v = 0.246` -> `z ≈ 0.754` (NOT midpoint `0.50`!).
        let mean_z = mesh.iter().map(|v| v.position[2]).sum::<f32>() / mesh.len() as f32;
        assert!(
            (mean_z - 0.754).abs() < 0.05,
            "expected dead_chaine centerline at v=0.246 (z≈0.754), got mean_z={mean_z:.3}"
        );

        // 2. Dead 0-alpha void UVs (`v ∈ [0.63..1.00]`, mirroring `Knaar_10 node=253`) must return empty.
        let mut dead_box = Vec::new();
        push_quad(
            &mut dead_box,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.5, 0.0, 0.0),
            Vec3::new(1.5, 0.0, 1.9),
            Vec3::new(0.0, 0.0, 1.9),
            [0.75, 0.99],
            [0.99, 0.99],
            [0.99, 0.63],
            [0.75, 0.63],
        );
        let (dead_mesh, dead_stats) = build_hanging_chain_mesh(&dead_box, ChainKind::KnaarenBrass);
        assert!(dead_mesh.is_empty(), "0-alpha dead_chaine box must not spawn phantom links");
        assert_eq!(dead_stats.output_triangles, 0);
    }

    #[test]
    fn ultra_long_tower20_chain_triggers_lean_lod_and_caps_budget() {
        // Exact mirror of `Tower_20 node=241`: 2 parallel 356u horizontal single strips,
        // each made of 2 joined quads with a `v = -127 -> +1` UV reset seam at `x = -62.37`!
        let mut src = Vec::new();
        for &y in &[-91.23f32, -85.68] {
            let p0_lo = Vec3::new(-322.32, y - 0.18, -133.46);
            let p0_hi = Vec3::new(-322.32, y + 0.18, -133.12);
            let pm_lo = Vec3::new(-62.37, y - 0.18, -133.50);
            let pm_hi = Vec3::new(-62.37, y + 0.18, -133.11);
            let p1_lo = Vec3::new(33.82, y - 0.18, -133.50);
            let p1_hi = Vec3::new(33.82, y + 0.18, -133.11);
            push_quad(&mut src, p0_lo, p0_hi, pm_hi, pm_lo, [0.0, 1.0], [1.0, 1.0], [1.0, -127.0], [0.0, -127.0]);
            push_quad(&mut src, pm_lo, pm_hi, p1_hi, p1_lo, [0.0, 1.0], [1.0, 1.0], [1.0, -46.36], [0.0, -46.36]);
        }
        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );

        let (mesh, stats) = build_hanging_chain_mesh(&src, ChainKind::ForgedIron);
        assert_eq!(stats.ribbon_quads, 4);
        assert_eq!(stats.merged_chains, 2, "UV reset seam at x=-62.37 must bridge into 2 continuous chains");
        assert!(stats.used_lean_lod, "356u V_span=128 chain must use 6x4 lean LOD");
        assert!(stats.total_links <= MAX_DRAW_LINKS, "expected <= {MAX_DRAW_LINKS} links, got {}", stats.total_links);
        assert!(
            stats.output_triangles <= MAX_DRAW_TRIS,
            "draw must never exceed {MAX_DRAW_TRIS} tris, got {}",
            stats.output_triangles
        );
        assert_valid_chain_mesh(&mesh, src_lo, src_hi, 0.55, ChainKind::ForgedIron.spec().atlas_v_band);
    }

    #[test]
    fn pbr_atlas_512_has_10_mips_zero_emissive_valid_normals_and_band_contrast() {
        prewarm();
        let pbr = build_hanging_chain_pbr_textures();
        assert_eq!(pbr.albedo_emissive.width, 512);
        assert_eq!(pbr.albedo_emissive.height, 512);
        assert_eq!(pbr.normal_metallic_roughness.width, 512);
        assert_eq!(pbr.normal_metallic_roughness.height, 512);

        let td0 = TextureData::from_images(vec![pbr.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10, "512x512 atlas must generate 10 mip levels");
        assert_eq!(td1.mips.len(), 10, "512x512 PBR atlas must generate 10 mip levels");

        // Every pixel must have `albedo.a == 0` (strictly non-emissive opaque metal).
        assert!(
            pbr.albedo_emissive.rgba.chunks_exact(4).all(|px| px[3] == 0),
            "all hanging chain albedo pixels must have A == 0"
        );

        let size = HANGING_CHAIN_ATLAS_SIZE as usize;
        let band_ranges = [(14usize, 156usize), (184, 327), (355, 498)];
        for (bi, &(y0, y1)) in band_ranges.iter().enumerate() {
            let mut min_met = 255u8;
            let mut max_met = 0u8;
            let mut min_rgh = 255u8;
            let mut max_rgh = 0u8;
            let mut tilted_normals = 0usize;
            let mut sum_rgb = [0u64; 3];
            let mut count = 0u64;

            for y in y0..y1 {
                for x in 0..size {
                    let i = (y * size + x) * 4;
                    let a = &pbr.albedo_emissive.rgba[i..i + 4];
                    let p = &pbr.normal_metallic_roughness.rgba[i..i + 4];
                    sum_rgb[0] += a[0] as u64;
                    sum_rgb[1] += a[1] as u64;
                    sum_rgb[2] += a[2] as u64;
                    count += 1;

                    let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
                    let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
                    assert!(
                        nx * nx + ny * ny <= 1.02,
                        "invalid tangent-space normal xy=({nx:.3},{ny:.3}) in band {bi}"
                    );
                    if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                        tilted_normals += 1;
                    }
                    min_met = min_met.min(p[2]);
                    max_met = max_met.max(p[2]);
                    min_rgh = min_rgh.min(p[3]);
                    max_rgh = max_rgh.max(p[3]);
                }
            }
            assert!(
                tilted_normals > (count as usize) / 5,
                "band {bi} expected rich hammered normal relief, got {tilted_normals}/{count}"
            );
            assert!(
                max_met >= 210,
                "band {bi} expected strong metallic wear peak >= 210, got {max_met}"
            );
            assert!(
                max_rgh.saturating_sub(min_rgh) >= 45,
                "band {bi} expected strong roughness contrast >= 45, got {min_rgh}..{max_rgh}"
            );
            if bi == 0 {
                assert!(
                    min_met <= 120,
                    "ForgedIron band should have rusty/scale low-metallic crevices <= 120, got {min_met}"
                );
            } else {
                // Warm copper (band 1) & gold-brass (band 2) must be warmer than blue channel.
                assert!(
                    sum_rgb[0] > sum_rgb[2] * 14 / 10,
                    "band {bi} expected warm metallic hue (R >> B), got {:?}",
                    sum_rgb
                );
            }
        }
    }
}
