//! High-fidelity Cycles-baked **Giant Veined Mushroom & Botanical Nodule Kit**
//! (`giant_veined_mushroom`): upgrades iconic `wood/wood_veg03.gf` giant veined mushroom
//! platforms, fluted olive-to-plum stalks, top center mini-shroom buds, crimson base root
//! nodules, Glade of Dreams / Main Menu veined caps & twin-sprout cushions, and Clearleaf
//! Forest giant veined parasols across **7 levels** (`intro_15`, `intro_10`, `menumap`,
//! `crush`, `ten_map`, `wood_10`, `commando`) — **333 matched botanical CCs total**, while
//! strictly preserving 100% of tall hanging vines, roots, tendrils, and unrelated stalks
//! untouched via our hybrid connected-component emitter!
//!
//! ### Three Dedicated 1024×1024 Cycles OptiX PBR Atlases (2048→1024 Supersampled)
//! 1. **Hero 6-Lobed Cap (`giant_mush_hero_cap_{albedo,pbr}.png`)** — 100% dedicated to
//!    `intro_15`'s centerpiece 7.4m 6-lobed veined mushroom platforms (`giant_mush_cap_146t.obj`,
//!    6× in `intro_15`, walkable top pinned within `0.039u` mean `|dz|` of Ubisoft's collision
//!    ZDR, 66 sculpted wavy underside gill-folds, zero UV seams on top/front lobes!).
//! 2. **Stalks, Mini-Shrooms & Nodules (`giant_mush_stalk_buds_{albedo,pbr}.png`)** —
//!    fluted fibrous olive-to-plum mushroom stalks (`giant_mush_stalk_36t.obj`, 6×),
//!    stemmed mini-shroom top/base buds (`giant_mush_bud_44t.obj`, 10×), twin base nodules
//!    (`giant_mush_twin_79t.obj`, 2×), canonical Z-up veined root nodules (`giant_mush_nodule.obj`,
//!    241× across 6 levels), dark woody spore pods (`giant_mush_pod_30t.obj`, 31×), and
//!    veined cushion mushrooms with triple curved olive sprouts (`giant_mush_sprout_73t.obj`, 16×).
//! 3. **Glade, Menu, Crush & Clearleaf Caps (`giant_mush_glade_caps_{albedo,pbr}.png`)** —
//!    watertight gill-closed veined multi-lobed caps (`87t`, `109t`, `93t`, `84t`, `86t`, 15×),
//!    Clearleaf giant veined parasol mushrooms (`giant_mush_parasol_103t.obj`, 2×), and
//!    olive-rimmed veined cushion pads (`giant_mush_pad_24t.obj`, 4×).
//!
//! All three atlases use `ModernLook::PbrCharacterOrganic` with subtle per-texel Beer-Lambert
//! subsurface scattering (`sss = 0.22..0.34`, `albedo.a = 0` strictly non-emissive) and toggle
//! cleanly back to Ubisoft's authentic 2003 meshes whenever **Updated Models (`M`)** or
//! **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

// --- Atlas 1: intro_15 Centerpiece 6-Lobed Giant Veined Mushroom Cap ---
const CAP_146T_OBJ: &str = include_str!("../../assets/giant_mush_cap_146t.obj");
const HERO_CAP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/giant_mush_hero_cap_albedo.png");
const HERO_CAP_PBR_PNG: &[u8] = include_bytes!("../../assets/giant_mush_hero_cap_pbr.png");

// --- Atlas 2: Fluted Stalks, Stemmed Mini-Shroom Buds, Base Nodules, Pods & Twin-Sprout Cushions ---
const STALK_36T_OBJ: &str = include_str!("../../assets/giant_mush_stalk_36t.obj");
const BUD_44T_OBJ: &str = include_str!("../../assets/giant_mush_bud_44t.obj");
const NODULE_OBJ: &str = include_str!("../../assets/giant_mush_nodule.obj");
const TWIN_79T_OBJ: &str = include_str!("../../assets/giant_mush_twin_79t.obj");
const POD_30T_OBJ: &str = include_str!("../../assets/giant_mush_pod_30t.obj");
const SPROUT_73T_OBJ: &str = include_str!("../../assets/giant_mush_sprout_73t.obj");
const STALK_BUDS_ALBEDO_PNG: &[u8] =
    include_bytes!("../../assets/giant_mush_stalk_buds_albedo.png");
const STALK_BUDS_PBR_PNG: &[u8] = include_bytes!("../../assets/giant_mush_stalk_buds_pbr.png");

// --- Atlas 3: Glade of Dreams, Main Menu, Crush & Clearleaf Forest Veined Caps & Parasols ---
const CAP_87T_OBJ: &str = include_str!("../../assets/giant_mush_cap_87t.obj");
const CAP_109T_OBJ: &str = include_str!("../../assets/giant_mush_cap_109t.obj");
const CAP_93T_OBJ: &str = include_str!("../../assets/giant_mush_cap_93t.obj");
const CAP_84T_OBJ: &str = include_str!("../../assets/giant_mush_cap_84t.obj");
const CAP_86T_OBJ: &str = include_str!("../../assets/giant_mush_cap_86t.obj");
const PARASOL_103T_OBJ: &str = include_str!("../../assets/giant_mush_parasol_103t.obj");
const PAD_24T_OBJ: &str = include_str!("../../assets/giant_mush_pad_24t.obj");
const GLADE_CAPS_ALBEDO_PNG: &[u8] =
    include_bytes!("../../assets/giant_mush_glade_caps_albedo.png");
const GLADE_CAPS_PBR_PNG: &[u8] = include_bytes!("../../assets/giant_mush_glade_caps_pbr.png");

const ATLAS_SIZE: u32 = 1024;

const HERO_CAP_ALBEDO_TEX_PATH: &str = "procedural/giant_mush_hero_cap_albedo.gf";
const HERO_CAP_PBR_TEX_PATH: &str = "procedural/giant_mush_hero_cap_pbr.gf";
const STALK_BUDS_ALBEDO_TEX_PATH: &str = "procedural/giant_mush_stalk_buds_albedo.gf";
const STALK_BUDS_PBR_TEX_PATH: &str = "procedural/giant_mush_stalk_buds_pbr.gf";
const GLADE_CAPS_ALBEDO_TEX_PATH: &str = "procedural/giant_mush_glade_caps_albedo.gf";
const GLADE_CAPS_PBR_TEX_PATH: &str = "procedural/giant_mush_glade_caps_pbr.gf";

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
/// Across all 7 levels (`333` matched CCs), actual residuals span `0.00000..0.07263` with
/// `0` false positives on all `463` hanging vines, roots, and unrelated stalks.
const MAX_NORMALIZED_RMS: f64 = 0.080;
/// Minimum absolute affine linear determinant (`|det(A)|`) rejecting collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

/// Identifies `wood/wood_veg03.gf` / `.tga`.
pub(crate) fn is_wood_veg03_texture(path: &str) -> bool {
    matches_tail(path, "wood/wood_veg03.gf") || matches_tail(path, "wood/wood_veg03.tga")
}

#[inline]
fn is_giant_mush_procedural_albedo_path(path: &str) -> bool {
    matches!(
        path,
        HERO_CAP_ALBEDO_TEX_PATH | STALK_BUDS_ALBEDO_TEX_PATH | GLADE_CAPS_ALBEDO_TEX_PATH
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMaterial {
    HeroCap,
    StalkBuds,
    GladeCaps,
}

impl KitMaterial {
    #[inline]
    fn primary_tex_path(self) -> &'static str {
        match self {
            Self::HeroCap => HERO_CAP_ALBEDO_TEX_PATH,
            Self::StalkBuds => STALK_BUDS_ALBEDO_TEX_PATH,
            Self::GladeCaps => GLADE_CAPS_ALBEDO_TEX_PATH,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMesh {
    Cap146,
    Stalk36,
    Bud44,
    Nodule,
    Twin79,
    Pod30,
    Sprout73,
    GladeCap87,
    GladeCap109,
    GladeCap93,
    GladeCap84,
    CrushCap86,
    WoodParasol103,
    WoodPad24,
}

impl KitMesh {
    #[cfg(test)]
    const ALL: [KitMesh; 14] = [
        Self::Cap146,
        Self::Stalk36,
        Self::Bud44,
        Self::Nodule,
        Self::Twin79,
        Self::Pod30,
        Self::Sprout73,
        Self::GladeCap87,
        Self::GladeCap109,
        Self::GladeCap93,
        Self::GladeCap84,
        Self::CrushCap86,
        Self::WoodParasol103,
        Self::WoodPad24,
    ];

    fn material(self) -> KitMaterial {
        match self {
            Self::Cap146 => KitMaterial::HeroCap,
            Self::Stalk36
            | Self::Bud44
            | Self::Nodule
            | Self::Twin79
            | Self::Pod30
            | Self::Sprout73 => KitMaterial::StalkBuds,
            Self::GladeCap87
            | Self::GladeCap109
            | Self::GladeCap93
            | Self::GladeCap84
            | Self::CrushCap86
            | Self::WoodParasol103
            | Self::WoodPad24 => KitMaterial::GladeCaps,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitTemplate {
    Cap146,
    Stalk36,
    Bud44,
    Twin79,
    Nod36,
    Nod34,
    Nod32,
    Nod46A,
    Nod46B,
    Nod46C,
    Nod46D,
    Nod38A,
    Nod38B,
    Nod38C,
    Pod30,
    Sprout73,
    GladeCap87,
    GladeCap109,
    GladeCap93,
    GladeCap84,
    CrushCap86,
    WoodParasol103,
    WoodPad24,
}

impl KitTemplate {
    #[cfg(test)]
    const ALL: [KitTemplate; 23] = [
        Self::Cap146,
        Self::Stalk36,
        Self::Bud44,
        Self::Twin79,
        Self::Nod36,
        Self::Nod34,
        Self::Nod32,
        Self::Nod46A,
        Self::Nod46B,
        Self::Nod46C,
        Self::Nod46D,
        Self::Nod38A,
        Self::Nod38B,
        Self::Nod38C,
        Self::Pod30,
        Self::Sprout73,
        Self::GladeCap87,
        Self::GladeCap109,
        Self::GladeCap93,
        Self::GladeCap84,
        Self::CrushCap86,
        Self::WoodParasol103,
        Self::WoodPad24,
    ];

    fn mesh(self) -> KitMesh {
        match self {
            Self::Cap146 => KitMesh::Cap146,
            Self::Stalk36 => KitMesh::Stalk36,
            Self::Bud44 => KitMesh::Bud44,
            Self::Twin79 => KitMesh::Twin79,
            Self::Nod36
            | Self::Nod34
            | Self::Nod32
            | Self::Nod46A
            | Self::Nod46B
            | Self::Nod46C
            | Self::Nod46D
            | Self::Nod38A
            | Self::Nod38B
            | Self::Nod38C => KitMesh::Nodule,
            Self::Pod30 => KitMesh::Pod30,
            Self::Sprout73 => KitMesh::Sprout73,
            Self::GladeCap87 => KitMesh::GladeCap87,
            Self::GladeCap109 => KitMesh::GladeCap109,
            Self::GladeCap93 => KitMesh::GladeCap93,
            Self::GladeCap84 => KitMesh::GladeCap84,
            Self::CrushCap86 => KitMesh::CrushCap86,
            Self::WoodParasol103 => KitMesh::WoodParasol103,
            Self::WoodPad24 => KitMesh::WoodPad24,
        }
    }

    fn data(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::Cap146 => (TMPL_CAP146_VERTS, TMPL_CAP146_TRIS),
            Self::Stalk36 => (TMPL_STALK36_VERTS, TMPL_STALK36_TRIS),
            Self::Bud44 => (TMPL_BUD44_VERTS, TMPL_BUD44_TRIS),
            Self::Twin79 => (TMPL_TWIN79_VERTS, TMPL_TWIN79_TRIS),
            Self::Nod36 => (TMPL_NOD36_VERTS, TMPL_NOD36_TRIS),
            Self::Nod34 => (TMPL_NOD34_VERTS, TMPL_NOD34_TRIS),
            Self::Nod32 => (TMPL_NOD32_VERTS, TMPL_NOD32_TRIS),
            Self::Nod46A => (TMPL_NOD46_A_VERTS, TMPL_NOD46_A_TRIS),
            Self::Nod46B => (TMPL_NOD46_B_VERTS, TMPL_NOD46_B_TRIS),
            Self::Nod46C => (TMPL_NOD46_C_VERTS, TMPL_NOD46_C_TRIS),
            Self::Nod46D => (TMPL_NOD46_D_VERTS, TMPL_NOD46_D_TRIS),
            Self::Nod38A => (TMPL_NOD38_A_VERTS, TMPL_NOD38_A_TRIS),
            Self::Nod38B => (TMPL_NOD38_B_VERTS, TMPL_NOD38_B_TRIS),
            Self::Nod38C => (TMPL_NOD38_C_VERTS, TMPL_NOD38_C_TRIS),
            Self::Pod30 => (TMPL_POD30_VERTS, TMPL_POD30_TRIS),
            Self::Sprout73 => (TMPL_SPROUT73_VERTS, TMPL_SPROUT73_TRIS),
            Self::GladeCap87 => (TMPL_GLADE_CAP87_VERTS, TMPL_GLADE_CAP87_TRIS),
            Self::GladeCap109 => (TMPL_GLADE_CAP109_VERTS, TMPL_GLADE_CAP109_TRIS),
            Self::GladeCap93 => (TMPL_GLADE_CAP93_VERTS, TMPL_GLADE_CAP93_TRIS),
            Self::GladeCap84 => (TMPL_GLADE_CAP84_VERTS, TMPL_GLADE_CAP84_TRIS),
            Self::CrushCap86 => (TMPL_CRUSH_CAP86_VERTS, TMPL_CRUSH_CAP86_TRIS),
            Self::WoodParasol103 => (TMPL_WOOD_PARASOL103_VERTS, TMPL_WOOD_PARASOL103_TRIS),
            Self::WoodPad24 => (TMPL_WOOD_PAD24_VERTS, TMPL_WOOD_PAD24_TRIS),
        }
    }

    fn candidates(n_tris: usize) -> &'static [Self] {
        match n_tris {
            146 => &[Self::Cap146],
            109 => &[Self::GladeCap109],
            103 => &[Self::WoodParasol103],
            93 => &[Self::GladeCap93],
            87 => &[Self::GladeCap87],
            86 => &[Self::CrushCap86],
            84 => &[Self::GladeCap84],
            79 => &[Self::Twin79],
            73 => &[Self::Sprout73],
            46 => &[Self::Nod46A, Self::Nod46B, Self::Nod46C, Self::Nod46D],
            44 => &[Self::Bud44],
            38 => &[Self::Nod38A, Self::Nod38B, Self::Nod38C],
            36 => &[Self::Stalk36, Self::Nod36],
            34 => &[Self::Nod34],
            32 => &[Self::Nod32],
            30 => &[Self::Pod30],
            24 => &[Self::WoodPad24],
            _ => &[],
        }
    }
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
}

fn parse_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(512);
    let mut normals = Vec::with_capacity(512);
    let mut uvs = Vec::with_capacity(512);
    let mut tris = Vec::with_capacity(1024);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0
                    && vi <= positions.len()
                    && ti > 0
                    && ti <= uvs.len()
                    && ni > 0
                    && ni <= normals.len()
                {
                    fv.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    ParsedBakedObj { positions, normals, uvs, tris }
}

struct ParsedMeshes {
    cap_146: ParsedBakedObj,
    stalk_36: ParsedBakedObj,
    bud_44: ParsedBakedObj,
    nodule: ParsedBakedObj,
    twin_79: ParsedBakedObj,
    pod_30: ParsedBakedObj,
    sprout_73: ParsedBakedObj,
    glade_cap_87: ParsedBakedObj,
    glade_cap_109: ParsedBakedObj,
    glade_cap_93: ParsedBakedObj,
    glade_cap_84: ParsedBakedObj,
    crush_cap_86: ParsedBakedObj,
    wood_parasol_103: ParsedBakedObj,
    wood_pad_24: ParsedBakedObj,
}

impl ParsedMeshes {
    fn get(&self, kind: KitMesh) -> &ParsedBakedObj {
        match kind {
            KitMesh::Cap146 => &self.cap_146,
            KitMesh::Stalk36 => &self.stalk_36,
            KitMesh::Bud44 => &self.bud_44,
            KitMesh::Nodule => &self.nodule,
            KitMesh::Twin79 => &self.twin_79,
            KitMesh::Pod30 => &self.pod_30,
            KitMesh::Sprout73 => &self.sprout_73,
            KitMesh::GladeCap87 => &self.glade_cap_87,
            KitMesh::GladeCap109 => &self.glade_cap_109,
            KitMesh::GladeCap93 => &self.glade_cap_93,
            KitMesh::GladeCap84 => &self.glade_cap_84,
            KitMesh::CrushCap86 => &self.crush_cap_86,
            KitMesh::WoodParasol103 => &self.wood_parasol_103,
            KitMesh::WoodPad24 => &self.wood_pad_24,
        }
    }
}

fn parsed_meshes() -> &'static ParsedMeshes {
    static CACHE: OnceLock<ParsedMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedMeshes {
        cap_146: parse_obj(CAP_146T_OBJ),
        stalk_36: parse_obj(STALK_36T_OBJ),
        bud_44: parse_obj(BUD_44T_OBJ),
        nodule: parse_obj(NODULE_OBJ),
        twin_79: parse_obj(TWIN_79T_OBJ),
        pod_30: parse_obj(POD_30T_OBJ),
        sprout_73: parse_obj(SPROUT_73T_OBJ),
        glade_cap_87: parse_obj(CAP_87T_OBJ),
        glade_cap_109: parse_obj(CAP_109T_OBJ),
        glade_cap_93: parse_obj(CAP_93T_OBJ),
        glade_cap_84: parse_obj(CAP_84T_OBJ),
        crush_cap_86: parse_obj(CAP_86T_OBJ),
        wood_parasol_103: parse_obj(PARASOL_103T_OBJ),
        wood_pad_24: parse_obj(PAD_24T_OBJ),
    })
}

struct BakedAtlases {
    hero_cap_albedo_mips: Vec<Vec<u8>>,
    hero_cap_pbr_mips: Vec<Vec<u8>>,
    stalk_buds_albedo_mips: Vec<Vec<u8>>,
    stalk_buds_pbr_mips: Vec<Vec<u8>>,
    glade_caps_albedo_mips: Vec<Vec<u8>>,
    glade_caps_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf =
        vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE, "{label} width");
    assert_eq!(info.height, ATLAS_SIZE, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn decode_mips(bytes: &[u8], label: &str) -> Vec<Vec<u8>> {
    TextureData::from_images(vec![decode_rgba_png(bytes, label)])
        .unwrap_or_else(|| panic!("{label} mips"))
        .mips
}

fn baked_atlases() -> &'static BakedAtlases {
    static CACHE: OnceLock<BakedAtlases> = OnceLock::new();
    CACHE.get_or_init(|| BakedAtlases {
        hero_cap_albedo_mips: decode_mips(HERO_CAP_ALBEDO_PNG, "giant_mush_hero_cap_albedo"),
        hero_cap_pbr_mips: decode_mips(HERO_CAP_PBR_PNG, "giant_mush_hero_cap_pbr"),
        stalk_buds_albedo_mips: decode_mips(STALK_BUDS_ALBEDO_PNG, "giant_mush_stalk_buds_albedo"),
        stalk_buds_pbr_mips: decode_mips(STALK_BUDS_PBR_PNG, "giant_mush_stalk_buds_pbr"),
        glade_caps_albedo_mips: decode_mips(GLADE_CAPS_ALBEDO_PNG, "giant_mush_glade_caps_albedo"),
        glade_caps_pbr_mips: decode_mips(GLADE_CAPS_PBR_PNG, "giant_mush_glade_caps_pbr"),
    })
}

/// Pre-parses all 14 Giant Veined Mushroom OBJs and decodes all 6 1024×1024 Cycles-baked
/// PBR atlases off the render thread for hitch-free level loads.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlases();
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct AffineFit {
    a: [[f64; 3]; 3],
    t: [f64; 3],
    normal_mat: [[f64; 3]; 3],
    det: f64,
    norm_rms: f64,
}

impl AffineFit {
    #[inline]
    fn transform_point(&self, p: Vec3) -> Vec3 {
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        Vec3::new(
            (self.a[0][0] * x + self.a[0][1] * y + self.a[0][2] * z + self.t[0]) as f32,
            (self.a[1][0] * x + self.a[1][1] * y + self.a[1][2] * z + self.t[1]) as f32,
            (self.a[2][0] * x + self.a[2][1] * y + self.a[2][2] * z + self.t[2]) as f32,
        )
    }

    #[inline]
    fn transform_normal(&self, n: Vec3) -> Vec3 {
        let (x, y, z) = (n.x as f64, n.y as f64, n.z as f64);
        let nx = self.normal_mat[0][0] * x + self.normal_mat[0][1] * y + self.normal_mat[0][2] * z;
        let ny = self.normal_mat[1][0] * x + self.normal_mat[1][1] * y + self.normal_mat[1][2] * z;
        let nz = self.normal_mat[2][0] * x + self.normal_mat[2][1] * y + self.normal_mat[2][2] * z;
        Vec3::new(nx as f32, ny as f32, nz as f32).normalize_or(Vec3::Z)
    }
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn inv_transpose3(m: &[[f64; 3]; 3]) -> Option<([[f64; 3]; 3], f64)> {
    let d = det3(m);
    if !d.is_finite() || d.abs() < MIN_ABS_DET {
        return None;
    }
    let inv_d = 1.0 / d;
    let c00 = (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv_d;
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]) * inv_d;
    let c02 = (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv_d;
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv_d;
    let c11 = (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_d;
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv_d;
    let c20 = (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_d;
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv_d;
    let c22 = (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_d;
    let nt = [[c00, c01, c02], [c10, c11, c12], [c20, c21, c22]];
    if nt.iter().flatten().all(|v| v.is_finite()) {
        Some((nt, d))
    } else {
        None
    }
}

fn solve_3x3_multi(mut lhs: [[f64; 3]; 3], mut rhs: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    for col in 0..3 {
        let mut piv = col;
        let mut best = lhs[col][col].abs();
        for (r, row) in lhs.iter().enumerate().skip(col + 1) {
            let v = row[col].abs();
            if v > best {
                best = v;
                piv = r;
            }
        }
        if !best.is_finite() || best < 1e-12 {
            return None;
        }
        if piv != col {
            lhs.swap(col, piv);
            rhs.swap(col, piv);
        }
        let diag = lhs[col][col];
        for j in col..3 {
            lhs[col][j] /= diag;
        }
        for j in 0..3 {
            rhs[col][j] /= diag;
        }
        for r in 0..3 {
            if r == col {
                continue;
            }
            let f = lhs[r][col];
            for j in col..3 {
                lhs[r][j] -= f * lhs[col][j];
            }
            for j in 0..3 {
                rhs[r][j] -= f * rhs[col][j];
            }
        }
    }
    if rhs.iter().flatten().all(|v| v.is_finite()) {
        Some(rhs)
    } else {
        None
    }
}

fn fit_affine_with_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u8; 3]],
    dst_verts: &[Vertex],
    swap_12: bool,
) -> Option<AffineFit> {
    let n = tmpl_tris.len() * 3;
    if dst_verts.len() != n || n < 9 {
        return None;
    }
    let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };

    let mut s_mean = [0.0f64; 3];
    let mut d_mean = [0.0f64; 3];
    let mut d_lo = [f64::INFINITY; 3];
    let mut d_hi = [f64::NEG_INFINITY; 3];

    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            for axis in 0..3 {
                let sv = sp[axis] as f64;
                let dv = dp[axis] as f64;
                if !dv.is_finite() {
                    return None;
                }
                s_mean[axis] += sv;
                d_mean[axis] += dv;
                if dv < d_lo[axis] {
                    d_lo[axis] = dv;
                }
                if dv > d_hi[axis] {
                    d_hi[axis] = dv;
                }
            }
        }
    }
    let inv_n = 1.0 / (n as f64);
    for axis in 0..3 {
        s_mean[axis] *= inv_n;
        d_mean[axis] *= inv_n;
    }
    let dst_diag = ((d_hi[0] - d_lo[0]).powi(2)
        + (d_hi[1] - d_lo[1]).powi(2)
        + (d_hi[2] - d_lo[2]).powi(2))
    .sqrt();
    if !dst_diag.is_finite() || dst_diag < 1e-3 {
        return None;
    }

    let mut sts = [[0.0f64; 3]; 3];
    let mut std = [[0.0f64; 3]; 3];
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let sc = [
                sp[0] as f64 - s_mean[0],
                sp[1] as f64 - s_mean[1],
                sp[2] as f64 - s_mean[2],
            ];
            let dc = [
                dp[0] as f64 - d_mean[0],
                dp[1] as f64 - d_mean[1],
                dp[2] as f64 - d_mean[2],
            ];
            for r in 0..3 {
                for c_idx in 0..3 {
                    sts[r][c_idx] += sc[r] * sc[c_idx];
                    std[r][c_idx] += sc[r] * dc[c_idx];
                }
            }
        }
    }

    let x = solve_3x3_multi(sts, std)?;
    let a = [
        [x[0][0], x[1][0], x[2][0]],
        [x[0][1], x[1][1], x[2][1]],
        [x[0][2], x[1][2], x[2][2]],
    ];
    let (normal_mat, det) = inv_transpose3(&a)?;

    for col in 0..3 {
        let col_len = (a[0][col].powi(2) + a[1][col].powi(2) + a[2][col].powi(2)).sqrt();
        if !col_len.is_finite() || !(1e-3..=250.0).contains(&col_len) {
            return None;
        }
    }

    let t = [
        d_mean[0] - (a[0][0] * s_mean[0] + a[0][1] * s_mean[1] + a[0][2] * s_mean[2]),
        d_mean[1] - (a[1][0] * s_mean[0] + a[1][1] * s_mean[1] + a[1][2] * s_mean[2]),
        d_mean[2] - (a[2][0] * s_mean[0] + a[2][1] * s_mean[1] + a[2][2] * s_mean[2]),
    ];

    let mut err_sq_sum = 0.0f64;
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let (sx, sy, sz) = (sp[0] as f64, sp[1] as f64, sp[2] as f64);
            let px = a[0][0] * sx + a[0][1] * sy + a[0][2] * sz + t[0];
            let py = a[1][0] * sx + a[1][1] * sy + a[1][2] * sz + t[1];
            let pz = a[2][0] * sx + a[2][1] * sy + a[2][2] * sz + t[2];
            let ex = px - dp[0] as f64;
            let ey = py - dp[1] as f64;
            let ez = pz - dp[2] as f64;
            err_sq_sum += ex * ex + ey * ey + ez * ez;
        }
    }
    let norm_rms = (err_sq_sum * inv_n).sqrt() / dst_diag;
    if !norm_rms.is_finite() || norm_rms >= MAX_NORMALIZED_RMS {
        return None;
    }

    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

fn match_template(dst_verts: &[Vertex]) -> Option<(KitTemplate, AffineFit)> {
    if dst_verts.len() % 3 != 0 {
        return None;
    }
    let cands = KitTemplate::candidates(dst_verts.len() / 3);
    if cands.is_empty() {
        return None;
    }
    let mut best: Option<(KitTemplate, AffineFit)> = None;
    for &tmpl in cands {
        let (tv, tt) = tmpl.data();
        let direct = fit_affine_with_order(tv, tt, dst_verts, false);
        let cand_fit = if let Some(fit) = direct {
            if fit.norm_rms < 0.005 {
                Some(fit)
            } else {
                match fit_affine_with_order(tv, tt, dst_verts, true) {
                    Some(sw) if sw.norm_rms < fit.norm_rms => Some(sw),
                    _ => Some(fit),
                }
            }
        } else {
            fit_affine_with_order(tv, tt, dst_verts, true)
        };
        if let Some(fit) = cand_fit {
            if best.is_none_or(|(_, prev)| fit.norm_rms < prev.norm_rms) {
                best = Some((tmpl, fit));
            }
        }
    }
    best
}

fn split_connected_components(verts: &[Vertex]) -> Vec<Vec<usize>> {
    let n_tris = verts.len() / 3;
    if n_tris == 0 {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..n_tris).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut first_tri_by_vkey: HashMap<[i64; 3], usize> = HashMap::with_capacity(n_tris * 2);
    for ti in 0..n_tris {
        for k in 0..3 {
            let p = verts[ti * 3 + k].position;
            let key = [
                (p[0] * CC_WELD_SCALE).round() as i64,
                (p[1] * CC_WELD_SCALE).round() as i64,
                (p[2] * CC_WELD_SCALE).round() as i64,
            ];
            if let Some(&prev_ti) = first_tri_by_vkey.get(&key) {
                let ra = find(&mut parent, ti);
                let rb = find(&mut parent, prev_ti);
                if ra != rb {
                    parent[ra] = rb;
                }
            } else {
                first_tri_by_vkey.insert(key, ti);
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    for ti in 0..n_tris {
        let r = find(&mut parent, ti);
        let entry = by_root.entry(r).or_insert_with(|| {
            order.push(r);
            Vec::new()
        });
        entry.push(ti);
    }
    order.into_iter().filter_map(|r| by_root.remove(&r)).collect()
}

fn component_vertex_color(verts: &[Vertex]) -> [f32; 4] {
    if verts.is_empty() {
        return [1.0; 4];
    }
    let mut sum = [0.0f64; 3];
    for v in verts {
        sum[0] += v.color[0] as f64;
        sum[1] += v.color[1] as f64;
        sum[2] += v.color[2] as f64;
    }
    let inv = 1.0 / (verts.len() as f64);
    [
        ((sum[0] * inv) as f32).clamp(0.76, 1.24),
        ((sum[1] * inv) as f32).clamp(0.76, 1.24),
        ((sum[2] * inv) as f32).clamp(0.76, 1.24),
        1.0,
    ]
}

fn append_transformed_mesh(
    out: &mut Vec<Vertex>,
    mesh_kind: KitMesh,
    fit: &AffineFit,
    color: [f32; 4],
) {
    let mesh = parsed_meshes().get(mesh_kind);
    out.reserve(mesh.tris.len() * 3);
    let order = if fit.det < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };
    for &tri in &mesh.tris {
        for &k in &order {
            let (vi, ti, ni) = tri[k];
            let wp = fit.transform_point(mesh.positions[vi]);
            let wn = fit.transform_normal(mesh.normals[ni]);
            let uv = mesh.uvs[ti];
            out.push(Vertex {
                position: wp.into(),
                color,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_kit_material(
    scene: &mut LevelSceneData,
    kind: KitMaterial,
    sector_fog: SectorFogOverride,
) -> usize {
    let alb_path = kind.primary_tex_path();
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let atlases = baked_atlases();
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let (pbr_path, alb_mips, pbr_mips, normal_strength, sss) = match kind {
        KitMaterial::HeroCap => (
            HERO_CAP_PBR_TEX_PATH,
            &atlases.hero_cap_albedo_mips,
            &atlases.hero_cap_pbr_mips,
            1.28,
            0.22,
        ),
        KitMaterial::StalkBuds => (
            STALK_BUDS_PBR_TEX_PATH,
            &atlases.stalk_buds_albedo_mips,
            &atlases.stalk_buds_pbr_mips,
            1.22,
            0.16,
        ),
        KitMaterial::GladeCaps => (
            GLADE_CAPS_PBR_TEX_PATH,
            &atlases.glade_caps_albedo_mips,
            &atlases.glade_caps_pbr_mips,
            1.28,
            0.22,
        ),
    };

    let tex0 = get_or_register_tex_slot(scene, alb_path, alb_mips);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, pbr_mips);
    let mat = MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 0.55,
            normal_strength,
            sss,
            sss_tint: [0.0; 3],
            fur: None,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    };

    let mat_slot = scene.materials.len();
    scene.materials.push(mat);
    mat_slot
}

/// Summary statistics for Giant Veined Mushroom upgrades.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GiantMushroomUpgradeStats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub cap_146: usize,
    pub stalk_36: usize,
    pub bud_44: usize,
    pub twin_79: usize,
    pub nodules: usize,
    pub pod_30: usize,
    pub sprout_73: usize,
    pub glade_caps: usize,
    pub wood_parasols: usize,
    pub wood_pads: usize,
    pub unmatched_ccs_preserved: usize,
}

fn record_match(stats: &mut GiantMushroomUpgradeStats, tmpl: KitTemplate) {
    match tmpl {
        KitTemplate::Cap146 => stats.cap_146 += 1,
        KitTemplate::Stalk36 => stats.stalk_36 += 1,
        KitTemplate::Bud44 => stats.bud_44 += 1,
        KitTemplate::Twin79 => stats.twin_79 += 1,
        KitTemplate::Nod36
        | KitTemplate::Nod34
        | KitTemplate::Nod32
        | KitTemplate::Nod46A
        | KitTemplate::Nod46B
        | KitTemplate::Nod46C
        | KitTemplate::Nod46D
        | KitTemplate::Nod38A
        | KitTemplate::Nod38B
        | KitTemplate::Nod38C => stats.nodules += 1,
        KitTemplate::Pod30 => stats.pod_30 += 1,
        KitTemplate::Sprout73 => stats.sprout_73 += 1,
        KitTemplate::GladeCap87
        | KitTemplate::GladeCap109
        | KitTemplate::GladeCap93
        | KitTemplate::GladeCap84
        | KitTemplate::CrushCap86 => stats.glade_caps += 1,
        KitTemplate::WoodParasol103 => stats.wood_parasols += 1,
        KitTemplate::WoodPad24 => stats.wood_pads += 1,
    }
}

fn push_grouped_verts(
    groups: &mut Vec<(KitMaterial, Vec<Vertex>)>,
    mesh_kind: KitMesh,
    fit: &AffineFit,
    color: [f32; 4],
) {
    let mat_kind = mesh_kind.material();
    if let Some((_, buf)) = groups.iter_mut().find(|(k, _)| *k == mat_kind) {
        append_transformed_mesh(buf, mesh_kind, fit, color);
    } else {
        let mut buf = Vec::new();
        append_transformed_mesh(&mut buf, mesh_kind, fit, color);
        groups.push((mat_kind, buf));
    }
}

fn compute_bounds(verts: &[Vertex]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let mut lo = Vec3::MAX;
    let mut hi = Vec3::MIN;
    let mut sum = Vec3::ZERO;
    for v in verts {
        let p = Vec3::from(v.position);
        lo = lo.min(p);
        hi = hi.max(p);
        sum += p;
    }
    let center = sum / verts.len().max(1) as f32;
    (center.into(), lo.into(), hi.into())
}

/// Upgrades all Giant Veined Mushroom & Botanical Nodule draws (`wood/wood_veg03.gf`)
/// inside `scene` with Cycles-baked organic PBR + Beer-Lambert SSS kits, preserving all
/// tall hanging vines, roots, tendrils, and unrelated stalks completely untouched!
pub(crate) fn upgrade_giant_veined_mushrooms(scene: &mut LevelSceneData) {
    let _ = upgrade_giant_veined_mushrooms_with_stats(scene);
}

pub(crate) fn upgrade_giant_veined_mushrooms_with_stats(
    scene: &mut LevelSceneData,
) -> GiantMushroomUpgradeStats {
    let mut stats = GiantMushroomUpgradeStats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_giant_mush_procedural_albedo_path(&t.path))
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<usize> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        if d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.modern_material.is_some()
            || d.vertices.len() < 3
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let is_veg03 = mat
            .layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| is_wood_veg03_texture(&t.path));
        if is_veg03 {
            targets.push(di);
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let mut new_draws: Vec<DrawData> = Vec::new();
    let mut added_modern_tris = 0usize;

    for di in targets {
        let orig_range = scene.draws[di].vertices.clone();
        let start = orig_range.start as usize;
        let end = orig_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() {
            continue;
        }
        let orig_mat_idx = scene.draws[di].material;
        let owner_node = scene.draws[di].node;
        let owner_sector = scene.draws[di].sector;
        let initially_hidden = scene.draws[di].initially_hidden;
        let no_reflection = scene.draws[di].no_reflection;
        let sector_fog = scene.materials[orig_mat_idx].sector_fog;

        let mut matched_groups: Vec<(KitMaterial, Vec<Vertex>)> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();

        // 1. Whole-draw fast path (single-CC draws).
        if let Some((tmpl, fit)) = match_template(&scene.vertices[start..end]) {
            let color = component_vertex_color(&scene.vertices[start..end]);
            push_grouped_verts(&mut matched_groups, tmpl.mesh(), &fit, color);
            record_match(&mut stats, tmpl);
        } else {
            // 2. Per-connected-component decomposition (handles `intro_15` cap+buds nodes,
            //    mixed world-sector draws containing stalks + nodules + hanging vines, etc.).
            let draw_slice = &scene.vertices[start..end];
            let comps = split_connected_components(draw_slice);
            let mut cc_buf: Vec<Vertex> = Vec::new();
            for tri_indices in comps {
                cc_buf.clear();
                cc_buf.reserve(tri_indices.len() * 3);
                for &ti in &tri_indices {
                    cc_buf.push(draw_slice[ti * 3]);
                    cc_buf.push(draw_slice[ti * 3 + 1]);
                    cc_buf.push(draw_slice[ti * 3 + 2]);
                }
                if let Some((tmpl, fit)) = match_template(&cc_buf) {
                    let color = component_vertex_color(&cc_buf);
                    push_grouped_verts(&mut matched_groups, tmpl.mesh(), &fit, color);
                    record_match(&mut stats, tmpl);
                } else {
                    unmatched_verts.extend_from_slice(&cc_buf);
                    stats.unmatched_ccs_preserved += 1;
                }
            }
        }

        if matched_groups.is_empty() {
            continue;
        }

        stats.draws_upgraded += 1;

        if unmatched_verts.is_empty() && matched_groups.len() == 1 {
            // Clean 100% in-place upgrade (zero extra draw calls!)
            let (mat_kind, verts) = matched_groups.pop().unwrap();
            let kit_mat = get_or_register_kit_material(scene, mat_kind, sector_fog);
            let mod_start = scene.vertices.len() as u32;
            added_modern_tris += verts.len() / 3;
            scene.vertices.extend_from_slice(&verts);
            let mod_end = scene.vertices.len() as u32;
            let draw = &mut scene.draws[di];
            draw.modern_vertices = Some(mod_start..mod_end);
            draw.modern_material = Some(kit_mat);
        } else {
            // Hybrid draw: preserve unmatched vines/roots/stalks on original draw (original
            // `wood_veg03.gf` material untouched), and emit matched mushroom groups on companion
            // `vertices: 0..0` draws so Classic (`F1`) & Original Models (`M`) toggle atomically!
            stats.hybrid_draws += 1;
            let mut groups_iter = matched_groups.into_iter();
            if !unmatched_verts.is_empty() {
                let unm_start = scene.vertices.len() as u32;
                scene.vertices.extend_from_slice(&unmatched_verts);
                let unm_end = scene.vertices.len() as u32;
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(unm_start..unm_end);
                draw.modern_material = None;
            } else if let Some((first_kind, first_verts)) = groups_iter.next() {
                let first_mat = get_or_register_kit_material(scene, first_kind, sector_fog);
                let mod_start = scene.vertices.len() as u32;
                added_modern_tris += first_verts.len() / 3;
                scene.vertices.extend_from_slice(&first_verts);
                let mod_end = scene.vertices.len() as u32;
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(mod_start..mod_end);
                draw.modern_material = Some(first_mat);
            }

            for (mat_kind, verts) in groups_iter {
                if verts.is_empty() {
                    continue;
                }
                let kit_mat = get_or_register_kit_material(scene, mat_kind, sector_fog);
                let (center, lo, hi) = compute_bounds(&verts);
                let m_start = scene.vertices.len() as u32;
                added_modern_tris += verts.len() / 3;
                scene.vertices.extend_from_slice(&verts);
                let m_end = scene.vertices.len() as u32;

                new_draws.push(DrawData {
                    vertices: 0..0,
                    modern_vertices: Some(m_start..m_end),
                    modern_material: Some(kit_mat),
                    node: owner_node,
                    sector: owner_sector,
                    material: kit_mat,
                    center,
                    lo,
                    hi,
                    plane: None,
                    initially_hidden,
                    double_sided: false,
                    is_flame: false,
                    is_cauldron_legacy: false,
                    modern_only: false,
                    reflection_only: false,
                    no_reflection,
                    diamond_material: None,
                });
            }
        }
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Canonical 2003 Indexed Vertex & Triangle Templates (Extracted From .lvl Files)
// =============================================================================
// Auto-generated indexed canonical 2003 templates for `giant_veined_mushroom.rs`.
const TMPL_CAP146_VERTS: &[[f32; 3]] = &[
    [1.355, -1.0959, 0.82169], [0.56719, -1.4481, 0.076131], [1.8434, -2.5536, 0.48765],
    [1.5169, 0.71321, 1.2926], [1.4459, -0.31374, 0.47553], [2.8964, 0.34823, 1.2424],
    [0.036992, 1.8306, 1.3448], [0.77576, 1.164, 0.60719], [0.85754, 2.6999, 1.0751],
    [-1.473, 0.957, 1.0565], [-0.84863, 1.4081, 0.50443], [-2.0411, 2.4268, 0.79789],
    [-1.7547, -0.67279, 0.64842], [-1.6477, 0.23718, 0.28166], [-3.1968, -0.11691, 0.54002],
    [-0.31477, -1.7865, 0.56764], [-1.0618, -1.1921, 0.17187], [-1.3684, -2.616, 0.29623],
    [3.4892, -0.46527, -0.66321], [3.6483, -1.2177, -0.68987], [2.045, -0.1119, -1.3815],
    [2.6139, -0.51627, 0.83293], [3.4647, -1.3442, 0.30985], [3.7012, 0.47906, -0.70239],
    [-1.586, 2.9915, -0.73857], [-1.0479, 3.5869, -0.75714], [-0.77682, 1.3497, -1.5445],
    [-0.8868, 2.9919, 0.97699], [-1.3595, 2.4103, 0.85249], [-2.2551, 3.0097, -0.72552],
    [-2.916, 0.46903, 0.5137], [-3.4648, 0.5442, -0.64113], [-3.7012, -0.098007, -0.71692],
    [-1.7665, -2.0402, 0.29888], [-1.5731, -3.1262, -1.0878], [1.3551, 1.9559, 1.0052],
    [1.7684, 2.6046, -0.86982], [1.2443, 3.2408, 0.38645], [-1.4291, -0.13064, -1.3815],
    [1.6044, -3.1534, -0.84295], [0.98869, -3.5479, -0.88314], [1.0241, -1.4035, -1.3815],
    [1.1197, -2.5967, 0.13843], [0.6923, -3.4191, -0.28778], [2.2638, -2.9476, 0.14366],
    [2.7983, -1.2241, 0.93148], [-0.10815, -0.044251, -1.1034e-05], [2.2926, -3.1513, -0.81916],
    [3.2187, -2.3001, -0.75604], [3.146, -2.2772, 0.26196], [2.5859, -1.9805, 0.95715],
    [0.66987, -3.009, 0.18292], [-0.47875, -3.1693, 0.48755], [-1.918, -2.5736, -1.1243],
    [-0.57515, -1.7468, -1.3815], [-0.57296, -3.6129, -0.27747], [-0.43223, -3.6925, -0.98742],
    [-2.3976, -1.8614, 0.53388], [-2.576, -2.3659, -1.2372], [-3.5859, -1.4831, -0.88177],
    [-3.2064, -1.227, 0.58622], [-3.1243, 1.0759, 0.75199], [-3.6684, 1.1164, 0.1045],
    [-2.8532, 1.9695, 0.91838], [-3.3405, 2.1637, 0.048326], [-3.6723, 1.1636, -0.65202],
    [-3.2148, 2.3279, -0.68767], [1.3091, 3.315, -0.84937], [1.095, 1.4, -1.3815],
    [0.25115, 3.6925, -0.8046], [0.1338, 3.081, 1.2767], [0.35211, 3.6474, 0.40121],
    [2.1186, 1.9465, 1.353], [2.7524, 1.2892, 1.5445], [3.2231, 1.683, 0.30682],
    [2.528, 2.3373, -0.83456], [3.3941, 1.6386, -0.93997],
];
const TMPL_CAP146_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [18, 19, 20], [21, 22, 18],
    [21, 23, 5], [24, 25, 26], [27, 25, 24], [28, 24, 29], [30, 31, 32], [33, 34, 17], [29, 24, 26], [35, 36, 37],
    [21, 18, 23], [32, 31, 38], [28, 29, 11], [39, 40, 41], [30, 32, 14], [42, 43, 39], [23, 18, 20], [42, 39, 44],
    [45, 22, 21], [46, 0, 4], [44, 39, 47], [47, 39, 41], [48, 41, 20], [19, 48, 20], [22, 49, 19], [50, 22, 45],
    [4, 0, 45], [51, 43, 42], [46, 15, 1], [52, 43, 51], [1, 15, 51], [33, 53, 34], [34, 53, 54], [55, 34, 56],
    [56, 34, 41], [57, 53, 33], [46, 12, 16], [53, 58, 54], [57, 58, 53], [58, 59, 54], [60, 59, 58], [60, 58, 57],
    [16, 12, 57], [61, 62, 30], [46, 9, 13], [63, 64, 62], [13, 9, 61], [31, 65, 38], [62, 65, 31], [64, 29, 66],
    [66, 29, 26], [66, 26, 38], [27, 24, 28], [46, 6, 10], [37, 36, 67], [67, 36, 68], [69, 68, 26], [25, 69, 26],
    [70, 71, 25], [70, 25, 27], [10, 6, 27], [72, 36, 35], [46, 3, 7], [73, 74, 72], [7, 3, 72], [36, 75, 68],
    [72, 75, 36], [74, 23, 76], [76, 23, 68], [46, 10, 9], [11, 29, 64], [65, 66, 38], [64, 66, 65], [46, 7, 6],
    [8, 71, 70], [37, 67, 69], [69, 67, 68], [46, 4, 3], [5, 23, 74], [75, 76, 68], [74, 76, 75], [23, 20, 68],
    [46, 1, 0], [2, 49, 50], [44, 47, 48], [48, 47, 41], [46, 16, 15], [17, 34, 55], [40, 56, 41], [55, 56, 40],
    [34, 54, 41], [46, 13, 12], [14, 59, 60], [14, 32, 59], [59, 32, 38], [59, 38, 54], [16, 57, 33], [16, 33, 17],
    [13, 61, 30], [13, 30, 14], [10, 27, 28], [10, 28, 11], [7, 72, 35], [7, 35, 8], [4, 45, 21], [4, 21, 5],
    [1, 51, 42], [1, 42, 2], [15, 17, 52], [15, 52, 51], [12, 14, 60], [12, 60, 57], [9, 11, 63], [9, 63, 61],
    [6, 8, 70], [6, 70, 27], [3, 5, 73], [3, 73, 72], [0, 2, 50], [0, 50, 45], [8, 37, 71], [71, 69, 25],
    [71, 37, 69], [35, 37, 8], [43, 55, 40], [17, 55, 52], [52, 55, 43], [43, 40, 39], [72, 74, 75], [5, 74, 73],
    [62, 64, 65], [11, 64, 63], [30, 62, 31], [63, 62, 61], [49, 44, 48], [42, 44, 2], [2, 44, 49], [49, 48, 19],
    [50, 49, 22], [22, 19, 18],
];

const TMPL_STALK36_VERTS: &[[f32; 3]] = &[
    [2.2564, 0.22608, -0.92184], [1.0314, 1.9097, -1.5186], [0.64428, 1.8371, 1.9819],
    [1.5942, 0.32519, 1.9819], [-1.3342, 2.0025, -1.8765], [-1.2276, 1.7868, 1.9819],
    [-2.2564, -0.22443, -1.5943], [-1.8799, 0.30646, 1.9819], [-1.0597, -2.0025, -0.98479],
    [-1.0259, -1.3097, 1.9819], [1.3559, -1.6155, -0.63442], [0.57332, -0.96645, 1.9819],
    [1.6524, -0.21063, -2.1671], [0.66154, 1.1429, -2.4841], [-1.2082, 1.2165, -2.7282],
    [-1.7467, -0.54898, -2.6315], [-0.77702, -1.9778, -2.3119], [0.96599, -1.688, -2.0794],
    [0.64428, 1.8371, 2.7282], [1.5942, 0.32519, 2.7282], [-1.2276, 1.7868, 2.7282],
    [-1.8799, 0.30646, 2.7282], [-1.0259, -1.3097, 2.7282], [0.57332, -0.96645, 2.6022],
];
const TMPL_STALK36_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [4, 6, 7], [7, 5, 4], [6, 8, 9], [9, 7, 6],
    [8, 10, 11], [11, 9, 8], [10, 0, 3], [3, 11, 10], [12, 13, 1], [1, 0, 12], [13, 14, 4], [4, 1, 13],
    [14, 15, 6], [6, 4, 14], [15, 16, 8], [8, 6, 15], [16, 17, 10], [10, 8, 16], [17, 12, 0], [0, 10, 17],
    [18, 19, 3], [3, 2, 18], [20, 18, 2], [2, 5, 20], [21, 20, 5], [5, 7, 21], [22, 21, 7], [7, 9, 22],
    [23, 22, 9], [9, 11, 23], [19, 23, 11], [11, 3, 19],
];

const TMPL_BUD44_VERTS: &[[f32; 3]] = &[
    [-0.028611, 0.1525, 0.67232], [-0.82644, 0.52666, 0.30077], [-0.90914, -0.068173, 0.45531],
    [0.78198, -0.32694, 0.63421], [0.22449, -0.68204, 0.67618], [-0.47581, -0.56812, 0.60934],
    [0.42373, 0.79689, 0.36096], [0.86405, 0.2951, 0.52187], [-0.27596, 0.88373, 0.25243],
    [-0.9572, -0.262, 0.28374], [-0.49129, -0.69495, 0.39552], [0.21713, -0.79468, 0.49686],
    [0.84775, -0.38022, 0.4596], [0.9572, 0.24023, 0.34386], [0.55553, 0.88654, 0.13808],
    [-0.28389, 0.88165, 0.057887], [-0.90078, 0.43049, 0.086299], [-0.0083521, -0.36174, -0.001927],
    [0.15145, -0.4205, 0.026906], [0.2763, -0.29426, -0.000753], [0.084972, -0.20635, -0.030784],
    [0.34864, -0.83337, -0.65007], [0.49325, -0.88654, -0.62398], [0.60622, -0.7723, -0.64901],
    [0.43309, -0.69276, -0.67618],
];
const TMPL_BUD44_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 18], [10, 18, 11], [11, 18, 12], [12, 18, 19], [12, 19, 13], [13, 19, 20], [13, 20, 14],
    [14, 20, 15], [16, 20, 17], [15, 20, 16], [16, 17, 9], [21, 22, 18], [18, 17, 21], [22, 23, 19], [19, 18, 22],
    [23, 24, 20], [20, 19, 23], [24, 21, 17], [17, 20, 24],
];

const TMPL_TWIN79_VERTS: &[[f32; 3]] = &[
    [-0.2243, 0.64328, 0.12788], [-0.38531, 0.3274, -0.23402], [-0.28299, 0.16174, 0.057583],
    [0.11911, 0.91584, 0.36687], [0.10791, 0.57311, 0.44119], [-0.052546, 0.26295, 0.2977],
    [-0.23746, 0.98548, -0.16177], [-0.033644, 1.0897, 0.12098], [-0.374, 0.66685, -0.31229],
    [-0.054152, -0.0063753, -0.035973], [0.15288, 0.12127, 0.24895], [0.31201, 0.51271, 0.40315],
    [0.33413, 0.94524, 0.2938], [0.24106, 1.1518, 0.079716], [-0.050344, 1.0333, -0.27451],
    [-0.25327, 0.64123, -0.44747], [-0.24666, 0.21163, -0.35307], [0.17168, 0.54805, -0.083748],
    [0.20104, 0.65113, -0.072758], [0.58111, 0.52502, -0.35007], [-0.44074, -0.62724, 0.15199],
    [-0.39782, -1.0363, -0.26782], [-0.16823, -1.1159, 0.025749], [-0.27885, -0.14512, 0.42921],
    [-0.073214, -0.48562, 0.51543], [-0.033365, -0.88874, 0.34898], [-0.66974, -0.30265, -0.184],
    [-0.53731, -0.072473, 0.14397], [-0.60127, -0.69889, -0.35862], [0.13523, -1.1518, -0.038082],
    [0.25599, -0.89679, 0.29242], [0.16351, -0.41544, 0.4713], [-0.088247, 0.019324, 0.34445],
    [-0.5179, -0.13794, -0.31478], [-0.46763, -0.64754, -0.51543], [-0.18978, -1.0613, -0.40591],
    [0.02804, -0.52002, -0.091812], [0.029215, -0.43054, -0.034763], [-0.0319, -0.35088, -0.080757],
    [-0.043303, -0.45858, -0.15393], [0.66974, -0.26751, -0.38086], [0.61498, -0.15495, -0.39667],
    [0.60466, -0.25241, -0.46289],
];
const TMPL_TWIN79_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 11], [11, 17, 12], [12, 17, 18], [12, 18, 13], [13, 18, 17], [13, 17, 14], [14, 17, 15],
    [15, 17, 16], [16, 17, 9], [18, 17, 19], [17, 18, 19], [20, 21, 22], [23, 20, 24], [20, 25, 24], [26, 20, 27],
    [20, 23, 27], [21, 20, 28], [20, 26, 28], [25, 20, 22], [22, 29, 30], [22, 30, 25], [25, 30, 31], [25, 31, 24],
    [24, 31, 32], [24, 32, 23], [23, 32, 2], [23, 2, 27], [27, 2, 33], [27, 33, 26], [26, 33, 34], [26, 34, 28],
    [28, 34, 35], [28, 35, 21], [21, 35, 29], [21, 29, 22], [29, 36, 30], [30, 36, 37], [30, 37, 31], [31, 37, 32],
    [32, 37, 38], [32, 38, 2], [2, 38, 39], [2, 39, 33], [33, 39, 34], [35, 39, 36], [34, 39, 35], [35, 36, 29],
    [37, 36, 40], [40, 41, 38], [38, 37, 40], [41, 42, 39], [39, 38, 41], [42, 40, 36], [36, 39, 42],
];

const TMPL_NOD36_VERTS: &[[f32; 3]] = &[
    [0.00083806, -0.06714, 0.55], [0.90327, 0.32115, 0.4372], [0.42223, 0.73277, 0.43295],
    [-0.87673, -0.44177, 0.40202], [-0.83824, 0.20069, 0.39773], [-0.2969, 0.68391, 0.41596],
    [0.34165, -0.81174, 0.44948], [-0.38528, -0.8645, 0.43586], [0.87254, -0.31743, 0.43845],
    [0.36834, 1.0, 0.17108], [-0.37572, 0.90679, 0.15969], [-0.96837, 0.28492, 0.16334],
    [-1.0, -0.53353, 0.1516], [-0.63876, -1.0, 0.15133], [0.30533, -0.95452, 0.20603],
    [0.97591, -0.3397, 0.23421], [1.0, 0.46578, 0.20921], [-0.035205, -0.0088711, 0.01668],
    [-0.12928, -0.18661, 0.012293], [-0.027246, -0.10495, -0.55],
];
const TMPL_NOD36_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 11], [11, 17, 12], [12, 17, 18], [12, 18, 13], [13, 18, 17], [13, 17, 14], [14, 17, 15],
    [15, 17, 16], [16, 17, 9], [18, 17, 19], [17, 18, 19],
];

const TMPL_NOD34_VERTS: &[[f32; 3]] = &[
    [0.048549, 0.019127, 0.55], [0.5374, 0.74918, 0.42152], [-0.11896, 0.82682, 0.43302],
    [-0.44765, -0.69115, 0.41727], [-0.82243, -0.18705, 0.4198], [-0.6811, 0.44087, 0.43163],
    [0.7923, -0.37919, 0.43287], [0.22648, -0.77183, 0.43498], [0.91589, 0.25176, 0.4158],
    [-0.3515, 1.0, 0.17552], [-0.90569, 0.56851, 0.17976], [-1.0, -0.18886, 0.18931],
    [-0.50951, -0.82276, 0.16849], [0.082611, -1.0, 0.1545], [0.83477, -0.50711, 0.18849],
    [1.0, 0.28305, 0.20893], [0.5088, 0.90313, 0.19304], [-0.057165, 0.040364, 0.0181],
    [-0.022559, -0.13961, 0.013705], [-0.031575, -0.033992, -0.55],
];
const TMPL_NOD34_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 11], [11, 17, 12], [12, 17, 18], [12, 18, 13], [13, 17, 14], [14, 17, 15], [15, 17, 16],
    [16, 17, 9], [18, 17, 19],
];

const TMPL_NOD32_VERTS: &[[f32; 3]] = &[
    [-0.050458, -0.025469, 0.55], [-0.50957, -0.77747, 0.28537], [0.15804, -0.83342, 0.30908],
    [0.41704, 0.70685, 0.27664], [0.82049, 0.21175, 0.28185], [0.70792, -0.42559, 0.30622],
    [-0.82197, 0.35056, 0.30877], [-0.26868, 0.76527, 0.31312], [-0.91644, -0.28922, 0.27363],
    [0.40161, -1.0, -0.22126], [0.94125, -0.54654, -0.21252], [1.0, 0.21959, -0.19286],
    [0.47324, 0.84153, -0.23574], [-0.13422, 1.0, -0.26456], [-0.87111, 0.47799, -0.19455],
    [-1.0, -0.32359, -0.15245], [-0.4732, -0.93158, -0.18519], [0.035642, 0.046778, -0.55],
];
const TMPL_NOD32_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 11], [11, 17, 12], [12, 17, 13], [13, 17, 14], [14, 17, 15], [15, 17, 16], [16, 17, 9],
];

const TMPL_NOD46_A_VERTS: &[[f32; 3]] = &[
    [-0.166, -0.0027979, 0.55], [-0.64903, -0.33759, 0.40255], [0.30421, -0.66587, 0.36103],
    [0.43985, 0.33492, 0.40231], [0.57046, -0.22988, 0.38244], [-0.52566, 0.66079, 0.36122],
    [-0.015055, 0.70231, 0.3816], [-0.78659, 0.23236, 0.38164], [-0.19946, -0.71254, 0.38143],
    [-0.13272, -1.0, -0.019846], [0.60847, -0.90879, -0.12403], [1.0, -0.27983, -0.10965],
    [0.80224, 0.50498, -0.049218], [0.12697, 1.0, -0.028149], [-0.62391, 0.92545, -0.0012978],
    [-1.0, 0.31714, 0.068963], [-0.79246, -0.4843, 0.085891], [-0.045063, -0.68999, -0.4155],
    [0.49255, -0.61267, -0.52754], [0.77375, -0.16306, -0.55], [0.62685, 0.38695, -0.50098],
    [0.13673, 0.72358, -0.43337], [-0.40398, 0.65719, -0.358], [-0.67518, 0.22036, -0.2935],
    [-0.52521, -0.34052, -0.30576],
];
const TMPL_NOD46_A_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 2, 4], [0, 2, 3], [5, 3, 6], [0, 3, 5], [1, 5, 7], [0, 5, 1], [2, 1, 8],
    [8, 9, 10], [8, 10, 2], [2, 10, 11], [2, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 6],
    [6, 13, 14], [6, 14, 5], [5, 14, 15], [5, 15, 7], [7, 15, 16], [7, 16, 1], [1, 16, 9], [1, 9, 8],
    [9, 17, 18], [9, 18, 10], [10, 18, 19], [10, 19, 11], [11, 19, 20], [11, 20, 12], [12, 20, 21], [12, 21, 13],
    [13, 21, 22], [13, 22, 14], [14, 22, 23], [14, 23, 15], [15, 23, 24], [15, 24, 16], [16, 24, 17], [16, 17, 9],
    [17, 19, 18], [20, 19, 21], [21, 19, 22], [23, 22, 17], [17, 22, 19], [24, 23, 17],
];

const TMPL_NOD46_B_VERTS: &[[f32; 3]] = &[
    [0.66154, -0.28104, 0.36505], [-0.31461, -0.61597, 0.39486], [0.25701, -0.63355, 0.38987],
    [-0.059069, 0.089986, 0.55], [-0.77964, 0.34406, 0.36413], [-0.74839, -0.22459, 0.36919],
    [0.25833, 0.70395, 0.39307], [-0.35902, 0.74165, 0.39043], [0.67596, 0.26732, 0.3679],
    [-0.39647, -0.96267, -0.086809], [0.3728, -1.0, -0.036116], [-0.97138, -0.39008, -0.13716],
    [-1.0, 0.43672, -0.09286], [-0.40725, 1.0, 0.029687], [0.44917, 0.91911, 0.085515],
    [1.0, 0.27166, 0.045477], [0.94176, -0.51121, -0.0047143], [-0.25408, -0.67222, -0.52678],
    [0.28066, -0.72946, -0.44957], [-0.6279, -0.23453, -0.55], [-0.61652, 0.34789, -0.4773],
    [-0.1996, 0.71792, -0.35209], [0.37476, 0.63974, -0.27782], [0.74044, 0.17336, -0.2936],
    [0.68951, -0.38788, -0.36338],
];
const TMPL_NOD46_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [1, 4, 5], [3, 6, 4], [4, 6, 7], [3, 0, 6], [6, 0, 8], [3, 1, 0],
    [2, 9, 10], [2, 1, 9], [1, 11, 9], [1, 5, 11], [5, 12, 11], [5, 4, 12], [4, 13, 12], [4, 7, 13],
    [7, 14, 13], [7, 6, 14], [6, 15, 14], [6, 8, 15], [8, 16, 15], [8, 0, 16], [0, 10, 16], [0, 2, 10],
    [10, 17, 18], [10, 9, 17], [9, 19, 17], [9, 11, 19], [11, 20, 19], [11, 12, 20], [12, 21, 20], [12, 13, 21],
    [13, 22, 21], [13, 14, 22], [14, 23, 22], [14, 15, 23], [15, 24, 23], [15, 16, 24], [16, 18, 24], [16, 10, 18],
    [18, 17, 19], [20, 21, 22], [18, 22, 23], [18, 23, 24], [20, 22, 18], [20, 18, 19],
];

const TMPL_NOD46_C_VERTS: &[[f32; 3]] = &[
    [-0.7849, -0.45496, 0.38442], [-0.43872, 0.544, 0.37532], [-0.81475, 0.096715, 0.38381],
    [-0.13768, -0.10834, 0.55], [0.22907, -0.70259, 0.37554], [-0.35253, -0.78992, 0.376],
    [0.55502, 0.31162, 0.38429], [0.60475, -0.24251, 0.3838], [0.12299, 0.63378, 0.37594],
    [-0.48387, 0.87207, -0.059296], [-1.0, 0.24644, -0.081628], [-0.94821, -0.52728, -0.090152],
    [-0.33196, -1.0, -0.081203], [0.48643, -0.87669, -0.038066], [1.0, -0.22668, 0.014597],
    [0.91065, 0.55165, 0.024994], [0.29693, 1.0, -0.014307], [-0.20774, 0.69743, -0.48991],
    [-0.55744, 0.25429, -0.537], [-0.50419, -0.2894, -0.55], [-0.066706, -0.61688, -0.52183],
    [0.49741, -0.52802, -0.4593], [0.84509, -0.073563, -0.39876], [0.77441, 0.47217, -0.38501],
    [0.33895, 0.78834, -0.42664],
];
const TMPL_NOD46_C_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 0, 5], [3, 0, 4], [6, 4, 7], [3, 4, 6], [1, 6, 8], [3, 6, 1],
    [1, 9, 10], [1, 10, 2], [2, 10, 11], [2, 11, 0], [0, 11, 12], [0, 12, 5], [5, 12, 13], [5, 13, 4],
    [4, 13, 14], [4, 14, 7], [7, 14, 15], [7, 15, 6], [8, 15, 16], [6, 15, 8], [8, 16, 9], [8, 9, 1],
    [9, 17, 18], [9, 18, 10], [10, 18, 19], [10, 19, 11], [11, 19, 20], [11, 20, 12], [12, 20, 21], [12, 21, 13],
    [13, 21, 22], [13, 22, 14], [14, 22, 23], [14, 23, 15], [15, 23, 24], [15, 24, 16], [16, 24, 17], [16, 17, 9],
    [17, 19, 18], [20, 19, 21], [21, 19, 22], [22, 19, 17], [23, 22, 17], [24, 23, 17],
];

const TMPL_NOD46_D_VERTS: &[[f32; 3]] = &[
    [0.5055, -0.63597, 0.36719], [-0.46379, -0.28116, 0.39732], [0.0049208, -0.65359, 0.38717],
    [0.1155, 0.088615, 0.55], [-0.38035, 0.73243, 0.36743], [-0.63563, 0.28731, 0.37778],
    [0.64037, 0.36143, 0.3969], [0.1599, 0.76887, 0.38741], [0.77261, -0.22591, 0.37644],
    [-0.78487, -0.48095, -0.085529], [-0.13335, -1.0, -0.046865], [-1.0, 0.31862, -0.12157],
    [-0.60225, 0.95167, -0.085987], [0.18323, 1.0, 0.024154], [0.84988, 0.41322, 0.092331],
    [1.0, -0.41667, 0.057767], [0.58688, -0.98193, -0.0072118], [-0.59155, -0.34713, -0.53495],
    [-0.14271, -0.73264, -0.4648], [-0.70402, 0.22256, -0.55], [-0.39556, 0.65028, -0.48047],
    [0.15427, 0.66472, -0.35958], [0.60628, 0.24949, -0.28006], [0.69446, -0.33131, -0.29507],
    [0.38278, -0.7293, -0.37396],
];
const TMPL_NOD46_D_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [1, 4, 5], [3, 6, 4], [4, 6, 7], [3, 0, 6], [6, 0, 8], [3, 1, 0],
    [2, 9, 10], [2, 1, 9], [1, 11, 9], [1, 5, 11], [5, 12, 11], [5, 4, 12], [4, 13, 12], [4, 7, 13],
    [7, 14, 13], [7, 6, 14], [6, 15, 14], [6, 8, 15], [8, 16, 15], [8, 0, 16], [0, 10, 16], [0, 2, 10],
    [10, 17, 18], [10, 9, 17], [9, 19, 17], [9, 11, 19], [11, 20, 19], [11, 12, 20], [12, 21, 20], [12, 13, 21],
    [13, 22, 21], [13, 14, 22], [14, 23, 22], [14, 15, 23], [15, 24, 23], [15, 16, 24], [16, 18, 24], [16, 10, 18],
    [18, 17, 19], [24, 21, 22], [19, 21, 24], [22, 23, 24], [20, 21, 19], [24, 18, 19],
];

const TMPL_NOD38_A_VERTS: &[[f32; 3]] = &[
    [-0.8345, -0.014941, 0.37822], [-0.099194, 0.69113, 0.36876], [-0.6079, 0.48212, 0.37758],
    [-0.15134, -0.025407, 0.55], [-0.12372, -0.72298, 0.36899], [-0.6357, -0.5175, 0.36948],
    [0.6021, 0.0062395, 0.37808], [0.39053, -0.5026, 0.37757], [0.39774, 0.49744, 0.36941],
    [0.013304, 1.0, -0.082161], [-0.69027, 0.70288, -0.10533], [-1.0, 0.00094744, -0.11417],
    [-0.71452, -0.71125, -0.10489], [0.0061142, -1.0, -0.060129], [0.71868, -0.68031, -0.0054899],
    [1.0, 0.043845, 0.0052892], [0.7055, 0.73349, -0.035485], [0.75636, 0.34757, -0.42841],
    [-0.23735, 0.35155, -0.55], [-0.31669, -0.37089, -0.52573], [0.6625, -0.47129, -0.43437],
];
const TMPL_NOD38_A_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 0, 5], [3, 0, 4], [6, 4, 7], [3, 4, 6], [1, 6, 8], [3, 6, 1],
    [1, 9, 10], [1, 10, 2], [2, 10, 11], [2, 11, 0], [0, 11, 12], [0, 12, 5], [5, 12, 13], [5, 13, 4],
    [4, 13, 14], [4, 14, 7], [7, 14, 15], [7, 15, 6], [8, 15, 16], [6, 15, 8], [8, 16, 9], [8, 9, 1],
    [9, 17, 18], [9, 18, 10], [10, 18, 11], [11, 18, 19], [11, 19, 12], [12, 19, 13], [13, 19, 20], [13, 20, 14],
    [14, 20, 15], [15, 20, 17], [15, 17, 16], [16, 17, 9], [19, 18, 20], [20, 18, 17],
];

const TMPL_NOD38_B_VERTS: &[[f32; 3]] = &[
    [0.17291, 0.056322, 0.55], [0.36366, 0.73976, 0.35784], [-0.18566, 0.70448, 0.36295],
    [-0.15021, -0.67087, 0.35792], [-0.55677, -0.29087, 0.37249], [-0.56739, 0.27881, 0.37763],
    [0.79313, -0.20538, 0.37763], [0.41317, -0.63554, 0.36326], [0.76846, 0.36425, 0.37232],
    [-0.41622, 0.94664, -0.089349], [-0.99383, 0.34403, -0.12901], [-1.0, -0.46173, -0.16698],
    [-0.40723, -1.0, -0.16732], [0.43158, -0.94812, -0.086029], [1.0, -0.3348, 0.014239],
    [0.97207, 0.47242, 0.032776], [0.38847, 1.0, -0.027462], [-0.34815, 0.52832, -0.48903],
    [-0.50094, -0.24188, -0.55], [0.25819, -0.68106, -0.53033], [0.66491, 0.32155, -0.38043],
];
const TMPL_NOD38_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 7], [0, 3, 7], [1, 0, 8], [0, 6, 8], [5, 0, 2],
    [2, 9, 10], [2, 10, 5], [5, 10, 11], [5, 11, 4], [4, 11, 12], [4, 12, 3], [3, 12, 13], [3, 13, 7],
    [7, 13, 14], [7, 14, 6], [6, 14, 15], [6, 15, 8], [8, 15, 16], [8, 16, 1], [1, 16, 9], [1, 9, 2],
    [9, 17, 10], [10, 17, 18], [10, 18, 11], [11, 18, 12], [12, 18, 19], [12, 19, 13], [13, 19, 20], [13, 20, 14],
    [14, 20, 15], [16, 20, 17], [15, 20, 16], [16, 17, 9], [19, 18, 20], [20, 18, 17],
];

const TMPL_NOD38_C_VERTS: &[[f32; 3]] = &[
    [0.00088901, -0.72541, 0.35055], [-0.59094, 0.1175, 0.38342], [-0.43956, -0.41957, 0.37236],
    [0.15329, -0.011164, 0.55], [0.16083, 0.71806, 0.35082], [-0.35653, 0.59286, 0.36211],
    [0.78584, -0.16786, 0.38297], [0.64789, 0.39924, 0.37261], [0.50487, -0.63029, 0.36065],
    [-1.0, 0.19214, -0.14335], [-0.79049, -0.55529, -0.10119], [-0.64753, 0.84391, -0.18269],
    [0.11797, 1.0, -0.14386], [0.82301, 0.53346, -0.023696], [1.0, -0.26724, 0.050686],
    [0.57152, -0.89735, 0.012973], [-0.16162, -1.0, -0.057932], [-0.58343, 0.14524, -0.55],
    [0.092662, 0.57433, -0.39219], [0.68151, -0.21844, -0.3556], [-0.16683, -0.70782, -0.45804],
];
const TMPL_NOD38_C_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [1, 4, 5], [3, 6, 4], [4, 6, 7], [3, 0, 6], [6, 0, 8], [3, 1, 0],
    [2, 9, 10], [2, 1, 9], [1, 11, 9], [1, 5, 11], [5, 12, 11], [5, 4, 12], [4, 13, 12], [4, 7, 13],
    [7, 14, 13], [7, 6, 14], [6, 15, 14], [6, 8, 15], [8, 16, 15], [8, 0, 16], [0, 10, 16], [0, 2, 10],
    [10, 9, 17], [9, 11, 17], [17, 11, 18], [11, 12, 18], [12, 19, 18], [12, 13, 19], [13, 14, 19], [14, 15, 19],
    [15, 20, 19], [15, 16, 20], [16, 17, 20], [16, 10, 17], [18, 19, 20], [20, 17, 18],
];

const TMPL_POD30_VERTS: &[[f32; 3]] = &[
    [-0.0513, -0.079285, 0.21887], [0.17166, -0.11761, 0.028351], [0.16034, 0.0073853, 0.13151],
    [0.057526, 0.11838, 0.17461], [-0.080322, 0.1496, 0.129], [-0.17166, 0.076843, 0.024399],
    [-0.15909, -0.056183, -0.074486], [-0.051117, -0.16592, -0.11275], [0.085541, -0.18912, -0.071426],
    [0.1387, 0.056763, -0.1548], [0.13321, 0.12173, -0.10884], [0.081207, 0.1767, -0.089951],
    [0.011963, 0.18912, -0.11029], [-0.03363, 0.1499, -0.15697], [-0.027618, 0.082397, -0.20155],
    [0.026031, 0.027893, -0.21887], [0.094788, 0.017975, -0.19992],
];
const TMPL_POD30_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 7], [0, 7, 8], [0, 8, 1],
    [1, 9, 10], [1, 10, 2], [2, 10, 11], [2, 11, 3], [3, 11, 12], [3, 12, 4], [4, 12, 13], [4, 13, 5],
    [5, 13, 14], [5, 14, 6], [6, 14, 15], [6, 15, 7], [7, 15, 16], [7, 16, 8], [8, 16, 9], [8, 9, 1],
    [9, 11, 10], [12, 11, 13], [13, 11, 14], [14, 11, 9], [15, 14, 9], [16, 15, 9],
];

const TMPL_SPROUT73_VERTS: &[[f32; 3]] = &[
    [-0.04483, 0.025269, -0.36547], [0.033447, -0.026184, -0.17041], [-0.014587, -0.079346, -0.16616],
    [-0.038788, -0.0036316, -0.17204], [-0.057343, -0.096313, 0.05518], [-0.009552, -0.05484, 0.093174],
    [-0.081421, -0.030304, 0.09473], [-0.0024414, -0.23972, 0.48725], [-0.071075, -0.3284, 0.39215],
    [-0.094055, -0.22391, 0.46102], [-0.098572, 0.024963, -0.22085], [0.0044556, 0.058075, -0.18671],
    [-0.37366, 0.14023, 0.21223], [-0.26669, 0.13794, 0.19265], [-0.31076, 0.065125, 0.25126],
    [-0.62527, 0.48196, 0.52591], [-0.6813, 0.41299, 0.59336], [-0.59824, 0.44977, 0.62043],
    [0.10327, -0.010559, -0.1929], [0.2084, 0.029083, 0.31739], [0.13052, -0.022339, 0.36902],
    [0.12842, 0.078857, 0.38252], [0.46109, 0.040833, 0.78595], [0.41791, -0.032928, 0.85422],
    [0.38638, 0.061584, 0.88681], [-0.018829, -0.8559, -0.33469], [0.6694, -0.45352, -0.18029],
    [0.62442, 0.40875, -0.142], [-0.089905, 0.88159, -0.17595], [-0.7782, 0.52667, -0.25126],
    [-0.76901, -0.33231, -0.29902], [0.92471, -0.5498, -0.51291], [0.048553, -1.0755, -0.55286],
    [0.80289, -0.4184, -0.88681], [0.68442, 0.44516, -0.88681], [0.82407, 0.54086, -0.55883],
    [-0.080719, 1.0755, -0.52966], [-0.058136, 0.85187, -0.88681], [-0.73398, 0.46338, -0.88681],
    [-0.92471, 0.61752, -0.50799], [-0.48938, -0.31659, -0.88681], [-0.87961, -0.46478, -0.61541],
    [0.10608, -0.86023, -0.88681],
];
const TMPL_SPROUT73_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [3, 2, 4], [2, 1, 5], [1, 6, 5], [1, 3, 6], [3, 4, 6], [4, 2, 5],
    [4, 7, 8], [4, 5, 7], [5, 9, 7], [5, 6, 9], [6, 8, 9], [6, 4, 8], [0, 10, 11], [0, 3, 10],
    [11, 12, 13], [11, 10, 12], [10, 14, 12], [10, 3, 14], [3, 13, 14], [3, 11, 13], [13, 12, 15], [15, 12, 16],
    [12, 17, 16], [12, 14, 17], [14, 15, 17], [14, 13, 15], [0, 18, 1], [0, 11, 18], [18, 19, 20], [18, 20, 1],
    [1, 20, 21], [1, 21, 11], [11, 21, 19], [11, 19, 18], [19, 22, 23], [19, 23, 20], [20, 23, 24], [20, 24, 21],
    [21, 24, 22], [21, 22, 19], [0, 25, 26], [0, 26, 27], [0, 27, 28], [0, 28, 29], [0, 29, 30], [0, 30, 25],
    [31, 32, 33], [25, 32, 31], [31, 33, 34], [26, 35, 27], [36, 35, 37], [27, 35, 36], [36, 37, 38], [28, 36, 39],
    [39, 38, 40], [29, 39, 41], [41, 40, 42], [30, 32, 25], [35, 34, 37], [39, 36, 38], [27, 36, 28], [26, 31, 35],
    [41, 39, 40], [28, 39, 29], [32, 41, 42], [29, 41, 30], [30, 41, 32], [32, 42, 33], [35, 31, 34], [25, 31, 26],
    [3, 1, 11],
];

const TMPL_GLADE_CAP87_VERTS: &[[f32; 3]] = &[
    [-0.082449, -1.8433, 0.32823], [-1.5916, -2.1757, -0.6034], [-1.0902, -2.9669, -0.40106],
    [1.6487, -1.1771, 1.1594], [1.207, -2.5175, -0.041584], [2.1671, -2.4498, 0.4495],
    [1.7401, 0.59829, 2.0964], [2.6474, -0.21054, 1.2507], [3.0088, 0.56894, 1.7064],
    [0.02389, 1.4382, 2.2298], [1.3824, 2.2658, 2.3393], [0.97714, 2.8404, 2.573],
    [-1.6184, 0.93773, 1.553], [-1.3169, 2.5646, 2.1825], [-2.0108, 2.4437, 2.1815],
    [-1.7322, -0.79032, 0.60575], [-2.8589, 0.34368, 0.88514], [-3.1286, -0.29457, 0.57699],
    [1.7327, -2.4633, -1.8443], [1.158, -3.0006, -2.1197], [0.98611, -0.29182, -2.3393],
    [0.69827, -3.1853, -0.042027], [3.6374, -0.040615, -0.92828], [1.9435, 0.96029, -2.194],
    [1.6886, 1.3565, -1.9883], [2.7038, -2.0797, -1.7399], [-3.7108, 1.6233, -0.52405],
    [-1.3605, 1.6494, -1.7247], [-1.172, 1.2459, -1.9315], [-2.5593, -2.1184, -1.7726],
    [-1.0496, -0.13781, -2.6202], [-0.7146, -0.16805, -2.6482], [-3.7617, 0.24357, -0.80579],
    [2.5624, 3.4549, 0.9348], [1.9437, 1.7113, -1.8229], [0.82845, 2.6911, -1.2952],
    [3.4087, 0.72772, -0.58228], [-1.8282, -2.4022, -1.8927], [-2.2336, -2.0738, -0.47421],
    [0.66931, -0.62151, -2.4899], [1.4589, -0.23913, -2.3317], [-1.4035, -2.9567, -2.1545],
    [-0.072462, 0.301, 0.39411], [-0.50942, -0.65596, -2.461], [-0.073706, -3.2394, -2.2698],
    [-0.1059, -3.4562, -0.11353], [-3.4815, 0.84542, -0.56343], [-1.4069, 0.96688, -2.0603],
    [-3.0695, -1.4019, 0.25874], [-3.0775, 0.83093, 1.4186], [-2.3508, 3.4562, 1.1754],
    [-1.0683, 2.6982, -1.2178], [-0.8941, 2.9572, 2.6482], [3.7617, 1.4817, -0.19863],
    [2.1959, 2.1602, 2.4059], [3.1203, -0.9865, 1.2694], [0.95934, 2.8177, -0.94669],
    [0.66453, 3.0018, -1.1353],
];
const TMPL_GLADE_CAP87_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [18, 19, 20], [21, 19, 18],
    [22, 23, 24], [4, 25, 5], [26, 27, 28], [29, 30, 31], [16, 32, 17], [33, 34, 35], [7, 36, 8], [4, 18, 25],
    [37, 29, 31], [1, 38, 37], [19, 39, 20], [25, 18, 40], [1, 41, 2], [21, 18, 4], [42, 0, 4], [1, 37, 41],
    [41, 37, 43], [44, 43, 39], [37, 31, 43], [19, 44, 39], [45, 44, 19], [45, 19, 21], [4, 0, 21], [42, 15, 1],
    [1, 15, 38], [16, 46, 32], [32, 46, 47], [48, 32, 29], [29, 32, 47], [46, 28, 47], [29, 47, 30], [49, 46, 16],
    [42, 12, 16], [46, 26, 28], [49, 26, 46], [50, 51, 27], [26, 50, 27], [49, 50, 26], [14, 50, 49], [16, 12, 49],
    [42, 9, 13], [13, 9, 52], [42, 6, 10], [8, 36, 53], [33, 53, 34], [8, 33, 54], [10, 6, 54], [55, 36, 7],
    [42, 3, 7], [7, 3, 55], [36, 22, 24], [55, 22, 36], [25, 40, 23], [18, 20, 40], [42, 10, 9], [42, 7, 6],
    [42, 4, 3], [5, 25, 55], [22, 25, 23], [55, 25, 22], [42, 1, 0], [2, 44, 45], [2, 41, 44], [44, 41, 43],
    [42, 16, 15], [17, 32, 48], [42, 13, 12], [15, 17, 48], [15, 48, 38], [12, 14, 49], [9, 11, 52], [6, 8, 54],
    [3, 5, 55], [0, 2, 45], [0, 45, 21], [8, 53, 33], [38, 48, 29], [38, 29, 37], [56, 35, 57],
];

const TMPL_GLADE_CAP109_VERTS: &[[f32; 3]] = &[
    [-0.11721, 1.3539, 0.60559], [0.17005, 2.0922, -0.30356], [-0.13555, 2.388, 0.1752],
    [-0.49358, 0.36157, 1.4533], [-1.0252, 1.3969, 1.0303], [-1.2767, 1.0216, 1.5934],
    [0.17869, -0.79962, 1.5093], [-0.76599, -0.51733, 1.5935], [-0.60924, -1.1282, 1.7507],
    [1.2268, -0.7894, 0.77464], [0.76075, -1.6967, 1.083], [1.1617, -1.9348, 0.91659],
    [1.6547, 0.064056, -0.0060539], [2.0686, -1.0442, 0.0020638], [2.385, -0.76361, -0.20477],
    [0.99772, 1.2051, -0.087101], [1.8728, 0.85065, -0.62067], [1.7588, 1.3368, -0.70707],
    [-2.0247, 1.3759, 0.27093], [-1.9575, 1.8915, 0.070988], [-1.4682, 0.36856, -0.79671],
    [-0.89937, 1.9437, 1.0276], [-2.1281, -0.71121, 0.77016], [-1.6455, -0.67114, -0.71637],
    [-1.3624, -0.84702, -0.79981], [-2.385, 0.84738, 0.55819], [0.29132, -2.4181, 0.19427],
    [-0.18388, -2.6208, 0.46023], [-0.30326, -1.5855, -0.89023], [0.37179, -1.886, 1.4227],
    [2.0275, -1.9293, -0.6905], [0.39203, -1.2454, -1.513], [0.4023, -0.97403, -1.5948],
    [0.70441, -2.6411, 0.073788], [1.9353, 0.48615, -1.9643], [0.29075, -0.12503, -1.7831],
    [0.038303, 0.075226, -1.721], [2.0454, -1.4744, -0.81894], [2.3168, -1.1629, -1.0977],
    [0.1651, 2.46, -1.2495], [-0.56285, 0.91797, -1.677], [-0.74372, 0.8374, -1.569],
    [1.5894, 1.3406, -1.7717], [-1.3529, -1.1484, -0.71881], [-0.40805, -1.4388, -1.0814],
    [-0.2042, -1.5873, -1.1352], [-1.731, -1.1273, 0.67203], [0.5521, -0.87836, -1.6925],
    [-0.29425, 2.418, -0.98807], [0.5563, 2.2136, -0.48313], [-1.4369, 0.67239, -0.89768],
    [-1.6864, 0.19427, -0.64455], [-0.71275, 2.6411, -0.83463], [0.29883, 0.081818, 0.091713],
    [-0.85533, 1.0453, -1.2773], [-1.4623, 2.4176, -0.36609], [-0.58609, 2.3524, 0.78533],
    [1.6642, 0.87888, -1.7062], [0.048122, 0.32248, -1.7958], [1.3939, 2.0011, -0.56562],
    [2.2917, 0.57947, -0.54686], [2.1286, -1.4466, 0.28485], [-1.6049, -1.7138, 0.79593],
    [-1.1316, -0.20465, 1.9643],
];
const TMPL_GLADE_CAP109_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [18, 19, 20], [21, 19, 18],
    [22, 23, 24], [4, 25, 5], [26, 27, 28], [29, 27, 26], [30, 31, 32], [10, 26, 33], [34, 35, 36], [13, 37, 38],
    [39, 40, 41], [16, 42, 17], [27, 43, 44], [33, 26, 45], [7, 46, 8], [4, 18, 25], [38, 37, 47], [10, 33, 11],
    [48, 39, 41], [13, 38, 14], [1, 49, 48], [19, 50, 20], [25, 18, 51], [1, 52, 2], [21, 18, 4], [53, 0, 4],
    [1, 48, 52], [52, 48, 54], [55, 54, 50], [48, 41, 54], [19, 55, 50], [56, 55, 19], [56, 19, 21], [4, 0, 21],
    [53, 15, 1], [1, 15, 49], [16, 57, 42], [42, 57, 58], [59, 42, 39], [39, 42, 58], [57, 36, 58], [39, 58, 40],
    [60, 57, 16], [53, 12, 16], [57, 34, 36], [60, 34, 57], [38, 47, 35], [37, 32, 47], [34, 38, 35], [60, 38, 34],
    [14, 38, 60], [16, 12, 60], [61, 37, 13], [53, 9, 13], [11, 30, 61], [13, 9, 61], [37, 30, 32], [61, 30, 37],
    [26, 28, 45], [29, 26, 10], [53, 6, 10], [8, 46, 62], [62, 46, 43], [46, 24, 43], [27, 62, 43], [8, 27, 29],
    [10, 6, 29], [63, 46, 7], [53, 3, 7], [7, 3, 63], [46, 22, 24], [63, 22, 46], [25, 51, 23], [18, 20, 51],
    [53, 10, 9], [30, 33, 31], [11, 33, 30], [33, 45, 31], [53, 7, 6], [53, 4, 3], [5, 25, 63], [22, 25, 23],
    [63, 25, 22], [53, 1, 0], [2, 55, 56], [2, 52, 55], [55, 52, 54], [53, 16, 15], [17, 42, 59], [53, 13, 12],
    [15, 17, 59], [15, 59, 49], [12, 14, 60], [9, 11, 61], [6, 8, 29], [3, 5, 63], [0, 2, 56], [0, 56, 21],
    [8, 62, 27], [49, 59, 39], [49, 39, 48], [28, 27, 44], [28, 44, 45],
];

const TMPL_GLADE_CAP93_VERTS: &[[f32; 3]] = &[
    [0.13481, -0.61203, 1.2545], [-0.70198, -1.4871, 1.0066], [-0.30537, -1.6422, 1.506],
    [1.0932, 0.39734, 1.2848], [1.1155, -0.86271, 1.4359], [1.6779, -0.41925, 1.6221],
    [0.82383, 1.6533, 0.7904], [1.6302, 1.0393, 0.82706], [1.7187, 1.6694, 0.62994],
    [-1.3664, 0.93847, 0.37053], [-1.4387, 2.0134, -0.18577], [-1.8839, 1.8381, -0.12375],
    [-1.1159, -0.30598, 0.83591], [-2.0301, 0.12836, 0.37642], [-2.0938, -0.35054, 0.5671],
    [1.6964, -1.6457, 0.59626], [1.4147, -2.1181, 0.7496], [1.0165, -1.0793, -0.7474],
    [0.85608, -1.2431, 1.7804], [2.555, 0.20076, -0.24174], [1.4859, -0.29339, -1.3283],
    [1.244, -0.063236, -1.4401], [2.2809, -1.2557, 0.44526], [-1.4579, 2.3838, -1.2772],
    [-0.52166, 0.7218, -1.888], [-0.63758, 0.47252, -1.7935], [-2.555, -0.16774, -0.91857],
    [-0.84302, -0.34134, -1.4727], [-0.64408, -0.58687, -1.3575], [-1.6491, 1.9702, -1.1115],
    [-2.0926, 1.7169, -1.0994], [-1.1939, -2.2158, 0.45055], [-0.31149, -1.5109, -0.95336],
    [-0.082546, -1.479, -0.95036], [-2.3916, -0.91759, -0.33327], [2.2688, 0.66738, -0.48252],
    [-0.83834, 0.41927, -1.7857], [-0.66124, -2.2705, 0.54294], [-1.1559, -1.4914, 1.0121],
    [0.86496, -1.3536, -0.64505], [1.3223, -0.96927, -0.77117], [-0.28118, -2.5675, 0.71124],
    [-0.11558, 0.35563, 0.17736], [0.084904, -1.5618, -0.61426], [0.64703, -2.5138, 0.80529],
    [0.36464, -1.5383, 1.888], [-2.3079, -0.48549, -0.53478], [-0.7502, -0.81388, -1.2714],
    [-1.8842, -0.98071, 0.99534], [-2.3019, 0.56797, 0.36512], [-1.2661, 2.491, -0.17873],
    [-0.4271, 1.783, 0.41695], [0.36176, 2.437, 0.039066], [2.3642, 1.249, -0.69896],
    [1.3499, 0.21856, -1.5488], [1.1915, 2.4617, -1.2071], [0.90361, 2.5675, 0.12359],
    [2.0306, 0.79428, 1.236],
];
const TMPL_GLADE_CAP93_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [18, 16, 15], [19, 20, 21],
    [4, 22, 5], [23, 24, 25], [26, 27, 28], [10, 29, 30], [31, 32, 33], [13, 34, 14], [7, 35, 8], [4, 15, 22],
    [30, 29, 36], [37, 31, 33], [10, 30, 11], [1, 38, 37], [16, 39, 17], [22, 15, 40], [1, 41, 2], [18, 15, 4],
    [42, 0, 4], [1, 37, 41], [41, 37, 43], [44, 43, 39], [37, 33, 43], [16, 44, 39], [45, 44, 16], [45, 16, 18],
    [4, 0, 18], [42, 12, 1], [1, 12, 38], [13, 46, 34], [34, 46, 47], [48, 34, 31], [31, 34, 47], [46, 28, 47],
    [31, 47, 32], [49, 46, 13], [42, 9, 13], [46, 26, 28], [49, 26, 46], [30, 36, 27], [29, 25, 36], [26, 30, 27],
    [49, 30, 26], [11, 30, 49], [13, 9, 49], [50, 29, 10], [42, 51, 10], [10, 51, 50], [29, 23, 25], [50, 23, 29],
    [42, 6, 52], [8, 35, 53], [53, 35, 54], [35, 21, 54], [55, 53, 54], [8, 55, 56], [52, 6, 56], [57, 35, 7],
    [42, 3, 7], [7, 3, 57], [35, 19, 21], [57, 19, 35], [22, 40, 20], [15, 17, 40], [42, 52, 51], [42, 7, 6],
    [42, 4, 3], [5, 22, 57], [19, 22, 20], [57, 22, 19], [42, 1, 0], [2, 44, 45], [2, 41, 44], [44, 41, 43],
    [42, 13, 12], [14, 34, 48], [42, 10, 9], [12, 14, 48], [12, 48, 38], [9, 11, 49], [6, 8, 56], [3, 5, 57],
    [0, 2, 45], [0, 45, 18], [8, 53, 55], [38, 48, 31], [38, 31, 37],
];

const TMPL_GLADE_CAP84_VERTS: &[[f32; 3]] = &[
    [1.9324, -0.98149, 1.324], [1.4486, -2.4676, 1.1043], [2.3339, -2.2276, 1.1779],
    [2.0205, 0.72704, 1.2779], [2.652, -0.23042, 0.75382], [2.9615, 0.53444, 0.68156],
    [0.56305, 1.4274, 1.4932], [1.5947, 2.0781, 0.89627], [1.2544, 2.6073, 0.94499],
    [-0.86889, 0.79485, 1.6329], [-0.66513, 2.2655, 1.3708], [-1.2141, 2.1814, 1.5977],
    [-0.98292, -0.88219, 1.6592], [-1.9622, 0.091721, 1.7108], [-2.1791, -0.5085, 1.8095],
    [2.9266, -0.99547, -1.121], [1.1422, -0.74129, -1.9701], [0.93784, -0.35857, -1.9111],
    [2.2154, -2.8423, -0.66408], [1.402, 2.4964, -0.61161], [2.0866, 2.3884, -0.87234],
    [0.42108, 1.1651, -1.5473], [2.2821, 2.0178, 0.77309], [-0.90439, 3.1622, 0.2787],
    [-0.82329, 1.2706, -1.3392], [-1.0294, 0.98619, -1.254], [1.0901, 3.0191, -0.5065],
    [-3.1294, 0.4882, 0.4323], [-1.5068, -0.0019684, -1.0441], [-1.3557, -0.38991, -1.0836],
    [-1.2421, 2.6862, 0.42933], [-1.8414, 2.5359, 0.57666], [-3.0773, -0.65901, 0.78076],
    [1.1424, -0.028366, -1.9975], [0.2482, 0.93044, -1.7122], [0.11677, 1.2296, -1.6763],
    [2.7333, -0.27745, -1.1135], [1.4479, -3.1622, -0.33681], [-1.2726, 0.98604, -1.1664],
    [0.85553, -1.6907, -1.4762], [0.18765, -0.16695, 0.65294], [-0.99131, -2.4111, 1.2998],
    [-1.4935, -2.276, 1.5192], [-2.8629, -0.11281, 0.64669], [-1.5441, -0.64873, -1.0058],
    [-2.0778, -1.4675, 1.9975], [-2.0554, -2.832, 0.69689], [-1.2576, -1.7066, -1.0684],
    [-2.0711, 0.67497, 1.9583], [-0.25891, 2.744, 1.4399], [3.0221, 0.43925, -1.225],
    [3.1294, -0.80891, 0.94539], [0.47644, -1.7286, -1.3382],
];
const TMPL_GLADE_CAP84_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [1, 18, 2], [19, 20, 21],
    [22, 20, 19], [23, 24, 25], [7, 19, 26], [27, 28, 29], [10, 30, 31], [13, 32, 14], [20, 33, 34], [26, 19, 35],
    [4, 36, 5], [1, 37, 18], [31, 30, 38], [7, 26, 8], [10, 31, 11], [18, 37, 39], [40, 12, 41], [41, 12, 42],
    [13, 43, 32], [32, 43, 44], [45, 32, 46], [46, 32, 44], [43, 29, 44], [46, 44, 47], [48, 43, 13], [40, 9, 13],
    [43, 27, 29], [48, 27, 43], [31, 38, 28], [30, 25, 38], [27, 31, 28], [48, 31, 27], [11, 31, 48], [13, 9, 48],
    [49, 30, 10], [40, 6, 10], [8, 23, 49], [10, 6, 49], [30, 23, 25], [49, 23, 30], [19, 21, 35], [22, 19, 7],
    [40, 3, 7], [5, 36, 50], [50, 36, 33], [36, 17, 33], [20, 50, 33], [5, 20, 22], [7, 3, 22], [51, 36, 4],
    [40, 0, 4], [4, 0, 51], [36, 15, 17], [51, 15, 36], [18, 39, 16], [37, 52, 39], [40, 7, 6], [23, 26, 24],
    [8, 26, 23], [26, 35, 24], [40, 4, 3], [40, 1, 0], [2, 18, 51], [15, 18, 16], [51, 18, 15], [40, 13, 12],
    [14, 32, 45], [40, 10, 9], [12, 14, 45], [12, 45, 42], [9, 11, 48], [6, 8, 49], [3, 5, 22], [0, 2, 51],
    [5, 50, 20], [42, 45, 46], [21, 20, 34], [21, 34, 35],
];

const TMPL_CRUSH_CAP86_VERTS: &[[f32; 3]] = &[
    [-0.13004, 0.64392, 0.10349], [0.32035, 0.82975, -0.19024], [0.12136, 1.048, -0.12645],
    [-0.63108, 0.34226, 0.36555], [-0.56733, 0.78263, -0.01311], [-0.86173, 0.70907, 0.14172],
    [-0.56227, -0.21398, 0.66098], [-0.88826, -0.01252, 0.39433], [-0.95779, -0.27433, 0.53801],
    [0.016601, -0.38081, 0.70304], [-0.3599, -0.71215, 0.73754], [-0.20261, -0.86837, 0.81123],
    [0.49913, -0.1355, 0.48965], [0.49457, -0.65716, 0.6881], [0.70342, -0.5816, 0.68781],
    [0.43986, 0.40728, 0.19098], [0.85179, 0.11687, 0.27907], [0.90058, 0.32981, 0.18192],
    [-0.72759, 0.73703, -0.58148], [-0.57854, 0.93534, -0.66831], [-0.37688, 0.10367, -0.73755],
    [-0.44593, 1.0179, -0.013249], [-1.1863, -0.11948, -0.29268], [-0.60559, -0.33752, -0.69175],
    [-0.50475, -0.4466, -0.62687], [-1.0081, 0.56475, -0.54856], [1.1863, -0.23383, -0.16523],
    [0.45801, -0.37061, -0.54379], [0.37738, -0.25563, -0.60899], [0.62394, 0.86493, -0.55887],
    [0.26362, 0.1673, -0.8261], [0.15796, 0.15836, -0.83493], [1.1266, 0.19737, -0.25406],
    [-0.66119, -1.146, 0.29473], [-0.56454, -0.57072, -0.57473], [-0.16462, -0.81388, -0.40836],
    [-1.0733, -0.34552, -0.18359], [0.38141, 0.91303, -0.59675], [0.52528, 0.83324, -0.14951],
    [-0.29656, 0.22339, -0.78503], [-0.5208, 0.061428, -0.73515], [0.21918, 1.0619, -0.6793],
    [-0.015742, -0.022438, 0.12426], [0.067541, 0.29862, -0.77593], [-0.20919, 1.0769, -0.71562],
    [-0.21106, 1.146, -0.035795], [1.0725, -0.0048409, -0.17764], [0.43505, -0.15613, -0.64958],
    [0.82161, 0.6704, 0.081576], [0.94632, -0.022459, 0.44727], [0.86441, -0.87737, 0.3706],
    [0.42471, -0.71222, -0.38396], [0.3848, -0.80221, 0.83493], [-1.1416, -0.59897, -0.062625],
    [-0.61828, -0.72389, 0.75855], [-1.0776, 0.20252, 0.40021],
];
const TMPL_CRUSH_CAP86_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [15, 16, 17], [18, 19, 20], [21, 19, 18],
    [22, 23, 24], [4, 25, 5], [26, 27, 28], [29, 30, 31], [16, 32, 17], [33, 34, 35], [7, 36, 8], [4, 18, 25],
    [37, 29, 31], [1, 38, 37], [19, 39, 20], [25, 18, 40], [1, 41, 2], [21, 18, 4], [42, 0, 4], [1, 37, 41],
    [41, 37, 43], [44, 43, 39], [37, 31, 43], [19, 44, 39], [45, 44, 19], [45, 19, 21], [4, 0, 21], [42, 15, 1],
    [1, 15, 38], [16, 46, 32], [32, 46, 47], [48, 32, 29], [29, 32, 47], [46, 28, 47], [29, 47, 30], [49, 46, 16],
    [42, 12, 16], [46, 26, 28], [49, 26, 46], [50, 51, 27], [26, 50, 27], [49, 50, 26], [14, 50, 49], [16, 12, 49],
    [42, 9, 13], [13, 9, 52], [42, 6, 10], [8, 36, 53], [33, 53, 34], [8, 33, 54], [10, 6, 54], [55, 36, 7],
    [42, 3, 7], [7, 3, 55], [36, 22, 24], [55, 22, 36], [25, 40, 23], [18, 20, 40], [42, 10, 9], [42, 7, 6],
    [42, 4, 3], [5, 25, 55], [22, 25, 23], [55, 25, 22], [42, 1, 0], [2, 44, 45], [2, 41, 44], [44, 41, 43],
    [42, 16, 15], [17, 32, 48], [42, 13, 12], [15, 17, 48], [15, 48, 38], [12, 14, 49], [9, 11, 52], [6, 8, 54],
    [3, 5, 55], [0, 2, 45], [0, 45, 21], [8, 53, 33], [38, 48, 29], [38, 29, 37],
];

const TMPL_WOOD_PARASOL103_VERTS: &[[f32; 3]] = &[
    [0.15939, -0.032501, 1.3163], [-1.4745, -0.045059, 1.3309], [-0.74471, -1.325, 0.98938],
    [0.72822, -1.3552, 1.0879], [1.473, -0.17363, 1.5383], [0.81382, 1.0607, 1.9628],
    [-0.65709, 1.157, 1.8708], [-0.97201, -1.7916, 0.30156], [-2.1141, 0.0056305, 0.86276],
    [-0.68145, -1.3271, -0.15102], [0.98174, -1.1876, -0.16158], [1.1706, -1.6868, 0.31093],
    [2.1141, 0.00045776, 1.0335], [1.7211, 0.17697, 0.60279], [0.83893, 1.5034, 1.0813],
    [1.1063, 1.6858, 1.6821], [-0.66411, 1.1954, 0.67186], [-1.0184, 1.7916, 1.44],
    [-1.6675, 0.054993, 0.33007], [-0.17023, 0.20528, 0.35983], [0.052978, 0.13049, 0.35666],
    [0.080364, 0.36412, 0.42562], [-0.13103, 0.38187, 0.41346], [-0.28924, 0.47935, -0.055855],
    [-0.1916, 0.68593, -0.085064], [-0.14906, 0.35318, -0.1362], [-0.10115, 0.54665, -0.21946],
    [-0.67046, 0.7878, -0.63799], [-0.9138, 0.53677, -0.55694], [-0.71114, 0.23438, -0.72657],
    [-0.49425, 0.30652, -0.85732], [-0.47868, 0.58374, -0.8118], [-1.1256, 1.1094, -1.9628],
    [-1.1622, 0.63626, -1.6671], [-1.0689, 0.21559, -1.9628], [-0.63791, 0.40944, -1.9628],
    [-0.5853, 0.97443, -1.9628], [-1.3572, 0.43813, -1.6674], [-1.1778, 0.28369, -1.6674],
    [-1.2544, 0.37157, -1.1561], [-1.1171, 0.42981, -1.13], [-1.1321, 0.45799, -1.1447],
    [-1.1162, 0.22626, -0.55136], [-1.2574, 0.28973, -0.55136], [-1.1468, 0.37177, -0.55136],
    [-1.0029, -0.2123, -1.1199], [-1.0751, 0.25311, -1.0035], [-1.4238, 0.031387, -1.1096],
    [-0.62694, -0.3396, -1.305], [-0.98465, -0.55254, -1.4066], [-1.3811, -0.37513, -1.313],
    [-0.62916, 0.079178, -1.0961], [-1.5449, 0.14462, -1.2667], [-1.4722, -0.34585, -1.5124],
    [-0.99571, -0.56947, -1.6301], [-0.53192, -0.31317, -1.5083], [-0.54014, 0.2155, -1.2444],
    [-0.99206, 0.077599, -1.6394],
];
const TMPL_WOOD_PARASOL103_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 1], [7, 8, 9], [1, 8, 7],
    [7, 9, 10], [2, 11, 3], [12, 11, 13], [3, 11, 12], [12, 13, 14], [4, 12, 15], [15, 14, 16], [5, 15, 17],
    [17, 16, 18], [6, 8, 1], [18, 19, 9], [9, 19, 20], [9, 20, 10], [10, 20, 21], [11, 10, 13], [13, 21, 14],
    [16, 22, 19], [14, 22, 16], [16, 19, 18], [15, 12, 14], [3, 12, 4], [2, 7, 11], [13, 10, 21], [17, 15, 16],
    [4, 15, 5], [8, 17, 18], [5, 17, 6], [6, 17, 8], [8, 18, 9], [11, 7, 10], [1, 7, 2], [22, 23, 19],
    [22, 21, 24], [23, 25, 19], [20, 19, 25], [25, 26, 21], [21, 20, 25], [26, 24, 21], [27, 28, 23], [23, 24, 27],
    [23, 29, 25], [29, 23, 28], [29, 30, 25], [30, 31, 26], [26, 25, 30], [26, 27, 24], [27, 26, 31], [32, 33, 28],
    [28, 27, 32], [33, 34, 29], [29, 28, 33], [34, 35, 30], [30, 29, 34], [35, 36, 31], [31, 30, 35], [36, 32, 27],
    [27, 31, 36], [23, 22, 24], [14, 21, 22], [37, 38, 39], [39, 38, 40], [38, 41, 40], [38, 33, 41], [33, 39, 41],
    [33, 37, 39], [39, 42, 43], [39, 40, 42], [40, 44, 42], [40, 41, 44], [41, 43, 44], [41, 39, 43], [45, 46, 47],
    [48, 45, 49], [45, 50, 49], [51, 45, 48], [45, 51, 46], [50, 45, 47], [47, 52, 53], [47, 53, 50], [50, 53, 54],
    [50, 54, 49], [49, 54, 55], [49, 55, 48], [48, 55, 56], [48, 56, 51], [51, 56, 40], [51, 40, 46], [46, 40, 52],
    [46, 52, 47], [52, 57, 53], [53, 57, 54], [54, 57, 55], [55, 57, 56], [56, 57, 40], [40, 57, 52],
];

const TMPL_WOOD_PAD24_VERTS: &[[f32; 3]] = &[
    [-0.011747, -0.12946, 0.26892], [0.25291, 0.38317, 0.30914], [-0.25554, 0.39483, 0.31304],
    [0.20991, -0.52242, 0.0061293], [-0.30013, -0.49577, 0.015046], [-0.53742, -0.046669, 0.16531],
    [0.54007, -0.09594, 0.14883], [-0.34726, 0.57601, 0.13163], [-0.66704, 0.028885, -0.051436],
    [-0.39018, -0.52139, -0.23555], [0.25541, -0.57601, -0.25383], [0.66704, -0.033928, -0.072452],
    [0.28698, 0.57508, 0.13132], [0.027048, 0.12716, -0.31304],
];
const TMPL_WOOD_PAD24_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [0, 5, 4], [6, 0, 3], [0, 6, 1], [5, 0, 2], [2, 7, 8], [2, 8, 5],
    [5, 8, 9], [5, 9, 4], [4, 9, 10], [4, 10, 3], [3, 10, 11], [3, 11, 6], [6, 11, 12], [6, 12, 1],
    [1, 12, 7], [1, 7, 2], [7, 13, 8], [8, 13, 9], [9, 13, 10], [10, 13, 11], [11, 13, 12], [12, 13, 7],
];



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_baked_meshes_are_watertight_manifold_and_uv_valid() {
        let meshes = parsed_meshes();
        for kind in KitMesh::ALL {
            let m = meshes.get(kind);
            assert!(!m.positions.is_empty(), "{kind:?} has no positions");
            assert!(!m.tris.is_empty(), "{kind:?} has no triangles");
            let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
            for &tri in &m.tris {
                let p0 = m.positions[tri[0].0];
                let p1 = m.positions[tri[1].0];
                let p2 = m.positions[tri[2].0];
                let area2 = (p1 - p0).cross(p2 - p0).length();
                assert!(area2 > 1e-8, "{kind:?} contains degenerate triangle");
                for k in 0..3 {
                    let (vi, ti, ni) = tri[k];
                    let uv = m.uvs[ti];
                    assert!(
                        uv[0].is_finite()
                            && uv[1].is_finite()
                            && uv[0] >= -1e-4
                            && uv[0] <= 1.0001
                            && uv[1] >= -1e-4
                            && uv[1] <= 1.0001,
                        "{kind:?} UV out of [0..1] bounds: {uv:?}"
                    );
                    let n = m.normals[ni];
                    assert!(n.is_finite() && (n.length() - 1.0).abs() < 0.02, "{kind:?} bad normal");
                    let a = vi;
                    let b = tri[(k + 1) % 3].0;
                    let key = if a < b { (a, b) } else { (b, a) };
                    *edges.entry(key).or_insert(0) += 1;
                }
            }
            let open_e = edges.values().filter(|&&c| c == 1).count();
            let nm_e = edges.values().filter(|&&c| c > 2).count();
            assert_eq!(open_e, 0, "{kind:?} has {open_e} open boundary edges");
            assert_eq!(nm_e, 0, "{kind:?} has {nm_e} non-manifold edges");
        }
    }

    #[test]
    fn all_baked_atlases_pass_channel_and_roughness_sanity() {
        let pairs = [
            ("hero_cap", HERO_CAP_ALBEDO_PNG, HERO_CAP_PBR_PNG),
            ("stalk_buds", STALK_BUDS_ALBEDO_PNG, STALK_BUDS_PBR_PNG),
            ("glade_caps", GLADE_CAPS_ALBEDO_PNG, GLADE_CAPS_PBR_PNG),
        ];
        for (label, alb_bytes, pbr_bytes) in pairs {
            let alb = decode_rgba_png(alb_bytes, label);
            let pbr = decode_rgba_png(pbr_bytes, label);
            assert_eq!((alb.width, alb.height), (ATLAS_SIZE, ATLAS_SIZE));
            assert_eq!((pbr.width, pbr.height), (ATLAS_SIZE, ATLAS_SIZE));

            let mut max_r = 0u8;
            let mut max_a = 0u8;
            for px in alb.rgba.chunks_exact(4) {
                max_r = max_r.max(px[0]);
                max_a = max_a.max(px[3]);
            }
            assert!(max_r >= 220, "{label} albedo red channel unexpectedly dim: {max_r}");
            assert_eq!(max_a, 0, "{label} albedo.a must stay strictly non-emissive (0)");

            let mut rgh_min = 255u8;
            let mut rgh_max = 0u8;
            let mut rgh_seen = [false; 256];
            let mut nx_min = 255u8;
            let mut nx_max = 0u8;
            for px in pbr.rgba.chunks_exact(4) {
                nx_min = nx_min.min(px[0]);
                nx_max = nx_max.max(px[0]);
                assert_eq!(px[2], 0, "{label} organic mushroom metallic must be 0");
                rgh_min = rgh_min.min(px[3]);
                rgh_max = rgh_max.max(px[3]);
                rgh_seen[px[3] as usize] = true;
            }
            let rgh_uniq = rgh_seen.iter().filter(|&&b| b).count();
            assert!(
                rgh_max.saturating_sub(rgh_min) >= 40 && rgh_uniq >= 25,
                "{label} roughness looks flat: [{rgh_min}..{rgh_max}] uniq={rgh_uniq}"
            );
            assert!(
                nx_max.saturating_sub(nx_min) >= 120,
                "{label} normal map looks flat: nx=[{nx_min}..{nx_max}]"
            );
        }
    }

    #[test]
    fn canonical_templates_fit_identity_at_zero_rms() {
        for tmpl in KitTemplate::ALL {
            let (tv, tt) = tmpl.data();
            let verts: Vec<Vertex> = tt
                .iter()
                .flat_map(|tri| tri.iter().map(|&idx| tv[idx as usize]))
                .map(|pos| Vertex {
                    position: pos,
                    color: [1.0; 4],
                    uv0: [0.5, 0.5],
                    uv1: [0.5, 0.5],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: [0.0, 0.0, 1.0],
                })
                .collect();
            let (matched, fit) =
                match_template(&verts).unwrap_or_else(|| panic!("{tmpl:?} failed self-match"));
            assert_eq!(matched, tmpl, "{tmpl:?} matched wrong template {matched:?}");
            assert!(fit.norm_rms < 1e-6, "{tmpl:?} self-match RMS={}", fit.norm_rms);
            assert!((fit.det - 1.0).abs() < 1e-5, "{tmpl:?} self-match det={}", fit.det);
        }
    }

    #[test]
    fn live_levels_upgrade_all_giant_mushrooms_and_preserve_vines() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let is_gm_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_giant_mush_procedural_albedo_path(&t.path))
            })
        };
        let reset_gm_upgrades = |scene: &mut LevelSceneData| -> usize {
            let mut already = 0usize;
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_gm_mat(scene, d.material) {
                    already += 1;
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_gm_mat(scene, mi)) {
                    already += 1;
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                let orig_is_veg03 = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers
                        .first()
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| is_wood_veg03_texture(&t.path))
                });
                if orig_is_veg03 && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
            already
        };

        let run_level = |name: &str| -> (LevelSceneData, GiantMushroomUpgradeStats) {
            let lvl = r3_data::level::Level::load(&dir, name)
                .unwrap_or_else(|e| panic!("load {name}: {e}"));
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl)
                .unwrap_or_else(|e| panic!("geo {name}: {e}"));
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let first = upgrade_giant_veined_mushrooms_with_stats(&mut scene);
            let st = if first.draws_upgraded == 0 {
                assert!(
                    reset_gm_upgrades(&mut scene) >= 1,
                    "{name}: expected auto-upgraded giant mushroom draws in LevelSceneData::build"
                );
                upgrade_giant_veined_mushrooms_with_stats(&mut scene)
            } else {
                first
            };
            // Verify strict whole-scene idempotency on second call!
            let draws_before = scene.draws.len();
            let verts_before = scene.vertices.len();
            let mats_before = scene.materials.len();
            upgrade_giant_veined_mushrooms(&mut scene);
            assert_eq!(scene.draws.len(), draws_before, "{name}: idempotency draws.len()");
            assert_eq!(scene.vertices.len(), verts_before, "{name}: idempotency vertices.len()");
            assert_eq!(scene.materials.len(), mats_before, "{name}: idempotency materials.len()");
            assert_eq!(
                upgrade_giant_veined_mushrooms_with_stats(&mut scene).draws_upgraded,
                0,
                "{name}: idempotency draws_upgraded == 0"
            );
            (scene, st)
        };

        // 1. intro_15 ("Vorhof des Feenrats"): ALL 6 giant veined mushrooms (36 CCs upgraded, 57 vines/other stalks untouched!)
        {
            let (_scene, st) = run_level("intro_15");
            assert_eq!(st.cap_146, 6, "intro_15 must upgrade all 6 giant 6-lobed caps");
            assert_eq!(st.stalk_36, 6, "intro_15 must upgrade all 6 fluted stalks");
            assert_eq!(st.bud_44, 10, "intro_15 must upgrade all 10 stemmed mini-shroom buds");
            assert_eq!(st.twin_79, 2, "intro_15 must upgrade both twin base nodules");
            assert_eq!(st.nodules, 12, "intro_15 must upgrade all 12 sessile base nodules");
            assert_eq!(st.unmatched_ccs_preserved, 57, "intro_15 must preserve all 57 vines/unrelated stalks");
        }

        // 2. intro_10 ("Glade of Dreams"): 4 giant veined caps + 8 sprout cushions + 108 nodules + 12 pods!
        {
            let (_scene, st) = run_level("intro_10");
            assert_eq!(st.glade_caps, 4, "intro_10 giant veined caps");
            assert_eq!(st.sprout_73, 8, "intro_10 veined sprout cushions");
            assert_eq!(st.nodules, 108, "intro_10 veined nodules");
            assert_eq!(st.pod_30, 12, "intro_10 dark woody pods");
            assert!(st.unmatched_ccs_preserved >= 120, "intro_10 must preserve tall vines/roots");
        }

        // 3. menumap (3D Main Menu): 4 giant caps + 8 sprout cushions + 81 nodules + 12 pods!
        {
            let (_scene, st) = run_level("menumap");
            assert_eq!(st.glade_caps, 4, "menumap giant veined caps");
            assert_eq!(st.sprout_73, 8, "menumap veined sprout cushions");
            assert_eq!(st.nodules, 81, "menumap veined nodules");
            assert_eq!(st.pod_30, 12, "menumap dark woody pods");
        }

        // 4. crush: 7 giant caps + 28 nodules + 7 pods!
        {
            let (_scene, st) = run_level("crush");
            assert_eq!(st.glade_caps, 7, "crush giant veined caps");
            assert_eq!(st.nodules, 28, "crush veined nodules");
            assert_eq!(st.pod_30, 7, "crush dark woody pods");
        }

        // 5. wood_10: 2 giant parasols + 4 cushion pads + 3 nodules (all 130 vines/roots preserved!)
        {
            let (_scene, st) = run_level("wood_10");
            assert_eq!(st.wood_parasols, 2, "wood_10 giant veined parasols");
            assert_eq!(st.wood_pads, 4, "wood_10 olive-rimmed veined pads");
            assert_eq!(st.nodules, 3, "wood_10 veined nodules");
            assert!(st.unmatched_ccs_preserved >= 125, "wood_10 must preserve hanging vines/roots");
        }
    }

    #[test]
    #[ignore = "Live Vulkan GPU preview capture for giant veined mushrooms"]
    fn gpu_render_giant_mushroom_live_vulkan_previews() {
        use egui_wgpu::wgpu;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let out_dir = std::env::var_os("GIANT_MUSH_PREVIEW_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    "/home/stabilergott/.t3/userdata/providers/antigravity/ac0a3dfd6dddb20962cecff6ee5fe65e19d3923be20e52c5ab52ff877f7e4c32/antigravity-acp/brain/c27249c8-18dc-448a-bb08-5f0ca6479492/scratch/intro10_mush_preview",
                )
            });
        let _ = std::fs::create_dir_all(&out_dir);

        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else {
            return;
        };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("giant_mush_vulkan_preview"),
                required_features: optional_hdr,
                required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
                experimental_features: Default::default(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: Default::default(),
            }))
        else {
            return;
        };

        let size = (1280u32, 720u32);
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("giant_mush_target"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut renderer = super::super::Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(crate::settings::GraphicsQuality::High);

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path))
                {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup {
                                source: None,
                                images: Some(t.mips),
                            };
                        }
                    }
                }
            }
            super::super::level::TextureLookup {
                source: None,
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let render_cam = |renderer: &mut super::super::Renderer,
                          sc: &mut super::super::LevelScene,
                          cam: super::super::camera::FlyCamera,
                          modern_mode: bool,
                          updated: bool,
                          fname: &str| {
            sc.set_modern(&device, &queue, renderer, modern_mode);
            sc.set_updated_models(&device, &queue, renderer, updated);
            renderer.cancel_era_transition();
            sc.update_characters(&device, &queue, 0.0, &cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [2.4, if modern_mode { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.16, 0.14, 0.24, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(sc.fog_at(cam.position));
            let wi = super::super::water::WaterInput {
                focus: cam.position.truncate(),
                dt: 1.0 / 60.0,
                drops: Vec::new(),
            };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(
                &device,
                &queue,
                &mut enc,
                &view,
                size,
                sc,
                &u,
                &wi,
                super::super::post::PostOverrides::default(),
            );
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            let out_p = out_dir.join(fname);
            crate::capture::save_png(&device, &queue, &tex, &out_p).expect("save vulkan preview");
            eprintln!("[vulkan-preview] saved {}", out_p.display());
        };

        // 1. intro_15 ("Vorhof des Feenrats"): EXACT user camera + close-up 3/4 + underside + upper courtyard!
        {
            let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo intro_15");
            let sectors =
                r3_data::level::sector::Sector::read_all(&lvl.memory, &lvl.scene).unwrap();
            let chars = r3_data::level::character::Characters::read(&lvl).unwrap();
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            ldata.environment = super::super::environment::Environment::new(&sectors);
            ldata.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(
                &sectors,
                &ldata.flames,
                &ldata.hanging_lamps,
            );
            ldata.characters = super::super::characters::CharacterSceneData::build(
                &lvl,
                chars,
                &mut ldata,
                &modern,
                &mut lookup,
            );
            let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
            sc.set_character_ai(false);

            // Shot 1 & 2: EXACT user screenshot camera (-52.9, 20.8, 4.0, yaw=67°, pitch=-20°) — Modern vs Orig 2003!
            let user_cam = super::super::camera::FlyCamera::new(
                Vec3::new(-52.9, 20.8, 4.0),
                67.0f32.to_radians(),
                (-20.0f32).to_radians(),
            );
            render_cam(&mut renderer, &mut sc, user_cam, true, true, "vulkan_01_intro15_user_cam_modern.png");
            render_cam(&mut renderer, &mut sc, user_cam, true, false, "vulkan_02_intro15_user_cam_orig2003.png");

            // Shot 3: Close-up 3/4 view of hero mushroom cap (n132), top buds, fluted stalk & base nodules!
            let closeup_cam = super::super::camera::FlyCamera::looking_at(
                Vec3::new(-56.2, 30.8, 4.2),
                Vec3::new(-49.2, 38.2, 1.0),
            );
            render_cam(&mut renderer, &mut sc, closeup_cam, true, true, "vulkan_03_intro15_closeup_hero34.png");

            // Shot 4: Low-angle underside view verifying zero backface holes, stalk seating & underside gills!
            let under_cam = super::super::camera::FlyCamera::looking_at(
                Vec3::new(-55.2, 31.8, -3.2),
                Vec3::new(-49.3, 38.4, 1.1),
            );
            render_cam(&mut renderer, &mut sc, under_cam, true, true, "vulkan_04_intro15_underside_gills.png");

            // Shot 5: Upper Courtyard giant mushroom cluster (nodes 199, 208, 209)!
            let upper_cam = super::super::camera::FlyCamera::looking_at(
                Vec3::new(104.5, 90.0, 26.8),
                Vec3::new(113.5, 102.0, 22.8),
            );
            render_cam(&mut renderer, &mut sc, upper_cam, true, true, "vulkan_05_intro15_upper_courtyard.png");
        }

        // 2. intro_10 ("Glade of Dreams"): giant veined Glade caps + triple-sprout cushions & nodules!
        {
            let lvl = r3_data::level::Level::load(&dir, "intro_10").expect("intro_10");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo intro_10");
            let sectors =
                r3_data::level::sector::Sector::read_all(&lvl.memory, &lvl.scene).unwrap();
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            ldata.environment = super::super::environment::Environment::new(&sectors);
            ldata.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(
                &sectors,
                &ldata.flames,
                &ldata.hanging_lamps,
            );
            let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
            sc.set_character_ai(false);

            // Shot 6: Glade giant veined mushroom caps (n115 around (65..76, -107, -49))
            let glade_cap_cam = super::super::camera::FlyCamera::looking_at(
                Vec3::new(71.0, -122.0, -45.5),
                Vec3::new(69.5, -106.5, -49.2),
            );
            render_cam(&mut renderer, &mut sc, glade_cap_cam, true, true, "vulkan_06_intro10_glade_caps_modern.png");

            // Shot 7: Glade veined sprout cushions & nodules (n74 around (478, -428, -62))
            let sprout_cam = super::super::camera::FlyCamera::looking_at(
                Vec3::new(480.0, -438.0, -59.5),
                Vec3::new(476.0, -429.0, -62.0),
            );
            render_cam(&mut renderer, &mut sc, sprout_cam, true, true, "vulkan_07_intro10_sprouts_modern.png");
        }
    }
}
