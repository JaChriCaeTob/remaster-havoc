//! High-fidelity Cycles-baked **Wave 5 Track W5-C1 World Setpieces Kit** (`world_props_wave5`):
//! upgrades iconic Razoff's Mansion, Bog of Murk, and Alpine Summit architectural & SPO props
//! across `swamp_50`, `swamp_60`, `swamp_81`, `swamp_83`, `raz_map`, `mount_4x`, and `mount_50`:
//!
//! 1. **`maraisbego/raz_oven.gf`** (`swamp_50` + `raz_map`, 10 draws):
//!    Gothic terracotta-brick & carved limestone fireplaces (`4× 341t`), asymmetrical curio hearth
//!    cabinets (`6× 325t`, `6× 48t` doorframes, `6× 24t` brass knobs), and fluted mahogany library
//!    bookcases (`22× 178t`, `22× 10t` open backboxes, `44× 12t` shelves framing `mar_book2`).
//! 2. **`maraisbego/raz_weapons.gf`** (`swamp_50`, 2 draws):
//!    4-gun Gothic hunting rack (rifle, scoped telescope rifle with glowing cyan glass lens in
//!    `albedo.a`, flared blunderbuss, side-by-side double-barrel shotgun).
//! 3. **`maraisbego/mar_miror.gf`** (`swamp_60` `node=152`, 1 draw — **STRICTLY `mar_miror.gf` ONLY**):
//!    Bégoniax's monumental `14.8m` carved dark-oak cheval mirror with riveted verdigris-copper
//!    corner plates, forged brass pivots & hollow oval center preserving `mar_mirora`/`mar_mirorb`
//!    reflections 100% untouched!
//! 4. **`maraisbego/mar_book2.gf`** (`swamp_50` + `swamp_60` + `raz_map`, 11 draws, 598 grimoires!):
//!    Lean multi-color antique leather grimoires (`563× 8t/10t` -> crimson, olive, plum gold-tooled
//!    spines, `~44–64` tris each) + `35×` ornate gold-clasped hero grimoires (`40t/46t/48t/58t`).
//! 5. **`maraisbego/mar_boxgag.gf`** (20 draws) & **`maraisbego/mar_dirigible.gf`** (22 draws)
//!    across `swamp_81` & `swamp_83`:
//!    Mossy cross-braced oak crates (`10× 108t`), pentagonal vat pedestals (`12× 11t`), fence posts
//!    (`4× 26t`), bamboo bog lanterns (`16× 46t`) & oxidized copper caps (`16× 18t`), crooked
//!    copper lamppost stands (`12× 54t`, `12× 7t` lids, `12× 8t` spouts), and bubbling purple
//!    plum-juice bronze vats (`24× 4t` with subtle purple emissive ONLY on the bubbling dome!).
//!    Alpha-cutout hanging pennants & ropes are preserved untouched via the hybrid CC emitter.
//! 6. **`mountain/mo_telef1.gf`** (`mount_4x`, 12 draws):
//!    Snow-draped braided wicker ski-lift gondolas (`4× 397t`), bolted cast-iron pulley trolleys
//!    (`4× 52t`), stitched Hoodlum canvas awnings (`3× 13t`), cast-iron cable drums (`6× 144t/62t`),
//!    rope-lashed timber X-braces (`21× 54t/53t`), and snow-topped pylon crossbeams (`8× 20t`).
//! 7. **`mountain/snowman.gf`** (`mount_50`, 22 draws):
//!    Glossy 2-hole coat buttons (`32× 18t`), spiral-stitched patched Hoodlum burlap hats (`6× 56t`),
//!    gnarled twig arms (`9× 61t` + `6× 51t`) & smiles (`6× 4t`), carved carrot noses (`5× 20t`),
//!    blunderbuss brass funnels (`3× 41t`), and bundled straw/wooden stocks (`2× 52t`).
//!
//! ### Four Dedicated 1024×1024 Cycles OptiX PBR Atlases
//! - `w5c1_razoff_hearth_{albedo,pbr}.png`    (emissive `albedo.a > 0` ONLY on cyan telescope lens)
//! - `w5c1_mirror_grimoires_{albedo,pbr}.png` (strictly `albedo.a == 0` non-emissive)
//! - `w5c1_bog_outpost_{albedo,pbr}.png`      (emissive `albedo.a > 0` ONLY on bubbling plum juice)
//! - `w5c1_alpine_summit_{albedo,pbr}.png`    (strictly `albedo.a == 0` non-emissive)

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

// --- Kit 1: Razoff's Mansion Hearth, Bookcases & Trophy Weapons ---
const RAZ_OVEN_FIREPLACE_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_fireplace.obj");
const RAZ_OVEN_CABINET_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_cabinet.obj");
const RAZ_OVEN_BOOKCASE_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_bookcase.obj");
const RAZ_OVEN_BACKBOX_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_backbox.obj");
const RAZ_OVEN_SHELF_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_shelf.obj");
const RAZ_OVEN_DOORFRAME_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_doorframe.obj");
const RAZ_OVEN_KNOB_OBJ: &str = include_str!("../../assets/w5c1_raz_oven_knob.obj");
const RAZ_WEAPONS_OBJ: &str = include_str!("../../assets/w5c1_raz_weapons.obj");

const HEARTH_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c1_razoff_hearth_albedo.png");
const HEARTH_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c1_razoff_hearth_pbr.png");

// --- Kit 2: Bégoniax's Monumental Cheval Mirror & Antique Leather Grimoires ---
const MAR_MIROR_OBJ: &str = include_str!("../../assets/w5c1_mar_miror.obj");
const BOOK_LEAN_CRIMSON_OBJ: &str = include_str!("../../assets/w5c1_book_lean_crimson.obj");
const BOOK_LEAN_OLIVE_OBJ: &str = include_str!("../../assets/w5c1_book_lean_olive.obj");
const BOOK_LEAN_PLUM_OBJ: &str = include_str!("../../assets/w5c1_book_lean_plum.obj");
const BOOK_ORNATE_GOLD_OBJ: &str = include_str!("../../assets/w5c1_book_ornate_gold.obj");

const MIRROR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c1_mirror_grimoires_albedo.png");
const MIRROR_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c1_mirror_grimoires_pbr.png");

// --- Kit 3: Bog of Murk Crates, Hoodlum Bamboo Lanterns & Plum-Juice Vats ---
const BOXGAG_CRATE_OBJ: &str = include_str!("../../assets/w5c1_boxgag_crate.obj");
const BOXGAG_VATBOX_OBJ: &str = include_str!("../../assets/w5c1_boxgag_vatbox.obj");
const BOXGAG_POST_OBJ: &str = include_str!("../../assets/w5c1_boxgag_post.obj");
const DIRIG_LANTERN_OBJ: &str = include_str!("../../assets/w5c1_dirig_lantern.obj");
const DIRIG_CAP_OBJ: &str = include_str!("../../assets/w5c1_dirig_cap.obj");
const DIRIG_STAND_OBJ: &str = include_str!("../../assets/w5c1_dirig_stand.obj");
const DIRIG_LID_OBJ: &str = include_str!("../../assets/w5c1_dirig_lid.obj");
const DIRIG_SPOUT_OBJ: &str = include_str!("../../assets/w5c1_dirig_spout.obj");
const DIRIG_PLUM_VAT_OBJ: &str = include_str!("../../assets/w5c1_dirig_plum_vat.obj");

const BOG_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c1_bog_outpost_albedo.png");
const BOG_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c1_bog_outpost_pbr.png");

// --- Kit 4: Alpine Summit Ski-Lift Gondolas, Pylons & Snowman Accessories ---
const TELEF_GONDOLA_OBJ: &str = include_str!("../../assets/w5c1_telef_gondola.obj");
const TELEF_TROLLEY_OBJ: &str = include_str!("../../assets/w5c1_telef_trolley.obj");
const TELEF_DRUM_OBJ: &str = include_str!("../../assets/w5c1_telef_drum.obj");
const TELEF_XBRACE_OBJ: &str = include_str!("../../assets/w5c1_telef_xbrace.obj");
const TELEF_BEAM_OBJ: &str = include_str!("../../assets/w5c1_telef_beam.obj");
const TELEF_AWNING_OBJ: &str = include_str!("../../assets/w5c1_telef_awning.obj");
const SNOWMAN_BUTTON_OBJ: &str = include_str!("../../assets/w5c1_snowman_button.obj");
const SNOWMAN_HAT_OBJ: &str = include_str!("../../assets/w5c1_snowman_hat.obj");
const SNOWMAN_ARM1_OBJ: &str = include_str!("../../assets/w5c1_snowman_arm1.obj");
const SNOWMAN_ARM2_OBJ: &str = include_str!("../../assets/w5c1_snowman_arm2.obj");
const SNOWMAN_CARROT_OBJ: &str = include_str!("../../assets/w5c1_snowman_carrot.obj");
const SNOWMAN_SMILE_OBJ: &str = include_str!("../../assets/w5c1_snowman_smile.obj");
const SNOWMAN_FUNNEL_OBJ: &str = include_str!("../../assets/w5c1_snowman_funnel.obj");
const SNOWMAN_STOCK_OBJ: &str = include_str!("../../assets/w5c1_snowman_stock.obj");

const ALPINE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c1_alpine_summit_albedo.png");
const ALPINE_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c1_alpine_summit_pbr.png");

const ATLAS_SIZE: u32 = 1024;

const HEARTH_ALBEDO_TEX_PATH: &str = "procedural/w5c1_razoff_hearth_albedo.gf";
const HEARTH_PBR_TEX_PATH: &str = "procedural/w5c1_razoff_hearth_pbr.gf";
const MIRROR_ALBEDO_TEX_PATH: &str = "procedural/w5c1_mirror_grimoires_albedo.gf";
const MIRROR_PBR_TEX_PATH: &str = "procedural/w5c1_mirror_grimoires_pbr.gf";
const BOG_ALBEDO_TEX_PATH: &str = "procedural/w5c1_bog_outpost_albedo.gf";
const BOG_PBR_TEX_PATH: &str = "procedural/w5c1_bog_outpost_pbr.gf";
const ALPINE_ALBEDO_TEX_PATH: &str = "procedural/w5c1_alpine_summit_albedo.gf";
const ALPINE_PBR_TEX_PATH: &str = "procedural/w5c1_alpine_summit_pbr.gf";

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
const MAX_NORMALIZED_RMS: f64 = 0.085;
/// Minimum absolute affine linear determinant (`|det(A)|`) rejecting collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

/// Identifies `maraisbego/raz_oven.gf` / `.tga`.
pub(crate) fn is_raz_oven_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/raz_oven.gf") || matches_tail(path, "maraisbego/raz_oven.tga")
}

/// Identifies `maraisbego/raz_weapons.gf` / `.tga`.
pub(crate) fn is_raz_weapons_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/raz_weapons.gf")
        || matches_tail(path, "maraisbego/raz_weapons.tga")
}

/// Identifies **strictly** `maraisbego/mar_miror.gf` / `.tga` ONLY — NEVER matches
/// `mar_mirora.gf` or `mar_mirorb.gf` (Bégoniax's painted cottage/pitchfork reflection planes).
pub(crate) fn is_mar_miror_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/mar_miror.gf") || matches_tail(path, "maraisbego/mar_miror.tga")
}

/// Identifies `maraisbego/mar_book2.gf` / `.tga`.
pub(crate) fn is_mar_book2_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/mar_book2.gf") || matches_tail(path, "maraisbego/mar_book2.tga")
}

/// Identifies `maraisbego/mar_boxgag.gf` / `.tga`.
pub(crate) fn is_mar_boxgag_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/mar_boxgag.gf")
        || matches_tail(path, "maraisbego/mar_boxgag.tga")
}

/// Identifies `maraisbego/mar_dirigible.gf` / `.tga`.
pub(crate) fn is_mar_dirigible_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/mar_dirigible.gf")
        || matches_tail(path, "maraisbego/mar_dirigible.tga")
}

/// Identifies `mountain/mo_telef1.gf` / `.tga`.
pub(crate) fn is_mo_telef1_texture(path: &str) -> bool {
    matches_tail(path, "mountain/mo_telef1.gf") || matches_tail(path, "mountain/mo_telef1.tga")
}

/// Identifies `mountain/snowman.gf` / `.tga`.
pub(crate) fn is_snowman_texture(path: &str) -> bool {
    matches_tail(path, "mountain/snowman.gf") || matches_tail(path, "mountain/snowman.tga")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtlasKind {
    RazoffHearth,
    MirrorGrimoires,
    BogOutpost,
    AlpineSummit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropFamily {
    RazOven,
    RazWeapons,
    MarMiror,
    MarBook2,
    MarBoxgag,
    MarDirigible,
    MoTelef1,
    Snowman,
}

impl PropFamily {
    fn atlas(self) -> AtlasKind {
        match self {
            Self::RazOven | Self::RazWeapons => AtlasKind::RazoffHearth,
            Self::MarMiror | Self::MarBook2 => AtlasKind::MirrorGrimoires,
            Self::MarBoxgag | Self::MarDirigible => AtlasKind::BogOutpost,
            Self::MoTelef1 | Self::Snowman => AtlasKind::AlpineSummit,
        }
    }

    fn allows_cc_split(self) -> bool {
        !matches!(self, Self::RazWeapons | Self::MarMiror)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMesh {
    RazOvenFireplace,
    RazOvenCabinet,
    RazOvenBookcase,
    RazOvenBackbox,
    RazOvenShelf,
    RazOvenDoorframe,
    RazOvenKnob,
    RazWeapons,
    MarMiror,
    BookLeanCrimson,
    BookLeanOlive,
    BookLeanPlum,
    BookOrnateGold,
    BoxgagCrate,
    BoxgagVatbox,
    BoxgagPost,
    DirigLantern,
    DirigCap,
    DirigStand,
    DirigLid,
    DirigSpout,
    DirigPlumVat,
    TelefGondola,
    TelefTrolley,
    TelefDrum,
    TelefXBrace,
    TelefBeam,
    TelefAwning,
    SnowmanButton,
    SnowmanHat,
    SnowmanArm1,
    SnowmanArm2,
    SnowmanCarrot,
    SnowmanSmile,
    SnowmanFunnel,
    SnowmanStock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitTemplate {
    RazOvenFireplace,
    RazOvenCabinet,
    RazOvenBookcase,
    RazOvenBackbox,
    RazOvenShelf,
    RazOvenDoorframe,
    RazOvenKnob,
    RazWeapons,
    MarMiror,
    Book8C0,
    Book8C1,
    Book8C2,
    Book8C3,
    Book10C0,
    Book10C1,
    Book48C0,
    Book48C1,
    Book58C0,
    Book46C0,
    Book40C0,
    BoxgagCrate,
    BoxgagVatbox,
    BoxgagPost,
    DirigLantern,
    DirigCap,
    DirigStand,
    DirigLid,
    DirigSpout,
    DirigVatC1,
    DirigVatC2,
    TelefGondola,
    TelefTrolley,
    TelefAwning,
    TelefDrum144,
    TelefDrum62,
    TelefXBrace54,
    TelefXBrace53,
    TelefBeamC0,
    TelefBeamC1,
    SnowmanArm1,
    SnowmanArm2,
    SnowmanSmile,
    SnowmanButton,
    SnowmanHat,
    SnowmanHatC1,
    SnowmanCarrotC0,
    SnowmanCarrotC1,
    SnowmanFunnel,
    SnowmanStock,
}

impl KitTemplate {
    #[cfg(test)]
    const ALL: [KitTemplate; 49] = [
        Self::RazOvenFireplace,
        Self::RazOvenCabinet,
        Self::RazOvenBookcase,
        Self::RazOvenBackbox,
        Self::RazOvenShelf,
        Self::RazOvenDoorframe,
        Self::RazOvenKnob,
        Self::RazWeapons,
        Self::MarMiror,
        Self::Book8C0,
        Self::Book8C1,
        Self::Book8C2,
        Self::Book8C3,
        Self::Book10C0,
        Self::Book10C1,
        Self::Book48C0,
        Self::Book48C1,
        Self::Book58C0,
        Self::Book46C0,
        Self::Book40C0,
        Self::BoxgagCrate,
        Self::BoxgagVatbox,
        Self::BoxgagPost,
        Self::DirigLantern,
        Self::DirigCap,
        Self::DirigStand,
        Self::DirigLid,
        Self::DirigSpout,
        Self::DirigVatC1,
        Self::DirigVatC2,
        Self::TelefGondola,
        Self::TelefTrolley,
        Self::TelefAwning,
        Self::TelefDrum144,
        Self::TelefDrum62,
        Self::TelefXBrace54,
        Self::TelefXBrace53,
        Self::TelefBeamC0,
        Self::TelefBeamC1,
        Self::SnowmanArm1,
        Self::SnowmanArm2,
        Self::SnowmanSmile,
        Self::SnowmanButton,
        Self::SnowmanHat,
        Self::SnowmanHatC1,
        Self::SnowmanCarrotC0,
        Self::SnowmanCarrotC1,
        Self::SnowmanFunnel,
        Self::SnowmanStock,
    ];

    #[cfg(test)]
    fn family(self) -> PropFamily {
        match self {
            Self::RazOvenFireplace
            | Self::RazOvenCabinet
            | Self::RazOvenBookcase
            | Self::RazOvenBackbox
            | Self::RazOvenShelf
            | Self::RazOvenDoorframe
            | Self::RazOvenKnob => PropFamily::RazOven,
            Self::RazWeapons => PropFamily::RazWeapons,
            Self::MarMiror => PropFamily::MarMiror,
            Self::Book8C0
            | Self::Book8C1
            | Self::Book8C2
            | Self::Book8C3
            | Self::Book10C0
            | Self::Book10C1
            | Self::Book48C0
            | Self::Book48C1
            | Self::Book58C0
            | Self::Book46C0
            | Self::Book40C0 => PropFamily::MarBook2,
            Self::BoxgagCrate | Self::BoxgagVatbox | Self::BoxgagPost => PropFamily::MarBoxgag,
            Self::DirigLantern
            | Self::DirigCap
            | Self::DirigStand
            | Self::DirigLid
            | Self::DirigSpout
            | Self::DirigVatC1
            | Self::DirigVatC2 => PropFamily::MarDirigible,
            Self::TelefGondola
            | Self::TelefTrolley
            | Self::TelefAwning
            | Self::TelefDrum144
            | Self::TelefDrum62
            | Self::TelefXBrace54
            | Self::TelefXBrace53
            | Self::TelefBeamC0
            | Self::TelefBeamC1 => PropFamily::MoTelef1,
            Self::SnowmanArm1
            | Self::SnowmanArm2
            | Self::SnowmanSmile
            | Self::SnowmanButton
            | Self::SnowmanHat
            | Self::SnowmanHatC1
            | Self::SnowmanCarrotC0
            | Self::SnowmanCarrotC1
            | Self::SnowmanFunnel
            | Self::SnowmanStock => PropFamily::Snowman,
        }
    }

    fn is_lean_book(self) -> bool {
        matches!(
            self,
            Self::Book8C0
                | Self::Book8C1
                | Self::Book8C2
                | Self::Book8C3
                | Self::Book10C0
                | Self::Book10C1
        )
    }

    fn is_snowman_arm(self) -> bool {
        matches!(self, Self::SnowmanArm1 | Self::SnowmanArm2)
    }

    fn mesh(self) -> KitMesh {
        match self {
            Self::RazOvenFireplace => KitMesh::RazOvenFireplace,
            Self::RazOvenCabinet => KitMesh::RazOvenCabinet,
            Self::RazOvenBookcase => KitMesh::RazOvenBookcase,
            Self::RazOvenBackbox => KitMesh::RazOvenBackbox,
            Self::RazOvenShelf => KitMesh::RazOvenShelf,
            Self::RazOvenDoorframe => KitMesh::RazOvenDoorframe,
            Self::RazOvenKnob => KitMesh::RazOvenKnob,
            Self::RazWeapons => KitMesh::RazWeapons,
            Self::MarMiror => KitMesh::MarMiror,
            Self::Book8C0
            | Self::Book8C1
            | Self::Book8C2
            | Self::Book8C3
            | Self::Book10C0
            | Self::Book10C1 => KitMesh::BookLeanCrimson,
            Self::Book48C0 | Self::Book48C1 | Self::Book58C0 | Self::Book46C0 | Self::Book40C0 => {
                KitMesh::BookOrnateGold
            }
            Self::BoxgagCrate => KitMesh::BoxgagCrate,
            Self::BoxgagVatbox => KitMesh::BoxgagVatbox,
            Self::BoxgagPost => KitMesh::BoxgagPost,
            Self::DirigLantern => KitMesh::DirigLantern,
            Self::DirigCap => KitMesh::DirigCap,
            Self::DirigStand => KitMesh::DirigStand,
            Self::DirigLid => KitMesh::DirigLid,
            Self::DirigSpout => KitMesh::DirigSpout,
            Self::DirigVatC1 | Self::DirigVatC2 => KitMesh::DirigPlumVat,
            Self::TelefGondola => KitMesh::TelefGondola,
            Self::TelefTrolley => KitMesh::TelefTrolley,
            Self::TelefAwning => KitMesh::TelefAwning,
            Self::TelefDrum144 | Self::TelefDrum62 => KitMesh::TelefDrum,
            Self::TelefXBrace54 | Self::TelefXBrace53 => KitMesh::TelefXBrace,
            Self::TelefBeamC0 | Self::TelefBeamC1 => KitMesh::TelefBeam,
            Self::SnowmanArm1 => KitMesh::SnowmanArm1,
            Self::SnowmanArm2 => KitMesh::SnowmanArm2,
            Self::SnowmanSmile => KitMesh::SnowmanSmile,
            Self::SnowmanButton => KitMesh::SnowmanButton,
            Self::SnowmanHat | Self::SnowmanHatC1 => KitMesh::SnowmanHat,
            Self::SnowmanCarrotC0 | Self::SnowmanCarrotC1 => KitMesh::SnowmanCarrot,
            Self::SnowmanFunnel => KitMesh::SnowmanFunnel,
            Self::SnowmanStock => KitMesh::SnowmanStock,
        }
    }

    fn data(self) -> (&'static [[f32; 3]], &'static [[u16; 3]]) {
        match self {
            Self::RazOvenFireplace => (TMPL_RAZ_OVEN_FIREPLACE_VERTS, TMPL_RAZ_OVEN_FIREPLACE_TRIS),
            Self::RazOvenCabinet => (TMPL_RAZ_OVEN_CABINET_VERTS, TMPL_RAZ_OVEN_CABINET_TRIS),
            Self::RazOvenBookcase => (TMPL_RAZ_OVEN_BOOKCASE_VERTS, TMPL_RAZ_OVEN_BOOKCASE_TRIS),
            Self::RazOvenBackbox => (TMPL_RAZ_OVEN_BACKBOX_VERTS, TMPL_RAZ_OVEN_BACKBOX_TRIS),
            Self::RazOvenShelf => (TMPL_RAZ_OVEN_SHELF_VERTS, TMPL_RAZ_OVEN_SHELF_TRIS),
            Self::RazOvenDoorframe => (TMPL_RAZ_OVEN_DOORFRAME_VERTS, TMPL_RAZ_OVEN_DOORFRAME_TRIS),
            Self::RazOvenKnob => (TMPL_RAZ_OVEN_KNOB_VERTS, TMPL_RAZ_OVEN_KNOB_TRIS),
            Self::RazWeapons => (TMPL_RAZ_WEAPONS_VERTS, TMPL_RAZ_WEAPONS_TRIS),
            Self::MarMiror => (TMPL_MAR_MIROR_VERTS, TMPL_MAR_MIROR_TRIS),
            Self::Book8C0 => (TMPL_BOOK_8T_C0_VERTS, TMPL_BOOK_8T_C0_TRIS),
            Self::Book8C1 => (TMPL_BOOK_8T_C1_VERTS, TMPL_BOOK_8T_C1_TRIS),
            Self::Book8C2 => (TMPL_BOOK_8T_C2_VERTS, TMPL_BOOK_8T_C2_TRIS),
            Self::Book8C3 => (TMPL_BOOK_8T_C3_VERTS, TMPL_BOOK_8T_C3_TRIS),
            Self::Book10C0 => (TMPL_BOOK_10T_C0_VERTS, TMPL_BOOK_10T_C0_TRIS),
            Self::Book10C1 => (TMPL_BOOK_10T_C1_VERTS, TMPL_BOOK_10T_C1_TRIS),
            Self::Book48C0 => (TMPL_BOOK_48T_C0_VERTS, TMPL_BOOK_48T_C0_TRIS),
            Self::Book48C1 => (TMPL_BOOK_48T_C1_VERTS, TMPL_BOOK_48T_C1_TRIS),
            Self::Book58C0 => (TMPL_BOOK_58T_C0_VERTS, TMPL_BOOK_58T_C0_TRIS),
            Self::Book46C0 => (TMPL_BOOK_46T_C0_VERTS, TMPL_BOOK_46T_C0_TRIS),
            Self::Book40C0 => (TMPL_BOOK_40T_C0_VERTS, TMPL_BOOK_40T_C0_TRIS),
            Self::BoxgagCrate => (TMPL_BOXGAG_CRATE_VERTS, TMPL_BOXGAG_CRATE_TRIS),
            Self::BoxgagVatbox => (TMPL_BOXGAG_VATBOX_VERTS, TMPL_BOXGAG_VATBOX_TRIS),
            Self::BoxgagPost => (TMPL_BOXGAG_POST_VERTS, TMPL_BOXGAG_POST_TRIS),
            Self::DirigLantern => (TMPL_DIRIG_LANTERN_VERTS, TMPL_DIRIG_LANTERN_TRIS),
            Self::DirigCap => (TMPL_DIRIG_CAP_VERTS, TMPL_DIRIG_CAP_TRIS),
            Self::DirigStand => (TMPL_DIRIG_STAND_VERTS, TMPL_DIRIG_STAND_TRIS),
            Self::DirigLid => (TMPL_DIRIG_LID_VERTS, TMPL_DIRIG_LID_TRIS),
            Self::DirigSpout => (TMPL_DIRIG_SPOUT_VERTS, TMPL_DIRIG_SPOUT_TRIS),
            Self::DirigVatC1 => (TMPL_DIRIG_VAT_C1_VERTS, TMPL_DIRIG_VAT_C1_TRIS),
            Self::DirigVatC2 => (TMPL_DIRIG_VAT_C2_VERTS, TMPL_DIRIG_VAT_C2_TRIS),
            Self::TelefGondola => (TMPL_TELEF_GONDOLA_VERTS, TMPL_TELEF_GONDOLA_TRIS),
            Self::TelefTrolley => (TMPL_TELEF_TROLLEY_VERTS, TMPL_TELEF_TROLLEY_TRIS),
            Self::TelefAwning => (TMPL_TELEF_AWNING_VERTS, TMPL_TELEF_AWNING_TRIS),
            Self::TelefDrum144 => (TMPL_TELEF_DRUM_144_VERTS, TMPL_TELEF_DRUM_144_TRIS),
            Self::TelefDrum62 => (TMPL_TELEF_DRUM_62_VERTS, TMPL_TELEF_DRUM_62_TRIS),
            Self::TelefXBrace54 => (TMPL_TELEF_XBRACE_54_VERTS, TMPL_TELEF_XBRACE_54_TRIS),
            Self::TelefXBrace53 => (TMPL_TELEF_XBRACE_53_VERTS, TMPL_TELEF_XBRACE_53_TRIS),
            Self::TelefBeamC0 => (TMPL_TELEF_BEAM_C0_VERTS, TMPL_TELEF_BEAM_C0_TRIS),
            Self::TelefBeamC1 => (TMPL_TELEF_BEAM_C1_VERTS, TMPL_TELEF_BEAM_C1_TRIS),
            Self::SnowmanArm1 => (TMPL_SNOWMAN_ARM1_VERTS, TMPL_SNOWMAN_ARM1_TRIS),
            Self::SnowmanArm2 => (TMPL_SNOWMAN_ARM2_VERTS, TMPL_SNOWMAN_ARM2_TRIS),
            Self::SnowmanSmile => (TMPL_SNOWMAN_SMILE_VERTS, TMPL_SNOWMAN_SMILE_TRIS),
            Self::SnowmanButton => (TMPL_SNOWMAN_BUTTON_VERTS, TMPL_SNOWMAN_BUTTON_TRIS),
            Self::SnowmanHat => (TMPL_SNOWMAN_HAT_VERTS, TMPL_SNOWMAN_HAT_TRIS),
            Self::SnowmanHatC1 => (TMPL_SNOWMAN_HAT_C1_VERTS, TMPL_SNOWMAN_HAT_C1_TRIS),
            Self::SnowmanCarrotC0 => (TMPL_SNOWMAN_CARROT_C0_VERTS, TMPL_SNOWMAN_CARROT_C0_TRIS),
            Self::SnowmanCarrotC1 => (TMPL_SNOWMAN_CARROT_C1_VERTS, TMPL_SNOWMAN_CARROT_C1_TRIS),
            Self::SnowmanFunnel => (TMPL_SNOWMAN_FUNNEL_VERTS, TMPL_SNOWMAN_FUNNEL_TRIS),
            Self::SnowmanStock => (TMPL_SNOWMAN_STOCK_VERTS, TMPL_SNOWMAN_STOCK_TRIS),
        }
    }

    fn candidates(family: PropFamily, n_tris: usize) -> &'static [KitTemplate] {
        match (family, n_tris) {
            (PropFamily::RazOven, 341) => &[Self::RazOvenFireplace],
            (PropFamily::RazOven, 325) => &[Self::RazOvenCabinet],
            (PropFamily::RazOven, 178) => &[Self::RazOvenBookcase],
            (PropFamily::RazOven, 10) => &[Self::RazOvenBackbox],
            (PropFamily::RazOven, 12) => &[Self::RazOvenShelf],
            (PropFamily::RazOven, 48) => &[Self::RazOvenDoorframe],
            (PropFamily::RazOven, 24) => &[Self::RazOvenKnob],
            (PropFamily::RazWeapons, 669) => &[Self::RazWeapons],
            (PropFamily::MarMiror, 540) => &[Self::MarMiror],
            (PropFamily::MarBook2, 8) => {
                &[Self::Book8C0, Self::Book8C1, Self::Book8C2, Self::Book8C3]
            }
            (PropFamily::MarBook2, 10) => &[Self::Book10C0, Self::Book10C1],
            (PropFamily::MarBook2, 48) => &[Self::Book48C0, Self::Book48C1],
            (PropFamily::MarBook2, 58) => &[Self::Book58C0],
            (PropFamily::MarBook2, 46) => &[Self::Book46C0],
            (PropFamily::MarBook2, 40) => &[Self::Book40C0],
            (PropFamily::MarBoxgag, 108) => &[Self::BoxgagCrate],
            (PropFamily::MarBoxgag, 11) => &[Self::BoxgagVatbox],
            (PropFamily::MarBoxgag, 26) => &[Self::BoxgagPost],
            (PropFamily::MarDirigible, 46) => &[Self::DirigLantern],
            (PropFamily::MarDirigible, 18) => &[Self::DirigCap],
            (PropFamily::MarDirigible, 54) => &[Self::DirigStand],
            (PropFamily::MarDirigible, 7) => &[Self::DirigLid],
            (PropFamily::MarDirigible, 8) => &[Self::DirigSpout],
            (PropFamily::MarDirigible, 4) => &[Self::DirigVatC1, Self::DirigVatC2],
            (PropFamily::MoTelef1, 397) => &[Self::TelefGondola],
            (PropFamily::MoTelef1, 52) => &[Self::TelefTrolley],
            (PropFamily::MoTelef1, 13) => &[Self::TelefAwning],
            (PropFamily::MoTelef1, 144) => &[Self::TelefDrum144],
            (PropFamily::MoTelef1, 62) => &[Self::TelefDrum62],
            (PropFamily::MoTelef1, 54) => &[Self::TelefXBrace54],
            (PropFamily::MoTelef1, 53) => &[Self::TelefXBrace53],
            (PropFamily::MoTelef1, 20) => &[Self::TelefBeamC0, Self::TelefBeamC1],
            (PropFamily::Snowman, 61) => &[Self::SnowmanArm1],
            (PropFamily::Snowman, 51) => &[Self::SnowmanArm2],
            (PropFamily::Snowman, 4) => &[Self::SnowmanSmile],
            (PropFamily::Snowman, 18) => &[Self::SnowmanButton],
            (PropFamily::Snowman, 56) => &[Self::SnowmanHat, Self::SnowmanHatC1],
            (PropFamily::Snowman, 20) => &[Self::SnowmanCarrotC0, Self::SnowmanCarrotC1],
            (PropFamily::Snowman, 41) => &[Self::SnowmanFunnel],
            (PropFamily::Snowman, 52) => &[Self::SnowmanStock],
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

struct ParsedWorldPropsMeshes {
    raz_oven_fireplace: ParsedBakedObj,
    raz_oven_cabinet: ParsedBakedObj,
    raz_oven_bookcase: ParsedBakedObj,
    raz_oven_backbox: ParsedBakedObj,
    raz_oven_shelf: ParsedBakedObj,
    raz_oven_doorframe: ParsedBakedObj,
    raz_oven_knob: ParsedBakedObj,
    raz_weapons: ParsedBakedObj,
    mar_miror: ParsedBakedObj,
    book_lean_crimson: ParsedBakedObj,
    book_lean_olive: ParsedBakedObj,
    book_lean_plum: ParsedBakedObj,
    book_ornate_gold: ParsedBakedObj,
    boxgag_crate: ParsedBakedObj,
    boxgag_vatbox: ParsedBakedObj,
    boxgag_post: ParsedBakedObj,
    dirig_lantern: ParsedBakedObj,
    dirig_cap: ParsedBakedObj,
    dirig_stand: ParsedBakedObj,
    dirig_lid: ParsedBakedObj,
    dirig_spout: ParsedBakedObj,
    dirig_plum_vat: ParsedBakedObj,
    telef_gondola: ParsedBakedObj,
    telef_trolley: ParsedBakedObj,
    telef_drum: ParsedBakedObj,
    telef_xbrace: ParsedBakedObj,
    telef_beam: ParsedBakedObj,
    telef_awning: ParsedBakedObj,
    snowman_button: ParsedBakedObj,
    snowman_hat: ParsedBakedObj,
    snowman_arm1: ParsedBakedObj,
    snowman_arm2: ParsedBakedObj,
    snowman_carrot: ParsedBakedObj,
    snowman_smile: ParsedBakedObj,
    snowman_funnel: ParsedBakedObj,
    snowman_stock: ParsedBakedObj,
}

impl ParsedWorldPropsMeshes {
    fn get(&self, mesh: KitMesh) -> &ParsedBakedObj {
        match mesh {
            KitMesh::RazOvenFireplace => &self.raz_oven_fireplace,
            KitMesh::RazOvenCabinet => &self.raz_oven_cabinet,
            KitMesh::RazOvenBookcase => &self.raz_oven_bookcase,
            KitMesh::RazOvenBackbox => &self.raz_oven_backbox,
            KitMesh::RazOvenShelf => &self.raz_oven_shelf,
            KitMesh::RazOvenDoorframe => &self.raz_oven_doorframe,
            KitMesh::RazOvenKnob => &self.raz_oven_knob,
            KitMesh::RazWeapons => &self.raz_weapons,
            KitMesh::MarMiror => &self.mar_miror,
            KitMesh::BookLeanCrimson => &self.book_lean_crimson,
            KitMesh::BookLeanOlive => &self.book_lean_olive,
            KitMesh::BookLeanPlum => &self.book_lean_plum,
            KitMesh::BookOrnateGold => &self.book_ornate_gold,
            KitMesh::BoxgagCrate => &self.boxgag_crate,
            KitMesh::BoxgagVatbox => &self.boxgag_vatbox,
            KitMesh::BoxgagPost => &self.boxgag_post,
            KitMesh::DirigLantern => &self.dirig_lantern,
            KitMesh::DirigCap => &self.dirig_cap,
            KitMesh::DirigStand => &self.dirig_stand,
            KitMesh::DirigLid => &self.dirig_lid,
            KitMesh::DirigSpout => &self.dirig_spout,
            KitMesh::DirigPlumVat => &self.dirig_plum_vat,
            KitMesh::TelefGondola => &self.telef_gondola,
            KitMesh::TelefTrolley => &self.telef_trolley,
            KitMesh::TelefDrum => &self.telef_drum,
            KitMesh::TelefXBrace => &self.telef_xbrace,
            KitMesh::TelefBeam => &self.telef_beam,
            KitMesh::TelefAwning => &self.telef_awning,
            KitMesh::SnowmanButton => &self.snowman_button,
            KitMesh::SnowmanHat => &self.snowman_hat,
            KitMesh::SnowmanArm1 => &self.snowman_arm1,
            KitMesh::SnowmanArm2 => &self.snowman_arm2,
            KitMesh::SnowmanCarrot => &self.snowman_carrot,
            KitMesh::SnowmanSmile => &self.snowman_smile,
            KitMesh::SnowmanFunnel => &self.snowman_funnel,
            KitMesh::SnowmanStock => &self.snowman_stock,
        }
    }
}

fn parsed_meshes() -> &'static ParsedWorldPropsMeshes {
    static CACHE: OnceLock<ParsedWorldPropsMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedWorldPropsMeshes {
        raz_oven_fireplace: parse_obj(RAZ_OVEN_FIREPLACE_OBJ),
        raz_oven_cabinet: parse_obj(RAZ_OVEN_CABINET_OBJ),
        raz_oven_bookcase: parse_obj(RAZ_OVEN_BOOKCASE_OBJ),
        raz_oven_backbox: parse_obj(RAZ_OVEN_BACKBOX_OBJ),
        raz_oven_shelf: parse_obj(RAZ_OVEN_SHELF_OBJ),
        raz_oven_doorframe: parse_obj(RAZ_OVEN_DOORFRAME_OBJ),
        raz_oven_knob: parse_obj(RAZ_OVEN_KNOB_OBJ),
        raz_weapons: parse_obj(RAZ_WEAPONS_OBJ),
        mar_miror: parse_obj(MAR_MIROR_OBJ),
        book_lean_crimson: parse_obj(BOOK_LEAN_CRIMSON_OBJ),
        book_lean_olive: parse_obj(BOOK_LEAN_OLIVE_OBJ),
        book_lean_plum: parse_obj(BOOK_LEAN_PLUM_OBJ),
        book_ornate_gold: parse_obj(BOOK_ORNATE_GOLD_OBJ),
        boxgag_crate: parse_obj(BOXGAG_CRATE_OBJ),
        boxgag_vatbox: parse_obj(BOXGAG_VATBOX_OBJ),
        boxgag_post: parse_obj(BOXGAG_POST_OBJ),
        dirig_lantern: parse_obj(DIRIG_LANTERN_OBJ),
        dirig_cap: parse_obj(DIRIG_CAP_OBJ),
        dirig_stand: parse_obj(DIRIG_STAND_OBJ),
        dirig_lid: parse_obj(DIRIG_LID_OBJ),
        dirig_spout: parse_obj(DIRIG_SPOUT_OBJ),
        dirig_plum_vat: parse_obj(DIRIG_PLUM_VAT_OBJ),
        telef_gondola: parse_obj(TELEF_GONDOLA_OBJ),
        telef_trolley: parse_obj(TELEF_TROLLEY_OBJ),
        telef_drum: parse_obj(TELEF_DRUM_OBJ),
        telef_xbrace: parse_obj(TELEF_XBRACE_OBJ),
        telef_beam: parse_obj(TELEF_BEAM_OBJ),
        telef_awning: parse_obj(TELEF_AWNING_OBJ),
        snowman_button: parse_obj(SNOWMAN_BUTTON_OBJ),
        snowman_hat: parse_obj(SNOWMAN_HAT_OBJ),
        snowman_arm1: parse_obj(SNOWMAN_ARM1_OBJ),
        snowman_arm2: parse_obj(SNOWMAN_ARM2_OBJ),
        snowman_carrot: parse_obj(SNOWMAN_CARROT_OBJ),
        snowman_smile: parse_obj(SNOWMAN_SMILE_OBJ),
        snowman_funnel: parse_obj(SNOWMAN_FUNNEL_OBJ),
        snowman_stock: parse_obj(SNOWMAN_STOCK_OBJ),
    })
}

struct BakedAtlases {
    hearth_albedo_mips: Vec<Vec<u8>>,
    hearth_pbr_mips: Vec<Vec<u8>>,
    mirror_albedo_mips: Vec<Vec<u8>>,
    mirror_pbr_mips: Vec<Vec<u8>>,
    bog_albedo_mips: Vec<Vec<u8>>,
    bog_pbr_mips: Vec<Vec<u8>>,
    alpine_albedo_mips: Vec<Vec<u8>>,
    alpine_pbr_mips: Vec<Vec<u8>>,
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

fn baked_atlases() -> &'static BakedAtlases {
    static CACHE: OnceLock<BakedAtlases> = OnceLock::new();
    CACHE.get_or_init(|| {
        let ha = TextureData::from_images(vec![decode_rgba_png(
            HEARTH_ALBEDO_PNG,
            "w5c1_razoff_hearth_albedo",
        )])
        .expect("w5c1_razoff_hearth albedo mips");
        let hp = TextureData::from_images(vec![decode_rgba_png(
            HEARTH_PBR_PNG,
            "w5c1_razoff_hearth_pbr",
        )])
        .expect("w5c1_razoff_hearth pbr mips");
        let ma = TextureData::from_images(vec![decode_rgba_png(
            MIRROR_ALBEDO_PNG,
            "w5c1_mirror_grimoires_albedo",
        )])
        .expect("w5c1_mirror_grimoires albedo mips");
        let mp = TextureData::from_images(vec![decode_rgba_png(
            MIRROR_PBR_PNG,
            "w5c1_mirror_grimoires_pbr",
        )])
        .expect("w5c1_mirror_grimoires pbr mips");
        let ba = TextureData::from_images(vec![decode_rgba_png(
            BOG_ALBEDO_PNG,
            "w5c1_bog_outpost_albedo",
        )])
        .expect("w5c1_bog_outpost albedo mips");
        let bp = TextureData::from_images(vec![decode_rgba_png(
            BOG_PBR_PNG,
            "w5c1_bog_outpost_pbr",
        )])
        .expect("w5c1_bog_outpost pbr mips");
        let aa = TextureData::from_images(vec![decode_rgba_png(
            ALPINE_ALBEDO_PNG,
            "w5c1_alpine_summit_albedo",
        )])
        .expect("w5c1_alpine_summit albedo mips");
        let ap = TextureData::from_images(vec![decode_rgba_png(
            ALPINE_PBR_PNG,
            "w5c1_alpine_summit_pbr",
        )])
        .expect("w5c1_alpine_summit pbr mips");
        BakedAtlases {
            hearth_albedo_mips: ha.mips,
            hearth_pbr_mips: hp.mips,
            mirror_albedo_mips: ma.mips,
            mirror_pbr_mips: mp.mips,
            bog_albedo_mips: ba.mips,
            bog_pbr_mips: bp.mips,
            alpine_albedo_mips: aa.mips,
            alpine_pbr_mips: ap.mips,
        }
    })
}

/// Pre-parses all 36 Wave 5 World Setpieces OBJs and decodes all four 1024×1024 Cycles-baked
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

fn jacobi_sym3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..40 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut mx = a[0][1].abs();
        for (i, j) in [(0, 2), (1, 2)] {
            let val = a[i][j].abs();
            if val > mx {
                mx = val;
                p = i;
                q = j;
            }
        }
        if mx < 1e-12 {
            break;
        }
        let diff = a[q][q] - a[p][p];
        let t = if a[p][q].abs() < diff.abs() * 1e-36 {
            a[p][q] / diff
        } else {
            let phi = diff / (2.0 * a[p][q]);
            let denom = phi.abs() + (phi * phi + 1.0).sqrt();
            if phi < 0.0 { -1.0 / denom } else { 1.0 / denom }
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        let tau = s / (1.0 + c);
        let h = t * a[p][q];
        a[p][p] -= h;
        a[q][q] += h;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        for r in 0..3 {
            if r != p && r != q {
                let g = a[r][p];
                let h2 = a[r][q];
                a[r][p] = g - s * (h2 + g * tau);
                a[p][r] = a[r][p];
                a[r][q] = h2 + s * (g - h2 * tau);
                a[q][r] = a[r][q];
            }
        }
        for r in 0..3 {
            let g = v[r][p];
            let h2 = v[r][q];
            v[r][p] = g - s * (h2 + g * tau);
            v[r][q] = h2 + s * (g - h2 * tau);
        }
    }
    let mut pairs = [
        (a[0][0], [v[0][0], v[1][0], v[2][0]]),
        (a[1][1], [v[0][1], v[1][1], v[2][1]]),
        (a[2][2], [v[0][2], v[1][2], v[2][2]]),
    ];
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    ([pairs[0].0, pairs[1].0, pairs[2].0], [pairs[0].1, pairs[1].1, pairs[2].1])
}

/// Prevents extreme out-of-plane flattening when a bent twig arm matches a differently posed
/// 2003 arm (`sv_min < min_sv_ratio * sv_mid`, e.g. `mount_50 node=352` where `sv_min = 0.04`).
/// Raises only the smallest singular value while preserving `det` sign and exact centroid.
fn regularize_squashed_arm_fit(
    a: [[f64; 3]; 3],
    s_mean: [f64; 3],
    d_mean: [f64; 3],
    min_sv_ratio: f64,
) -> Option<([[f64; 3]; 3], [f64; 3], [[f64; 3]; 3], f64)> {
    let mut ata = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            ata[i][j] = a[0][i] * a[0][j] + a[1][i] * a[1][j] + a[2][i] * a[2][j];
        }
    }
    let (evs, v) = jacobi_sym3(ata);
    let sv = [evs[0].max(0.0).sqrt(), evs[1].max(0.0).sqrt(), evs[2].max(0.0).sqrt()];
    if sv[1] < 1e-6 || sv[0] >= min_sv_ratio * sv[1] {
        return None;
    }

    let matvec = |vec: [f64; 3]| -> [f64; 3] {
        [
            a[0][0] * vec[0] + a[0][1] * vec[1] + a[0][2] * vec[2],
            a[1][0] * vec[0] + a[1][1] * vec[1] + a[1][2] * vec[2],
            a[2][0] * vec[0] + a[2][1] * vec[1] + a[2][2] * vec[2],
        ]
    };
    let norm = |vec: [f64; 3]| -> Option<[f64; 3]> {
        let l = (vec[0] * vec[0] + vec[1] * vec[1] + vec[2] * vec[2]).sqrt();
        if l.is_finite() && l > 1e-12 {
            Some([vec[0] / l, vec[1] / l, vec[2] / l])
        } else {
            None
        }
    };
    let u2 = norm(matvec(v[2]))?;
    let raw_u1 = matvec(v[1]);
    let d12 = raw_u1[0] * u2[0] + raw_u1[1] * u2[1] + raw_u1[2] * u2[2];
    let u1 = norm([raw_u1[0] - d12 * u2[0], raw_u1[1] - d12 * u2[1], raw_u1[2] - d12 * u2[2]])?;
    let mut u0 = norm([
        u1[1] * u2[2] - u1[2] * u2[1],
        u1[2] * u2[0] - u1[0] * u2[2],
        u1[0] * u2[1] - u1[1] * u2[0],
    ])?;

    let det_a = det3(&a);
    let det_v = det3(&[
        [v[0][0], v[1][0], v[2][0]],
        [v[0][1], v[1][1], v[2][1]],
        [v[0][2], v[1][2], v[2][2]],
    ]);
    let det_u = det3(&[
        [u0[0], u1[0], u2[0]],
        [u0[1], u1[1], u2[1]],
        [u0[2], u1[2], u2[2]],
    ]);
    if (det_u * det_v) * det_a < 0.0 {
        u0 = [-u0[0], -u0[1], -u0[2]];
    }

    let new_sv = [(min_sv_ratio * sv[1]).max(sv[0]), sv[1], sv[2]];
    let u = [u0, u1, u2];
    let mut a_new = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for r in 0..3 {
            for c in 0..3 {
                a_new[r][c] += u[i][r] * new_sv[i] * v[i][c];
            }
        }
    }
    let (normal_mat, det) = inv_transpose3(&a_new)?;
    let t_new = [
        d_mean[0] - (a_new[0][0] * s_mean[0] + a_new[0][1] * s_mean[1] + a_new[0][2] * s_mean[2]),
        d_mean[1] - (a_new[1][0] * s_mean[0] + a_new[1][1] * s_mean[1] + a_new[1][2] * s_mean[2]),
        d_mean[2] - (a_new[2][0] * s_mean[0] + a_new[2][1] * s_mean[1] + a_new[2][2] * s_mean[2]),
    ];
    Some((a_new, t_new, normal_mat, det))
}

fn fit_affine_with_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u16; 3]],
    dst_verts: &[Vertex],
    swap_12: bool,
    min_sv_ratio: Option<f64>,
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

    let (a, t, normal_mat, det) = min_sv_ratio
        .and_then(|ratio| regularize_squashed_arm_fit(a, s_mean, d_mean, ratio))
        .unwrap_or((a, t, normal_mat, det));

    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

fn match_template(family: PropFamily, dst_verts: &[Vertex]) -> Option<(KitTemplate, AffineFit)> {
    if dst_verts.len() % 3 != 0 {
        return None;
    }
    let cands = KitTemplate::candidates(family, dst_verts.len() / 3);
    let mut best: Option<(KitTemplate, AffineFit)> = None;
    for &tmpl in cands {
        let (tv, tt) = tmpl.data();
        let min_sv_ratio = if tmpl.is_snowman_arm() { Some(0.35) } else { None };
        for swap_12 in [false, true] {
            if let Some(fit) = fit_affine_with_order(tv, tt, dst_verts, swap_12, min_sv_ratio) {
                if best.is_none_or(|(_, b)| fit.norm_rms < b.norm_rms) {
                    best = Some((tmpl, fit));
                    if fit.norm_rms < 1e-3 {
                        return best;
                    }
                }
            }
        }
    }
    best
}

/// Splits an unindexed triangle soup `verts` into position-welded connected components
/// (preserving ascending original triangle order inside each component).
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

/// Deterministically selects crimson, olive, or plum leather binding for lean `mar_book2` books
/// from their original UV region + quantized world position so library shelves read richly varied.
fn select_lean_book_mesh(verts: &[Vertex]) -> KitMesh {
    if verts.is_empty() {
        return KitMesh::BookLeanCrimson;
    }
    let mut sum_u = 0.0f64;
    let mut sum_v = 0.0f64;
    let mut sum_p = [0.0f64; 3];
    for v in verts {
        sum_u += v.uv0[0] as f64;
        sum_v += v.uv0[1] as f64;
        sum_p[0] += v.position[0] as f64;
        sum_p[1] += v.position[1] as f64;
        sum_p[2] += v.position[2] as f64;
    }
    let inv = 1.0 / (verts.len() as f64);
    let mean_u = sum_u * inv;
    let mean_v = sum_v * inv;
    if mean_u < 0.58 {
        KitMesh::BookLeanPlum
    } else if mean_v < 0.36 {
        KitMesh::BookLeanOlive
    } else if mean_v < 0.52 {
        KitMesh::BookLeanPlum
    } else {
        let ix = (sum_p[0] * inv * 10.0).round() as i64;
        let iy = (sum_p[1] * inv * 10.0).round() as i64;
        let iz = (sum_p[2] * inv * 10.0).round() as i64;
        let h = (ix.wrapping_mul(73_856_093)
            ^ iy.wrapping_mul(19_349_663)
            ^ iz.wrapping_mul(83_492_791))
        .unsigned_abs();
        match h % 5 {
            0 => KitMesh::BookLeanOlive,
            1 => KitMesh::BookLeanPlum,
            _ => KitMesh::BookLeanCrimson,
        }
    }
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

fn is_w5c1_albedo_path(path: &str) -> bool {
    path == HEARTH_ALBEDO_TEX_PATH
        || path == MIRROR_ALBEDO_TEX_PATH
        || path == BOG_ALBEDO_TEX_PATH
        || path == ALPINE_ALBEDO_TEX_PATH
}

fn get_or_register_kit_material(
    scene: &mut LevelSceneData,
    atlas: AtlasKind,
    sector_fog: SectorFogOverride,
) -> usize {
    let (alb_path, pbr_path, emissive_boost, normal_strength) = match atlas {
        AtlasKind::RazoffHearth => (HEARTH_ALBEDO_TEX_PATH, HEARTH_PBR_TEX_PATH, 1.35, 1.25),
        AtlasKind::MirrorGrimoires => (MIRROR_ALBEDO_TEX_PATH, MIRROR_PBR_TEX_PATH, 0.65, 1.28),
        AtlasKind::BogOutpost => (BOG_ALBEDO_TEX_PATH, BOG_PBR_TEX_PATH, 1.15, 1.25),
        AtlasKind::AlpineSummit => (ALPINE_ALBEDO_TEX_PATH, ALPINE_PBR_TEX_PATH, 0.65, 1.25),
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

    let atlases = baked_atlases();
    let (alb_mips, pbr_mips) = match atlas {
        AtlasKind::RazoffHearth => (&atlases.hearth_albedo_mips, &atlases.hearth_pbr_mips),
        AtlasKind::MirrorGrimoires => (&atlases.mirror_albedo_mips, &atlases.mirror_pbr_mips),
        AtlasKind::BogOutpost => (&atlases.bog_albedo_mips, &atlases.bog_pbr_mips),
        AtlasKind::AlpineSummit => (&atlases.alpine_albedo_mips, &atlases.alpine_pbr_mips),
    };
    let tex0 = get_or_register_tex_slot(scene, alb_path, alb_mips);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, pbr_mips);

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
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` shading; non-emissive atlases
        // (`MirrorGrimoires`, `AlpineSummit`) carry strictly `albedo.a == 0` on every pixel, while
        // `RazoffHearth` (cyan telescope lens) and `BogOutpost` (bubbling plum juice) carry
        // localized emissive masks in `albedo.a` ONLY.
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

/// Summary statistics for Wave 5 Track W5-C1 world setpiece upgrades (used in verification tests).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WorldPropsWave5Stats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub raz_oven_fireplaces: usize,
    pub raz_oven_cabinets: usize,
    pub raz_oven_bookcases: usize,
    pub raz_oven_backboxes: usize,
    pub raz_oven_shelves: usize,
    pub raz_oven_doorframes: usize,
    pub raz_oven_knobs: usize,
    pub raz_weapons: usize,
    pub mar_mirors: usize,
    pub books_lean: usize,
    pub books_ornate: usize,
    pub boxgag_crates: usize,
    pub boxgag_vatboxes: usize,
    pub boxgag_posts: usize,
    pub dirig_lanterns: usize,
    pub dirig_caps: usize,
    pub dirig_stands: usize,
    pub dirig_lids: usize,
    pub dirig_spouts: usize,
    pub dirig_plum_vats: usize,
    pub telef_gondolas: usize,
    pub telef_trolleys: usize,
    pub telef_drums: usize,
    pub telef_xbraces: usize,
    pub telef_beams: usize,
    pub telef_awnings: usize,
    pub snowman_buttons: usize,
    pub snowman_hats: usize,
    pub snowman_arms: usize,
    pub snowman_carrots: usize,
    pub snowman_smiles: usize,
    pub snowman_funnels: usize,
    pub snowman_stocks: usize,
    pub unmatched_ccs_preserved: usize,
}

fn record_match(stats: &mut WorldPropsWave5Stats, tmpl: KitTemplate) {
    match tmpl {
        KitTemplate::RazOvenFireplace => stats.raz_oven_fireplaces += 1,
        KitTemplate::RazOvenCabinet => stats.raz_oven_cabinets += 1,
        KitTemplate::RazOvenBookcase => stats.raz_oven_bookcases += 1,
        KitTemplate::RazOvenBackbox => stats.raz_oven_backboxes += 1,
        KitTemplate::RazOvenShelf => stats.raz_oven_shelves += 1,
        KitTemplate::RazOvenDoorframe => stats.raz_oven_doorframes += 1,
        KitTemplate::RazOvenKnob => stats.raz_oven_knobs += 1,
        KitTemplate::RazWeapons => stats.raz_weapons += 1,
        KitTemplate::MarMiror => stats.mar_mirors += 1,
        KitTemplate::Book8C0
        | KitTemplate::Book8C1
        | KitTemplate::Book8C2
        | KitTemplate::Book8C3
        | KitTemplate::Book10C0
        | KitTemplate::Book10C1 => stats.books_lean += 1,
        KitTemplate::Book48C0
        | KitTemplate::Book48C1
        | KitTemplate::Book58C0
        | KitTemplate::Book46C0
        | KitTemplate::Book40C0 => stats.books_ornate += 1,
        KitTemplate::BoxgagCrate => stats.boxgag_crates += 1,
        KitTemplate::BoxgagVatbox => stats.boxgag_vatboxes += 1,
        KitTemplate::BoxgagPost => stats.boxgag_posts += 1,
        KitTemplate::DirigLantern => stats.dirig_lanterns += 1,
        KitTemplate::DirigCap => stats.dirig_caps += 1,
        KitTemplate::DirigStand => stats.dirig_stands += 1,
        KitTemplate::DirigLid => stats.dirig_lids += 1,
        KitTemplate::DirigSpout => stats.dirig_spouts += 1,
        KitTemplate::DirigVatC1 | KitTemplate::DirigVatC2 => stats.dirig_plum_vats += 1,
        KitTemplate::TelefGondola => stats.telef_gondolas += 1,
        KitTemplate::TelefTrolley => stats.telef_trolleys += 1,
        KitTemplate::TelefDrum144 | KitTemplate::TelefDrum62 => stats.telef_drums += 1,
        KitTemplate::TelefXBrace54 | KitTemplate::TelefXBrace53 => stats.telef_xbraces += 1,
        KitTemplate::TelefBeamC0 | KitTemplate::TelefBeamC1 => stats.telef_beams += 1,
        KitTemplate::TelefAwning => stats.telef_awnings += 1,
        KitTemplate::SnowmanButton => stats.snowman_buttons += 1,
        KitTemplate::SnowmanHat | KitTemplate::SnowmanHatC1 => stats.snowman_hats += 1,
        KitTemplate::SnowmanArm1 | KitTemplate::SnowmanArm2 => stats.snowman_arms += 1,
        KitTemplate::SnowmanCarrotC0 | KitTemplate::SnowmanCarrotC1 => stats.snowman_carrots += 1,
        KitTemplate::SnowmanSmile => stats.snowman_smiles += 1,
        KitTemplate::SnowmanFunnel => stats.snowman_funnels += 1,
        KitTemplate::SnowmanStock => stats.snowman_stocks += 1,
    }
}

/// Upgrades all Wave 5 Track W5-C1 static & SPO world setpieces (`raz_oven`, `raz_weapons`,
/// `mar_miror`, `mar_book2`, `mar_boxgag`, `mar_dirigible`, `mo_telef1`, `snowman`) inside
/// `scene` with Cycles-baked 3D PBR assets, preserving unmatched connected components via
/// hybrid companion draws and leaving `mar_mirora`/`mar_mirorb` reflections 100% untouched.
pub(crate) fn upgrade_world_props_wave5(scene: &mut LevelSceneData) {
    let _ = upgrade_world_props_wave5_with_stats(scene);
}

pub(crate) fn upgrade_world_props_wave5_with_stats(
    scene: &mut LevelSceneData,
) -> WorldPropsWave5Stats {
    let mut stats = WorldPropsWave5Stats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard: if this pass already emitted any W5-C1 PBR draw
    // (in-place or hybrid companion), calling it a second time is a clean 0-op.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_w5c1_albedo_path(&t.path))
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<(usize, PropFamily)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Deliberately DO NOT skip `d.initially_hidden` so hidden SPOs upgrade cleanly, and
        // DO NOT skip `d.modern_vertices.is_some()` because `static_geo::refine_static_geometry`
        // runs beforehand with `modern_material: None`.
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
            if is_raz_oven_texture(&t.path) {
                Some(PropFamily::RazOven)
            } else if is_raz_weapons_texture(&t.path) {
                Some(PropFamily::RazWeapons)
            } else if is_mar_miror_texture(&t.path) {
                Some(PropFamily::MarMiror)
            } else if is_mar_book2_texture(&t.path) {
                Some(PropFamily::MarBook2)
            } else if is_mar_boxgag_texture(&t.path) {
                Some(PropFamily::MarBoxgag)
            } else if is_mar_dirigible_texture(&t.path) {
                Some(PropFamily::MarDirigible)
            } else if is_mo_telef1_texture(&t.path) {
                Some(PropFamily::MoTelef1)
            } else if is_snowman_texture(&t.path) {
                Some(PropFamily::Snowman)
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

        let mut matched_verts: Vec<Vertex> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();
        let mut matched_any = false;

        // 1. Whole-draw fast path (handles multi-CC hero props like `raz_weapons` 669t,
        //    `mar_miror` 540t, and single-prop SPO draws like gondolas, crates, snowman parts).
        let draw_slice = &scene.vertices[start..end];
        if let Some((tmpl, fit)) = match_template(family, draw_slice) {
            let color = component_vertex_color(draw_slice);
            let mesh_kind = if tmpl.is_lean_book() {
                select_lean_book_mesh(draw_slice)
            } else {
                tmpl.mesh()
            };
            append_transformed_mesh(&mut matched_verts, mesh_kind, &fit, color);
            record_match(&mut stats, tmpl);
            matched_any = true;
        } else if family.allows_cc_split() {
            // 2. Per-connected-component decomposition (handles multi-prop static chunks while
            //    preserving unmatched CCs — e.g. alpha-cutout pennants/ropes — untouched).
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
                    let mesh_kind = if tmpl.is_lean_book() {
                        select_lean_book_mesh(&cc_buf)
                    } else {
                        tmpl.mesh()
                    };
                    append_transformed_mesh(&mut matched_verts, mesh_kind, &fit, color);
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

        let kit_mat = get_or_register_kit_material(scene, family.atlas(), sector_fog);
        stats.draws_upgraded += 1;

        if unmatched_verts.is_empty() {
            // Clean 100% in-place upgrade (zero extra draw calls).
            let mod_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let mod_end = scene.vertices.len() as u32;
            let draw = &mut scene.draws[di];
            draw.modern_vertices = Some(mod_start..mod_end);
            draw.modern_material = Some(kit_mat);
        } else {
            // Hybrid draw: unmatched CCs stay on the original draw with their authentic Ubisoft
            // material; matched CCs emit on a single companion `vertices: 0..0` draw with our PBR atlas.
            stats.hybrid_draws += 1;
            let unm_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&unmatched_verts);
            let unm_end = scene.vertices.len() as u32;
            {
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(unm_start..unm_end);
                draw.modern_material = None;
            }

            let mut lo = Vec3::MAX;
            let mut hi = Vec3::MIN;
            let mut sum = Vec3::ZERO;
            for v in &matched_verts {
                let p = Vec3::from(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
                sum += p;
            }
            let center = sum / matched_verts.len() as f32;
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
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Pre-Aligned Canonical 2003 Vertex & Triangle Templates (49 Templates)
// =============================================================================
const TMPL_RAZ_OVEN_FIREPLACE_VERTS: &[[f32; 3]] = &[
    [-2.557688, -3.544083, -3.959399], [-2.557690, 3.486995, -3.959399], [-2.559597, 1.167944, -4.436528],
    [-2.559597, -1.333588, -4.852768], [-2.557688, -3.567243, -4.852768], [-2.557690, 3.503960, -4.852768],
    [-2.559597, 1.330805, -4.852768], [-2.559597, -1.172476, -4.437304], [-1.850662, 1.255264, -4.852768],
    [-1.850664, 1.084609, -4.436528], [-1.850662, -1.091584, -4.437304], [-1.850664, -1.248687, -4.852768],
    [0.302593, 0.385755, 0.334976], [-0.196913, 0.344092, 0.234734], [-0.196533, 0.413238, 0.481135],
    [0.320738, 0.320779, 0.102520], [-0.198328, 0.156692, 0.049870], [0.333811, 0.144106, -0.071879],
    [-0.199137, -0.099101, -0.021835], [0.338755, -0.097228, -0.139524], [-0.198328, -0.354901, 0.049870],
    [0.333809, -0.338537, -0.071879], [-0.196913, -0.542381, 0.234732], [0.320740, -0.515223, 0.102521],
    [-0.196533, -0.611805, 0.481135], [0.302593, -0.580355, 0.334976], [-0.196533, -0.099282, 0.481135],
    [-0.588131, -3.987496, -3.959408], [-1.857046, -3.836570, -3.959399], [-1.539907, -4.456219, -3.959399],
    [-0.588135, 4.778607, -3.959433], [-1.539907, 4.456774, -3.959399], [-0.588131, 3.970692, -3.959498],
    [-0.588131, 1.763843, -3.959399], [-1.857046, 3.837123, -3.959399], [-0.588131, -1.800612, -3.959399],
    [-0.588135, -4.777301, -3.959406], [2.559595, 4.779013, -3.959435], [2.559597, 3.971261, -3.959500],
    [2.169497, 2.672874, -3.336356], [0.620062, 1.701416, -3.335141], [2.169497, -2.711490, -3.336384],
    [2.559597, -3.987825, -3.959408], [2.559597, -4.777713, -3.959406], [-1.857046, -3.858443, -4.852770],
    [-1.539906, -4.481583, -4.852770], [-0.588135, -4.793345, -4.852768], [2.559597, -4.793345, -4.852768],
    [2.559595, 4.793345, -4.852768], [-0.588135, 4.793345, -4.852768], [-1.539907, 4.481581, -4.852770],
    [-1.857046, 3.858442, -4.852770], [-0.386494, 3.875520, -2.843754], [-0.491482, 3.994567, -3.396161],
    [-0.482388, -4.135525, -3.233668], [2.559597, 3.995964, -3.396557], [-0.386492, -4.067711, -2.441527],
    [2.559597, -4.138376, -3.234625], [2.559595, -4.067916, -2.441571], [-0.501549, 1.808004, -3.336333],
    [-0.312384, 3.168714, -1.912009], [-0.350376, -3.706560, -1.755742], [-0.349287, 3.587854, -2.341996],
    [2.559597, 3.603680, -2.343821], [2.559597, 3.876189, -2.844399], [2.559595, 3.159355, -1.896561],
    [-0.283697, 2.759724, -1.696778], [-0.283697, -2.752901, -1.176204], [2.559597, -3.177060, -1.290474],
    [2.559597, -2.752901, -1.176204], [0.309566, 1.516656, 0.992796], [2.176222, 1.611459, 1.003653],
    [2.172157, -1.767627, 1.003653], [0.502705, -2.564955, -3.335141], [0.306152, -1.672132, 0.994365],
    [0.435215, -1.433904, -1.448285], [-0.501558, -1.853140, -3.336394], [-0.308861, -1.511728, -1.447993],
    [-0.208239, 2.254176, -0.209985], [2.559597, 2.254179, -0.210255], [2.559595, 2.759724, -1.696778],
    [-0.208263, -2.414244, -0.057168], [-0.229717, -2.393839, 1.223944], [2.559597, -2.377577, -0.056233],
    [2.559595, -2.393841, 1.223944], [0.309494, -0.118611, 0.993721], [-0.196518, 1.035311, 0.468537],
    [-0.255623, -0.096269, 1.735621], [-0.264610, 0.951184, 1.885458], [-0.264505, -1.174724, 1.883765],
    [-0.196518, -1.204556, 0.468585], [-0.264383, 2.472307, 1.881800], [2.559595, 2.472307, 1.881802],
    [2.559595, 2.162501, 1.223944], [-0.229717, 2.162500, 1.223944], [2.559597, -2.657931, 1.846062],
    [-0.262186, -2.657931, 1.846062], [-0.288120, 1.984351, 2.235959], [-0.287380, -2.256622, 2.225655],
    [2.559416, 0.949733, 1.885362], [2.559414, 1.984351, 2.235959], [2.559416, -1.175636, 1.883840],
    [2.559416, -0.097482, 1.735621], [-0.314560, 3.044595, 2.553811], [2.559595, 3.044595, 2.553810],
    [2.559595, -3.129429, 2.325023], [-0.294647, -3.129428, 2.325020], [-0.320988, 2.512087, 2.616785],
    [-0.310047, -2.801353, 2.524040], [2.559414, 2.512087, 2.616786], [2.559414, -2.801357, 2.524040],
    [2.559414, -2.256622, 2.225655], [-0.389656, 3.391490, 3.385499], [2.559595, 3.391490, 3.385499],
    [2.559595, -3.610334, 2.860489], [-0.338629, -3.610330, 2.860488], [-0.379080, 2.890919, 3.257324],
    [-0.344917, -3.307223, 2.929822], [2.559414, 2.890919, 3.257323], [2.559414, -3.307224, 2.929822],
    [-0.472105, 3.356825, 4.095163], [2.559595, 3.356825, 4.095165], [2.559595, -3.858188, 3.490578],
    [-0.400776, -3.858187, 3.490577], [-0.459089, 2.909120, 3.956268], [-0.397449, -3.576118, 3.459179],
    [2.559414, 2.909120, 3.956268], [2.559414, -3.576121, 3.459179], [0.620066, -1.752289, -3.335141],
    [0.502701, 2.519636, -3.335120], [-0.545660, 2.643897, 4.709296], [2.559595, 2.643896, 4.709296],
    [2.559595, -3.692873, 3.998783], [-0.459091, -3.692871, 3.998784], [-0.513718, 2.413179, 4.462168],
    [-0.446369, -3.490818, 3.893159], [2.559414, 2.413180, 4.462166], [2.559414, -3.490818, 3.893159],
    [0.435211, 1.336544, -1.220921], [-0.588131, 1.608766, 4.852769], [2.559595, 1.608767, 4.852770],
    [2.559595, -3.375121, 4.253730], [-0.491098, -3.375119, 4.253730], [-0.555553, 1.646571, 4.633836],
    [-0.473738, -3.259830, 4.117269], [2.559414, 1.646571, 4.633842], [2.559414, -3.259830, 4.117269],
    [-0.582695, 0.629250, 4.742859], [2.559595, 0.767042, 4.769179], [-0.554365, 0.739864, 4.556657],
    [2.559414, 0.720410, 4.553360], [2.559414, -0.179621, 4.293744], [2.559595, -2.845614, 4.339988],
    [-0.502346, -2.845613, 4.339988], [-0.485214, -2.866545, 4.207933], [2.559414, -2.866546, 4.207934],
    [0.348583, 1.414228, -0.277149], [-0.201239, 1.501086, -0.167716], [0.348583, -1.537698, -0.277149],
    [-0.201239, -1.625193, -0.167716], [0.303524, 0.967455, 0.323091], [-0.199957, 1.266233, -0.083605],
    [0.342943, 1.186783, -0.197799], [-0.197477, 1.105293, 0.146192], [0.327040, 1.033819, 0.018990],
    [-0.199959, -1.420225, -0.083605], [0.342943, -1.340209, -0.197799], [-0.197477, -1.270934, 0.146192],
    [0.327040, -1.198826, 0.018990], [0.303556, -1.142461, 0.323135], [-0.496529, -0.858364, 3.974082],
    [2.559595, -0.858364, 3.974083], [2.559595, -0.314264, 4.457196], [-0.551661, -0.314264, 4.457193],
    [-0.480452, -0.735076, 3.929952], [-0.527456, -0.179622, 4.293743], [2.559414, -0.735076, 3.929951],
    [-0.425404, -0.894930, 3.355559], [2.559595, -0.894930, 3.355561], [-0.422722, -0.779490, 3.408223],
    [2.559414, -0.779490, 3.408222], [-0.364763, -0.581660, 2.922013], [2.559595, -0.581660, 2.922017],
    [-0.379791, -0.520254, 3.041497], [2.559414, -0.520254, 3.041497], [-0.343939, 0.050836, 2.795455],
    [2.559595, 0.050836, 2.795456], [-0.356138, 0.036317, 2.901061], [2.559414, 0.036315, 2.901062],
    [-0.349215, 0.568016, 3.032410], [2.559595, 0.568014, 3.032413], [-0.357248, 0.501237, 3.096742],
    [2.559414, 0.501236, 3.096745], [-0.378580, 0.645070, 3.430188], [2.559595, 0.645070, 3.430190],
    [-0.383142, 0.576310, 3.443450], [2.559414, 0.576310, 3.443449], [2.559595, -2.237305, 4.202030],
    [-0.484461, -2.237304, 4.202031], [-0.470875, -2.300872, 4.063856], [2.559414, -2.300875, 4.063859],
    [2.559593, -1.819362, 3.822724], [-0.438061, -1.819360, 3.822724], [-0.435385, -1.934147, 3.759903],
    [2.559414, -1.934149, 3.759903], [2.559595, -1.717348, 3.398822], [-0.391027, -1.717347, 3.398822],
    [-0.398516, -1.841411, 3.410525], [2.559414, -1.841410, 3.410525], [2.559595, -1.842438, 3.112961],
    [-0.362181, -1.842437, 3.112960], [-0.374186, -1.921765, 3.224920], [2.559414, -1.921763, 3.224921],
    [2.559593, -2.107119, 2.968012], [-0.348438, -2.107119, 2.968012], [-0.360914, -2.110305, 3.109769],
    [2.559412, -2.110303, 3.109767], [2.559595, -2.357148, 2.936468], [-0.345528, -2.357146, 2.936466],
    [-0.356722, -2.344570, 3.046550], [2.559414, -2.344570, 3.046551], [2.559595, -2.614410, 3.071379],
    [-0.356293, -2.614410, 3.071379], [-0.363861, -2.537956, 3.149907], [2.559414, -2.537956, 3.149907],
    [-0.314505, -3.200377, -1.325928], [2.559597, -3.691551, -1.755288], [-0.308872, 1.408731, -1.448132],
];
const TMPL_RAZ_OVEN_FIREPLACE_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 0], [5, 6, 1], [6, 2, 1], [0, 7, 3], [0, 2, 7], [2, 7, 7], [7, 2, 2],
    [8, 9, 2], [2, 6, 8], [10, 11, 3], [3, 7, 10], [11, 10, 9], [9, 8, 11], [12, 13, 14], [12, 15, 13],
    [15, 16, 13], [15, 17, 16], [17, 18, 16], [17, 19, 18], [19, 20, 18], [19, 21, 20], [21, 22, 20], [21, 23, 22],
    [23, 24, 22], [23, 25, 24], [26, 14, 13], [26, 13, 16], [26, 16, 18], [26, 18, 20], [26, 20, 22], [26, 22, 24],
    [27, 28, 29], [30, 31, 32], [33, 32, 34], [31, 34, 32], [33, 34, 1], [35, 33, 0], [35, 28, 27], [27, 29, 36],
    [37, 30, 32], [32, 38, 37], [39, 40, 41], [42, 27, 43], [36, 43, 27], [1, 34, 5], [4, 44, 0], [29, 28, 45],
    [44, 45, 28], [36, 29, 46], [45, 46, 29], [43, 36, 47], [46, 47, 36], [30, 37, 48], [48, 49, 30], [31, 30, 49],
    [49, 50, 31], [34, 31, 51], [50, 51, 31], [33, 52, 53], [35, 27, 54], [53, 55, 38], [55, 53, 52], [42, 54, 27],
    [56, 57, 58], [33, 59, 60], [35, 56, 61], [62, 63, 64], [65, 60, 66], [58, 61, 56], [67, 68, 69], [70, 39, 71],
    [72, 71, 39], [39, 41, 72], [73, 74, 41], [75, 76, 77], [66, 60, 59], [67, 77, 76], [78, 79, 80], [80, 66, 78],
    [69, 81, 67], [82, 83, 84], [85, 71, 72], [86, 87, 88], [82, 89, 90], [91, 92, 93], [93, 94, 91], [95, 96, 82],
    [82, 84, 95], [97, 91, 94], [24, 90, 87], [98, 82, 96], [99, 88, 87], [88, 99, 100], [89, 101, 102], [101, 89, 98],
    [103, 104, 92], [92, 91, 103], [105, 106, 96], [96, 95, 105], [107, 103, 91], [91, 97, 107], [106, 108, 98], [98, 96, 106],
    [109, 107, 97], [97, 100, 109], [108, 110, 111], [111, 98, 108], [112, 113, 104], [104, 103, 112], [114, 115, 106], [106, 105, 114],
    [116, 112, 103], [103, 107, 116], [115, 117, 108], [108, 106, 115], [118, 116, 107], [107, 109, 118], [117, 119, 110], [110, 108, 117],
    [120, 121, 113], [113, 112, 120], [122, 123, 115], [115, 114, 122], [124, 120, 112], [112, 116, 124], [123, 125, 117], [117, 115, 123],
    [126, 124, 116], [116, 118, 126], [125, 127, 119], [119, 117, 125], [128, 41, 40], [74, 72, 41], [74, 85, 72], [70, 129, 39],
    [39, 129, 40], [41, 128, 73], [130, 131, 121], [121, 120, 130], [132, 133, 123], [123, 122, 132], [134, 130, 120], [120, 124, 134],
    [133, 135, 125], [125, 123, 133], [136, 134, 124], [124, 126, 136], [135, 137, 127], [127, 125, 135], [40, 138, 59], [139, 140, 131],
    [131, 130, 139], [141, 142, 133], [133, 132, 141], [143, 139, 130], [130, 134, 143], [142, 144, 135], [135, 133, 142], [145, 143, 134],
    [134, 136, 145], [144, 146, 137], [137, 135, 144], [147, 148, 140], [140, 139, 147], [149, 147, 139], [139, 143, 149], [150, 149, 143],
    [149, 150, 151], [152, 153, 142], [142, 141, 152], [153, 154, 144], [144, 142, 153], [154, 155, 146], [146, 144, 154], [138, 156, 157],
    [66, 157, 78], [86, 14, 87], [158, 75, 159], [67, 81, 159], [94, 86, 88], [12, 14, 86], [160, 12, 86], [156, 161, 157],
    [156, 162, 161], [162, 163, 161], [162, 164, 163], [164, 86, 163], [164, 160, 86], [94, 157, 161], [94, 161, 163], [94, 163, 86],
    [158, 159, 165], [158, 165, 166], [166, 165, 167], [166, 167, 168], [168, 167, 90], [168, 90, 169], [82, 165, 159], [82, 167, 165],
    [82, 90, 167], [25, 90, 24], [89, 82, 98], [26, 87, 14], [25, 169, 90], [24, 87, 26], [85, 70, 71], [100, 97, 88],
    [94, 88, 97], [87, 102, 99], [98, 111, 101], [102, 87, 89], [89, 87, 90], [170, 171, 172], [172, 173, 170], [174, 170, 173],
    [173, 175, 174], [176, 174, 175], [175, 151, 176], [177, 178, 171], [171, 170, 177], [179, 177, 170], [170, 174, 179], [180, 179, 174],
    [174, 176, 180], [181, 182, 178], [178, 177, 181], [183, 181, 177], [177, 179, 183], [184, 183, 179], [179, 180, 184], [185, 186, 182],
    [182, 181, 185], [187, 185, 181], [181, 183, 187], [188, 187, 183], [183, 184, 188], [189, 190, 186], [186, 185, 189], [191, 189, 185],
    [185, 187, 191], [192, 191, 187], [187, 188, 192], [193, 194, 190], [190, 189, 193], [195, 193, 189], [189, 191, 195], [196, 195, 191],
    [191, 192, 196], [197, 198, 153], [153, 152, 197], [198, 199, 154], [154, 153, 198], [199, 200, 155], [155, 154, 199], [201, 202, 198],
    [198, 197, 201], [202, 203, 199], [199, 198, 202], [203, 204, 200], [200, 199, 203], [205, 206, 202], [202, 201, 205], [206, 207, 203],
    [203, 202, 206], [207, 208, 204], [204, 203, 207], [209, 210, 206], [206, 205, 209], [210, 211, 207], [207, 206, 210], [211, 212, 208],
    [208, 207, 211], [213, 214, 210], [210, 209, 213], [214, 215, 211], [211, 210, 214], [215, 216, 212], [212, 211, 215], [217, 218, 214],
    [214, 213, 217], [218, 219, 215], [215, 214, 218], [219, 220, 216], [216, 215, 219], [221, 222, 218], [218, 217, 221], [222, 223, 219],
    [219, 218, 222], [223, 224, 220], [220, 219, 223], [196, 194, 193], [193, 195, 196], [94, 93, 79], [78, 157, 94], [79, 78, 94],
    [82, 81, 83], [69, 83, 81], [81, 82, 159], [175, 173, 147], [148, 147, 173], [173, 172, 148], [151, 175, 149], [147, 149, 175],
    [143, 145, 150], [66, 80, 65], [64, 52, 62], [33, 62, 52], [67, 225, 68], [226, 68, 225], [76, 225, 67], [28, 0, 44],
    [35, 0, 28], [51, 5, 34], [33, 1, 0], [76, 59, 35], [33, 35, 59], [138, 227, 59], [66, 59, 227], [75, 128, 76],
    [225, 76, 35], [128, 40, 59], [59, 76, 128], [221, 224, 223], [223, 222, 221], [138, 157, 227], [66, 227, 157], [67, 159, 77],
    [75, 77, 159], [38, 32, 53], [33, 53, 32], [52, 64, 55], [33, 60, 62], [63, 62, 60], [60, 65, 63], [42, 57, 54],
    [35, 54, 56], [56, 54, 57], [58, 226, 61], [35, 61, 225], [61, 226, 225],
];

const TMPL_RAZ_OVEN_CABINET_VERTS: &[[f32; 3]] = &[
    [0.008047, -0.847782, 0.657614], [0.029791, -0.475735, 0.713166], [0.044138, -0.847500, 0.794166],
    [-0.004122, -0.462219, 0.584343], [-0.089769, -0.848835, 0.555165], [-0.096338, -0.452484, 0.487693],
    [-0.223280, -0.849438, 0.515427], [-0.222303, -0.448799, 0.450205], [-0.356794, -0.848835, 0.555165],
    [-0.348253, -0.452484, 0.487692], [-0.454649, -0.847782, 0.657613], [-0.440474, -0.462219, 0.584343],
    [-0.490885, -0.847500, 0.794166], [-0.474470, -0.475735, 0.713166], [-0.223375, -0.847500, 0.794166],
    [2.195227, -0.988987, -2.355412], [0.518576, -1.205345, -3.447690], [2.285261, -0.903900, -2.982183],
    [2.512564, 1.129154, -3.034606], [2.167665, 0.967102, -3.591800], [0.593580, -1.074684, -2.879610],
    [1.857115, -0.961277, -1.840478], [1.363703, -0.840988, -1.541501], [2.018782, 1.205345, -1.677562],
    [2.404631, 1.205345, -2.289021], [1.404196, 1.141293, -1.302642], [0.949808, -0.772556, -1.386518],
    [-1.025530, 0.996525, -2.527133], [-0.995058, -0.912422, -0.872084], [-0.995058, 0.996525, -0.872084],
    [-0.536676, -1.074692, -3.144588], [-0.656824, -0.376957, -1.109758], [-0.685431, -0.931164, -1.109486],
    [-1.034098, -0.935368, -2.560143], [0.750189, 0.996525, -0.457229], [0.657404, -0.856220, -0.456977],
    [1.051889, 1.033283, -1.100124], [-1.017168, -0.856236, 0.185418], [-0.306005, -0.920578, 1.722865],
    [0.193823, -0.847488, 0.853250], [0.218569, -0.898205, 1.652764], [-0.629488, -0.847488, 0.853296],
    [0.218035, 0.996391, 1.652674], [0.577135, 0.996391, 1.379197], [-0.021173, -0.932049, 1.942601],
    [-0.021177, 1.205208, 1.942601], [-0.480730, -0.953335, 2.180665], [-0.480734, 1.205341, 2.180666],
    [-0.306005, 1.205345, 1.722867], [-0.193541, -0.958019, 2.285955], [-0.193541, 1.205208, 2.285954],
    [-0.546175, -0.999626, 2.808038], [-0.546175, 1.205341, 2.808038], [-0.365641, -0.997147, 2.778805],
    [-0.365644, 1.205208, 2.778805], [-0.440367, -1.043060, 3.281195], [-0.440371, 1.205341, 3.281193],
    [-0.311045, -1.033585, 3.182855], [-0.311045, 1.205208, 3.182855], [0.331602, -0.376957, -0.863098],
    [0.554399, -0.239277, -2.878500], [-0.236998, -1.066902, 3.518559], [-0.236998, 1.205341, 3.518559],
    [-0.163206, -1.053970, 3.391510], [-0.163206, 1.205208, 3.391510], [0.101912, -1.075279, 3.598867],
    [0.101908, 1.205341, 3.598868], [0.088511, -1.062515, 3.475920], [0.088511, 1.205208, 3.475920],
    [0.333101, -0.441483, 0.158992], [0.365030, -0.851006, 0.260878], [0.358137, -0.931171, -1.074638],
    [-0.751940, -0.441479, 0.158992], [-0.784101, -0.851006, 0.260878], [0.567408, -0.872215, 0.859581],
    [0.168882, -0.475040, 0.717836], [0.278704, -0.850052, 0.339187], [0.249502, -0.445683, 0.232869],
    [0.219545, -0.848202, 0.553135], [0.193277, -0.457527, 0.434707], [-0.708761, -0.850052, 0.339188],
    [-0.679350, -0.445683, 0.232869], [-0.653887, -0.848202, 0.553135], [-0.627382, -0.457527, 0.434707],
    [-0.606665, -0.475018, 0.717877], [0.577135, -0.915714, 1.379194], [0.491251, -1.061954, 3.470424],
    [0.491251, 1.205341, 3.470424], [0.450563, -1.051838, 3.341779], [0.450563, 1.205208, 3.341783],
    [0.758749, -1.027397, 3.117277], [0.758749, 1.205341, 3.117277], [0.685282, -1.025406, 3.058789],
    [0.685282, 1.205208, 3.058789], [0.824041, -0.992363, 2.722610], [0.824041, 1.205341, 2.722610],
    [0.744635, -0.997944, 2.733506], [0.744635, 1.205208, 2.733506], [0.743979, -0.970879, 2.456462],
    [0.743979, 1.205341, 2.456464], [0.693205, -0.979820, 2.560703], [0.693205, 1.205208, 2.560703],
    [0.574572, -0.960644, 2.321512], [0.574572, 1.205341, 2.321512], [0.572535, -0.969936, 2.453492],
    [0.572535, 1.205208, 2.453490], [0.414549, -0.958473, 2.292141], [0.414545, 1.205341, 2.292142],
    [0.422594, -0.966812, 2.394634], [0.422594, 1.205208, 2.394634], [0.249887, -0.966492, 2.417749],
    [0.249887, 1.205341, 2.417750], [0.298822, -0.972130, 2.490862], [0.298822, 1.205208, 2.490862],
    [0.567408, 0.996525, 0.859581], [-1.003691, 0.996525, 0.186288], [-0.866415, 0.996525, -3.447700],
    [-0.499605, -0.239273, -3.143421], [-0.866293, -1.139172, -3.447700], [-0.475630, -1.190487, -3.447690],
    [1.998793, -0.911682, -3.416389], [-0.581923, 1.205341, 2.448009], [-0.581923, -0.991344, 2.448010],
    [-0.528299, 1.205341, 1.736458], [-0.528299, -0.935410, 1.736459], [-0.902308, -0.983467, 2.328676],
    [-0.998892, -0.940197, 1.732312], [-0.902308, 1.205208, 2.328675], [-0.998892, 1.205208, 1.732312],
    [-0.604109, 1.205341, 3.108734], [-0.604113, -1.052753, 3.108732], [-0.890657, -1.043060, 2.979415],
    [-0.890657, 1.205208, 2.979415], [-0.923269, 1.205341, 3.739156], [-0.923269, -1.107540, 3.739156],
    [-1.070936, -1.083748, 3.509070], [-1.070932, 1.205208, 3.509069], [-1.345724, 1.205341, 3.952803],
    [-1.345724, -1.139172, 3.952801], [-1.321524, -1.114906, 3.748967], [-1.321524, 1.205208, 3.748972],
    [-1.703333, 1.205341, 4.019713], [-1.791525, -1.135124, 3.995209], [-1.720728, -1.114021, 3.821848],
    [-1.733179, 1.205208, 3.818778], [-2.054739, 1.205208, 3.679030], [-2.430216, 1.205341, 3.381415],
    [-2.430220, -1.070946, 3.381414], [-2.140913, 1.205341, 3.831210], [-2.140913, -1.112007, 3.831208],
    [-2.351309, -1.058971, 3.340329], [-2.054739, -1.093983, 3.679029], [-2.351309, 1.205208, 3.340328],
    [-2.512564, 1.205341, 2.805549], [-2.512564, -1.017967, 2.805548], [-2.438677, -1.015972, 2.854580],
    [-2.438677, 1.205208, 2.854579], [-2.312059, 1.205341, 2.401906], [-2.312059, -0.972801, 2.401902],
    [-2.272757, -0.983997, 2.513146], [-2.272757, 1.205208, 2.513146], [-1.907236, 1.205341, 2.284075],
    [-1.907236, -0.957291, 2.284072], [-1.916533, -0.966377, 2.382396], [-1.916533, 1.205208, 2.382396],
    [-1.576223, 1.205341, 2.504689], [-1.576223, -0.961220, 2.504686], [-1.618963, -0.967205, 2.564583],
    [-1.618963, 1.205208, 2.564584], [-1.526903, 1.205345, 2.875032], [-1.526903, -0.983093, 2.875031],
    [-1.570913, -0.986492, 2.887378], [-1.570913, 1.205208, 2.887378], [1.128485, -0.935242, -3.745199],
    [0.548632, -1.016052, -3.711357], [-0.052588, -0.934464, -3.745199], [-0.397478, -0.937454, -3.745199],
    [1.524405, -0.935501, -3.745199], [1.708464, 0.299412, -3.774890], [1.702322, 0.601616, -3.745199],
    [-0.401896, -0.443111, -3.745199], [1.419371, -0.795235, -3.888268], [1.230944, -0.795963, -3.888268],
    [1.403811, -0.742065, -4.019713], [-0.113756, -0.801140, -3.888268], [-0.264971, -0.801720, -3.888268],
    [-0.112040, -0.754185, -4.019713], [1.586981, 0.739983, -3.888268], [1.306398, 0.601875, -3.745199],
    [1.399340, 0.739262, -3.888268], [1.566614, 0.761703, -4.019713], [1.693319, 1.075172, -3.620023],
    [1.563295, 0.880924, -4.019713], [1.584944, 0.916275, -3.888268], [-0.147688, 0.734093, -3.888268],
    [-0.420103, 0.602882, -3.745199], [-0.298220, 0.733513, -3.888268], [-0.153910, 0.749588, -4.019712],
    [-0.421034, 1.083965, -3.620023], [-0.304071, 0.909790, -3.888268], [-0.292685, 0.867722, -4.019713],
    [-0.289362, 0.748505, -4.019712], [1.225504, -0.610645, -3.888268], [1.515856, -0.444378, -3.745199],
    [1.413149, -0.609924, -3.888268], [1.241976, -0.637043, -4.019713], [-0.267378, -0.616394, -3.888268],
    [-0.061140, -0.443336, -3.745199], [-0.116846, -0.615814, -3.888268], [-0.250452, -0.648972, -4.019713],
    [1.400850, -0.635773, -4.019713], [1.119932, -0.444115, -3.745199], [1.244936, -0.743336, -4.019713],
    [-0.115000, -0.647892, -4.019712], [-0.247492, -0.755268, -4.019713], [-0.055967, 0.602642, -3.745199],
    [1.407740, 0.760433, -4.019713], [-0.415522, 0.298882, -3.774890], [-1.189150, 1.205208, 1.550411],
    [-1.189150, -0.940197, 1.550409],
];
const TMPL_RAZ_OVEN_CABINET_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 3, 0], [5, 3, 4], [6, 5, 4], [7, 5, 6], [8, 7, 6], [9, 7, 8],
    [10, 9, 8], [11, 9, 10], [12, 11, 10], [13, 11, 12], [2, 14, 0], [0, 14, 4], [4, 14, 6], [6, 14, 8],
    [8, 14, 10], [10, 14, 12], [15, 16, 17], [18, 17, 19], [17, 18, 15], [20, 21, 22], [23, 21, 24], [22, 25, 26],
    [27, 28, 29], [30, 31, 32], [22, 26, 20], [32, 33, 30], [34, 35, 36], [26, 36, 35], [37, 29, 28], [38, 39, 40],
    [41, 12, 38], [42, 40, 43], [44, 38, 40], [45, 44, 42], [40, 42, 44], [46, 47, 38], [48, 38, 47], [49, 46, 44],
    [38, 44, 46], [50, 49, 45], [44, 45, 49], [51, 52, 46], [47, 46, 52], [53, 51, 49], [46, 49, 51], [54, 53, 50],
    [49, 50, 53], [55, 56, 51], [52, 51, 56], [57, 55, 53], [51, 53, 55], [58, 57, 54], [53, 54, 57], [59, 60, 20],
    [61, 62, 55], [56, 55, 62], [63, 61, 57], [55, 57, 61], [64, 63, 58], [57, 58, 63], [65, 66, 61], [62, 61, 66],
    [67, 65, 63], [61, 63, 65], [68, 67, 64], [63, 64, 67], [69, 59, 70], [71, 26, 35], [2, 39, 38], [31, 72, 73],
    [37, 28, 73], [39, 74, 40], [2, 1, 39], [1, 75, 39], [76, 69, 70], [77, 69, 76], [78, 77, 76], [79, 77, 78],
    [39, 79, 78], [75, 79, 39], [70, 74, 76], [76, 74, 78], [78, 74, 39], [73, 72, 80], [80, 72, 81], [80, 81, 82],
    [82, 81, 83], [82, 83, 41], [41, 83, 84], [41, 13, 12], [38, 14, 2], [84, 13, 41], [38, 12, 14], [85, 43, 40],
    [40, 74, 85], [86, 87, 65], [66, 65, 87], [88, 86, 67], [65, 67, 86], [89, 88, 68], [67, 68, 88], [90, 91, 86],
    [87, 86, 91], [92, 90, 88], [86, 88, 90], [93, 92, 89], [88, 89, 92], [94, 95, 90], [91, 90, 95], [96, 94, 92],
    [90, 92, 94], [97, 96, 93], [92, 93, 96], [98, 99, 94], [95, 94, 99], [100, 98, 96], [94, 96, 98], [101, 100, 97],
    [96, 97, 100], [102, 103, 98], [99, 98, 103], [104, 102, 100], [98, 100, 102], [105, 104, 101], [100, 101, 104], [106, 107, 102],
    [103, 102, 107], [108, 106, 104], [102, 104, 106], [109, 108, 105], [104, 105, 108], [110, 111, 106], [107, 106, 111], [112, 110, 108],
    [106, 108, 110], [113, 112, 109], [108, 109, 112], [114, 74, 34], [70, 35, 74], [35, 34, 74], [115, 29, 37], [36, 26, 25],
    [15, 24, 21], [20, 16, 15], [33, 28, 27], [27, 116, 33], [33, 32, 28], [71, 59, 20], [20, 26, 71], [117, 31, 30],
    [30, 118, 119], [113, 111, 112], [110, 112, 111], [70, 59, 71], [71, 35, 70], [73, 28, 32], [32, 31, 73], [120, 19, 17],
    [17, 16, 120], [24, 15, 18], [20, 15, 21], [21, 23, 22], [25, 22, 23], [118, 30, 33], [116, 118, 33], [121, 122, 123],
    [124, 123, 122], [122, 125, 124], [126, 124, 125], [125, 127, 126], [128, 126, 127], [129, 130, 121], [122, 121, 130], [130, 131, 122],
    [125, 122, 131], [131, 132, 125], [127, 125, 132], [133, 134, 129], [130, 129, 134], [134, 135, 130], [131, 130, 135], [135, 136, 131],
    [132, 131, 136], [137, 138, 133], [134, 133, 138], [138, 139, 134], [135, 134, 139], [139, 140, 135], [136, 135, 140], [141, 142, 137],
    [138, 137, 142], [142, 143, 138], [139, 138, 143], [143, 144, 139], [144, 143, 145], [146, 147, 148], [149, 148, 147], [147, 150, 149],
    [151, 149, 150], [150, 152, 151], [145, 151, 152], [153, 154, 146], [147, 146, 154], [154, 155, 147], [150, 147, 155], [155, 156, 150],
    [152, 150, 156], [157, 158, 153], [154, 153, 158], [158, 159, 154], [155, 154, 159], [159, 160, 155], [156, 155, 160], [161, 162, 157],
    [158, 157, 162], [162, 163, 158], [159, 158, 163], [163, 164, 159], [160, 159, 164], [165, 166, 161], [162, 161, 166], [166, 167, 162],
    [163, 162, 167], [167, 168, 163], [164, 163, 168], [169, 170, 165], [166, 165, 170], [170, 171, 166], [167, 166, 171], [171, 172, 167],
    [168, 167, 172], [169, 172, 170], [171, 170, 172], [149, 151, 142], [142, 141, 149], [148, 149, 141], [151, 145, 143], [143, 142, 151],
    [140, 139, 144], [74, 114, 85], [85, 114, 43], [119, 16, 30], [30, 16, 20], [30, 20, 117], [117, 20, 60], [173, 120, 16],
    [16, 119, 174], [175, 119, 176], [177, 120, 173], [178, 179, 19], [180, 176, 118], [181, 173, 182], [182, 183, 181], [184, 176, 185],
    [185, 186, 184], [187, 188, 189], [189, 190, 187], [191, 179, 187], [187, 192, 193], [194, 195, 196], [196, 197, 194], [196, 198, 199],
    [200, 201, 196], [202, 203, 204], [204, 205, 202], [206, 207, 208], [208, 209, 206], [204, 177, 181], [183, 210, 204], [173, 211, 202],
    [202, 212, 182], [208, 175, 184], [186, 213, 208], [176, 180, 206], [206, 214, 185], [210, 205, 204], [203, 177, 204], [211, 203, 202],
    [205, 212, 202], [213, 209, 208], [207, 175, 208], [180, 207, 206], [209, 214, 206], [201, 197, 196], [195, 198, 196], [215, 195, 194],
    [216, 190, 189], [179, 188, 187], [190, 192, 187], [120, 177, 203], [217, 116, 195], [177, 173, 181], [204, 181, 183], [212, 183, 182],
    [202, 182, 173], [175, 176, 184], [208, 184, 186], [214, 186, 185], [206, 185, 176], [187, 193, 191], [196, 199, 200], [120, 178, 19],
    [180, 118, 217], [203, 178, 120], [217, 118, 116], [16, 174, 173], [175, 174, 119], [118, 176, 119], [198, 195, 116], [179, 191, 19],
    [124, 38, 123], [123, 38, 48], [218, 219, 128], [126, 128, 219], [219, 218, 37], [115, 37, 218], [73, 126, 37], [219, 37, 126],
    [38, 124, 41], [82, 41, 80], [73, 80, 126], [124, 126, 41], [41, 126, 80],
];

const TMPL_RAZ_OVEN_BOOKCASE_VERTS: &[[f32; 3]] = &[
    [0.909369, 0.493254, 3.323909], [0.673750, 0.492378, 3.406023], [0.896269, 0.561852, 3.525751],
    [0.685709, 0.427853, 3.215605], [0.945255, 0.307411, 3.172476], [0.718225, 0.252408, 3.072745],
    [0.993130, 0.053538, 3.113739], [0.762646, 0.012745, 3.017334], [1.039415, -0.200635, 3.172476],
    [0.807058, -0.226891, 3.072744], [1.072527, -0.387071, 3.323908], [0.839579, -0.402350, 3.215605],
    [1.084932, -0.456083, 3.525751], [0.851566, -0.467031, 3.406023], [0.990601, 0.052885, 3.525751],
    [0.711531, 2.429821, -2.630248], [1.151628, 1.650626, -3.826392], [0.611076, 2.344420, -3.345112],
    [-1.552870, 2.126158, -3.469578], [-1.262856, 1.756289, -3.904297], [1.073072, 1.408778, -2.986697],
    [0.690504, 2.338928, -2.163641], [0.556471, 2.175146, -1.687769], [-1.648693, 2.081384, -2.032292],
    [-1.667641, 2.183613, -2.618958], [-1.523682, 1.879183, -1.437354], [0.523252, 1.849801, -1.395754],
    [-0.535423, -2.385524, -2.384228], [1.365711, -1.664382, -1.795161], [-0.558578, -2.260581, -1.673741],
    [1.475960, -1.130965, -2.954932], [0.979132, -1.327388, -1.768376], [1.324257, -1.302516, -1.767973],
    [1.439302, -1.892262, -2.395360], [-1.270597, 1.581125, 2.010392], [0.647024, 1.798874, 1.916939],
    [-1.335199, 1.658640, -1.111254], [1.308798, -1.771601, 2.597044], [1.087368, 0.069639, 4.318257],
    [0.772179, 1.147643, 3.522062], [0.817099, 1.190833, 4.334369], [1.154291, -1.002470, 3.653232],
    [-1.268364, 1.570071, 4.538718], [-1.304781, 1.766567, 4.415472], [0.441299, 1.574484, 0.074455],
    [0.554922, 1.259202, -2.985056], [0.432137, 1.623928, 3.000904], [0.653240, 1.726887, 3.018757],
    [0.772934, 1.672211, -0.238228], [1.008451, -1.485587, 3.030619], [1.259563, -1.544551, 3.063555],
    [0.635418, 1.979450, 3.619328], [0.553843, 1.055681, 3.477089], [0.698992, 1.473002, 3.058914],
    [0.470425, 1.417337, 3.042824], [0.726645, 1.310175, 3.298491], [0.502163, 1.246092, 3.253961],
    [1.209270, -1.280221, 3.141504], [0.973001, -1.294313, 3.102547], [1.171114, -1.087974, 3.354461],
    [0.934525, -1.086710, 3.318758], [0.921057, -1.014042, 3.585964], [0.695488, 1.976098, 4.210988],
    [-1.307867, 1.782223, 3.270615], [-0.565519, -2.223137, 1.678277], [-0.599136, -2.041759, -3.693211],
    [0.939129, -1.179798, -2.953207], [1.667641, -1.621472, -3.693211], [1.639774, -1.092743, -3.693198],
    [0.683229, 2.012508, -3.589247], [0.909718, 0.964186, -4.132952], [1.158482, 0.217849, -4.082928],
    [1.197910, -0.596496, -4.132952], [1.286316, -1.051445, -4.132952], [0.813110, 1.487360, -4.132952],
    [-0.863592, 1.428142, -4.176840], [-0.706392, 1.448883, -4.132952], [0.634253, -1.178336, -4.132952],
    [0.653505, 1.314240, -4.344426], [0.700605, 1.065456, -4.344426], [0.587067, 1.280659, -4.538718],
    [1.036736, -0.709960, -4.344426], [1.074532, -0.909608, -4.344426], [0.974277, -0.719189, -4.538718],
    [-0.860964, 1.262611, -4.344426], [-0.609783, 0.925709, -4.132952], [-0.814060, 1.014863, -4.344424],
    [-0.884678, 1.230381, -4.538718], [-1.329872, 1.321028, -3.947926], [-1.041382, 1.196801, -4.538718],
    [-1.093391, 1.216748, -4.344426], [-0.428396, -1.027879, -4.344424], [-0.188326, -1.355678, -4.132952],
    [-0.390768, -1.226629, -4.344424], [-0.447348, -1.039894, -4.538718], [-0.823729, -1.474711, -3.947926],
    [-0.622244, -1.277526, -4.344426], [-0.569450, -1.252177, -4.538718], [-0.412746, -1.218596, -4.538718],
    [0.457090, 1.012891, -4.344426], [0.166306, 1.355798, -4.132952], [0.410185, 1.260638, -4.344426],
    [0.487932, 1.041117, -4.538718], [0.830261, -0.958174, -4.344426], [0.551104, -0.728057, -4.132952],
    [0.792633, -0.759425, -4.344424], [0.869158, -0.927831, -4.538718], [0.447348, 1.250721, -4.538718],
    [0.262913, 0.832624, -4.132952], [0.627649, 1.071056, -4.538718], [0.834558, -0.749129, -4.538718],
    [1.008877, -0.897890, -4.538718], [-0.277178, -0.874505, -4.132952], [-0.844095, 1.020777, -4.538718],
    [-0.342772, -1.378041, -4.176840], [1.266457, -0.959341, 4.215422], [-0.833923, -1.235779, 4.335389],
    [-1.041203, -0.117401, 4.520463], [-0.612434, -2.429821, 4.292314], [1.450493, -1.917017, 4.184725],
    [-0.638187, -2.290866, 4.446257], [1.426544, -1.787786, 4.291975],
];
const TMPL_RAZ_OVEN_BOOKCASE_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 3, 0], [5, 3, 4], [6, 5, 4], [7, 5, 6], [8, 7, 6], [9, 7, 8],
    [10, 9, 8], [11, 9, 10], [12, 11, 10], [13, 11, 12], [2, 14, 0], [0, 14, 4], [4, 14, 6], [6, 14, 8],
    [8, 14, 10], [10, 14, 12], [15, 16, 17], [18, 17, 19], [17, 18, 15], [20, 21, 22], [23, 21, 24], [22, 25, 26],
    [27, 28, 29], [30, 31, 32], [22, 26, 20], [32, 33, 30], [34, 35, 36], [26, 36, 35], [37, 29, 28], [38, 39, 40],
    [41, 12, 38], [42, 40, 43], [44, 45, 20], [46, 44, 47], [48, 26, 35], [2, 39, 38], [31, 49, 50], [37, 28, 50],
    [39, 51, 40], [2, 1, 39], [1, 52, 39], [53, 46, 47], [54, 46, 53], [55, 54, 53], [56, 54, 55], [39, 56, 55],
    [52, 56, 39], [47, 51, 53], [53, 51, 55], [55, 51, 39], [50, 49, 57], [57, 49, 58], [57, 58, 59], [59, 58, 60],
    [59, 60, 41], [41, 60, 61], [41, 13, 12], [38, 14, 2], [61, 13, 41], [38, 12, 14], [62, 43, 40], [40, 51, 62],
    [63, 51, 34], [47, 35, 51], [35, 34, 51], [64, 29, 37], [36, 26, 25], [15, 24, 21], [20, 16, 15], [33, 28, 27],
    [27, 65, 33], [33, 32, 28], [48, 44, 20], [20, 26, 48], [66, 31, 30], [30, 67, 68], [47, 44, 48], [48, 35, 47],
    [50, 28, 32], [32, 31, 50], [69, 19, 17], [17, 16, 69], [24, 15, 18], [20, 15, 21], [21, 23, 22], [25, 22, 23],
    [67, 30, 33], [65, 67, 33], [51, 63, 62], [62, 63, 43], [68, 16, 30], [30, 16, 20], [30, 20, 66], [66, 20, 45],
    [70, 69, 16], [16, 68, 71], [72, 68, 73], [74, 69, 70], [75, 76, 19], [77, 73, 67], [78, 70, 79], [79, 80, 78],
    [81, 73, 82], [82, 83, 81], [84, 85, 86], [86, 87, 84], [88, 76, 84], [84, 89, 90], [91, 92, 93], [93, 94, 91],
    [93, 95, 96], [97, 98, 93], [99, 100, 101], [101, 102, 99], [103, 104, 105], [105, 106, 103], [101, 74, 78], [80, 107, 101],
    [70, 108, 99], [99, 109, 79], [105, 72, 81], [83, 110, 105], [73, 77, 103], [103, 111, 82], [107, 102, 101], [100, 74, 101],
    [108, 100, 99], [102, 109, 99], [110, 106, 105], [104, 72, 105], [77, 104, 103], [106, 111, 103], [98, 94, 93], [92, 95, 93],
    [112, 92, 91], [113, 87, 86], [76, 85, 84], [87, 89, 84], [69, 74, 100], [114, 65, 92], [74, 70, 78], [101, 78, 80],
    [109, 80, 79], [99, 79, 70], [72, 73, 81], [105, 81, 83], [111, 83, 82], [103, 82, 73], [84, 90, 88], [93, 96, 97],
    [69, 75, 19], [77, 67, 114], [100, 75, 69], [114, 67, 65], [16, 71, 70], [72, 71, 68], [67, 73, 68], [95, 92, 65],
    [76, 88, 19], [115, 38, 116], [116, 38, 117], [118, 119, 120], [121, 120, 119], [119, 118, 37], [64, 37, 118], [50, 121, 37],
    [119, 37, 121], [38, 115, 41], [59, 41, 57], [50, 57, 121], [115, 121, 41], [41, 121, 57], [121, 115, 116], [121, 116, 120],
    [38, 40, 42], [38, 42, 117],
];

const TMPL_RAZ_OVEN_BACKBOX_VERTS: &[[f32; 3]] = &[
    [-0.951529, 1.407451, -3.982486], [-1.094040, 1.676284, 3.982486], [-0.436573, -1.871096, 3.609782],
    [-0.383221, -1.658880, -3.852298], [0.522470, 1.680641, -3.982486], [0.448637, 1.871096, 3.963921],
    [1.094040, -1.587414, 3.609782], [1.090782, -1.385690, -3.852298],
];
const TMPL_RAZ_OVEN_BACKBOX_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 1], [1, 0, 4], [5, 6, 2], [2, 1, 5], [6, 7, 3], [3, 2, 6],
    [7, 4, 0], [0, 3, 7],
];

const TMPL_RAZ_OVEN_SHELF_VERTS: &[[f32; 3]] = &[
    [-0.153356, 1.836231, 0.146971], [-1.345395, 1.302221, 0.167428], [0.550200, 0.257414, 0.104348],
    [-0.563331, -0.227472, 0.121983], [1.345395, -1.311451, 0.096830], [0.157416, -1.843739, 0.117286],
    [-0.159034, 1.843740, -0.113331], [0.549933, 0.252548, -0.135325], [1.336993, -1.298454, -0.167428],
    [-1.345395, 1.302221, -0.064454], [-0.563331, -0.227472, -0.109899], [0.157416, -1.843740, -0.114595],
];
const TMPL_RAZ_OVEN_SHELF_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [2, 3, 4], [5, 4, 3], [6, 0, 7], [2, 7, 0], [7, 2, 8], [4, 8, 2],
    [9, 6, 7], [7, 10, 9], [10, 7, 8], [8, 11, 10],
];

const TMPL_RAZ_OVEN_DOORFRAME_VERTS: &[[f32; 3]] = &[
    [-0.693792, -0.004658, 1.820954], [0.374678, 0.191608, 1.795350], [-0.693792, 0.191608, 1.820954],
    [0.374678, -0.004658, 1.795350], [-0.517981, -0.004658, 1.602727], [0.274969, -0.004658, 1.658631],
    [-0.517981, 0.191608, 1.602727], [0.274969, 0.191608, 1.658631], [-0.618086, -0.064007, -0.098212],
    [-0.618086, 0.132259, -0.098212], [-0.475939, -0.064007, -0.065200], [-0.475939, 0.132259, -0.065200],
    [-0.467794, -0.191608, -1.820954], [-0.467794, 0.004658, -1.820954], [-0.322229, -0.191608, -1.545427],
    [-0.322229, 0.004658, -1.545427], [0.693792, -0.191608, -1.605548], [0.693792, 0.004658, -1.605548],
    [0.527674, -0.191608, -1.450308], [0.527674, 0.004658, -1.450308], [0.486048, -0.064007, 0.160194],
    [0.486048, 0.132259, 0.160194], [0.287283, -0.064007, 0.048035], [0.287283, 0.132259, 0.048035],
];
const TMPL_RAZ_OVEN_DOORFRAME_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 3, 0], [5, 3, 4], [6, 5, 4], [7, 5, 6], [2, 7, 6], [1, 7, 2],
    [8, 2, 9], [0, 2, 8], [10, 0, 8], [4, 0, 10], [11, 4, 10], [6, 4, 11], [9, 6, 11], [2, 6, 9],
    [12, 9, 13], [8, 9, 12], [14, 8, 12], [10, 8, 14], [15, 10, 14], [11, 10, 15], [13, 11, 15], [9, 11, 13],
    [16, 13, 17], [12, 13, 16], [18, 12, 16], [14, 12, 18], [19, 14, 18], [15, 14, 19], [17, 15, 19], [13, 15, 17],
    [20, 17, 21], [16, 17, 20], [22, 16, 20], [18, 16, 22], [23, 18, 22], [19, 18, 23], [21, 19, 23], [17, 19, 21],
    [3, 21, 1], [20, 21, 3], [5, 20, 3], [22, 20, 5], [7, 22, 5], [23, 22, 7], [1, 23, 7], [21, 23, 1],
];

const TMPL_RAZ_OVEN_KNOB_VERTS: &[[f32; 3]] = &[
    [0.052277, -0.071415, 0.112105], [0.000000, -0.142830, 0.000000], [0.123222, -0.071415, 0.010780],
    [0.070950, -0.071415, -0.101325], [-0.052277, -0.071415, -0.112105], [-0.123222, -0.071415, -0.010781],
    [-0.070950, -0.071415, 0.101324], [0.052277, 0.071415, 0.112105], [0.123222, 0.071415, 0.010780],
    [0.070950, 0.071415, -0.101325], [-0.052277, 0.071415, -0.112105], [-0.123222, 0.071415, -0.010781],
    [-0.070950, 0.071415, 0.101324], [0.000000, 0.142830, 0.000000],
];
const TMPL_RAZ_OVEN_KNOB_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 1, 3], [3, 1, 4], [4, 1, 5], [5, 1, 6], [6, 1, 0], [7, 0, 8], [8, 0, 2],
    [8, 2, 9], [9, 2, 3], [9, 3, 10], [10, 3, 4], [10, 4, 11], [11, 4, 5], [11, 5, 12], [12, 5, 6],
    [12, 6, 7], [7, 6, 0], [8, 13, 7], [9, 13, 8], [10, 13, 9], [11, 13, 10], [12, 13, 11], [7, 13, 12],
];

const TMPL_RAZ_WEAPONS_VERTS: &[[f32; 3]] = &[
    [0.712759, -0.875187, -1.779401], [0.700693, -0.906507, -1.677622], [0.698881, -0.954931, -1.691409],
    [0.706873, -0.937204, -1.723473], [0.691568, -0.874285, -1.779936], [0.692057, -0.936514, -1.723969],
    [0.698656, -0.970734, -1.753551], [0.697725, -1.004986, -1.752517], [0.699183, -0.967386, -1.796044],
    [0.698805, -0.990889, -1.826242], [0.678747, 0.018969, 0.059609], [0.679998, 0.057352, 0.147918],
    [0.676710, -0.039265, 0.158967], [0.675905, -0.055964, 0.114822], [0.686861, 0.432102, 0.977738],
    [0.688112, 0.470484, 1.066047], [0.684443, 0.363295, 1.081418], [0.683641, 0.346596, 1.037273],
    [0.691298, 0.694527, 1.796877], [0.802481, 0.633030, 1.833272], [0.741514, -0.215019, -0.225202],
    [0.601336, -0.254211, -0.208227], [0.573843, 0.642204, 1.830904], [0.603025, -0.209469, -0.226329],
    [0.681196, -0.209469, -0.226329], [0.603079, -0.469467, -0.784262], [0.679506, -0.254211, -0.208227],
    [0.665728, -0.493784, -0.769868], [0.668810, -0.291521, -0.193209], [0.730589, -0.474016, -0.783288],
    [0.745035, -0.251692, -0.210246], [0.812239, 0.572868, 1.870308], [0.628996, -0.099251, -0.271863],
    [0.679171, -0.064041, -0.286626], [0.676035, -0.268126, -0.905372], [0.674379, -0.174967, -0.240961],
    [0.558256, 0.581930, 1.868376], [0.683046, 0.533443, 1.896539], [0.694521, 0.789305, 1.640126],
    [0.727762, 0.737379, 1.674884], [0.692274, -0.152874, -0.256115], [0.675383, -0.131832, -0.267871],
    [0.656668, 0.739763, 1.674438], [0.656584, -0.151690, -0.256368], [0.729467, -0.341194, -0.859444],
    [0.634588, -0.294947, -0.887859], [0.614679, -0.336590, -0.860642], [0.725157, -0.103388, -0.270998],
    [0.714296, -0.298380, -0.886878], [0.714735, -0.240154, -0.969409], [0.856867, -0.350969, -0.924813],
    [0.704576, -0.513519, -1.106789], [0.538263, -0.533403, -0.855963], [0.569124, -0.343609, -0.912223],
    [0.696054, -0.610149, -0.852302], [0.872019, -0.538206, -0.869519], [0.718325, -0.150995, -0.895722],
    [0.904379, -0.276491, -0.810900], [0.488340, -0.470274, -0.671806], [0.525476, -0.265545, -0.801365],
    [0.695936, -0.546831, -0.623520], [0.923372, -0.478661, -0.683787], [0.705595, -0.410898, -0.717447],
    [0.719183, -0.799549, -2.775874], [0.751780, -0.882807, -2.593158], [0.677572, -0.880173, -2.593618],
    [0.747587, -0.890001, -2.100075], [0.666590, -0.888062, -2.101427], [0.720293, -0.606199, -2.778453],
    [0.710196, -0.723515, -2.202134], [0.655546, -0.847879, -1.910745], [0.706842, -0.761219, -1.897165],
    [0.715940, -0.618446, -2.490307], [0.750917, -0.851488, -1.910179], [0.636354, -0.787262, -1.670154],
    [0.615713, -0.850128, -1.673414], [0.785685, -0.856731, -1.672312], [0.708315, -0.409609, -1.040007],
    [0.767385, -0.461456, -1.020422], [0.770178, -0.791342, -1.669336], [0.644629, -0.456457, -1.021552],
    [0.635038, -0.524178, -0.994580], [0.701994, -0.552309, -0.983586], [0.771402, -0.529070, -0.993597],
    [0.706160, -0.729532, -1.670064], [0.716234, -0.763800, -1.740575], [0.705347, -0.787674, -1.789900],
    [0.708128, -0.704775, -1.838209], [0.714651, -0.716682, -1.792208], [0.695036, -0.762981, -1.740270],
    [0.699827, -0.716076, -1.791865], [0.709074, -0.664097, -1.784581], [0.710733, -0.624245, -1.803325],
    [0.710814, -0.608927, -1.708158], [0.709536, -0.643867, -1.725389], [0.824720, 0.018969, 0.119400],
    [0.831362, 0.057352, 0.207468], [0.828753, -0.039265, 0.218697], [0.825254, -0.055964, 0.174683],
    [0.888868, 0.432102, 1.035321], [0.895510, 0.470484, 1.123389], [0.892786, 0.363295, 1.138955],
    [0.889288, 0.346596, 1.094941], [0.943304, 0.694527, 1.852661], [1.134672, 0.633030, 1.882201],
    [0.869982, -0.215019, -0.168712], [0.731104, -0.254211, -0.143210], [0.828146, 0.642204, 1.893795],
    [0.731684, -0.209469, -0.161381], [0.697676, -0.469467, -0.718277], [0.761087, -0.493784, -0.707735],
    [0.799368, -0.291521, -0.132340], [0.825010, -0.474016, -0.725090], [0.874411, -0.251692, -0.153998],
    [1.146673, 0.572868, 1.918572], [0.754824, -0.099251, -0.208416], [0.804007, -0.064043, -0.226215],
    [0.763102, -0.268126, -0.843616], [0.802011, -0.174967, -0.180343], [0.814878, 0.581930, 1.932149],
    [0.941153, 0.533443, 1.952641], [0.936953, 0.789305, 1.696006], [0.972254, 0.737379, 1.728670],
    [0.818949, -0.152874, -0.196561], [0.801371, -0.131834, -0.207264], [0.901266, 0.739761, 1.732565],
    [0.783308, -0.151690, -0.194635], [0.819242, -0.341194, -0.801036], [0.722803, -0.294947, -0.823605],
    [0.704592, -0.336590, -0.795223], [0.850863, -0.103390, -0.213423], [0.802420, -0.298382, -0.827491],
    [0.086519, -0.119459, -0.277020], [0.089502, -0.085281, -0.180551], [0.080717, -0.289486, -0.320846],
    [0.105814, 0.140743, 0.130363], [0.108797, 0.174919, 0.226832], [0.099115, -0.052465, 0.075317],
    [0.116369, 0.288761, 0.860914], [0.380831, 0.139919, 0.892829], [0.239534, -0.465637, -0.671179],
    [-0.132849, -0.676575, -1.303133], [0.070181, -0.663984, -1.315444], [0.062883, -0.573359, -0.639754],
    [0.280394, -0.683529, -1.312330], [0.404043, -0.005812, 0.925074], [-0.031820, -0.186375, -0.762517],
    [0.087526, -0.105391, -0.790943], [0.088022, -0.349413, -1.393460], [0.076769, -0.318537, -0.719772],
    [-0.094931, -0.455790, -0.672487], [-0.163004, 0.161860, 0.890255], [-0.200075, 0.015821, 0.922823],
    [0.096743, -0.101482, 0.947605], [0.124037, 0.480022, 0.729842], [0.203104, 0.353998, 0.759667],
    [0.034002, 0.359684, 0.759120], [0.244368, -0.460184, -1.362099], [-0.078257, -0.451958, -1.354040],
    [0.196909, -0.195929, -0.759801], [0.076502, -0.661604, -1.576685], [-0.094351, -0.702337, -1.442420],
    [0.068834, -0.779510, -1.461132], [0.250811, -0.704556, -1.453000], [0.068708, -0.759720, -1.287473],
    [0.078447, -0.721735, -1.810937], [0.066381, -0.771078, -1.716570], [0.064569, -0.816179, -1.738951],
    [0.072561, -0.792906, -1.767248], [0.057257, -0.720751, -1.811299], [0.057745, -0.792137, -1.767609],
    [0.064344, -0.820393, -1.802931], [0.063414, -0.854261, -1.808157], [0.064871, -0.809359, -1.844103],
    [0.064493, -0.826963, -1.878078], [0.084867, -0.465773, -2.776940], [0.117468, -0.580933, -2.612456],
    [0.043261, -0.578259, -2.612428], [0.113276, -0.677864, -2.128941], [0.032278, -0.675711, -2.129916],
    [0.085981, -0.275190, -2.744240], [0.075884, -0.495565, -2.198951], [0.021235, -0.670950, -1.935105],
    [0.072531, -0.588215, -1.905960], [0.081629, -0.339743, -2.463152], [0.116606, -0.674603, -1.935207],
    [0.002043, -0.655191, -1.687496], [-0.018599, -0.716410, -1.702158], [0.151373, -0.723104, -1.702278],
    [0.074003, -0.398699, -0.999080], [0.133074, -0.453245, -0.989270], [0.135866, -0.659353, -1.687436],
    [0.010317, -0.448124, -0.989471], [0.000727, -0.519625, -0.975292], [0.067682, -0.549290, -0.969608],
    [0.137091, -0.524616, -0.975217], [0.071848, -0.598444, -1.676887], [0.081923, -0.619289, -1.752462],
    [0.071035, -0.633774, -1.805312], [0.073816, -0.543459, -1.837705], [0.080339, -0.563551, -1.794645],
    [0.060724, -0.618540, -1.752014], [0.065516, -0.563019, -1.794196], [0.074762, -0.513237, -1.777562],
    [0.076422, -0.470634, -1.788730], [0.076502, -0.472918, -1.692365], [0.075224, -0.504133, -1.715675],
    [-0.428427, -0.928364, -1.627000], [-0.442785, -0.965635, -1.505883], [-0.444941, -1.023260, -1.522290],
    [-0.435431, -1.002165, -1.560446], [-0.453642, -0.927290, -1.627637], [-0.453062, -1.001345, -1.561036],
    [-0.445211, -1.042065, -1.596238], [-0.446318, -1.082827, -1.595009], [-0.444582, -1.038082, -1.646805],
    [-0.445032, -1.066050, -1.682741], [-0.436125, -0.348475, -0.244610], [-0.434275, -0.274826, -0.046355],
    [-0.441980, -0.502899, -0.030378], [-0.443411, -0.544483, -0.123482], [-0.440435, -0.606234, -0.939246],
    [-0.438913, -0.541788, -0.737229], [-0.446718, -0.759274, -0.647868], [-0.448149, -0.800858, -0.740972],
    [-0.424227, 0.170097, 0.629924], [-0.422735, 0.215773, 0.735012], [-0.426649, 0.100801, 0.748160],
    [-0.427607, 0.080929, 0.695627], [-0.414572, 0.661726, 1.722497], [-0.413080, 0.707401, 1.827585],
    [-0.417444, 0.579845, 1.845877], [-0.418402, 0.559973, 1.793344], [-0.409292, 0.974010, 2.697272],
    [-0.276983, 0.900831, 2.740583], [-0.349531, -0.108349, 0.290999], [-0.516344, -0.154987, 0.311200],
    [-0.549063, 0.911747, 2.737765], [-0.514334, -0.101744, 0.289658], [-0.514273, -0.411140, -0.374282],
    [-0.439718, -0.440077, -0.357154], [-0.436049, -0.199385, 0.329071], [-0.362532, -0.416553, -0.373124],
    [-0.345343, -0.151989, 0.308797], [-0.265368, 0.829239, 2.784656], [-0.483431, 0.029417, 0.235472],
    [-0.423723, 0.071314, 0.217904], [-0.427454, -0.171545, -0.518404], [-0.429422, -0.060686, 0.272246],
    [-0.567606, 0.840021, 2.782357], [-0.419111, 0.782322, 2.815871], [-0.405455, 1.086798, 2.510739],
    [-0.365896, 1.025007, 2.552101], [-0.408125, -0.034395, 0.254212], [-0.428228, -0.009357, 0.240223],
    [-0.450499, 1.027842, 2.551570], [-0.450602, -0.032986, 0.253911], [-0.444311, -0.857700, -1.008603],
    [-0.353052, -0.943430, -0.966311], [-0.452150, -0.945728, -0.973273], [-0.460226, -1.086798, -1.014735],
    [-0.551554, -0.935925, -0.966183], [-0.443277, -0.842699, -0.927519], [-0.330843, -0.917433, -0.885930],
    [-0.458433, -0.981070, -0.862033], [-0.572874, -0.904583, -0.888875], [-0.448778, -0.838713, -0.843714],
    [-0.392530, -0.889223, -0.828596], [-0.453058, -0.929031, -0.816265], [-0.509745, -0.884796, -0.829477],
    [-0.441545, -0.479105, 0.027863], [-0.329035, -0.564581, 0.061937], [-0.448408, -0.609314, 0.081101],
    [-0.562498, -0.555798, 0.060089], [-0.436068, -0.406376, 0.094717], [-0.265879, -0.541468, 0.145846],
    [-0.453230, -0.658606, 0.166035], [-0.625322, -0.525549, 0.142480], [-0.432592, -0.314543, 0.195750],
    [-0.224867, -0.465912, 0.318485], [-0.453665, -0.597345, 0.438842], [-0.663401, -0.447094, 0.313007],
    [-0.444353, -0.485056, 0.249762], [-0.363867, -0.258497, -0.463749], [-0.476774, -0.203461, -0.497563],
    [-0.500463, -0.253016, -0.465175], [-0.368998, 0.024492, 0.236502], [-0.381922, -0.207548, -0.496395],
    [-0.426073, -0.172676, -0.663110], [-0.256937, -0.304546, -0.610041], [-0.438166, -0.497980, -0.826592],
    [-0.636076, -0.521643, -0.528109], [-0.599352, -0.295786, -0.595059], [-0.448305, -0.612970, -0.523753],
    [-0.238905, -0.527355, -0.544241], [-0.421804, -0.066576, -0.575423], [-0.200399, -0.215916, -0.474484],
    [-0.695482, -0.446518, -0.308962], [-0.651293, -0.202890, -0.463138], [-0.448446, -0.537622, -0.251503],
    [-0.177797, -0.456499, -0.323219], [-0.436953, -0.375860, -0.363276], [-0.420786, -0.838356, -2.812804],
    [-0.381990, -0.937431, -2.595372], [-0.470301, -0.934298, -2.595918], [-0.386984, -0.945993, -2.008602],
    [-0.483370, -0.943686, -2.010211], [-0.419462, -0.608269, -2.815871], [-0.431475, -0.747873, -2.130052],
    [-0.496511, -0.895868, -1.783299], [-0.435469, -0.792744, -1.767139], [-0.424639, -0.622845, -2.472979],
    [-0.383017, -0.900164, -1.782626], [-0.519350, -0.823732, -1.496997], [-0.543909, -0.898544, -1.500876],
    [-0.341646, -0.906403, -1.499564], [-0.433714, -0.374327, -0.747122], [-0.363424, -0.436024, -0.723815],
    [-0.360102, -0.828588, -1.496023], [-0.509504, -0.430077, -0.725160], [-0.520914, -0.510662, -0.693064],
    [-0.441236, -0.544140, -0.679981], [-0.358641, -0.516485, -0.691894], [-0.436281, -0.755033, -1.496889],
    [-0.424292, -0.795813, -1.580797], [-0.437246, -0.824224, -1.639494], [-0.433935, -0.725573, -1.696982],
    [-0.426176, -0.739742, -1.642241], [-0.449518, -0.794840, -1.580435], [-0.443815, -0.739023, -1.641832],
    [-0.432814, -0.677168, -1.633165], [-0.430834, -0.629744, -1.655470], [-0.430742, -0.611515, -1.542221],
    [-0.432261, -0.653095, -1.562726], [-0.922255, -0.875187, -1.779401], [-0.934320, -0.906507, -1.677622],
    [-0.936132, -0.954931, -1.691409], [-0.928141, -0.937204, -1.723473], [-0.943445, -0.874285, -1.779936],
    [-0.942957, -0.936514, -1.723969], [-0.936357, -0.970734, -1.753551], [-0.937288, -1.004986, -1.752517],
    [-0.935831, -0.967386, -1.796044], [-0.936209, -0.990889, -1.826242], [-0.918726, 0.047890, 0.117174],
    [-0.917471, 0.086273, 0.205484], [-0.920759, -0.010342, 0.216532], [-0.921564, -0.027042, 0.172387],
    [-0.910612, 0.461023, 1.035303], [-0.909357, 0.499407, 1.123612], [-0.913027, 0.392216, 1.138983],
    [-0.913832, 0.375517, 1.094838], [-0.906176, 0.723448, 1.854442], [-0.794989, 0.661951, 1.890837],
    [-0.855959, -0.186098, -0.167637], [-0.996134, -0.225290, -0.150662], [-1.023626, 0.671125, 1.888469],
    [-0.994444, -0.180548, -0.168764], [-0.994394, -0.440546, -0.726697], [-0.931742, -0.464863, -0.712303],
    [-0.928659, -0.262600, -0.135644], [-0.866880, -0.445095, -0.725723], [-0.852438, -0.222771, -0.152681],
    [-0.785231, 0.601789, 1.927873], [-0.968477, -0.070330, -0.214298], [-0.918299, -0.035120, -0.229061],
    [-0.921438, -0.239204, -0.847807], [-0.923090, -0.146046, -0.183396], [-1.039213, 0.610851, 1.925941],
    [-0.914427, 0.562365, 1.954104], [-0.902952, 0.818226, 1.697691], [-0.869707, 0.766300, 1.732449],
    [-0.905195, -0.123953, -0.198550], [-0.922087, -0.102911, -0.210306], [-0.940802, 0.768684, 1.732003],
    [-0.940889, -0.122768, -0.198803], [-0.868002, -0.312273, -0.801879], [-0.962881, -0.266024, -0.830294],
    [-0.982790, -0.307669, -0.803077], [-0.872313, -0.074467, -0.213433], [-0.883177, -0.269459, -0.829313],
    [-0.920279, -0.240154, -0.969409], [-0.778147, -0.350969, -0.924813], [-0.930437, -0.513519, -1.106789],
    [-1.096750, -0.533403, -0.855963], [-1.065889, -0.343609, -0.912223], [-0.938959, -0.610149, -0.852302],
    [-0.762995, -0.538206, -0.869519], [-0.916689, -0.150995, -0.895722], [-0.730635, -0.276491, -0.810900],
    [-1.146673, -0.470274, -0.671806], [-1.109537, -0.265545, -0.801365], [-0.939077, -0.546831, -0.623520],
    [-0.711641, -0.478661, -0.683787], [-0.929419, -0.410898, -0.717447], [-0.915834, -0.799549, -2.775874],
    [-0.883234, -0.882807, -2.593158], [-0.957441, -0.880173, -2.593618], [-0.887426, -0.890001, -2.100075],
    [-0.968424, -0.888062, -2.101427], [-0.914721, -0.606199, -2.778453], [-0.924818, -0.723515, -2.202134],
    [-0.979467, -0.847879, -1.910745], [-0.928171, -0.761219, -1.897165], [-0.919073, -0.618446, -2.490307],
    [-0.884096, -0.851488, -1.910179], [-0.998659, -0.787262, -1.670154], [-1.019300, -0.850128, -1.673414],
    [-0.849329, -0.856731, -1.672312], [-0.926699, -0.409609, -1.040007], [-0.867628, -0.461456, -1.020422],
    [-0.864836, -0.791342, -1.669336], [-0.990385, -0.456457, -1.021552], [-0.999975, -0.524178, -0.994580],
    [-0.933020, -0.552309, -0.983586], [-0.863611, -0.529070, -0.993597], [-0.928854, -0.729532, -1.670064],
    [-0.918779, -0.763800, -1.740575], [-0.929667, -0.787674, -1.789900], [-0.926886, -0.704775, -1.838209],
    [-0.920362, -0.716682, -1.792208], [-0.939978, -0.762981, -1.740270], [-0.935186, -0.716076, -1.791865],
    [-0.925940, -0.664097, -1.784581], [-0.924280, -0.624245, -1.803325], [-0.924200, -0.608927, -1.708158],
    [-0.925478, -0.643867, -1.725389],
];
const TMPL_RAZ_WEAPONS_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 0, 3], [3, 5, 4], [1, 4, 5], [5, 2, 1], [5, 3, 6], [3, 2, 7],
    [7, 6, 3], [2, 5, 6], [6, 7, 2], [8, 7, 9], [7, 8, 6], [7, 6, 8], [8, 9, 7], [10, 11, 12],
    [12, 13, 10], [14, 15, 16], [16, 17, 14], [18, 19, 20], [21, 22, 23], [24, 25, 26], [25, 27, 28], [29, 28, 27],
    [28, 29, 30], [19, 31, 30], [30, 20, 19], [32, 33, 34], [35, 23, 22], [19, 18, 22], [19, 22, 36], [19, 36, 37],
    [37, 31, 19], [38, 39, 40], [40, 41, 38], [39, 42, 43], [43, 40, 39], [42, 38, 41], [41, 43, 42], [39, 38, 42],
    [29, 44, 20], [22, 18, 35], [20, 35, 18], [30, 31, 28], [29, 20, 30], [31, 37, 28], [25, 28, 21], [37, 36, 21],
    [36, 22, 21], [21, 28, 37], [34, 45, 32], [25, 24, 46], [33, 47, 48], [48, 34, 33], [23, 35, 33], [33, 32, 23],
    [47, 44, 48], [44, 47, 20], [35, 20, 47], [47, 33, 35], [45, 46, 32], [23, 32, 46], [49, 50, 51], [52, 53, 51],
    [54, 52, 51], [55, 54, 51], [50, 55, 51], [53, 49, 51], [56, 57, 50], [50, 49, 56], [58, 59, 53], [53, 52, 58],
    [60, 58, 52], [52, 54, 60], [61, 60, 54], [54, 55, 61], [57, 61, 55], [55, 50, 57], [59, 56, 49], [49, 53, 59],
    [57, 56, 62], [59, 58, 62], [58, 60, 62], [60, 61, 62], [61, 57, 62], [56, 59, 62], [63, 64, 65], [65, 64, 66],
    [67, 68, 65], [69, 70, 71], [72, 67, 70], [67, 73, 70], [74, 70, 75], [70, 73, 1], [1, 73, 76], [77, 78, 79],
    [79, 73, 71], [76, 73, 79], [75, 80, 74], [81, 80, 75], [75, 82, 81], [82, 76, 83], [76, 78, 83], [76, 79, 78],
    [74, 71, 70], [74, 80, 77], [64, 63, 68], [68, 63, 65], [65, 66, 67], [68, 67, 72], [82, 1, 76], [70, 1, 75],
    [75, 1, 82], [79, 71, 84], [77, 79, 84], [74, 77, 84], [84, 71, 74], [66, 73, 67], [72, 69, 66], [69, 71, 73],
    [64, 68, 72], [64, 72, 66], [66, 69, 73], [72, 70, 69], [85, 86, 87], [87, 88, 85], [89, 85, 88], [88, 90, 89],
    [86, 89, 90], [90, 87, 86], [90, 88, 91], [88, 87, 92], [92, 91, 88], [87, 90, 91], [91, 92, 87], [91, 92, 93],
    [93, 94, 91], [92, 91, 94], [94, 93, 92], [14, 15, 16], [16, 17, 14], [11, 10, 12], [13, 12, 10], [15, 14, 16],
    [17, 16, 14], [95, 96, 97], [97, 98, 95], [99, 100, 101], [101, 102, 99], [103, 104, 105], [106, 107, 108], [108, 109, 106],
    [109, 110, 111], [112, 111, 110], [111, 112, 113], [104, 114, 113], [113, 105, 104], [115, 116, 117], [118, 108, 107], [104, 103, 107],
    [104, 107, 119], [104, 119, 120], [120, 114, 104], [121, 122, 123], [123, 124, 121], [122, 125, 126], [126, 123, 122], [125, 121, 124],
    [124, 126, 125], [122, 121, 125], [112, 127, 105], [107, 103, 118], [105, 118, 103], [113, 114, 111], [112, 105, 113], [114, 120, 111],
    [109, 111, 106], [120, 119, 106], [119, 107, 106], [106, 111, 120], [117, 128, 115], [109, 108, 129], [116, 130, 131], [131, 117, 116],
    [108, 118, 116], [116, 115, 108], [130, 127, 131], [127, 130, 105], [118, 105, 130], [130, 116, 118], [128, 129, 115], [108, 115, 129],
    [99, 100, 101], [101, 102, 99], [96, 95, 97], [98, 97, 95], [100, 99, 101], [102, 101, 99], [132, 133, 134], [135, 136, 137],
    [138, 139, 140], [141, 142, 143], [144, 143, 142], [143, 144, 140], [139, 145, 140], [146, 147, 148], [149, 150, 151], [139, 138, 151],
    [139, 151, 152], [139, 152, 153], [153, 145, 139], [154, 155, 149], [155, 156, 149], [156, 154, 149], [155, 154, 156], [144, 157, 140],
    [151, 138, 149], [140, 149, 138], [140, 145, 143], [145, 153, 143], [141, 143, 150], [153, 152, 150], [152, 151, 150], [150, 143, 153],
    [148, 158, 146], [141, 150, 158], [147, 159, 157], [157, 148, 147], [150, 149, 147], [147, 146, 150], [157, 159, 140], [149, 140, 159],
    [159, 147, 149], [150, 146, 158], [148, 157, 160], [161, 158, 160], [162, 161, 160], [163, 162, 160], [157, 163, 160], [158, 148, 160],
    [158, 161, 141], [164, 141, 161], [161, 162, 164], [144, 164, 162], [162, 163, 144], [157, 144, 163], [157, 148, 142], [158, 141, 142],
    [141, 164, 142], [164, 144, 142], [144, 157, 142], [148, 158, 142], [135, 136, 137], [133, 132, 134], [136, 135, 137], [165, 166, 167],
    [167, 168, 165], [169, 165, 168], [168, 170, 169], [166, 169, 170], [170, 167, 166], [170, 168, 171], [168, 167, 172], [172, 171, 168],
    [167, 170, 171], [171, 172, 167], [173, 172, 174], [172, 173, 171], [172, 171, 173], [173, 174, 172], [175, 176, 177], [177, 176, 178],
    [179, 180, 177], [181, 182, 183], [184, 179, 182], [179, 185, 182], [186, 182, 187], [182, 185, 166], [166, 185, 188], [189, 190, 191],
    [191, 185, 183], [188, 185, 191], [187, 192, 186], [193, 192, 187], [187, 194, 193], [194, 188, 195], [188, 190, 195], [188, 191, 190],
    [186, 183, 182], [186, 192, 189], [176, 175, 180], [180, 175, 177], [177, 178, 179], [180, 179, 184], [194, 166, 188], [182, 166, 187],
    [187, 166, 194], [191, 183, 196], [189, 191, 196], [186, 189, 196], [196, 183, 186], [178, 185, 179], [184, 181, 178], [181, 183, 185],
    [176, 180, 184], [176, 184, 178], [178, 181, 185], [184, 182, 181], [197, 198, 199], [199, 200, 197], [201, 197, 200], [200, 202, 201],
    [198, 201, 202], [202, 199, 198], [202, 200, 203], [200, 199, 204], [204, 203, 200], [199, 202, 203], [203, 204, 199], [203, 204, 205],
    [205, 206, 203], [204, 203, 206], [206, 205, 204], [207, 208, 209], [209, 210, 207], [211, 207, 210], [210, 212, 211], [208, 211, 212],
    [212, 209, 208], [212, 210, 213], [210, 209, 214], [214, 213, 210], [209, 212, 213], [213, 214, 209], [215, 214, 216], [214, 215, 213],
    [214, 213, 215], [215, 216, 214], [217, 218, 219], [219, 220, 217], [221, 222, 223], [223, 224, 221], [225, 226, 227], [227, 228, 225],
    [229, 230, 231], [231, 232, 229], [233, 234, 235], [236, 237, 238], [238, 239, 236], [239, 240, 241], [242, 241, 240], [241, 242, 243],
    [234, 244, 243], [243, 235, 234], [245, 246, 247], [248, 238, 237], [234, 233, 237], [234, 237, 249], [234, 249, 250], [250, 244, 234],
    [251, 252, 253], [253, 254, 251], [252, 255, 256], [256, 253, 252], [255, 251, 254], [254, 256, 255], [252, 251, 255], [257, 258, 259],
    [260, 261, 259], [258, 260, 259], [261, 257, 259], [262, 263, 258], [258, 257, 262], [264, 265, 261], [261, 260, 264], [263, 264, 260],
    [260, 258, 263], [265, 262, 257], [257, 261, 265], [266, 267, 263], [263, 262, 266], [268, 269, 265], [265, 264, 268], [267, 268, 264],
    [264, 263, 267], [265, 266, 262], [266, 265, 269], [270, 271, 267], [267, 266, 270], [272, 273, 269], [269, 268, 272], [271, 272, 268],
    [268, 267, 271], [273, 270, 266], [266, 269, 273], [274, 275, 271], [271, 270, 274], [276, 277, 273], [273, 272, 276], [275, 276, 272],
    [272, 271, 275], [277, 274, 270], [270, 273, 277], [278, 279, 275], [275, 274, 278], [280, 281, 277], [277, 276, 280], [279, 280, 276],
    [276, 275, 279], [281, 278, 274], [274, 277, 281], [279, 278, 282], [281, 280, 282], [280, 279, 282], [278, 281, 282], [242, 283, 235],
    [237, 233, 248], [235, 248, 233], [243, 244, 241], [242, 235, 243], [244, 250, 241], [239, 241, 236], [250, 249, 236], [249, 237, 236],
    [236, 241, 250], [247, 284, 245], [239, 238, 285], [246, 286, 287], [287, 247, 246], [238, 248, 246], [246, 245, 238], [286, 283, 287],
    [283, 286, 235], [248, 235, 286], [286, 246, 248], [284, 285, 245], [238, 245, 285], [288, 289, 290], [291, 292, 290], [293, 291, 290],
    [294, 293, 290], [289, 294, 290], [292, 288, 290], [295, 296, 289], [289, 288, 295], [297, 298, 292], [292, 291, 297], [299, 297, 291],
    [291, 293, 299], [300, 299, 293], [293, 294, 300], [296, 300, 294], [294, 289, 296], [298, 295, 288], [288, 292, 298], [296, 295, 301],
    [298, 297, 301], [297, 299, 301], [299, 300, 301], [300, 296, 301], [295, 298, 301], [302, 303, 304], [304, 303, 305], [306, 307, 304],
    [308, 309, 310], [311, 306, 309], [306, 312, 309], [313, 309, 314], [309, 312, 208], [208, 312, 315], [316, 317, 318], [318, 312, 310],
    [315, 312, 318], [314, 319, 313], [320, 319, 314], [314, 321, 320], [321, 315, 322], [315, 317, 322], [315, 318, 317], [313, 310, 309],
    [313, 319, 316], [303, 302, 307], [307, 302, 304], [304, 305, 306], [307, 306, 311], [321, 208, 315], [309, 208, 314], [314, 208, 321],
    [318, 310, 323], [316, 318, 323], [313, 316, 323], [323, 310, 313], [305, 312, 306], [311, 308, 305], [308, 310, 312], [303, 307, 311],
    [303, 311, 305], [305, 308, 312], [311, 309, 308], [324, 325, 326], [326, 327, 324], [328, 324, 327], [327, 329, 328], [325, 328, 329],
    [329, 326, 325], [329, 327, 330], [327, 326, 331], [331, 330, 327], [326, 329, 330], [330, 331, 326], [330, 331, 332], [332, 333, 330],
    [331, 330, 333], [333, 332, 331], [218, 217, 219], [220, 219, 217], [222, 221, 223], [224, 223, 221], [229, 230, 231], [231, 232, 229],
    [226, 225, 227], [228, 227, 225], [230, 229, 231], [232, 231, 229], [334, 335, 336], [336, 337, 334], [338, 334, 337], [337, 339, 338],
    [335, 338, 339], [339, 336, 335], [339, 337, 340], [337, 336, 341], [341, 340, 337], [336, 339, 340], [340, 341, 336], [342, 341, 343],
    [341, 342, 340], [341, 340, 342], [342, 343, 341], [344, 345, 346], [346, 347, 344], [348, 349, 350], [350, 351, 348], [352, 353, 354],
    [355, 356, 357], [357, 358, 355], [358, 359, 360], [361, 360, 359], [360, 361, 362], [353, 363, 362], [362, 354, 353], [364, 365, 366],
    [367, 357, 356], [353, 352, 356], [353, 356, 368], [353, 368, 369], [369, 363, 353], [370, 371, 372], [372, 373, 370], [371, 374, 375],
    [375, 372, 371], [374, 370, 373], [373, 375, 374], [371, 370, 374], [361, 376, 354], [356, 352, 367], [354, 367, 352], [362, 363, 360],
    [361, 354, 362], [363, 369, 360], [358, 360, 355], [369, 368, 355], [368, 356, 355], [355, 360, 369], [366, 377, 364], [358, 357, 378],
    [365, 379, 380], [380, 366, 365], [357, 367, 365], [365, 364, 357], [379, 376, 380], [376, 379, 354], [367, 354, 379], [379, 365, 367],
    [377, 378, 364], [357, 364, 378], [381, 382, 383], [384, 385, 383], [386, 384, 383], [387, 386, 383], [382, 387, 383], [385, 381, 383],
    [388, 389, 382], [382, 381, 388], [390, 391, 385], [385, 384, 390], [392, 390, 384], [384, 386, 392], [393, 392, 386], [386, 387, 393],
    [389, 393, 387], [387, 382, 389], [391, 388, 381], [381, 385, 391], [389, 388, 394], [391, 390, 394], [390, 392, 394], [392, 393, 394],
    [393, 389, 394], [388, 391, 394], [395, 396, 397], [397, 396, 398], [399, 400, 397], [401, 402, 403], [404, 399, 402], [399, 405, 402],
    [406, 402, 407], [402, 405, 335], [335, 405, 408], [409, 410, 411], [411, 405, 403], [408, 405, 411], [407, 412, 406], [413, 412, 407],
    [407, 414, 413], [414, 408, 415], [408, 410, 415], [408, 411, 410], [406, 403, 402], [406, 412, 409], [396, 395, 400], [400, 395, 397],
    [397, 398, 399], [400, 399, 404], [414, 335, 408], [402, 335, 407], [407, 335, 414], [411, 403, 416], [409, 411, 416], [406, 409, 416],
    [416, 403, 406], [398, 405, 399], [404, 401, 398], [401, 403, 405], [396, 400, 404], [396, 404, 398], [398, 401, 405], [404, 402, 401],
    [417, 418, 419], [419, 420, 417], [421, 417, 420], [420, 422, 421], [418, 421, 422], [422, 419, 418], [422, 420, 423], [420, 419, 424],
    [424, 423, 420], [419, 422, 423], [423, 424, 419], [423, 424, 425], [425, 426, 423], [424, 423, 426], [426, 425, 424], [348, 349, 350],
    [350, 351, 348], [345, 344, 346], [347, 346, 344], [349, 348, 350], [351, 350, 348],
];

const TMPL_MAR_MIROR_VERTS: &[[f32; 3]] = &[
    [3.228287, 0.726723, -6.849594], [4.696449, 0.010128, -6.849594], [3.229782, 0.725471, -7.378357],
    [-3.398277, 2.851490, -6.849594], [-1.452827, 5.169985, -6.849594], [-1.452827, 5.169987, -7.378357],
    [-4.696449, -0.010132, -6.849594], [-5.343727, 0.532997, -6.849594], [-5.343727, 0.532997, -7.378357],
    [-3.120026, 2.180328, 1.460231], [-2.893326, 1.990108, 1.460234], [-2.904510, 2.437172, 1.460234],
    [-2.586296, 3.669594, -5.639824], [-2.056221, 3.224810, -5.639824], [-2.113922, 4.307339, -6.441826],
    [-2.772766, 2.326626, -6.441826], [-1.525238, 3.813375, -6.441826], [-3.532883, 1.465000, -5.639824],
    [-4.062950, 1.909782, -5.639824], [-4.020302, 0.839878, -6.441826], [-3.324623, 2.789688, -5.639824],
    [-3.361450, 2.820591, -6.441826], [-4.608978, 1.333839, -6.441826], [-2.741928, 3.339693, -4.471735],
    [-2.305252, 2.973280, -4.471735], [-2.816833, 2.363602, -4.471735], [-2.794548, 2.344906, -5.639824],
    [-3.328415, 1.753925, -4.471735], [-3.765083, 2.120338, -4.471735], [-3.253510, 2.730015, -4.471735],
    [-2.603455, 2.985998, -0.276478], [-2.357346, 2.779488, -0.276478], [-2.751976, 2.309181, -0.276478],
    [-3.146614, 1.838875, -0.276478], [-3.392723, 2.045387, -0.276478], [-2.998093, 2.515694, -0.276478],
    [-2.688995, 2.694012, 1.460234], [-2.462296, 2.503788, 1.460235], [-2.485237, 3.031860, 0.492052],
    [-2.840561, 2.109844, 0.526325], [-2.782127, 2.198898, 0.342925], [-3.180954, 1.722637, 0.492052],
    [-2.958809, 2.446308, 0.711163], [-3.007851, 2.387836, 0.711082], [-2.909775, 2.504784, 0.711243],
    [-2.995491, 2.443398, 0.359080], [-2.823326, 2.631248, 0.535377], [-2.897415, 2.560345, 0.359242],
    [-3.417358, 1.921001, 0.492051], [-3.084869, 2.319389, 0.534947], [-2.764297, 2.184200, 0.709726],
    [-2.714775, 2.280602, 0.342925], [-2.647423, 2.362305, 0.342925], [-2.248833, 2.833494, 0.492053],
    [-2.571159, 2.436661, 0.526325], [-2.629593, 2.347610, 0.709726], [-0.805534, 4.626841, -7.377376],
    [-0.805534, 4.626841, -6.849594], [-2.946457, 2.501869, 0.359161], [0.155167, 3.305382, -6.849594],
    [1.945465, 2.318478, -6.849594], [0.153610, 3.306686, -7.378357], [4.696449, 0.010128, -7.378357],
    [1.945465, 2.318478, -7.378357], [-1.453423, 3.854723, -6.849594], [-4.048561, 0.761986, -6.849594],
    [2.626984, 0.010117, -6.849594], [4.048561, -0.761986, -6.849594], [-0.446144, 2.588776, -6.849594],
    [1.319389, 1.572350, -6.849594], [-3.398277, 2.851492, -7.378357], [-2.677811, 2.246948, 1.460235],
    [2.627861, 0.009644, -7.377376], [4.048561, -0.761990, -7.377378], [-0.447166, 2.589657, -7.377704],
    [-1.453423, 3.854721, -7.377376], [1.319389, 1.572350, -7.377378], [-2.750984, 2.308346, -6.849594],
    [-4.048561, 0.761986, -7.377378], [-2.750984, 2.308346, -7.377378], [-4.696449, -0.010132, -7.378357],
    [-2.696945, 2.265903, 0.709726], [-3.228287, -0.726727, -6.849594], [-3.229782, -0.725471, -7.378355],
    [3.398277, -2.851490, -6.849594], [1.452827, -5.169987, -6.849594], [1.452827, -5.169987, -7.378357],
    [5.343727, -0.532997, -6.849594], [5.343727, -0.533001, -7.378357], [3.120026, -2.180328, 1.460231],
    [2.893326, -1.990105, 1.460234], [2.904510, -2.437172, 1.460233], [2.586296, -3.669594, -5.639824],
    [2.056221, -3.224812, -5.639824], [2.113922, -4.307339, -6.441826], [2.772766, -2.326626, -6.441826],
    [1.525238, -3.813377, -6.441826], [3.532875, -1.465000, -5.639824], [4.062950, -1.909782, -5.639824],
    [4.020294, -0.839878, -6.441826], [3.324623, -2.789688, -5.639824], [3.361450, -2.820591, -6.441826],
    [4.608978, -1.333843, -6.441826], [2.741928, -3.339695, -4.471735], [2.305252, -2.973282, -4.471735],
    [2.816833, -2.363602, -4.471735], [2.794548, -2.344906, -5.639824], [3.328415, -1.753925, -4.471735],
    [3.765083, -2.120338, -4.471735], [3.253510, -2.730015, -4.471735], [2.603455, -2.986000, -0.276479],
    [2.357346, -2.779488, -0.276478], [2.751976, -2.309181, -0.276478], [3.146614, -1.838875, -0.276478],
    [3.392723, -2.045387, -0.276479], [2.998093, -2.515694, -0.276479], [2.688995, -2.694012, 1.460234],
    [2.462296, -2.503788, 1.460235], [2.485237, -3.031860, 0.492052], [2.838913, -2.121971, 0.533546],
    [2.795898, -2.201889, 0.366782], [3.180954, -1.722637, 0.492052], [2.958809, -2.446308, 0.711163],
    [3.007851, -2.387836, 0.711082], [2.909775, -2.504784, 0.711243], [2.995491, -2.443398, 0.359080],
    [2.823326, -2.631248, 0.535377], [2.897415, -2.560345, 0.359241], [3.417358, -1.921001, 0.492050],
    [3.084869, -2.319386, 0.534947], [2.766670, -2.191181, 0.705803], [2.732643, -2.278633, 0.366782],
    [2.669380, -2.355373, 0.366782], [2.248833, -2.833496, 0.492052], [2.583199, -2.426712, 0.533546],
    [2.638817, -2.343552, 0.705803], [0.805534, -4.626842, -7.377378], [0.805534, -4.626842, -6.849594],
    [2.946457, -2.501869, 0.359161], [-0.155167, -3.305382, -6.849594], [-1.945465, -2.318478, -6.849594],
    [-0.153610, -3.306686, -7.378355], [-1.945465, -2.318478, -7.378357], [1.453415, -3.854725, -6.849594],
    [-2.626984, -0.010120, -6.849594], [0.446136, -2.588776, -6.849594], [-1.319389, -1.572350, -6.849594],
    [3.398277, -2.851494, -7.378357], [2.677811, -2.246948, 1.460235], [-2.627861, -0.009644, -7.377376],
    [0.447166, -2.589661, -7.377704], [1.453415, -3.854725, -7.377376], [-1.319389, -1.572350, -7.377378],
    [2.750984, -2.308346, -6.849594], [2.750984, -2.308350, -7.377378], [2.702744, -2.267365, 0.705803],
    [2.772346, -2.012913, 0.498118], [3.107712, -1.637718, 0.657249], [2.749901, -2.061138, 0.690216],
    [1.917183, -2.301590, -2.709652], [1.787041, -0.482540, -5.152717], [2.743767, -1.299511, -2.698303],
    [0.960457, -1.484623, -5.164066], [0.470757, 0.613365, -6.048267], [-0.355827, -0.388714, -6.059616],
    [-0.852402, 1.694565, -5.144991], [-1.678986, 0.692486, -5.156339], [-1.827881, 2.471352, -2.684919],
    [-2.517418, 2.357468, 0.688834], [-2.206398, 2.745785, 0.665763], [-2.472267, 2.391281, 0.484248],
    [-2.680092, 1.414379, 4.017046], [-0.896782, 1.599491, 6.482807], [-1.853500, 2.416458, 4.028395],
    [-1.723366, 0.597408, 6.471459], [0.419510, 0.503582, 7.378357], [-0.407074, -0.498501, 7.367009],
    [1.742668, -0.577618, 6.475081], [0.916084, -1.579700, 6.463732], [2.718147, -1.354404, 4.015007],
    [2.622139, -2.204807, 0.741711], [1.891563, -2.356483, 4.003659], [2.281128, -2.639801, 0.645902],
    [2.539215, -2.318729, 0.601043], [2.551353, -2.262005, 0.408974], [2.667923, -2.109097, 0.357512],
    [-2.641518, 2.194668, 0.743626], [-2.744324, 2.085354, 0.593900], [-3.033142, 1.743515, 0.654413],
    [-2.552177, 2.263081, 0.334456], [-2.654465, 1.469269, -2.696266], [-2.688202, 2.110115, 0.389282],
    [2.858376, -2.098770, 0.495236], [-2.787735, 2.192215, 0.389572], [-2.813347, 2.142284, 0.594102],
    [-2.657669, 2.350094, 0.334764], [2.816971, -2.131233, 0.687364], [2.667404, -2.357727, 0.408634],
    [2.611374, -2.393131, 0.598197], [2.728485, -2.283581, 0.382895], [-2.708885, 2.250237, 0.743822],
    [-2.722702, 2.271156, 0.362169], [-2.553215, 2.458046, 0.484485], [-2.643852, 2.329178, 0.716419],
    [2.755219, -2.204823, 0.713104], [2.693474, -2.278412, 0.738844], [2.934059, -1.494476, 0.657732],
    [1.699791, -0.414867, -4.772144], [0.469612, 0.609344, -5.609106], [-0.766983, 1.619812, -4.764923],
    [-1.678650, 2.345779, -2.465790], [-0.808456, 1.530956, 6.102180], [0.050247, 0.814964, 6.670007],
    [0.798897, 0.197456, 6.667814], [2.569977, -1.229694, 3.795824], [2.593925, -1.178391, -2.478298],
    [-2.032402, 2.602261, 0.665689], [-1.702591, 2.294476, 3.808336], [1.746025, -2.234005, 3.788497],
    [-2.862419, 1.602692, 0.654339], [2.110573, -2.499126, 0.646376], [-2.508057, 1.346058, -2.481157],
    [-1.595222, 0.619156, -4.783243], [0.833183, -1.507107, 6.090583], [1.769997, -2.182640, -2.493685],
    [0.874718, -1.418137, -4.790474], [-0.357040, -0.392609, -5.628509], [-2.532036, 1.294689, 3.801026],
    [-0.774170, -0.184494, 6.658688], [-0.025528, -0.802002, 6.656496], [1.965347, -1.968128, 3.791509],
    [-2.643097, 1.868568, 0.657351], [-2.288734, 1.611935, -2.478145], [2.329895, -2.233250, 0.649387],
    [-1.375900, 0.885033, -4.780231], [1.052505, -1.241230, 6.093594], [1.094040, -1.152260, -4.787464],
    [-0.137718, -0.126728, -5.625499], [1.989319, -1.916763, -2.490673], [-1.636749, 0.530186, 6.097815],
    [-1.417427, 0.796062, 6.100827], [0.185661, -0.545975, 6.659395], [-2.312714, 1.560566, 3.804036],
    [2.694038, -1.785465, 0.654436], [2.353897, -1.469379, -2.481594], [-2.272430, 2.311272, 0.662394],
    [-1.942619, 2.003487, 3.805041], [1.459763, -0.705860, -4.775440], [1.658310, -0.503723, 6.094958],
    [2.329956, -1.520683, 3.792529], [-1.007004, 1.328823, -4.768219], [0.229591, 0.318356, -5.612400],
    [-1.918671, 2.054790, -2.469084], [1.418289, -0.794716, 6.091662], [-1.048477, 1.239964, 6.098884],
    [-0.189781, 0.523975, 6.666710], [0.558868, -0.093533, 6.664519], [0.664909, 0.310516, 6.443665],
    [0.424881, 0.019527, 6.440369], [0.425987, 0.509239, 6.298481], [0.185959, 0.218250, 6.295185],
    [0.192253, 0.700378, 6.445048], [-0.047775, 0.409389, 6.441752], [0.051674, -0.432915, 6.435245],
    [-0.159515, -0.688942, 6.432346], [-0.398438, -0.490219, 6.287162], [-0.632172, -0.299080, 6.433729],
    [-0.187248, -0.234192, 6.290062], [-0.420982, -0.043053, 6.436629], [-0.330856, -0.554520, 6.880490],
    [-0.562981, 0.071533, 6.661587], [0.422218, 0.507492, 6.727104], [0.348259, 0.567875, 6.782513],
    [0.347839, 0.566971, 6.892901], [0.495758, 0.446209, 6.782082], [-0.476593, -0.434280, 6.880911],
    [-0.475792, -0.433174, 6.771932], [-0.400940, -0.494282, 6.718687], [-0.330299, -0.553207, 6.771502],
    [2.789566, -2.209435, 0.357155], [-2.578819, 2.408119, 0.689014], [0.495338, 0.445305, 6.892470],
    [0.421379, 0.505688, 6.947878], [-0.402802, -0.496246, 6.934380], [0.621704, 0.754227, 7.141768],
    [0.733406, 0.890717, 6.842352], [0.421219, 0.921295, 6.991889], [0.422363, 0.923756, 6.690954],
    [0.624001, 0.759148, 6.539899], [0.824478, 0.592079, 6.689778], [0.823334, 0.589619, 6.990711],
    [-0.705635, -0.862484, 6.823630], [-0.596230, -0.730915, 7.126082], [-0.796715, -0.563847, 6.976203],
    [-0.795563, -0.561386, 6.675268], [-0.593933, -0.725994, 6.524213], [-0.393448, -0.893063, 6.674092],
    [-0.394600, -0.895523, 6.975025], [-3.302872, 2.662544, 1.007190], [-3.454430, 2.935873, 0.589331],
    [-3.520439, 2.427784, 0.688180], [-3.469589, 2.537426, 0.252743], [-3.201172, 2.881824, 0.136315],
    [-2.983612, 3.116585, 0.455323], [-3.034462, 3.006945, 0.890761], [-2.952202, 2.454155, 0.745278],
    [-3.056290, 2.353447, 0.601528], [-2.999512, 2.438606, 0.392198], [-2.952133, 2.495106, 0.372524],
    [-2.904755, 2.551605, 0.352850], [-2.803596, 2.654770, 0.496599], [-2.857445, 2.567150, 0.705930],
    [-2.904823, 2.510654, 0.725603], [-3.109024, 2.383492, -0.235605], [3.488113, -2.441776, 0.885265],
    [3.515015, -2.863663, 0.579372], [3.575623, -2.362015, 0.449153], [3.394867, -2.626461, 0.130391],
    [3.126617, -2.970673, 0.247739], [3.039116, -3.050438, 0.683852], [3.219864, -2.785988, 1.002614],
    [3.058929, -2.326954, 0.691328], [3.104416, -2.296089, 0.494811], [2.989120, -2.450989, 0.364393],
    [2.941765, -2.507454, 0.384222], [2.894409, -2.563919, 0.404051], [2.851860, -2.597244, 0.600570],
    [2.964226, -2.439888, 0.730988], [3.011581, -2.383423, 0.711159],
];
const TMPL_MAR_MIROR_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14], [13, 15, 16], [17, 18, 19], [20, 21, 22],
    [23, 24, 12], [25, 26, 13], [27, 28, 17], [29, 20, 28], [30, 31, 23], [32, 25, 24], [33, 34, 27], [35, 29, 34],
    [36, 37, 38], [39, 33, 40], [10, 9, 41], [11, 42, 43], [44, 11, 36], [45, 35, 34], [38, 30, 46], [47, 46, 30],
    [48, 9, 49], [43, 49, 9], [49, 45, 34], [46, 44, 36], [41, 33, 39], [50, 10, 39], [51, 31, 52], [53, 37, 54],
    [54, 37, 55], [56, 5, 57], [4, 57, 5], [3, 21, 14], [31, 30, 53], [34, 33, 48], [35, 58, 47], [59, 60, 61],
    [2, 60, 0], [62, 2, 1], [60, 2, 63], [57, 59, 61], [34, 48, 49], [48, 41, 9], [41, 48, 33], [10, 41, 39],
    [31, 53, 54], [53, 38, 37], [38, 53, 30], [36, 38, 46], [59, 57, 64], [19, 6, 65], [66, 0, 60], [67, 1, 0],
    [67, 0, 66], [68, 59, 64], [69, 59, 68], [70, 8, 3], [37, 11, 71], [57, 4, 16], [65, 15, 19], [7, 6, 22],
    [20, 29, 23], [13, 12, 24], [17, 25, 27], [18, 17, 28], [29, 35, 30], [24, 23, 31], [27, 32, 33], [28, 27, 34],
    [32, 31, 51], [63, 61, 60], [59, 69, 60], [60, 69, 66], [67, 66, 72], [72, 73, 67], [68, 64, 74], [75, 74, 64],
    [69, 68, 74], [74, 76, 69], [77, 65, 78], [79, 75, 64], [66, 69, 72], [76, 72, 69], [14, 16, 4], [21, 20, 14],
    [21, 3, 22], [22, 19, 18], [19, 22, 6], [64, 57, 16], [16, 14, 13], [26, 17, 19], [77, 64, 16], [30, 35, 47],
    [34, 29, 28], [23, 29, 30], [28, 20, 18], [18, 20, 22], [12, 20, 23], [14, 20, 12], [22, 3, 7], [7, 3, 8],
    [4, 3, 14], [5, 70, 3], [11, 37, 36], [43, 9, 11], [71, 11, 10], [33, 32, 51], [31, 32, 24], [32, 27, 25],
    [24, 25, 13], [25, 17, 26], [13, 26, 15], [26, 19, 15], [77, 16, 15], [64, 77, 79], [65, 77, 15], [78, 79, 77],
    [8, 80, 6], [61, 56, 57], [10, 50, 71], [55, 37, 71], [55, 71, 81], [81, 71, 50], [82, 6, 83], [84, 85, 86],
    [1, 87, 88], [89, 90, 91], [92, 93, 94], [93, 95, 96], [97, 98, 99], [100, 101, 102], [103, 104, 92], [105, 106, 93],
    [107, 108, 97], [109, 100, 108], [110, 111, 103], [112, 105, 104], [113, 114, 107], [115, 109, 114], [116, 117, 118], [119, 113, 120],
    [90, 89, 121], [91, 122, 123], [124, 91, 116], [125, 115, 114], [118, 110, 126], [127, 126, 110], [128, 89, 129], [123, 129, 89],
    [129, 125, 114], [126, 124, 116], [121, 113, 119], [130, 90, 119], [131, 111, 132], [133, 117, 134], [134, 117, 135], [136, 86, 137],
    [85, 137, 86], [84, 101, 94], [111, 110, 133], [114, 113, 128], [115, 138, 127], [139, 140, 141], [83, 140, 82], [80, 83, 6],
    [140, 83, 142], [137, 139, 141], [114, 128, 129], [128, 121, 89], [121, 128, 113], [90, 121, 119], [111, 133, 134], [133, 118, 117],
    [118, 133, 110], [116, 118, 126], [139, 137, 143], [99, 1, 67], [144, 82, 140], [65, 6, 82], [65, 82, 144], [145, 139, 143],
    [146, 139, 145], [147, 88, 84], [117, 91, 148], [137, 85, 96], [67, 95, 99], [87, 1, 102], [100, 109, 103], [93, 92, 104],
    [97, 105, 107], [98, 97, 108], [109, 115, 110], [104, 103, 111], [107, 112, 113], [108, 107, 114], [112, 111, 131], [142, 141, 140],
    [139, 146, 140], [140, 146, 144], [65, 144, 149], [149, 78, 65], [145, 143, 150], [151, 150, 143], [146, 145, 150], [150, 152, 146],
    [153, 67, 73], [154, 151, 143], [144, 146, 149], [152, 149, 146], [94, 96, 85], [101, 100, 94], [101, 84, 102], [102, 99, 98],
    [99, 102, 1], [143, 137, 96], [96, 94, 93], [106, 97, 99], [153, 143, 96], [110, 115, 127], [114, 109, 108], [103, 109, 110],
    [108, 100, 98], [98, 100, 102], [92, 100, 103], [94, 100, 92], [102, 84, 87], [87, 84, 88], [85, 84, 94], [86, 147, 84],
    [91, 117, 116], [123, 89, 91], [148, 91, 90], [113, 112, 131], [111, 112, 104], [112, 107, 105], [104, 105, 93], [105, 97, 106],
    [93, 106, 95], [106, 99, 95], [153, 96, 95], [143, 153, 154], [67, 153, 95], [73, 154, 153], [88, 62, 1], [141, 136, 137],
    [90, 130, 148], [135, 117, 148], [135, 148, 155], [155, 148, 130], [115, 125, 138], [132, 111, 134], [52, 31, 54], [40, 33, 51],
    [120, 113, 131], [91, 124, 122], [11, 44, 42], [156, 157, 158], [159, 160, 161], [162, 163, 160], [164, 165, 163], [166, 167, 165],
    [168, 169, 170], [171, 172, 173], [174, 175, 172], [176, 177, 175], [178, 179, 177], [180, 158, 179], [161, 157, 156], [181, 180, 179],
    [180, 182, 183], [182, 159, 184], [161, 185, 159], [161, 156, 185], [169, 167, 170], [186, 173, 168], [187, 188, 186], [189, 167, 190],
    [189, 190, 191], [170, 167, 189], [185, 156, 192], [193, 187, 194], [170, 189, 195], [196, 156, 158], [183, 197, 198], [184, 199, 197],
    [200, 194, 187], [201, 189, 191], [202, 168, 170], [203, 186, 168], [204, 158, 180], [158, 157, 179], [181, 182, 180], [182, 184, 183],
    [185, 184, 159], [171, 173, 186], [173, 169, 168], [188, 171, 186], [190, 188, 191], [188, 187, 191], [180, 198, 205], [184, 185, 199],
    [158, 204, 196], [179, 157, 206], [161, 160, 207], [160, 163, 208], [163, 165, 209], [165, 167, 210], [173, 172, 211], [172, 175, 212],
    [212, 211, 172], [175, 177, 213], [177, 179, 214], [157, 161, 215], [167, 169, 216], [169, 173, 217], [182, 181, 218], [171, 188, 219],
    [159, 182, 220], [188, 190, 221], [190, 166, 222], [181, 178, 223], [162, 159, 224], [164, 162, 225], [166, 164, 226], [174, 171, 227],
    [176, 174, 228], [178, 176, 229], [220, 218, 230], [227, 219, 231], [219, 221, 232], [224, 220, 233], [221, 222, 234], [218, 223, 235],
    [226, 225, 236], [222, 226, 237], [225, 224, 238], [228, 239, 240], [241, 235, 223], [239, 227, 242], [214, 206, 243], [206, 215, 244],
    [210, 216, 245], [216, 217, 246], [215, 207, 247], [248, 214, 249], [208, 209, 250], [207, 208, 251], [209, 210, 252], [213, 248, 253],
    [217, 211, 254], [255, 254, 211], [248, 213, 177], [256, 257, 213], [256, 258, 257], [258, 259, 257], [260, 261, 259], [262, 212, 261],
    [263, 241, 264], [265, 263, 264], [266, 267, 265], [228, 268, 266], [229, 269, 264], [229, 264, 241], [240, 270, 228], [223, 229, 241],
    [271, 261, 272], [272, 212, 273], [274, 213, 257], [228, 266, 275], [276, 265, 277], [275, 266, 276], [277, 265, 278], [278, 264, 269],
    [257, 259, 271], [159, 162, 160], [162, 164, 163], [164, 166, 165], [166, 190, 167], [171, 174, 172], [174, 176, 175], [176, 178, 177],
    [178, 181, 179], [185, 192, 279], [191, 187, 193], [170, 195, 202], [156, 196, 192], [183, 184, 197], [200, 187, 186], [189, 201, 195],
    [168, 202, 280], [186, 203, 200], [180, 205, 204], [183, 198, 180], [185, 279, 199], [206, 214, 179], [207, 215, 161], [208, 207, 160],
    [209, 208, 163], [210, 209, 165], [211, 217, 173], [273, 212, 175], [281, 282, 175], [214, 248, 177], [215, 206, 157], [216, 210, 167],
    [217, 216, 169], [218, 220, 182], [219, 227, 171], [220, 224, 159], [221, 219, 188], [222, 221, 190], [223, 218, 181], [224, 225, 162],
    [225, 226, 164], [226, 222, 166], [227, 239, 174], [275, 283, 176], [229, 223, 178], [230, 233, 220], [231, 242, 227], [232, 231, 219],
    [233, 238, 224], [234, 232, 221], [235, 230, 218], [236, 237, 226], [237, 234, 222], [238, 236, 225], [242, 240, 239], [243, 249, 214],
    [244, 243, 206], [245, 252, 210], [246, 245, 216], [247, 244, 215], [249, 253, 248], [250, 251, 208], [251, 247, 207], [252, 250, 209],
    [253, 256, 213], [254, 246, 217], [211, 212, 255], [258, 260, 259], [260, 262, 261], [262, 255, 212], [267, 263, 265], [268, 267, 266],
    [270, 268, 228], [261, 212, 272], [259, 261, 271], [281, 213, 274], [266, 265, 276], [264, 278, 265], [257, 271, 274], [239, 228, 174],
    [269, 229, 176], [284, 285, 286], [286, 285, 287], [287, 285, 288], [288, 285, 289], [289, 285, 290], [290, 285, 284], [282, 284, 273],
    [273, 284, 286], [273, 286, 272], [272, 286, 287], [272, 287, 271], [271, 287, 288], [271, 288, 274], [274, 288, 289], [274, 289, 281],
    [281, 289, 290], [281, 290, 282], [282, 290, 284], [291, 292, 293], [291, 293, 294], [291, 294, 295], [291, 295, 296], [291, 296, 297],
    [291, 297, 292], [292, 283, 275], [292, 275, 293], [293, 275, 276], [293, 276, 294], [294, 276, 277], [294, 277, 295], [295, 277, 278],
    [295, 278, 296], [296, 278, 269], [296, 269, 297], [297, 269, 283], [297, 283, 292], [283, 269, 176], [228, 275, 176], [282, 273, 175],
    [213, 281, 175], [168, 280, 203], [191, 193, 201], [298, 299, 300], [300, 299, 301], [301, 299, 302], [302, 299, 303], [303, 299, 304],
    [304, 299, 298], [305, 298, 306], [306, 298, 300], [306, 300, 307], [307, 300, 301], [307, 301, 308], [309, 302, 310], [310, 302, 303],
    [310, 303, 311], [311, 303, 304], [312, 304, 298], [301, 302, 308], [311, 304, 312], [313, 307, 308], [308, 302, 309], [314, 315, 316],
    [316, 315, 317], [317, 315, 318], [318, 315, 319], [319, 315, 320], [320, 315, 314], [321, 314, 322], [322, 314, 316], [322, 316, 323],
    [323, 316, 317], [323, 317, 324], [325, 318, 326], [326, 318, 319], [326, 319, 327], [327, 319, 320], [328, 320, 314], [317, 318, 324],
    [327, 320, 328], [324, 318, 325], [328, 314, 321], [312, 298, 305],
];

const TMPL_BOOK_8T_C0_VERTS: &[[f32; 3]] = &[
    [-0.499998, -0.500000, -0.500000], [-0.499998, 0.500000, -0.500000], [0.499998, -0.499992, -0.499999],
    [0.500000, 0.500000, -0.500000], [0.499998, 0.500000, 0.500000], [-0.499998, 0.499997, 0.500000],
    [0.499998, -0.499991, 0.500000], [-0.500000, -0.499996, 0.499999],
];
const TMPL_BOOK_8T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [3, 1, 4], [5, 4, 1], [2, 3, 6], [4, 6, 3], [0, 2, 7], [6, 7, 2],
];

const TMPL_BOOK_8T_C1_VERTS: &[[f32; 3]] = &[
    [-0.499999, 0.500000, 0.500000], [-0.499999, -0.499990, 0.500000], [0.500000, 0.500000, 0.500000],
    [0.500000, -0.499990, 0.500000], [0.500000, -0.499990, -0.477833], [-0.459946, -0.500000, -0.500000],
    [0.500000, 0.500000, -0.477833], [-0.500000, 0.500000, -0.477833],
];
const TMPL_BOOK_8T_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 5, 6], [7, 6, 5], [2, 3, 6], [4, 6, 3], [0, 2, 7], [6, 7, 2],
];

const TMPL_BOOK_8T_C2_VERTS: &[[f32; 3]] = &[
    [-0.499999, -0.499989, -0.500000], [-0.500000, 0.500000, -0.499999], [0.499999, -0.500000, -0.500000],
    [0.499999, 0.500000, -0.500000], [0.500000, 0.500000, 0.499999], [-0.499999, 0.500000, 0.500000],
    [0.499999, -0.500000, 0.499998], [-0.499999, -0.499995, 0.500000],
];
const TMPL_BOOK_8T_C2_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 5, 6], [7, 6, 5], [3, 1, 4], [5, 4, 1], [2, 3, 6], [4, 6, 3],
];

const TMPL_BOOK_8T_C3_VERTS: &[[f32; 3]] = &[
    [-0.499997, -0.500000, 0.500000], [0.499996, -0.499999, 0.499998], [-0.499998, 0.499999, 0.499999],
    [0.500000, 0.500000, 0.500000], [-0.500000, -0.500000, -0.499998], [0.499996, -0.499994, -0.500000],
    [0.499996, 0.500000, -0.500000], [-0.499999, 0.500000, -0.499999],
];
const TMPL_BOOK_8T_C3_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 5, 0], [1, 0, 5], [6, 7, 3], [2, 3, 7], [5, 6, 1], [3, 1, 6],
];

const TMPL_BOOK_10T_C0_VERTS: &[[f32; 3]] = &[
    [-0.500000, -0.500000, -0.499998], [-0.499999, 0.499998, -0.499999], [0.499996, -0.500000, -0.500000],
    [0.499995, 0.499998, -0.500000], [0.500000, 0.499998, 0.499999], [-0.499998, 0.500000, 0.500000],
    [0.499996, -0.499997, 0.499998], [-0.499997, -0.499997, 0.500000],
];
const TMPL_BOOK_10T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 5, 6], [7, 6, 5], [3, 1, 4], [5, 4, 1], [2, 3, 6], [4, 6, 3],
    [0, 2, 7], [6, 7, 2],
];

const TMPL_BOOK_10T_C1_VERTS: &[[f32; 3]] = &[
    [-0.500000, -0.500000, -0.500000], [-0.500000, 0.500000, -0.500000], [0.500000, -0.500000, -0.459599],
    [0.500000, 0.500000, -0.459599], [0.500000, 0.500000, 0.500000], [-0.499999, 0.500000, 0.459599],
    [0.500000, -0.500000, 0.500000], [-0.499999, -0.500000, 0.459599],
];
const TMPL_BOOK_10T_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [3, 1, 4], [5, 4, 1], [2, 3, 6], [4, 6, 3], [0, 2, 7], [6, 7, 2],
    [1, 0, 5], [7, 5, 0],
];

const TMPL_BOOK_48T_C0_VERTS: &[[f32; 3]] = &[
    [0.448215, 0.500000, -0.499877], [-0.452651, 0.500000, 0.499999], [0.448215, 0.500000, 0.499999],
    [-0.401539, -0.451506, -0.500000], [0.499182, -0.499997, -0.500000], [0.499180, -0.500000, 0.499876],
    [-0.401539, -0.451509, 0.499876], [-0.426714, 0.240183, -0.499876], [0.447290, 0.193132, -0.499876],
    [-0.374004, -0.181434, -0.453605], [0.395250, 0.195934, -0.453582], [0.447960, -0.225688, -0.453705],
    [-0.374004, -0.181436, -0.500000], [0.500000, -0.228487, -0.499999], [-0.499999, 0.034350, -0.499876],
    [-0.452651, 0.499994, -0.499877], [-0.500000, 0.034353, 0.500000], [-0.426714, 0.240183, 0.499999],
    [-0.374004, -0.181436, 0.499876], [0.395249, 0.195933, 0.453702], [-0.426715, 0.240183, 0.453607],
    [0.447959, -0.225686, 0.453578], [0.447289, 0.193132, 0.500000], [0.499999, -0.228490, 0.499877],
    [-0.426714, 0.240183, -0.453481], [-0.374004, -0.181436, 0.453484],
];
const TMPL_BOOK_48T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [5, 6, 3], [7, 0, 8], [9, 10, 11], [12, 13, 4], [4, 3, 12], [14, 12, 3],
    [1, 15, 16], [14, 16, 15], [16, 14, 6], [3, 6, 14], [17, 16, 18], [19, 20, 21], [18, 16, 6], [0, 2, 8],
    [22, 8, 2], [10, 19, 11], [13, 23, 4], [8, 24, 7], [12, 7, 24], [13, 12, 9], [9, 11, 13], [19, 22, 20],
    [25, 20, 17], [18, 23, 21], [21, 25, 18], [8, 22, 19], [19, 10, 8], [23, 13, 11], [11, 21, 23], [15, 1, 0],
    [22, 17, 20], [24, 8, 10], [2, 1, 17], [17, 22, 2], [16, 17, 1], [6, 5, 18], [23, 18, 5], [4, 23, 5],
    [12, 14, 7], [7, 14, 15], [15, 0, 7], [21, 20, 25], [18, 25, 17], [11, 19, 21], [24, 10, 9], [9, 12, 24],
];

const TMPL_BOOK_48T_C1_VERTS: &[[f32; 3]] = &[
    [-0.466082, 0.128300, -0.481450], [-0.476170, 0.128300, 0.454782], [-0.258471, 0.128300, -0.481597],
    [-0.268682, 0.129107, 0.456577], [0.397385, 0.463013, -0.500000], [0.481624, -0.364984, 0.469888],
    [-0.451986, -0.500000, 0.494852], [-0.500000, -0.468703, -0.448447], [0.413663, -0.315268, -0.460044],
    [0.396254, 0.352299, 0.467856], [-0.268595, 0.050270, 0.470956], [-0.487865, 0.007075, 0.471491],
    [-0.257267, -0.024440, 0.465331], [0.415907, 0.066122, 0.419116], [-0.416258, -0.093194, 0.423569],
    [-0.397923, -0.212257, 0.431073], [0.424744, -0.123903, 0.421907], [0.380227, 0.254455, 0.459704],
    [0.416830, 0.066281, 0.463158], [0.465360, -0.173554, 0.477160], [-0.456779, -0.348623, 0.484210],
    [-0.464156, -0.425731, 0.500000], [0.500000, -0.104781, 0.464850], [0.373866, 0.500000, 0.455145],
    [0.449992, 0.269988, -0.490180], [0.449596, 0.285000, 0.459325], [0.459211, -0.079512, -0.472320],
    [-0.467058, -0.115531, 0.468018], [0.380220, 0.254737, 0.416420], [0.426607, -0.123538, 0.466687],
    [-0.405650, -0.335485, 0.438702], [-0.488413, -0.323811, -0.456481], [-0.434881, -0.357070, -0.451804],
    [-0.486516, 0.023231, -0.476215],
];
const TMPL_BOOK_48T_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 2], [5, 6, 7], [7, 8, 5], [9, 3, 10], [11, 12, 10], [13, 14, 15], [15, 16, 13],
    [9, 17, 18], [18, 19, 9], [19, 20, 21], [21, 5, 19], [22, 19, 5], [4, 23, 24], [25, 24, 23], [24, 25, 26],
    [22, 26, 25], [26, 22, 8], [5, 8, 22], [1, 0, 11], [12, 27, 14], [12, 28, 17], [18, 17, 28], [13, 16, 29],
    [20, 29, 16], [16, 30, 20], [31, 20, 30], [30, 32, 31], [23, 4, 3], [3, 2, 1], [3, 1, 10], [28, 12, 14],
    [10, 17, 9], [6, 5, 21], [11, 0, 33], [27, 12, 11], [29, 20, 19], [19, 22, 9], [25, 9, 22], [9, 25, 23],
    [23, 3, 9], [10, 1, 11], [12, 17, 10], [30, 16, 15], [18, 13, 29], [28, 14, 13], [13, 18, 28], [29, 19, 18],
];

const TMPL_BOOK_58T_C0_VERTS: &[[f32; 3]] = &[
    [0.454296, -0.220231, -0.453281], [0.455537, -0.207497, 0.455830], [0.250403, -0.187766, -0.453760],
    [0.251757, -0.174987, 0.456541], [-0.398943, -0.500000, -0.441345], [-0.478481, 0.495493, 0.465738],
    [0.439912, 0.495493, 0.494889], [0.496552, 0.495493, -0.463134], [-0.402046, 0.500000, -0.500000],
    [-0.404337, -0.316185, 0.464254], [0.252603, -0.087220, 0.470616], [0.468505, -0.074456, 0.472243],
    [0.242541, -0.002302, 0.465042], [-0.419301, 0.005139, 0.416386], [0.399999, 0.048419, 0.424934],
    [0.383534, 0.183856, 0.432179], [-0.425433, 0.217964, 0.419055], [-0.387197, -0.209954, 0.456340],
    [-0.420628, 0.005285, 0.459518], [-0.465168, 0.279949, 0.472962], [0.442674, 0.326282, 0.484506],
    [0.450810, 0.410934, 0.500000], [-0.500000, 0.208973, 0.460738], [-0.384232, -0.484145, 0.451933],
    [-0.447391, -0.243329, -0.456841], [-0.455727, -0.232762, 0.455622], [-0.450624, 0.207589, -0.484424],
    [0.465718, 0.056362, -0.457576], [0.449765, 0.065269, 0.468724], [0.476176, -0.085447, -0.463787],
    [0.414086, 0.040256, -0.414895], [0.409220, 0.178323, -0.416849], [0.392718, 0.319721, 0.439677],
    [0.483011, 0.322747, -0.461093], [0.500000, 0.409078, -0.470768], [-0.386784, -0.210435, 0.413945],
    [-0.427690, 0.218035, 0.462905], [0.429775, 0.316618, -0.418339],
];
const TMPL_BOOK_58T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 2], [5, 6, 7], [7, 8, 5], [9, 3, 10], [11, 12, 10], [13, 14, 15], [15, 16, 13],
    [9, 17, 18], [18, 19, 9], [19, 20, 21], [21, 5, 19], [22, 19, 5], [4, 23, 24], [25, 24, 23], [24, 25, 26],
    [22, 26, 25], [1, 0, 11], [27, 28, 29], [14, 30, 15], [31, 32, 15], [20, 33, 21], [7, 6, 34], [12, 28, 14],
    [12, 35, 17], [18, 17, 35], [13, 16, 36], [20, 36, 16], [16, 32, 20], [28, 27, 30], [30, 14, 28], [33, 20, 32],
    [32, 37, 33], [23, 4, 3], [3, 2, 1], [3, 1, 10], [35, 12, 14], [10, 17, 9], [29, 28, 11], [34, 6, 21],
    [21, 33, 34], [6, 5, 21], [11, 0, 29], [28, 12, 11], [36, 20, 19], [19, 22, 9], [25, 9, 22], [9, 25, 23],
    [23, 3, 9], [10, 1, 11], [12, 17, 10], [37, 32, 31], [15, 30, 31], [32, 16, 15], [18, 13, 36], [35, 14, 13],
    [13, 18, 35], [36, 19, 18],
];

const TMPL_BOOK_46T_C0_VERTS: &[[f32; 3]] = &[
    [-0.454069, -0.220228, 0.456976], [-0.463614, -0.207485, -0.460507], [-0.248439, -0.187766, 0.456477],
    [-0.258111, -0.174977, -0.462207], [0.406314, -0.500000, 0.440818], [0.478251, 0.495500, -0.475008],
    [-0.448214, 0.495500, -0.500000], [-0.496593, 0.495500, 0.467125], [0.409978, 0.500000, 0.500000],
    [0.383327, -0.484140, -0.460622], [0.455315, -0.243330, 0.456222], [0.455397, -0.232755, -0.464690],
    [0.458827, 0.207586, 0.484045], [0.500000, 0.208979, -0.470065], [0.411931, -0.328910, 0.459326],
    [0.416714, 0.279859, 0.495986], [-0.413866, 0.040258, 0.418043], [0.385658, -0.219910, 0.414129],
    [-0.408939, 0.178322, 0.419992], [0.400298, -0.000393, 0.426328], [-0.429660, 0.316623, 0.421594],
    [-0.500000, 0.409083, 0.474846], [0.386575, 0.216482, 0.482240], [-0.476843, -0.074448, -0.477008],
    [-0.254792, -0.011591, 0.460907], [-0.465547, 0.056362, 0.461366], [0.399342, -0.000585, 0.469868],
    [0.388457, 0.216560, 0.437964], [0.385628, -0.220394, 0.456900], [-0.482957, 0.322752, 0.465000],
    [-0.257110, -0.098477, 0.467363], [-0.476040, -0.085444, 0.467685],
];
const TMPL_BOOK_46T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 2], [5, 6, 7], [7, 8, 5], [4, 9, 10], [11, 10, 9], [10, 11, 12], [13, 12, 11],
    [12, 13, 8], [5, 8, 13], [14, 10, 15], [12, 15, 10], [16, 17, 18], [19, 20, 18], [15, 12, 8], [21, 22, 15],
    [15, 7, 21], [1, 0, 23], [16, 24, 17], [24, 16, 25], [19, 26, 27], [19, 17, 28], [22, 29, 20], [20, 27, 22],
    [9, 4, 3], [2, 4, 30], [28, 24, 14], [24, 28, 17], [3, 2, 1], [0, 2, 31], [30, 4, 14], [24, 25, 30],
    [14, 24, 30], [10, 14, 4], [28, 14, 26], [15, 22, 26], [8, 7, 15], [29, 22, 21], [31, 2, 30], [30, 25, 31],
    [23, 0, 31], [18, 17, 19], [26, 19, 28], [27, 20, 19], [26, 14, 15], [26, 22, 27],
];

const TMPL_BOOK_40T_C0_VERTS: &[[f32; 3]] = &[
    [0.415179, 0.500000, -0.499339], [-0.453575, 0.500000, 0.500000], [0.415179, 0.500000, 0.488371],
    [-0.369334, -0.466470, -0.491318], [0.499454, -0.500000, -0.490490], [0.497030, -0.430262, 0.423553],
    [-0.371503, -0.385658, 0.438514], [-0.428457, 0.224271, -0.499079], [0.414562, 0.191736, -0.498277],
    [-0.343084, -0.189475, -0.448275], [0.364303, 0.198900, -0.454459], [0.449740, -0.220091, -0.447615],
    [-0.343020, -0.194717, -0.492234], [0.500000, -0.227255, -0.491431], [-0.498955, 0.016282, -0.498419],
    [-0.453707, 0.484821, -0.500000], [-0.500000, 0.071667, 0.468601], [-0.428989, 0.261005, 0.481805],
    [-0.344506, -0.137219, 0.456724], [0.413782, 0.217723, 0.467287], [0.362643, 0.324009, 0.427987],
    [0.498265, -0.180505, 0.442206], [-0.428522, 0.229516, -0.455120], [0.447127, -0.074217, 0.402906],
];
const TMPL_BOOK_40T_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [5, 6, 3], [7, 0, 8], [9, 10, 11], [12, 13, 4], [4, 3, 12], [14, 12, 3],
    [1, 15, 16], [14, 16, 15], [16, 14, 6], [3, 6, 14], [17, 16, 18], [18, 16, 6], [0, 2, 8], [19, 8, 2],
    [10, 20, 11], [13, 21, 4], [8, 22, 7], [12, 7, 22], [13, 12, 9], [9, 11, 13], [8, 19, 20], [20, 10, 8],
    [21, 13, 11], [11, 23, 21], [15, 1, 0], [22, 8, 10], [2, 1, 17], [17, 19, 2], [16, 17, 1], [6, 5, 18],
    [21, 18, 5], [4, 21, 5], [12, 14, 7], [7, 14, 15], [15, 0, 7], [11, 20, 23], [22, 10, 9], [9, 12, 22],
];

const TMPL_BOXGAG_CRATE_VERTS: &[[f32; 3]] = &[
    [-0.812988, -0.558598, 0.781871], [0.589844, -0.781063, 0.881021], [0.819153, 0.662403, 0.860461],
    [-0.583679, 0.884876, 0.761312], [-1.314819, -0.957729, -1.149732], [0.969696, -1.322376, -1.150327],
    [0.688599, -1.267162, -0.913785], [0.881195, -1.227718, 1.161153], [-1.249023, -0.863796, 0.999125],
    [-0.937012, -0.918438, 0.639443], [1.314819, 0.968739, -1.160848], [1.281830, 0.664555, -0.977735],
    [0.945129, 0.637653, 0.743476], [0.715546, -0.807377, 0.827342], [0.766663, -0.985622, -0.847379],
    [-0.944580, 1.322376, -1.160233], [-0.625336, 1.256702, -0.890752], [-0.896698, 1.292744, 0.915309],
    [1.248383, 0.940159, 1.014277], [0.967682, 0.989994, 0.742352], [-0.857391, 1.008015, -0.909066],
    [-1.127625, -0.693218, -0.912505], [-1.068542, -0.534031, 0.698478], [-0.943024, 0.966602, 0.574096],
    [-0.922974, -0.643551, 1.008103], [0.668182, -0.895916, 1.106578], [0.925201, 0.722034, 1.025393],
    [-0.665955, 0.974400, 0.926282], [-1.267181, -0.680882, -0.943376], [-1.180084, -0.525837, 0.747268],
    [0.949005, -0.863758, 0.840194], [1.010437, -1.043957, -0.912450], [-0.993958, 1.039265, -0.939908],
    [-0.834503, 0.939503, 0.525689], [1.184570, 0.619129, 0.757056], [1.032043, 0.685078, -0.911572],
    [-0.984009, -1.001492, -0.917451], [0.625275, -1.165874, 0.831855], [-0.940826, -0.851711, -0.894830],
    [0.693939, -1.111385, -0.890843], [0.642639, -0.934315, 0.807914], [-0.881836, -0.692883, 0.615638],
    [1.047272, 0.991077, -0.869872], [-0.574890, 1.056492, 0.497552], [0.892792, 0.823856, 0.630908],
    [0.980347, 0.874775, -0.811009], [-0.594574, 1.237644, 0.609567], [-0.597717, 1.125370, -0.831975],
    [-0.646820, 0.897999, -0.983468], [0.874969, 0.639088, -0.959210], [0.637665, -0.922428, -0.931611],
    [-0.904205, -0.667263, -0.955903], [-0.704590, 1.010822, -1.160531], [1.004608, 0.721210, -1.161153],
    [0.733490, -1.013950, -1.150033], [-0.995819, -0.728062, -1.149446],
];
const TMPL_BOXGAG_CRATE_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 6], [7, 8, 9], [5, 10, 11], [12, 13, 14], [10, 15, 16], [17, 18, 19],
    [20, 21, 22], [8, 17, 23], [24, 8, 25], [7, 25, 8], [25, 7, 26], [18, 26, 7], [17, 27, 18], [26, 18, 27],
    [8, 24, 17], [27, 17, 24], [28, 4, 29], [30, 7, 31], [24, 25, 1], [1, 0, 24], [25, 26, 2], [2, 1, 25],
    [26, 27, 3], [3, 2, 26], [27, 24, 0], [0, 3, 27], [23, 17, 32], [22, 33, 20], [29, 4, 8], [23, 29, 8],
    [32, 17, 15], [28, 32, 15], [15, 4, 28], [18, 7, 30], [31, 7, 5], [11, 31, 5], [34, 10, 18], [30, 34, 18],
    [11, 10, 34], [14, 35, 12], [36, 8, 4], [6, 36, 4], [37, 5, 7], [9, 37, 7], [6, 5, 37], [38, 39, 40],
    [40, 41, 38], [9, 8, 36], [42, 18, 10], [16, 42, 10], [43, 44, 45], [19, 18, 42], [46, 15, 17], [19, 46, 17],
    [16, 15, 46], [45, 47, 43], [32, 28, 21], [21, 20, 32], [28, 29, 22], [22, 21, 28], [23, 32, 20], [20, 33, 23],
    [29, 23, 33], [33, 22, 29], [36, 6, 39], [39, 38, 36], [37, 9, 41], [41, 40, 37], [6, 37, 40], [40, 39, 6],
    [9, 36, 38], [38, 41, 9], [34, 30, 13], [13, 12, 34], [30, 31, 14], [14, 13, 30], [31, 11, 35], [35, 14, 31],
    [11, 34, 12], [12, 35, 11], [42, 16, 47], [47, 45, 42], [46, 19, 44], [44, 43, 46], [19, 42, 45], [45, 44, 19],
    [16, 46, 43], [43, 47, 16], [48, 49, 50], [50, 51, 48], [52, 15, 53], [10, 53, 15], [53, 10, 54], [5, 54, 10],
    [4, 55, 5], [54, 5, 55], [15, 52, 4], [55, 4, 52], [52, 53, 49], [49, 48, 52], [53, 54, 50], [50, 49, 53],
    [54, 55, 51], [51, 50, 54], [55, 52, 48], [48, 51, 55],
];

const TMPL_BOXGAG_VATBOX_VERTS: &[[f32; 3]] = &[
    [-0.320068, 0.572974, -0.422549], [-0.320739, 0.573408, 0.522088], [0.607753, 0.475364, -0.428222],
    [0.593267, 0.476850, 0.427960], [-0.601016, 0.064531, 0.467048], [-0.519115, 0.416459, -0.492594],
    [-0.607753, -0.102835, -0.522088], [0.447899, -0.568793, -0.455228], [0.491923, -0.573408, 0.374662],
    [-0.397016, -0.479999, -0.516554], [-0.465643, -0.472911, 0.438506],
];
const TMPL_BOXGAG_VATBOX_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 1, 3], [4, 1, 5], [1, 0, 5], [6, 4, 5], [7, 8, 9], [2, 3, 8], [9, 8, 10],
    [2, 8, 7], [4, 6, 10], [9, 10, 6],
];

const TMPL_BOXGAG_POST_VERTS: &[[f32; 3]] = &[
    [0.233075, 0.335938, -3.768062], [-0.517988, -0.002973, -3.768062], [-0.282382, -0.021598, -1.246434],
    [0.035546, 0.124578, -1.315484], [-0.206861, -0.409318, -3.768062], [-0.103306, -0.255480, -1.246434],
    [0.372753, -0.178344, -3.768062], [0.115941, -0.171429, -1.315484], [-0.273523, -0.023949, 1.005871],
    [0.031822, 0.116442, 0.909682], [-0.101534, -0.248573, 1.005871], [0.109035, -0.167849, 0.909682],
    [-0.174059, 0.155350, 3.768062], [0.378309, 0.409318, 3.690868], [0.137068, -0.250995, 3.554585],
    [0.517988, -0.104965, 3.477392],
];
const TMPL_BOXGAG_POST_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2], [4, 6, 7], [4, 7, 5], [6, 0, 3], [6, 3, 7],
    [3, 2, 8], [3, 8, 9], [2, 5, 10], [2, 10, 8], [5, 7, 11], [5, 11, 10], [7, 3, 9], [7, 9, 11],
    [9, 8, 12], [9, 12, 13], [8, 10, 14], [8, 14, 12], [10, 11, 15], [10, 15, 14], [11, 9, 13], [11, 13, 15],
    [13, 12, 14], [15, 13, 14],
];

const TMPL_DIRIG_LANTERN_VERTS: &[[f32; 3]] = &[
    [0.231430, 0.545567, 0.484871], [0.593185, 0.077618, 0.494511], [0.265549, 0.700611, -1.103764],
    [0.764755, 0.054478, -1.096550], [-0.503494, 0.139103, 0.533825], [-0.297775, 0.621227, 0.547997],
    [-0.749283, 0.139362, -1.042427], [-0.431198, 0.713749, -1.020607], [0.259415, -0.524464, 0.548374],
    [0.280899, -0.713749, -1.036217], [-0.342239, -0.366352, 0.487072], [-0.526016, -0.558216, -1.088673],
    [0.784042, 0.125431, 0.437477], [-0.014725, 0.061466, 0.300797], [0.414474, 0.698719, 0.422825],
    [-0.784042, 0.049091, 0.567081], [-0.514969, -0.537952, 0.549244], [0.710770, 0.140385, 0.638988],
    [0.251053, -0.484089, 0.736561], [0.391708, 0.641087, 0.626839], [-0.261429, 0.617771, 0.722572],
    [-0.681961, 0.048901, 0.754547], [-0.451981, -0.465298, 0.741024], [0.337448, 0.093052, 0.814678],
    [0.221909, 0.330479, 0.807598], [-0.322159, 0.064114, 0.865391], [-0.195145, -0.185368, 0.863613],
    [0.205002, 0.157246, 1.102711], [-0.095718, 0.023556, 1.103764],
];
const TMPL_DIRIG_LANTERN_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 5, 6], [7, 6, 5], [1, 8, 9], [9, 3, 1], [5, 0, 2], [2, 7, 5],
    [10, 4, 6], [6, 11, 10], [8, 10, 11], [11, 9, 8], [12, 8, 13], [14, 12, 13], [5, 14, 13], [15, 5, 13],
    [16, 15, 13], [8, 16, 13], [17, 18, 8], [8, 12, 17], [19, 17, 12], [12, 14, 19], [20, 19, 14], [14, 5, 20],
    [21, 20, 5], [5, 15, 21], [22, 21, 15], [15, 16, 22], [18, 22, 16], [16, 8, 18], [18, 17, 23], [24, 23, 17],
    [17, 19, 24], [20, 24, 19], [24, 20, 25], [20, 21, 25], [26, 25, 21], [21, 22, 26], [18, 26, 22], [26, 18, 23],
    [23, 24, 27], [28, 27, 24], [24, 25, 28], [25, 26, 28], [27, 28, 26], [26, 23, 27],
];

const TMPL_DIRIG_CAP_VERTS: &[[f32; 3]] = &[
    [0.365845, -0.951775, 0.055187], [1.014404, 0.077736, -0.019638], [-0.044678, 0.031097, 0.302612],
    [0.345581, 0.943604, -0.026257], [-0.588440, 0.961052, 0.074154], [-1.014404, 0.191483, 0.052811],
    [-0.714905, -0.743134, -0.000027], [0.385254, -0.961052, -0.275661], [0.987122, 0.037712, -0.292290],
    [0.296997, 0.918457, -0.293400], [-0.556824, 0.883850, -0.285664], [-0.940155, 0.284462, -0.290829],
    [-0.614380, -0.654320, -0.302612],
];
const TMPL_DIRIG_CAP_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [1, 3, 2], [3, 4, 2], [4, 5, 2], [5, 6, 2], [6, 0, 2], [1, 0, 7], [7, 8, 1],
    [3, 1, 8], [8, 9, 3], [4, 3, 9], [9, 10, 4], [5, 4, 10], [10, 11, 5], [6, 5, 11], [11, 12, 6],
    [0, 6, 12], [12, 7, 0],
];

const TMPL_DIRIG_STAND_VERTS: &[[f32; 3]] = &[
    [-0.320068, 0.570884, 0.905663], [-0.145038, 0.428887, 0.426754], [-0.519115, 0.414368, 0.835618],
    [0.607753, 0.473273, 0.899990], [0.415656, 0.330077, 0.451331], [0.184465, 0.181280, 0.305365],
    [-0.350705, -0.057387, 0.388526], [-0.607753, -0.104926, 0.806125], [-0.286349, 0.282557, 0.409942],
    [0.048258, 0.154591, 0.295738], [0.234329, 0.095194, 0.302295], [0.024829, 0.051283, 0.288761],
    [0.324514, -0.252508, 0.406315], [0.447899, -0.570884, 0.872984], [-0.397016, -0.482089, 0.811659],
    [-0.169552, -0.224617, 0.375552], [0.077357, -0.006533, 0.286218], [0.197925, 0.001482, 0.293370],
    [0.403833, 0.030129, -0.139289], [0.370086, 0.093405, -0.147050], [0.278641, 0.076879, -0.186140],
    [0.262829, 0.002640, -0.198603], [0.298652, -0.040216, -0.189261], [0.379721, -0.036884, -0.155929],
    [0.428059, 0.034204, -0.792521], [0.401922, 0.098835, -0.811038], [0.334426, 0.086633, -0.884935],
    [0.323579, 0.013362, -0.905663], [0.351380, -0.030989, -0.884064], [0.411509, -0.031445, -0.820195],
    [0.575450, 0.090815, -0.855021],
];
const TMPL_DIRIG_STAND_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 1], [0, 3, 1], [1, 4, 5], [2, 6, 7], [8, 9, 6], [8, 6, 2], [1, 8, 2],
    [1, 9, 8], [5, 4, 10], [1, 5, 9], [9, 11, 6], [12, 13, 14], [13, 12, 3], [14, 15, 12], [12, 15, 16],
    [12, 4, 3], [12, 17, 4], [7, 6, 14], [15, 14, 6], [11, 15, 6], [16, 15, 11], [12, 16, 17], [17, 10, 4],
    [18, 19, 5], [5, 10, 18], [19, 20, 9], [9, 5, 19], [20, 21, 11], [11, 9, 20], [21, 22, 16], [16, 11, 21],
    [22, 23, 17], [17, 16, 22], [23, 18, 10], [10, 17, 23], [24, 25, 19], [19, 18, 24], [25, 26, 20], [20, 19, 25],
    [26, 27, 21], [21, 20, 26], [27, 28, 22], [22, 21, 27], [28, 29, 23], [23, 22, 28], [29, 24, 18], [18, 23, 29],
    [25, 24, 30], [26, 25, 30], [27, 26, 30], [28, 27, 30], [29, 28, 30], [24, 29, 30],
];

const TMPL_DIRIG_LID_VERTS: &[[f32; 3]] = &[
    [0.034718, -0.113367, 0.121819], [-0.461769, -0.472911, -0.069614], [0.495798, -0.573408, -0.133458],
    [0.059245, 0.160988, 0.133458], [-0.316865, 0.573408, 0.013968], [-0.597142, 0.064531, -0.041072],
    [0.597142, 0.476850, -0.080160],
];
const TMPL_DIRIG_LID_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [5, 1, 0], [5, 0, 3], [6, 0, 2], [3, 0, 6], [6, 4, 3],
];

const TMPL_DIRIG_SPOUT_VERTS: &[[f32; 3]] = &[
    [0.811599, -0.157155, -0.131079], [0.774475, -0.192385, 0.131079], [-0.811599, -0.050118, 0.131077],
    [-0.811599, -0.050118, -0.007629], [0.811600, 0.192385, -0.131079], [-0.811600, 0.134822, -0.007629],
    [-0.811600, 0.134822, 0.131077], [0.774476, 0.157147, 0.131079],
];
const TMPL_DIRIG_SPOUT_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 6], [6, 7, 4], [0, 3, 5], [5, 4, 0], [2, 1, 7], [7, 6, 2],
];

const TMPL_DIRIG_VAT_C1_VERTS: &[[f32; 3]] = &[
    [-0.364234, -0.024850, -0.368878], [-0.364761, -0.024404, 0.373336], [0.046488, 0.101550, -0.029557],
    [0.353373, -0.100394, 0.299379], [0.364761, -0.101550, -0.373336],
];
const TMPL_DIRIG_VAT_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 1, 3], [4, 2, 3], [0, 2, 4],
];

const TMPL_DIRIG_VAT_C2_VERTS: &[[f32; 3]] = &[
    [-0.341587, 0.007994, -0.327018], [0.020368, 0.067297, -0.062386], [0.322278, -0.061782, -0.375202],
    [0.376187, -0.067297, 0.375202], [-0.376187, 0.011627, 0.325038],
];
const TMPL_DIRIG_VAT_C2_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 1, 3], [0, 4, 1], [1, 4, 3],
];

const TMPL_TELEF_GONDOLA_VERTS: &[[f32; 3]] = &[
    [-3.705793, 1.706050, -4.763431], [-2.337633, 1.151589, -5.808567], [-2.453128, -1.511767, -5.749077],
    [-1.622368, -3.721268, -4.759353], [1.036043, -2.576621, -5.950667], [0.921353, -3.793535, -4.762982],
    [-0.955774, -2.514525, -5.911489], [-2.866576, -2.862732, -4.758452], [-3.818687, -1.403277, -4.757873],
    [0.071277, 0.009218, -6.432276], [-3.125819, -1.342707, -4.958075], [-1.311835, -3.242703, -4.958564],
    [1.199890, 2.480499, -5.879959], [-0.803621, 2.549374, -5.749577], [2.723103, 1.466689, -5.934320],
    [1.642057, 3.690636, -4.759353], [-1.336834, 3.793535, -4.762982], [2.930666, 2.872874, -4.718032],
    [3.818687, 1.459855, -4.717478], [3.710236, -1.711251, -4.739606], [-2.638733, 3.031534, -4.765185],
    [-1.989437, 2.608314, -4.963021], [0.133294, 0.192078, -5.048303], [-0.987680, 3.195628, -4.961369],
    [-3.125464, -2.660216, -3.853870], [-3.000833, -2.835725, -3.854130], [-2.482445, -2.966237, -4.867212],
    [-1.036621, -3.336624, -2.670244], [1.581735, -3.458280, -2.906860], [1.535777, -3.427568, -2.706506],
    [-1.043081, -3.383709, -2.927986], [-2.457255, -2.527807, -2.555892], [-2.638391, -2.313310, -2.538534],
    [-2.789654, -2.345392, -2.759036], [-2.603139, -2.609125, -2.831763], [-1.728055, -2.021674, -0.611780],
    [-0.843055, -0.870281, 2.123174], [-2.511156, -2.614383, -4.865198], [-2.810719, -2.608067, -3.854729],
    [-2.468526, -2.341688, -2.742334], [-1.654578, -1.778304, -0.509310], [-0.685782, -1.036177, 2.149820],
    [-1.626840, -1.933858, -0.342849], [-2.365383, -2.282455, -2.472862], [-0.709840, 0.995413, 1.771790],
    [-1.458119, 1.945592, 0.035038], [-0.840779, 0.864481, 1.828221], [-1.705398, 1.890460, -0.158287],
    [-1.535410, 2.023574, -0.142790], [-2.792916, 2.528241, -2.680358], [-1.542024, 1.876923, -0.297971],
    [-0.685850, 0.837510, 1.902169], [-2.501301, 2.636239, -2.336977], [-2.374294, 2.360673, -2.391354],
    [-2.602257, 2.676938, -2.564502], [-2.508716, 2.407365, -2.726752], [2.561191, -3.156656, -4.735085],
    [3.274921, -2.874576, -3.865514], [3.087903, -3.006216, -3.865067], [2.466086, -3.139687, -4.872998],
    [2.896356, -2.713809, -2.878488], [3.019507, -2.482132, -2.782431], [2.735809, -2.346884, -2.828828],
    [0.929771, -1.044188, 1.688849], [0.799231, -1.165668, 1.761022], [1.608989, -1.908613, -0.017231],
    [2.829357, -2.616228, -2.666576], [2.554291, -2.817026, -4.870875], [2.951494, -2.773801, -3.865022],
    [2.615894, -2.304400, -2.546674], [1.696900, -1.804384, -0.370192], [2.940763, 2.379749, -2.546712],
    [1.657050, 1.868975, -0.345264], [0.921090, 0.773959, 1.382243], [2.682470, 2.589597, -2.454060],
    [2.570000, 2.325654, -2.383062], [2.695298, 2.392947, -2.657094], [1.606370, 1.663605, -0.286810],
    [0.765797, 0.759654, 1.516338], [0.062545, -1.032889, 2.103992], [0.231489, -0.817655, 3.663200],
    [-0.213706, -0.986987, 3.750032], [0.774988, -1.014133, 1.836635], [0.408713, -0.382429, 3.523073],
    [0.791321, -0.137835, 1.772500], [0.257076, 0.086852, 3.401068], [-0.176639, 0.334741, 3.366651],
    [0.024675, 0.858709, 1.751493], [0.969985, -1.590325, 3.736549], [-0.241947, -2.026491, 4.044951],
    [1.450023, -0.436982, 3.167345], [1.039565, 0.889020, 2.811282], [-0.142139, 1.543806, 2.829501],
    [0.196310, -0.218018, 5.592858], [0.061128, -0.617725, 4.541775], [0.475579, 0.069970, 4.143320],
    [-0.114105, 0.166937, 5.548395], [-0.618559, 0.149031, 3.453074], [-0.797221, -0.304952, 3.593812],
    [-0.723838, -0.024883, 2.134594], [-0.643192, -0.759718, 3.715052], [-0.659724, -0.865310, 2.218395],
    [-1.353623, 1.044840, 2.814210], [-1.838814, -0.241422, 3.212132], [-1.423562, -1.464897, 3.875635],
    [-0.763457, -0.377695, 4.323176], [-0.384667, 0.492225, 3.947792], [-0.441430, -0.163533, 6.128767],
    [-0.421880, 0.083266, 5.675383], [-0.242826, 0.583047, 6.209296], [-0.503125, 0.566077, 6.432276],
    [-0.655688, 0.648854, 6.151389], [-0.402803, 0.604491, 6.064791], [-0.678778, 1.406390, 6.120361],
    [-1.028416, -3.101640, -2.732597], [1.447212, -3.270761, -2.805114], [3.349806, 2.641915, -3.777794],
    [3.225309, 2.821264, -3.778053], [2.638681, 2.879889, -4.867212], [1.263700, 3.396690, -2.529759],
    [-1.355690, 3.488748, -2.804785], [-1.309219, 3.472731, -2.602275], [1.269293, 3.418957, -2.825911],
    [2.829505, 2.648821, -2.729688], [2.667395, 2.528131, -4.865199], [3.035358, 2.598288, -3.778653],
    [-3.050174, 2.867862, -3.789438], [-2.863038, 3.002899, -3.788991], [-2.242054, 3.112512, -4.872999],
    [-2.669759, 2.760096, -2.776416], [-2.330248, 2.790165, -4.870875], [-2.726471, 2.775000, -3.788945],
    [1.255382, 3.158496, -2.630524], [-1.220747, 3.313265, -2.703040], [0.149071, -1.797895, 1.750964],
    [1.171012, -1.516544, 1.515037], [1.408243, -0.123258, 1.156820], [1.157443, 1.238518, 1.131540],
    [-0.019909, 1.548788, 1.204472], [-1.083892, 1.329069, 1.616174], [-1.257871, 0.068727, 1.771697],
    [-1.043510, -1.297063, 2.104198], [0.788526, 0.917302, 1.415749], [1.542183, 1.762489, -0.110934],
    [1.705460, -1.985282, -0.228201], [2.738992, -2.581606, -2.471718], [0.053161, -3.032012, -1.144631],
    [-0.113724, -2.965989, -0.941560], [-0.034548, -2.786623, -1.220134], [-1.146603, -2.885145, -1.691365],
    [-1.094427, -3.038533, -1.947209], [1.035977, -3.201430, -1.685571], [0.936742, -3.203842, -1.983766],
    [-0.361411, -2.943413, -1.168559], [-0.177038, -3.072331, -1.306927], [-0.555796, -2.654488, -0.746741],
    [-0.656604, -2.686743, -0.988067], [-0.967925, -2.413664, -0.455896], [-0.961615, -2.492764, -0.786650],
    [-1.441413, -2.239810, -0.604799], [-1.011896, -2.705003, -1.879534], [-0.486355, -2.519579, -0.955962],
    [-0.855934, -2.271815, -0.764986], [-1.323172, -2.008680, -0.632441], [1.004114, -2.945747, -1.731040],
    [0.084785, 3.054909, -0.959553], [0.246394, 3.005092, -0.752125], [0.172677, 2.816856, -1.032511],
    [1.298006, 2.898678, -1.474579], [1.253098, 3.028135, -1.731841], [-0.882491, 3.209963, -1.526174],
    [-0.776343, 3.182945, -1.821675], [0.499912, 2.980816, -0.972546], [0.319473, 3.089777, -1.115808],
    [0.682047, 2.723346, -0.545522], [0.789143, 2.745898, -0.784159], [1.085444, 2.499079, -0.243776],
    [1.088123, 2.570028, -0.574656], [0.937298, 2.732924, -1.576215], [0.616926, 2.586646, -0.756366],
    [0.980509, 2.360041, -0.555561], [1.273156, 2.065478, -0.414988], [-0.851195, 2.967507, -1.570560],
    [-2.880740, 1.374120, -4.959346], [1.402353, 3.042866, -4.956577], [3.244626, 1.312585, -4.956608],
    [3.290972, -1.342221, -4.962698], [2.581478, 2.425407, -4.973789], [2.304599, -2.707880, -4.960969],
    [0.731784, -3.138700, -5.047634], [2.071801, -0.902350, -6.034484],
];
const TMPL_TELEF_GONDOLA_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 4, 3], [7, 8, 2], [0, 2, 8], [1, 9, 2], [7, 6, 3], [2, 9, 6],
    [7, 10, 8], [7, 11, 10], [12, 9, 13], [14, 9, 12], [15, 13, 16], [12, 13, 15], [17, 18, 14], [19, 14, 18],
    [17, 12, 15], [14, 12, 17], [9, 1, 13], [0, 20, 1], [13, 20, 16], [13, 1, 20], [20, 21, 16], [21, 22, 23],
    [20, 0, 21], [24, 7, 25], [26, 25, 7], [27, 28, 29], [30, 28, 27], [31, 32, 33], [24, 34, 33], [31, 35, 36],
    [31, 36, 32], [34, 27, 31], [34, 31, 33], [7, 24, 37], [38, 37, 24], [25, 26, 38], [37, 38, 26], [24, 33, 38],
    [39, 38, 33], [40, 41, 42], [31, 39, 43], [32, 36, 43], [40, 43, 36], [34, 38, 39], [44, 45, 46], [47, 48, 49],
    [50, 44, 51], [52, 53, 54], [53, 49, 55], [50, 51, 46], [56, 57, 58], [58, 59, 56], [60, 57, 61], [62, 63, 61],
    [63, 64, 65], [28, 66, 29], [66, 60, 61], [57, 56, 67], [67, 68, 57], [59, 58, 68], [68, 67, 59], [61, 57, 68],
    [68, 62, 61], [63, 65, 61], [69, 70, 63], [68, 60, 62], [71, 72, 73], [74, 72, 71], [75, 74, 76], [77, 73, 78],
    [77, 75, 71], [79, 80, 81], [79, 82, 80], [82, 83, 80], [82, 84, 83], [84, 85, 83], [84, 78, 85], [78, 86, 85],
    [78, 87, 86], [81, 88, 89], [81, 80, 88], [80, 90, 88], [80, 83, 90], [83, 91, 90], [83, 85, 91], [85, 92, 91],
    [85, 86, 92], [93, 94, 95], [96, 93, 95], [87, 97, 86], [87, 51, 97], [51, 98, 97], [51, 99, 98], [99, 100, 98],
    [99, 101, 100], [101, 81, 100], [101, 79, 81], [86, 102, 92], [86, 97, 102], [97, 103, 102], [97, 98, 103], [98, 104, 103],
    [98, 100, 104], [100, 89, 104], [100, 81, 89], [105, 102, 103], [105, 103, 104], [105, 104, 94], [106, 91, 92], [106, 92, 102],
    [95, 90, 91], [106, 95, 91], [95, 88, 90], [94, 89, 88], [95, 94, 88], [94, 104, 89], [107, 108, 105], [102, 105, 106],
    [96, 106, 108], [94, 93, 107], [96, 95, 106], [107, 105, 94], [107, 93, 109], [108, 106, 105], [93, 96, 109], [107, 110, 111],
    [111, 112, 108], [107, 109, 110], [109, 96, 112], [108, 112, 96], [109, 112, 113], [107, 111, 108], [110, 109, 113], [112, 111, 113],
    [111, 110, 113], [25, 34, 24], [38, 34, 25], [34, 30, 27], [114, 30, 39], [39, 30, 34], [27, 114, 31], [114, 39, 31],
    [60, 58, 57], [60, 68, 58], [66, 28, 60], [115, 66, 62], [66, 115, 29], [115, 114, 27], [27, 29, 115], [28, 115, 62],
    [28, 62, 60], [114, 115, 28], [114, 28, 30], [116, 17, 117], [118, 117, 17], [119, 120, 121], [122, 120, 119], [116, 123, 71],
    [123, 119, 74], [123, 74, 71], [17, 116, 124], [125, 124, 116], [117, 118, 125], [124, 125, 118], [116, 71, 125], [76, 125, 71],
    [123, 125, 76], [20, 126, 127], [127, 128, 20], [129, 126, 49], [120, 54, 121], [54, 129, 49], [126, 20, 130], [130, 131, 126],
    [128, 127, 131], [131, 130, 128], [49, 126, 131], [131, 55, 49], [131, 129, 55], [117, 123, 116], [125, 123, 117], [123, 122, 119],
    [132, 122, 76], [76, 122, 123], [119, 132, 74], [132, 76, 74], [129, 127, 126], [129, 131, 127], [54, 120, 129], [133, 54, 55],
    [54, 133, 121], [133, 132, 119], [119, 121, 133], [120, 133, 55], [120, 55, 129], [132, 133, 120], [132, 120, 122], [82, 79, 134],
    [134, 135, 82], [84, 82, 135], [135, 136, 84], [78, 84, 136], [136, 137, 78], [87, 78, 137], [137, 138, 87], [51, 87, 138],
    [138, 139, 51], [99, 51, 139], [139, 140, 99], [101, 99, 140], [140, 141, 101], [79, 101, 141], [141, 134, 79], [52, 54, 49],
    [45, 48, 47], [50, 45, 44], [47, 53, 50], [55, 54, 53], [53, 47, 49], [46, 45, 47], [48, 52, 49], [48, 50, 52],
    [53, 52, 50], [47, 50, 46], [142, 143, 78], [143, 142, 73], [77, 72, 75], [72, 143, 73], [73, 77, 71], [77, 78, 143],
    [75, 72, 74], [75, 76, 71], [69, 144, 70], [64, 82, 65], [145, 69, 66], [145, 66, 61], [62, 69, 63], [62, 66, 69],
    [144, 69, 145], [144, 145, 61], [65, 70, 144], [65, 144, 61], [70, 65, 82], [70, 82, 63], [101, 40, 36], [101, 41, 40],
    [42, 35, 40], [42, 41, 36], [35, 43, 40], [35, 42, 36], [35, 31, 43], [43, 39, 32], [7, 2, 6], [6, 9, 4],
    [146, 144, 65], [146, 65, 147], [144, 146, 70], [148, 70, 146], [147, 65, 148], [70, 148, 65], [149, 31, 150], [39, 150, 31],
    [151, 66, 145], [152, 66, 151], [146, 147, 153], [149, 154, 153], [154, 151, 146], [147, 155, 156], [155, 157, 156], [158, 157, 42],
    [156, 157, 158], [154, 146, 153], [156, 153, 147], [159, 158, 42], [42, 35, 159], [31, 149, 43], [160, 43, 149], [150, 39, 160],
    [43, 160, 39], [149, 153, 160], [148, 160, 153], [161, 155, 148], [147, 148, 155], [162, 157, 161], [155, 161, 157], [42, 157, 163],
    [162, 163, 157], [161, 156, 162], [158, 162, 156], [153, 156, 148], [161, 148, 156], [163, 40, 42], [158, 159, 162], [163, 162, 159],
    [159, 35, 163], [40, 163, 35], [154, 160, 148], [150, 154, 149], [160, 154, 150], [154, 152, 151], [164, 152, 148], [148, 152, 154],
    [151, 164, 146], [164, 148, 146], [69, 164, 151], [151, 145, 69], [164, 69, 66], [164, 66, 152], [165, 48, 45], [165, 45, 166],
    [48, 165, 50], [167, 50, 165], [166, 45, 167], [50, 167, 45], [168, 74, 169], [76, 169, 74], [170, 54, 52], [171, 54, 170],
    [165, 166, 172], [168, 173, 172], [173, 170, 165], [166, 174, 175], [174, 176, 175], [175, 176, 177], [173, 165, 172], [175, 172, 166],
    [143, 177, 176], [143, 72, 177], [74, 168, 75], [178, 75, 168], [169, 76, 178], [75, 178, 76], [168, 172, 178], [167, 178, 172],
    [179, 174, 167], [166, 167, 174], [180, 176, 179], [174, 179, 176], [180, 181, 176], [179, 175, 180], [177, 180, 175], [172, 175, 167],
    [179, 167, 175], [143, 176, 77], [181, 77, 176], [181, 180, 177], [177, 72, 181], [77, 181, 72], [173, 178, 167], [169, 173, 168],
    [178, 173, 169], [173, 171, 170], [182, 171, 167], [167, 171, 173], [170, 182, 165], [182, 167, 165], [53, 182, 170], [170, 52, 53],
    [182, 53, 54], [182, 54, 171], [8, 10, 183], [184, 17, 15], [16, 184, 15], [185, 186, 18], [17, 187, 185], [187, 22, 185],
    [184, 187, 17], [187, 184, 22], [22, 21, 183], [5, 56, 188], [188, 186, 22], [4, 56, 5], [23, 22, 184], [11, 5, 189],
    [189, 22, 11], [189, 188, 22], [22, 186, 185], [16, 21, 23], [22, 183, 10], [11, 22, 10], [7, 3, 11], [5, 11, 3],
    [18, 186, 19], [18, 17, 185], [16, 23, 184], [21, 0, 183], [8, 183, 0], [5, 188, 189], [188, 56, 19], [188, 19, 186],
    [9, 190, 4], [19, 56, 190], [4, 190, 56], [14, 190, 9], [190, 14, 19],
];

const TMPL_TELEF_TROLLEY_VERTS: &[[f32; 3]] = &[
    [0.259544, -0.038798, 1.248538], [-0.092923, -0.612070, 1.820145], [-0.101601, -0.860576, 1.219833],
    [-0.071972, -0.012125, 2.068802], [-0.051022, 0.587819, 1.820144], [-0.042344, 0.836325, 1.219833],
    [-0.051022, 0.587819, 0.619522], [-0.071973, -0.012125, 0.370865], [-0.092923, -0.612071, 0.619522],
    [-0.787404, -0.587819, 1.820145], [-0.796082, -0.836324, 1.219833], [-0.766454, 0.012126, 2.068802],
    [-0.745503, 0.612071, 1.820145], [-0.736825, 0.860576, 1.219833], [-0.745503, 0.612071, 0.619522],
    [-0.766454, 0.012126, 0.370865], [-0.787404, -0.587819, 0.619522], [-1.130835, 0.024851, 1.219833],
    [1.130835, -0.084321, -2.020894], [0.634984, -0.067006, -2.068802], [0.713322, 0.245720, -1.777886],
    [0.953422, -0.393586, -1.846708], [0.240633, -0.128986, -0.345103], [0.134239, -0.257960, -0.385484],
    [0.143496, 0.007095, -0.385484], [0.052373, -0.122413, -0.419806], [-0.002533, -0.293137, 1.395918],
    [0.014794, 0.203047, 1.395918], [-0.097156, -0.041439, 1.148742],
];
const TMPL_TELEF_TROLLEY_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [0, 5, 4], [0, 6, 5], [0, 7, 6], [0, 8, 7], [0, 2, 8],
    [2, 9, 10], [2, 1, 9], [1, 11, 9], [1, 3, 11], [3, 12, 11], [3, 4, 12], [4, 13, 12], [4, 5, 13],
    [5, 14, 13], [5, 6, 14], [6, 15, 14], [6, 7, 15], [7, 16, 15], [7, 8, 16], [8, 10, 16], [8, 2, 10],
    [17, 10, 9], [17, 9, 11], [17, 11, 12], [17, 12, 13], [17, 13, 14], [17, 14, 15], [17, 15, 16], [17, 16, 10],
    [18, 19, 20], [18, 21, 19], [21, 22, 23], [21, 18, 22], [18, 24, 22], [18, 20, 24], [20, 25, 24], [20, 19, 25],
    [19, 23, 25], [19, 21, 23], [23, 0, 26], [23, 22, 0], [22, 27, 0], [22, 24, 27], [24, 28, 27], [24, 25, 28],
    [25, 26, 28], [25, 23, 26], [27, 28, 26], [27, 26, 0],
];

const TMPL_TELEF_AWNING_VERTS: &[[f32; 3]] = &[
    [-2.632828, -2.081739, 0.896591], [1.319412, -1.277149, 0.543686], [0.248184, 0.245485, 1.561050],
    [-2.609970, 0.071655, -0.314499], [-1.026535, 1.323021, 0.579758], [-2.239365, 1.701807, -1.335587],
    [1.580643, -2.671766, -1.415207], [-0.478622, -2.516131, -0.263718], [0.548721, 0.526999, 0.370407],
    [-1.395615, 2.671766, -1.561050], [2.632828, -2.057936, -1.455246],
];
const TMPL_TELEF_AWNING_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 0, 4], [5, 3, 4], [6, 1, 7], [1, 0, 7], [0, 2, 4], [3, 5, 8], [8, 6, 7],
    [0, 3, 8], [0, 8, 7], [9, 10, 8], [10, 6, 8], [5, 9, 8],
];

const TMPL_TELEF_DRUM_144_VERTS: &[[f32; 3]] = &[
    [-1.264484, 0.000306, 0.000053], [-1.264385, 1.017183, -1.666307], [-1.264660, 0.047762, -1.951465],
    [-1.264117, 1.714121, -0.934630], [-1.264824, -0.934407, -1.713733], [-1.264045, 1.951895, 0.047479],
    [-1.264047, 1.666725, 1.016891], [-1.264143, 0.935018, 1.713901], [-1.264413, -0.047090, 1.951635],
    [-1.264688, -1.016511, 1.666477], [-1.264851, -1.713509, 0.934797], [-1.265033, -1.951230, -0.047371],
    [-1.265028, -1.666053, -1.016783], [-0.700172, 1.017017, -1.666332], [-0.700449, 0.047596, -1.951551],
    [-0.700010, 1.714015, -0.934652], [-0.699832, 1.951729, 0.047454], [-0.699834, 1.666559, 1.016866],
    [-0.700041, 0.934905, 1.713817], [-0.700200, -0.047256, 1.951610], [-0.700475, -1.016677, 1.666452],
    [-0.700744, -1.713615, 0.934774], [-0.700816, -1.951389, -0.047396], [-0.700815, -1.666219, -1.016808],
    [-0.700721, -0.934519, -1.713756], [-0.700440, 0.039443, -1.615655], [0.700458, 0.841695, -1.379700],
    [0.700211, 0.039110, -1.615774], [-0.700196, 0.842021, -1.379580], [0.700620, 1.418728, -0.773905],
    [-0.700032, 1.419061, -0.773846], [0.700735, 1.615557, 0.039217], [-0.699921, 1.615883, 0.039276],
    [0.700789, 1.379425, 0.841778], [-0.699971, 1.379812, 0.841900], [0.700656, 0.773668, 1.418825],
    [-0.700101, 0.774062, 1.418947], [0.700443, -0.039436, 1.615655], [-0.700207, -0.039103, 1.615774],
    [0.700196, -0.842021, 1.379580], [-0.700456, -0.841689, 1.379639], [0.700034, -1.419054, 0.773785],
    [-0.700617, -1.418722, 0.773905], [0.699919, -1.615883, -0.039337], [-0.700731, -1.615550, -0.039217],
    [0.699975, -1.379805, -0.841900], [-0.700677, -1.379472, -0.841842], [0.700105, -0.774055, -1.418947],
    [-0.700652, -0.773661, -1.418825], [0.700203, 0.047263, -1.951610], [1.264691, 1.016518, -1.666477],
    [1.264417, 0.047097, -1.951635], [0.700478, 1.016684, -1.666452], [1.264851, 1.713509, -0.934797],
    [0.700747, 1.713622, -0.934774], [1.265032, 1.951230, 0.047310], [0.700820, 1.951396, 0.047396],
    [1.265028, 1.666053, 1.016783], [0.700815, 1.666219, 1.016808], [1.264828, 0.934413, 1.713733],
    [0.700724, 0.934526, 1.713756], [1.264664, -0.047755, 1.951465], [0.700451, -0.047589, 1.951490],
    [1.264389, -1.017176, 1.666307], [0.700176, -1.017010, 1.666332], [1.264117, -1.714121, 0.934630],
    [0.700013, -1.714008, 0.934652], [1.264047, -1.951888, -0.047540], [0.699835, -1.951722, -0.047454],
    [1.264049, -1.666718, -1.016952], [0.699836, -1.666552, -1.016927], [1.264143, -0.935018, -1.713901],
    [0.700039, -0.934905, -1.713878], [1.264483, -0.000306, -0.000114],
];
const TMPL_TELEF_DRUM_144_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 2, 4], [0, 5, 3], [0, 6, 5], [0, 7, 6], [0, 8, 7], [0, 9, 8],
    [0, 10, 9], [0, 11, 10], [0, 12, 11], [0, 4, 12], [2, 13, 14], [2, 1, 13], [1, 15, 13], [1, 3, 15],
    [3, 16, 15], [3, 5, 16], [5, 17, 16], [5, 6, 17], [6, 18, 17], [6, 7, 18], [7, 19, 18], [7, 8, 19],
    [8, 20, 19], [8, 9, 20], [9, 21, 20], [9, 10, 21], [10, 22, 21], [10, 11, 22], [11, 23, 22], [11, 12, 23],
    [12, 24, 23], [12, 4, 24], [4, 14, 24], [4, 2, 14], [25, 26, 27], [25, 28, 26], [28, 29, 26], [28, 30, 29],
    [30, 31, 29], [30, 32, 31], [32, 33, 31], [32, 34, 33], [34, 35, 33], [34, 36, 35], [36, 37, 35], [36, 38, 37],
    [38, 39, 37], [38, 40, 39], [40, 41, 39], [40, 42, 41], [42, 43, 41], [42, 44, 43], [44, 45, 43], [44, 46, 45],
    [46, 47, 45], [46, 48, 47], [48, 27, 47], [48, 25, 27], [49, 50, 51], [49, 52, 50], [52, 53, 50], [52, 54, 53],
    [54, 55, 53], [54, 56, 55], [56, 57, 55], [56, 58, 57], [58, 59, 57], [58, 60, 59], [60, 61, 59], [60, 62, 61],
    [62, 63, 61], [62, 64, 63], [64, 65, 63], [64, 66, 65], [66, 67, 65], [66, 68, 67], [68, 69, 67], [68, 70, 69],
    [70, 71, 69], [70, 72, 71], [72, 51, 71], [72, 49, 51], [73, 51, 50], [73, 71, 51], [73, 50, 53], [73, 53, 55],
    [73, 55, 57], [73, 57, 59], [73, 59, 61], [73, 61, 63], [73, 63, 65], [73, 65, 67], [73, 67, 69], [73, 69, 71],
    [14, 13, 28], [28, 25, 14], [13, 15, 30], [30, 28, 13], [15, 16, 32], [32, 30, 15], [16, 17, 34], [34, 32, 16],
    [17, 18, 36], [36, 34, 17], [18, 19, 38], [38, 36, 18], [19, 20, 40], [40, 38, 19], [20, 21, 42], [42, 40, 20],
    [21, 22, 44], [44, 42, 21], [22, 23, 46], [46, 44, 22], [23, 24, 48], [48, 46, 23], [24, 14, 25], [25, 48, 24],
    [52, 49, 27], [27, 26, 52], [54, 52, 26], [26, 29, 54], [56, 54, 29], [29, 31, 56], [58, 56, 31], [31, 33, 58],
    [60, 58, 33], [33, 35, 60], [62, 60, 35], [35, 37, 62], [64, 62, 37], [37, 39, 64], [66, 64, 39], [39, 41, 66],
    [68, 66, 41], [41, 43, 68], [70, 68, 43], [43, 45, 70], [72, 70, 45], [45, 47, 72], [49, 72, 47], [47, 27, 49],
];

const TMPL_TELEF_DRUM_62_VERTS: &[[f32; 3]] = &[
    [-1.263980, 1.832894, -0.431765], [-1.264237, 1.017042, -1.654467], [-1.264508, -0.443455, -1.820761],
    [-1.264042, 0.934893, 1.725742], [-1.263899, 1.666607, 1.028731], [-1.264211, -0.531888, 1.820861],
    [-1.264557, -1.832457, 0.455548], [-1.264638, -1.666171, -1.004948], [-0.700035, 1.016954, -1.654492],
    [-0.700310, -0.443537, -1.820786], [-0.700115, -0.532037, 1.820839], [-0.699844, 0.934812, 1.725717],
    [-0.700461, -1.832606, 0.455526], [-0.700440, -1.666252, -1.004972], [-0.700230, -0.367162, -1.505403],
    [0.700652, 0.841726, -1.367860], [0.700428, -0.367429, -1.505523], [-0.700006, 0.841993, -1.367741],
    [-0.699859, 0.773983, 1.430785], [0.700613, -0.440690, 1.509424], [0.700802, 0.773710, 1.430666],
    [-0.700049, -0.440416, 1.509544], [0.700350, -1.517425, 0.379090], [-0.700312, -1.517151, 0.379149],
    [0.700277, -1.379760, -0.830063], [-0.700386, -1.379487, -0.830005], [0.700352, -0.443810, -1.820905],
    [1.264820, 1.016606, -1.654635], [1.264545, -0.443885, -1.820929], [0.700623, 1.016687, -1.654611],
    [0.700818, 0.934538, 1.725598], [1.264746, -0.532392, 1.820756], [1.265011, 0.934463, 1.725573],
    [0.700548, -0.532311, 1.820780], [1.264398, -1.832961, 0.455382], [0.700302, -1.832812, 0.455404],
    [1.264419, -1.666607, -1.005116], [0.700221, -1.666526, -1.005092], [1.265078, 1.832457, -0.431872],
    [1.265155, 1.666177, 1.028624],
];
const TMPL_TELEF_DRUM_62_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 4], [0, 5, 3], [0, 6, 5], [0, 7, 6], [0, 2, 7], [2, 8, 9], [2, 1, 8],
    [3, 10, 11], [3, 5, 10], [5, 12, 10], [5, 6, 12], [6, 13, 12], [6, 7, 13], [7, 9, 13], [7, 2, 9],
    [14, 15, 16], [14, 17, 15], [18, 19, 20], [18, 21, 19], [21, 22, 19], [21, 23, 22], [23, 24, 22], [23, 25, 24],
    [25, 16, 24], [25, 14, 16], [26, 27, 28], [26, 29, 27], [30, 31, 32], [30, 33, 31], [33, 34, 31], [33, 35, 34],
    [35, 36, 34], [35, 37, 36], [37, 28, 36], [37, 26, 28], [38, 28, 27], [38, 39, 32], [38, 32, 31], [38, 31, 34],
    [38, 34, 36], [38, 36, 28], [9, 8, 17], [17, 14, 9], [11, 10, 21], [21, 18, 11], [10, 12, 23], [23, 21, 10],
    [12, 13, 25], [25, 23, 12], [13, 9, 14], [14, 25, 13], [29, 26, 16], [16, 15, 29], [33, 30, 20], [20, 19, 33],
    [35, 33, 19], [19, 22, 35], [37, 35, 22], [22, 24, 37], [26, 37, 24], [24, 16, 26],
];

const TMPL_TELEF_XBRACE_54_VERTS: &[[f32; 3]] = &[
    [0.116737, -0.095315, -0.191894], [1.487385, -0.037009, 1.269691], [1.438613, -0.016346, 1.460000],
    [0.037662, -0.194919, 0.012209], [-0.645408, 0.021185, -0.599770], [-1.393138, -0.229971, -1.360465],
    [-0.616286, 0.030881, -0.882747], [-1.473816, 0.010033, -1.460000], [0.644883, -0.127613, -0.751582],
    [1.500000, 0.010291, -1.437791], [1.428938, -0.013322, -1.218887], [0.603430, 0.045916, -1.005227],
    [-0.134279, -0.180849, -0.177183], [-0.022278, -0.149146, -0.348409], [-0.598689, -0.184488, 0.523166],
    [-0.679339, -0.148580, 0.299633], [-0.833946, -0.235427, 0.881379], [-0.854622, -0.165195, 0.556524],
    [-1.207247, -0.212657, 1.160645], [-1.398972, -0.087132, 1.387783], [-1.105140, -0.226560, 0.840913],
    [-1.461876, -0.126027, 1.133086], [-1.390542, 0.004276, -1.186054], [-0.595521, 0.104654, -0.695563],
    [-0.001553, 0.100405, -0.158926], [-0.621551, 0.037092, 0.392556], [-0.846730, 0.042600, 0.662100],
    [-1.099403, 0.014207, 0.906924], [-1.479963, 0.041444, 1.271254], [0.659293, 0.107880, -0.690665],
    [1.390176, 0.284474, -1.154168], [1.393113, 0.142381, 1.460000],
];
const TMPL_TELEF_XBRACE_54_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [4, 5, 6], [7, 6, 5], [8, 9, 10], [11, 9, 8], [0, 3, 12], [4, 13, 12],
    [13, 8, 0], [3, 14, 15], [14, 16, 15], [17, 16, 18], [15, 16, 17], [13, 0, 12], [15, 12, 3], [19, 20, 18],
    [20, 17, 18], [19, 21, 20], [5, 4, 22], [23, 22, 4], [6, 7, 23], [22, 23, 7], [4, 12, 23], [24, 23, 12],
    [25, 14, 24], [3, 24, 14], [26, 16, 25], [14, 25, 16], [18, 16, 27], [26, 27, 16], [25, 15, 26], [17, 26, 15],
    [12, 15, 24], [25, 24, 15], [19, 18, 28], [27, 28, 18], [17, 20, 26], [27, 26, 20], [20, 21, 27], [28, 27, 21],
    [13, 23, 24], [6, 13, 4], [23, 13, 6], [13, 11, 8], [29, 11, 24], [24, 11, 13], [8, 29, 0], [29, 24, 0],
    [30, 29, 8], [8, 10, 30], [29, 30, 9], [29, 9, 11], [31, 24, 3], [3, 2, 31],
];

const TMPL_TELEF_XBRACE_53_VERTS: &[[f32; 3]] = &[
    [0.126117, -0.104060, -0.204555], [1.484366, -0.048060, 1.268232], [1.436085, -0.027328, 1.460000],
    [0.047625, -0.203516, 0.001113], [-0.628960, 0.013736, -0.615556], [-1.420357, -0.215628, -1.118695],
    [-0.600072, 0.023369, -0.900702], [-1.500000, 0.024525, -1.218992], [0.649426, -0.137246, -0.768531],
    [1.497180, 0.029038, -1.460000], [1.481541, 0.015446, -1.239418], [0.608574, 0.036336, -1.024121],
    [-0.122744, -0.189148, -0.189731], [-0.011703, -0.157660, -0.362269], [-0.582913, -0.192031, 0.515986],
    [-0.662799, -0.155968, 0.290740], [-0.816096, -0.242566, 0.876945], [-0.836497, -0.172315, 0.549600],
    [-1.185966, -0.219180, 1.158350], [-1.375813, -0.093317, 1.387230], [-1.084823, -0.233244, 0.836169],
    [-1.438189, -0.132108, 1.130581], [-1.417504, 0.018644, -0.942962], [-0.579423, 0.097107, -0.712084],
    [0.009147, 0.091854, -0.171334], [-0.605279, 0.029581, 0.384375], [-0.828412, 0.035480, 0.655984],
    [-1.078829, 0.007506, 0.902685], [-1.455881, 0.035382, 1.269807], [0.663996, 0.098213, -0.707148],
    [1.442455, 0.195886, -1.174203], [1.391192, 0.131469, 1.460000],
];
const TMPL_TELEF_XBRACE_53_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 2, 3], [4, 5, 6], [7, 6, 5], [8, 9, 10], [11, 9, 8], [0, 3, 12], [4, 13, 12],
    [13, 8, 0], [3, 14, 15], [14, 16, 15], [17, 16, 18], [15, 16, 17], [13, 0, 12], [15, 12, 3], [19, 20, 18],
    [20, 17, 18], [19, 21, 20], [5, 4, 22], [23, 22, 4], [6, 7, 23], [22, 23, 7], [4, 12, 23], [24, 23, 12],
    [25, 14, 24], [3, 24, 14], [26, 16, 25], [14, 25, 16], [18, 16, 27], [26, 27, 16], [25, 15, 26], [17, 26, 15],
    [12, 15, 24], [25, 24, 15], [19, 18, 28], [27, 28, 18], [17, 20, 26], [27, 26, 20], [20, 21, 27], [28, 27, 21],
    [13, 23, 24], [6, 13, 4], [23, 13, 6], [13, 11, 8], [29, 11, 24], [24, 11, 13], [8, 29, 0], [29, 24, 0],
    [30, 29, 8], [8, 10, 30], [29, 9, 11], [31, 24, 3], [3, 2, 31],
];

const TMPL_TELEF_BEAM_C0_VERTS: &[[f32; 3]] = &[
    [1.738811, 0.187673, 0.057625], [1.721484, -0.308510, 0.057625], [1.531104, -0.053466, -0.154094],
    [1.531104, -0.053466, 0.342392], [0.038722, -0.077105, -0.053762], [0.034094, -0.209632, -0.209784],
    [0.043350, 0.055424, -0.209784], [0.038722, -0.077105, -0.342392], [-1.531105, 0.053467, 0.342392],
    [-1.738811, -0.187673, 0.057625], [-1.721485, 0.308510, 0.057625], [-1.531105, 0.053467, -0.154095],
];
const TMPL_TELEF_BEAM_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [1, 4, 5], [1, 3, 4], [3, 6, 4], [3, 0, 6], [0, 7, 6], [0, 2, 7],
    [2, 5, 7], [2, 1, 5], [5, 8, 9], [5, 4, 8], [4, 10, 8], [4, 6, 10], [6, 11, 10], [6, 7, 11],
    [7, 9, 11], [7, 5, 9], [10, 11, 9], [10, 9, 8],
];

const TMPL_TELEF_BEAM_C1_VERTS: &[[f32; 3]] = &[
    [-1.720438, 0.189264, -0.139097], [-1.761949, -0.307263, -0.124919], [-1.469142, 0.082502, 0.198568],
    [-1.539091, -0.185015, -0.429634], [0.046518, 0.268203, -0.092977], [0.034391, 0.370939, -0.230391],
    [0.015720, 0.380050, 0.034011], [0.006813, 0.466686, -0.102621], [1.636370, 0.000987, 0.104443],
    [1.809696, 0.188618, -0.138791], [1.774742, 0.205674, 0.356170], [1.568073, 0.342410, 0.087855],
];
const TMPL_TELEF_BEAM_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 1, 0], [4, 3, 5], [1, 3, 4], [6, 1, 4], [2, 1, 6], [7, 2, 6], [0, 2, 7],
    [5, 0, 7], [3, 0, 5], [8, 5, 9], [4, 5, 8], [10, 4, 8], [6, 4, 10], [11, 6, 10], [7, 6, 11],
    [9, 7, 11], [5, 7, 9], [11, 10, 9], [9, 10, 8],
];

const TMPL_SNOWMAN_ARM1_VERTS: &[[f32; 3]] = &[
    [0.585272, -0.692563, -0.262396], [0.212907, -0.486311, -0.280635], [0.174843, -0.533825, -0.234061],
    [0.618928, -0.607757, -0.323817], [0.236684, -0.526569, -0.342014], [0.603447, -0.631617, -0.432898],
    [0.213324, -0.598936, -0.333378], [0.560218, -0.731180, -0.438896], [0.175103, -0.603423, -0.266659],
    [0.548991, -0.768830, -0.333519], [-0.286593, -0.423802, -0.226317], [-0.315100, -0.494364, -0.217159],
    [-0.336969, -0.382596, -0.267764], [-0.396601, -0.427684, -0.284214], [-0.383076, -0.496752, -0.252936],
    [-0.476914, -0.117787, -0.023014], [-0.584793, -0.104989, -0.016236], [-0.444400, -0.083022, -0.121703],
    [-0.532167, -0.048749, -0.175904], [-0.618928, -0.062332, -0.110717], [-0.241484, 0.211366, -0.123580],
    [-0.240225, 0.151977, -0.005491], [-0.343236, 0.196945, 0.063981], [-0.408166, 0.284129, -0.011175],
    [-0.345285, 0.293042, -0.127096], [-0.239906, 0.579760, 0.400716], [-0.332182, 0.652369, 0.397593],
    [-0.296498, 0.604459, 0.438896], [0.082961, 0.697938, 0.231311], [0.030165, 0.768830, 0.170200],
    [-0.001428, 0.764343, 0.228457], [0.169501, 0.471649, -0.068867], [0.168742, 0.507428, -0.140009],
    [0.106214, 0.556629, -0.142126],
];
const TMPL_SNOWMAN_ARM1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 2, 8], [9, 0, 2], [2, 10, 11], [2, 1, 10], [1, 12, 10], [1, 4, 12], [4, 13, 12], [4, 6, 13],
    [6, 14, 13], [6, 8, 14], [8, 11, 14], [8, 2, 11], [11, 15, 16], [11, 10, 15], [10, 17, 15], [10, 12, 17],
    [12, 18, 17], [12, 13, 18], [13, 19, 18], [13, 14, 19], [14, 16, 19], [14, 11, 16], [20, 17, 18], [20, 21, 17],
    [21, 15, 17], [21, 22, 15], [22, 16, 15], [22, 23, 16], [23, 19, 16], [23, 24, 19], [24, 18, 19], [24, 20, 18],
    [25, 26, 27], [22, 21, 25], [25, 27, 22], [23, 22, 27], [27, 26, 23], [21, 23, 26], [26, 25, 21], [28, 29, 30],
    [24, 23, 30], [30, 29, 24], [23, 21, 28], [28, 30, 23], [21, 24, 29], [29, 28, 21], [31, 32, 33], [21, 20, 32],
    [32, 31, 21], [20, 24, 33], [33, 32, 20], [24, 21, 31], [31, 33, 24],
];

const TMPL_SNOWMAN_ARM2_VERTS: &[[f32; 3]] = &[
    [0.379835, -0.096411, -0.346515], [0.457153, -0.300574, 0.045192], [0.485240, -0.344163, -0.009749],
    [0.332366, -0.022780, -0.253701], [0.384153, -0.319924, 0.056481], [0.209008, -0.055479, -0.234624],
    [0.367124, -0.375459, 0.008531], [0.180239, -0.149314, -0.315641], [0.429603, -0.390432, -0.032392],
    [0.285813, -0.174627, -0.384805], [0.408726, -0.605220, 0.486822], [0.421234, -0.676477, 0.508575],
    [0.347957, -0.604375, 0.440580], [0.322917, -0.675085, 0.433756], [0.368207, -0.719646, 0.475778],
    [-0.409795, -0.194602, 0.636067], [-0.455115, -0.335496, 0.736781], [-0.411911, -0.242351, 0.458979],
    [-0.458546, -0.412778, 0.450247], [-0.485240, -0.470317, 0.621939], [-0.056033, 0.656320, -0.362943],
    [-0.139616, 0.586800, -0.396974], [-0.123810, 0.638360, -0.352456], [0.050656, 0.719646, -0.616838],
    [0.027259, 0.643335, -0.682726], [-0.025794, 0.656047, -0.647976], [0.431977, 0.238336, -0.657810],
    [0.460570, 0.193974, -0.713728], [0.403935, 0.146872, -0.736781],
];
const TMPL_SNOWMAN_ARM2_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 2, 8], [9, 0, 2], [2, 10, 11], [2, 1, 10], [1, 12, 10], [1, 4, 12], [4, 13, 12], [4, 6, 13],
    [6, 14, 13], [6, 8, 14], [8, 11, 14], [8, 2, 11], [11, 15, 16], [11, 10, 15], [10, 17, 15], [10, 12, 17],
    [12, 18, 17], [12, 13, 18], [13, 19, 18], [13, 14, 19], [14, 16, 19], [14, 11, 16], [20, 21, 22], [5, 3, 20],
    [20, 22, 5], [7, 5, 22], [22, 21, 7], [3, 7, 21], [21, 20, 3], [23, 24, 25], [9, 7, 25], [25, 24, 9],
    [7, 3, 23], [23, 25, 7], [3, 9, 24], [24, 23, 3], [26, 27, 28], [3, 0, 27], [27, 26, 3], [0, 9, 28],
    [28, 27, 0], [9, 3, 26], [26, 28, 9],
];

const TMPL_SNOWMAN_SMILE_VERTS: &[[f32; 3]] = &[
    [0.204633, 0.106056, 0.264335], [0.637443, -0.236412, 0.355029], [0.697903, -0.231555, -0.006223],
    [0.308266, 0.038380, -0.268368], [-0.191652, 0.236412, -0.355029], [-0.697903, -0.127386, -0.073343],
];
const TMPL_SNOWMAN_SMILE_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 0, 3], [0, 4, 5],
];

const TMPL_SNOWMAN_BUTTON_VERTS: &[[f32; 3]] = &[
    [0.186018, -0.039327, -0.234711], [0.193022, -0.157172, 0.234713], [0.081831, -0.249175, -0.234713],
    [0.262955, 0.027852, 0.230242], [0.189205, 0.168403, 0.232276], [-0.019388, -0.244628, 0.229291],
    [-0.178291, -0.192833, 0.229223], [-0.163846, -0.171915, -0.234706], [-0.216226, 0.112211, 0.223974],
    [-0.033003, 0.249175, 0.228973], [-0.059539, 0.038111, -0.234707], [-0.262955, -0.075639, 0.224233],
];
const TMPL_SNOWMAN_BUTTON_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 0, 4], [5, 6, 7], [5, 2, 1], [8, 9, 10], [8, 7, 11], [9, 4, 0], [0, 10, 9],
    [7, 8, 10], [2, 5, 7], [5, 1, 6], [4, 9, 3], [8, 11, 9], [9, 11, 6], [6, 1, 3], [6, 11, 7],
    [3, 9, 6], [1, 0, 3],
];

const TMPL_SNOWMAN_HAT_VERTS: &[[f32; 3]] = &[
    [-0.274655, 0.216863, 0.169860], [0.005963, 0.000028, 0.426431], [0.022491, 0.161844, 0.383287],
    [-0.299244, 1.313298, 0.050210], [-0.834321, 1.078513, 0.035793], [0.120373, 0.262808, 0.152997],
    [0.553790, 0.000000, 0.600657], [0.223471, 0.220735, 0.298550], [0.290439, -0.000011, 0.128715],
    [1.169550, 0.566276, -0.074857], [1.253951, -0.000096, -0.112893], [-0.340634, 0.000034, 0.156280],
    [-1.162455, 0.551861, 0.017799], [-1.306896, 0.000091, -0.019375], [0.313992, 1.343804, 0.046735],
    [0.841709, 1.048331, -0.009590], [0.000756, 0.265388, 0.022117], [0.217298, -0.000016, -0.004503],
    [-0.268164, 0.229713, 0.011137], [-0.416167, 0.000030, 0.003027], [-0.275466, -0.216802, 0.169774],
    [0.021689, -0.161797, 0.383193], [-0.835254, -1.078391, 0.035821], [-0.300211, -1.313249, 0.050267],
    [0.119558, -0.262806, 0.152917], [0.222660, -0.220728, 0.298464], [1.168689, -0.566453, -0.074897],
    [-1.163312, -0.551692, 0.017756], [0.313021, -1.343843, 0.046798], [0.840781, -1.048452, -0.009566],
    [-0.000060, -0.265385, 0.022037], [-0.268977, -0.229675, 0.011052],
];
const TMPL_SNOWMAN_HAT_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [2, 6, 7], [8, 9, 5], [6, 2, 1], [5, 0, 2], [7, 8, 5], [8, 10, 9],
    [0, 4, 11], [11, 12, 13], [4, 0, 5], [14, 5, 15], [0, 11, 1], [5, 2, 7], [3, 14, 16], [15, 9, 17],
    [17, 16, 14], [12, 4, 18], [11, 4, 12], [14, 3, 5], [15, 5, 9], [13, 12, 18], [4, 3, 16], [14, 15, 17],
    [9, 10, 17], [16, 18, 4], [6, 8, 7], [18, 19, 13], [1, 20, 21], [22, 23, 24], [6, 21, 25], [26, 8, 24],
    [21, 6, 1], [20, 24, 21], [8, 25, 24], [10, 8, 26], [22, 20, 11], [27, 11, 13], [20, 22, 24], [24, 28, 29],
    [11, 20, 1], [21, 24, 25], [28, 23, 30], [26, 29, 17], [30, 17, 28], [22, 27, 31], [22, 11, 27], [23, 28, 24],
    [24, 29, 26], [27, 13, 31], [23, 22, 30], [29, 28, 17], [10, 26, 17], [31, 30, 22], [8, 6, 25], [19, 31, 13],
];

const TMPL_SNOWMAN_HAT_C1_VERTS: &[[f32; 3]] = &[
    [-0.331247, 0.217968, -0.010188], [-0.101791, -0.013335, 0.235723], [-0.090975, 0.144260, 0.151642],
    [-0.425067, 1.278394, -0.193870], [-0.925817, 1.040936, -0.182115], [0.052162, 0.253766, -0.056311],
    [0.401408, 0.000000, 0.544858], [0.124119, 0.212021, 0.121913], [0.246622, -0.013646, -0.012120],
    [1.130847, 0.623293, 0.029213], [1.266614, 0.047832, 0.018834], [-0.363605, 0.034232, 0.116249],
    [-1.168318, 0.606841, 0.174913], [-1.239492, 0.105450, 0.339097], [0.187641, 1.356625, -0.056863],
    [0.751305, 1.093441, 0.012250], [-0.032133, 0.261097, -0.136634], [0.204410, -0.015390, -0.172665],
    [-0.281542, 0.253271, -0.075655], [-0.399185, 0.043192, -0.002949], [-0.300848, -0.231791, -0.018470],
    [-0.067465, -0.188179, 0.155483], [-0.769568, -1.189216, -0.200757], [-0.229072, -1.420704, -0.154961],
    [0.090781, -0.286538, -0.048190], [0.156436, -0.241483, 0.127360], [1.214947, -0.540758, 0.045824],
    [-1.089854, -0.535608, 0.142239], [0.388204, -1.405264, -0.017054], [0.907629, -1.061262, 0.043248],
    [0.006538, -0.280852, -0.157763], [-0.249086, -0.220664, -0.092207],
];
const TMPL_SNOWMAN_HAT_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [3, 4, 5], [2, 6, 7], [8, 9, 5], [6, 2, 1], [5, 0, 2], [7, 8, 5], [8, 10, 9],
    [0, 4, 11], [11, 12, 13], [4, 0, 5], [14, 5, 15], [0, 11, 1], [5, 2, 7], [3, 14, 16], [15, 9, 17],
    [17, 16, 14], [12, 4, 18], [11, 4, 12], [14, 3, 5], [15, 5, 9], [13, 12, 18], [4, 3, 16], [14, 15, 17],
    [9, 10, 17], [16, 18, 4], [6, 8, 7], [18, 19, 13], [1, 20, 21], [22, 23, 24], [6, 21, 25], [26, 8, 24],
    [21, 6, 1], [20, 24, 21], [8, 25, 24], [10, 8, 26], [22, 20, 11], [27, 11, 13], [20, 22, 24], [24, 28, 29],
    [11, 20, 1], [21, 24, 25], [28, 23, 30], [26, 29, 17], [30, 17, 28], [22, 27, 31], [22, 11, 27], [23, 28, 24],
    [24, 29, 26], [27, 13, 31], [23, 22, 30], [29, 28, 17], [10, 26, 17], [31, 30, 22], [8, 6, 25], [19, 31, 13],
];

const TMPL_SNOWMAN_CARROT_C0_VERTS: &[[f32; 3]] = &[
    [-0.369432, -0.047819, -0.237313], [-0.078898, -0.047787, -0.179992], [-0.034424, -0.148232, -0.049232],
    [-0.330378, -0.183227, 0.026367], [0.062293, -0.056772, 0.180022], [-0.550000, 0.081056, 0.207564],
    [0.007556, 0.082818, -0.032647], [-0.440987, 0.149990, 0.003382], [0.436715, -0.018647, -0.075791],
    [0.435259, -0.060964, 0.004565], [0.465116, 0.016324, 0.106289], [0.458602, 0.050747, -0.029415],
    [0.550000, 0.012540, -0.005647],
];
const TMPL_SNOWMAN_CARROT_C0_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 3], [3, 2, 4], [6, 7, 5], [5, 4, 6], [1, 0, 6], [7, 6, 0],
    [8, 9, 2], [2, 1, 8], [9, 10, 4], [4, 2, 9], [10, 11, 6], [6, 4, 10], [11, 8, 1], [1, 6, 11],
    [9, 8, 12], [9, 12, 10], [12, 8, 11], [12, 11, 10],
];

const TMPL_SNOWMAN_CARROT_C1_VERTS: &[[f32; 3]] = &[
    [-0.282549, 0.084395, -0.215008], [0.004054, 0.011502, -0.135135], [0.044219, -0.182966, -0.097277],
    [-0.262539, -0.227886, -0.097350], [0.095557, -0.234654, 0.159951], [-0.550000, -0.020415, 0.206120],
    [0.051488, 0.053401, 0.083707], [-0.418947, 0.163906, 0.106238], [0.449749, 0.029784, -0.076924],
    [0.442431, -0.064772, -0.043393], [0.446719, -0.045966, 0.095064], [0.455244, 0.074512, 0.011268],
    [0.550000, 0.006441, 0.013985],
];
const TMPL_SNOWMAN_CARROT_C1_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 3], [3, 2, 4], [6, 7, 4], [5, 4, 7], [1, 0, 6], [7, 6, 0],
    [8, 9, 2], [2, 1, 8], [9, 10, 4], [4, 2, 9], [10, 11, 6], [6, 4, 10], [11, 8, 1], [1, 6, 11],
    [9, 8, 12], [9, 12, 10], [12, 8, 11], [12, 11, 10],
];

const TMPL_SNOWMAN_FUNNEL_VERTS: &[[f32; 3]] = &[
    [-0.839555, 0.895068, 0.022716], [-0.607044, 0.288830, 0.333609], [-0.597887, 0.420197, -0.069706],
    [-0.833682, 0.754627, 0.516057], [-0.834330, 0.369137, 0.832026], [-0.621911, -0.162307, 0.345529],
    [-0.849661, -0.130358, 0.848916], [-0.857427, -0.584254, 0.606361], [-0.624574, -0.407317, 0.075415],
    [-0.849988, -0.851874, 0.194638], [-0.619069, -0.343297, -0.254957], [-0.847871, -0.843831, -0.302379],
    [-0.846265, -0.551063, -0.712360], [-0.601330, 0.073089, -0.383152], [-0.828488, -0.079562, -0.861070],
    [-0.818038, 0.397874, -0.748162], [-0.831677, 0.755039, -0.443482], [-0.284233, 0.197982, 0.061716],
    [-0.292203, 0.053312, 0.157898], [-0.297794, -0.116969, 0.062211], [-0.296379, -0.131551, -0.074060],
    [-0.291097, -0.045116, -0.165817], [-0.283241, 0.144315, -0.114091], [0.856480, 0.128413, 0.082276],
    [0.857427, 0.134909, -0.071112], [0.855421, -0.013816, 0.140082], [0.855486, -0.125485, 0.034718],
    [0.855980, -0.122100, -0.045213], [0.857153, -0.001922, -0.140751],
];
const TMPL_SNOWMAN_FUNNEL_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [4, 5, 1], [4, 6, 5], [6, 7, 5], [7, 8, 5], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [12, 13, 10], [12, 14, 13], [14, 15, 13], [15, 2, 13], [15, 16, 2],
    [16, 0, 2], [2, 1, 17], [1, 18, 17], [1, 5, 18], [5, 19, 18], [5, 8, 19], [19, 8, 20], [8, 10, 20],
    [10, 21, 20], [10, 13, 21], [13, 22, 21], [13, 2, 22], [2, 17, 22], [17, 23, 24], [17, 18, 23], [18, 25, 23],
    [18, 19, 25], [19, 26, 25], [19, 20, 26], [20, 27, 26], [20, 21, 27], [21, 28, 27], [21, 22, 28], [22, 24, 28],
    [22, 17, 24],
];

const TMPL_SNOWMAN_STOCK_VERTS: &[[f32; 3]] = &[
    [-0.803388, -0.127297, 0.410278], [0.412760, -0.112194, 0.179773], [0.409463, 0.050764, 0.173051],
    [-0.806686, 0.035662, 0.403556], [2.146605, -0.079833, 0.113680], [2.143306, 0.083126, 0.106960],
    [-0.841556, -0.075641, -0.316738], [-0.841320, 0.105724, -0.325094], [-0.074805, 0.117722, -0.410278],
    [2.119842, 0.070796, -0.180438], [2.123140, -0.092163, -0.173717], [0.389482, -0.124427, -0.105352],
    [-0.819448, -0.054004, 0.041883], [-0.820730, 0.020445, 0.041549], [-0.076253, 0.021798, -0.129074],
    [-0.060072, 0.032760, -0.033075], [0.386024, 0.038448, -0.114035], [-0.091025, -0.134500, -0.113803],
    [-0.836666, -0.156381, -0.095775], [-0.090568, -0.063889, -0.400273], [-0.080936, -0.051863, -0.113474],
    [-2.063642, -0.133484, 0.198479], [-2.065601, 0.156381, 0.185646], [-2.146605, 0.134699, -0.300222],
    [-2.144645, -0.155166, -0.287389], [-0.818861, 0.121096, 0.036520], [-0.058204, 0.133410, -0.038100],
    [-0.838330, -0.074135, -0.099167],
];
const TMPL_SNOWMAN_STOCK_TRIS: &[[u16; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [6, 7, 8], [9, 10, 11], [10, 9, 5], [12, 0, 3],
    [3, 13, 12], [14, 15, 16], [15, 13, 3], [2, 5, 9], [9, 16, 2], [5, 4, 10], [4, 1, 11], [11, 10, 4],
    [0, 17, 1], [0, 18, 17], [8, 19, 6], [2, 15, 3], [20, 14, 16], [21, 22, 23], [23, 24, 21], [25, 26, 8],
    [8, 7, 25], [20, 27, 6], [6, 19, 20], [8, 14, 19], [20, 19, 14], [7, 6, 24], [24, 23, 7], [21, 13, 22],
    [13, 21, 12], [22, 7, 23], [7, 22, 25], [24, 27, 21], [27, 24, 6], [17, 18, 20], [0, 12, 18], [27, 20, 18],
    [13, 15, 26], [26, 25, 13], [22, 13, 25], [11, 16, 9], [16, 11, 20], [15, 2, 16], [14, 8, 26], [15, 14, 26],
    [12, 21, 27], [27, 18, 12], [11, 17, 20], [17, 11, 1],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_vert(p: [f32; 3]) -> Vertex {
        Vertex {
            position: p,
            color: [0.92, 0.88, 0.84, 1.0],
            uv0: [0.75, 0.55],
            uv1: [0.75, 0.55],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }
    }

    fn expand_template(
        verts: &[[f32; 3]],
        tris: &[[u16; 3]],
        xform: impl Fn(Vec3) -> Vec3,
        swap_12: bool,
    ) -> Vec<Vertex> {
        let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };
        let mut out = Vec::with_capacity(tris.len() * 3);
        for tri in tris {
            for &c in &order {
                let p = xform(Vec3::from(verts[tri[c] as usize]));
                out.push(mk_vert(p.into()));
            }
        }
        out
    }

    fn audit_verts_mesh(label: &str, verts: &[Vertex]) -> (f64, usize) {
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: invalid vert count");
        let mut ctr = [0.0f64; 3];
        for v in verts {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "{label}: non-finite pos");
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{label}: bad normal");
            ctr[0] += p.x as f64;
            ctr[1] += p.y as f64;
            ctr[2] += p.z as f64;
        }
        let inv = 1.0 / (verts.len() as f64);
        ctr[0] *= inv;
        ctr[1] *= inv;
        ctr[2] *= inv;

        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;
        for tri in verts.chunks_exact(3) {
            let p0 = [
                tri[0].position[0] as f64 - ctr[0],
                tri[0].position[1] as f64 - ctr[1],
                tri[0].position[2] as f64 - ctr[2],
            ];
            let p1 = [
                tri[1].position[0] as f64 - ctr[0],
                tri[1].position[1] as f64 - ctr[1],
                tri[1].position[2] as f64 - ctr[2],
            ];
            let p2 = [
                tri[2].position[0] as f64 - ctr[0],
                tri[2].position[1] as f64 - ctr[1],
                tri[2].position[2] as f64 - ctr[2],
            ];
            vol6 += p0[0] * (p1[1] * p2[2] - p1[2] * p2[1])
                + p0[1] * (p1[2] * p2[0] - p1[0] * p2[2])
                + p0[2] * (p1[0] * p2[1] - p1[1] * p2[0]);
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "{label}: degenerate tri");
            let avg_n =
                Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
            if gn.dot(avg_n) <= 0.0 {
                flipped += 1;
            }
        }
        (vol6, flipped)
    }

    #[test]
    fn texture_matchers_are_exact_and_never_touch_mirror_reflections() {
        assert!(is_raz_oven_texture("maraisbego/raz_oven.gf"));
        assert!(is_raz_oven_texture("MARAISBEGO\\RAZ_OVEN.TGA"));
        assert!(!is_raz_oven_texture("maraisbego/raz_chair.gf"));

        assert!(is_raz_weapons_texture("maraisbego/raz_weapons.gf"));
        assert!(is_raz_weapons_texture("textures/maraisbego/raz_weapons.tga"));
        assert!(!is_raz_weapons_texture("charact/razoff_gun.gf"));

        assert!(is_mar_miror_texture("maraisbego/mar_miror.gf"));
        assert!(is_mar_miror_texture("MARAISBEGO\\MAR_MIROR.TGA"));
        // CRITICAL: Bégoniax's painted cottage/pitchfork reflection planes MUST NEVER match!
        assert!(!is_mar_miror_texture("maraisbego/mar_mirora.gf"));
        assert!(!is_mar_miror_texture("maraisbego/mar_mirorb.gf"));
        assert!(!is_mar_miror_texture("maraisbego/mar_mirora.tga"));
        assert!(!is_mar_miror_texture("maraisbego/mar_mirorb.tga"));

        assert!(is_mar_book2_texture("maraisbego/mar_book2.gf"));
        assert!(!is_mar_book2_texture("maraisbego/mar_book.gf"));

        assert!(is_mar_boxgag_texture("maraisbego/mar_boxgag.gf"));
        assert!(is_mar_dirigible_texture("maraisbego/mar_dirigible.gf"));

        assert!(is_mo_telef1_texture("mountain/mo_telef1.gf"));
        assert!(!is_mo_telef1_texture("mountain/mo_telef2.gf"));

        assert!(is_snowman_texture("mountain/snowman.gf"));
        assert!(!is_snowman_texture("mountain/mo_snoway1.gf"));
    }

    #[test]
    fn all_36_baked_objs_are_watertight_and_in_budget() {
        let kit = parsed_meshes();
        let specs: [(KitMesh, &str, usize, usize); 36] = [
            (KitMesh::RazOvenFireplace, "w5c1_raz_oven_fireplace", 700, 2800),
            (KitMesh::RazOvenCabinet, "w5c1_raz_oven_cabinet", 550, 2600),
            (KitMesh::RazOvenBookcase, "w5c1_raz_oven_bookcase", 380, 1600),
            (KitMesh::RazOvenBackbox, "w5c1_raz_oven_backbox", 60, 520),
            (KitMesh::RazOvenShelf, "w5c1_raz_oven_shelf", 40, 360),
            (KitMesh::RazOvenDoorframe, "w5c1_raz_oven_doorframe", 80, 620),
            (KitMesh::RazOvenKnob, "w5c1_raz_oven_knob", 60, 360),
            (KitMesh::RazWeapons, "w5c1_raz_weapons", 900, 3200),
            (KitMesh::MarMiror, "w5c1_mar_miror", 900, 3000),
            (KitMesh::BookLeanCrimson, "w5c1_book_lean_crimson", 36, 80),
            (KitMesh::BookLeanOlive, "w5c1_book_lean_olive", 36, 80),
            (KitMesh::BookLeanPlum, "w5c1_book_lean_plum", 36, 80),
            (KitMesh::BookOrnateGold, "w5c1_book_ornate_gold", 80, 320),
            (KitMesh::BoxgagCrate, "w5c1_boxgag_crate", 240, 960),
            (KitMesh::BoxgagVatbox, "w5c1_boxgag_vatbox", 120, 520),
            (KitMesh::BoxgagPost, "w5c1_boxgag_post", 90, 480),
            (KitMesh::DirigLantern, "w5c1_dirig_lantern", 240, 1150),
            (KitMesh::DirigCap, "w5c1_dirig_cap", 100, 520),
            (KitMesh::DirigStand, "w5c1_dirig_stand", 140, 720),
            (KitMesh::DirigLid, "w5c1_dirig_lid", 60, 420),
            (KitMesh::DirigSpout, "w5c1_dirig_spout", 60, 420),
            (KitMesh::DirigPlumVat, "w5c1_dirig_plum_vat", 120, 620),
            (KitMesh::TelefGondola, "w5c1_telef_gondola", 900, 3200),
            (KitMesh::TelefTrolley, "w5c1_telef_trolley", 240, 1100),
            (KitMesh::TelefDrum, "w5c1_telef_drum", 280, 1250),
            (KitMesh::TelefXBrace, "w5c1_telef_xbrace", 240, 1050),
            (KitMesh::TelefBeam, "w5c1_telef_beam", 140, 640),
            (KitMesh::TelefAwning, "w5c1_telef_awning", 160, 820),
            (KitMesh::SnowmanButton, "w5c1_snowman_button", 100, 420),
            (KitMesh::SnowmanHat, "w5c1_snowman_hat", 280, 1150),
            (KitMesh::SnowmanArm1, "w5c1_snowman_arm1", 180, 780),
            (KitMesh::SnowmanArm2, "w5c1_snowman_arm2", 180, 780),
            (KitMesh::SnowmanCarrot, "w5c1_snowman_carrot", 90, 380),
            (KitMesh::SnowmanSmile, "w5c1_snowman_smile", 120, 520),
            (KitMesh::SnowmanFunnel, "w5c1_snowman_funnel", 180, 760),
            (KitMesh::SnowmanStock, "w5c1_snowman_stock", 120, 680),
        ];

        for (kind, name, lo_t, hi_t) in specs {
            let mesh = kit.get(kind);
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
    fn all_four_pbr_atlases_are_valid_with_strict_emissive_hygiene() {
        prewarm();
        let atlases = baked_atlases();
        let specs = [
            ("w5c1_razoff_hearth", &atlases.hearth_albedo_mips[0], &atlases.hearth_pbr_mips[0], true),
            (
                "w5c1_mirror_grimoires",
                &atlases.mirror_albedo_mips[0],
                &atlases.mirror_pbr_mips[0],
                false,
            ),
            ("w5c1_bog_outpost", &atlases.bog_albedo_mips[0], &atlases.bog_pbr_mips[0], true),
            (
                "w5c1_alpine_summit",
                &atlases.alpine_albedo_mips[0],
                &atlases.alpine_pbr_mips[0],
                false,
            ),
        ];

        let total_px = (ATLAS_SIZE * ATLAS_SIZE) as usize;
        for (label, alb, pbr, allows_localized_emissive) in specs {
            assert_eq!(alb.len(), total_px * 4);
            assert_eq!(pbr.len(), total_px * 4);

            let mut max_a = 0u8;
            let mut emis_px = 0usize;
            for px in alb.chunks_exact(4) {
                if px[3] > 0 {
                    emis_px += 1;
                    max_a = max_a.max(px[3]);
                }
            }
            if allows_localized_emissive {
                assert!(max_a >= 60, "{label}: expected localized emissive > 60, got {max_a}");
                assert!(
                    emis_px * 100 < total_px * 15,
                    "{label}: emissive leaked onto too many pixels ({emis_px}/{total_px})"
                );
            } else {
                assert_eq!(max_a, 0, "{label}: non-emissive atlas must have albedo.a == 0");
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
            assert!(nx_hi - nx_lo >= 70, "{label}: flat normal X {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 70, "{label}: flat normal Y {ny_lo}..{ny_hi}");
            assert!(m_lo <= 15 && m_hi >= 200, "{label}: flat metallic {m_lo}..{m_hi}");
            assert!(r_lo <= 95 && r_hi >= 170, "{label}: flat roughness {r_lo}..{r_hi}");
        }
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_flip_for_all_48_templates() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 0.87, -0.21, 0.14);
        let scale = Vec3::new(1.18, 0.91, 1.12);
        let mirror = Vec3::new(-1.07, 0.94, 1.05);
        let trans = Vec3::new(-24.5, 39.2, 14.8);

        for tmpl in KitTemplate::ALL {
            let fam = tmpl.family();
            let (tv, tt) = tmpl.data();

            // 1. Direct non-uniform scale + rotation + translation
            let dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let direct = fit_affine_with_order(tv, tt, &dst, false, None)
                .unwrap_or_else(|| panic!("{tmpl:?}: direct fit failed"));
            assert!(direct.norm_rms < 1e-4, "{tmpl:?} direct rms={}", direct.norm_rms);

            let (mt, fit) = match_template(fam, &dst)
                .unwrap_or_else(|| panic!("{tmpl:?}: match_template failed"));
            assert_eq!(mt.mesh(), tmpl.mesh(), "{tmpl:?} matched wrong mesh {:?}", mt);
            assert!(fit.norm_rms < 1e-4, "{tmpl:?} rms={}", fit.norm_rms);
            let mut out = Vec::new();
            append_transformed_mesh(&mut out, mt.mesh(), &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("xform", &out);
            assert!(vol6 > 0.0 && flipped == 0, "{tmpl:?} vol6={vol6} flipped={flipped}");

            // 2. Mirrored (det < 0) with both direct and [0, 2, 1] corner swap
            for swap_12 in [false, true] {
                let dst_m = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mt_m, fit_m) = match_template(fam, &dst_m)
                    .unwrap_or_else(|| panic!("{tmpl:?} mir swap={swap_12} fit failed"));
                assert_eq!(mt_m.mesh(), tmpl.mesh(), "{tmpl:?} mir wrong mesh");
                assert!(fit_m.det < 0.0, "{tmpl:?} mir det={}", fit_m.det);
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
    fn live_campaign_levels_all_seven_upgrade_cleanly_and_idempotently() {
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

        let is_w5c1_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| is_w5c1_albedo_path(&t.path))
            })
        };
        let is_target_orig_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers.first().and_then(|l| scene.textures.get(l.texture)).is_some_and(|t| {
                    is_raz_oven_texture(&t.path)
                        || is_raz_weapons_texture(&t.path)
                        || is_mar_miror_texture(&t.path)
                        || is_mar_book2_texture(&t.path)
                        || is_mar_boxgag_texture(&t.path)
                        || is_mar_dirigible_texture(&t.path)
                        || is_mo_telef1_texture(&t.path)
                        || is_snowman_texture(&t.path)
                })
            })
        };
        let reset_w5c1_upgrades = |scene: &mut LevelSceneData| -> usize {
            let mut already = 0usize;
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_w5c1_mat(scene, d.material) {
                    already += 1;
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_w5c1_mat(scene, mi)) {
                    already += 1;
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                if is_target_orig_mat(scene, d.material) && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
            already
        };

        let run_level = |level_name: &str, min_draws: usize| -> (LevelSceneData, WorldPropsWave5Stats) {
            let lvl = r3_data::level::Level::load(&dir, level_name)
                .unwrap_or_else(|e| panic!("load {level_name}: {e}"));
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl)
                .unwrap_or_else(|e| panic!("geo {level_name}: {e}"));
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let first = upgrade_world_props_wave5_with_stats(&mut scene);
            let st = if first.draws_upgraded == 0 {
                // Already ran inside `LevelSceneData::build`: verify, reset, and re-measure!
                let prev = reset_w5c1_upgrades(&mut scene);
                assert!(
                    prev >= min_draws,
                    "{level_name}: expected >= {min_draws} auto-upgraded draws, found {prev}"
                );
                upgrade_world_props_wave5_with_stats(&mut scene)
            } else {
                first
            };
            // Whole-scene idempotency: second call MUST be an exact 0-op!
            let draws_before = scene.draws.len();
            let idem = upgrade_world_props_wave5_with_stats(&mut scene);
            assert_eq!(idem.draws_upgraded, 0, "{level_name}: idempotency draws_upgraded");
            assert_eq!(scene.draws.len(), draws_before, "{level_name}: idempotency draw count");
            eprintln!("[TEST {level_name}] {st:?}");
            (scene, st)
        };

        // 1. Swamp_50: Razoff's Mansion fireplaces, cabinets, bookcases, 2 weapon racks & 246 books
        {
            let (_, st) = run_level("swamp_50", 12);
            assert_eq!(st.raz_oven_fireplaces, 2);
            assert_eq!(st.raz_oven_cabinets, 4);
            assert_eq!(st.raz_oven_bookcases, 12);
            assert_eq!(st.raz_oven_backboxes, 12);
            assert_eq!(st.raz_oven_shelves, 24);
            assert_eq!(st.raz_oven_doorframes, 4);
            assert_eq!(st.raz_oven_knobs, 4);
            assert_eq!(st.raz_weapons, 2);
            assert!(st.books_lean >= 230, "swamp_50 books_lean={}", st.books_lean);
            assert_eq!(st.books_ornate, 8);
            assert!(st.hybrid_draws >= 2);
            assert!(st.unmatched_ccs_preserved >= 8);
        }

        // 2. Swamp_60: Bégoniax's cheval mirror (mar_mirora/mar_mirorb untouched!) & 166 grimoires
        {
            let (scene, st) = run_level("swamp_60", 6);
            assert_eq!(st.mar_mirors, 1);
            assert!(st.books_lean >= 140, "swamp_60 books_lean={}", st.books_lean);
            assert_eq!(st.books_ornate, 21);
            assert!(st.hybrid_draws >= 3);
            assert!(st.unmatched_ccs_preserved >= 6);
            // CRITICAL: Verify mar_mirora.gf & mar_mirorb.gf reflections were NEVER touched!
            let mut refl_draws = 0usize;
            for d in &scene.draws {
                let is_refl = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers.first().and_then(|l| scene.textures.get(l.texture)).is_some_and(|t| {
                        let p = t.path.to_ascii_lowercase().replace('\\', "/");
                        p.contains("mar_mirora") || p.contains("mar_mirorb")
                    })
                });
                if is_refl {
                    refl_draws += 1;
                    assert!(
                        d.modern_material.is_none_or(|mi| !is_w5c1_mat(&scene, mi)),
                        "swamp_60 mar_mirora/mar_mirorb reflection must remain untouched!"
                    );
                }
            }
            assert!(refl_draws >= 1, "swamp_60 should contain mar_mirora/mar_mirorb reflections");
        }

        // 3 & 4. Swamp_81 & swamp_83: Bog crates, bamboo lanterns, plum-juice vats & preserved pennants
        for bog_lvl in ["swamp_81", "swamp_83"] {
            let (_, st) = run_level(bog_lvl, 17);
            assert_eq!(st.boxgag_crates, 5, "{bog_lvl} crates");
            assert_eq!(st.boxgag_vatboxes, 6, "{bog_lvl} vatboxes");
            assert_eq!(st.boxgag_posts, 2, "{bog_lvl} posts");
            assert_eq!(st.dirig_lanterns, 8, "{bog_lvl} lanterns");
            assert_eq!(st.dirig_caps, 8, "{bog_lvl} caps");
            assert_eq!(st.dirig_stands, 6, "{bog_lvl} stands");
            assert_eq!(st.dirig_lids, 6, "{bog_lvl} lids");
            assert_eq!(st.dirig_spouts, 6, "{bog_lvl} spouts");
            assert_eq!(st.dirig_plum_vats, 12, "{bog_lvl} plum vats");
            assert!(st.hybrid_draws >= 3, "{bog_lvl} hybrid draws");
            assert!(st.unmatched_ccs_preserved >= 40, "{bog_lvl} preserved pennants/ropes");
        }

        // 5. raz_map: Razoff's arena fireplaces, bookcases & 186 grimoires
        {
            let (_, st) = run_level("raz_map", 6);
            assert_eq!(st.raz_oven_fireplaces, 2);
            assert_eq!(st.raz_oven_cabinets, 2);
            assert_eq!(st.raz_oven_bookcases, 10);
            assert_eq!(st.raz_oven_backboxes, 10);
            assert_eq!(st.raz_oven_shelves, 20);
            assert_eq!(st.raz_oven_doorframes, 2);
            assert_eq!(st.raz_oven_knobs, 2);
            assert!(st.books_lean >= 175, "raz_map books_lean={}", st.books_lean);
            assert_eq!(st.books_ornate, 6);
        }

        // 6. mount_4x: Alpine ski-lift gondolas, trolleys, awnings, drums, X-braces & beams
        {
            let (_, st) = run_level("mount_4x", 9);
            assert_eq!(st.telef_gondolas, 4);
            assert_eq!(st.telef_trolleys, 4);
            assert_eq!(st.telef_awnings, 3);
            assert_eq!(st.telef_drums, 6);
            assert_eq!(st.telef_xbraces, 21);
            assert_eq!(st.telef_beams, 8);
            assert!(st.hybrid_draws >= 2);
            assert!(st.unmatched_ccs_preserved >= 15);
        }

        // 7. mount_50: Alpine Hoodlum snowmen hats, buttons, twig arms, smiles, carrots & blunderbusses
        {
            let (_, st) = run_level("mount_50", 20);
            assert_eq!(st.snowman_buttons, 32);
            assert_eq!(st.snowman_hats, 6);
            assert_eq!(st.snowman_arms, 15);
            assert_eq!(st.snowman_carrots, 5);
            assert_eq!(st.snowman_smiles, 6);
            assert_eq!(st.snowman_funnels, 3);
            assert_eq!(st.snowman_stocks, 2);
            assert!(st.hybrid_draws >= 7);
            assert!(st.unmatched_ccs_preserved >= 14);
        }
    }
}
