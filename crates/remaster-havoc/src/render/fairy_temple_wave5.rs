//! High-fidelity Cycles-baked **Fairy Council & Longest Shortcut Magic Architecture Kit**
//! (`fairy_temple_wave5`): upgrades standardized static & animated SPO magical props across
//! `Intro_17`, `intro_20`, `flash_10`, `Flash_30`, and `menu_00` referencing:
//! - `concile/con_padvis.gf` — **Critical 2-Form Split** (8 draws across `Intro_17` + `intro_20`):
//!   - **Form 1** (`Intro_17`, 3× `87v/165t`): Full Fairy Council mushroom Vortex Screw matching
//!     `vortex_screw.rs` organic toadstool *Lamellen* underside gills + deeply-threaded carved
//!     purple-lavender Celtic spiral-slate auger stem + luminous rose-coral spotted mushroom cap!
//!   - **Form 2** (`intro_20`, 5× `42v/72t`): Deeply-threaded carved purple-slate helical auger
//!     screw stem ONLY (**STRICTLY NO MUSHROOM CAP** — sits directly beneath `con_jump.gf` +
//!     `con_jumpad.gf` stone rune plinths!).
//! - `concile/con_bouncer.gf` & `templeptz/ptz_woobler.gf` — **Unified 2-Tier Floating Magic
//!   Bounce-Ring Pads** (`intro_20` 16d + `flash_10` 5d = 21 draws, 16 pads, cross-level exact
//!   `1.5e-6` RMS):
//!   - `concile/con_bouncer.gf`: bioluminescent scalloped emerald-teal emitter base (`25v/36t`,
//!     opaque `PbrCharacter`) + translucent electric-cyan floating hover canopy (`37v/60t`,
//!     `Blend::Alpha` + `installed_albedo_mode` PBR so the emerald emitter shines through cleanly!).
//!   - `templeptz/ptz_woobler.gf`: glowing golden starburst base (`25v/36t`) & radiant
//!     magenta-violet cosmic bounce ring (`37v/60t`) preserving `additive = true` (`Blend::Additive`)!
//! - `concile/con_jump.gf` (`Intro_17` + `intro_20`): 5 repeating horizontal carved purple-lavender
//!   spiral-rune stone plinths (`13× 36t`, `4× 56t`, `2× 88t` giant `10.5m` screw-mounted platforms,
//!   `3× 72t`, `2× 30t`) + 3 vertical wall jump tablets (`3× 34t_a`, `1× 34t_b`, `2× 31t`), all
//!   UV-aligned into canonical hero frames so the recessed Celtic spiral trench sits 1:1 directly
//!   underneath `concile/con_jumpad.gf`'s glowing cyan rune overlay! Irregular wall slabs are
//!   preserved cleanly via hybrid companion draws!
//! - `concile/con_porte.gf` (`intro_20`, 12 monumental `13m` open pointed-arch doorways: `8× 98t_a`,
//!   `1× 98t_b`, `3× 97t`): open scalloped lavender-slate Fairy Council portal archway frames with
//!   raised Art-Nouveau antique-bronze filigree moldings, stepped jamb plinths, and subtle
//!   twinkling star-crystal inlays (`albedo.a > 0` on tiny star gems only!).
//! - `templeptz/ptz_pillar.gf` & `templeptz/ptzblue_pillar.gf` (`flash_10`, `Flash_30`, `menu_00`,
//!   34 Art-Nouveau crystal-orb arch pieces: `10× 128t` triple-orb crowns, `6× 80t` 90° corner
//!   spandrels, `13× 50t_a` circular oculus rings, `3× 50t_b` bronze-winged vaulted oculus
//!   tunnels, `2× 70t` menu hub pediments): beveled pale blue-slate masonry, proud antique
//!   olive-bronze scrollwork filigree, and domed glossy turquoise cabochon crystal orbs!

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

// --- Kit 1: Fairy Council Mushroom Vortex Screw & Helical Auger Stem (`con_padvis.gf`) ---
const PADVIS_MUSHROOM_OBJ: &str = include_str!("../../assets/w5b_padvis_mushroom.obj");
const PADVIS_STEM_OBJ: &str = include_str!("../../assets/w5b_padvis_stem.obj");
const PADVIS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_padvis_albedo.png");
const PADVIS_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_padvis_pbr.png");

// --- Kit 2: Unified 2-Tier Floating Magic Bounce-Ring Pads (`con_bouncer.gf` & `ptz_woobler.gf`) ---
const BOUNCER_BASE_OBJ: &str = include_str!("../../assets/w5b_bouncer_base.obj");
const BOUNCER_RING_OBJ: &str = include_str!("../../assets/w5b_bouncer_ring.obj");
const BOUNCER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_bouncer_albedo.png");
const BOUNCER_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_bouncer_pbr.png");
const BOUNCER_HOVER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_bouncer_hover_albedo.png");
const BOUNCER_HOVER_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_bouncer_hover_pbr.png");
const WOOBLER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_woobler_albedo.png");

// --- Kit 3: Carved Spiral-Rune Stone Plinths & Wall Jump Tablets (`con_jump.gf`) ---
const JUMP_PLINTH_SQ_OBJ: &str = include_str!("../../assets/w5b_jump_plinth_sq.obj");
const JUMP_TABLET_WALL_OBJ: &str = include_str!("../../assets/w5b_jump_tablet_wall.obj");
const CON_JUMP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_con_jump_albedo.png");
const CON_JUMP_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_con_jump_pbr.png");

// --- Kit 4: Monumental 13m Open Scallop Portal Doorways (`con_porte.gf`) ---
const CON_PORTE_OBJ: &str = include_str!("../../assets/w5b_con_porte.obj");
const CON_PORTE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_con_porte_albedo.png");
const CON_PORTE_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_con_porte_pbr.png");

// --- Kit 5: Longest Shortcut Art-Nouveau Crystal-Orb Arches (`ptz_pillar.gf` & `ptzblue_pillar.gf`) ---
const PILLAR_CROWN_OBJ: &str = include_str!("../../assets/w5b_pillar_crown.obj");
const PILLAR_CORNER_OBJ: &str = include_str!("../../assets/w5b_pillar_corner.obj");
const PILLAR_OCULUS_OBJ: &str = include_str!("../../assets/w5b_pillar_oculus.obj");
const PILLAR_TUNNEL_OBJ: &str = include_str!("../../assets/w5b_pillar_tunnel.obj");
const PILLAR_MENU_CROWN_OBJ: &str = include_str!("../../assets/w5b_pillar_menu_crown.obj");
const PTZ_PILLAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5b_ptz_pillar_albedo.png");
const PTZ_PILLAR_PBR_PNG: &[u8] = include_bytes!("../../assets/w5b_ptz_pillar_pbr.png");

const ATLAS_SIZE: u32 = 1024;

const PADVIS_ALBEDO_TEX_PATH: &str = "procedural/w5b_padvis_albedo.gf";
const PADVIS_PBR_TEX_PATH: &str = "procedural/w5b_padvis_pbr.gf";
const BOUNCER_ALBEDO_TEX_PATH: &str = "procedural/w5b_bouncer_albedo.gf";
const BOUNCER_PBR_TEX_PATH: &str = "procedural/w5b_bouncer_pbr.gf";
const BOUNCER_HOVER_ALBEDO_TEX_PATH: &str = "procedural/w5b_bouncer_hover_albedo.gf";
const BOUNCER_HOVER_PBR_TEX_PATH: &str = "procedural/w5b_bouncer_hover_pbr.gf";
const WOOBLER_ALBEDO_TEX_PATH: &str = "procedural/w5b_woobler_albedo.gf";
const CON_JUMP_ALBEDO_TEX_PATH: &str = "procedural/w5b_con_jump_albedo.gf";
const CON_JUMP_PBR_TEX_PATH: &str = "procedural/w5b_con_jump_pbr.gf";
const CON_PORTE_ALBEDO_TEX_PATH: &str = "procedural/w5b_con_porte_albedo.gf";
const CON_PORTE_PBR_TEX_PATH: &str = "procedural/w5b_con_porte_pbr.gf";
const PTZ_PILLAR_ALBEDO_TEX_PATH: &str = "procedural/w5b_ptz_pillar_albedo.gf";
const PTZ_PILLAR_PBR_TEX_PATH: &str = "procedural/w5b_ptz_pillar_pbr.gf";

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
/// All 20 canonical W5-B templates match across all 5 levels at `0.000000..0.0217` RMS.
const MAX_NORMALIZED_RMS: f64 = 0.045;
/// Minimum absolute affine linear determinant (`|det(A)|`) rejecting collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

/// Identifies `concile/con_padvis.gf` / `.tga`.
pub(crate) fn is_con_padvis_texture(path: &str) -> bool {
    matches_tail(path, "concile/con_padvis.gf") || matches_tail(path, "concile/con_padvis.tga")
}

/// Identifies `concile/con_bouncer.gf` / `.tga` (strictly excludes `con_bouncerad.gf`).
pub(crate) fn is_con_bouncer_texture(path: &str) -> bool {
    matches_tail(path, "concile/con_bouncer.gf") || matches_tail(path, "concile/con_bouncer.tga")
}

/// Identifies `templeptz/ptz_woobler.gf` / `.tga`.
pub(crate) fn is_ptz_woobler_texture(path: &str) -> bool {
    matches_tail(path, "templeptz/ptz_woobler.gf")
        || matches_tail(path, "templeptz/ptz_woobler.tga")
}

/// Identifies `concile/con_jump.gf` / `.tga` (strictly excludes `con_jumpad.gf` cyan rune overlay).
pub(crate) fn is_con_jump_texture(path: &str) -> bool {
    matches_tail(path, "concile/con_jump.gf") || matches_tail(path, "concile/con_jump.tga")
}

/// Identifies `concile/con_porte.gf` / `.tga` (strictly excludes `con_porte02.gf`).
pub(crate) fn is_con_porte_texture(path: &str) -> bool {
    matches_tail(path, "concile/con_porte.gf") || matches_tail(path, "concile/con_porte.tga")
}

/// Identifies `templeptz/ptz_pillar.gf` / `.tga` and `templeptz/ptzblue_pillar.gf` / `.tga`.
pub(crate) fn is_ptz_pillar_texture(path: &str) -> bool {
    matches_tail(path, "templeptz/ptz_pillar.gf")
        || matches_tail(path, "templeptz/ptz_pillar.tga")
        || matches_tail(path, "templeptz/ptzblue_pillar.gf")
        || matches_tail(path, "templeptz/ptzblue_pillar.tga")
}

#[inline]
fn is_w5b_procedural_albedo_path(path: &str) -> bool {
    matches!(
        path,
        PADVIS_ALBEDO_TEX_PATH
            | BOUNCER_ALBEDO_TEX_PATH
            | BOUNCER_HOVER_ALBEDO_TEX_PATH
            | WOOBLER_ALBEDO_TEX_PATH
            | CON_JUMP_ALBEDO_TEX_PATH
            | CON_PORTE_ALBEDO_TEX_PATH
            | PTZ_PILLAR_ALBEDO_TEX_PATH
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropFamily {
    Padvis,
    Bouncer,
    Woobler,
    Jump,
    Porte,
    Pillar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMesh {
    PadvisMushroom,
    PadvisStem,
    BouncerBase,
    BouncerRing,
    JumpPlinthSq,
    JumpTabletWall,
    ConPorte,
    PillarCrown,
    PillarCorner,
    PillarOculus,
    PillarTunnel,
    PillarMenuCrown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMaterial {
    Padvis,
    BouncerBase,
    BouncerHover,
    Woobler,
    ConJump,
    ConPorte,
    PtzPillar,
}

impl KitMaterial {
    #[inline]
    fn primary_tex_path(self) -> &'static str {
        match self {
            Self::Padvis => PADVIS_ALBEDO_TEX_PATH,
            Self::BouncerBase => BOUNCER_ALBEDO_TEX_PATH,
            Self::BouncerHover => BOUNCER_HOVER_ALBEDO_TEX_PATH,
            Self::Woobler => WOOBLER_ALBEDO_TEX_PATH,
            Self::ConJump => CON_JUMP_ALBEDO_TEX_PATH,
            Self::ConPorte => CON_PORTE_ALBEDO_TEX_PATH,
            Self::PtzPillar => PTZ_PILLAR_ALBEDO_TEX_PATH,
        }
    }

    #[inline]
    fn vertex_wind(self) -> [f32; 4] {
        // In `level.wgsl::vs_main`, `!receives_shadow` routes `v.wind.xy` to `out.extra.xy`,
        // and `shade_pbr_character` (`installed_albedo_mode`) reads `in.extra.x` as wetness (0.0)
        // and `in.extra.y` as `vert_detail` (1.0 = full normal/roughness detail!).
        if self == Self::BouncerHover {
            [0.0, 1.0, 0.0, 0.0]
        } else {
            [0.0; 4]
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitTemplate {
    PadvisMushroom,
    PadvisStem,
    BouncerBase,
    BouncerRing,
    Jump25v36t,
    Jump33v56t,
    Jump49v88t,
    Jump41v72t,
    Jump22v30t,
    Jump19v34tA,
    Jump19v34tB,
    Jump19v31t,
    Porte98tA,
    Porte98tB,
    Porte97t,
    Pillar128t,
    Pillar80t,
    Pillar50tA,
    Pillar50tB,
    Pillar70tMenu,
}

impl KitTemplate {
    #[cfg(test)]
    const ALL: [KitTemplate; 20] = [
        Self::PadvisMushroom,
        Self::PadvisStem,
        Self::BouncerBase,
        Self::BouncerRing,
        Self::Jump25v36t,
        Self::Jump33v56t,
        Self::Jump49v88t,
        Self::Jump41v72t,
        Self::Jump22v30t,
        Self::Jump19v34tA,
        Self::Jump19v34tB,
        Self::Jump19v31t,
        Self::Porte98tA,
        Self::Porte98tB,
        Self::Porte97t,
        Self::Pillar128t,
        Self::Pillar80t,
        Self::Pillar50tA,
        Self::Pillar50tB,
        Self::Pillar70tMenu,
    ];

    fn mesh(self) -> KitMesh {
        match self {
            Self::PadvisMushroom => KitMesh::PadvisMushroom,
            Self::PadvisStem => KitMesh::PadvisStem,
            Self::BouncerBase => KitMesh::BouncerBase,
            Self::BouncerRing => KitMesh::BouncerRing,
            Self::Jump25v36t
            | Self::Jump33v56t
            | Self::Jump49v88t
            | Self::Jump41v72t
            | Self::Jump22v30t => KitMesh::JumpPlinthSq,
            Self::Jump19v34tA | Self::Jump19v34tB | Self::Jump19v31t => KitMesh::JumpTabletWall,
            Self::Porte98tA | Self::Porte98tB | Self::Porte97t => KitMesh::ConPorte,
            Self::Pillar128t => KitMesh::PillarCrown,
            Self::Pillar80t => KitMesh::PillarCorner,
            Self::Pillar50tA => KitMesh::PillarOculus,
            Self::Pillar50tB => KitMesh::PillarTunnel,
            Self::Pillar70tMenu => KitMesh::PillarMenuCrown,
        }
    }

    fn material_for(self, family: PropFamily) -> KitMaterial {
        match family {
            PropFamily::Padvis => KitMaterial::Padvis,
            PropFamily::Bouncer => {
                if self == Self::BouncerRing {
                    KitMaterial::BouncerHover
                } else {
                    KitMaterial::BouncerBase
                }
            }
            PropFamily::Woobler => KitMaterial::Woobler,
            PropFamily::Jump => KitMaterial::ConJump,
            PropFamily::Porte => KitMaterial::ConPorte,
            PropFamily::Pillar => KitMaterial::PtzPillar,
        }
    }

    fn data(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::PadvisMushroom => (TMPL_PADVIS_MUSHROOM_VERTS, TMPL_PADVIS_MUSHROOM_TRIS),
            Self::PadvisStem => (TMPL_PADVIS_STEM_VERTS, TMPL_PADVIS_STEM_TRIS),
            Self::BouncerBase => (TMPL_BOUNCER_BASE_VERTS, TMPL_BOUNCER_BASE_TRIS),
            Self::BouncerRing => (TMPL_BOUNCER_RING_VERTS, TMPL_BOUNCER_RING_TRIS),
            Self::Jump25v36t => (TMPL_JUMP_25V_36T_VERTS, TMPL_JUMP_25V_36T_TRIS),
            Self::Jump33v56t => (TMPL_JUMP_33V_56T_VERTS, TMPL_JUMP_33V_56T_TRIS),
            Self::Jump49v88t => (TMPL_JUMP_49V_88T_VERTS, TMPL_JUMP_49V_88T_TRIS),
            Self::Jump41v72t => (TMPL_JUMP_41V_72T_VERTS, TMPL_JUMP_41V_72T_TRIS),
            Self::Jump22v30t => (TMPL_JUMP_22V_30T_VERTS, TMPL_JUMP_22V_30T_TRIS),
            Self::Jump19v34tA => (TMPL_JUMP_19V_34T_A_VERTS, TMPL_JUMP_19V_34T_A_TRIS),
            Self::Jump19v34tB => (TMPL_JUMP_19V_34T_B_VERTS, TMPL_JUMP_19V_34T_B_TRIS),
            Self::Jump19v31t => (TMPL_JUMP_19V_31T_VERTS, TMPL_JUMP_19V_31T_TRIS),
            Self::Porte98tA => (TMPL_PORTE_98T_A_VERTS, TMPL_PORTE_98T_A_TRIS),
            Self::Porte98tB => (TMPL_PORTE_98T_B_VERTS, TMPL_PORTE_98T_B_TRIS),
            Self::Porte97t => (TMPL_PORTE_97T_VERTS, TMPL_PORTE_97T_TRIS),
            Self::Pillar128t => (TMPL_PILLAR_128T_VERTS, TMPL_PILLAR_128T_TRIS),
            Self::Pillar80t => (TMPL_PILLAR_80T_VERTS, TMPL_PILLAR_80T_TRIS),
            Self::Pillar50tA => (TMPL_PILLAR_50T_A_VERTS, TMPL_PILLAR_50T_A_TRIS),
            Self::Pillar50tB => (TMPL_PILLAR_50T_B_VERTS, TMPL_PILLAR_50T_B_TRIS),
            Self::Pillar70tMenu => (TMPL_PILLAR_70T_MENU_VERTS, TMPL_PILLAR_70T_MENU_TRIS),
        }
    }

    fn candidates(family: PropFamily, n_tris: usize) -> &'static [Self] {
        match (family, n_tris) {
            (PropFamily::Padvis, 165) => &[Self::PadvisMushroom],
            (PropFamily::Padvis, 72) => &[Self::PadvisStem],
            (PropFamily::Bouncer | PropFamily::Woobler, 36) => &[Self::BouncerBase],
            (PropFamily::Bouncer | PropFamily::Woobler, 60) => &[Self::BouncerRing],
            (PropFamily::Jump, 36) => &[Self::Jump25v36t],
            (PropFamily::Jump, 56) => &[Self::Jump33v56t],
            (PropFamily::Jump, 88) => &[Self::Jump49v88t],
            (PropFamily::Jump, 72) => &[Self::Jump41v72t],
            (PropFamily::Jump, 30) => &[Self::Jump22v30t],
            (PropFamily::Jump, 34) => &[Self::Jump19v34tA, Self::Jump19v34tB],
            (PropFamily::Jump, 31) => &[Self::Jump19v31t],
            (PropFamily::Porte, 98) => &[Self::Porte98tA, Self::Porte98tB],
            (PropFamily::Porte, 97) => &[Self::Porte97t],
            (PropFamily::Pillar, 128) => &[Self::Pillar128t],
            (PropFamily::Pillar, 80) => &[Self::Pillar80t],
            (PropFamily::Pillar, 50) => &[Self::Pillar50tA, Self::Pillar50tB],
            (PropFamily::Pillar, 70) => &[Self::Pillar70tMenu],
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

struct ParsedFairyMeshes {
    padvis_mushroom: ParsedBakedObj,
    padvis_stem: ParsedBakedObj,
    bouncer_base: ParsedBakedObj,
    bouncer_ring: ParsedBakedObj,
    jump_plinth_sq: ParsedBakedObj,
    jump_tablet_wall: ParsedBakedObj,
    con_porte: ParsedBakedObj,
    pillar_crown: ParsedBakedObj,
    pillar_corner: ParsedBakedObj,
    pillar_oculus: ParsedBakedObj,
    pillar_tunnel: ParsedBakedObj,
    pillar_menu_crown: ParsedBakedObj,
}

impl ParsedFairyMeshes {
    fn get(&self, mesh: KitMesh) -> &ParsedBakedObj {
        match mesh {
            KitMesh::PadvisMushroom => &self.padvis_mushroom,
            KitMesh::PadvisStem => &self.padvis_stem,
            KitMesh::BouncerBase => &self.bouncer_base,
            KitMesh::BouncerRing => &self.bouncer_ring,
            KitMesh::JumpPlinthSq => &self.jump_plinth_sq,
            KitMesh::JumpTabletWall => &self.jump_tablet_wall,
            KitMesh::ConPorte => &self.con_porte,
            KitMesh::PillarCrown => &self.pillar_crown,
            KitMesh::PillarCorner => &self.pillar_corner,
            KitMesh::PillarOculus => &self.pillar_oculus,
            KitMesh::PillarTunnel => &self.pillar_tunnel,
            KitMesh::PillarMenuCrown => &self.pillar_menu_crown,
        }
    }
}

fn parsed_meshes() -> &'static ParsedFairyMeshes {
    static CACHE: OnceLock<ParsedFairyMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedFairyMeshes {
        padvis_mushroom: parse_obj(PADVIS_MUSHROOM_OBJ),
        padvis_stem: parse_obj(PADVIS_STEM_OBJ),
        bouncer_base: parse_obj(BOUNCER_BASE_OBJ),
        bouncer_ring: parse_obj(BOUNCER_RING_OBJ),
        jump_plinth_sq: parse_obj(JUMP_PLINTH_SQ_OBJ),
        jump_tablet_wall: parse_obj(JUMP_TABLET_WALL_OBJ),
        con_porte: parse_obj(CON_PORTE_OBJ),
        pillar_crown: parse_obj(PILLAR_CROWN_OBJ),
        pillar_corner: parse_obj(PILLAR_CORNER_OBJ),
        pillar_oculus: parse_obj(PILLAR_OCULUS_OBJ),
        pillar_tunnel: parse_obj(PILLAR_TUNNEL_OBJ),
        pillar_menu_crown: parse_obj(PILLAR_MENU_CROWN_OBJ),
    })
}

struct BakedAtlases {
    padvis_albedo_mips: Vec<Vec<u8>>,
    padvis_pbr_mips: Vec<Vec<u8>>,
    bouncer_albedo_mips: Vec<Vec<u8>>,
    bouncer_pbr_mips: Vec<Vec<u8>>,
    bouncer_hover_albedo_mips: Vec<Vec<u8>>,
    bouncer_hover_pbr_mips: Vec<Vec<u8>>,
    woobler_albedo_mips: Vec<Vec<u8>>,
    con_jump_albedo_mips: Vec<Vec<u8>>,
    con_jump_pbr_mips: Vec<Vec<u8>>,
    con_porte_albedo_mips: Vec<Vec<u8>>,
    con_porte_pbr_mips: Vec<Vec<u8>>,
    ptz_pillar_albedo_mips: Vec<Vec<u8>>,
    ptz_pillar_pbr_mips: Vec<Vec<u8>>,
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
        padvis_albedo_mips: decode_mips(PADVIS_ALBEDO_PNG, "w5b_padvis_albedo"),
        padvis_pbr_mips: decode_mips(PADVIS_PBR_PNG, "w5b_padvis_pbr"),
        bouncer_albedo_mips: decode_mips(BOUNCER_ALBEDO_PNG, "w5b_bouncer_albedo"),
        bouncer_pbr_mips: decode_mips(BOUNCER_PBR_PNG, "w5b_bouncer_pbr"),
        bouncer_hover_albedo_mips: decode_mips(BOUNCER_HOVER_ALBEDO_PNG, "w5b_bouncer_hover_albedo"),
        bouncer_hover_pbr_mips: decode_mips(BOUNCER_HOVER_PBR_PNG, "w5b_bouncer_hover_pbr"),
        woobler_albedo_mips: decode_mips(WOOBLER_ALBEDO_PNG, "w5b_woobler_albedo"),
        con_jump_albedo_mips: decode_mips(CON_JUMP_ALBEDO_PNG, "w5b_con_jump_albedo"),
        con_jump_pbr_mips: decode_mips(CON_JUMP_PBR_PNG, "w5b_con_jump_pbr"),
        con_porte_albedo_mips: decode_mips(CON_PORTE_ALBEDO_PNG, "w5b_con_porte_albedo"),
        con_porte_pbr_mips: decode_mips(CON_PORTE_PBR_PNG, "w5b_con_porte_pbr"),
        ptz_pillar_albedo_mips: decode_mips(PTZ_PILLAR_ALBEDO_PNG, "w5b_ptz_pillar_albedo"),
        ptz_pillar_pbr_mips: decode_mips(PTZ_PILLAR_PBR_PNG, "w5b_ptz_pillar_pbr"),
    })
}

/// Pre-parses all 12 Fairy Council & Longest Shortcut OBJs and decodes all 13 1024×1024
/// Cycles-baked PBR & additive atlases off the render thread for hitch-free level loads.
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
    let n = dst_verts.len();
    if n != tmpl_tris.len() * 3 || n < 12 {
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

fn match_template(family: PropFamily, dst_verts: &[Vertex]) -> Option<(KitTemplate, AffineFit)> {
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

/// Splits an unindexed triangle soup `verts` into position-welded connected components
/// (preserving ascending original triangle order inside each component!).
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
        ((sum[0] * inv) as f32).clamp(0.74, 1.24),
        ((sum[1] * inv) as f32).clamp(0.74, 1.24),
        ((sum[2] * inv) as f32).clamp(0.74, 1.24),
        1.0,
    ]
}

fn append_transformed_mesh(
    out: &mut Vec<Vertex>,
    mesh_kind: KitMesh,
    fit: &AffineFit,
    color: [f32; 4],
    wind: [f32; 4],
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
                wind,
                normal: wn.into(),
            });
        }
    }
}

fn get_or_register_tex_slot(
    scene: &mut LevelSceneData,
    path: &str,
    mips: &[Vec<u8>],
    alpha: AlphaUse,
    transparent: bool,
    light: bool,
) -> usize {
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
            alpha,
            max_alpha: 255,
        },
        transparent,
        light,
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

    let mat = match kind {
        KitMaterial::Woobler => {
            // `templeptz/ptz_woobler.gf`: preserves authentic `additive = true` (`Blend::Additive`)
            // so `flash_10`'s golden starburst base & magenta-violet cosmic ring glow cleanly!
            let tex0 = get_or_register_tex_slot(
                scene,
                WOOBLER_ALBEDO_TEX_PATH,
                &atlases.woobler_albedo_mips,
                AlphaUse::Blend,
                true,
                true,
            );
            MaterialData {
                layers: vec![LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false }],
                layer0_op: 1,
                operation: 0,
                additive: true,
                weighted: false,
                cull: true,
                animation: Vec::new(),
                skin_textures: Vec::new(),
                skin_layer1: Vec::new(),
                modern: None,
                receives_shadow: false,
                source: None,
                sector_fog,
                glitch_wall: false,
            }
        }
        KitMaterial::BouncerHover => {
            // `concile/con_bouncer.gf` upper floating canopy (`37v/60t`): premultiplied `Blend::Alpha`
            // translucent cyan membrane (`installed_albedo_mode`, `emissive_boost: 0.0`,
            // `receives_shadow: false` so `wind.y = 1.0` supplies full `vert_detail`!) letting the
            // bioluminescent emerald emitter underneath shine cleanly through!
            let tex0 = get_or_register_tex_slot(
                scene,
                BOUNCER_HOVER_ALBEDO_TEX_PATH,
                &atlases.bouncer_hover_albedo_mips,
                AlphaUse::Blend,
                true,
                false,
            );
            let tex1 = get_or_register_tex_slot(
                scene,
                BOUNCER_HOVER_PBR_TEX_PATH,
                &atlases.bouncer_hover_pbr_mips,
                AlphaUse::None,
                false,
                false,
            );
            MaterialData {
                layers: vec![
                    LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
                    LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
                ],
                layer0_op: 3,
                operation: 0,
                additive: false,
                weighted: false,
                cull: true,
                animation: Vec::new(),
                skin_textures: Vec::new(),
                skin_layer1: Vec::new(),
                modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
                    emissive_boost: 0.0,
                    normal_strength: 1.25,
                })),
                receives_shadow: false,
                source: None,
                sector_fog,
                glitch_wall: false,
            }
        }
        opaque_kind => {
            let (pbr_path, alb_mips, pbr_mips, emissive_boost, normal_strength) = match opaque_kind {
                KitMaterial::Padvis => (
                    PADVIS_PBR_TEX_PATH,
                    &atlases.padvis_albedo_mips,
                    &atlases.padvis_pbr_mips,
                    1.15,
                    1.25,
                ),
                KitMaterial::BouncerBase => (
                    BOUNCER_PBR_TEX_PATH,
                    &atlases.bouncer_albedo_mips,
                    &atlases.bouncer_pbr_mips,
                    1.20,
                    1.20,
                ),
                KitMaterial::ConJump => (
                    CON_JUMP_PBR_TEX_PATH,
                    &atlases.con_jump_albedo_mips,
                    &atlases.con_jump_pbr_mips,
                    0.65,
                    1.28,
                ),
                KitMaterial::ConPorte => (
                    CON_PORTE_PBR_TEX_PATH,
                    &atlases.con_porte_albedo_mips,
                    &atlases.con_porte_pbr_mips,
                    1.35,
                    1.28,
                ),
                KitMaterial::PtzPillar => (
                    PTZ_PILLAR_PBR_TEX_PATH,
                    &atlases.ptz_pillar_albedo_mips,
                    &atlases.ptz_pillar_pbr_mips,
                    1.25,
                    1.28,
                ),
                KitMaterial::Woobler | KitMaterial::BouncerHover => unreachable!(),
            };
            let tex0 = get_or_register_tex_slot(
                scene,
                alb_path,
                alb_mips,
                AlphaUse::None,
                false,
                false,
            );
            let tex1 = get_or_register_tex_slot(
                scene,
                pbr_path,
                pbr_mips,
                AlphaUse::None,
                false,
                false,
            );
            MaterialData {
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
            }
        }
    };

    let mat_slot = scene.materials.len();
    scene.materials.push(mat);
    mat_slot
}

/// Summary statistics for Wave 5 Track W5-B Fairy Council & Longest Shortcut architecture upgrades.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FairyTempleUpgradeStats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub padvis_mushrooms: usize,
    pub padvis_stems: usize,
    pub bouncer_bases: usize,
    pub bouncer_rings: usize,
    pub woobler_bases: usize,
    pub woobler_rings: usize,
    pub jump_plinths: usize,
    pub jump_wall_tablets: usize,
    pub porte_doorways: usize,
    pub pillar_crowns: usize,
    pub pillar_corners: usize,
    pub pillar_oculi: usize,
    pub pillar_tunnels: usize,
    pub pillar_menu_crowns: usize,
    pub unmatched_ccs_preserved: usize,
}

fn record_match(stats: &mut FairyTempleUpgradeStats, family: PropFamily, tmpl: KitTemplate) {
    match (family, tmpl) {
        (PropFamily::Padvis, KitTemplate::PadvisMushroom) => stats.padvis_mushrooms += 1,
        (PropFamily::Padvis, KitTemplate::PadvisStem) => stats.padvis_stems += 1,
        (PropFamily::Bouncer, KitTemplate::BouncerBase) => stats.bouncer_bases += 1,
        (PropFamily::Bouncer, KitTemplate::BouncerRing) => stats.bouncer_rings += 1,
        (PropFamily::Woobler, KitTemplate::BouncerBase) => stats.woobler_bases += 1,
        (PropFamily::Woobler, KitTemplate::BouncerRing) => stats.woobler_rings += 1,
        (
            PropFamily::Jump,
            KitTemplate::Jump25v36t
            | KitTemplate::Jump33v56t
            | KitTemplate::Jump49v88t
            | KitTemplate::Jump41v72t
            | KitTemplate::Jump22v30t,
        ) => stats.jump_plinths += 1,
        (
            PropFamily::Jump,
            KitTemplate::Jump19v34tA | KitTemplate::Jump19v34tB | KitTemplate::Jump19v31t,
        ) => stats.jump_wall_tablets += 1,
        (
            PropFamily::Porte,
            KitTemplate::Porte98tA | KitTemplate::Porte98tB | KitTemplate::Porte97t,
        ) => stats.porte_doorways += 1,
        (PropFamily::Pillar, KitTemplate::Pillar128t) => stats.pillar_crowns += 1,
        (PropFamily::Pillar, KitTemplate::Pillar80t) => stats.pillar_corners += 1,
        (PropFamily::Pillar, KitTemplate::Pillar50tA) => stats.pillar_oculi += 1,
        (PropFamily::Pillar, KitTemplate::Pillar50tB) => stats.pillar_tunnels += 1,
        (PropFamily::Pillar, KitTemplate::Pillar70tMenu) => stats.pillar_menu_crowns += 1,
        _ => {}
    }
}

fn push_grouped_verts(
    groups: &mut Vec<(KitMaterial, Vec<Vertex>)>,
    mat_kind: KitMaterial,
    mesh_kind: KitMesh,
    fit: &AffineFit,
    color: [f32; 4],
) {
    let wind = mat_kind.vertex_wind();
    if let Some((_, buf)) = groups.iter_mut().find(|(k, _)| *k == mat_kind) {
        append_transformed_mesh(buf, mesh_kind, fit, color, wind);
    } else {
        let mut buf = Vec::new();
        append_transformed_mesh(&mut buf, mesh_kind, fit, color, wind);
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

/// Upgrades all Fairy Council & Longest Shortcut magic architecture draws (`con_padvis.gf`,
/// `con_bouncer.gf`, `ptz_woobler.gf`, `con_jump.gf`, `con_porte.gf`, `ptz_pillar.gf`, and
/// `ptzblue_pillar.gf`) inside `scene` with Cycles-baked 3D PBR & translucent/additive magic kits!
pub(crate) fn upgrade_fairy_temple_wave5(scene: &mut LevelSceneData) {
    let _ = upgrade_fairy_temple_wave5_with_stats(scene);
}

pub(crate) fn upgrade_fairy_temple_wave5_with_stats(
    scene: &mut LevelSceneData,
) -> FairyTempleUpgradeStats {
    let mut stats = FairyTempleUpgradeStats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard: if this pass already emitted any W5-B draw (in-place or
    // hybrid companion), calling it a second time is a clean 0-op.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_w5b_procedural_albedo_path(&t.path))
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<(usize, PropFamily)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Note: `static_geo::refine_static_geometry` runs before us and may populate
        // `d.modern_vertices` (with `modern_material: None`), so we gate on
        // `d.modern_material.is_some()`, NOT `d.modern_vertices.is_some()`!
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
        let family = mat.layers.first().and_then(|l| scene.textures.get(l.texture)).and_then(|t| {
            if is_con_padvis_texture(&t.path) {
                Some(PropFamily::Padvis)
            } else if is_con_bouncer_texture(&t.path) {
                Some(PropFamily::Bouncer)
            } else if is_ptz_woobler_texture(&t.path) {
                Some(PropFamily::Woobler)
            } else if is_con_jump_texture(&t.path) {
                Some(PropFamily::Jump)
            } else if is_con_porte_texture(&t.path) {
                Some(PropFamily::Porte)
            } else if is_ptz_pillar_texture(&t.path) {
                Some(PropFamily::Pillar)
            } else {
                None
            }
        });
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

        let mut matched_groups: Vec<(KitMaterial, Vec<Vertex>)> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();

        // 1. Whole-draw fast path (handles all single-prop draws: `con_padvis` 165t/72t,
        //    single `con_bouncer` / `ptz_woobler` SPO hover rings, single `con_jump` plinths/tablets,
        //    single `con_porte` doorways, single `ptz_pillar` pieces).
        if let Some((tmpl, fit)) = match_template(family, &scene.vertices[start..end]) {
            let color = component_vertex_color(&scene.vertices[start..end]);
            let mat_kind = tmpl.material_for(family);
            push_grouped_verts(&mut matched_groups, mat_kind, tmpl.mesh(), &fit, color);
            record_match(&mut stats, family, tmpl);
        } else {
            // 2. Per-connected-component decomposition (multi-pad rows, multi-doorway halls,
            //    mixed `con_jump` platform+wall chunks, multi-arch `ptz_pillar` halls).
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
                    let mat_kind = tmpl.material_for(family);
                    push_grouped_verts(&mut matched_groups, mat_kind, tmpl.mesh(), &fit, color);
                    record_match(&mut stats, family, tmpl);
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
            // Hybrid draw: keep unmatched CCs on the original draw (preserving original Ubisoft
            // material untouched!), and emit each matched material group on a companion
            // `vertices: 0..0` draw so Classic (`F1`) / Original Models (`M`) toggle atomically!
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
// Canonical 2003 Vertex & Triangle Templates (UV-Aligned Directly From .lvl Files)
// =============================================================================
// Auto-generated canonical UV-aligned 2003 vertex & triangle templates for Wave 5 Track W5-B.

const TMPL_PADVIS_MUSHROOM_VERTS: &[[f32; 3]] = &[
    [-0.259943, -0.094436, 0.738551], [-0.036307, 0.383532, 1.242827], [-0.082146, 0.319533, 0.344794],
    [-0.205260, -0.142894, -0.159481], [0.490239, 0.208882, 1.747100], [0.419033, 0.247586, 0.849070],
    [0.164529, -0.356250, 0.234276], [0.371865, -0.358884, 2.251376], [0.404452, -0.284472, 1.353345],
    [-0.165824, -0.208682, 2.895015], [-0.152414, -0.331660, 1.857621], [-0.247494, 0.242239, 2.975838],
    [-0.267825, 0.243668, 2.361896], [-0.980172, 1.653438, 3.277063], [0.193304, 0.374066, 2.970491],
    [0.315072, -0.110626, -2.254274], [-0.020129, -0.255977, -1.749999], [0.035690, -0.236601, -2.648030],
    [0.301868, -0.059756, -3.152305], [-0.218127, 0.083271, -1.245724], [-0.188661, 0.026730, -2.143755],
    [-0.091183, 0.154155, -3.262825], [0.216489, 0.212375, -2.758549], [0.209068, 0.199341, -3.159539],
    [0.137727, 0.326114, -0.774275], [0.063215, 0.298680, -1.639480], [0.454639, 0.014403, -0.270000],
    [0.381674, 0.063477, -1.135205], [0.168853, -0.303400, -0.630930], [1.487065, -0.400376, 3.046108],
    [1.346497, -2.003342, 3.046108], [0.840046, 0.204340, 2.970491], [0.337825, -2.721579, 3.046108],
    [-1.270289, -2.547325, 3.046108], [-2.500047, -1.125679, 3.046108], [-1.175264, 0.454878, 3.277063],
    [-2.658157, 0.013021, 3.046108], [-2.169664, 1.748088, 3.046108], [-1.509176, 2.228173, 3.046108],
    [-1.097410, 2.393769, 3.046108], [-0.170379, 2.736939, 3.046108], [1.559966, 2.652867, 3.046108],
    [2.647449, 1.314308, 3.046108], [2.321744, -0.645818, 3.046108], [2.319631, -1.036556, 3.046108],
    [2.412318, -1.618705, 3.046108], [-2.224997, 1.081298, 3.046108], [-2.212075, 0.873037, 3.046107],
    [0.449036, 0.797949, 0.344794], [-0.595638, 0.407567, -0.159482], [0.985810, -0.250980, 0.849070],
    [-0.047702, -0.937772, 1.353344], [-0.888155, 0.060025, 1.857620], [0.049848, 1.055231, 2.361894],
    [-0.070334, -0.135940, -3.767101], [-0.447726, -0.237247, -2.648031], [0.250522, -0.503640, -3.152306],
    [-0.249706, 0.544269, -2.143756], [0.607267, 0.427895, -1.639480], [0.586386, -0.498525, -1.135206],
    [-0.400899, -0.589662, -0.630930], [1.111323, -1.563191, 3.664600], [1.536904, -0.420219, 3.664600],
    [0.049489, 0.068056, 3.767101], [-1.003875, 1.694813, 3.664600], [-2.228823, 1.792285, 3.250710],
    [-1.204782, 0.460526, 3.664600], [-2.251956, 0.880491, 3.250710], [-2.731878, 0.005499, 3.250710],
    [-2.569054, -1.167143, 3.250710], [0.353409, -2.810613, 3.250710], [1.392147, -2.070966, 3.250710],
    [2.731878, 1.345576, 3.250710], [2.396463, -0.672978, 3.250710], [1.587605, 0.785291, 3.664600],
    [1.611978, 2.724033, 3.250710], [0.711649, 1.459062, 3.664600], [-1.488627, -0.649179, 3.664600],
    [-1.548648, 2.286680, 3.250710], [-0.169944, 2.810613, 3.250710], [2.489738, -1.674865, 3.250710],
    [-0.568933, -1.453257, 3.664600], [-1.302640, -2.631164, 3.250710], [2.394287, -1.075363, 3.250710],
    [-1.124607, 2.457212, 3.250710], [-2.285806, 1.105620, 3.250710], [-2.192128, 0.862683, 3.046110],
];
const TMPL_PADVIS_MUSHROOM_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [6, 0, 3], [4, 7, 8], [8, 5, 4], [7, 9, 10],
    [10, 8, 7], [9, 11, 12], [12, 10, 9], [13, 14, 11], [15, 16, 17], [17, 18, 15], [16, 19, 20], [20, 17, 16],
    [21, 22, 23], [18, 23, 22], [22, 15, 18], [19, 24, 25], [25, 20, 19], [24, 26, 27], [27, 25, 24], [26, 6, 28],
    [28, 27, 26], [3, 28, 6], [29, 30, 7], [31, 29, 7], [30, 32, 7], [32, 9, 7], [32, 33, 9], [33, 34, 9],
    [34, 35, 9], [34, 36, 35], [37, 38, 13], [35, 37, 11], [39, 40, 13], [40, 41, 14], [41, 31, 14], [42, 43, 29],
    [44, 45, 30], [29, 44, 30], [42, 29, 31], [41, 42, 31], [13, 40, 14], [11, 14, 12], [35, 46, 37], [9, 35, 11],
    [36, 47, 35], [11, 37, 13], [24, 48, 26], [24, 49, 48], [49, 2, 48], [49, 3, 2], [26, 50, 6], [26, 48, 50],
    [48, 5, 50], [48, 2, 5], [6, 51, 52], [6, 50, 51], [50, 8, 51], [50, 5, 8], [0, 52, 1], [0, 6, 52],
    [51, 10, 52], [51, 8, 10], [1, 53, 4], [1, 52, 53], [52, 12, 53], [52, 10, 12], [4, 31, 7], [4, 53, 31],
    [53, 14, 31], [53, 12, 14], [54, 55, 21], [54, 56, 55], [56, 17, 55], [56, 18, 17], [21, 57, 22], [21, 55, 57],
    [55, 20, 57], [55, 17, 20], [22, 58, 15], [22, 57, 58], [57, 25, 58], [57, 20, 25], [15, 59, 16], [15, 58, 59],
    [58, 27, 59], [58, 25, 27], [16, 60, 19], [16, 59, 60], [59, 28, 60], [59, 27, 28], [19, 49, 24], [19, 60, 49],
    [60, 3, 49], [60, 28, 3], [61, 62, 63], [64, 65, 66], [67, 68, 66], [66, 68, 69], [61, 70, 71], [72, 62, 73],
    [72, 74, 62], [72, 75, 76], [66, 69, 77], [78, 65, 64], [76, 75, 79], [72, 76, 74], [62, 74, 63], [80, 62, 61],
    [81, 69, 82], [70, 81, 82], [77, 63, 66], [77, 69, 81], [63, 76, 64], [63, 77, 81], [61, 63, 81], [74, 76, 63],
    [64, 66, 63], [79, 64, 76], [61, 81, 70], [80, 61, 71], [62, 80, 83], [79, 84, 64], [65, 85, 66], [86, 36, 68],
    [68, 67, 86], [35, 86, 67], [67, 66, 35], [36, 34, 69], [69, 68, 36], [32, 30, 71], [71, 70, 32], [29, 43, 73],
    [73, 62, 29], [43, 42, 72], [72, 73, 43], [42, 41, 75], [75, 72, 42], [38, 37, 65], [65, 78, 38], [13, 38, 78],
    [78, 64, 13], [41, 40, 79], [79, 75, 41], [34, 33, 82], [82, 69, 34], [33, 32, 70], [70, 82, 33], [30, 45, 80],
    [80, 71, 30], [45, 44, 83], [83, 80, 45], [44, 29, 62], [62, 83, 44], [40, 39, 84], [84, 79, 40], [39, 13, 64],
    [64, 84, 39], [37, 46, 85], [85, 65, 37], [46, 35, 66], [66, 85, 46],
];

const TMPL_PADVIS_STEM_VERTS: &[[f32; 3]] = &[
    [-0.258251, 0.265204, 1.134183], [0.266627, 0.319683, 1.638458], [0.188160, 0.326013, 0.740425],
    [-0.271624, 0.193374, 0.236150], [0.388115, -0.221607, 2.142731], [0.384616, -0.140637, 1.244702],
    [-0.264052, -0.233484, 0.629907], [-0.159523, -0.412561, 2.647008], [-0.078957, -0.402170, 1.748976],
    [-0.255758, 0.127942, 3.290647], [-0.406211, 0.050854, 2.253252], [-0.133088, 0.540035, 3.371469],
    [0.046816, 0.417162, 2.757527], [0.024025, -0.236018, -1.858642], [-0.273206, -0.023557, -1.354367],
    [-0.227849, -0.061423, -2.252399], [0.060828, -0.198500, -2.756674], [-0.084391, 0.320887, -0.850092],
    [-0.117680, 0.266509, -1.748124], [0.041750, 0.248582, -2.867193], [0.250117, 0.014842, -2.362918],
    [0.235123, 0.014490, -2.763908], [0.307045, 0.140934, -0.378644], [0.245153, 0.190674, -1.243849],
    [0.203078, -0.291255, 0.125632], [0.207563, -0.203437, -0.739574], [-0.216523, -0.209971, -0.235298],
    [0.871821, 0.117103, 0.740426], [-0.000848, 0.811502, 0.236150], [0.249174, -0.883240, 1.244702],
    [-0.871821, -0.351072, 1.748975], [-0.449407, 0.883240, 2.253251], [0.822430, 0.548668, 2.757526],
    [0.584453, -0.754224, 3.366122], [0.329316, 0.118541, 3.366123], [-0.196172, 0.081301, -3.371469],
    [-0.477381, 0.352612, -2.252400], [-0.346099, -0.383106, -2.756675], [0.294496, 0.585388, -1.748125],
    [0.636119, -0.209119, -1.243849], [-0.168732, -0.668362, -0.739574], [-0.755342, 0.130967, -0.235299],
];
const TMPL_PADVIS_STEM_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [6, 0, 3], [4, 7, 8], [8, 5, 4], [7, 9, 10],
    [10, 8, 7], [9, 11, 12], [12, 10, 9], [13, 14, 15], [15, 16, 13], [14, 17, 18], [18, 15, 14], [19, 20, 21],
    [16, 21, 20], [20, 13, 16], [17, 22, 23], [23, 18, 17], [22, 24, 25], [25, 23, 22], [24, 6, 26], [26, 25, 24],
    [3, 26, 6], [22, 27, 24], [22, 28, 27], [28, 2, 27], [28, 3, 2], [24, 29, 6], [24, 27, 29], [27, 5, 29],
    [27, 2, 5], [6, 30, 31], [6, 29, 30], [29, 8, 30], [29, 5, 8], [0, 31, 1], [0, 6, 31], [30, 10, 31],
    [30, 8, 10], [1, 32, 4], [1, 31, 32], [31, 12, 32], [31, 10, 12], [4, 33, 7], [4, 32, 33], [32, 12, 34],
    [35, 36, 19], [35, 37, 36], [37, 15, 36], [37, 16, 15], [19, 38, 20], [19, 36, 38], [36, 18, 38], [36, 15, 18],
    [20, 39, 13], [20, 38, 39], [38, 23, 39], [38, 18, 23], [13, 40, 14], [13, 39, 40], [39, 25, 40], [39, 23, 25],
    [14, 41, 17], [14, 40, 41], [40, 26, 41], [40, 25, 26], [17, 28, 22], [17, 41, 28], [41, 3, 28], [41, 26, 3],
];

const TMPL_BOUNCER_BASE_VERTS: &[[f32; 3]] = &[
    [-0.000001, 0.000002, 0.329052], [-0.000001, 1.920908, 0.152714], [-0.960454, 1.663557, 0.152714],
    [-1.663556, 0.960455, 0.152714], [-1.920909, 0.000002, 0.152714], [-1.663556, -0.960451, 0.152714],
    [-0.960454, -1.663553, 0.152714], [-0.000001, -1.920904, 0.152714], [0.960452, -1.663553, 0.152714],
    [1.663556, -0.960451, 0.152714], [1.920907, 0.000002, 0.152714], [1.663553, 0.960455, 0.152714],
    [0.960452, 1.663557, 0.152714], [-0.000001, 3.327108, -0.329052], [-1.663556, 2.881361, -0.329052],
    [-2.881362, 1.663557, -0.329052], [-3.327109, 0.000002, -0.329052], [-2.881362, -1.663553, -0.329052],
    [-1.663556, -2.881361, -0.329052], [-0.000001, -3.327108, -0.329052], [1.663556, -2.881361, -0.329052],
    [2.881360, -1.663553, -0.329052], [3.327109, 0.000002, -0.329052], [2.881360, 1.663557, -0.329052],
    [1.663553, 2.881361, -0.329052],
];
const TMPL_BOUNCER_BASE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 7], [0, 7, 8], [0, 8, 9],
    [0, 9, 10], [0, 10, 11], [0, 11, 12], [0, 12, 1], [1, 13, 14], [1, 14, 2], [2, 14, 15], [2, 15, 3],
    [3, 15, 16], [3, 16, 4], [4, 16, 17], [4, 17, 5], [5, 17, 18], [5, 18, 6], [6, 18, 19], [6, 19, 7],
    [7, 19, 20], [7, 20, 8], [8, 20, 21], [8, 21, 9], [9, 21, 22], [9, 22, 10], [10, 22, 23], [10, 23, 11],
    [11, 23, 24], [11, 24, 12], [12, 24, 13], [12, 13, 1],
];

const TMPL_BOUNCER_RING_VERTS: &[[f32; 3]] = &[
    [0.000000, 0.000000, 0.658103], [0.000000, 1.920907, 0.481764], [-0.960454, 1.663554, 0.481764],
    [-1.663555, 0.960454, 0.481764], [-1.920907, 0.000000, 0.481764], [-1.663554, -0.960454, 0.481764],
    [-0.960453, -1.663555, 0.481764], [0.000000, -1.920907, 0.481764], [0.960454, -1.663554, 0.481764],
    [1.663555, -0.960453, 0.481764], [1.920907, 0.000000, 0.481764], [1.663554, 0.960454, 0.481764],
    [0.960453, 1.663555, 0.481764], [0.000000, 3.327109, 0.000000], [-1.663555, 2.881361, 0.000000],
    [-2.881361, 1.663554, 0.000000], [-3.327109, 0.000000, 0.000000], [-2.881361, -1.663555, 0.000000],
    [-1.663554, -2.881361, 0.000000], [0.000000, -3.327109, 0.000000], [1.663555, -2.881361, 0.000000],
    [2.881361, -1.663554, 0.000000], [3.327109, 0.000001, 0.000000], [2.881361, 1.663555, 0.000000],
    [1.663554, 2.881361, 0.000000], [0.000000, 4.307058, -0.658103], [-2.153529, 3.730022, -0.658103],
    [-3.730022, 2.153529, -0.658103], [-4.307058, 0.000000, -0.658103], [-3.730022, -2.153530, -0.658103],
    [-2.153529, -3.730022, -0.658103], [0.000001, -4.307058, -0.658103], [2.153530, -3.730022, -0.658103],
    [3.730022, -2.153528, -0.658103], [4.307058, 0.000001, -0.658103], [3.730021, 2.153530, -0.658103],
    [2.153528, 3.730022, -0.658103],
];
const TMPL_BOUNCER_RING_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 7], [0, 7, 8], [0, 8, 9],
    [0, 9, 10], [0, 10, 11], [0, 11, 12], [0, 12, 1], [1, 13, 14], [1, 14, 2], [2, 14, 15], [2, 15, 3],
    [3, 15, 16], [3, 16, 4], [4, 16, 17], [4, 17, 5], [5, 17, 18], [5, 18, 6], [6, 18, 19], [6, 19, 7],
    [7, 19, 20], [7, 20, 8], [8, 20, 21], [8, 21, 9], [9, 21, 22], [9, 22, 10], [10, 22, 23], [10, 23, 11],
    [11, 23, 24], [11, 24, 12], [12, 24, 13], [12, 13, 1], [13, 25, 26], [13, 26, 14], [14, 26, 27], [14, 27, 15],
    [15, 27, 28], [15, 28, 16], [16, 28, 29], [16, 29, 17], [17, 29, 30], [17, 30, 18], [18, 30, 31], [18, 31, 19],
    [19, 31, 32], [19, 32, 20], [20, 32, 33], [20, 33, 21], [21, 33, 34], [21, 34, 22], [22, 34, 35], [22, 35, 23],
    [23, 35, 36], [23, 36, 24], [24, 36, 25], [24, 25, 13],
];

const TMPL_JUMP_25V_36T_VERTS: &[[f32; 3]] = &[
    [2.521509, 0.189619, 0.540000], [2.630000, -2.322492, -0.539998], [2.557933, 0.214620, -0.539998],
    [-2.294326, -2.588543, -0.540000], [-2.540604, -0.192583, 0.540000], [-2.550208, -0.171062, -0.540000],
    [-2.630000, 2.270616, -0.540000], [-0.627857, 2.483936, 0.540000], [-0.562827, 2.540234, -0.540000],
    [0.226062, -2.629386, 0.540000], [0.241621, -2.630000, -0.539998], [2.287885, 0.413281, 0.540000],
    [0.027339, 0.001301, 0.540000], [2.241883, 2.630000, -0.539998], [2.491936, 0.581083, 0.540000],
    [2.521599, 0.695546, -0.539998], [2.578932, -2.311834, 0.540000], [2.195024, 2.566473, 0.540000],
    [-2.607220, 2.213198, 0.540000], [-2.280984, -2.562442, 0.540000], [-0.152989, 2.593685, -0.540000],
    [-0.164989, 2.547247, 0.540000], [2.339526, 0.497569, -0.539998], [-0.329781, 2.196157, 0.540000],
    [-0.282461, 2.278715, -0.540000],
];
const TMPL_JUMP_25V_36T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [1, 9, 10], [0, 11, 12], [4, 9, 12], [13, 14, 15], [0, 16, 1],
    [14, 13, 17], [18, 6, 5], [3, 19, 4], [5, 4, 18], [17, 13, 20], [6, 18, 7], [20, 21, 17], [1, 16, 9],
    [10, 9, 19], [19, 3, 10], [16, 0, 12], [14, 17, 21], [12, 7, 18], [18, 4, 12], [4, 19, 9], [12, 9, 16],
    [12, 14, 21], [11, 0, 2], [15, 14, 22], [22, 11, 2], [11, 14, 12], [22, 14, 11], [12, 21, 23], [24, 23, 21],
    [24, 21, 20], [8, 23, 24], [12, 23, 7], [8, 7, 23],
];

const TMPL_JUMP_33V_56T_VERTS: &[[f32; 3]] = &[
    [2.304559, 0.193040, 0.540000], [2.630000, -2.321035, -0.532015], [2.556342, 0.215417, -0.532015],
    [2.164846, 0.458185, -0.540000], [2.238929, 2.630000, -0.532015], [2.519725, 0.696209, -0.532015],
    [-2.630000, 2.267588, -0.532015], [-2.294577, -0.157275, -0.540000], [-2.548689, -0.173438, -0.532015],
    [-2.291401, -2.590163, -0.532015], [-2.294578, -0.157271, 0.540000], [-0.089121, 2.196869, -0.539998],
    [-0.154582, 2.592166, -0.532015], [-0.558243, 2.276448, 0.540000], [-0.564154, 2.538463, -0.532015],
    [0.220595, -2.370395, 0.540000], [0.243144, -2.630000, -0.532015], [0.220595, -2.370397, -0.540000],
    [2.092154, 0.396188, 0.540000], [0.038506, 0.020438, 0.540000], [2.277461, 0.548830, 0.540000],
    [2.358181, -2.080411, 0.540000], [2.486647, -2.197788, -0.540000], [2.128337, 2.506865, -0.539998],
    [2.006528, 2.353108, 0.540000], [-2.356506, 2.029234, 0.540000], [-2.470807, 2.156543, -0.539998],
    [-2.112489, -2.548104, -0.540000], [-2.057314, -2.311005, 0.540000], [-0.283777, 2.277186, -0.532015],
    [-0.137724, 2.334257, 0.540000], [2.337882, 0.498157, -0.532015], [-0.287247, 2.015063, 0.540000],
];
const TMPL_JUMP_33V_56T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 8], [4, 11, 12], [6, 13, 14], [1, 15, 16], [9, 17, 16],
    [0, 18, 19], [10, 15, 19], [4, 20, 5], [0, 21, 1], [2, 1, 22], [22, 3, 2], [3, 23, 4], [20, 4, 24],
    [25, 6, 8], [6, 26, 7], [8, 7, 27], [27, 9, 8], [9, 28, 10], [8, 10, 25], [24, 4, 12], [4, 23, 11],
    [29, 11, 26], [26, 6, 14], [6, 25, 13], [12, 30, 24], [22, 1, 16], [1, 21, 15], [16, 15, 28], [28, 9, 16],
    [9, 27, 17], [16, 17, 22], [21, 0, 19], [20, 24, 30], [19, 13, 25], [25, 10, 19], [10, 28, 15], [19, 15, 21],
    [19, 20, 30], [18, 0, 2], [5, 20, 31], [3, 5, 31], [31, 18, 2], [18, 20, 19], [31, 20, 18], [3, 31, 2],
    [19, 30, 32], [29, 32, 30], [29, 30, 12], [11, 29, 12], [14, 32, 29], [26, 14, 29], [19, 32, 13], [14, 13, 32],
];

const TMPL_JUMP_49V_88T_VERTS: &[[f32; 3]] = &[
    [-0.161653, 0.195516, -0.540000], [-0.627220, -0.517212, -0.283429], [-0.939008, 0.204763, -0.283429],
    [-0.082468, 0.012155, -0.540000], [0.118523, -0.813461, -0.283429], [0.106933, -0.063087, -0.540000],
    [0.861387, -0.510443, -0.283429], [0.295600, 0.013872, -0.540000], [1.166203, 0.214342, -0.283429],
    [0.373013, 0.197951, -0.540000], [0.854415, 0.936322, -0.283429], [0.293828, 0.381313, -0.540000],
    [0.108668, 1.232571, -0.283429], [0.104430, 0.456549, -0.540000], [-0.634192, 0.929545, -0.283429],
    [-0.084238, 0.379591, -0.540000], [2.519242, 0.159878, 0.540000], [2.630000, -2.337670, -0.102402],
    [2.541355, 0.187369, -0.102402], [2.231140, 0.450728, -0.182389], [2.404097, 2.630000, -0.102402],
    [2.517413, 0.668529, -0.102402], [-2.630000, 2.467339, -0.102403], [-2.235794, -0.190599, -0.182389],
    [-2.497391, -0.199713, -0.102403], [-2.421104, -2.630000, -0.102403], [-2.509280, -0.226719, 0.540000],
    [-0.026497, 2.187167, -0.182389], [-0.082507, 2.583754, -0.102403], [-0.579893, 2.500434, 0.540000],
    [-0.504921, 2.541461, -0.102403], [2.486201, -2.210618, -0.182389], [-2.469561, 2.352037, -0.182389],
    [0.304798, -2.473473, 0.540000], [0.322138, -2.451366, -0.102402], [0.306345, -2.191492, -0.182389],
    [2.283850, 0.391142, 0.540000], [0.019223, 0.048465, 0.540000], [2.499616, 0.554325, 0.540000],
    [2.593762, -2.346981, 0.540000], [2.307945, 2.555090, -0.182389], [2.389280, 2.626314, 0.540000],
    [-2.629366, 2.421274, 0.540000], [-2.236046, -2.592946, -0.182389], [-2.426400, -2.626481, 0.540000],
    [-0.224240, 2.272772, -0.102403], [-0.099336, 2.551500, 0.540000], [2.324908, 0.475780, -0.102402],
    [-0.279629, 2.202942, 0.540000],
];
const TMPL_JUMP_49V_88T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 15, 14], [15, 2, 14], [15, 0, 2],
    [16, 17, 18], [19, 20, 21], [22, 23, 24], [25, 26, 24], [20, 27, 28], [22, 29, 30], [8, 31, 6], [2, 32, 14],
    [17, 33, 34], [25, 35, 34], [16, 36, 37], [26, 33, 37], [20, 38, 21], [16, 39, 17], [18, 17, 31], [31, 19, 18],
    [19, 40, 20], [38, 20, 41], [42, 22, 24], [22, 32, 23], [24, 23, 43], [43, 25, 24], [25, 44, 26], [24, 26, 42],
    [41, 20, 28], [20, 40, 27], [45, 27, 32], [32, 22, 30], [22, 42, 29], [28, 46, 41], [4, 31, 35], [4, 35, 43],
    [43, 23, 2], [12, 32, 27], [12, 27, 40], [31, 17, 34], [17, 39, 33], [34, 33, 44], [44, 25, 34], [25, 43, 35],
    [34, 35, 31], [39, 16, 37], [38, 41, 46], [37, 29, 42], [42, 26, 37], [26, 44, 33], [37, 33, 39], [37, 38, 46],
    [36, 16, 18], [21, 38, 47], [19, 21, 47], [47, 36, 18], [36, 38, 37], [47, 38, 36], [19, 47, 18], [37, 46, 48],
    [45, 48, 46], [45, 46, 28], [27, 45, 28], [30, 48, 45], [32, 30, 45], [37, 48, 29], [30, 29, 48], [40, 19, 8],
    [19, 31, 8], [10, 12, 40], [23, 32, 2], [1, 4, 43], [8, 10, 40], [6, 31, 4], [14, 32, 12], [2, 1, 43],
];

const TMPL_JUMP_41V_72T_VERTS: &[[f32; 3]] = &[
    [2.464288, 0.247798, 0.540000], [2.630000, -2.430240, -0.179123], [2.456673, 0.271196, -0.179123],
    [2.065247, 0.526620, -0.338578], [2.330529, 2.630000, -0.179123], [2.428968, 0.762562, -0.179123],
    [-2.603257, 2.355619, -0.179124], [-2.310980, -0.125555, -0.338578], [-2.479698, -0.203878, -0.179124],
    [-2.355058, -2.608401, -0.179124], [-2.518690, -0.229948, 0.540000], [-0.159064, 2.064118, -0.338578],
    [-0.217616, 2.468806, -0.179124], [-0.712130, 2.410897, 0.540000], [-0.633095, 2.422033, -0.179124],
    [1.636434, 0.074862, -0.539999], [2.487342, -2.301661, -0.338578], [1.193747, -1.044561, -0.539999],
    [-1.485756, 0.033363, -0.539999], [-2.444321, 2.239175, -0.338578], [-1.043070, 1.152786, -0.540000],
    [-0.050367, -2.563257, 0.540000], [-0.036393, -2.514110, -0.179123], [0.191032, -2.433378, -0.338578],
    [2.227998, 0.484652, 0.540000], [0.040521, -0.011249, 0.540000], [2.441324, 0.655040, 0.540000],
    [2.623666, -2.463397, 0.540000], [2.216223, 2.506505, -0.338578], [2.321662, 2.611706, 0.540000],
    [-2.630000, 2.337336, 0.540000], [-2.173201, -2.568991, -0.338578], [-2.385419, -2.630000, 0.540000],
    [-0.354468, 2.149904, -0.179124], [-0.234299, 2.467741, 0.540000], [0.095911, -1.520395, -0.539999],
    [0.054767, 1.628622, -0.539999], [2.241112, 0.564016, -0.179123], [-0.410705, 2.106193, 0.540000],
    [1.164653, 1.182132, -0.539999], [-1.013974, -1.073904, -0.539999],
];
const TMPL_JUMP_41V_72T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 8], [4, 11, 12], [6, 13, 14], [15, 16, 17], [18, 19, 20],
    [1, 21, 22], [9, 23, 22], [0, 24, 25], [10, 21, 25], [4, 26, 5], [0, 27, 1], [2, 1, 16], [16, 3, 2],
    [3, 28, 4], [26, 4, 29], [30, 6, 8], [6, 19, 7], [8, 7, 31], [31, 9, 8], [9, 32, 10], [8, 10, 30],
    [29, 4, 12], [4, 28, 11], [33, 11, 19], [19, 6, 14], [6, 30, 13], [12, 34, 29], [35, 16, 23], [35, 23, 31],
    [31, 7, 18], [36, 19, 11], [36, 11, 28], [16, 1, 22], [1, 27, 21], [22, 21, 32], [32, 9, 22], [9, 31, 23],
    [22, 23, 16], [27, 0, 25], [26, 29, 34], [25, 13, 30], [30, 10, 25], [10, 32, 21], [25, 21, 27], [25, 26, 34],
    [24, 0, 2], [5, 26, 37], [3, 5, 37], [37, 24, 2], [24, 26, 25], [37, 26, 24], [3, 37, 2], [25, 34, 38],
    [33, 38, 34], [33, 34, 12], [11, 33, 12], [14, 38, 33], [19, 14, 33], [25, 38, 13], [14, 13, 38], [28, 3, 15],
    [3, 16, 15], [39, 36, 28], [7, 19, 18], [40, 35, 31], [15, 39, 28], [17, 16, 35], [20, 19, 36], [18, 40, 31],
];

const TMPL_JUMP_22V_30T_VERTS: &[[f32; 3]] = &[
    [2.456418, 0.219399, 0.540000], [2.630000, -2.197483, -0.539999], [2.560488, 0.275671, -0.539999],
    [-2.285677, -2.405567, -0.529519], [-2.491813, -0.169998, 0.540000], [-2.594191, 0.251690, -0.524278],
    [-2.630000, 2.376441, -0.529519], [-0.623683, 2.535211, 0.540000], [-0.167517, 2.473282, -0.540000],
    [2.227895, 0.445208, 0.540000], [0.018359, 0.027536, 0.540000], [0.214273, -2.630000, 0.540000],
    [2.260921, 2.630000, -0.539999], [2.427265, 0.614866, 0.540000], [2.525929, 0.744466, -0.539999],
    [2.514115, -2.307670, 0.540000], [2.135767, 2.620420, 0.540000], [-2.558442, 2.260415, 0.540000],
    [-2.236543, -2.563989, 0.540000], [-0.171243, 2.599470, 0.540000], [2.354306, 0.551355, -0.539999],
    [-0.332121, 2.244671, 0.540000],
];
const TMPL_JUMP_22V_30T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 9, 10], [4, 11, 10], [12, 13, 14], [0, 15, 1], [13, 12, 16],
    [17, 6, 5], [3, 18, 4], [5, 4, 17], [16, 12, 8], [6, 17, 7], [8, 19, 16], [15, 0, 10], [13, 16, 19],
    [10, 7, 17], [17, 4, 10], [4, 18, 11], [10, 11, 15], [10, 13, 19], [9, 0, 2], [14, 13, 20], [20, 9, 2],
    [9, 13, 10], [20, 13, 9], [10, 19, 21], [8, 21, 19], [10, 21, 7], [8, 7, 21],
];

const TMPL_JUMP_19V_34T_A_VERTS: &[[f32; 3]] = &[
    [-0.010661, -0.731029, -3.890000], [0.490000, 2.111500, -2.352250], [0.090028, 2.242347, -2.796550],
    [0.413980, 0.432152, 3.051751], [0.012933, -0.827053, 3.890000], [-0.024974, 0.553229, 3.195204],
    [-0.027098, 1.602197, 1.817164], [0.006926, 2.138466, -0.005848], [0.446042, 2.027905, -0.700574],
    [0.397012, -0.570070, -3.331525], [0.080072, -2.300000, 3.781408], [0.487386, -2.018612, 3.263240],
    [0.029752, -1.429842, -0.473191], [0.063219, 2.219578, -1.910936], [-0.397010, 2.300000, -2.262014],
    [-0.473030, 0.620652, 3.141988], [-0.440969, 2.216405, -0.610338], [-0.490000, -0.381571, -3.241289],
    [-0.399626, -1.830112, 3.353476],
];
const TMPL_JUMP_19V_34T_A_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 1, 0], [9, 8, 1], [10, 4, 11], [12, 9, 0], [7, 13, 1],
    [1, 13, 2], [3, 6, 8], [7, 1, 8], [8, 11, 3], [5, 6, 3], [11, 4, 3], [10, 11, 12], [9, 11, 8],
    [12, 11, 9], [14, 0, 2], [4, 15, 5], [7, 6, 16], [14, 17, 0], [16, 17, 14], [4, 10, 18], [17, 12, 0],
    [13, 7, 14], [13, 14, 2], [6, 15, 16], [14, 7, 16], [18, 16, 15], [6, 5, 15], [4, 18, 15], [18, 10, 12],
    [18, 17, 16], [18, 12, 17],
];

const TMPL_JUMP_19V_34T_B_VERTS: &[[f32; 3]] = &[
    [-0.449087, 2.258922, 2.401132], [-0.025448, -0.514519, 3.890000], [0.014094, 2.300000, 2.836999],
    [-0.027231, -0.835236, -3.890000], [-0.484690, 0.728937, -2.947759], [-0.060604, 0.546930, -3.198481],
    [-0.044928, 2.163143, 0.021119], [-0.066862, 1.607520, -1.815039], [-0.464321, 2.272482, 0.620023],
    [-0.490000, -0.324262, 3.361737], [0.027489, -2.300000, -3.770020], [-0.447120, -1.831493, -3.338621],
    [-0.040995, -1.376515, 0.501176], [-0.004995, 2.266718, 1.943325], [0.488034, 1.973772, 2.516132],
    [0.452429, 0.443788, -2.832758], [0.472800, 1.987332, 0.735023], [0.447120, -0.609412, 3.476736],
    [0.490000, -2.116643, -3.223620],
];
const TMPL_JUMP_19V_34T_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 9, 1], [8, 9, 0], [3, 10, 11], [9, 12, 1], [13, 6, 0],
    [13, 0, 2], [7, 4, 8], [0, 6, 8], [11, 8, 4], [7, 5, 4], [3, 11, 4], [11, 10, 12], [11, 9, 8],
    [11, 12, 9], [1, 14, 2], [15, 3, 5], [7, 6, 16], [17, 14, 1], [17, 16, 14], [10, 3, 18], [12, 17, 1],
    [6, 13, 14], [14, 13, 2], [15, 7, 16], [6, 14, 16], [16, 18, 15], [5, 7, 15], [18, 3, 15], [10, 18, 12],
    [17, 18, 16], [12, 18, 17],
];

const TMPL_JUMP_19V_31T_VERTS: &[[f32; 3]] = &[
    [0.027231, -0.824020, -3.890000], [0.484690, 0.752783, -2.951808], [0.060603, 0.564669, -3.198813],
    [0.044928, 2.176352, 0.020875], [0.066862, 1.625965, -1.815458], [0.464321, 2.289598, 0.616105],
    [0.449087, 2.267325, 2.397345], [0.490000, -0.337208, 3.357666], [0.025449, -0.537882, 3.890000],
    [-0.027489, -2.300000, -3.769498], [0.447120, -1.823588, -3.342266], [0.040995, -1.389469, 0.501068],
    [-0.488034, 1.966314, 2.520556], [-0.014093, 2.300000, 2.837264], [-0.452430, 0.451772, -2.828597],
    [-0.472800, 1.988587, 0.739315], [-0.447120, -0.638219, 3.480876], [-0.490000, -2.124598, -3.219056],
    [0.004995, 2.270984, 1.943425],
];
const TMPL_JUMP_19V_31T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [5, 7, 6], [0, 9, 10], [7, 11, 8], [4, 1, 5], [6, 3, 5],
    [10, 5, 1], [4, 2, 1], [0, 10, 1], [10, 9, 11], [10, 7, 5], [10, 11, 7], [8, 12, 13], [14, 0, 2],
    [4, 3, 15], [16, 12, 8], [16, 15, 12], [9, 0, 17], [11, 16, 8], [3, 18, 12], [12, 18, 13], [14, 4, 15],
    [3, 12, 15], [15, 17, 14], [2, 4, 14], [17, 0, 14], [9, 17, 11], [16, 17, 15], [11, 17, 16],
];

const TMPL_PORTE_98T_A_VERTS: &[[f32; 3]] = &[
    [-6.845807, 0.160000, -2.367256], [-7.567199, 0.160000, -3.638891], [-7.529705, -0.159998, -4.168258],
    [-7.720000, 0.160000, -4.824677], [-7.498056, 0.160000, -5.659952], [-7.264689, -0.159996, -5.344650],
    [-4.368264, 0.160000, -6.460000], [-4.676878, -0.159998, -6.013111], [-4.356247, 0.160000, -4.630085],
    [-4.668761, -0.159998, -4.776805], [-5.265660, 0.160000, -3.397260], [-5.087379, -0.159998, -4.267604],
    [-5.536137, -0.159998, -3.584590], [-5.518574, 0.160000, -2.709721], [-5.862047, -0.159998, -2.698619],
    [-4.824666, 0.160000, -1.076346], [-5.088301, -0.159998, -0.877310], [-2.970545, 0.159996, 1.621006],
    [-3.197869, -0.159998, 1.872860], [-0.693346, 0.159996, 4.048179], [-0.707641, -0.160000, 4.439966],
    [-0.389529, 0.159996, 3.685653], [-0.369299, -0.160000, 4.034200], [0.000000, 0.159996, 3.581256],
    [0.000000, -0.159998, 3.953528], [-6.348282, 0.160000, -2.531374], [-6.562156, 0.160000, -0.785636],
    [-5.633374, 0.160000, 1.232642], [-6.259468, 0.160000, 0.376573], [-4.681411, 0.160000, 2.055981],
    [-3.307222, 0.159996, 2.783351], [-1.817531, 0.159996, 5.028402], [-1.419188, 0.159996, 4.921563],
    [-1.940334, 0.159996, 5.316861], [-1.651340, 0.159996, 6.262200], [-1.416505, 0.159996, 6.414372],
    [0.000000, 0.159996, 6.460000], [-3.344703, 0.159996, 4.429157], [-3.870376, 0.159996, 3.833916],
    [-3.655546, 0.159996, 2.858696], [6.845807, 0.160000, -2.367256], [7.529705, -0.159998, -4.168258],
    [7.567199, 0.160000, -3.638891], [7.498056, 0.160000, -5.659952], [7.720000, 0.160000, -4.824677],
    [7.264689, -0.159996, -5.344650], [4.357262, 0.160000, -6.460000], [4.676878, -0.159998, -6.013111],
    [4.345246, 0.160000, -4.630088], [4.668761, -0.159998, -4.776805], [5.265660, 0.160000, -3.397260],
    [5.087379, -0.159998, -4.267604], [5.536137, -0.159998, -3.584590], [5.518574, 0.160000, -2.709721],
    [5.862047, -0.159998, -2.698619], [4.824666, 0.160000, -1.076346], [5.088301, -0.159998, -0.877310],
    [2.970545, 0.159996, 1.621006], [3.197868, -0.159998, 1.872860], [0.693346, 0.159996, 4.048179],
    [0.707641, -0.160000, 4.439966], [0.389529, 0.159996, 3.685653], [0.369299, -0.160000, 4.034200],
    [6.348283, 0.160000, -2.531374], [6.562157, 0.160000, -0.785636], [6.259469, 0.160000, 0.376573],
    [5.633375, 0.160000, 1.232642], [4.681410, 0.160000, 2.055981], [3.307222, 0.159996, 2.783351],
    [1.817531, 0.159996, 5.028402], [1.940334, 0.159996, 5.316861], [1.419188, 0.159996, 4.921563],
    [1.651340, 0.159996, 6.262200], [1.416505, 0.159996, 6.414372], [3.344703, 0.159996, 4.429157],
    [3.870377, 0.159996, 3.833916], [3.655546, 0.159996, 2.858696],
];
const TMPL_PORTE_98T_A_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 4], [2, 4, 5], [5, 4, 6], [5, 6, 7], [7, 6, 8], [7, 8, 9], [9, 8, 10],
    [9, 10, 11], [11, 10, 12], [12, 10, 13], [12, 13, 14], [14, 13, 15], [14, 15, 16], [16, 15, 17], [16, 17, 18],
    [18, 17, 19], [18, 19, 20], [20, 19, 21], [20, 21, 22], [22, 21, 23], [22, 23, 24], [11, 5, 9], [9, 5, 7],
    [12, 5, 11], [12, 2, 5], [12, 25, 2], [2, 25, 0], [14, 25, 12], [14, 26, 25], [16, 26, 14], [16, 27, 28],
    [18, 29, 16], [18, 30, 29], [20, 30, 18], [31, 32, 33], [32, 20, 33], [34, 20, 35], [35, 20, 36], [36, 20, 24],
    [24, 20, 22], [32, 37, 20], [30, 20, 38], [20, 37, 38], [38, 39, 30], [2, 1, 3], [16, 28, 26], [16, 29, 27],
    [20, 34, 33], [40, 41, 42], [41, 43, 44], [41, 45, 43], [45, 46, 43], [45, 47, 46], [47, 48, 46], [47, 49, 48],
    [49, 50, 48], [49, 51, 50], [51, 52, 50], [52, 53, 50], [52, 54, 53], [54, 55, 53], [54, 56, 55], [56, 57, 55],
    [56, 58, 57], [58, 59, 57], [58, 60, 59], [60, 61, 59], [60, 62, 61], [62, 23, 61], [62, 24, 23], [51, 49, 45],
    [49, 47, 45], [52, 51, 45], [52, 45, 41], [52, 41, 63], [41, 40, 63], [54, 52, 63], [54, 63, 64], [56, 54, 64],
    [56, 65, 66], [58, 56, 67], [58, 67, 68], [60, 58, 68], [69, 70, 71], [71, 70, 60], [72, 73, 60], [73, 36, 60],
    [36, 24, 60], [24, 62, 60], [71, 60, 74], [68, 75, 60], [60, 75, 74], [75, 68, 76], [41, 44, 42], [56, 64, 65],
    [56, 66, 67], [60, 70, 72],
];

const TMPL_PORTE_98T_B_VERTS: &[[f32; 3]] = &[
    [7.565331, 0.151521, -3.641092], [6.844271, 0.152939, -2.369285], [7.527715, -0.169043, -4.170092],
    [7.717857, 0.150225, -4.826914], [7.495717, 0.149298, -5.662136], [7.262431, -0.170347, -5.346419],
    [4.365581, 0.147716, -7.133517], [4.674465, -0.171055, -6.014248], [4.377138, 0.361678, -4.644317],
    [4.666633, -0.169691, -4.777941], [5.263868, 0.151830, -3.398904], [5.085358, -0.169126, -4.268840],
    [5.534296, -0.168387, -3.585936], [5.516953, 0.152576, -2.711427], [5.860431, -0.167407, -2.700046],
    [4.823449, 0.154386, -1.077882], [5.087114, -0.165387, -0.878553], [2.969977, 0.157377, 1.619921],
    [3.197353, -0.162335, 1.872078], [0.693382, 0.160083, 4.047644], [0.707748, -0.159478, 4.439791],
    [0.389445, 0.159699, 3.685189], [0.369293, -0.159915, 4.034103], [-0.000091, 0.159571, 3.580892],
    [0.000000, -0.159998, 3.953528], [6.346710, 0.152765, -2.533280], [6.560988, 0.154671, -0.787598],
    [5.632703, 0.156926, 1.230903], [6.258592, 0.155969, 0.374683], [4.680953, 0.157844, 2.054477],
    [3.306936, 0.158658, 2.782179], [1.419420, 0.161040, 4.920847], [1.817795, 0.161161, 5.027595],
    [1.940658, 0.161470, 5.316024], [1.651896, 0.162518, 6.261428], [1.417099, 0.162699, 6.413662],
    [0.000611, 0.162751, 6.459636], [3.344811, 0.160475, 4.427975], [3.870341, 0.159804, 3.832607],
    [3.655268, 0.158735, 2.857441], [-7.531684, -0.168869, -4.166428], [-6.847354, 0.153105, -2.365956],
    [-7.569040, 0.151718, -3.637414], [-7.500403, 0.149494, -5.658487], [-7.722131, 0.150414, -4.823158],
    [-7.266965, -0.170158, -5.342884], [-4.359962, 0.147836, -7.131395], [-4.679303, -0.170935, -6.011973],
    [-4.276501, 0.402732, -4.642210], [-4.670877, -0.169577, -4.775666], [-5.267439, 0.151951, -3.396339],
    [-5.089373, -0.169005, -4.266367], [-5.537990, -0.168244, -3.583242], [-5.520205, 0.152719, -2.708740],
    [-5.863683, -0.167272, -2.697192], [-4.825891, 0.154506, -1.075539], [-5.089495, -0.165282, -0.876073],
    [-2.971121, 0.157460, 1.621363], [-3.198376, -0.162267, 1.873634], [-0.693321, 0.160106, 4.047980],
    [-0.707534, -0.159448, 4.440134], [-0.389597, 0.159699, 3.685380], [-0.369278, -0.159908, 4.034286],
    [-6.349854, 0.152931, -2.530196], [-6.563324, 0.154853, -0.784408], [-6.260332, 0.156127, 0.377729],
    [-5.634046, 0.157076, 1.233644], [-4.681868, 0.157950, 2.056751], [-3.307515, 0.158757, 2.783790],
    [-1.940017, 0.161507, 5.316964], [-1.817291, 0.161199, 5.028473], [-1.418946, 0.161078, 4.921542],
    [-1.415908, 0.162722, 6.414349], [-1.650795, 0.162563, 6.262230], [-3.344582, 0.160566, 4.429601],
    [-3.870401, 0.159918, 3.834491], [-3.655801, 0.158832, 2.859219],
];
const TMPL_PORTE_98T_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 2, 4], [4, 2, 5], [4, 5, 6], [6, 5, 7], [6, 7, 8], [8, 7, 9], [8, 9, 10],
    [10, 9, 11], [10, 11, 12], [10, 12, 13], [13, 12, 14], [13, 14, 15], [15, 14, 16], [15, 16, 17], [17, 16, 18],
    [17, 18, 19], [19, 18, 20], [19, 20, 21], [21, 20, 22], [21, 22, 23], [23, 22, 24], [5, 11, 9], [5, 9, 7],
    [5, 12, 11], [2, 12, 5], [25, 12, 2], [25, 2, 1], [25, 14, 12], [26, 14, 25], [26, 16, 14], [27, 16, 28],
    [29, 18, 16], [30, 18, 29], [30, 20, 18], [31, 32, 33], [20, 31, 33], [20, 34, 35], [20, 35, 36], [20, 36, 24],
    [20, 24, 22], [37, 31, 20], [20, 30, 38], [37, 20, 38], [39, 38, 30], [0, 2, 3], [28, 16, 26], [29, 16, 27],
    [34, 20, 33], [40, 41, 42], [43, 40, 44], [45, 40, 43], [46, 45, 43], [47, 45, 46], [48, 47, 46], [49, 47, 48],
    [50, 49, 48], [51, 49, 50], [52, 51, 50], [53, 52, 50], [54, 52, 53], [55, 54, 53], [56, 54, 55], [57, 56, 55],
    [58, 56, 57], [59, 58, 57], [60, 58, 59], [61, 60, 59], [62, 60, 61], [23, 62, 61], [24, 62, 23], [49, 51, 45],
    [47, 49, 45], [51, 52, 45], [45, 52, 40], [40, 52, 63], [41, 40, 63], [52, 54, 63], [63, 54, 64], [54, 56, 64],
    [65, 56, 66], [56, 58, 67], [67, 58, 68], [58, 60, 68], [69, 70, 71], [69, 71, 60], [72, 73, 60], [36, 72, 60],
    [24, 36, 60], [62, 24, 60], [60, 71, 74], [75, 68, 60], [75, 60, 74], [68, 75, 76], [44, 40, 42], [64, 56, 65],
    [66, 56, 67], [69, 60, 73],
];

const TMPL_PORTE_97T_VERTS: &[[f32; 3]] = &[
    [-6.828677, 0.160000, -2.367255], [-7.550073, 0.160000, -3.638890], [-7.512578, -0.159998, -4.168256],
    [-7.702874, 0.160000, -4.824676], [-7.480932, 0.160000, -5.659951], [-7.247562, -0.159998, -5.344650],
    [-4.351139, 0.160000, -6.460001], [-4.659748, -0.159998, -6.013110], [-4.339117, 0.160000, -4.630085],
    [-4.651634, -0.159998, -4.776804], [-5.248533, 0.160000, -3.397259], [-5.070253, -0.159998, -4.267605],
    [-5.519007, -0.159998, -3.584589], [-5.501443, 0.160000, -2.709720], [-5.844920, -0.159998, -2.698617],
    [-4.807542, 0.160000, -1.076345], [-5.071168, -0.159998, -0.877310], [-2.953421, 0.160000, 1.621007],
    [-3.180744, -0.159998, 1.872861], [-0.676216, 0.160000, 4.048181], [-0.690513, -0.159998, 4.439966],
    [-0.372400, 0.160000, 3.685655], [-0.352172, -0.159998, 4.034202], [0.000000, 0.160000, 3.581258],
    [0.000000, -0.159998, 3.953528], [-6.331153, 0.160000, -2.531375], [-6.545027, 0.160000, -0.785635],
    [-5.616246, 0.160000, 1.232643], [-6.242341, 0.160000, 0.376573], [-4.664282, 0.160000, 2.055983],
    [-3.290089, 0.160000, 2.783352], [-1.800407, 0.160000, 5.028404], [-1.402061, 0.160000, 4.921564],
    [-1.923201, 0.160000, 5.316860], [-1.634209, 0.160000, 6.262203], [-1.399375, 0.160000, 6.414375],
    [0.000000, 0.160000, 6.460001], [-3.327576, 0.160000, 4.429158], [-3.853250, 0.160000, 3.833918],
    [-3.638422, 0.160000, 2.858698], [7.868704, 0.160000, -4.200571], [6.828676, 0.160000, -2.367259],
    [7.512577, -0.159998, -4.168260], [7.480923, 0.160000, -5.659953], [7.247561, -0.159998, -5.344652],
    [4.363390, 0.160000, -6.460001], [4.659748, -0.159998, -6.013112], [4.351375, 0.160000, -4.630087],
    [4.651634, -0.159998, -4.776807], [5.248532, 0.160000, -3.397261], [5.070252, -0.159998, -4.267607],
    [5.519006, -0.159998, -3.584593], [5.501442, 0.160000, -2.709722], [5.844919, -0.159998, -2.698619],
    [4.807534, 0.160000, -1.076347], [5.071168, -0.159998, -0.877312], [2.953420, 0.160000, 1.621006],
    [3.180736, -0.159998, 1.872859], [0.676215, 0.160000, 4.048177], [0.690512, -0.159998, 4.439966],
    [0.372399, 0.160000, 3.685651], [0.352171, -0.159998, 4.034198], [6.331153, 0.160000, -2.531376],
    [6.545027, 0.160000, -0.785637], [5.616245, 0.160000, 1.232637], [6.242341, 0.160000, 0.376573],
    [4.664282, 0.160000, 2.055979], [3.290088, 0.160000, 2.783350], [1.402061, 0.160000, 4.921560],
    [1.800406, 0.160000, 5.028400], [1.923201, 0.160000, 5.316860], [1.634209, 0.160000, 6.262199],
    [1.399374, 0.160000, 6.414371], [3.327575, 0.160000, 4.429154], [3.853249, 0.160000, 3.833914],
    [3.638421, 0.160000, 2.858694],
];
const TMPL_PORTE_97T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 4], [2, 4, 5], [5, 4, 6], [5, 6, 7], [7, 6, 8], [7, 8, 9], [9, 8, 10],
    [9, 10, 11], [11, 10, 12], [12, 10, 13], [12, 13, 14], [14, 13, 15], [14, 15, 16], [16, 15, 17], [16, 17, 18],
    [18, 17, 19], [18, 19, 20], [20, 19, 21], [20, 21, 22], [22, 21, 23], [22, 23, 24], [11, 5, 9], [9, 5, 7],
    [12, 5, 11], [12, 2, 5], [12, 25, 2], [2, 25, 0], [14, 25, 12], [14, 26, 25], [16, 26, 14], [16, 27, 28],
    [18, 29, 16], [18, 30, 29], [20, 30, 18], [31, 32, 33], [32, 20, 33], [34, 20, 35], [35, 20, 36], [36, 20, 24],
    [24, 20, 22], [32, 37, 20], [30, 20, 38], [20, 37, 38], [38, 39, 30], [40, 41, 42], [40, 42, 43], [43, 42, 44],
    [43, 44, 45], [45, 44, 46], [45, 46, 47], [47, 46, 48], [47, 48, 49], [49, 48, 50], [49, 50, 51], [49, 51, 52],
    [52, 51, 53], [52, 53, 54], [54, 53, 55], [54, 55, 56], [56, 55, 57], [56, 57, 58], [58, 57, 59], [58, 59, 60],
    [60, 59, 61], [60, 61, 23], [23, 61, 24], [44, 50, 48], [44, 48, 46], [44, 51, 50], [42, 51, 44], [62, 51, 42],
    [62, 42, 41], [62, 53, 51], [63, 53, 62], [63, 55, 53], [64, 55, 65], [66, 57, 55], [67, 57, 66], [67, 59, 57],
    [68, 69, 70], [59, 68, 70], [59, 71, 72], [59, 72, 36], [59, 36, 24], [59, 24, 61], [73, 68, 59], [59, 67, 74],
    [73, 59, 74], [75, 74, 67], [2, 1, 3], [16, 28, 26], [16, 29, 27], [20, 34, 33], [55, 63, 65], [55, 64, 66],
    [59, 70, 71],
];

const TMPL_PILLAR_128T_VERTS: &[[f32; 3]] = &[
    [-2.501205, 0.445999, -1.178696], [-2.397537, 0.582077, -1.153313], [-2.925095, 1.479843, -2.056198],
    [-2.275772, 0.040726, -0.605270], [-2.182510, 0.140396, -0.549042], [-1.828690, -0.505569, -0.081413],
    [-1.775040, -0.360245, -0.016899], [-1.285416, -0.901718, 0.260834], [-1.280746, -0.734329, 0.343857],
    [-1.044510, -1.019913, 1.065399], [-1.058823, -0.849808, 1.083435], [-0.790390, -1.114578, 1.497231],
    [-0.782333, -0.958389, 1.561447], [-0.360062, -1.213089, 1.794556], [-0.361923, -1.058426, 1.850067],
    [0.159286, -1.237961, 1.957092], [0.154770, -1.108200, 2.056198], [-1.241653, -0.844467, -2.056198],
    [-0.621780, -1.134659, -1.660057], [-0.921402, -1.030258, -1.631744], [-2.202835, 0.088333, -2.056198],
    [-0.841721, -1.025497, -0.711456], [-1.093613, -0.951523, -0.980461], [-0.310715, -1.219742, 0.414124],
    [-0.526810, -1.123184, -0.718552], [-0.149643, -1.235123, 0.010612], [-0.168289, -1.233841, 0.768066],
    [0.159286, -1.237930, 0.895226], [0.155930, -1.141739, -2.056198], [0.159286, -1.237930, -0.095856],
    [-0.305893, -1.204300, -1.001701], [-0.330460, -1.200272, -1.440613], [-1.093613, -0.951523, -1.334412],
    [2.695847, 0.627487, -1.178696], [2.925095, 1.479813, -2.056190], [2.582932, 0.755997, -1.153313],
    [2.499191, 0.207474, -0.605270], [2.399246, 0.300400, -0.549042], [2.091324, -0.368698, -0.081413],
    [2.027695, -0.227463, -0.016899], [1.577011, -0.801773, 0.260834], [1.560684, -0.635086, 0.343857],
    [1.344955, -0.936478, 1.065399], [1.347366, -0.765762, 1.083435], [1.098068, -1.048630, 1.497231],
    [1.079117, -0.893417, 1.561447], [0.675644, -1.176926, 1.794556], [0.666702, -1.022507, 1.850067],
    [1.529373, -0.747696, -2.056198], [1.222855, -0.955368, -1.631744], [0.931259, -1.080399, -1.660057],
    [2.423141, 0.249893, -2.056198], [1.143021, -0.956192, -0.711456], [1.389175, -0.864822, -0.980461],
    [0.626877, -1.186996, 0.414124], [0.467270, -1.213577, 0.010612], [0.835709, -1.075607, -0.718552],
    [0.485764, -1.211014, 0.768066], [0.620987, -1.171921, -1.001701], [0.645218, -1.166214, -1.440613],
    [1.389175, -0.864822, -1.334412], [0.340073, -1.447769, 0.625877], [-0.006424, -1.459854, 0.625877],
    [0.167740, -1.479843, 0.406761], [0.006729, -1.460007, 0.190918], [0.326950, -1.448807, 0.190918],
    [-0.953781, -1.211197, -1.369545], [-0.925339, -1.222519, -0.979767], [-0.774002, -1.354752, -1.186859],
    [-0.604446, -1.326706, -1.362503], [-0.609451, -1.325394, -0.992058], [1.267776, -1.133621, -1.369545],
    [1.240189, -1.146896, -0.979767], [1.098465, -1.289352, -1.186859], [0.927353, -1.273209, -1.362503],
    [0.932266, -1.271561, -0.992058],
];
const TMPL_PILLAR_128T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 0], [4, 1, 0], [5, 6, 3], [6, 4, 3], [7, 8, 5], [8, 6, 5], [9, 10, 7],
    [10, 8, 7], [11, 12, 9], [12, 10, 9], [13, 14, 11], [14, 12, 11], [15, 16, 13], [16, 14, 13], [17, 18, 19],
    [2, 20, 0], [21, 7, 22], [23, 7, 24], [25, 23, 24], [7, 21, 24], [23, 11, 7], [26, 11, 23], [15, 13, 26],
    [13, 11, 26], [11, 9, 7], [15, 26, 27], [17, 28, 18], [28, 29, 30], [28, 30, 31], [29, 25, 30], [25, 24, 30],
    [22, 7, 5], [31, 18, 28], [32, 17, 19], [32, 22, 5], [3, 32, 5], [3, 17, 32], [0, 20, 3], [20, 17, 3],
    [33, 34, 35], [36, 33, 37], [37, 33, 35], [38, 36, 39], [39, 36, 37], [40, 38, 41], [41, 38, 39], [42, 40, 43],
    [43, 40, 41], [44, 42, 45], [45, 42, 43], [46, 44, 47], [47, 44, 45], [15, 46, 16], [16, 46, 47], [48, 49, 50],
    [34, 33, 51], [52, 53, 40], [54, 52, 40], [55, 52, 54], [55, 56, 52], [54, 44, 57], [57, 46, 15], [57, 44, 46],
    [54, 40, 44], [44, 40, 42], [15, 27, 57], [48, 50, 28], [28, 58, 29], [28, 59, 58], [29, 58, 55], [55, 58, 56],
    [53, 38, 40], [59, 28, 50], [60, 49, 48], [53, 36, 38], [60, 36, 53], [36, 60, 48], [33, 36, 51], [51, 36, 48],
    [61, 62, 63], [27, 26, 62], [26, 23, 62], [64, 23, 25], [63, 62, 64], [62, 23, 64], [29, 64, 25], [65, 64, 29],
    [66, 67, 22], [66, 22, 32], [66, 32, 19], [21, 22, 67], [68, 67, 66], [18, 69, 66], [69, 68, 66], [18, 66, 19],
    [31, 69, 18], [30, 69, 31], [30, 70, 69], [70, 68, 69], [24, 21, 70], [21, 67, 70], [70, 67, 68], [30, 24, 70],
    [27, 62, 61], [27, 61, 57], [57, 61, 54], [65, 55, 54], [63, 65, 61], [61, 65, 54], [29, 55, 65], [63, 64, 65],
    [71, 53, 72], [71, 60, 53], [71, 49, 60], [52, 72, 53], [73, 71, 72], [50, 71, 74], [74, 71, 73], [50, 49, 71],
    [59, 50, 74], [58, 59, 74], [58, 74, 75], [75, 74, 73], [56, 75, 52], [52, 75, 72], [75, 73, 72], [58, 75, 56],
];

const TMPL_PILLAR_80T_VERTS: &[[f32; 3]] = &[
    [1.712601, -1.704880, -1.178692], [1.542122, -1.690567, -1.153316], [1.032776, -2.640579, -2.056194],
    [1.933266, -1.296982, -0.605274], [1.799095, -1.271896, -0.549038], [2.153816, -0.626389, -0.081417],
    [2.002419, -0.659225, -0.016903], [2.196007, 0.044662, 0.260830], [2.052299, -0.041367, 0.343861],
    [2.166252, 0.311325, 1.065395], [2.030464, 0.207840, 1.083431], [2.109566, 0.576492, 1.497227],
    [1.973503, 0.499405, 1.561443], [1.961418, 0.992355, 1.794552], [1.831993, 0.907700, 1.850063],
    [1.703339, 1.443741, 1.957088], [1.596336, 1.370193, 2.056194], [2.124199, 0.050797, -2.056194],
    [2.035896, 0.729477, -1.660061], [2.108833, 0.420700, -1.631748], [1.853920, -1.261063, -2.056194],
    [2.061989, 0.485367, -0.711460], [2.134972, 0.233170, -0.980465], [1.940514, 1.037552, 0.414120],
    [1.975182, 0.803452, -0.718548], [1.866951, 1.181686, 0.010609], [1.875877, 1.165268, 0.768070],
    [1.703323, 1.443741, 0.895222], [1.624008, 1.389206, -2.056194], [1.703323, 1.443741, -0.095860],
    [1.924889, 1.033340, -1.001705], [1.934715, 1.010452, -1.440617], [2.134972, 0.233170, -1.334423],
    [-1.232849, 2.580765, -1.178692], [-2.196007, 2.230698, -2.056194], [-1.280571, 2.416458, -1.153316],
    [-0.772957, 2.640579, -0.605274], [-0.797623, 2.506332, -0.549038], [-0.067871, 2.606155, -0.081417],
    [-0.152779, 2.476578, -0.016903], [0.573738, 2.405075, 0.260830], [0.441925, 2.301743, 0.343861],
    [0.812035, 2.281723, 1.065395], [0.666756, 2.192062, 1.083431], [1.039268, 2.133774, 1.497227],
    [0.918533, 2.034378, 1.561443], [1.374428, 1.846451, 1.794552], [1.249008, 1.755936, 1.850063],
    [0.553719, 2.335831, -2.056194], [0.893562, 2.188919, -1.631748], [1.155693, 2.010178, -1.660061],
    [-0.767860, 2.553635, -2.056194], [0.937141, 2.122025, -0.711460], [0.727844, 2.280533, -0.980465],
    [1.409126, 1.810745, 0.414120], [1.517319, 1.690384, 0.010609], [1.202988, 1.926987, -0.718548],
    [1.505203, 1.704605, 0.768070], [1.399590, 1.797653, -1.001705], [1.381744, 1.815018, -1.440617],
    [0.727844, 2.280533, -1.334423],
];
const TMPL_PILLAR_80T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 0], [4, 1, 0], [5, 6, 3], [6, 4, 3], [7, 8, 5], [8, 6, 5], [9, 10, 7],
    [10, 8, 7], [11, 12, 9], [12, 10, 9], [13, 14, 11], [14, 12, 11], [15, 16, 13], [16, 14, 13], [17, 18, 19],
    [2, 20, 0], [21, 7, 22], [23, 7, 24], [25, 23, 24], [7, 21, 24], [23, 11, 7], [26, 11, 23], [15, 13, 26],
    [13, 11, 26], [11, 9, 7], [15, 26, 27], [17, 28, 18], [28, 29, 30], [28, 30, 31], [29, 25, 30], [25, 24, 30],
    [22, 7, 5], [31, 18, 28], [32, 17, 19], [32, 22, 5], [3, 32, 5], [3, 17, 32], [0, 20, 3], [20, 17, 3],
    [33, 34, 35], [36, 33, 37], [37, 33, 35], [38, 36, 39], [39, 36, 37], [40, 38, 41], [41, 38, 39], [42, 40, 43],
    [43, 40, 41], [44, 42, 45], [45, 42, 43], [46, 44, 47], [47, 44, 45], [15, 46, 16], [16, 46, 47], [48, 49, 50],
    [34, 33, 51], [52, 53, 40], [54, 52, 40], [55, 52, 54], [55, 56, 52], [54, 44, 57], [57, 46, 15], [57, 44, 46],
    [54, 40, 44], [44, 40, 42], [15, 27, 57], [48, 50, 28], [28, 58, 29], [28, 59, 58], [29, 58, 55], [55, 58, 56],
    [53, 38, 40], [59, 28, 50], [60, 49, 48], [53, 36, 38], [60, 36, 53], [36, 60, 48], [33, 36, 51], [51, 36, 48],
];

const TMPL_PILLAR_50T_A_VERTS: &[[f32; 3]] = &[
    [-0.914856, -0.297348, 0.039436], [-1.222656, -0.097397, 0.793587], [-1.374115, -0.096085, -0.039085],
    [-0.633728, -0.299820, 0.789810], [-0.985504, -0.099472, 1.236374], [0.016266, -0.108231, 1.758347],
    [0.014557, -0.305466, 1.059364], [0.014557, -0.305466, -1.041725], [-0.596954, -0.300125, -0.816010],
    [-0.722290, -0.007095, -1.437378], [-1.094543, -0.003830, -1.000160], [0.626038, -0.310806, -0.816002],
    [0.977356, -0.021927, -1.210747], [0.943939, -0.313583, 0.039436], [0.724701, -0.019730, -1.493179],
    [1.252991, -0.119003, 0.788177], [0.662842, -0.311142, 0.789810], [1.006226, -0.116867, 1.221474],
    [0.779907, -0.114883, 1.453346], [0.328644, -0.016281, -1.694664], [-0.406708, -0.104538, 1.665901],
    [-0.749176, -0.101547, 1.463661], [-1.286041, -0.096848, -0.610573], [-0.305817, -0.010727, -1.716515],
    [0.016266, -0.013535, -1.758347], [1.278931, -0.119247, -0.726822], [1.374115, -0.120071, -0.045769],
    [0.433685, -0.111862, 1.687553], [-1.295624, 0.220657, 0.060051], [0.895844, 0.201553, 1.337410],
    [0.019043, 0.209183, 1.758347], [-0.403931, 0.212875, 1.665901], [-0.864563, 0.216904, 1.350014],
    [-1.091797, 0.313583, -1.000160], [0.974854, 0.295547, -1.211639], [1.316315, 0.197891, 0.054008],
    [0.436432, 0.205551, 1.687553],
];
const TMPL_PILLAR_50T_A_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 0], [5, 3, 6], [7, 8, 9], [8, 10, 9], [11, 12, 13], [11, 14, 12], [13, 15, 16],
    [16, 17, 18], [5, 6, 16], [7, 19, 11], [20, 3, 5], [21, 4, 3], [20, 21, 3], [4, 1, 0], [8, 0, 10],
    [0, 22, 10], [7, 9, 23], [24, 19, 7], [24, 7, 23], [19, 14, 11], [12, 25, 13], [13, 26, 15], [13, 25, 26],
    [15, 17, 16], [27, 5, 16], [16, 18, 27], [0, 2, 22], [2, 1, 28], [18, 17, 29], [30, 31, 20], [20, 5, 30],
    [4, 21, 32], [31, 32, 21], [21, 20, 31], [32, 28, 1], [1, 4, 32], [10, 22, 33], [25, 12, 34], [15, 26, 35],
    [25, 35, 26], [35, 25, 34], [15, 29, 17], [29, 15, 35], [36, 30, 5], [5, 27, 36], [18, 36, 27], [36, 18, 29],
    [28, 33, 22], [22, 2, 28],
];

const TMPL_PILLAR_50T_B_VERTS: &[[f32; 3]] = &[
    [-0.304504, 1.308563, -0.535763], [-0.199142, 1.075256, -1.285404], [-0.741043, 1.261841, -0.728230],
    [0.288971, 1.104218, -0.958553], [0.202911, 0.936829, -1.495777], [1.201889, 0.592834, -1.347683],
    [0.900070, 0.893799, -0.810246], [-0.189468, 1.268951, 0.805264], [-0.516998, 1.381714, 0.296329],
    [-0.992249, 1.348358, 0.704388], [-1.036163, 1.363464, 0.164059], [0.372147, 1.075562, 0.967083],
    [0.360977, 0.882385, 1.462345], [1.046860, 0.843231, 0.483700], [0.030823, 0.996063, 1.540920],
    [1.597916, 0.456482, 0.076557], [1.231613, 0.779633, -0.247425], [1.643219, 0.440887, -0.391926],
    [1.598923, 0.456146, -0.694340], [-0.361603, 1.131195, 1.478619], [0.846436, 0.715240, -1.508595],
    [0.492584, 0.837067, -1.540920], [-0.973358, 1.341827, -0.240513], [-0.834213, 1.293945, 1.147434],
    [-0.621735, 1.220764, 1.356258], [0.831177, 0.720490, 1.255657], [1.253540, 0.575073, 0.784206],
    [1.468643, 0.501007, -1.064327], [-1.241623, -0.605042, -0.747326], [1.014023, -1.381714, -0.527523],
    [0.594833, -1.237366, -1.332073], [0.239380, -1.114990, -1.492985], [-0.259308, -0.943268, -1.502743],
    [-1.643219, -0.466736, 0.179661], [-0.032578, -0.313751, 1.475727], [0.654190, -1.257812, 0.689877],
    [0.861588, -1.329224, -1.048717],
];
const TMPL_PILLAR_50T_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 0], [5, 3, 6], [7, 8, 9], [8, 10, 9], [11, 12, 13], [11, 14, 12], [13, 15, 16],
    [16, 17, 18], [5, 6, 16], [7, 19, 11], [20, 3, 5], [21, 4, 3], [20, 21, 3], [4, 1, 0], [8, 0, 10],
    [0, 22, 10], [7, 9, 23], [24, 19, 7], [24, 7, 23], [19, 14, 11], [12, 25, 13], [13, 26, 15], [13, 25, 26],
    [15, 17, 16], [27, 5, 16], [16, 18, 27], [0, 2, 22], [2, 1, 28], [18, 17, 29], [30, 31, 20], [20, 5, 30],
    [4, 21, 32], [31, 32, 21], [21, 20, 31], [32, 28, 1], [1, 4, 32], [10, 22, 33], [25, 12, 34], [15, 26, 35],
    [25, 35, 26], [35, 25, 34], [15, 29, 17], [29, 15, 35], [36, 30, 5], [5, 27, 36], [18, 36, 27], [36, 18, 29],
    [28, 33, 22], [22, 2, 28],
];

const TMPL_PILLAR_70T_MENU_VERTS: &[[f32; 3]] = &[
    [1.565475, -0.618374, -0.700976], [1.475662, -0.670647, -0.685564], [1.397247, -1.057194, -1.234039],
    [1.481155, -0.348282, -1.234039], [1.495407, -0.355644, -0.335558], [1.196426, 0.420662, 0.173496],
    [1.154892, 0.327785, 0.223938], [1.409256, 0.072029, -0.034410], [1.345352, 0.002941, 0.004782],
    [1.088715, 0.542999, 0.662254], [1.057190, 0.444183, 0.673208], [0.927261, 0.569420, 0.963592],
    [0.968094, 0.655193, 0.924580], [0.732025, 0.766907, 1.122057], [1.158554, 0.398689, -1.234039],
    [0.878143, 0.705658, -0.993398], [1.022018, 0.577423, -0.976200], [0.443298, 0.890434, -1.234039],
    [0.976181, 0.593277, -0.417148], [1.100372, 0.493210, -0.580561], [0.723343, 0.825729, 0.266617],
    [0.822159, 0.721313, -0.421449], [0.636505, 0.871819, 0.021493], [0.449966, 0.908264, 1.234039],
    [0.646667, 0.866768, 0.481636], [0.463776, 0.945206, 0.558875], [0.463776, 0.945206, -0.043185],
    [0.717041, 0.818184, -0.593463], [0.729889, 0.810226, -0.860092], [1.100372, 0.493210, -0.795584],
    [-1.393494, 0.487934, -0.700976], [-1.565475, 0.021149, -1.234039], [-1.359985, 0.389557, -0.685564],
    [-1.152649, 0.636459, -1.234039], [-1.168228, 0.640251, -0.335558], [-0.822632, 0.906494, -0.034410],
    [-0.819733, 0.812431, 0.004782], [-0.462875, 0.932648, 0.223938], [-0.271729, 1.051643, 0.662254],
    [-0.433289, 1.029987, 0.173496], [-0.312775, 0.956398, 0.673208], [-0.132553, 0.965668, 0.963592],
    [-0.107101, 1.057194, 0.924580], [0.144348, 0.986626, 1.122057], [-0.419128, 0.988564, -1.234039],
    [-0.198822, 1.033875, -0.976200], [-0.006104, 1.036263, -0.993398], [-0.153824, 1.015770, -0.417148],
    [-0.313202, 1.021721, -0.580561], [0.189499, 1.025322, 0.266617], [0.285278, 1.003143, 0.021493],
    [0.046417, 1.011353, -0.421449], [0.274292, 1.005997, 0.481636], [0.189316, 1.015495, -0.593463],
    [0.174377, 1.017914, -0.860092], [-0.313202, 1.021721, -0.795584],
];
const TMPL_PILLAR_70T_MENU_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 1, 0], [5, 6, 7], [7, 8, 4], [6, 8, 7], [9, 10, 5], [11, 10, 9],
    [10, 6, 5], [12, 11, 9], [13, 11, 12], [14, 15, 16], [14, 17, 15], [18, 5, 19], [19, 5, 7], [20, 5, 21],
    [20, 12, 5], [5, 18, 21], [22, 20, 21], [12, 9, 5], [23, 13, 24], [24, 12, 20], [13, 12, 24], [23, 24, 25],
    [17, 26, 27], [26, 22, 27], [17, 27, 28], [22, 21, 27], [28, 15, 17], [29, 19, 7], [4, 29, 7], [0, 3, 4],
    [29, 14, 16], [4, 14, 29], [3, 14, 4], [30, 31, 32], [31, 30, 33], [34, 30, 32], [35, 34, 36], [37, 35, 36],
    [38, 39, 40], [40, 39, 37], [41, 38, 40], [42, 38, 41], [43, 42, 41], [44, 45, 46], [44, 46, 17], [47, 48, 39],
    [39, 35, 37], [48, 35, 39], [48, 34, 35], [49, 47, 39], [50, 47, 49], [49, 39, 42], [50, 51, 47], [42, 39, 38],
    [52, 43, 23], [49, 42, 52], [52, 42, 43], [23, 25, 52], [17, 53, 26], [17, 54, 53], [26, 53, 50], [50, 53, 51],
    [54, 17, 46], [55, 34, 48], [30, 34, 33], [55, 45, 44], [34, 55, 44], [33, 34, 44],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn expand_template<F: Fn(Vec3) -> Vec3>(
        verts: &[[f32; 3]],
        tris: &[[u8; 3]],
        xform: F,
        swap_12: bool,
    ) -> Vec<Vertex> {
        let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };
        let mut out = Vec::with_capacity(tris.len() * 3);
        for tri in tris {
            for &c in &order {
                let p = xform(Vec3::from(verts[tri[c] as usize]));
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
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: bad vert count");
        let mut ctr = [0.0f64; 3];
        for v in verts {
            for ax in 0..3 {
                assert!(v.position[ax].is_finite(), "{label}: non-finite pos");
                assert!(v.normal[ax].is_finite(), "{label}: non-finite normal");
                ctr[ax] += v.position[ax] as f64;
            }
            let nl = Vec3::from(v.normal).length();
            assert!((nl - 1.0).abs() < 1e-2, "{label}: non-unit normal {nl}");
        }
        let inv = 1.0 / (verts.len() as f64);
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
            let avg_n = Vec3::from(tri[0].normal)
                + Vec3::from(tri[1].normal)
                + Vec3::from(tri[2].normal);
            if gn.dot(avg_n) <= 0.0 {
                flipped += 1;
            }
        }
        (vol6, flipped)
    }

    #[test]
    fn texture_matchers_accept_targets_and_reject_overlays() {
        assert!(is_con_padvis_texture("concile/con_padvis.gf"));
        assert!(is_con_padvis_texture("CONCILE\\CON_PADVIS.TGA"));
        assert!(!is_con_padvis_texture("concile/con_padvis2.gf"));

        assert!(is_con_bouncer_texture("concile/con_bouncer.gf"));
        assert!(!is_con_bouncer_texture("concile/con_bouncerad.gf"));

        assert!(is_ptz_woobler_texture("templeptz/ptz_woobler.gf"));
        assert!(is_ptz_woobler_texture("TEMPLEPTZ\\PTZ_WOOBLER.TGA"));

        assert!(is_con_jump_texture("concile/con_jump.gf"));
        assert!(!is_con_jump_texture("concile/con_jumpad.gf"));

        assert!(is_con_porte_texture("concile/con_porte.gf"));
        assert!(!is_con_porte_texture("concile/con_porte02.gf"));

        assert!(is_ptz_pillar_texture("templeptz/ptz_pillar.gf"));
        assert!(is_ptz_pillar_texture("templeptz/ptzblue_pillar.gf"));
        assert!(is_ptz_pillar_texture("TEMPLEPTZ\\PTZBLUE_PILLAR.TGA"));
        assert!(!is_ptz_pillar_texture("templeptz/ptz_door2.gf"));
    }

    #[test]
    fn all_12_baked_objs_are_watertight_manifold_with_unit_normals_and_valid_uvs() {
        prewarm();
        let meshes = parsed_meshes();
        let specs = [
            ("w5b_padvis_mushroom", KitMesh::PadvisMushroom, 600usize, 3200usize),
            ("w5b_padvis_stem", KitMesh::PadvisStem, 400, 2400),
            ("w5b_bouncer_base", KitMesh::BouncerBase, 300, 2000),
            ("w5b_bouncer_ring", KitMesh::BouncerRing, 400, 2400),
            ("w5b_jump_plinth_sq", KitMesh::JumpPlinthSq, 400, 2600),
            ("w5b_jump_tablet_wall", KitMesh::JumpTabletWall, 300, 2400),
            ("w5b_con_porte", KitMesh::ConPorte, 600, 3200),
            ("w5b_pillar_crown", KitMesh::PillarCrown, 500, 3200),
            ("w5b_pillar_corner", KitMesh::PillarCorner, 500, 3200),
            ("w5b_pillar_oculus", KitMesh::PillarOculus, 300, 2400),
            ("w5b_pillar_tunnel", KitMesh::PillarTunnel, 400, 2600),
            ("w5b_pillar_menu_crown", KitMesh::PillarMenuCrown, 400, 2800),
        ];

        for (name, kind, lo_t, hi_t) in specs {
            let mesh = meshes.get(kind);
            let nt = mesh.tris.len();
            assert!((lo_t..=hi_t).contains(&nt), "{name}: tris {nt} outside [{lo_t}..={hi_t}]");

            for &n in &mesh.normals {
                assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{name}: bad normal");
            }
            for &uv in &mesh.uvs {
                assert!(
                    uv[0].is_finite()
                        && uv[1].is_finite()
                        && (-1e-4..=1.0001).contains(&uv[0])
                        && (-1e-4..=1.0001).contains(&uv[1]),
                    "{name}: UV out of bounds {uv:?}"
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
                let p = [
                    mesh.positions[tri[0].0],
                    mesh.positions[tri[1].0],
                    mesh.positions[tri[2].0],
                ];
                let c0 = [p[0].x as f64 - ctr[0], p[0].y as f64 - ctr[1], p[0].z as f64 - ctr[2]];
                let c1 = [p[1].x as f64 - ctr[0], p[1].y as f64 - ctr[1], p[1].z as f64 - ctr[2]];
                let c2 = [p[2].x as f64 - ctr[0], p[2].y as f64 - ctr[1], p[2].z as f64 - ctr[2]];
                vol6_c += c0[0] * (c1[1] * c2[2] - c1[2] * c2[1])
                    + c0[1] * (c1[2] * c2[0] - c1[0] * c2[2])
                    + c0[2] * (c1[0] * c2[1] - c1[1] * c2[0]);
                let gn = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(gn.length_squared() > 1e-12, "{name}: degenerate tri");
                let avg_n =
                    mesh.normals[tri[0].2] + mesh.normals[tri[1].2] + mesh.normals[tri[2].2];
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
    fn all_baked_pbr_and_woobler_atlases_have_valid_channels_and_targeted_emissive() {
        prewarm();
        let atlases = baked_atlases();
        let expected_len = (ATLAS_SIZE * ATLAS_SIZE * 4) as usize;

        // 1. Standard opaque PBR atlases
        for (label, alb, pbr, max_emit_frac, expect_metallic) in [
            ("w5b_padvis", &atlases.padvis_albedo_mips[0], &atlases.padvis_pbr_mips[0], 0.45f64, false),
            ("w5b_bouncer", &atlases.bouncer_albedo_mips[0], &atlases.bouncer_pbr_mips[0], 0.95, false),
            ("w5b_con_jump", &atlases.con_jump_albedo_mips[0], &atlases.con_jump_pbr_mips[0], 0.0, false),
            ("w5b_con_porte", &atlases.con_porte_albedo_mips[0], &atlases.con_porte_pbr_mips[0], 0.25, false),
            ("w5b_ptz_pillar", &atlases.ptz_pillar_albedo_mips[0], &atlases.ptz_pillar_pbr_mips[0], 0.40, true),
        ] {
            assert_eq!(alb.len(), expected_len, "{label} albedo size");
            assert_eq!(pbr.len(), expected_len, "{label} pbr size");
            let (mut a_min, mut a_max, mut nonzero_a) = (255u8, 0u8, 0usize);
            for px in alb.chunks_exact(4) {
                a_min = a_min.min(px[3]);
                a_max = a_max.max(px[3]);
                if px[3] > 0 {
                    nonzero_a += 1;
                }
            }
            if max_emit_frac == 0.0 {
                assert_eq!(a_max, 0, "{label}: stone plinth albedo.a must be strictly 0");
            } else {
                let frac = nonzero_a as f64 / (ATLAS_SIZE * ATLAS_SIZE) as f64;
                assert!(a_min == 0 && a_max >= 32, "{label}: expected targeted glow a={a_min}..{a_max}");
                assert!(
                    frac <= max_emit_frac,
                    "{label}: emissive must stay targeted (frac={frac:.3} > {max_emit_frac})"
                );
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
            assert!(nx_hi - nx_lo >= 60, "{label}: flat normal X {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 60, "{label}: flat normal Y {ny_lo}..{ny_hi}");
            assert!(r_hi - r_lo >= 40, "{label}: flat roughness {r_lo}..{r_hi}");
            if expect_metallic {
                assert!(m_lo <= 20 && m_hi >= 180, "{label}: expected bronze metallic contrast {m_lo}..{m_hi}");
            }
        }

        // 2. Translucent cyan hover canopy (`w5b_bouncer_hover_{albedo,pbr}.png`)
        {
            let alb = &atlases.bouncer_hover_albedo_mips[0];
            let pbr = &atlases.bouncer_hover_pbr_mips[0];
            assert_eq!(alb.len(), expected_len);
            assert_eq!(pbr.len(), expected_len);
            let min_a = alb.chunks_exact(4).map(|px| px[3]).min().unwrap_or(255);
            let max_a = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
            assert!(min_a <= 190 && max_a <= 245, "bouncer_hover translucency {min_a}..{max_a}");
            let glow_tagged = pbr.chunks_exact(4).filter(|px| px[3] < 12).count();
            assert!(glow_tagged > 0, "bouncer_hover pbr must carry installed_albedo_mode glow crests");
        }

        // 3. Additive cosmic bounce rings (`w5b_woobler_albedo.png`)
        {
            let alb = &atlases.woobler_albedo_mips[0];
            assert_eq!(alb.len(), expected_len);
            let min_a = alb.chunks_exact(4).map(|px| px[3]).min().unwrap_or(255);
            let max_a = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
            assert!(min_a <= 16 && max_a >= 180, "woobler additive alpha range {min_a}..{max_a}");
        }
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_flip_for_all_20_templates() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 0.87, -0.14, 0.09);
        let scale = Vec3::new(1.18, 0.91, 1.12);
        let mirror = Vec3::new(-1.07, 0.94, 1.05);
        let trans = Vec3::new(-24.5, 61.3, 18.2);

        for tmpl in KitTemplate::ALL {
            let fam = match tmpl {
                KitTemplate::PadvisMushroom | KitTemplate::PadvisStem => PropFamily::Padvis,
                KitTemplate::BouncerBase | KitTemplate::BouncerRing => PropFamily::Bouncer,
                KitTemplate::Jump25v36t
                | KitTemplate::Jump33v56t
                | KitTemplate::Jump49v88t
                | KitTemplate::Jump41v72t
                | KitTemplate::Jump22v30t
                | KitTemplate::Jump19v34tA
                | KitTemplate::Jump19v34tB
                | KitTemplate::Jump19v31t => PropFamily::Jump,
                KitTemplate::Porte98tA | KitTemplate::Porte98tB | KitTemplate::Porte97t => {
                    PropFamily::Porte
                }
                KitTemplate::Pillar128t
                | KitTemplate::Pillar80t
                | KitTemplate::Pillar50tA
                | KitTemplate::Pillar50tB
                | KitTemplate::Pillar70tMenu => PropFamily::Pillar,
            };
            let (tv, tt) = tmpl.data();
            let wind = tmpl.material_for(fam).vertex_wind();

            // 1. Direct non-uniform scale + rotation + translation
            let dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let (mt, fit) = match_template(fam, &dst).expect("transformed fit");
            assert_eq!(mt, tmpl);
            assert!(fit.norm_rms < 1e-4, "{tmpl:?} rms={}", fit.norm_rms);
            let mut out = Vec::new();
            append_transformed_mesh(&mut out, mt.mesh(), &fit, [1.0; 4], wind);
            let (vol6, flipped) = audit_verts_mesh("xform", &out);
            assert!(vol6 > 0.0 && flipped == 0, "{tmpl:?} vol6={vol6} flipped={flipped}");

            // 2. Mirrored (`det < 0`) with both direct `[0,1,2]` and swapped `[0,2,1]` winding
            for swap_12 in [false, true] {
                let dst_m = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mt_m, fit_m) = match_template(fam, &dst_m).expect("mirrored fit");
                assert_eq!(mt_m, tmpl);
                assert!(fit_m.det < 0.0, "{tmpl:?} expected negative det");
                let mut out_m = Vec::new();
                append_transformed_mesh(&mut out_m, mt_m.mesh(), &fit_m, [1.0; 4], wind);
                let (vol6_m, flipped_m) = audit_verts_mesh("mirrored", &out_m);
                assert!(
                    vol6_m > 0.0 && flipped_m == 0,
                    "{tmpl:?} mir swap={swap_12} vol6={vol6_m} flipped={flipped_m}"
                );
            }
        }
    }

    #[test]
    fn live_campaign_levels_intro17_intro20_flash10_flash30_and_menu00_upgrade_cleanly() {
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

        let is_w5b_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_w5b_procedural_albedo_path(&t.path))
            })
        };
        let reset_w5b_upgrades = |scene: &mut LevelSceneData| -> usize {
            let mut already = 0usize;
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_w5b_mat(scene, d.material) {
                    already += 1;
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_w5b_mat(scene, mi)) {
                    already += 1;
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                let orig_is_w5b = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers.first().and_then(|l| scene.textures.get(l.texture)).is_some_and(|t| {
                        is_con_padvis_texture(&t.path)
                            || is_con_bouncer_texture(&t.path)
                            || is_ptz_woobler_texture(&t.path)
                            || is_con_jump_texture(&t.path)
                            || is_con_porte_texture(&t.path)
                            || is_ptz_pillar_texture(&t.path)
                    })
                });
                if orig_is_w5b && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
            already
        };

        let run_level = |name: &str| -> (LevelSceneData, FairyTempleUpgradeStats) {
            let lvl = r3_data::level::Level::load(&dir, name)
                .unwrap_or_else(|e| panic!("load {name}: {e}"));
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl)
                .unwrap_or_else(|e| panic!("geo {name}: {e}"));
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            // Works both when `LevelSceneData::build` already wired `upgrade_fairy_temple_wave5`
            // (verifying immediate idempotency, then resetting to collect exact stats) and standalone.
            let first = upgrade_fairy_temple_wave5_with_stats(&mut scene);
            let st = if first.draws_upgraded == 0 {
                assert!(
                    reset_w5b_upgrades(&mut scene) >= 1,
                    "{name}: expected auto-upgraded W5-B draws in LevelSceneData::build"
                );
                upgrade_fairy_temple_wave5_with_stats(&mut scene)
            } else {
                first
            };
            // Verify strict whole-scene idempotency on second call!
            let draws_before = scene.draws.len();
            let verts_before = scene.vertices.len();
            let mats_before = scene.materials.len();
            upgrade_fairy_temple_wave5(&mut scene);
            assert_eq!(scene.draws.len(), draws_before, "{name}: idempotency draws.len()");
            assert_eq!(scene.vertices.len(), verts_before, "{name}: idempotency vertices.len()");
            assert_eq!(scene.materials.len(), mats_before, "{name}: idempotency materials.len()");
            assert_eq!(
                upgrade_fairy_temple_wave5_with_stats(&mut scene).draws_upgraded,
                0,
                "{name}: idempotency stats.draws_upgraded == 0"
            );
            (scene, st)
        };

        // 1. Intro_17: 3× Form 1 full mushroom Vortex Screws (0 bare stems!) + 6 wall jump tablets
        {
            let (_scene, st) = run_level("intro_17");
            assert_eq!(st.padvis_mushrooms, 3, "Intro_17 must upgrade all 3 mushroom screws");
            assert_eq!(st.padvis_stems, 0, "Intro_17 must have 0 bare auger stems");
            assert_eq!(st.jump_wall_tablets, 6, "Intro_17 wall jump tablets");
            assert!(st.hybrid_draws >= 1, "Intro_17 node 114 hybrid jump draw");
        }

        // 2. intro_20: 5× Form 2 bare helical stems (0 mushroom caps!), 12+12 bouncer pads,
        //    24 spiral-rune plinths, 12 monumental portal doorways!
        {
            let (scene, st) = run_level("intro_20");
            assert_eq!(st.padvis_mushrooms, 0, "intro_20 must STRICTLY emit NO mushroom caps!");
            assert_eq!(st.padvis_stems, 5, "intro_20 must upgrade all 5 bare auger stems");
            assert_eq!(st.bouncer_bases, 12, "intro_20 bouncer emerald bases");
            assert_eq!(st.bouncer_rings, 12, "intro_20 bouncer translucent cyan hover canopies");
            assert_eq!(st.jump_plinths, 24, "intro_20 spiral-rune stone plinths");
            assert_eq!(st.porte_doorways, 12, "intro_20 monumental portal doorways");
            assert!(st.hybrid_draws >= 5, "intro_20 hybrid draws preserving irregular slabs");
            // Verify translucent hover canopy material routes to `Blend::Alpha` + `wind.y == 1.0`.
            let hover_draw = scene
                .draws
                .iter()
                .find(|d| {
                    d.modern_material.is_some_and(|mi| {
                        scene.materials[mi]
                            .layers
                            .first()
                            .and_then(|l| scene.textures.get(l.texture))
                            .is_some_and(|t| t.path == BOUNCER_HOVER_ALBEDO_TEX_PATH)
                    })
                })
                .expect("intro_20 bouncer hover draw");
            let hm = &scene.materials[hover_draw.modern_material.unwrap()];
            assert!(!hm.additive && !hm.receives_shadow && hm.layer0_op == 3);
            let mv = hover_draw.modern_vertices.clone().unwrap();
            assert!((scene.vertices[mv.start as usize].wind[1] - 1.0).abs() < 1e-6);
        }

        // 3. flash_10: 4+4 additive cosmic woobler rings + 8 crowns + 5 oculi + 2 tunnels
        {
            let (scene, st) = run_level("flash_10");
            assert_eq!(st.woobler_bases, 4, "flash_10 woobler golden starburst bases");
            assert_eq!(st.woobler_rings, 4, "flash_10 woobler cosmic hover rings");
            assert_eq!(st.pillar_crowns, 8, "flash_10 ptz_pillar crowns");
            assert_eq!(st.pillar_oculi, 5, "flash_10 ptz_pillar oculus rings");
            assert_eq!(st.pillar_tunnels, 2, "flash_10 ptz_pillar vaulted bronze tunnels");
            // Verify woobler preserves `additive = true`.
            let has_additive_woobler = scene.materials.iter().any(|m| {
                m.additive
                    && m.layers
                        .first()
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| t.path == WOOBLER_ALBEDO_TEX_PATH)
            });
            assert!(has_additive_woobler, "flash_10 ptz_woobler must preserve additive = true");
        }

        // 4. Flash_30 (`ptzblue_pillar.gf`): 2 crowns + 6 corner spandrels + 8 oculi + 1 tunnel
        {
            let (_scene, st) = run_level("flash_30");
            assert_eq!(st.pillar_crowns, 2, "Flash_30 ptzblue_pillar crowns");
            assert_eq!(st.pillar_corners, 6, "Flash_30 ptzblue_pillar 90-deg corner spandrels");
            assert_eq!(st.pillar_oculi, 8, "Flash_30 ptzblue_pillar oculus rings");
            assert_eq!(st.pillar_tunnels, 1, "Flash_30 ptzblue_pillar vaulted tunnel");
        }

        // 5. menu_00 (`ptz_pillar.gf`): 2 menu Art-Nouveau crystal-orb pediments
        {
            let (_scene, st) = run_level("menu_00");
            assert_eq!(st.pillar_menu_crowns, 2, "menu_00 ptz_pillar menu crowns");
            assert_eq!(st.draws_upgraded, 1);
            assert_eq!(st.hybrid_draws, 0);
        }
    }
}
