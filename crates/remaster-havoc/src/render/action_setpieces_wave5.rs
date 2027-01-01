//! High-fidelity Wave 5 Track W5-C2 — **Colossal Action Setpieces Kit** (`action_setpieces_wave5`):
//! upgrades 7 standardized static & animated SPO colossal architectural/action setpiece families
//! across `tower_10`, `tower_20`, `tower_30`, `sk8_20`, `knaar_20`, `moor_19`, and `knaar_60` using
//! Cycles OptiX 2048→1024 baked PBR meshes (`DirectX NEG_Y` tangent-space normals, dual raytraced
//! local + global AO, metallic in `pbr.b`, roughness in `pbr.a`, emissive strictly in `albedo.a`):
//!
//! 1. **`tower/tow_doorsfly.gf`** (`tower_30`, 10 monumental `16.7m` sliding stone blast gates:
//!    `5× 198t` + `5× 133t`, preserving the open center window for sibling `tow_doorsfly2.gf`!)
//! 2. **`tower/tow_col1.gf`** (`tower_30`, 2 draws → `40× 42t` carved Leptys handprint & spiral
//!    relief columns + `3× 35t` lintel beams — 100% of all 43 components!)
//! 3. **`tower/tow_hole.gf`** (`tower_10/20/30`, 12 draws → `9× 54t`, `9× 57t`, `8× 87t`, `4× 85t`
//!    stepped octagonal monolithic masonry tunnel collars across all three Tower acts!)
//! 4. **`sk8/sk8_machine.gf`** (`sk8_20`, 4 draws → `4× 434t`, `46.2×58.4×58.0m` colossal 1970s
//!    retro-futuristic yellow/white enameled disco filmstrip pulley machines: static 1024px PBR
//!    housing/yoke/chrome hubcaps in-place PLUS companion 512px seamlessly tiled scrolling ribbed
//!    charcoal filmstrip sprocket belt preserving live `scroll = [0.0, 0.0025]`!)
//! 5. **`knagrott/kaar_flyer.gf`** (`knaar_20`, 12 draws → `4× 72t` quad-fang arch, `7× 56t` triple
//!    fang, `7× 16t` single ivory fang, `1× 16t` glowing lime twin-claw-print sandstone trap plate —
//!    100% of all 19 components at `0.00000` RMS!)
//! 6. **`lande/lan_lancerayon.gf`** (`moor_19` `node=100`, `260t`, `8.0×9.7×11.6m` standalone SPO
//!    Hoodlum searchlight reflector turret: brushed-steel armor, stitched oiled-leather collar,
//!    antique-brass octagonal bezel with glowing cyan Fresnel lens & 3-cell glowing furnace core!)
//! 7. **`knagrott/iron01.gf`** (`knaar_60`, 2 draws → 32 exact `0.00000` RMS forged-iron arena rings,
//!    open C-collars & bolted wall mounting brackets: `12× 60t`, `4× 54t`, `12× 34t` + `4× 34t`,
//!    sharing its 1024px hammered-iron PBR atlas with Razoff's shackles in `enemy_gear_pack4.rs`!)
//!
//! ### Hybrid Connected-Component `3×4` Affine Emitter
//! - Single-piece and multi-CC hero setpieces match whole-draw first; multi-prop architectural draws
//!   decompose into position-welded connected components preserving original triangle order, testing
//!   all candidate templates for `(family, n_tris)` with both `[0, 1, 2]` and mirrored `[0, 2, 1]`
//!   corner orders and flipping output winding whenever `det(A) < 0`.
//! - Unmatched components (such as small flat trim strips on `tow_doorsfly`, `tow_hole`, or `iron01`)
//!   stay on the original draw with their authentic Ubisoft material while matched components emit on
//!   a companion `vertices: 0..0` draw so zero geometry ever disappears and `F1`/`M` toggle cleanly.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- 1. Tower of the Leptys Architectural Setpieces (Doors, Relief Columns, Tunnel Rings) ---
const TOW_DOOR_A_OBJ: &str = include_str!("../../assets/w5c2_tow_door_a.obj");
const TOW_DOOR_B_OBJ: &str = include_str!("../../assets/w5c2_tow_door_b.obj");
const TOW_COL_PILLAR_OBJ: &str = include_str!("../../assets/w5c2_tow_col_pillar.obj");
const TOW_COL_BEAM_OBJ: &str = include_str!("../../assets/w5c2_tow_col_beam.obj");
const TOW_HOLE_54_OBJ: &str = include_str!("../../assets/w5c2_tow_hole_54.obj");
const TOW_HOLE_57_OBJ: &str = include_str!("../../assets/w5c2_tow_hole_57.obj");
const TOW_HOLE_87_OBJ: &str = include_str!("../../assets/w5c2_tow_hole_87.obj");
const TOW_HOLE_85_OBJ: &str = include_str!("../../assets/w5c2_tow_hole_85.obj");
const TOWER_ARCH_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_tower_arch_albedo.png");
const TOWER_ARCH_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_tower_arch_pbr.png");

// --- 2. Teensie Highway Colossal Disco Filmstrip Machine + Scrolling Belt ---
const SK8_MACHINE_BODY_OBJ: &str = include_str!("../../assets/w5c2_sk8_machine_body.obj");
const SK8_MACHINE_BELT_OBJ: &str = include_str!("../../assets/w5c2_sk8_machine_belt.obj");
const SK8_MACHINE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_sk8_machine_albedo.png");
const SK8_MACHINE_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_sk8_machine_pbr.png");
const SK8_BELT_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_sk8_belt_albedo.png");
const SK8_BELT_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_sk8_belt_pbr.png");

// --- 3. Desert of the Knaaren Trap Blocks & Ivory Bone Fangs ---
const KAAR_ARCH72_OBJ: &str = include_str!("../../assets/w5c2_kaar_fang_arch72.obj");
const KAAR_TRI56_OBJ: &str = include_str!("../../assets/w5c2_kaar_fang_tri56.obj");
const KAAR_SINGLE16_OBJ: &str = include_str!("../../assets/w5c2_kaar_fang_single16.obj");
const KAAR_PLATE16_OBJ: &str = include_str!("../../assets/w5c2_kaar_trap_plate16.obj");
const KAAR_FLYER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_kaar_flyer_albedo.png");
const KAAR_FLYER_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_kaar_flyer_pbr.png");

// --- 4. Land of the Livid Dead Hoodlum Searchlight Reflector Turret ---
const LAN_TURRET_OBJ: &str = include_str!("../../assets/w5c2_lan_lancerayon.obj");
const LAN_TURRET_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_lan_lancerayon_albedo.png");
const LAN_TURRET_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_lan_lancerayon_pbr.png");

// --- 5. Knaaren Arena Forged Iron Rings & Brackets (Shared Atlas with Razoff's Shackles) ---
const IRON_RING60_OBJ: &str = include_str!("../../assets/w5c2_iron_ring60.obj");
const IRON_COLLAR54_OBJ: &str = include_str!("../../assets/w5c2_iron_collar54.obj");
const IRON_BRACKET34A_OBJ: &str = include_str!("../../assets/w5c2_iron_bracket34a.obj");
const IRON_BRACKET34B_OBJ: &str = include_str!("../../assets/w5c2_iron_bracket34b.obj");
const FORGED_IRON_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_forged_iron_albedo.png");
const FORGED_IRON_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_forged_iron_pbr.png");

const ATLAS_SIZE: u32 = 1024;
const BELT_ATLAS_SIZE: u32 = 512;

const TOWER_ARCH_ALBEDO_TEX_PATH: &str = "procedural/w5c2_tower_arch_albedo.gf";
const TOWER_ARCH_PBR_TEX_PATH: &str = "procedural/w5c2_tower_arch_pbr.gf";
const SK8_MACHINE_ALBEDO_TEX_PATH: &str = "procedural/w5c2_sk8_machine_albedo.gf";
const SK8_MACHINE_PBR_TEX_PATH: &str = "procedural/w5c2_sk8_machine_pbr.gf";
const SK8_BELT_ALBEDO_TEX_PATH: &str = "procedural/w5c2_sk8_belt_albedo.gf";
const SK8_BELT_PBR_TEX_PATH: &str = "procedural/w5c2_sk8_belt_pbr.gf";
const KAAR_FLYER_ALBEDO_TEX_PATH: &str = "procedural/w5c2_kaar_flyer_albedo.gf";
const KAAR_FLYER_PBR_TEX_PATH: &str = "procedural/w5c2_kaar_flyer_pbr.gf";
const LAN_TURRET_ALBEDO_TEX_PATH: &str = "procedural/w5c2_lan_lancerayon_albedo.gf";
const LAN_TURRET_PBR_TEX_PATH: &str = "procedural/w5c2_lan_lancerayon_pbr.gf";

/// Shared 1024×1024 hammered forged-iron PBR atlas paths reused by Razoff's shackles
/// (`enemy_gear_pack4.rs`) so the PNG bytes are embedded and mipmapped only once.
pub(super) const FORGED_IRON_ALBEDO_TEX_PATH: &str = "procedural/w5c2_forged_iron_albedo.gf";
pub(super) const FORGED_IRON_PBR_TEX_PATH: &str = "procedural/w5c2_forged_iron_pbr.gf";

const ALL_OWNED_ALBEDO_PATHS: &[&str] = &[
    TOWER_ARCH_ALBEDO_TEX_PATH,
    SK8_MACHINE_ALBEDO_TEX_PATH,
    SK8_BELT_ALBEDO_TEX_PATH,
    KAAR_FLYER_ALBEDO_TEX_PATH,
    LAN_TURRET_ALBEDO_TEX_PATH,
    FORGED_IRON_ALBEDO_TEX_PATH,
];

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
const MAX_NORMALIZED_RMS: f64 = 0.08;
/// Minimum absolute affine linear determinant (`|det(A)|`) rejecting collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

#[inline]
fn matches_gf_or_tga(path: &str, stem: &str) -> bool {
    matches_tail(path, &format!("{stem}.gf")) || matches_tail(path, &format!("{stem}.tga"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetpieceFamily {
    TowDoorsFly,
    TowCol1,
    TowHole,
    Sk8Machine,
    KaarFlyer,
    LanLancerayon,
    KnaarIron,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtlasKind {
    TowerArch,
    Sk8Machine,
    KaarFlyer,
    LanTurret,
    ForgedIron,
}

impl SetpieceFamily {
    fn from_texture_path(path: &str) -> Option<Self> {
        if matches_gf_or_tga(path, "tower/tow_doorsfly") {
            Some(Self::TowDoorsFly)
        } else if matches_gf_or_tga(path, "tower/tow_col1") {
            Some(Self::TowCol1)
        } else if matches_gf_or_tga(path, "tower/tow_hole") {
            Some(Self::TowHole)
        } else if matches_gf_or_tga(path, "sk8/sk8_machine") {
            Some(Self::Sk8Machine)
        } else if matches_gf_or_tga(path, "knagrott/kaar_flyer") {
            Some(Self::KaarFlyer)
        } else if matches_gf_or_tga(path, "lande/lan_lancerayon") {
            Some(Self::LanLancerayon)
        } else if matches_gf_or_tga(path, "knagrott/iron01") {
            Some(Self::KnaarIron)
        } else {
            None
        }
    }

    fn atlas(self) -> AtlasKind {
        match self {
            Self::TowDoorsFly | Self::TowCol1 | Self::TowHole => AtlasKind::TowerArch,
            Self::Sk8Machine => AtlasKind::Sk8Machine,
            Self::KaarFlyer => AtlasKind::KaarFlyer,
            Self::LanLancerayon => AtlasKind::LanTurret,
            Self::KnaarIron => AtlasKind::ForgedIron,
        }
    }

    fn allow_cc_split(self) -> bool {
        !matches!(self, Self::Sk8Machine | Self::LanLancerayon)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMesh {
    TowDoorA,
    TowDoorB,
    TowColPillar,
    TowColBeam,
    TowHole54,
    TowHole57,
    TowHole87,
    TowHole85,
    Sk8MachineBody,
    Sk8MachineBelt,
    KaarArch72,
    KaarTri56,
    KaarSingle16,
    KaarPlate16,
    LanTurret,
    IronRing60,
    IronCollar54,
    IronBracket34A,
    IronBracket34B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitTemplate {
    TowDoorA,
    TowDoorB,
    TowColPillar,
    TowColBeam,
    TowHole54,
    TowHole57,
    TowHole87,
    TowHole85,
    Sk8Machine,
    KaarArch72,
    KaarTri56,
    KaarSingle16,
    KaarPlate16,
    LanTurret,
    IronRing60,
    IronCollar54,
    IronBracket34A,
    IronBracket34B,
}

impl KitTemplate {
    #[cfg(test)]
    const ALL: [KitTemplate; 18] = [
        Self::TowDoorA,
        Self::TowDoorB,
        Self::TowColPillar,
        Self::TowColBeam,
        Self::TowHole54,
        Self::TowHole57,
        Self::TowHole87,
        Self::TowHole85,
        Self::Sk8Machine,
        Self::KaarArch72,
        Self::KaarTri56,
        Self::KaarSingle16,
        Self::KaarPlate16,
        Self::LanTurret,
        Self::IronRing60,
        Self::IronCollar54,
        Self::IronBracket34A,
        Self::IronBracket34B,
    ];

    fn mesh(self) -> KitMesh {
        match self {
            Self::TowDoorA => KitMesh::TowDoorA,
            Self::TowDoorB => KitMesh::TowDoorB,
            Self::TowColPillar => KitMesh::TowColPillar,
            Self::TowColBeam => KitMesh::TowColBeam,
            Self::TowHole54 => KitMesh::TowHole54,
            Self::TowHole57 => KitMesh::TowHole57,
            Self::TowHole87 => KitMesh::TowHole87,
            Self::TowHole85 => KitMesh::TowHole85,
            Self::Sk8Machine => KitMesh::Sk8MachineBody,
            Self::KaarArch72 => KitMesh::KaarArch72,
            Self::KaarTri56 => KitMesh::KaarTri56,
            Self::KaarSingle16 => KitMesh::KaarSingle16,
            Self::KaarPlate16 => KitMesh::KaarPlate16,
            Self::LanTurret => KitMesh::LanTurret,
            Self::IronRing60 => KitMesh::IronRing60,
            Self::IronCollar54 => KitMesh::IronCollar54,
            Self::IronBracket34A => KitMesh::IronBracket34A,
            Self::IronBracket34B => KitMesh::IronBracket34B,
        }
    }

    fn data(self) -> (&'static [[f32; 3]], &'static [[u16; 3]]) {
        match self {
            Self::TowDoorA => (TMPL_TOW_DOOR_A_198_VERTS, TMPL_TOW_DOOR_A_198_TRIS),
            Self::TowDoorB => (TMPL_TOW_DOOR_B_133_VERTS, TMPL_TOW_DOOR_B_133_TRIS),
            Self::TowColPillar => (TMPL_TOW_COL_PILLAR_42_VERTS, TMPL_TOW_COL_PILLAR_42_TRIS),
            Self::TowColBeam => (TMPL_TOW_COL_BEAM_35_VERTS, TMPL_TOW_COL_BEAM_35_TRIS),
            Self::TowHole54 => (TMPL_TOW_HOLE_54_VERTS, TMPL_TOW_HOLE_54_TRIS),
            Self::TowHole57 => (TMPL_TOW_HOLE_57_VERTS, TMPL_TOW_HOLE_57_TRIS),
            Self::TowHole87 => (TMPL_TOW_HOLE_87_VERTS, TMPL_TOW_HOLE_87_TRIS),
            Self::TowHole85 => (TMPL_TOW_HOLE_85_VERTS, TMPL_TOW_HOLE_85_TRIS),
            Self::Sk8Machine => (TMPL_SK8_MACHINE_434_VERTS, TMPL_SK8_MACHINE_434_TRIS),
            Self::KaarArch72 => (TMPL_KAAR_ARCH_72_VERTS, TMPL_KAAR_ARCH_72_TRIS),
            Self::KaarTri56 => (TMPL_KAAR_TRI_56_VERTS, TMPL_KAAR_TRI_56_TRIS),
            Self::KaarSingle16 => (TMPL_KAAR_SINGLE_16_VERTS, TMPL_KAAR_SINGLE_16_TRIS),
            Self::KaarPlate16 => (TMPL_KAAR_PLATE_16_VERTS, TMPL_KAAR_PLATE_16_TRIS),
            Self::LanTurret => (TMPL_LAN_TURRET_260_VERTS, TMPL_LAN_TURRET_260_TRIS),
            Self::IronRing60 => (TMPL_IRON_RING_60_VERTS, TMPL_IRON_RING_60_TRIS),
            Self::IronCollar54 => (TMPL_IRON_RING_54_VERTS, TMPL_IRON_RING_54_TRIS),
            Self::IronBracket34A => (TMPL_IRON_BRACKET_34A_VERTS, TMPL_IRON_BRACKET_34A_TRIS),
            Self::IronBracket34B => (TMPL_IRON_BRACKET_34B_VERTS, TMPL_IRON_BRACKET_34B_TRIS),
        }
    }

    fn candidates(family: SetpieceFamily, n_tris: usize) -> &'static [Self] {
        match (family, n_tris) {
            (SetpieceFamily::TowDoorsFly, 198) => &[Self::TowDoorA],
            (SetpieceFamily::TowDoorsFly, 133) => &[Self::TowDoorB],
            (SetpieceFamily::TowCol1, 42) => &[Self::TowColPillar],
            (SetpieceFamily::TowCol1, 35) => &[Self::TowColBeam],
            (SetpieceFamily::TowHole, 54) => &[Self::TowHole54],
            (SetpieceFamily::TowHole, 57) => &[Self::TowHole57],
            (SetpieceFamily::TowHole, 87) => &[Self::TowHole87],
            (SetpieceFamily::TowHole, 85) => &[Self::TowHole85],
            (SetpieceFamily::Sk8Machine, 434) => &[Self::Sk8Machine],
            (SetpieceFamily::KaarFlyer, 72) => &[Self::KaarArch72],
            (SetpieceFamily::KaarFlyer, 56) => &[Self::KaarTri56],
            (SetpieceFamily::KaarFlyer, 16) => &[Self::KaarSingle16, Self::KaarPlate16],
            (SetpieceFamily::LanLancerayon, 260) => &[Self::LanTurret],
            (SetpieceFamily::KnaarIron, 60) => &[Self::IronRing60],
            (SetpieceFamily::KnaarIron, 54) => &[Self::IronCollar54],
            (SetpieceFamily::KnaarIron, 34) => &[Self::IronBracket34A, Self::IronBracket34B],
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
    let mut normals = Vec::with_capacity(1536);
    let mut uvs = Vec::with_capacity(2048);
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

struct ParsedSetpieceMeshes {
    tow_door_a: ParsedBakedObj,
    tow_door_b: ParsedBakedObj,
    tow_col_pillar: ParsedBakedObj,
    tow_col_beam: ParsedBakedObj,
    tow_hole_54: ParsedBakedObj,
    tow_hole_57: ParsedBakedObj,
    tow_hole_87: ParsedBakedObj,
    tow_hole_85: ParsedBakedObj,
    sk8_machine_body: ParsedBakedObj,
    sk8_machine_belt: ParsedBakedObj,
    kaar_arch72: ParsedBakedObj,
    kaar_tri56: ParsedBakedObj,
    kaar_single16: ParsedBakedObj,
    kaar_plate16: ParsedBakedObj,
    lan_turret: ParsedBakedObj,
    iron_ring60: ParsedBakedObj,
    iron_collar54: ParsedBakedObj,
    iron_bracket34a: ParsedBakedObj,
    iron_bracket34b: ParsedBakedObj,
}

impl ParsedSetpieceMeshes {
    fn get(&self, mesh: KitMesh) -> &ParsedBakedObj {
        match mesh {
            KitMesh::TowDoorA => &self.tow_door_a,
            KitMesh::TowDoorB => &self.tow_door_b,
            KitMesh::TowColPillar => &self.tow_col_pillar,
            KitMesh::TowColBeam => &self.tow_col_beam,
            KitMesh::TowHole54 => &self.tow_hole_54,
            KitMesh::TowHole57 => &self.tow_hole_57,
            KitMesh::TowHole87 => &self.tow_hole_87,
            KitMesh::TowHole85 => &self.tow_hole_85,
            KitMesh::Sk8MachineBody => &self.sk8_machine_body,
            KitMesh::Sk8MachineBelt => &self.sk8_machine_belt,
            KitMesh::KaarArch72 => &self.kaar_arch72,
            KitMesh::KaarTri56 => &self.kaar_tri56,
            KitMesh::KaarSingle16 => &self.kaar_single16,
            KitMesh::KaarPlate16 => &self.kaar_plate16,
            KitMesh::LanTurret => &self.lan_turret,
            KitMesh::IronRing60 => &self.iron_ring60,
            KitMesh::IronCollar54 => &self.iron_collar54,
            KitMesh::IronBracket34A => &self.iron_bracket34a,
            KitMesh::IronBracket34B => &self.iron_bracket34b,
        }
    }
}

fn parsed_meshes() -> &'static ParsedSetpieceMeshes {
    static CACHE: OnceLock<ParsedSetpieceMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedSetpieceMeshes {
        tow_door_a: parse_obj(TOW_DOOR_A_OBJ),
        tow_door_b: parse_obj(TOW_DOOR_B_OBJ),
        tow_col_pillar: parse_obj(TOW_COL_PILLAR_OBJ),
        tow_col_beam: parse_obj(TOW_COL_BEAM_OBJ),
        tow_hole_54: parse_obj(TOW_HOLE_54_OBJ),
        tow_hole_57: parse_obj(TOW_HOLE_57_OBJ),
        tow_hole_87: parse_obj(TOW_HOLE_87_OBJ),
        tow_hole_85: parse_obj(TOW_HOLE_85_OBJ),
        sk8_machine_body: parse_obj(SK8_MACHINE_BODY_OBJ),
        sk8_machine_belt: parse_obj(SK8_MACHINE_BELT_OBJ),
        kaar_arch72: parse_obj(KAAR_ARCH72_OBJ),
        kaar_tri56: parse_obj(KAAR_TRI56_OBJ),
        kaar_single16: parse_obj(KAAR_SINGLE16_OBJ),
        kaar_plate16: parse_obj(KAAR_PLATE16_OBJ),
        lan_turret: parse_obj(LAN_TURRET_OBJ),
        iron_ring60: parse_obj(IRON_RING60_OBJ),
        iron_collar54: parse_obj(IRON_COLLAR54_OBJ),
        iron_bracket34a: parse_obj(IRON_BRACKET34A_OBJ),
        iron_bracket34b: parse_obj(IRON_BRACKET34B_OBJ),
    })
}

struct BakedAtlasPair {
    albedo_mips: Vec<Vec<u8>>,
    pbr_mips: Vec<Vec<u8>>,
}

struct BakedAtlases {
    tower_arch: BakedAtlasPair,
    sk8_machine: BakedAtlasPair,
    sk8_belt: BakedAtlasPair,
    kaar_flyer: BakedAtlasPair,
    lan_turret: BakedAtlasPair,
    forged_iron: BakedAtlasPair,
}

fn decode_rgba_png(bytes: &[u8], expected_size: u32, label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, expected_size, "{label} width");
    assert_eq!(info.height, expected_size, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn load_pair(alb: &[u8], pbr: &[u8], size: u32, label: &str) -> BakedAtlasPair {
    let a = TextureData::from_images(vec![decode_rgba_png(alb, size, label)])
        .unwrap_or_else(|| panic!("{label} albedo mips"));
    let p = TextureData::from_images(vec![decode_rgba_png(pbr, size, label)])
        .unwrap_or_else(|| panic!("{label} pbr mips"));
    BakedAtlasPair { albedo_mips: a.mips, pbr_mips: p.mips }
}

fn baked_atlases() -> &'static BakedAtlases {
    static CACHE: OnceLock<BakedAtlases> = OnceLock::new();
    CACHE.get_or_init(|| BakedAtlases {
        tower_arch: load_pair(TOWER_ARCH_ALBEDO_PNG, TOWER_ARCH_PBR_PNG, ATLAS_SIZE, "w5c2_tower_arch"),
        sk8_machine: load_pair(SK8_MACHINE_ALBEDO_PNG, SK8_MACHINE_PBR_PNG, ATLAS_SIZE, "w5c2_sk8_machine"),
        sk8_belt: load_pair(SK8_BELT_ALBEDO_PNG, SK8_BELT_PBR_PNG, BELT_ATLAS_SIZE, "w5c2_sk8_belt"),
        kaar_flyer: load_pair(KAAR_FLYER_ALBEDO_PNG, KAAR_FLYER_PBR_PNG, ATLAS_SIZE, "w5c2_kaar_flyer"),
        lan_turret: load_pair(LAN_TURRET_ALBEDO_PNG, LAN_TURRET_PBR_PNG, ATLAS_SIZE, "w5c2_lan_lancerayon"),
        forged_iron: load_pair(FORGED_IRON_ALBEDO_PNG, FORGED_IRON_PBR_PNG, ATLAS_SIZE, "w5c2_forged_iron"),
    })
}

/// Shared accessor for the 1024×1024 hammered forged-iron PBR atlas used by both `Knaar_60`
/// static arena rings/brackets and Razoff's forged iron shackles (`enemy_gear_pack4.rs`).
pub(super) fn forged_iron_atlas_mips() -> (&'static [Vec<u8>], &'static [Vec<u8>]) {
    let pair = &baked_atlases().forged_iron;
    (&pair.albedo_mips, &pair.pbr_mips)
}

/// Pre-parses all 19 Wave 5 W5-C2 static setpiece OBJs and decodes/mipmaps all 6 PBR atlases
/// off the frame thread at startup for hitch-free level loads.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlases();
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit (+ Rigid Polar Snap for Sk8)
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct AffineFit {
    a: [[f64; 3]; 3],
    t: [f64; 3],
    normal_mat: [[f64; 3]; 3],
    det: f64,
    norm_rms: f64,
    s_mean: [f64; 3],
    d_mean: [f64; 3],
    src_diag: f64,
    dst_diag: f64,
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

    /// Snaps a near-unit-scale noisy least-squares affine fit (e.g. `Sk8_20` quadrants `266/267`
    /// where circular belt vertices shift slightly around the ring) to the exact nearest rigid
    /// orthogonal rotation via Newton-Schulz polar iteration so adjacent wall quadrants meet flush.
    fn snap_rigid_if_unit_scale(&mut self) {
        if self.norm_rms <= 0.02 || self.src_diag < 1e-3 {
            return;
        }
        if ((self.dst_diag / self.src_diag) - 1.0).abs() >= 0.05 {
            return;
        }
        let mut r = self.a;
        for _ in 0..8 {
            let Some((inv_t, _)) = inv_transpose3(&r) else { return };
            for i in 0..3 {
                for j in 0..3 {
                    r[i][j] = 0.5 * (r[i][j] + inv_t[i][j]);
                }
            }
        }
        let Some((nt, det)) = inv_transpose3(&r) else { return };
        self.a = r;
        self.normal_mat = nt;
        self.det = det;
        self.t = [
            self.d_mean[0] - (r[0][0] * self.s_mean[0] + r[0][1] * self.s_mean[1] + r[0][2] * self.s_mean[2]),
            self.d_mean[1] - (r[1][0] * self.s_mean[0] + r[1][1] * self.s_mean[1] + r[1][2] * self.s_mean[2]),
            self.d_mean[2] - (r[2][0] * self.s_mean[0] + r[2][1] * self.s_mean[1] + r[2][2] * self.s_mean[2]),
        ];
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
        for r in (col + 1)..3 {
            let v = lhs[r][col].abs();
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
    tmpl_tris: &[[u16; 3]],
    dst_verts: &[Vertex],
    swap_12: bool,
) -> Option<AffineFit> {
    let n = dst_verts.len();
    if n != tmpl_tris.len() * 3 || n < 12 {
        return None;
    }
    let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };

    let mut s_mean = [0.0f64; 3];
    let mut d_mean = [0.0f64; 3];
    let mut s_lo = [f64::INFINITY; 3];
    let mut s_hi = [f64::NEG_INFINITY; 3];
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
                s_lo[axis] = s_lo[axis].min(sv);
                s_hi[axis] = s_hi[axis].max(sv);
                d_lo[axis] = d_lo[axis].min(dv);
                d_hi[axis] = d_hi[axis].max(dv);
            }
        }
    }
    let inv_n = 1.0 / (n as f64);
    for axis in 0..3 {
        s_mean[axis] *= inv_n;
        d_mean[axis] *= inv_n;
    }
    let src_diag = ((s_hi[0] - s_lo[0]).powi(2)
        + (s_hi[1] - s_lo[1]).powi(2)
        + (s_hi[2] - s_lo[2]).powi(2))
    .sqrt();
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

    Some(AffineFit { a, t, normal_mat, det, norm_rms, s_mean, d_mean, src_diag, dst_diag })
}

fn match_template(family: SetpieceFamily, dst_verts: &[Vertex]) -> Option<(KitTemplate, AffineFit)> {
    if dst_verts.len() % 3 != 0 {
        return None;
    }
    let cands = KitTemplate::candidates(family, dst_verts.len() / 3);
    if cands.is_empty() {
        return None;
    }
    let mut best: Option<(KitTemplate, AffineFit)> = None;
    for &tmpl in cands {
        let (tv, tt) = tmpl.data();
        for swap_12 in [false, true] {
            if let Some(mut fit) = fit_affine_with_order(tv, tt, dst_verts, swap_12) {
                if family == SetpieceFamily::Sk8Machine {
                    fit.snap_rigid_if_unit_scale();
                }
                if best.is_none_or(|(_, b)| fit.norm_rms < b.norm_rms) {
                    best = Some((tmpl, fit));
                }
                if !swap_12 && fit.norm_rms < 1e-4 {
                    return best;
                }
            }
        }
    }
    best
}

/// Splits an unindexed triangle soup `verts` into position-welded connected components
/// preserving ascending original triangle order inside each component.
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

fn append_transformed_mesh(out: &mut Vec<Vertex>, mesh_kind: KitMesh, fit: &AffineFit, color: [f32; 4]) {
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

fn bounds_and_center(verts: &[Vertex]) -> (Vec3, Vec3, Vec3) {
    let mut lo = Vec3::MAX;
    let mut hi = Vec3::MIN;
    let mut sum = Vec3::ZERO;
    for v in verts {
        let p = Vec3::from(v.position);
        lo = lo.min(p);
        hi = hi.max(p);
        sum += p;
    }
    let center = if verts.is_empty() { Vec3::ZERO } else { sum / verts.len() as f32 };
    (lo, hi, center)
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, size: u32, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: size,
            height: size,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_atlas_material(
    scene: &mut LevelSceneData,
    kind: AtlasKind,
    sector_fog: SectorFogOverride,
) -> usize {
    let atlases = baked_atlases();
    let (alb_path, pbr_path, pair, emissive_boost, normal_strength) = match kind {
        AtlasKind::TowerArch => (
            TOWER_ARCH_ALBEDO_TEX_PATH,
            TOWER_ARCH_PBR_TEX_PATH,
            &atlases.tower_arch,
            0.65,
            1.26,
        ),
        AtlasKind::Sk8Machine => (
            SK8_MACHINE_ALBEDO_TEX_PATH,
            SK8_MACHINE_PBR_TEX_PATH,
            &atlases.sk8_machine,
            0.65,
            1.20,
        ),
        AtlasKind::KaarFlyer => (
            KAAR_FLYER_ALBEDO_TEX_PATH,
            KAAR_FLYER_PBR_TEX_PATH,
            &atlases.kaar_flyer,
            1.15,
            1.26,
        ),
        AtlasKind::LanTurret => (
            LAN_TURRET_ALBEDO_TEX_PATH,
            LAN_TURRET_PBR_TEX_PATH,
            &atlases.lan_turret,
            1.65,
            1.26,
        ),
        AtlasKind::ForgedIron => (
            FORGED_IRON_ALBEDO_TEX_PATH,
            FORGED_IRON_PBR_TEX_PATH,
            &atlases.forged_iron,
            0.65,
            1.30,
        ),
    };

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let tex0 = get_or_register_tex_slot(scene, alb_path, ATLAS_SIZE, &pair.albedo_mips);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, ATLAS_SIZE, &pair.pbr_mips);
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };

    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

fn get_or_register_sk8_belt_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
    scroll: [f32; 2],
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers.first().is_some_and(|l| {
                l.scroll[0].to_bits() == scroll[0].to_bits()
                    && l.scroll[1].to_bits() == scroll[1].to_bits()
                    && scene.textures.get(l.texture).is_some_and(|t| t.path == SK8_BELT_ALBEDO_TEX_PATH)
            })
    }) {
        return existing;
    }

    let pair = &baked_atlases().sk8_belt;
    let tex0 = get_or_register_tex_slot(scene, SK8_BELT_ALBEDO_TEX_PATH, BELT_ATLAS_SIZE, &pair.albedo_mips);
    let tex1 = get_or_register_tex_slot(scene, SK8_BELT_PBR_TEX_PATH, BELT_ATLAS_SIZE, &pair.pbr_mips);
    let wrap = Wrap { repeat_u: true, repeat_v: true, mirror_u: false, mirror_v: false };

    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll, sphere_map: false },
            LayerData { texture: tex1, wrap, scroll, sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength: 1.24,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Summary statistics for Wave 5 Track W5-C2 colossal static/SPO setpiece upgrades.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ActionSetpieceStats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub tow_doors_a: usize,
    pub tow_doors_b: usize,
    pub tow_col_pillars: usize,
    pub tow_col_beams: usize,
    pub tow_holes_54: usize,
    pub tow_holes_57: usize,
    pub tow_holes_87: usize,
    pub tow_holes_85: usize,
    pub sk8_machines: usize,
    pub sk8_belt_draws: usize,
    pub kaar_arch72s: usize,
    pub kaar_tri56s: usize,
    pub kaar_single16s: usize,
    pub kaar_plate16s: usize,
    pub lan_turrets: usize,
    pub iron_rings60: usize,
    pub iron_collars54: usize,
    pub iron_brackets34: usize,
    pub unmatched_ccs_preserved: usize,
}

fn record_match(stats: &mut ActionSetpieceStats, tmpl: KitTemplate) {
    match tmpl {
        KitTemplate::TowDoorA => stats.tow_doors_a += 1,
        KitTemplate::TowDoorB => stats.tow_doors_b += 1,
        KitTemplate::TowColPillar => stats.tow_col_pillars += 1,
        KitTemplate::TowColBeam => stats.tow_col_beams += 1,
        KitTemplate::TowHole54 => stats.tow_holes_54 += 1,
        KitTemplate::TowHole57 => stats.tow_holes_57 += 1,
        KitTemplate::TowHole87 => stats.tow_holes_87 += 1,
        KitTemplate::TowHole85 => stats.tow_holes_85 += 1,
        KitTemplate::Sk8Machine => stats.sk8_machines += 1,
        KitTemplate::KaarArch72 => stats.kaar_arch72s += 1,
        KitTemplate::KaarTri56 => stats.kaar_tri56s += 1,
        KitTemplate::KaarSingle16 => stats.kaar_single16s += 1,
        KitTemplate::KaarPlate16 => stats.kaar_plate16s += 1,
        KitTemplate::LanTurret => stats.lan_turrets += 1,
        KitTemplate::IronRing60 => stats.iron_rings60 += 1,
        KitTemplate::IronCollar54 => stats.iron_collars54 += 1,
        KitTemplate::IronBracket34A | KitTemplate::IronBracket34B => stats.iron_brackets34 += 1,
    }
}

/// Upgrades all Wave 5 Track W5-C2 colossal action & architectural setpieces in `scene`
/// (`tow_doorsfly`, `tow_col1`, `tow_hole`, `sk8_machine`, `kaar_flyer`, `lan_lancerayon`,
/// and `knaar_60/iron01`) with Cycles-baked PBR 3D geometry.
pub(crate) fn upgrade_action_setpieces_wave5(scene: &mut LevelSceneData) {
    let _ = upgrade_action_setpieces_wave5_with_stats(scene);
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn upgrade_action_setpieces_wave5_with_stats(scene: &mut LevelSceneData) -> ActionSetpieceStats {
    let mut stats = ActionSetpieceStats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard: if this pass already emitted any W5-C2 PBR draw, clean 0-op.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| ALL_OWNED_ALBEDO_PATHS.contains(&t.path.as_str()))
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<(usize, SetpieceFamily)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Note: `static_geo::refine_static_geometry` runs earlier and may set `d.modern_vertices`
        // with `modern_material: None`, so we intentionally do NOT skip on `d.modern_vertices.is_some()`.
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
        let family = mat
            .layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .and_then(|t| SetpieceFamily::from_texture_path(&t.path));
        if let Some(fam) = family {
            targets.push((di, fam));
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let mut new_draws: Vec<DrawData> = Vec::new();
    let mut added_modern_tris = 0usize;

    for (di, family) in targets {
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
        let orig_scroll = scene.materials[orig_mat_idx]
            .layers
            .first()
            .map_or([0.0, 0.0], |l| l.scroll);

        let mut matched_verts: Vec<Vertex> = Vec::new();
        let mut sk8_belt_verts: Vec<Vertex> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();
        let mut matched_any = false;

        // 1. Whole-draw fast path (handles standalone heroes & single-CC doors/traps/rings)
        if let Some((tmpl, fit)) = match_template(family, &scene.vertices[start..end]) {
            let color = component_vertex_color(&scene.vertices[start..end]);
            append_transformed_mesh(&mut matched_verts, tmpl.mesh(), &fit, color);
            if tmpl == KitTemplate::Sk8Machine {
                append_transformed_mesh(&mut sk8_belt_verts, KitMesh::Sk8MachineBelt, &fit, color);
            }
            record_match(&mut stats, tmpl);
            matched_any = true;
        } else if family.allow_cc_split() {
            // 2. Per-connected-component decomposition (multi-column, multi-ring, multi-fang draws)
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
                if let Some((tmpl, fit)) = match_template(family, &cc_buf) {
                    let color = component_vertex_color(&cc_buf);
                    append_transformed_mesh(&mut matched_verts, tmpl.mesh(), &fit, color);
                    record_match(&mut stats, tmpl);
                    matched_any = true;
                } else {
                    unmatched_verts.extend_from_slice(&cc_buf);
                    stats.unmatched_ccs_preserved += 1;
                }
            }
        }

        if !matched_any || matched_verts.is_empty() {
            continue;
        }

        let kit_mat = get_or_register_atlas_material(scene, family.atlas(), sector_fog);
        stats.draws_upgraded += 1;

        if unmatched_verts.is_empty() {
            // Clean 100% in-place upgrade
            let mod_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let mod_end = scene.vertices.len() as u32;
            let draw = &mut scene.draws[di];
            draw.modern_vertices = Some(mod_start..mod_end);
            draw.modern_material = Some(kit_mat);
        } else {
            // Hybrid draw: preserve unmatched CCs on original draw, emit matched CCs on companion draw
            stats.hybrid_draws += 1;
            let unm_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&unmatched_verts);
            let unm_end = scene.vertices.len() as u32;
            {
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(unm_start..unm_end);
                draw.modern_material = None;
            }

            let (lo, hi, center) = bounds_and_center(&matched_verts);
            let m_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let m_end = scene.vertices.len() as u32;

            new_draws.push(DrawData {
                vertices: 0..0,
                modern_vertices: Some(m_start..m_end),
                modern_material: Some(kit_mat),
                node: owner_node,
                sector: owner_sector,
                material: kit_mat,
                center: center.into(),
                lo: lo.into(),
                hi: hi.into(),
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

        // Companion animated scrolling filmstrip sprocket belt draw for `sk8/sk8_machine.gf`!
        if !sk8_belt_verts.is_empty() {
            let belt_scroll = if orig_scroll[0].abs() + orig_scroll[1].abs() > 1e-6 {
                orig_scroll
            } else {
                // `level.rs` converts raw CPA scroll speeds (`0.0025` UV/ms) into UV/sec (`* 1000.0`, V-flipped).
                [0.0, -2.5]
            };
            let belt_mat = get_or_register_sk8_belt_material(scene, sector_fog, belt_scroll);
            let (lo, hi, center) = bounds_and_center(&sk8_belt_verts);
            let b_start = scene.vertices.len() as u32;
            added_modern_tris += sk8_belt_verts.len() / 3;
            scene.vertices.extend_from_slice(&sk8_belt_verts);
            let b_end = scene.vertices.len() as u32;
            stats.sk8_belt_draws += 1;

            new_draws.push(DrawData {
                vertices: 0..0,
                modern_vertices: Some(b_start..b_end),
                modern_material: Some(belt_mat),
                node: owner_node,
                sector: owner_sector,
                material: belt_mat,
                center: center.into(),
                lo: lo.into(),
                hi: hi.into(),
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

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Canonical 2003 Vertex & Triangle Templates (18 Exact Kit Templates)
// =============================================================================
const TMPL_TOW_DOOR_A_198_VERTS: &[[f32; 3]] = &[
    [-0.735527, -2.213551, -0.001465], [-0.735527, -0.608482, 3.529633], [-0.735527, 0.705204, 1.974426],
    [-0.735527, 0.808987, -2.313721], [-0.735531, -0.613701, -3.627502], [-1.005169, 4.497002, -0.139832],
    [-0.735527, 4.019894, 4.054718], [-0.735527, 4.906788, -0.125763], [-0.735527, 1.201496, -0.246704],
    [-0.925674, 0.923836, 2.009003], [-0.735527, -0.402405, 3.891663], [-1.005169, 1.161991, 6.639923],
    [-1.005169, -2.313969, 7.992340], [-0.735527, -2.106277, 8.326599], [-0.735531, -4.743111, -4.122284],
    [-0.735531, -2.404022, -4.461151], [-0.846008, -2.397594, -4.634979], [-0.846008, -0.522949, -3.793671],
    [-0.846008, 0.997635, -2.404663], [-0.846008, 1.492523, -0.242981], [-1.005173, 3.514851, -4.022034],
    [0.779778, 3.874542, -4.272705], [0.779778, 4.906788, -0.125763], [0.997875, 4.373634, -0.144043],
    [0.779778, 1.839977, -0.298798], [1.005173, 1.206997, 2.088043], [1.005173, 1.528503, -0.268707],
    [0.779781, 4.019894, 4.054718], [0.997879, 3.454082, 3.689697], [0.997879, 1.140778, 6.573029],
    [0.779781, 1.451500, 7.148499], [0.997879, -2.354183, 7.933411], [1.005173, -2.627029, 4.453888],
    [0.779781, -2.625149, 4.809235], [0.935707, -4.906792, 4.286743], [0.779778, -2.672596, -4.491760],
    [1.005169, -2.642956, -4.742615], [1.005169, -0.471176, -3.899078], [0.779778, -0.320637, -4.225616],
    [1.005173, 1.051147, -2.442474], [0.779778, 0.888832, -2.315125], [0.779778, 1.322380, -0.248810],
    [0.779778, 1.241142, -2.591522], [-0.735527, 0.954937, 6.276154], [0.779781, -0.174442, 4.235779],
    [0.853317, -2.483528, -8.326691], [0.997875, 0.948658, -6.765686], [0.997864, -2.624058, -7.877777],
    [-0.846008, -2.771667, 4.354797], [-0.846008, -4.670788, 4.199097], [-0.735527, -4.532196, 4.422150],
    [-0.735527, -2.723873, 4.640106], [-1.005169, 3.665863, 3.826324], [-0.735527, 1.451500, 7.148499],
    [-0.735531, 3.874542, -4.272705], [-1.005173, 0.999893, -6.869629], [-1.005173, -2.761261, -7.809937],
    [-0.782452, -2.822392, -7.374268], [-0.735531, 0.887737, -6.642120], [-0.846008, -4.599407, -4.389679],
    [-0.735531, 1.199741, -7.274994], [-0.735531, -2.483528, -8.326691], [0.777023, -4.459446, -4.650085],
    [0.742821, -4.599403, -4.389679], [0.779778, 0.794521, -6.453033], [0.779778, 3.315796, -3.883331],
    [0.997875, 3.585575, -4.071320], [0.779778, 4.102074, -0.153381], [0.779778, 1.456085, 2.215515],
    [1.005173, -0.303074, 3.941162], [0.779781, -2.628490, 4.177551], [0.779781, -0.399467, 3.720398],
    [0.779781, -2.575890, 7.576050], [0.779774, -4.841419, 3.924469], [0.779781, 3.209412, 3.531860],
    [-0.735531, 3.206196, -3.806946], [-0.735527, 4.125191, -0.152588], [-0.735527, 3.418613, 3.666809],
    [-0.735527, -2.561550, 7.593842], [-0.735527, -2.799763, 4.187103], [-0.735527, -4.841419, 3.924469],
    [-0.735527, 1.168762, 2.264923], [-0.735527, 1.633530, -0.238129], [-0.735527, 1.134029, -2.516876],
    [-0.735531, -0.451088, -3.961029], [-0.735531, -2.387932, -4.896332], [-0.735531, -4.453594, -4.660980],
    [0.779781, -2.110191, 8.326691], [0.779781, 0.979942, 6.275146], [0.779778, 1.199741, -7.274994],
    [0.806389, -2.822388, -7.374268], [0.697361, -4.751858, 4.530396], [0.779778, 0.975742, 1.969696],
    [0.779778, -0.566074, -3.693207], [0.779778, -2.610195, -5.019836], [0.853317, -4.743107, -4.122284],
    [-0.569702, -4.841419, 3.924469], [-0.524071, -2.213551, -0.001465], [-0.660629, -2.320442, 7.982849],
    [-0.529819, -2.106808, 8.294037], [-0.529911, -4.743111, -4.122284], [0.514965, -4.723896, 4.516632],
    [-0.480427, -4.571304, 4.441437], [-0.573776, -4.706848, 4.212494], [0.640968, -4.867752, 4.272247],
    [0.586662, -2.822388, -7.374268], [-0.549099, -2.730019, -7.868927], [-0.603405, -4.599407, -4.389679],
    [0.592945, -4.458733, -4.651428], [-0.583988, -4.454182, -4.659912], [0.555771, -2.573776, 7.578705],
    [-0.551620, -2.483528, -8.326691], [0.686279, -2.645401, -7.891754], [0.598461, -2.483528, -8.326691],
    [-0.530727, -2.563492, 7.591461], [0.774269, -2.349693, 7.940002], [0.608086, -4.841419, 3.924469],
    [0.610710, -4.743107, -4.122284], [0.853313, -2.213551, -0.001465], [0.712540, -2.213551, -0.001465],
    [0.555775, -4.599403, -4.389679], [0.555759, -1.995518, 8.277710], [-0.525608, -2.822392, -7.374268],
];

const TMPL_TOW_DOOR_A_198_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 4], [5, 6, 7], [8, 2, 9], [2, 1, 10], [11, 12, 13], [14, 15, 16], [15, 4, 17],
    [4, 18, 17], [4, 3, 18], [3, 19, 18], [20, 5, 7], [21, 22, 23], [24, 25, 26], [22, 27, 28], [27, 29, 28],
    [27, 30, 29], [30, 31, 29], [32, 33, 34], [35, 36, 37], [38, 39, 37], [37, 39, 40], [39, 41, 40], [42, 24, 26],
    [16, 15, 17], [11, 43, 12], [44, 33, 32], [45, 46, 47], [48, 49, 50], [48, 50, 51], [51, 10, 48], [52, 43, 11],
    [52, 53, 6], [5, 52, 6], [3, 8, 19], [8, 9, 19], [20, 7, 54], [55, 20, 54], [56, 57, 58], [14, 16, 59],
    [55, 54, 60], [61, 55, 60], [62, 36, 63], [47, 46, 64], [46, 65, 64], [36, 38, 37], [36, 35, 63], [46, 66, 65],
    [66, 67, 65], [68, 69, 25], [24, 68, 25], [69, 70, 71], [25, 69, 71], [29, 31, 72], [32, 34, 73], [22, 28, 74],
    [58, 75, 20], [75, 5, 20], [61, 56, 55], [58, 20, 55], [55, 56, 58], [75, 76, 5], [76, 52, 5], [76, 77, 52],
    [77, 43, 52], [53, 11, 13], [52, 11, 53], [43, 78, 12], [48, 10, 1], [79, 49, 48], [79, 80, 49], [9, 2, 10],
    [9, 10, 81], [19, 9, 81], [19, 81, 82], [18, 19, 82], [18, 82, 83], [17, 18, 83], [17, 83, 84], [16, 17, 84],
    [85, 16, 84], [59, 16, 85], [59, 85, 86], [30, 87, 31], [29, 72, 88], [28, 29, 88], [28, 88, 74], [23, 22, 74],
    [23, 74, 67], [66, 23, 67], [89, 21, 66], [21, 23, 66], [45, 89, 46], [89, 66, 46], [47, 64, 90], [33, 91, 34],
    [70, 32, 73], [69, 32, 70], [68, 44, 69], [44, 32, 69], [25, 71, 92], [26, 25, 92], [26, 92, 41], [39, 26, 41],
    [38, 42, 39], [42, 26, 39], [37, 40, 93], [35, 37, 93], [94, 36, 62], [94, 38, 36], [63, 35, 95], [0, 96, 80],
    [96, 0, 97], [98, 99, 13], [13, 12, 98], [100, 97, 0], [0, 14, 100], [34, 91, 101], [102, 103, 104], [47, 90, 105],
    [57, 56, 106], [107, 100, 14], [14, 59, 107], [105, 108, 109], [108, 105, 90], [91, 72, 110], [110, 101, 91], [111, 106, 56],
    [112, 113, 45], [114, 98, 12], [115, 110, 72], [116, 104, 103], [49, 80, 96], [109, 107, 59], [107, 109, 108], [117, 118, 119],
    [116, 119, 118], [96, 97, 119], [117, 119, 97], [119, 116, 96], [103, 96, 116], [104, 116, 73], [63, 95, 117], [108, 120, 107],
    [100, 107, 120], [59, 86, 109], [57, 109, 86], [97, 100, 117], [120, 117, 100], [62, 63, 120], [117, 120, 63], [90, 62, 108],
    [120, 108, 62], [50, 49, 103], [96, 103, 49], [73, 34, 104], [101, 104, 34], [78, 50, 102], [103, 102, 50], [104, 101, 102],
    [114, 102, 101], [12, 78, 114], [102, 114, 78], [98, 114, 110], [101, 110, 114], [72, 31, 115], [87, 115, 31], [110, 115, 98],
    [99, 98, 115], [115, 121, 99], [115, 87, 121], [109, 57, 122], [106, 122, 57], [45, 47, 112], [105, 112, 47], [56, 61, 111],
    [122, 106, 112], [113, 112, 106], [106, 111, 113], [109, 122, 105], [112, 105, 122], [1, 79, 48], [118, 73, 116], [118, 70, 73],
    [118, 71, 70], [118, 92, 71], [118, 41, 92], [118, 40, 41], [118, 93, 40], [118, 35, 93], [118, 95, 35], [118, 117, 95],
    [1, 0, 79], [0, 80, 79], [0, 8, 3], [0, 2, 8], [0, 15, 14], [0, 4, 15],
];

const TMPL_TOW_DOOR_B_133_VERTS: &[[f32; 3]] = &[
    [-0.734856, 4.217743, -0.001434], [-0.734856, -0.429813, 1.836456], [-0.734856, 0.418987, 3.071106],
    [-0.734856, -0.884853, 0.087646], [-0.734856, -0.447891, -2.032959], [-0.734859, 0.773342, -3.634369],
    [-0.734859, 1.688183, -4.122253], [-0.734856, 3.870766, 7.595551], [-0.941284, -0.405544, 6.972473],
    [-1.004509, 4.117249, 7.992371], [-0.734856, -3.292767, 4.294647], [-0.734856, -0.617970, 7.296936],
    [-0.846756, -0.615242, 1.933533], [-0.846756, -1.090950, 0.091248], [-0.846756, -0.636353, -2.107910],
    [-0.941284, -3.091824, -3.789917], [-0.734859, -1.154762, -5.896240], [-0.941284, -1.403423, -6.231110],
    [-0.846756, 0.675850, -3.816833], [-0.734859, 3.947762, -8.326660], [-0.734859, -1.799213, -6.764099],
    [-0.845341, 1.831814, -4.389648], [1.004372, 1.815395, 4.259888], [0.780453, 0.424328, 3.253662],
    [0.777706, 1.589870, 3.924500], [0.777706, 4.325016, 8.326660], [0.780453, -0.617970, 7.296936],
    [0.780453, -0.216610, 6.611481], [0.780453, -2.666943, 3.925598], [0.780453, -3.292767, 4.294647],
    [0.780449, -4.325016, 0.147705], [0.780449, -3.629742, 0.135559], [0.780449, -3.438122, -4.032776],
    [0.780449, -2.821041, -3.659241], [0.780449, -1.799213, -6.764099], [0.780449, -1.170418, -6.314331],
    [0.777702, 3.649220, -7.771149], [0.777702, 3.947762, -8.326660], [0.531902, 1.589870, 3.924500],
    [0.891487, 4.217743, -0.001434], [0.647167, 4.217743, -0.001434], [0.777702, 1.688183, -4.122253],
    [0.514893, 1.688183, -4.122253], [-0.845337, 1.760433, 4.199127], [-0.489059, 1.589870, 3.924500],
    [-0.734856, 1.589870, 3.924500], [0.777706, 3.875847, 7.603729], [0.572456, 4.325016, 8.326660],
    [-1.004501, 3.669960, -7.809875], [-0.442204, 3.947762, -8.326660], [0.777702, 1.971844, -4.650055],
    [-0.412167, 1.688183, -4.122253], [-0.444923, 4.217743, -0.001434], [0.592747, 3.947762, -8.326660],
    [-0.734856, 4.325016, 8.326660], [-0.846752, 0.277153, 3.231018], [-0.941284, -2.979969, 3.901031],
    [-0.734856, -3.577305, 0.134644], [-0.941284, -3.876732, 0.139862], [-0.734859, -3.438122, -4.032776],
    [-0.734856, -4.325012, 0.147705], [-0.781780, 3.608829, -7.374207], [0.997635, 0.597778, -3.871338],
    [0.780449, 0.773342, -3.634369], [0.997635, -0.598598, -2.395538], [0.997639, -1.180222, 0.092804],
    [0.780449, -0.301823, -2.185272], [0.780449, -0.884853, 0.087646], [0.780449, -0.429813, 1.836456],
    [0.780453, 0.041996, 3.713196], [0.780449, -0.969997, 2.091827], [0.997639, -0.713802, 1.970734],
    [-0.734856, 1.899094, 4.422211], [-0.734859, 1.977623, -4.660950], [0.780449, -1.408928, 0.096802],
    [0.997639, 0.199596, 3.523773], [0.777706, 2.013035, 4.553589], [1.004513, 1.806023, -4.373901],
    [0.780449, 0.385960, -4.157227], [0.780449, -0.824116, -2.555298], [-0.734859, -2.789822, -3.578125],
    [-0.734856, -0.170574, 6.613556], [-0.734856, -2.715508, 3.568207], [-0.734859, 0.578251, -3.999481],
    [-0.734859, -0.797348, -2.171967], [-0.734856, -1.269482, 0.094360], [-0.734856, -0.752682, 2.005493],
    [-0.734856, 0.189884, 3.329407],
];

const TMPL_TOW_DOOR_B_133_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [0, 5, 4], [0, 6, 5], [7, 8, 9], [8, 10, 11], [2, 1, 12],
    [1, 13, 12], [1, 3, 13], [3, 14, 13], [3, 4, 14], [15, 16, 17], [4, 5, 18], [17, 19, 20], [5, 6, 21],
    [22, 23, 24], [25, 26, 27], [26, 28, 27], [29, 30, 31], [30, 32, 31], [31, 32, 33], [32, 34, 35], [34, 36, 35],
    [34, 37, 36], [38, 39, 40], [39, 41, 42], [42, 40, 39], [43, 44, 45], [46, 47, 25], [48, 49, 19], [36, 42, 50],
    [51, 0, 52], [44, 52, 0], [21, 6, 51], [0, 51, 6], [42, 53, 49], [22, 24, 38], [39, 38, 24], [51, 52, 40],
    [38, 40, 52], [49, 51, 42], [40, 42, 51], [36, 37, 53], [52, 44, 38], [47, 38, 44], [44, 54, 47], [54, 7, 9],
    [8, 11, 9], [45, 55, 43], [56, 57, 58], [8, 56, 10], [58, 59, 60], [10, 58, 60], [14, 4, 18], [15, 59, 58],
    [18, 5, 21], [17, 20, 59], [49, 61, 51], [17, 48, 19], [42, 36, 53], [62, 41, 63], [32, 35, 33], [64, 62, 63],
    [65, 66, 67], [68, 65, 67], [26, 29, 28], [28, 29, 31], [47, 46, 38], [25, 27, 46], [69, 70, 71], [45, 2, 55],
    [55, 2, 12], [7, 44, 72], [61, 73, 51], [64, 63, 66], [65, 64, 66], [71, 70, 74], [23, 75, 68], [22, 75, 23],
    [46, 76, 38], [77, 42, 41], [62, 77, 41], [78, 50, 77], [50, 42, 77], [79, 78, 62], [78, 77, 62], [74, 79, 64],
    [79, 62, 64], [68, 71, 65], [74, 64, 65], [65, 71, 74], [75, 71, 68], [76, 69, 75], [75, 69, 71], [76, 22, 38],
    [76, 75, 22], [15, 17, 59], [16, 48, 17], [80, 15, 57], [80, 16, 15], [10, 56, 58], [57, 15, 58], [81, 82, 56],
    [82, 57, 56], [81, 8, 7], [81, 56, 8], [9, 11, 54], [44, 7, 54], [16, 61, 48], [61, 49, 48], [83, 18, 73],
    [14, 18, 83], [84, 14, 83], [13, 14, 84], [13, 84, 85], [12, 13, 85], [12, 85, 86], [55, 12, 86], [87, 55, 86],
    [43, 55, 87], [73, 21, 51], [18, 21, 73], [43, 87, 72], [72, 44, 43], [39, 23, 68], [39, 24, 23], [39, 67, 66],
    [39, 68, 67], [39, 63, 41], [39, 66, 63], [0, 45, 44], [0, 2, 45],
];

const TMPL_TOW_COL_PILLAR_42_VERTS: &[[f32; 3]] = &[
    [-3.243225, -4.215271, -11.111755], [4.302185, -4.080353, -11.004395], [3.549683, -3.233467, -6.824097],
    [4.365784, -4.301277, 11.111816], [-3.538452, -4.504387, 11.111816], [-3.243225, -4.215271, 7.754578],
    [2.783752, 3.318298, -10.827698], [2.783752, 3.318298, -7.292236], [2.433533, 2.399529, -6.500000],
    [-2.551392, 3.058159, -7.496521], [-2.657471, 2.252251, -0.525696], [-3.351196, 3.771774, -8.127014],
    [-3.986755, 3.993919, 8.131287], [-2.041870, -3.293678, -6.436584], [3.555420, 4.169640, 11.111816],
    [3.952209, -3.816368, 7.851990], [3.239380, 3.902061, 7.669800], [2.641235, -2.366211, 6.258179],
    [-2.249023, -3.146156, 6.487610], [-2.731750, 2.452728, 6.881287], [-3.986755, 3.993919, -11.111755],
    [-2.685059, -4.156937, -7.124512], [2.858582, -2.621048, -6.181519], [-4.365723, 4.504387, 11.111816],
    [2.215942, 2.896561, 6.402161],
];

const TMPL_TOW_COL_PILLAR_42_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [1, 6, 7], [7, 2, 1], [8, 9, 10], [11, 7, 6], [12, 5, 4], [13, 10, 9],
    [14, 3, 15], [5, 15, 3], [16, 15, 17], [18, 17, 15], [19, 18, 5], [15, 5, 18], [20, 0, 21], [22, 13, 21],
    [23, 14, 16], [15, 16, 14], [4, 23, 12], [16, 12, 23], [5, 12, 19], [16, 19, 12], [19, 16, 24], [17, 24, 16],
    [10, 24, 8], [22, 8, 24], [22, 7, 8], [9, 8, 7], [7, 11, 9], [21, 9, 11], [24, 17, 22], [13, 22, 17],
    [17, 18, 13], [10, 13, 18], [0, 2, 21], [9, 21, 13], [18, 19, 10], [24, 10, 19], [6, 20, 11], [21, 11, 20],
    [7, 22, 2], [21, 2, 22],
];

const TMPL_TOW_COL_BEAM_35_VERTS: &[[f32; 3]] = &[
    [-0.727478, -16.670177, 4.718994], [7.829254, -14.238834, 6.519958], [5.873932, -8.529945, 5.018555],
    [0.488861, 17.588026, 4.074036], [-8.532867, 15.207993, 2.232361], [-6.164856, 6.883987, 2.739319],
    [8.532867, -15.069347, -0.905396], [7.359802, -9.987663, -1.332458], [-4.377960, 6.507645, -5.279114],
    [-0.608673, -9.663647, 3.589783], [-1.147064, -1.887230, -3.273071], [0.767578, -9.584446, -2.626953],
    [2.412872, 16.627838, -4.164185], [2.087311, 9.172607, 4.201233], [3.929840, 8.043537, -3.276550],
    [1.617645, 6.361786, 2.681763], [-4.259613, 5.274246, 2.134827], [-3.058594, 5.221565, -3.344177],
    [1.184418, -17.588028, -3.253967], [-1.398621, -10.774654, 4.325623], [5.083313, -7.867569, 4.182556],
    [-6.447540, 14.197315, -6.520020], [2.853760, 5.995956, -2.433716], [6.391907, -8.877659, -0.647400],
    [0.310150, -10.793430, -3.433105],
];

const TMPL_TOW_COL_BEAM_35_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [1, 6, 7], [7, 2, 1], [8, 5, 4], [9, 10, 11], [12, 3, 13], [5, 13, 3],
    [14, 13, 15], [16, 15, 13], [17, 16, 5], [13, 5, 16], [18, 0, 19], [20, 9, 19], [13, 14, 12], [4, 21, 8],
    [5, 8, 17], [15, 22, 14], [20, 23, 22], [20, 7, 23], [19, 11, 24], [22, 15, 20], [9, 20, 15], [15, 16, 9],
    [10, 9, 16], [0, 2, 19], [11, 19, 9], [16, 17, 10], [19, 24, 18], [7, 20, 2], [19, 2, 20], [18, 6, 1],
    [18, 1, 0], [12, 21, 4], [12, 4, 3],
];

const TMPL_TOW_HOLE_54_VERTS: &[[f32; 3]] = &[
    [-0.822151, -1.526836, 1.478264], [-0.118149, -1.511505, -2.589069], [-0.193001, -1.677872, 1.417950],
    [-0.306450, 0.150841, 4.970379], [-0.874809, 0.137611, 4.629711], [-0.200600, -0.941742, 4.719868],
    [-0.257820, 1.677876, -0.611008], [-0.997559, 1.226494, 2.743740], [-0.299782, 1.274727, 3.358997],
    [-0.188446, 1.083008, -4.295235], [-0.816872, 0.993050, -3.977837], [-0.055214, -0.464432, -4.970379],
    [-0.808182, -0.501801, -4.708248], [-0.888763, -0.086823, 3.766407], [-0.828857, -0.919838, 4.222942],
    [-0.861946, -0.693836, 3.075695], [-1.021904, 1.486725, -0.417297], [-0.920540, 1.028931, -0.034325],
    [-0.879295, 0.618649, -2.076546], [-0.817192, -0.196461, -2.469997], [-0.814255, -1.385437, -2.431458],
    [-0.927528, 0.393173, 3.397221], [-0.967178, 0.786297, 2.184505], [0.904259, 0.797638, -0.143757],
    [1.003181, 0.002262, -1.606716], [0.845284, 0.590012, 1.937443], [0.845924, 0.100060, 2.764248],
    [-0.854782, -0.970280, 1.173729], [-0.792923, -0.754341, -1.174946], [1.021904, 0.086475, 0.568550],
    [0.950218, -0.572266, 1.291706], [1.005051, -0.461845, -0.569363],
];

const TMPL_TOW_HOLE_54_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 6], [11, 12, 9], [5, 0, 2], [4, 13, 14], [5, 4, 14],
    [15, 0, 14], [3, 8, 4], [7, 4, 8], [6, 16, 7], [16, 17, 7], [10, 18, 16], [10, 16, 6], [12, 19, 10],
    [12, 10, 9], [11, 1, 12], [20, 12, 1], [4, 21, 13], [0, 20, 1], [5, 14, 0], [17, 22, 7], [22, 17, 23],
    [19, 24, 18], [22, 23, 25], [21, 7, 22], [21, 26, 13], [4, 7, 21], [15, 27, 0], [14, 13, 15], [27, 20, 0],
    [28, 20, 27], [28, 19, 20], [21, 22, 25], [26, 21, 25], [12, 20, 19], [18, 17, 16], [10, 19, 18], [23, 29, 25],
    [30, 29, 31], [26, 29, 30], [31, 29, 24], [25, 29, 26], [24, 29, 23], [15, 13, 26], [27, 15, 30], [23, 17, 18],
    [23, 18, 24], [26, 30, 15], [24, 19, 28], [31, 28, 30], [28, 27, 30], [31, 24, 28],
];

const TMPL_TOW_HOLE_57_VERTS: &[[f32; 3]] = &[
    [1.211292, -1.307915, 1.168926], [0.568287, -1.642765, 1.112984], [0.457851, -1.527386, -2.889248],
    [0.390553, -0.221039, 5.274292], [0.420238, -0.887253, 4.409462], [0.822392, -0.119045, 4.887711],
    [0.173809, 0.560677, 4.875465], [0.603230, 0.711670, 4.457230], [-0.361385, 1.642761, -0.979836],
    [0.009129, 1.318417, 3.003143], [0.455738, 1.366322, 2.438072], [-0.267040, 1.006542, -4.675049],
    [0.360584, 1.091171, -4.356724], [0.128925, -0.501869, -5.274296], [0.859859, -0.332985, -5.015755],
    [1.013004, -0.727135, 3.916832], [0.970554, -0.502453, 2.792953], [0.394215, 1.621639, -0.719009],
    [0.452427, 1.158802, -0.325756], [0.552189, 0.756138, -2.365025], [0.766163, -0.039154, -2.737949],
    [1.159626, -1.174881, -2.737717], [0.797688, 0.085144, 3.524696], [0.673046, 0.554558, 3.139397],
    [0.580112, 0.941544, 1.945145], [-1.211292, 0.443665, -0.362373], [-1.039043, -0.344284, -1.871944],
    [-0.922932, -0.208237, 2.539879], [1.058002, -0.768196, 0.897308], [0.928692, -0.578644, -1.445152],
    [-0.886211, -0.788132, -0.836205], [-0.798275, -0.878784, 1.019981], [-1.086720, -0.269165, 0.314434],
    [-1.160038, 0.135880, -1.455280],
];

const TMPL_TOW_HOLE_57_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 5, 7], [8, 9, 10], [11, 8, 12], [13, 11, 14], [4, 1, 0], [5, 15, 16],
    [4, 15, 5], [16, 15, 0], [3, 5, 6], [6, 7, 9], [10, 9, 7], [8, 10, 17], [17, 10, 18], [12, 17, 19],
    [12, 8, 17], [14, 12, 20], [14, 11, 12], [13, 14, 2], [21, 2, 14], [7, 22, 23], [0, 2, 21], [4, 0, 15],
    [18, 10, 24], [24, 25, 18], [20, 19, 26], [24, 27, 25], [7, 24, 10], [23, 22, 27], [7, 23, 24], [5, 22, 7],
    [16, 0, 28], [5, 16, 22], [28, 0, 21], [29, 28, 21], [29, 21, 20], [23, 27, 24], [14, 20, 21], [19, 17, 18],
    [12, 19, 20], [30, 31, 29], [25, 27, 32], [26, 33, 32], [31, 30, 32], [27, 31, 32], [30, 26, 32], [33, 25, 32],
    [16, 27, 22], [28, 31, 16], [25, 33, 18], [18, 33, 19], [27, 16, 31], [26, 29, 20], [26, 19, 33], [29, 31, 28],
    [30, 29, 26],
];

const TMPL_TOW_HOLE_87_VERTS: &[[f32; 3]] = &[
    [1.530266, 2.299675, 1.001986], [0.561478, 2.524363, -2.138477], [0.573723, 2.664031, 0.901564],
    [0.311012, 0.405586, 3.800367], [1.192932, 0.347863, 3.512125], [0.343681, 1.469574, 3.576811],
    [0.256538, -0.825784, 3.476103], [1.141022, -0.959271, 3.673967], [0.043457, -2.664031, -0.638723],
    [1.196297, -2.024974, 2.050798], [0.083313, -1.940236, 2.462114], [0.177536, -1.779805, -3.354507],
    [1.237289, -1.761927, -3.098972], [0.322098, 0.845471, -3.800367], [1.593025, 0.739881, -3.569674],
    [1.363373, 0.974797, 2.315378], [1.316849, 1.317896, 3.234026], [-0.417587, 0.067070, 2.574266],
    [-1.419178, 0.095842, 2.385748], [-0.412437, 0.413852, 2.360289], [1.310272, -2.521181, -0.386335],
    [1.227432, -1.757806, -0.097403], [1.340782, -1.124450, -1.613459], [1.434845, 0.221127, -1.868742],
    [1.672417, 2.167252, -1.959471], [1.238686, -0.715374, 2.602430], [1.263115, 0.032824, 2.898752],
    [1.264488, -1.346581, 1.652872], [-0.508560, -1.142942, 0.689482], [-0.516266, -1.267776, 0.050585],
    [-0.453232, -0.246881, -1.186121], [-0.421959, 0.259604, -1.281162], [-0.463776, -0.417669, 2.124842],
    [-0.450333, -0.199864, 2.464731], [-0.298714, 1.076903, 1.590754], [-1.431324, 1.179936, 1.147036],
    [-0.359512, 1.270936, 1.031008], [1.486633, 1.427682, 0.831141], [1.449081, 1.126229, -0.947939],
    [-0.503296, -1.057668, -0.502544], [-1.627640, -1.014412, 0.081429], [-1.397224, 0.745440, 2.114344],
    [-0.402237, 0.578996, -0.935163], [-1.601624, 0.287709, -0.986450], [-1.638508, -0.519045, -0.719706],
    [-0.367905, 1.135137, 0.435190], [-1.518864, 1.035248, -0.253233], [-1.672409, 0.153656, 0.683779],
    [-1.511719, -0.675965, 1.701067],
];

const TMPL_TOW_HOLE_87_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 4], [8, 9, 10], [11, 12, 8], [13, 14, 11], [5, 0, 2], [4, 15, 16],
    [5, 4, 16], [15, 0, 16], [3, 6, 4], [17, 18, 19], [6, 10, 7], [9, 7, 10], [8, 20, 9], [20, 21, 9],
    [12, 22, 20], [12, 20, 8], [14, 23, 12], [14, 12, 11], [13, 1, 14], [24, 14, 1], [7, 25, 26], [0, 24, 1],
    [5, 16, 0], [21, 27, 9], [27, 21, 28], [28, 21, 29], [23, 30, 22], [30, 23, 31], [27, 28, 32], [7, 9, 27],
    [25, 17, 26], [17, 25, 33], [7, 27, 25], [34, 35, 36], [4, 7, 26], [15, 37, 0], [4, 26, 15], [37, 24, 0],
    [38, 24, 37], [38, 23, 24], [25, 27, 33], [33, 27, 32], [39, 40, 29], [14, 24, 23], [22, 21, 20], [12, 23, 22],
    [41, 19, 18], [19, 35, 34], [19, 41, 35], [42, 43, 31], [39, 44, 40], [44, 30, 43], [44, 39, 30], [36, 35, 45],
    [42, 46, 43], [46, 45, 35], [46, 38, 45], [40, 47, 48], [18, 47, 41], [43, 47, 44], [35, 47, 46], [41, 47, 35],
    [46, 47, 43], [48, 47, 18], [44, 47, 40], [19, 15, 17], [15, 26, 17], [29, 40, 28], [31, 43, 30], [40, 32, 28],
    [32, 48, 18], [32, 40, 48], [33, 18, 17], [36, 37, 34], [37, 15, 34], [32, 18, 33], [29, 21, 39], [21, 22, 39],
    [19, 34, 15], [31, 23, 38], [31, 38, 42], [30, 39, 22], [45, 38, 36], [38, 37, 36], [46, 42, 38],
];

const TMPL_TOW_HOLE_85_VERTS: &[[f32; 3]] = &[
    [-1.640331, 2.312055, 0.748962], [-0.562325, 2.701379, 0.648544], [-0.549335, 2.603371, -2.391502],
    [-0.257008, 0.398162, 4.053391], [-0.396679, 1.451766, 3.323788], [-1.152218, 0.366154, 3.765144],
    [-0.094608, -0.826949, 3.729126], [-0.999229, -0.939511, 3.420944], [0.153866, -2.701379, -0.891748],
    [0.058052, -1.978556, 2.209091], [-0.972034, -2.005416, 1.797775], [0.027195, -1.745790, -3.607531],
    [-1.033352, -1.743101, -3.351995], [-0.320347, 0.875959, -4.053391], [-1.582409, 0.752225, -3.822697],
    [-1.351093, 1.333876, 2.981003], [-1.371056, 0.990300, 2.062355], [0.494602, 0.114423, 2.321243],
    [0.447163, 0.455101, 2.107265], [1.477943, 0.151686, 2.132725], [-1.047573, -2.502980, -0.639359],
    [-1.023819, -1.738842, -0.350426], [-1.186096, -1.107460, -1.866482], [-1.384190, 0.236024, -2.121765],
    [-1.772163, 2.177668, -2.212494], [-1.197990, 0.050285, 2.645729], [-1.115696, -0.697149, 2.349407],
    [-1.092663, -1.328375, 1.399849], [0.663647, -1.099454, 0.436462], [0.681007, -1.224109, -0.202436],
    [0.539043, -0.204682, -1.439144], [0.468613, 0.301074, -1.534185], [0.562790, -0.375224, 1.871819],
    [0.532505, -0.157733, 2.211708], [-1.529274, 1.441168, 0.578121], [-1.468430, 1.140421, -1.200962],
    [0.651791, -1.014303, -0.755568], [1.772167, -0.954967, -0.171593], [1.406223, 1.235354, 0.894016],
    [0.351463, 1.142287, 1.337730], [0.424194, 0.620007, -1.188187], [1.645447, 0.346060, -1.239473],
    [1.744713, -0.459719, -0.972729], [0.327976, 1.310952, 0.777985], [0.346859, 1.175348, 0.182169],
    [1.504910, 1.092000, -0.506256], [1.630131, -0.618367, 1.448044], [1.726566, 0.213094, 0.430756],
    [1.405754, 0.800609, 1.861320],
];

const TMPL_TOW_HOLE_85_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 5, 7], [8, 9, 10], [11, 8, 12], [13, 11, 14], [4, 1, 0], [5, 15, 16],
    [4, 15, 5], [16, 15, 0], [3, 5, 6], [17, 18, 19], [6, 7, 9], [10, 9, 7], [8, 10, 20], [20, 10, 21],
    [12, 20, 22], [12, 8, 20], [14, 12, 23], [14, 11, 12], [13, 14, 2], [24, 2, 14], [7, 25, 26], [0, 2, 24],
    [4, 0, 15], [21, 10, 27], [27, 28, 21], [28, 29, 21], [23, 22, 30], [30, 31, 23], [27, 32, 28], [7, 27, 10],
    [26, 25, 17], [17, 33, 26], [7, 26, 27], [5, 25, 7], [16, 0, 34], [5, 16, 25], [34, 0, 24], [35, 34, 24],
    [35, 24, 23], [26, 33, 27], [33, 32, 27], [36, 29, 37], [14, 23, 24], [22, 20, 21], [12, 22, 23], [38, 19, 18],
    [18, 39, 38], [40, 31, 41], [36, 37, 42], [42, 41, 30], [42, 30, 36], [43, 44, 38], [40, 41, 45], [45, 38, 44],
    [45, 44, 35], [37, 46, 47], [19, 38, 47], [41, 42, 47], [38, 45, 47], [48, 38, 47], [45, 41, 47], [46, 32, 47],
    [42, 37, 47], [18, 17, 16], [16, 17, 25], [29, 28, 37], [31, 30, 41], [37, 28, 32], [32, 19, 47], [32, 46, 37],
    [33, 17, 19], [43, 39, 34], [34, 39, 16], [32, 33, 19], [29, 36, 21], [21, 36, 22], [18, 16, 39], [31, 35, 23],
    [31, 40, 35], [30, 22, 36], [44, 43, 35], [35, 43, 34], [45, 35, 40],
];

const TMPL_SK8_MACHINE_434_VERTS: &[[f32; 3]] = &[
    [23.101562, -28.850281, 29.020050], [23.101562, -6.639282, 24.601990], [11.340332, -19.424988, 19.356110],
    [11.340332, -9.620972, 17.405975], [11.340332, 6.681641, 6.512878], [23.101562, 12.190308, 12.020477],
    [11.340332, 17.574768, -9.789764], [23.101562, 24.771790, -6.809082], [11.340332, 19.524902, -19.593781],
    [23.101562, 29.189819, -29.020050], [16.578125, 21.399902, -29.020050], [11.340332, -28.851257, -19.409119],
    [11.340332, -19.240356, -29.020050], [16.578125, -28.851257, 21.231110], [11.340332, -28.851257, 11.620178],
    [11.340332, 11.788940, -29.020050], [16.375977, -29.189880, -29.020050], [-8.443604, -7.728394, 5.708832],
    [-1.398926, -4.240479, 9.196747], [-3.510986, -2.747131, 10.690094], [-0.136719, -6.154541, 7.282715],
    [-6.217773, -1.854614, 11.582642], [0.123535, -8.258362, 5.178833], [-0.649414, -10.298340, 3.138885],
    [-2.362549, -12.028320, 1.408905], [-4.809082, -13.239685, 0.197571], [-7.694092, -13.786255, -0.349030],
    [-10.669434, -13.602173, -0.164978], [-13.376221, -12.709656, 0.727570], [-15.488281, -11.216309, 2.220917],
    [-16.750488, -9.302246, 4.134949], [-17.010742, -7.198425, 6.238831], [-16.237793, -5.158447, 8.278778],
    [-14.524658, -3.428467, 10.008759], [-12.078125, -2.217102, 11.220093], [-9.193115, -1.670532, 11.766693],
    [-1.398926, 11.299133, -6.342865], [-3.510986, 12.792480, -4.849518], [-0.136719, 9.385132, -8.256897],
    [0.123535, 7.281250, -10.360779], [-0.649414, 5.241272, -12.400726], [-2.362549, 3.511292, -14.130707],
    [-4.809082, 2.299988, -15.342041], [-7.694092, 1.753357, -15.888641], [-10.669434, 1.937439, -15.704590],
    [-13.376221, 2.829956, -14.812042], [-15.488281, 4.323303, -13.318695], [-16.750488, 6.237366, -11.404663],
    [-17.010742, 8.341248, -9.300781], [-16.237793, 10.381165, -7.260834], [-14.524658, 12.111145, -5.530853],
    [-12.078125, 13.322510, -4.319519], [-9.193115, 13.869080, -3.772919], [-6.217773, 13.684998, -3.956970],
    [-8.443604, 7.811218, -9.830780], [-2.843994, -2.183594, 2.487946], [-3.021973, -3.607300, 3.552277],
    [8.375977, -7.738831, -3.067322], [8.375977, -9.250610, -2.091064], [-3.534180, -5.218628, 4.128876],
    [8.375977, -11.115662, -1.768158], [-4.319092, -6.823303, 4.148163], [8.375977, -13.108948, -2.137482],
    [-5.281982, -8.227661, 3.607849], [8.375977, -14.990051, -3.154541], [-6.306641, -9.262451, 2.573090],
    [8.375977, -16.532166, -4.696625], [-7.269531, -9.802734, 1.168701], [8.375977, -17.549194, -6.577759],
    [-8.054443, -9.783447, -0.435944], [8.375977, -17.918518, -8.571045], [-8.566895, -9.206848, -2.047302],
    [8.375977, -17.595581, -10.436066], [-8.744629, -8.142517, -3.470978], [8.375977, -16.619385, -11.947845],
    [-2.843994, 4.635742, -4.331390], [8.375977, -0.919495, -9.886627], [-3.021973, 5.700073, -5.755066],
    [8.375977, 0.056702, -11.398438], [-3.534180, 6.276672, -7.366425], [8.375977, 0.379639, -13.263458],
    [-4.319092, 6.295959, -8.971069], [8.375977, 0.010315, -15.256714], [-5.281982, 5.755676, -10.375458],
    [8.375977, -1.006714, -17.137848], [-6.306641, 4.720886, -11.410217], [8.375977, -2.548828, -18.679962],
    [-7.269531, 3.316528, -11.950531], [8.375977, -4.429993, -19.696991], [-8.054443, 1.711853, -11.931244],
    [8.375977, -6.423218, -20.066345], [-8.566895, 0.100525, -11.354645], [8.375977, -8.288269, -19.743408],
    [-8.744629, -1.323181, -10.290314], [8.375977, -9.800049, -18.767181], [12.969727, -1.063232, -20.326416],
    [8.172119, -5.815002, -23.312164], [8.172119, -1.063232, -20.326416], [12.969727, -5.815002, -23.312164],
    [8.172119, -11.391663, -23.940491], [12.969727, -11.391663, -23.940491], [8.172119, -16.688660, -22.086975],
    [12.969727, -16.688660, -22.086975], [8.172119, -20.656921, -18.118744], [12.969727, -20.656921, -18.118744],
    [8.172119, -22.510437, -12.821716], [12.969727, -22.510437, -12.821716], [8.172119, -21.882080, -7.245056],
    [12.969727, -21.882080, -7.245056], [8.172119, -18.896362, -2.493317], [12.969727, -18.896362, -2.493317],
    [8.172119, -14.144592, 0.492432], [12.969727, -14.144592, 0.492432], [8.172119, -8.567932, 1.120758],
    [12.969727, -8.567932, 1.120758], [8.172119, -3.270935, -0.732727], [12.969727, -3.270935, -0.732727],
    [8.172119, 0.697327, -4.700989], [12.969727, 0.697327, -4.700989], [8.172119, 2.550842, -9.997986],
    [12.969727, 2.550842, -9.997986], [8.172119, 1.922485, -15.574646], [12.969727, 1.922485, -15.574646],
    [8.172119, -9.979797, -11.409851], [-8.811768, -10.411987, -12.657043], [-12.057373, -11.662781, -9.672516],
    [-12.256592, -10.116211, -12.361267], [-8.811768, -11.941467, -9.951172], [-11.559326, -11.401245, -7.076141],
    [-8.811768, -11.637146, -7.312073], [-8.811768, -5.067017, -13.882202], [-12.057373, -7.427429, -13.907867],
    [-11.559326, -4.831055, -13.646301], [-8.811768, -7.706116, -14.186523], [-15.114746, -10.842957, -8.852661],
    [-15.501221, -9.246094, -11.491150], [-14.147461, -10.707214, -6.382141], [-15.114746, -6.607605, -13.088013],
    [-14.147461, -4.137085, -12.952271], [-17.805420, -9.529602, -7.539307], [-18.357178, -7.852173, -10.097260],
    [-16.425293, -9.595398, -5.270325], [-17.805420, -5.294250, -11.774658], [-16.425293, -3.025269, -11.840485],
    [-19.973633, -7.799072, -5.808777], [-20.658203, -6.015503, -8.260590], [-18.260742, -8.130432, -3.805359],
    [-19.973633, -3.563721, -10.044128], [-18.260742, -1.560303, -10.375488], [-21.493164, -5.751892, -3.761627],
    [-22.270996, -3.842834, -6.087891], [-19.547119, -6.397461, -2.072357], [-21.493164, -1.516602, -7.996979],
    [-19.547119, 0.172729, -8.642517], [-22.275635, -3.507141, -1.516846], [-23.101318, -1.460327, -3.705414],
    [-20.209473, -4.497131, -0.172058], [-22.275635, 0.728210, -5.752197], [-20.209473, 2.072998, -6.742188],
    [-22.275635, -1.195129, 0.795135], [-23.101318, 0.993408, -1.251648], [-20.209473, -2.539978, 1.785126],
    [-22.275635, 3.040161, -3.440216], [-20.209473, 4.030212, -4.785034], [-21.493164, 1.049622, 3.039917],
    [-22.270996, 3.375854, 1.130798], [-19.547119, -0.639648, 3.685425], [-21.493164, 5.284973, -1.195435],
    [-19.547119, 5.930481, -2.884705], [-19.973633, 3.096802, 5.087067], [-20.658203, 5.548584, 3.303528],
    [-18.260742, 1.093323, 5.418427], [-19.973633, 7.332153, 0.851715], [-18.260742, 7.663513, -1.151733],
    [-17.805420, 4.827332, 6.817596], [-18.357178, 7.385254, 5.140198], [-16.425293, 2.558289, 6.883392],
    [-17.805420, 9.062683, 2.582245], [-16.425293, 9.128479, 0.313232], [-15.114746, 6.140686, 8.130951],
    [-15.501221, 8.779175, 6.534088], [-14.147461, 3.670105, 7.995209], [-15.114746, 10.376038, 3.895599],
    [-14.147461, 10.240295, 1.425049], [-12.057373, 6.960510, 8.950775], [-12.256592, 9.649292, 7.404205],
    [-11.559326, 4.364136, 8.689240], [-12.057373, 11.195862, 4.715424], [-11.559326, 10.934265, 2.119080],
    [-8.811768, 7.239197, 9.229462], [-8.811768, 9.945068, 7.699982], [-8.811768, 4.600037, 8.925140],
    [-8.811768, 11.474548, 4.994110], [-8.811768, 11.170227, 2.354980], [-5.565918, 6.960510, 8.950775],
    [-5.366943, 9.649292, 7.404205], [-6.063965, 4.364136, 8.689209], [-5.565918, 11.195862, 4.715424],
    [-6.063965, 10.934265, 2.119080], [-2.508789, 6.140686, 8.130951], [-2.122314, 8.779175, 6.534088],
    [-3.476074, 3.670105, 7.995209], [-2.508789, 10.376038, 3.895599], [-3.476074, 10.240295, 1.425049],
    [0.182129, 4.827332, 6.817596], [0.733643, 7.385254, 5.140198], [-1.197998, 2.558289, 6.883392],
    [0.182129, 9.062683, 2.582245], [-1.197998, 9.128479, 0.313232], [2.350342, 3.096802, 5.087067],
    [3.034912, 5.548584, 3.303528], [0.637207, 1.093323, 5.418427], [2.350342, 7.332153, 0.851715],
    [0.637207, 7.663513, -1.151733], [3.869629, 1.049622, 3.039917], [4.647461, 3.375854, 1.130798],
    [1.923584, -0.639648, 3.685425], [3.869629, 5.284973, -1.195435], [1.923584, 5.930481, -2.884705],
    [4.652100, -1.195190, 0.795105], [5.478027, 0.993408, -1.251648], [2.585938, -2.539978, 1.785126],
    [4.652100, 3.040161, -3.440216], [2.585938, 4.030212, -4.785034], [4.652100, -3.507141, -1.516846],
    [5.478027, -1.460327, -3.705414], [2.585938, -4.497131, -0.172058], [4.652100, 0.728210, -5.752197],
    [2.585938, 2.072998, -6.742188], [3.869629, -5.751953, -3.761658], [4.647461, -3.842834, -6.087891],
    [1.923584, -6.397461, -2.072357], [3.869629, -1.516602, -7.996979], [1.923584, 0.172729, -8.642517],
    [2.350342, -7.799072, -5.808777], [3.034912, -6.015503, -8.260590], [0.637207, -8.130432, -3.805359],
    [2.350342, -3.563721, -10.044128], [0.637207, -1.560303, -10.375519], [0.182129, -9.529602, -7.539337],
    [0.733643, -7.852173, -10.097260], [-1.197998, -9.595398, -5.270325], [0.182129, -5.294250, -11.774689],
    [-1.197998, -3.025269, -11.840485], [-2.508789, -10.842957, -8.852661], [-2.122314, -9.246094, -11.491150],
    [-3.476074, -10.707214, -6.382141], [-2.508789, -6.607605, -13.088013], [-3.476074, -4.137085, -12.952271],
    [-5.565918, -11.662781, -9.672516], [-5.366943, -10.116211, -12.361267], [-6.063965, -11.401245, -7.076141],
    [-5.565918, -7.427429, -13.907867], [-6.063965, -4.831055, -13.646301], [-8.831055, 3.723633, -6.824097],
    [-8.795898, -4.435242, 1.429810],
];

const TMPL_SK8_MACHINE_434_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 1, 3], [1, 4, 3], [1, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [8, 9, 10],
    [11, 2, 3], [11, 3, 4], [12, 4, 6], [12, 6, 8], [13, 2, 14], [10, 15, 8], [16, 11, 12], [13, 0, 2],
    [11, 14, 2], [15, 12, 8], [7, 9, 8], [12, 11, 4], [17, 18, 19], [17, 20, 18], [17, 19, 21], [17, 22, 20],
    [17, 23, 22], [17, 24, 23], [17, 25, 24], [17, 26, 25], [17, 27, 26], [17, 28, 27], [17, 29, 28], [17, 30, 29],
    [17, 31, 30], [17, 32, 31], [17, 33, 32], [17, 34, 33], [17, 35, 34], [17, 21, 35], [19, 36, 37], [19, 18, 36],
    [18, 38, 36], [18, 20, 38], [20, 39, 38], [20, 22, 39], [22, 40, 39], [22, 23, 40], [23, 41, 40], [23, 24, 41],
    [24, 42, 41], [24, 25, 42], [25, 43, 42], [25, 26, 43], [26, 44, 43], [26, 27, 44], [27, 45, 44], [27, 28, 45],
    [28, 46, 45], [28, 29, 46], [29, 47, 46], [29, 30, 47], [30, 48, 47], [30, 31, 48], [31, 49, 48], [31, 32, 49],
    [32, 50, 49], [32, 33, 50], [33, 51, 50], [33, 34, 51], [34, 52, 51], [34, 35, 52], [35, 53, 52], [35, 21, 53],
    [21, 37, 53], [21, 19, 37], [54, 37, 36], [54, 53, 37], [54, 36, 38], [54, 38, 39], [54, 39, 40], [54, 40, 41],
    [54, 41, 42], [54, 42, 43], [54, 43, 44], [54, 44, 45], [54, 45, 46], [54, 46, 47], [54, 47, 48], [54, 48, 49],
    [54, 49, 50], [54, 50, 51], [54, 51, 52], [54, 52, 53], [55, 56, 57], [58, 57, 56], [56, 59, 58], [60, 58, 59],
    [59, 61, 60], [62, 60, 61], [61, 63, 62], [64, 62, 63], [63, 65, 64], [66, 64, 65], [65, 67, 66], [68, 66, 67],
    [67, 69, 68], [70, 68, 69], [69, 71, 70], [72, 70, 71], [71, 73, 72], [74, 72, 73], [73, 55, 57], [57, 74, 73],
    [75, 76, 77], [78, 77, 76], [77, 78, 79], [80, 79, 78], [79, 80, 81], [82, 81, 80], [81, 82, 83], [84, 83, 82],
    [83, 84, 85], [86, 85, 84], [85, 86, 87], [88, 87, 86], [87, 88, 89], [90, 89, 88], [89, 90, 91], [92, 91, 90],
    [91, 92, 93], [94, 93, 92], [93, 94, 76], [76, 75, 93], [95, 96, 97], [95, 98, 96], [98, 99, 96], [98, 100, 99],
    [100, 101, 99], [100, 102, 101], [102, 103, 101], [102, 104, 103], [104, 105, 103], [104, 106, 105], [106, 107, 105], [106, 108, 107],
    [108, 109, 107], [108, 110, 109], [110, 111, 109], [110, 112, 111], [112, 113, 111], [112, 114, 113], [114, 115, 113], [114, 116, 115],
    [116, 117, 115], [116, 118, 117], [118, 119, 117], [118, 120, 119], [120, 121, 119], [120, 122, 121], [122, 97, 121], [122, 95, 97],
    [123, 97, 96], [123, 96, 99], [123, 99, 101], [123, 101, 103], [123, 103, 105], [123, 105, 107], [123, 107, 109], [123, 109, 111],
    [123, 111, 113], [123, 113, 115], [123, 115, 117], [123, 117, 119], [123, 119, 121], [123, 121, 97], [124, 125, 126], [124, 127, 125],
    [127, 128, 125], [127, 129, 128], [130, 131, 132], [130, 133, 131], [133, 126, 131], [133, 124, 126], [126, 134, 135], [126, 125, 134],
    [125, 136, 134], [125, 128, 136], [132, 137, 138], [132, 131, 137], [131, 135, 137], [131, 126, 135], [135, 139, 140], [135, 134, 139],
    [134, 141, 139], [134, 136, 141], [138, 142, 143], [138, 137, 142], [137, 140, 142], [137, 135, 140], [140, 144, 145], [140, 139, 144],
    [139, 146, 144], [139, 141, 146], [143, 147, 148], [143, 142, 147], [142, 145, 147], [142, 140, 145], [145, 149, 150], [145, 144, 149],
    [144, 151, 149], [144, 146, 151], [148, 152, 153], [148, 147, 152], [147, 150, 152], [147, 145, 150], [150, 154, 155], [150, 149, 154],
    [149, 156, 154], [149, 151, 156], [153, 157, 158], [153, 152, 157], [152, 155, 157], [152, 150, 155], [155, 159, 160], [155, 154, 159],
    [154, 161, 159], [154, 156, 161], [158, 162, 163], [158, 157, 162], [157, 160, 162], [157, 155, 160], [160, 164, 165], [160, 159, 164],
    [159, 166, 164], [159, 161, 166], [163, 167, 168], [163, 162, 167], [162, 165, 167], [162, 160, 165], [165, 169, 170], [165, 164, 169],
    [164, 171, 169], [164, 166, 171], [168, 172, 173], [168, 167, 172], [167, 170, 172], [167, 165, 170], [170, 174, 175], [170, 169, 174],
    [169, 176, 174], [169, 171, 176], [173, 177, 178], [173, 172, 177], [172, 175, 177], [172, 170, 175], [175, 179, 180], [175, 174, 179],
    [174, 181, 179], [174, 176, 181], [178, 182, 183], [178, 177, 182], [177, 180, 182], [177, 175, 180], [180, 184, 185], [180, 179, 184],
    [179, 186, 184], [179, 181, 186], [183, 187, 188], [183, 182, 187], [182, 185, 187], [182, 180, 185], [185, 189, 190], [185, 184, 189],
    [184, 191, 189], [184, 186, 191], [188, 192, 193], [188, 187, 192], [187, 190, 192], [187, 185, 190], [190, 194, 195], [190, 189, 194],
    [189, 196, 194], [189, 191, 196], [193, 197, 198], [193, 192, 197], [192, 195, 197], [192, 190, 195], [195, 199, 200], [195, 194, 199],
    [194, 201, 199], [194, 196, 201], [198, 202, 203], [198, 197, 202], [197, 200, 202], [197, 195, 200], [200, 204, 205], [200, 199, 204],
    [199, 206, 204], [199, 201, 206], [203, 207, 208], [203, 202, 207], [202, 205, 207], [202, 200, 205], [205, 209, 210], [205, 204, 209],
    [204, 211, 209], [204, 206, 211], [208, 212, 213], [208, 207, 212], [207, 210, 212], [207, 205, 210], [210, 214, 215], [210, 209, 214],
    [209, 216, 214], [209, 211, 216], [213, 217, 218], [213, 212, 217], [212, 215, 217], [212, 210, 215], [215, 219, 220], [215, 214, 219],
    [214, 221, 219], [214, 216, 221], [218, 222, 223], [218, 217, 222], [217, 220, 222], [217, 215, 220], [220, 224, 225], [220, 219, 224],
    [219, 226, 224], [219, 221, 226], [223, 227, 228], [223, 222, 227], [222, 225, 227], [222, 220, 225], [225, 229, 230], [225, 224, 229],
    [224, 231, 229], [224, 226, 231], [228, 232, 233], [228, 227, 232], [227, 230, 232], [227, 225, 230], [230, 234, 235], [230, 229, 234],
    [229, 236, 234], [229, 231, 236], [233, 237, 238], [233, 232, 237], [232, 235, 237], [232, 230, 235], [235, 239, 240], [235, 234, 239],
    [234, 241, 239], [234, 236, 241], [238, 242, 243], [238, 237, 242], [237, 240, 242], [237, 235, 240], [240, 244, 245], [240, 239, 244],
    [239, 246, 244], [239, 241, 246], [243, 247, 248], [243, 242, 247], [242, 245, 247], [242, 240, 245], [245, 249, 250], [245, 244, 249],
    [244, 251, 249], [244, 246, 251], [248, 252, 253], [248, 247, 252], [247, 250, 252], [247, 245, 250], [250, 127, 124], [250, 249, 127],
    [249, 129, 127], [249, 251, 129], [253, 133, 130], [253, 252, 133], [252, 124, 133], [252, 250, 124], [130, 132, 254], [132, 138, 254],
    [138, 143, 254], [143, 148, 254], [148, 153, 254], [153, 158, 254], [158, 163, 254], [163, 168, 254], [168, 173, 254], [173, 178, 254],
    [178, 183, 254], [183, 188, 254], [188, 193, 254], [193, 198, 254], [198, 203, 254], [203, 208, 254], [208, 213, 254], [213, 218, 254],
    [218, 223, 254], [223, 228, 254], [228, 233, 254], [233, 238, 254], [238, 243, 254], [243, 248, 254], [248, 253, 254], [253, 130, 254],
    [128, 129, 255], [136, 128, 255], [141, 136, 255], [146, 141, 255], [151, 146, 255], [156, 151, 255], [161, 156, 255], [166, 161, 255],
    [171, 166, 255], [176, 171, 255], [181, 176, 255], [186, 181, 255], [191, 186, 255], [196, 191, 255], [201, 196, 255], [206, 201, 255],
    [211, 206, 255], [216, 211, 255], [221, 216, 255], [226, 221, 255], [231, 226, 255], [236, 231, 255], [241, 236, 255], [246, 241, 255],
    [251, 246, 255], [129, 251, 255],
];

const TMPL_KAAR_ARCH_72_VERTS: &[[f32; 3]] = &[
    [1.362808, -1.660675, -0.886553], [-0.546135, -3.013191, -0.886553], [-1.235435, -2.492775, -2.776711],
    [1.137802, -0.792900, -2.776711], [-0.165863, -1.613274, -0.882397], [-1.381241, -1.546532, -2.773159],
    [0.701393, -1.361664, -0.884970], [0.551468, -0.105316, -2.773161], [1.123283, -1.863098, 0.796562],
    [-0.417992, -2.846146, 0.796562], [-0.074928, -1.784622, 0.800718], [0.499596, -1.564217, 0.798481],
    [-0.127808, -2.042229, 2.776711], [2.980309, 0.180771, -1.360092], [1.699677, -1.060524, -1.360092],
    [2.752670, 0.756729, -2.776108], [1.816422, 1.439499, -2.773159], [1.852043, 0.136490, -1.358501],
    [1.602699, -0.450127, 0.395067], [1.400085, -0.467560, -1.340117], [2.590240, 0.047043, 0.412296],
    [1.692238, -0.839531, 0.412296], [1.657341, 0.010941, 0.413889], [1.642036, 0.324982, 2.139692],
    [-1.861885, -2.749336, -1.596100], [-3.235756, -2.442490, -1.596100], [-3.396843, -2.051392, -2.776108],
    [-2.135918, -1.789017, -1.593151], [-2.841682, -1.258545, -2.773159], [-2.225525, -2.853180, -0.275677],
    [-3.138206, -2.623573, -0.275677], [-2.363342, -2.115852, -0.272728], [-2.147079, -1.934662, 1.744074],
    [3.396851, 2.176964, -1.643936], [2.959839, 0.968468, -1.643938], [3.355202, 3.013184, -2.775360],
    [2.641991, 1.752052, -1.638962], [2.631592, 2.612709, -2.773161], [3.256241, 1.817482, -0.661362],
    [3.041092, 1.201729, -0.661362], [2.848068, 1.655800, -0.656385], [2.942047, 1.591324, 0.318651],
];

const TMPL_KAAR_ARCH_72_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [6, 0, 3], [6, 7, 4], [7, 5, 4], [8, 9, 1],
    [1, 0, 8], [9, 10, 4], [4, 1, 9], [11, 8, 0], [11, 6, 10], [9, 8, 12], [10, 9, 12], [8, 11, 12],
    [13, 14, 3], [3, 15, 13], [16, 7, 17], [17, 13, 15], [15, 16, 17], [14, 18, 19], [19, 3, 14], [20, 21, 14],
    [14, 13, 20], [22, 20, 13], [13, 17, 22], [18, 22, 17], [17, 19, 18], [21, 20, 23], [20, 22, 23], [22, 18, 23],
    [24, 25, 26], [26, 2, 24], [27, 24, 2], [2, 5, 27], [25, 27, 28], [28, 26, 25], [5, 28, 27], [29, 30, 25],
    [25, 24, 29], [31, 29, 24], [24, 27, 31], [30, 31, 27], [27, 25, 30], [30, 29, 32], [29, 31, 32], [31, 30, 32],
    [6, 11, 0], [11, 10, 12], [7, 6, 3], [6, 4, 10], [19, 17, 7], [3, 19, 7], [18, 14, 21], [23, 18, 21],
    [33, 34, 15], [15, 35, 33], [15, 36, 16], [36, 15, 34], [36, 33, 35], [35, 37, 36], [37, 16, 36], [38, 39, 34],
    [34, 33, 38], [39, 40, 36], [36, 34, 39], [40, 38, 33], [33, 36, 40], [39, 38, 41], [40, 39, 41], [38, 40, 41],
];

const TMPL_KAAR_TRI_56_VERTS: &[[f32; 3]] = &[
    [-0.522598, -1.932533, 0.784560], [1.207474, -0.795303, 0.784560], [-1.279991, -1.795776, 2.457267],
    [1.035278, -0.020882, 2.457267], [-0.143044, -0.706169, 0.780883], [-1.043045, -0.982315, 2.454124],
    [0.631744, -0.510422, 0.783158], [0.537949, 0.605339, 2.454125], [-0.404106, -1.788757, -0.704922],
    [0.989380, -0.966934, -0.704922], [-0.067909, -0.860527, -0.708599], [0.447014, -0.683334, -0.706619],
    [-0.122635, -1.086716, -2.457266], [1.690582, -0.220779, 1.203623], [2.861534, 0.837494, 1.203622],
    [2.865524, 1.661118, 2.456733], [2.112228, 1.932533, 2.454124], [1.862305, 0.833176, 1.202213],
    [1.756828, 0.365326, -0.349616], [1.443932, 0.312904, 1.185945], [1.823990, 0.018166, -0.364862],
    [2.645584, 0.774529, -0.364862], [1.819397, 0.771408, -0.366274], [1.815552, 1.049629, -1.893532],
    [-2.865524, -1.007332, 1.412477], [-1.878380, -1.767258, 1.412477], [-2.848457, -0.633408, 2.456733],
    [-1.739006, -0.894554, 1.409869], [-2.106667, -0.205139, 2.454124], [-2.855011, -1.189049, 0.243960],
    [-2.208878, -1.714546, 0.243961], [-2.043648, -1.071632, 0.241353], [-1.802437, -1.007195, -1.543428],
];

const TMPL_KAAR_TRI_56_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 0, 5], [2, 5, 0], [1, 6, 3], [7, 6, 4], [5, 7, 4], [8, 9, 0],
    [1, 0, 9], [10, 8, 4], [0, 4, 8], [9, 11, 1], [6, 11, 10], [9, 8, 12], [8, 10, 12], [11, 9, 12],
    [13, 14, 3], [15, 3, 14], [7, 16, 17], [14, 17, 15], [16, 15, 17], [18, 13, 19], [3, 19, 13], [20, 21, 13],
    [14, 13, 21], [21, 22, 14], [17, 14, 22], [22, 18, 17], [19, 17, 18], [21, 20, 23], [22, 21, 23], [18, 22, 23],
    [24, 25, 26], [2, 26, 25], [25, 27, 2], [5, 2, 27], [27, 24, 28], [26, 28, 24], [28, 5, 27], [29, 30, 24],
    [25, 24, 30], [30, 31, 25], [27, 25, 31], [31, 29, 27], [24, 27, 29], [30, 29, 32], [31, 30, 32], [29, 31, 32],
    [11, 6, 1], [10, 11, 12], [6, 7, 3], [4, 6, 10], [17, 19, 7], [19, 3, 7], [13, 18, 20], [18, 23, 20],
];

const TMPL_KAAR_SINGLE_16_VERTS: &[[f32; 3]] = &[
    [0.679237, 0.764412, 0.245948], [-0.586815, 0.230782, 0.245948], [1.050369, 0.741386, 1.189426],
    [-1.050362, -0.100182, 1.189427], [0.186043, -0.014755, 0.242309], [1.046402, -0.116425, 1.185787],
    [-0.496666, -0.764420, 1.185787], [0.308022, 0.609856, -0.472676], [-0.250923, 0.364029, -0.472676],
    [0.120377, 0.187790, -0.476316], [0.104515, 0.293297, -1.189427],
];

const TMPL_KAAR_SINGLE_16_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 0, 5], [2, 5, 0], [1, 4, 3], [6, 3, 4], [5, 6, 4], [7, 8, 0],
    [1, 0, 8], [9, 7, 4], [0, 4, 7], [8, 9, 1], [4, 1, 9], [8, 7, 10], [7, 9, 10], [9, 8, 10],
];

const TMPL_KAAR_PLATE_16_VERTS: &[[f32; 3]] = &[
    [-0.926132, -4.053116, -0.359167], [3.501507, -2.874825, 0.359386], [-0.912075, -3.723541, 0.359158],
    [3.636898, -3.108292, -0.358889], [3.533894, 3.339226, -0.358887], [3.381729, 3.413536, 0.359383],
    [-3.636898, -3.386269, -0.359308], [-3.505512, -3.294052, 0.359022], [-3.265957, 3.413536, 0.358986],
    [-0.264671, 4.053108, -0.359148], [-0.340622, 3.613121, 0.359140], [-3.608540, 3.486282, -0.359386],
];

const TMPL_KAAR_PLATE_16_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 5], [6, 7, 8], [5, 4, 9], [8, 10, 9], [8, 9, 11], [6, 8, 11],
    [7, 10, 8], [0, 7, 6], [1, 3, 5], [2, 1, 5], [10, 2, 5], [0, 2, 7], [7, 2, 10], [10, 5, 9],
];

const TMPL_LAN_TURRET_260_VERTS: &[[f32; 3]] = &[
    [-3.487976, 0.046646, -1.388605], [-3.999527, -0.767502, 0.372736], [-3.991760, 0.827805, 0.391159],
    [-4.002518, -1.670273, -0.489927], [-3.999603, -1.851929, -1.773720], [-3.991867, -1.261726, -2.819113],
    [-3.982315, 0.032982, -3.329962], [-3.974548, 1.285713, -2.887148], [-3.971558, 1.931564, -1.875177],
    [-3.978333, 1.821815, -0.507771], [-3.849380, 1.118103, 0.940969], [-2.013275, -0.757057, 0.432117],
    [-2.014633, 0.900261, 0.441374], [-3.852905, -0.983383, 0.925968], [-2.010574, -1.697388, -0.463631],
    [-3.852692, -2.174057, -0.210892], [-2.007538, -1.886314, -1.797274], [-3.848846, -2.413307, -1.902124],
    [-2.005325, -1.271927, -2.885536], [-3.842804, -1.634796, -3.281206], [-2.004776, 0.075760, -3.411800],
    [-3.836899, 0.073463, -3.950418], [-2.006119, 1.379433, -2.947186], [-3.833389, 1.725914, -3.363165],
    [-2.008835, 2.051788, -1.893749], [-3.833588, 2.577888, -2.028206], [-2.012970, 1.941635, -0.482582],
    [-3.840454, 2.435532, -0.234993], [-0.728409, 0.021355, 1.962816], [-0.727463, -1.431671, 1.949467],
    [-0.723389, -3.095329, 0.360374], [-1.035461, -2.694183, -1.955153], [-0.716064, -2.345657, -3.942387],
    [-0.715286, 0.046257, -4.881618], [-0.717224, 2.360321, -4.060560], [-0.721100, 3.553543, -2.191034],
    [-1.031799, 2.946198, -1.976362], [-1.485336, 3.699295, -0.088850], [-0.106766, 4.681488, -1.037966],
    [-1.406326, 3.731926, -2.011412], [-1.108185, 2.688545, -0.474070], [-0.729385, 1.511681, 1.976507],
    [-0.727020, 3.353996, 0.324986], [0.694916, -1.613304, 2.339916], [0.697388, -2.675354, 1.327145],
    [0.699265, -3.482384, 0.557562], [0.708557, 0.042122, -5.312241], [0.707687, -2.354485, -4.377598],
    [0.706390, 2.351570, -4.511055], [0.705154, 2.813522, -3.879852], [0.702042, 3.970337, -2.299227],
    [0.694122, 2.744026, 1.419714], [0.692764, 1.683746, 2.371281], [0.693420, 0.674713, 2.361681],
    [2.120529, 1.683746, 2.371281], [0.694290, -0.650581, 2.349075], [2.122696, -1.613304, 2.339916],
    [2.126053, -3.056396, 0.963783], [2.127045, -3.482384, 0.557560], [2.131912, -3.858040, -2.096544],
    [1.467834, -3.548370, -0.041239], [2.135468, -2.636848, -4.259636], [0.707291, -2.653664, -3.909384],
    [2.136322, 0.042122, -5.312241], [2.134171, 2.633926, -4.393095], [2.129822, 3.970337, -2.299227],
    [2.123184, 3.746330, 0.520184], [1.394150, 3.926933, -1.752934], [1.265610, 4.802200, -1.967709],
    [1.338028, 4.829620, -0.088305], [0.546066, 4.521172, -2.692999], [-0.788910, 4.029770, -2.670280],
    [-0.794769, 4.026146, 0.746384], [1.463608, 3.794357, -0.084282], [0.695404, 3.746330, 0.520184],
    [0.539520, 4.517105, 0.759285], [3.116776, -1.272041, 1.542194], [3.115082, 1.320213, 1.568819],
    [2.124390, -2.344200, 1.642933], [3.120193, -2.746277, 0.139948], [3.124039, -3.042076, -1.949900],
    [3.126831, -2.080498, -3.653120], [2.133957, -3.154823, -3.342152], [3.127518, 0.031403, -4.483002],
    [3.125809, 2.073051, -3.759556], [3.122391, 3.122009, -2.109491], [3.117172, 2.945625, 0.110518],
    [2.122498, 3.206306, 1.004837], [2.121460, 2.399361, 1.729042], [3.681641, -0.649040, 0.178246],
    [3.680740, 0.726135, 0.191658], [3.683472, -1.438972, -0.569754], [3.685516, -1.596634, -1.683626],
    [3.686996, -1.084122, -2.591431], [3.687363, 0.041512, -3.033751], [3.686462, 1.129692, -2.648161],
    [3.684631, 1.688774, -1.768688], [3.681854, 1.594765, -0.585442], [4.002518, 0.057121, -1.379244],
    [1.397995, -3.662987, -1.715555], [0.705902, -3.706383, -2.261848], [-0.717255, -3.289597, -2.153654],
    [-1.108719, -2.431656, -0.443153], [-0.102921, -4.417542, -1.000586], [-1.481491, -3.435349, -0.051472],
    [-1.402481, -3.467972, -1.974031], [1.269455, -4.538254, -1.930330], [1.341873, -4.565674, -0.050926],
    [0.549911, -4.257225, -2.655621], [-0.785065, -3.765823, -2.632902], [-0.790924, -3.762192, 0.783760],
    [0.543365, -4.253159, 0.796663], [2.126053, -3.438705, 1.364695], [0.697388, -3.057663, 1.728052],
    [2.124390, -2.726509, 2.043842], [1.649277, -4.821976, 3.544924], [0.597214, -0.655823, 2.889784],
    [-0.825500, 0.016113, 2.503525], [0.596344, 0.669472, 2.902391], [-0.594147, -0.014038, 5.815916],
    [2.121460, 2.716507, 2.082428], [0.694122, 3.061180, 1.773100], [2.122498, 3.523460, 1.358223],
    [1.646027, 4.791855, 3.622646], [0.655716, -2.750877, -4.630949], [-0.768036, -2.742050, -4.195740],
    [0.655319, -3.050056, -4.162735], [-0.772827, 2.739357, -4.338129], [0.650787, 2.730598, -4.788628],
    [0.649551, 3.192558, -4.157423], [-0.078827, -4.829628, -5.596567], [-0.102219, 4.782669, -5.815916],
];

const TMPL_LAN_TURRET_260_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [0, 5, 4], [0, 6, 5], [0, 7, 6], [0, 8, 7], [0, 9, 8],
    [0, 2, 9], [10, 11, 12], [10, 13, 11], [13, 14, 11], [13, 15, 14], [15, 16, 14], [15, 17, 16], [17, 18, 16],
    [17, 19, 18], [19, 20, 18], [19, 21, 20], [21, 22, 20], [21, 23, 22], [23, 24, 22], [23, 25, 24], [25, 26, 24],
    [25, 27, 26], [27, 12, 26], [27, 10, 12], [2, 1, 13], [13, 10, 2], [1, 3, 15], [15, 13, 1], [3, 4, 17],
    [17, 15, 3], [4, 5, 19], [19, 17, 4], [5, 6, 21], [21, 19, 5], [6, 7, 23], [23, 21, 6], [7, 8, 25],
    [25, 23, 7], [8, 9, 27], [27, 25, 8], [9, 2, 10], [10, 27, 9], [11, 28, 12], [28, 11, 29], [30, 29, 11],
    [11, 14, 30], [14, 16, 31], [32, 31, 16], [16, 18, 32], [33, 32, 18], [18, 20, 33], [34, 33, 20], [20, 22, 34],
    [35, 34, 22], [22, 24, 36], [37, 38, 39], [24, 26, 40], [41, 42, 26], [26, 12, 41], [28, 29, 43], [30, 44, 29],
    [44, 30, 45], [46, 47, 32], [32, 33, 46], [48, 46, 33], [33, 34, 48], [35, 49, 34], [49, 35, 50], [41, 51, 42],
    [51, 41, 52], [53, 54, 52], [55, 43, 56], [57, 45, 58], [59, 58, 60], [47, 61, 62], [63, 61, 47], [47, 46, 63],
    [64, 63, 46], [46, 48, 64], [49, 64, 48], [49, 50, 65], [66, 65, 67], [68, 38, 69], [51, 52, 54], [38, 70, 71],
    [39, 38, 71], [40, 26, 42], [38, 37, 72], [36, 35, 22], [40, 36, 24], [73, 74, 66], [67, 73, 66], [67, 65, 50],
    [38, 68, 70], [35, 36, 39], [39, 71, 35], [50, 35, 71], [71, 70, 50], [42, 74, 75], [75, 72, 42], [74, 73, 69],
    [69, 75, 74], [40, 42, 72], [72, 37, 40], [36, 40, 37], [37, 39, 36], [73, 67, 68], [68, 69, 73], [67, 50, 70],
    [70, 68, 67], [72, 75, 38], [75, 69, 38], [76, 77, 54], [54, 56, 76], [78, 76, 56], [57, 58, 79], [80, 79, 58],
    [58, 59, 80], [81, 80, 59], [82, 61, 81], [83, 81, 61], [61, 63, 83], [84, 83, 63], [63, 64, 84], [85, 84, 64],
    [64, 65, 85], [66, 85, 65], [85, 66, 86], [87, 86, 66], [88, 54, 77], [89, 90, 77], [77, 76, 89], [91, 89, 76],
    [76, 79, 91], [92, 91, 79], [79, 80, 92], [93, 92, 80], [80, 81, 93], [94, 93, 81], [81, 83, 94], [95, 94, 83],
    [83, 84, 95], [96, 95, 84], [84, 85, 96], [97, 96, 85], [85, 86, 97], [90, 97, 86], [86, 77, 90], [90, 89, 98],
    [89, 91, 98], [91, 92, 98], [92, 93, 98], [93, 94, 98], [94, 95, 98], [95, 96, 98], [96, 97, 98], [97, 90, 98],
    [60, 58, 45], [99, 100, 59], [60, 99, 59], [32, 101, 31], [102, 30, 14], [31, 102, 14], [103, 104, 105], [103, 106, 107],
    [108, 103, 109], [103, 105, 109], [104, 103, 110], [106, 103, 108], [31, 101, 105], [109, 105, 101], [101, 100, 109], [108, 109, 100],
    [45, 30, 111], [110, 111, 30], [60, 45, 107], [111, 107, 45], [30, 102, 110], [104, 110, 102], [102, 31, 104], [105, 104, 31],
    [99, 60, 106], [107, 106, 60], [100, 99, 108], [106, 108, 99], [111, 110, 103], [107, 111, 103], [76, 78, 79], [78, 56, 43],
    [78, 57, 79], [44, 78, 43], [57, 44, 45], [44, 43, 29], [44, 57, 112], [112, 113, 44], [57, 78, 114], [114, 112, 57],
    [78, 44, 113], [113, 114, 78], [113, 112, 115], [112, 114, 115], [114, 113, 115], [55, 28, 43], [28, 41, 12], [54, 53, 56],
    [53, 52, 41], [28, 53, 41], [53, 55, 56], [28, 55, 116], [116, 117, 28], [55, 53, 118], [118, 116, 55], [53, 28, 117],
    [117, 118, 53], [117, 116, 119], [116, 118, 119], [118, 117, 119], [88, 51, 54], [51, 74, 42], [86, 87, 88], [87, 66, 74],
    [51, 87, 74], [86, 88, 77], [51, 88, 120], [120, 121, 51], [88, 87, 122], [122, 120, 88], [87, 51, 121], [121, 122, 87],
    [121, 120, 123], [120, 122, 123], [122, 121, 123], [82, 62, 61], [32, 62, 101], [59, 82, 81], [82, 59, 100], [62, 82, 100],
    [62, 100, 101], [64, 49, 65], [32, 47, 124], [124, 125, 32], [47, 62, 126], [126, 124, 47], [62, 32, 125], [125, 126, 62],
    [48, 34, 127], [127, 128, 48], [34, 49, 129], [129, 127, 34], [49, 48, 128], [128, 129, 49], [125, 124, 130], [124, 126, 130],
    [126, 125, 130], [129, 128, 131], [128, 127, 131], [127, 129, 131],
];

const TMPL_IRON_RING_60_VERTS: &[[f32; 3]] = &[
    [-1.246193, 1.807486, 0.167631], [-0.958458, 1.642252, 1.060007], [-0.720665, 2.171907, 1.095854],
    [-1.053345, 2.351770, 0.040777], [-0.584160, 1.259390, 1.850790], [-0.291039, 1.727171, 1.993238],
    [-0.128029, 0.610479, 2.414312], [0.280464, 0.870901, 2.732954], [0.557297, -0.723169, 2.470526],
    [1.018280, -0.548468, 2.718778], [0.798988, -1.486746, 1.856096], [1.350708, -1.525335, 2.027105],
    [0.840462, -1.955891, 1.011076], [1.405731, -2.079725, 1.045965], [0.738045, -2.176376, 0.084848],
    [1.289566, -2.345945, -0.049109], [0.550072, -2.177094, -0.734568], [1.063560, -2.351770, -1.034743],
    [0.293022, -1.958488, -1.375471], [0.747551, -2.085253, -1.808058], [-0.088524, -1.410780, -1.837145],
    [0.290756, -1.437483, -2.370314], [-0.643250, -0.440557, -2.127039], [-0.362938, -0.310972, -2.732954],
    [-1.153183, 0.602671, -2.064154], [-0.962814, 0.904192, -2.661028], [-1.392868, 1.317720, -1.546377],
    [-1.239822, 1.747103, -2.035097], [-1.405731, 1.710302, -0.741759], [-1.247437, 2.223040, -1.063963],
    [-0.809586, 1.221415, -1.318159], [-0.818497, 1.538740, -0.698302], [-0.620384, 0.651125, -1.724753],
    [-0.199623, -0.207029, -1.790060], [0.262207, -1.015047, -1.565397], [0.569588, -1.457872, -1.205778],
    [0.775436, -1.631193, -0.709498], [0.926247, -1.626902, -0.056322], [1.004608, -1.440451, 0.698980],
    [0.969055, -1.055468, 1.401785], [0.770882, -0.430838, 1.914274], [0.213943, 0.697428, 1.916502],
    [-0.132782, 1.158110, 1.424833], [-0.453232, 1.479525, 0.743986], [-0.691071, 1.617826, 0.011888],
];

const TMPL_IRON_RING_60_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2], [4, 6, 7], [4, 7, 5], [6, 8, 9], [6, 9, 7],
    [8, 10, 11], [8, 11, 9], [10, 12, 13], [10, 13, 11], [12, 14, 15], [12, 15, 13], [14, 16, 17], [14, 17, 15],
    [16, 18, 19], [16, 19, 17], [18, 20, 21], [18, 21, 19], [20, 22, 23], [20, 23, 21], [22, 24, 25], [22, 25, 23],
    [24, 26, 27], [24, 27, 25], [26, 28, 29], [26, 29, 27], [28, 0, 3], [28, 3, 29], [28, 26, 30], [28, 30, 31],
    [26, 24, 32], [26, 32, 30], [24, 22, 33], [24, 33, 32], [22, 20, 34], [22, 34, 33], [20, 18, 35], [20, 35, 34],
    [18, 16, 36], [18, 36, 35], [16, 14, 37], [16, 37, 36], [14, 12, 38], [14, 38, 37], [12, 10, 39], [12, 39, 38],
    [10, 8, 40], [10, 40, 39], [8, 41, 40], [8, 6, 41], [6, 4, 42], [6, 42, 41], [4, 1, 43], [4, 43, 42],
    [1, 0, 44], [1, 44, 43], [0, 28, 31], [0, 31, 44],
];

const TMPL_IRON_RING_54_VERTS: &[[f32; 3]] = &[
    [1.794281, 1.266983, 0.131666], [1.632069, 0.977531, 1.024046], [2.164185, 0.745300, 1.059892],
    [2.340557, 1.079849, 0.004816], [1.253147, 0.599251, 1.814829], [1.723972, 0.311043, 1.957277],
    [0.609047, 0.136345, 2.378347], [0.873734, -0.269402, 2.696989], [-0.717354, -0.562904, 2.434564],
    [-0.537827, -1.022034, 2.682817], [-1.478355, -0.812584, 1.820135], [-1.511166, -1.364677, 1.991140],
    [-1.947037, -0.858971, 0.975111], [-2.064949, -1.425499, 1.010004], [-2.168587, -0.758858, 0.048887],
    [-2.332371, -1.312126, -0.085074], [-2.171272, -0.570900, -0.770529], [-2.340561, -1.086189, -1.070704],
    [-1.955372, -0.311584, -1.411433], [-2.077366, -0.767418, -1.844019], [-1.411682, 0.075676, -1.873106],
    [-1.434418, -0.303856, -2.406275], [0.590508, 1.161362, -2.100115], [1.303009, 1.408516, -1.582339],
    [1.733971, 1.259987, -2.071059], [0.894005, 0.974167, -2.696989], [1.695431, 1.425499, -0.777720],
    [2.209801, 1.272575, -1.099924], [1.212814, 0.824265, -1.354121], [1.530029, 0.836494, -0.734263],
    [0.644539, 0.629105, -1.760718], [-1.451881, -0.582893, -1.241740], [-1.012302, -0.270889, -1.601359],
    [-1.623039, -0.790543, -0.745459], [-1.617168, -0.941299, -0.092284], [-1.429909, -1.017700, 0.663019],
    [-1.045319, -0.978127, 1.365823], [-0.422798, -0.773415, 1.878313], [0.699574, -0.204697, 1.880537],
    [1.156601, 0.146835, 1.388868], [1.474640, 0.470634, 0.708025], [1.610443, 0.709908, -0.024073],
];

const TMPL_IRON_RING_54_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2], [4, 6, 7], [4, 7, 5], [6, 8, 9], [6, 9, 7],
    [8, 10, 11], [8, 11, 9], [10, 12, 13], [10, 13, 11], [12, 14, 15], [12, 15, 13], [14, 16, 17], [14, 17, 15],
    [16, 18, 19], [16, 19, 17], [18, 20, 21], [18, 21, 19], [22, 23, 24], [22, 24, 25], [23, 26, 27], [23, 27, 24],
    [26, 0, 3], [26, 3, 27], [26, 23, 28], [26, 28, 29], [23, 22, 30], [23, 30, 28], [20, 18, 31], [20, 31, 32],
    [18, 16, 33], [18, 33, 31], [16, 14, 34], [16, 34, 33], [14, 12, 35], [14, 35, 34], [12, 10, 36], [12, 36, 35],
    [10, 8, 37], [10, 37, 36], [8, 38, 37], [8, 6, 38], [6, 4, 39], [6, 39, 38], [4, 1, 40], [4, 40, 39],
    [1, 0, 41], [1, 41, 40], [0, 26, 29], [0, 29, 41], [32, 21, 20], [22, 25, 30],
];

const TMPL_IRON_BRACKET_34A_VERTS: &[[f32; 3]] = &[
    [-0.370529, 0.632271, 1.443241], [-0.216644, 0.528202, 0.738605], [0.396667, -0.695778, 0.722420],
    [0.415627, -0.891033, 1.584751], [-0.783432, 0.242260, 0.359829], [-0.179138, -0.959240, 0.292782],
    [-0.700706, 0.240032, -0.370945], [-0.102722, -0.859821, -0.380150], [-0.232956, 0.443810, -0.690281],
    [0.324791, -0.641991, -0.607899], [-0.362511, 0.480659, -1.440647], [0.228981, -0.733276, -1.575390],
    [-0.053696, 0.784019, -1.726929], [0.650620, -0.617722, -1.859562], [-0.141205, 0.959240, 1.715675],
    [0.783432, -0.877720, 1.859562], [-0.044395, 0.764225, 0.581920], [-0.012161, 0.699303, -0.512520],
    [-0.689651, 0.395573, -0.211727], [-0.609055, 0.464592, 0.217685], [0.675514, -0.667297, 0.567806],
    [0.645576, -0.607605, -0.429135], [0.019699, -0.925697, -0.219925], [0.096344, -0.937943, 0.293728],
];

const TMPL_IRON_BRACKET_34A_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2], [4, 6, 7], [4, 7, 5], [6, 8, 9], [6, 9, 7],
    [8, 10, 11], [8, 11, 9], [10, 12, 13], [10, 13, 11], [14, 0, 3], [14, 3, 15], [16, 0, 14], [16, 1, 0],
    [10, 17, 12], [8, 17, 10], [8, 18, 17], [6, 18, 8], [4, 18, 6], [4, 19, 18], [1, 19, 4], [1, 16, 19],
    [20, 15, 3], [20, 3, 2], [11, 13, 21], [9, 11, 21], [9, 21, 22], [7, 9, 22], [5, 7, 22], [5, 22, 23],
    [2, 5, 23], [2, 23, 20],
];

const TMPL_IRON_BRACKET_34B_VERTS: &[[f32; 3]] = &[
    [-0.846985, 0.277485, 1.255762], [-0.682846, 0.031715, 0.551126], [0.685791, -0.001381, 0.534945],
    [0.867096, 0.125492, 1.397272], [-0.696472, -0.602974, 0.172350], [0.648090, -0.633476, 0.105307],
    [-0.655670, -0.530968, -0.558424], [0.596188, -0.519341, -0.567625], [-0.615997, -0.022316, -0.877756],
    [0.604561, -0.039589, -0.795378], [-0.709351, -0.009415, -1.253176], [0.640179, -0.299061, -1.387918],
    [-0.709351, -0.119392, -1.253176], [-0.832214, 0.405670, -1.539457], [0.736099, 0.127468, -1.672087],
    [-1.028015, 0.633472, 1.528200], [1.028015, 0.456501, 1.672087], [-0.810379, 0.294609, 0.394442],
    [-0.737930, 0.292580, -0.699999], [-0.787804, -0.448189, -0.399206], [-0.810913, -0.344627, 0.030207],
    [0.791557, 0.258186, 0.380327], [0.724796, 0.259773, -0.616613], [0.711823, -0.442177, -0.407400],
    [0.758617, -0.380241, 0.106249],
];

const TMPL_IRON_BRACKET_34B_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2], [4, 6, 7], [4, 7, 5], [6, 8, 9], [6, 9, 7],
    [8, 10, 11], [8, 11, 9], [12, 13, 14], [12, 14, 11], [15, 0, 3], [15, 3, 16], [17, 0, 15], [17, 1, 0],
    [12, 18, 13], [8, 18, 12], [8, 19, 18], [6, 19, 8], [4, 19, 6], [4, 20, 19], [1, 20, 4], [1, 17, 20],
    [21, 16, 3], [21, 3, 2], [11, 14, 22], [9, 11, 22], [9, 22, 23], [7, 9, 23], [5, 7, 23], [5, 23, 24],
    [2, 5, 24], [2, 24, 21],
];

// =============================================================================
// Comprehensive Unit & Live-Level Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn expand_template(
        tv: &[[f32; 3]],
        tt: &[[u16; 3]],
        xf: impl Fn(Vec3) -> Vec3,
        swap_12: bool,
    ) -> Vec<Vertex> {
        let ord = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };
        let mut out = Vec::with_capacity(tt.len() * 3);
        for tri in tt {
            for &c in &ord {
                let p = xf(Vec3::from(tv[tri[c] as usize]));
                out.push(Vertex {
                    position: p.into(),
                    color: [1.0; 4],
                    uv0: [0.0; 2],
                    uv1: [0.0; 2],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: [0.0, 0.0, 1.0],
                });
            }
        }
        out
    }

    fn audit_verts_mesh(label: &str, verts: &[Vertex]) -> (f64, usize) {
        assert_eq!(verts.len() % 3, 0, "{label}: non-tri count");
        let mut ctr = [0.0f64; 3];
        for v in verts {
            ctr[0] += v.position[0] as f64;
            ctr[1] += v.position[1] as f64;
            ctr[2] += v.position[2] as f64;
        }
        let inv = 1.0 / (verts.len().max(1) as f64);
        ctr[0] *= inv;
        ctr[1] *= inv;
        ctr[2] *= inv;

        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;
        for tri in verts.chunks_exact(3) {
            let p0 = Vec3::from(tri[0].position);
            let p1 = Vec3::from(tri[1].position);
            let p2 = Vec3::from(tri[2].position);
            let c0 = [p0.x as f64 - ctr[0], p0.y as f64 - ctr[1], p0.z as f64 - ctr[2]];
            let c1 = [p1.x as f64 - ctr[0], p1.y as f64 - ctr[1], p1.z as f64 - ctr[2]];
            let c2 = [p2.x as f64 - ctr[0], p2.y as f64 - ctr[1], p2.z as f64 - ctr[2]];
            vol6 += c0[0] * (c1[1] * c2[2] - c1[2] * c2[1])
                + c0[1] * (c1[2] * c2[0] - c1[0] * c2[2])
                + c0[2] * (c1[0] * c2[1] - c1[1] * c2[0]);
            let gn = (p1 - p0).cross(p2 - p0);
            let an = Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
            if gn.dot(an) <= 0.0 {
                flipped += 1;
            }
        }
        (vol6, flipped)
    }

    #[test]
    fn all_19_static_setpiece_objs_are_strictly_watertight_manifold_and_valid() {
        let m = parsed_meshes();
        let cases: &[(&str, KitMesh, usize, usize)] = &[
            ("tow_door_a", KitMesh::TowDoorA, 800, 1400),
            ("tow_door_b", KitMesh::TowDoorB, 800, 1400),
            ("tow_col_pillar", KitMesh::TowColPillar, 800, 1400),
            ("tow_col_beam", KitMesh::TowColBeam, 800, 1400),
            ("tow_hole_54", KitMesh::TowHole54, 96, 260),
            ("tow_hole_57", KitMesh::TowHole57, 96, 260),
            ("tow_hole_87", KitMesh::TowHole87, 96, 260),
            ("tow_hole_85", KitMesh::TowHole85, 96, 260),
            ("sk8_machine_body", KitMesh::Sk8MachineBody, 2000, 4200),
            ("sk8_machine_belt", KitMesh::Sk8MachineBelt, 600, 1400),
            ("kaar_arch72", KitMesh::KaarArch72, 350, 750),
            ("kaar_tri56", KitMesh::KaarTri56, 280, 650),
            ("kaar_single16", KitMesh::KaarSingle16, 60, 220),
            ("kaar_plate16", KitMesh::KaarPlate16, 40, 220),
            ("lan_turret", KitMesh::LanTurret, 1400, 2800),
            ("iron_ring60", KitMesh::IronRing60, 320, 800),
            ("iron_collar54", KitMesh::IronCollar54, 320, 850),
            ("iron_bracket34a", KitMesh::IronBracket34A, 140, 450),
            ("iron_bracket34b", KitMesh::IronBracket34B, 140, 450),
        ];

        for &(name, kind, lo_t, hi_t) in cases {
            let mesh = m.get(kind);
            let nt = mesh.tris.len();
            assert!((lo_t..=hi_t).contains(&nt), "{name}: tris {nt} outside [{lo_t}..={hi_t}]");

            for &n in &mesh.normals {
                assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{name}: bad normal {n:?}");
            }
            for &uv in &mesh.uvs {
                assert!(
                    uv[0].is_finite()
                        && uv[1].is_finite()
                        && (-1e-4..=1.0001).contains(&uv[0])
                        && (-1e-4..=1.0001).contains(&uv[1]),
                    "{name}: UV out of [0,1] bounds {uv:?}"
                );
            }

            let mut qmap: HashMap<[i64; 3], usize> = HashMap::new();
            let mut v_canon = Vec::with_capacity(mesh.positions.len());
            let mut ctr = [0.0f64; 3];
            for &p in &mesh.positions {
                assert!(p.is_finite(), "{name}: non-finite pos");
                ctr[0] += p.x as f64;
                ctr[1] += p.y as f64;
                ctr[2] += p.z as f64;
                let k = [
                    (p.x as f64 * 1e4).round() as i64,
                    (p.y as f64 * 1e4).round() as i64,
                    (p.z as f64 * 1e4).round() as i64,
                ];
                let nid = qmap.len();
                v_canon.push(*qmap.entry(k).or_insert(nid));
            }
            let inv = 1.0 / (mesh.positions.len() as f64);
            ctr[0] *= inv;
            ctr[1] *= inv;
            ctr[2] *= inv;

            let mut vol6_c = 0.0f64;
            let mut flipped = 0usize;
            let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
            for &tri in &mesh.tris {
                let p = [mesh.positions[tri[0].0], mesh.positions[tri[1].0], mesh.positions[tri[2].0]];
                let c0 = [p[0].x as f64 - ctr[0], p[0].y as f64 - ctr[1], p[0].z as f64 - ctr[2]];
                let c1 = [p[1].x as f64 - ctr[0], p[1].y as f64 - ctr[1], p[1].z as f64 - ctr[2]];
                let c2 = [p[2].x as f64 - ctr[0], p[2].y as f64 - ctr[1], p[2].z as f64 - ctr[2]];
                vol6_c += c0[0] * (c1[1] * c2[2] - c1[2] * c2[1])
                    + c0[1] * (c1[2] * c2[0] - c1[0] * c2[2])
                    + c0[2] * (c1[0] * c2[1] - c1[1] * c2[0]);
                let gn = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(gn.length_squared() > 1e-12, "{name}: degenerate tri");
                let avg_n = mesh.normals[tri[0].2] + mesh.normals[tri[1].2] + mesh.normals[tri[2].2];
                if gn.dot(avg_n) <= 0.0 {
                    flipped += 1;
                }
                let q = [v_canon[tri[0].0], v_canon[tri[1].0], v_canon[tri[2].0]];
                for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                    let ek = if a < b { (a, b) } else { (b, a) };
                    *edges.entry(ek).or_insert(0) += 1;
                }
            }
            let open_e = edges.values().filter(|&&c| c == 1).count();
            let nm_e = edges.values().filter(|&&c| c > 2).count();
            assert!(vol6_c > 0.0, "{name}: vol6_c={vol6_c}");
            assert_eq!(flipped, 0, "{name}: flipped={flipped}");
            assert_eq!(open_e, 0, "{name}: open_edges={open_e}");
            assert_eq!(nm_e, 0, "{name}: non_manifold_edges={nm_e}");
        }
    }

    #[test]
    fn all_6_static_pbr_atlases_match_channel_and_emissive_contracts() {
        prewarm();
        let atlases = baked_atlases();
        let cases: &[(&str, &BakedAtlasPair, u32, bool, bool)] = &[
            // (label, pair, expected_size, expect_emissive, expect_metallic)
            ("w5c2_tower_arch", &atlases.tower_arch, ATLAS_SIZE, false, true),
            ("w5c2_sk8_machine", &atlases.sk8_machine, ATLAS_SIZE, false, true),
            ("w5c2_sk8_belt", &atlases.sk8_belt, BELT_ATLAS_SIZE, false, true),
            ("w5c2_kaar_flyer", &atlases.kaar_flyer, ATLAS_SIZE, true, false),
            ("w5c2_lan_lancerayon", &atlases.lan_turret, ATLAS_SIZE, true, true),
            ("w5c2_forged_iron", &atlases.forged_iron, ATLAS_SIZE, false, true),
        ];

        for &(label, pair, sz, expect_em, expect_met) in cases {
            let alb = &pair.albedo_mips[0];
            let pbr = &pair.pbr_mips[0];
            assert_eq!(alb.len(), (sz * sz * 4) as usize, "{label} albedo byte len");
            assert_eq!(pbr.len(), (sz * sz * 4) as usize, "{label} pbr byte len");

            let max_a = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
            let em_px = alb.chunks_exact(4).filter(|px| px[3] > 20).count();
            if expect_em {
                assert!(
                    max_a >= 80 && em_px >= 5_000,
                    "{label}: expected glowing emissive pixels, got max_a={max_a} em_px={em_px}"
                );
            } else {
                assert_eq!(max_a, 0, "{label}: must be strictly non-emissive (albedo.a == 0), got {max_a}");
            }

            let (mut nx_lo, mut nx_hi) = (255u8, 0u8);
            let (mut ny_lo, mut ny_hi) = (255u8, 0u8);
            let (mut m_lo, mut m_hi) = (255u8, 0u8);
            let (mut r_lo, mut r_hi) = (255u8, 0u8);
            for px in pbr.chunks_exact(4) {
                nx_lo = nx_lo.min(px[0]);
                nx_hi = nx_hi.max(px[0]);
                ny_lo = ny_lo.min(px[1]);
                ny_hi = ny_hi.max(px[1]);
                m_lo = m_lo.min(px[2]);
                m_hi = m_hi.max(px[2]);
                r_lo = r_lo.min(px[3]);
                r_hi = r_hi.max(px[3]);
            }
            assert!(nx_hi - nx_lo >= 120, "{label}: flat normal X {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 120, "{label}: flat normal Y {ny_lo}..{ny_hi}");
            assert!(r_hi - r_lo >= 55, "{label}: flat roughness {r_lo}..{r_hi}");
            if expect_met {
                assert!(m_lo <= 15 && m_hi >= 210, "{label}: flat metallic {m_lo}..{m_hi}");
            } else {
                assert!(m_hi <= 12, "{label}: pure stone/bone should be non-metallic, got {m_lo}..{m_hi}");
            }
        }
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_flip_for_all_18_templates() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 0.87, -0.22, 0.14);
        let scale = Vec3::new(1.18, 0.89, 1.12);
        let mirror = Vec3::new(-1.06, 0.94, 1.08);
        let trans = Vec3::new(-24.5, 61.3, -17.8);

        for tmpl in KitTemplate::ALL {
            let fam = match tmpl {
                KitTemplate::TowDoorA | KitTemplate::TowDoorB => SetpieceFamily::TowDoorsFly,
                KitTemplate::TowColPillar | KitTemplate::TowColBeam => SetpieceFamily::TowCol1,
                KitTemplate::TowHole54
                | KitTemplate::TowHole57
                | KitTemplate::TowHole87
                | KitTemplate::TowHole85 => SetpieceFamily::TowHole,
                KitTemplate::Sk8Machine => SetpieceFamily::Sk8Machine,
                KitTemplate::KaarArch72
                | KitTemplate::KaarTri56
                | KitTemplate::KaarSingle16
                | KitTemplate::KaarPlate16 => SetpieceFamily::KaarFlyer,
                KitTemplate::LanTurret => SetpieceFamily::LanLancerayon,
                KitTemplate::IronRing60
                | KitTemplate::IronCollar54
                | KitTemplate::IronBracket34A
                | KitTemplate::IronBracket34B => SetpieceFamily::KnaarIron,
            };
            let (tv, tt) = tmpl.data();

            // 1. Positive-determinant transformed fit
            let dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let (mt, fit) = match_template(fam, &dst).expect("transformed fit");
            assert_eq!(mt, tmpl);
            assert!(fit.norm_rms < 1e-4, "{tmpl:?} rms={}", fit.norm_rms);
            let mut out = Vec::new();
            append_transformed_mesh(&mut out, mt.mesh(), &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("xform", &out);
            assert!(vol6 > 0.0 && flipped == 0, "{tmpl:?} xform vol6={vol6} flipped={flipped}");

            // 2. Mirrored (det < 0) with both direct and [0, 2, 1] corner swap
            for swap_12 in [false, true] {
                let dst_m = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mt_m, fit_m) = match_template(fam, &dst_m).expect("mirrored fit");
                assert_eq!(mt_m, tmpl);
                assert!(fit_m.det < 0.0, "{tmpl:?} expected det < 0");
                let mut out_m = Vec::new();
                append_transformed_mesh(&mut out_m, mt_m.mesh(), &fit_m, [1.0; 4]);
                let (vol6_m, flipped_m) = audit_verts_mesh("mirrored", &out_m);
                assert!(
                    vol6_m > 0.0 && flipped_m == 0,
                    "{tmpl:?} mir swap={swap_12} vol6={vol6_m} flipped={flipped_m}"
                );
            }
        }
    }

    #[test]
    fn live_campaign_levels_upgrade_all_7_action_setpiece_families_cleanly() {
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

        let is_w5c2_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| ALL_OWNED_ALBEDO_PATHS.contains(&t.path.as_str()))
            })
        };
        let reset_w5c2_upgrades = |scene: &mut LevelSceneData| {
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_w5c2_mat(scene, d.material) {
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_w5c2_mat(scene, mi)) {
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                let orig_is_w5c2 = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers
                        .first()
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| SetpieceFamily::from_texture_path(&t.path).is_some())
                });
                if orig_is_w5c2 && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
        };

        let load_and_run = |lvl_name: &str| -> (LevelSceneData, ActionSetpieceStats) {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            reset_w5c2_upgrades(&mut scene);
            let st = upgrade_action_setpieces_wave5_with_stats(&mut scene);
            let draws_after = scene.draws.len();
            upgrade_action_setpieces_wave5(&mut scene);
            let idem = upgrade_action_setpieces_wave5_with_stats(&mut scene);
            assert_eq!(idem.draws_upgraded, 0, "{lvl_name} idempotency failed");
            assert_eq!(scene.draws.len(), draws_after, "{lvl_name} draw count grew on 2nd pass");
            (scene, st)
        };

        // 1. Tower_30: 10 blast gates + 40 relief columns + 3 lintels + 2 tunnel collars
        {
            let (_s, st) = load_and_run("tower_30");
            assert_eq!(st.tow_doors_a, 5, "tower_30 door_a");
            assert_eq!(st.tow_doors_b, 5, "tower_30 door_b");
            assert_eq!(st.tow_col_pillars, 40, "tower_30 col pillars");
            assert_eq!(st.tow_col_beams, 3, "tower_30 col beams");
            assert_eq!(st.tow_holes_87, 2, "tower_30 87t tunnel collars");
        }
        // 2. Tower_10 & Tower_20: stepped octagonal masonry tunnel collars
        {
            let (_s, st10) = load_and_run("tower_10");
            assert_eq!(st10.tow_holes_54, 9, "tower_10 54t collars");
            assert_eq!(st10.tow_holes_57, 9, "tower_10 57t collars");
            assert_eq!(st10.tow_holes_85, 4, "tower_10 85t collars");
            assert_eq!(st10.tow_holes_87, 4, "tower_10 87t collars");

            let (_s, st20) = load_and_run("tower_20");
            assert_eq!(st20.tow_holes_87, 2, "tower_20 87t collars");
        }
        // 3. Sk8_20: all 4 colossal disco filmstrip machines + 4 scrolling belt companion draws!
        {
            let (scene, st) = load_and_run("sk8_20");
            assert_eq!(st.sk8_machines, 4, "sk8_20 all 4 machines");
            assert_eq!(st.sk8_belt_draws, 4, "sk8_20 all 4 scrolling belt companion draws");
            let belt_mat = scene.materials.iter().find(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == SK8_BELT_ALBEDO_TEX_PATH)
            }).expect("sk8 belt material registered");
            assert!(belt_mat.layers[0].wrap.repeat_v, "belt repeat_v must be enabled");
            assert!(
                (belt_mat.layers[0].scroll[1].abs() - 2.5).abs() < 1e-3,
                "belt scroll must be preserved (got {:?})",
                belt_mat.layers[0].scroll
            );
        }
        // 4. Knaar_20: 100% of all 19 fang/trap components across all 12 draws!
        {
            let (_s, st) = load_and_run("knaar_20");
            assert_eq!(st.kaar_arch72s, 4, "knaar_20 arch72");
            assert_eq!(st.kaar_tri56s, 7, "knaar_20 tri56");
            assert_eq!(st.kaar_single16s, 7, "knaar_20 single16");
            assert_eq!(st.kaar_plate16s, 1, "knaar_20 claw-print trap plate");
            assert_eq!(st.unmatched_ccs_preserved, 0, "knaar_20 100% matched");
        }
        // 5. moor_19: Hoodlum searchlight reflector turret
        {
            let (_s, st) = load_and_run("moor_19");
            assert_eq!(st.lan_turrets, 1, "moor_19 lan_lancerayon turret");
        }
        // 6. Knaar_60: 32 forged-iron arena rings/collars/brackets + 16 tiny 6t strips preserved
        {
            let (_s, st) = load_and_run("knaar_60");
            assert_eq!(st.iron_rings60, 12, "knaar_60 60t rings");
            assert_eq!(st.iron_collars54, 4, "knaar_60 54t collars");
            assert_eq!(st.iron_brackets34, 16, "knaar_60 34t brackets (12+4)");
            assert_eq!(st.hybrid_draws, 1, "knaar_60 node=48 hybrid draw");
            assert_eq!(st.unmatched_ccs_preserved, 16, "knaar_60 16x 6t strips preserved");
        }
    }
}
