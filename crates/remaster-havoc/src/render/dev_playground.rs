//! BeamNG-style Developer Model Showcase Playground (`__dev_playground`).
//!
//! Synthesizes a clean studio measurement grid floor (`1 m` / `0.5 m` / `10 cm`
//! BeamNG-style tile with safety-orange crosshairs and scale markings) plus a
//! vertical `0.5 m .. 4.0 m` height-ruler backdrop wall, then lines up the
//! game's upgraded models and most frequently reused props & characters in a
//! clean sequential inspection row.
//!
//! Every model passes through the exact same `CharacterSceneData::build_with_rework`
//! and static `MeshReworkIndex` pipelines used in normal levels, so toggling
//! **Updated Models** (`M`) or **Classic 2003** (`F1`) switches every upgraded
//! model live in front of the camera.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::character::Characters;
use r3_data::level::geometry::{StaticGeometry, Wrap};
use r3_data::level::memory::Ptr;
use r3_data::level::{Level, TextureInfo};

use super::camera::FlyCamera;
use super::characters::CharacterSceneData;
use super::environment::{Environment, Fog};
use super::level::{DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureLookup, TextureSlot, Vertex};
use super::lighting::Lighting;
use super::lights::LevelLights;
use super::texture::TextureData;
use crate::modern::ModernMaterials;
use crate::rework_mesh::MeshReworkIndex;

/// Virtual level identifier handled by `viewer::load` for the Dev Test Map.
pub const DEV_PLAYGROUND_LEVEL: &str = "__dev_playground";

/// Horizontal distance between consecutive model pedestals (in meters).
const BAY_SPACING: f32 = 3.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowcaseCategory {
    Upgraded,
    Props,
    Characters,
}

impl ShowcaseCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Upgraded => "Upgraded",
            Self::Props => "Recurring Props",
            Self::Characters => "Characters & Enemies",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeStatus {
    BuiltIn,
    CustomObj,
    Original2003,
}

impl UpgradeStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::BuiltIn => "UPGRADED (Built-in)",
            Self::CustomObj => "CUSTOM (.obj Override)",
            Self::Original2003 => "ORIGINAL 2003 (Pending)",
        }
    }
}

/// Metadata describing one pedestal bay in the Dev Model Showcase Playground.
#[derive(Debug, Clone)]
pub struct DevShowcaseItem {
    pub bay: usize,
    pub title: String,
    pub subtitle: String,
    pub category: ShowcaseCategory,
    pub donor_level: String,
    pub internal_name: String,
    pub usage_note: String,
    pub content_hash: u32,
    pub status: UpgradeStatus,
    pub orig_tris: usize,
    pub modern_tris: usize,
    /// Center of the pedestal floor pad `(bay_x, 0.0, 0.0)`.
    pub pad_center: Vec3,
    /// Visual center of the model for camera focus & screen-space labels.
    pub focus: Vec3,
    /// World bounding box size `(width_x, depth_y, height_z)` in meters.
    pub size: Vec3,
    /// Top height of the model in meters (for floating nameplate positioning).
    pub top_z: f32,
    /// Recommended camera eye offset to frame this bay cleanly.
    pub inspect_eye: Vec3,
    /// Index into `LevelScene::characters` (if dynamic character/prop) for live turntable spin.
    pub runtime_index: Option<usize>,
    /// Pivot point around which turntable spin rotates.
    pub pivot: Vec3,
    /// Base world transform before turntable yaw is applied.
    pub base_transform: Mat4,
}

struct CharSpec {
    title: &'static str,
    subtitle: &'static str,
    category: ShowcaseCategory,
    donor: &'static str,
    model: &'static str,
    state: Option<u16>,
    frame: f32,
    /// Optional list of object slots to keep visible (hides all other channels, e.g. cutscene rocket).
    keep_objects: Option<&'static [u16]>,
    /// If `Some(z)`, hovers bottom of model at `z` meters; if `None`, grounds on `z = 0.015`.
    hover_z: Option<f32>,
    /// Extra Z rotation in degrees so the model faces `-Y` cleanly toward the viewer.
    yaw_deg: f32,
    usage_note: &'static str,
}

struct StaticSpec {
    title: &'static str,
    subtitle: &'static str,
    category: ShowcaseCategory,
    donor: &'static str,
    tex_substr: &'static str,
    hover_z: Option<f32>,
    usage_note: &'static str,
}

enum ShowcaseEntry {
    Char(CharSpec),
    Static(StaticSpec),
}

fn showcase_catalog() -> Vec<ShowcaseEntry> {
    use ShowcaseCategory::*;
    use ShowcaseEntry::*;
    vec![
        // =====================================================================
        // 1. ALREADY UPGRADED MODELS (Right in front of spawn for immediate review!)
        // =====================================================================
        Char(CharSpec {
            title: "Shock Rocket (Flying)",
            subtitle: "Remodeled Sculta + Baked 1024 PBR/Normal Atlas",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_Poing",
            state: Some(2),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 28.0,
            usage_note: "All 61 levels · Player guided missile",
        }),
        Char(CharSpec {
            title: "Shock Rocket (Cutscene Closed)",
            subtitle: "6-Piece Articulated Clamshell Assembly (Frame 60)",
            category: Upgraded,
            donor: "wood_10",
            model: "YLT_RaymanModel",
            state: Some(152),
            frame: 60.0,
            keep_objects: Some(&[133, 134, 135, 136, 137, 138]),
            hover_z: Some(0.95),
            yaw_deg: 24.0,
            usage_note: "First-pickup transformation cutscene",
        }),
        Char(CharSpec {
            title: "Shock Rocket (Cutscene Open)",
            subtitle: "Open Clamshells & Hydraulic Piston Core (Frame 10)",
            category: Upgraded,
            donor: "wood_10",
            model: "YLT_RaymanModel",
            state: Some(152),
            frame: 10.0,
            keep_objects: Some(&[133, 134, 135, 136, 137, 138]),
            hover_z: Some(0.85),
            yaw_deg: 18.0,
            usage_note: "First-pickup transformation cutscene",
        }),
        Char(CharSpec {
            title: "Powerup Can — Red",
            subtitle: "Heavy Metal Fist · Conserve Tin + Stamped Lid",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "32 levels · 198 instances",
        }),
        Char(CharSpec {
            title: "Powerup Can — Blue",
            subtitle: "LockJaw · Conserve Tin + Stamped Lid",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(7),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "32 levels · 198 instances",
        }),
        Char(CharSpec {
            title: "Powerup Can — Yellow",
            subtitle: "Throttle Copter · Conserve Tin + Stamped Lid",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(8),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "32 levels · 198 instances",
        }),
        Char(CharSpec {
            title: "Powerup Can — Orange",
            subtitle: "Shock Rocket · Conserve Tin + Stamped Lid",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(5),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "32 levels · 198 instances",
        }),
        Char(CharSpec {
            title: "Powerup Can — Green",
            subtitle: "Vortex · Conserve Tin + Stamped Lid",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(9),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "32 levels · 198 instances",
        }),
        Char(CharSpec {
            title: "Powerup Can — Open Lid",
            subtitle: "Rear-Hinged Lid Flipped Open + Glowing Interior",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_mPowerz",
            state: Some(21),
            frame: 10.0,
            keep_objects: Some(&[4]),
            hover_z: None,
            yaw_deg: 32.0,
            usage_note: "32 levels · Active open state",
        }),
        Char(CharSpec {
            title: "Yellow Gem",
            subtitle: "Solar Radiant Marquise Cut + Crystal Refraction",
            category: Upgraded,
            donor: "wood_10",
            model: "NIK_mPickup",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "45 levels · 778+ instances",
        }),
        Char(CharSpec {
            title: "Red Gem",
            subtitle: "Royal Cushion Brilliant Ruby + Crystal Refraction",
            category: Upgraded,
            donor: "wood_10",
            model: "NIK_mPickup",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "45 levels · 778+ instances",
        }),
        Char(CharSpec {
            title: "Green Gem",
            subtitle: "Emerald / Sapphire Step-Cut + Crystal Refraction",
            category: Upgraded,
            donor: "wood_10",
            model: "NIK_mPickup",
            state: Some(3),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "45 levels · 778+ instances",
        }),

        // =====================================================================
        // 2. HIGH-FREQUENCY RECURRING PROPS & COLLECTIBLES (Sequential Upgrade Queue!)
        // =====================================================================
        Char(CharSpec {
            title: "Breakable Wooden Crate",
            subtitle: "Hoodlum Supply Crate (CagBoxes)",
            category: Props,
            donor: "intro_15",
            model: "Mic_mCrateToBreak",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 18.0,
            usage_note: "20 levels · 159 instances",
        }),
        Static(StaticSpec {
            title: "Factory Shipping Crate",
            subtitle: "Roundflask Crate · Hand-Hewn Timber + 44 Flasks + MaterialCraft PBR",
            category: Props,
            donor: "fact_40",
            tex_substr: "factory/box",
            hover_z: None,
            usage_note: "2 levels · 25+ instances",
        }),
        Char(CharSpec {
            title: "Plum Barrel",
            subtitle: "Classic Hoodlum Plum Dispenser Barrel",
            category: Props,
            donor: "wood_11",
            model: "Mic_mBarrel",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "9 levels · 9 dispensers",
        }),
        Char(CharSpec {
            title: "Teensie Cage",
            subtitle: "Wooden Hoodlum Teensie Prison Cage",
            category: Props,
            donor: "wood_11",
            model: "ODA_mTeenWoodCage",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "10 levels · 29 cages",
        }),
        Char(CharSpec {
            title: "Black Lum",
            subtitle: "Flying Hoodlum Black Lum (Darklums)",
            category: Props,
            donor: "intro_15",
            model: "ODA_mDarkLum",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 0.0,
            usage_note: "32 levels · Every combat encounter",
        }),
        Char(CharSpec {
            title: "Hoodlum Balloon",
            subtitle: "End-of-Fight / Target Hoodlum Balloon",
            category: Props,
            donor: "intro_15",
            model: "YAM_mBallonEnd",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.60),
            yaw_deg: 0.0,
            usage_note: "25 levels · 53+ instances",
        }),
        Char(CharSpec {
            title: "Matuvu (Chameleon)",
            subtitle: "Hidden Score-Bonus Lizard",
            category: Props,
            donor: "intro_15",
            model: "NIK_mChameleon",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "25 levels · 40 instances",
        }),
        Char(CharSpec {
            title: "Tribelle",
            subtitle: "Sneak-Up Sleeping Butterfly Creature",
            category: Props,
            donor: "intro_20",
            model: "NIK_mTribelle",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "10 levels · 13 instances",
        }),
        Char(CharSpec {
            title: "Bouncy Mushroom",
            subtitle: "Springy Forest Trampoline Cap",
            category: Props,
            donor: "intro_15",
            model: "Mic_mMushtrap",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "4 levels · 7 instances",
        }),
        Static(StaticSpec {
            title: "Factory Oil Lamp",
            subtitle: "Hoodlum Headquarters Hanging Industrial Lamp",
            category: Props,
            donor: "fact_22",
            tex_substr: "factory/fac_oillamp",
            hover_z: Some(0.90),
            usage_note: "22 instances in Hoodlum HQ",
        }),
        Static(StaticSpec {
            title: "Switchball",
            subtitle: "Interactive Target / Puzzle Switch Sphere",
            category: Props,
            donor: "menu_20",
            tex_substr: "objets/switchball",
            hover_z: Some(0.95),
            usage_note: "3 levels · 5 instances",
        }),
        Static(StaticSpec {
            title: "Wooden Stake / Post",
            subtitle: "Carved Forest Totem / Fence Stake",
            category: Props,
            donor: "wood_10",
            tex_substr: "charact/pieu2",
            hover_z: None,
            usage_note: "3 levels · Outdoor boundary prop",
        }),

        // =====================================================================
        // 3. CORE HEROES & RECURRING ENEMIES
        // =====================================================================
        Char(CharSpec {
            title: "Rayman",
            subtitle: "Hero Reference Scale (~1.4 m)",
            category: Characters,
            donor: "wood_10",
            model: "YLT_RaymanModel",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "All 61 levels · Scale benchmark",
        }),
        Char(CharSpec {
            title: "Globox",
            subtitle: "Sidekick Companion Character",
            category: Characters,
            donor: "wood_11",
            model: "Mic_mGlobox",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "20 levels · Main companion",
        }),
        Char(CharSpec {
            title: "Teensie",
            subtitle: "Freed Teensie Character",
            category: Characters,
            donor: "knaar_10",
            model: "SET_mTeensy",
            state: Some(2),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "18 levels across wood & temple cages",
        }),
        Char(CharSpec {
            title: "Hoodmonger",
            subtitle: "Standard Blunderbuss Foot Soldier",
            category: Characters,
            donor: "wood_11",
            model: "YAM_M_CagouSnipeBase",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "23 levels · 156 instances",
        }),
        Char(CharSpec {
            title: "Slapdash (Hoodblaster)",
            subtitle: "Melee Charging Hoodlum",
            category: Characters,
            donor: "intro_15",
            model: "ODA_mBaffeSimple",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "16 levels · 68 instances",
        }),
        Char(CharSpec {
            title: "Hoodboom (Artilleur)",
            subtitle: "Plum-Juice Grenadier Hoodlum",
            category: Characters,
            donor: "wood_19",
            model: "LAU_mCagArtilleur",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "9 levels · 16 instances",
        }),
        Char(CharSpec {
            title: "Hoodstyler (Stic)",
            subtitle: "Stilt-Walking Heavy Rifleman",
            category: Characters,
            donor: "moor_00",
            model: "NIN_m_NewStic",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "8 levels · 25 instances",
        }),
        Char(CharSpec {
            title: "Hoodsorcerer",
            subtitle: "Shield-Casting Hoodlum Mage",
            category: Characters,
            donor: "moor_30",
            model: "MAT_mCagouSorcier",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "8 levels · 13 instances",
        }),
        Char(CharSpec {
            title: "Knaaren Warrior",
            subtitle: "Desert of the Knaaren Guard",
            category: Characters,
            donor: "knaar_10",
            model: "EbK_Knaaren_Simple",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "5 levels · 23 instances",
        }),
        Char(CharSpec {
            title: "Hoodlum Dirigible",
            subtitle: "Enemy Airship Transport",
            category: Characters,
            donor: "wood_11",
            model: "YAM_mDirigible2",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.80),
            yaw_deg: 22.0,
            usage_note: "5 levels · 8 instances",
        }),
    ]
}

// =============================================================================
// Procedural BeamNG-Style Dev Measurement Textures (Floor, Height Wall, Pads)
// =============================================================================

/// Compact 5×7 pixel bitmap glyph table for baking ultra-crisp measurement labels
/// (`0-9`, `.`, `m`, `c`, `#`, `M`) directly into the BeamNG floor & height-wall textures.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        'm' | 'M' => [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10101, 0b10001],
        'c' | 'C' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10000, 0b01110],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        _ => [0; 7],
    }
}

fn stamp_text(buf: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, scale: usize, text: &str, rgb: [u8; 3]) {
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5usize {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + ry * scale + sy;
                            if px < w && py < h {
                                let i = (py * w + px) * 4;
                                buf[i] = rgb[0];
                                buf[i + 1] = rgb[1];
                                buf[i + 2] = rgb[2];
                                buf[i + 3] = 255;
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

#[inline]
fn hash_px(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 * (1.0 / 65535.0)
}

/// Generates a crisp 1024×1024 BeamNG.drive-inspired dev measurement grid floor texture
/// representing an exact `2.0 m × 2.0 m` world tile:
/// - Alternating `1.0 m × 1.0 m` studio-concrete checkerboard tiles
/// - Crisp `1.0 m` dark charcoal major lines, `0.5 m` medium lines, `10 cm` sub-grid ticks
/// - Safety-orange (`#F28522`) L-corner crosshairs at every `1.0 m` junction
/// - Baked `"1m"` and `"10cm"` scale legend stamps
fn bake_beamng_floor_texture() -> Image {
    const S: usize = 1024;
    let mut rgba = vec![255u8; S * S * 4];
    let half = S / 2; // 1.0 m = 512 px

    for y in 0..S {
        let m_y = y % half;
        let dist_1m_y = m_y.min(half - m_y);
        let dist_50cm_y = (m_y as isize - (half as isize / 2)).unsigned_abs();
        let cm10_y = ((m_y * 10 + half / 2) / half) * half / 10;
        let dist_10cm_y = m_y.abs_diff(cm10_y);

        for x in 0..S {
            let m_x = x % half;
            let dist_1m_x = m_x.min(half - m_x);
            let dist_50cm_x = (m_x as isize - (half as isize / 2)).unsigned_abs();
            let cm10_x = ((m_x * 10 + half / 2) / half) * half / 10;
            let dist_10cm_x = m_x.abs_diff(cm10_x);

            // Subtle 1 m × 1 m studio concrete checkerboard
            let checker = ((x / half) ^ (y / half)) & 1;
            let grain = (hash_px(x as u32, y as u32) - 0.5) * 6.0;
            let mut r = if checker == 0 { 206.0 } else { 190.0 } + grain;
            let mut g = if checker == 0 { 211.0 } else { 196.0 } + grain;
            let mut b = if checker == 0 { 219.0 } else { 205.0 } + grain;

            // 10 cm micro-grid
            if dist_10cm_x <= 1 || dist_10cm_y <= 1 {
                r -= 16.0;
                g -= 16.0;
                b -= 15.0;
            }
            // 0.5 m sub-grid (medium slate)
            if dist_50cm_x <= 2 || dist_50cm_y <= 2 {
                r = 122.0;
                g = 130.0;
                b = 144.0;
            }
            // 1.0 m major grid (crisp BeamNG dark charcoal)
            if dist_1m_x <= 4 || dist_1m_y <= 4 {
                r = 58.0;
                g = 65.0;
                b = 78.0;
            }
            // Safety-orange crosshair ticks at every 1.0 m corner intersection
            let near_corner = (dist_1m_x <= 4 && dist_1m_y <= 34) || (dist_1m_y <= 4 && dist_1m_x <= 34);
            if near_corner {
                r = 242.0;
                g = 134.0;
                b = 34.0;
            }
            // Subtle center 0.5 m orange dot
            if dist_50cm_x <= 4 && dist_50cm_y <= 4 {
                r = 235.0;
                g = 132.0;
                b = 40.0;
            }

            let idx = (y * S + x) * 4;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }

    // Bake bold readable measurement legend stamps inside each 1 m cell
    for cy in 0..2usize {
        for cx in 0..2usize {
            let ox = cx * half;
            let oy = cy * half;
            stamp_text(&mut rgba, S, S, ox + 18, oy + 18, 5, "1M", [62, 70, 84]);
            stamp_text(&mut rgba, S, S, ox + half / 2 + 12, oy + half / 2 + 12, 3, "0.5M", [105, 114, 128]);
            stamp_text(&mut rgba, S, S, ox + 18, oy + half - 46, 3, "10CM", [118, 126, 140]);
        }
    }

    Image { width: S as u32, height: S as u32, rgba }
}

/// Generates a crisp 1024×1024 BeamNG-style vertical Height Measurement Wall texture
/// spanning `4.0 m` wide × `4.0 m` tall (`v = 0` at `z = 4.0 m`, `v = 1` at `z = 0.0 m`):
/// - Dark neutral technical studio slate backdrop so light, metallic, and glowing models pop cleanly
/// - Horizontal gauge lines every `0.25 m`, `0.5 m` white-grey lines, and bright safety-orange
///   `1.0 m`, `2.0 m`, `3.0 m` major elevation bars with baked `0.5M..3.5M` numeric labels!
fn bake_height_wall_texture() -> Image {
    const S: usize = 1024;
    let mut rgba = vec![255u8; S * S * 4];
    let px_per_m = S / 4; // 256 px = 1.0 m

    for y in 0..S {
        // Height in pixels from bottom (z = 0 is y = S-1, z = 4.0m is y = 0)
        let h_px = (S - 1) - y;
        let band_half = h_px / (px_per_m / 2); // 0.5m bands
        let mod_1m = h_px % px_per_m;
        let dist_1m = mod_1m.min(px_per_m - mod_1m);
        let dist_50cm = (mod_1m as isize - (px_per_m as isize / 2)).unsigned_abs();
        let mod_25cm = h_px % (px_per_m / 4);
        let dist_25cm = mod_25cm.min((px_per_m / 4) - mod_25cm);

        for x in 0..S {
            let mod_x = x % px_per_m;
            let dist_x_1m = mod_x.min(px_per_m - mod_x);
            let grain = (hash_px(x as u32, y as u32) - 0.5) * 4.0;
            let base = if band_half & 1 == 0 { 52.0 } else { 60.0 };
            let mut r = base + grain;
            let mut g = base + 5.0 + grain;
            let mut b = base + 14.0 + grain;

            // Vertical 1 m pitch stripes
            if dist_x_1m <= 2 {
                r += 18.0;
                g += 20.0;
                b += 24.0;
            }
            // Horizontal 25 cm tick lines
            if dist_25cm <= 1 {
                r += 16.0;
                g += 18.0;
                b += 22.0;
            }
            // Horizontal 0.5 m lines
            if dist_50cm <= 2 {
                r = 126.0;
                g = 136.0;
                b = 152.0;
            }
            // Horizontal 1.0 m major safety-orange ruler lines
            if h_px > 12 && dist_1m <= 3 {
                r = 240.0;
                g = 140.0;
                b = 42.0;
            }
            // Baseboard safety-orange hazard stripe right at z = 0..0.12m
            if h_px < 26 {
                let diag = ((x + h_px) / 24) & 1;
                if diag == 0 {
                    r = 235.0;
                    g = 138.0;
                    b = 34.0;
                } else {
                    r = 42.0;
                    g = 46.0;
                    b = 54.0;
                }
            }

            let idx = (y * S + x) * 4;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }

    // Stamp crisp height numbers at 0.5m, 1.0m, 1.5m, 2.0m, 2.5m, 3.0m, 3.5m across two columns
    let labels = [
        (0.5f32, "0.5M", [195u8, 204, 218]),
        (1.0, "1.0M", [255, 178, 72]),
        (1.5, "1.5M", [195, 204, 218]),
        (2.0, "2.0M", [255, 178, 72]),
        (2.5, "2.5M", [195, 204, 218]),
        (3.0, "3.0M", [255, 178, 72]),
        (3.5, "3.5M", [195, 204, 218]),
    ];
    for &(meters, txt, col) in &labels {
        let y_line = S - (meters * px_per_m as f32).round() as usize;
        let y_txt = y_line.saturating_sub(36);
        for &x_off in &[18usize, S / 2 + 18] {
            stamp_text(&mut rgba, S, S, x_off, y_txt, 4, txt, col);
        }
    }

    Image { width: S as u32, height: S as u32, rgba }
}

/// Generates a 512×512 square inspection pedestal pad texture with concentric
/// `0.5 m` / `1.0 m` diameter rings, a crisp border, and a colored front status strip.
fn bake_pedestal_pad_texture(accent: [u8; 3]) -> Image {
    const S: usize = 512;
    let mut rgba = vec![255u8; S * S * 4];
    let half = S as f32 * 0.5;
    for y in 0..S {
        for x in 0..S {
            let fx = (x as f32 + 0.5 - half) / half; // -1..+1
            let fy = (y as f32 + 0.5 - half) / half; // -1..+1 (+1 = front toward walkway)
            let r = fx.hypot(fy);
            let grain = (hash_px(x as u32, y as u32) - 0.5) * 4.0;
            let mut col = [64.0 + grain, 70.0 + grain, 82.0 + grain];

            // Subtle crosshairs & concentric 0.5 m / 1.0 m measurement circles
            if (r - 0.36).abs() < 0.012 || (r - 0.72).abs() < 0.014 {
                col = [118.0, 128.0, 144.0];
            }
            if fx.abs() < 0.008 || fy.abs() < 0.008 {
                col = [96.0, 104.0, 118.0];
            }
            // Crisp dark border + glowing accent front status bar
            let edge = fx.abs().max(fy.abs());
            if edge > 0.93 {
                col = [36.0, 40.0, 48.0];
            }
            if fy > 0.84 && fy < 0.94 && fx.abs() < 0.86 {
                col = [accent[0] as f32, accent[1] as f32, accent[2] as f32];
            }

            let idx = (y * S + x) * 4;
            rgba[idx] = col[0].clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = col[1].clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = col[2].clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    Image { width: S as u32, height: S as u32, rgba }
}

fn push_quad(
    out: &mut LevelSceneData,
    material: usize,
    corners: [(Vec3, [f32; 2]); 4],
    normal: Vec3,
    color: [f32; 4],
) {
    let start = out.vertices.len() as u32;
    let n: [f32; 3] = normal.into();
    let v = |i: usize| Vertex {
        position: corners[i].0.into(),
        color,
        uv0: corners[i].1,
        uv1: corners[i].1,
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: n,
    };
    for &i in &[0, 1, 2, 0, 2, 3] {
        out.vertices.push(v(i));
    }
    let end = out.vertices.len() as u32;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for (p, _) in corners {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    out.draws.push(DrawData {
        vertices: start..end,
        modern_vertices: None,
        modern_material: None,
        node: 0,
        sector: None,
        material,
        center: ((lo + hi) * 0.5).into(),
        lo: lo.into(),
        hi: hi.into(),
        plane: None,
        initially_hidden: false,
        double_sided: false,
        is_flame: false,
        is_cauldron_legacy: false,
        modern_only: false,
        reflection_only: false,
        no_reflection: true,
        diamond_material: None,
    });
    out.triangles += 2;
    out.modern_triangles += 2;
}

fn register_dev_material(out: &mut LevelSceneData, path: &str, image: Image, repeat_uv: bool, receives_shadow: bool) -> usize {
    let data = TextureData::from_images(vec![image]).expect("dev playground procedural texture");
    let tex_slot = out.textures.len();
    out.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data,
        transparent: false,
        light: false,
    });
    let wrap = Wrap { repeat_u: repeat_uv, repeat_v: repeat_uv, mirror_u: false, mirror_v: false };
    let mat_slot = out.materials.len();
    out.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        modern: None,
        receives_shadow,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the complete BeamNG-style Developer Model Showcase Playground from the
/// user's installed Rayman 3 data, reusing the exact production rework pipelines.
pub fn build_dev_playground(
    dir: &Path,
    modern: &ModernMaterials,
    mesh_rework: &MeshReworkIndex,
    resolve: &mut dyn FnMut(&str) -> TextureLookup,
) -> Result<(LevelSceneData, FlyCamera), String> {
    let mut out = LevelSceneData::new_dev_playground(DEV_PLAYGROUND_LEVEL);

    // Neutral studio daylight sky & gentle horizon mist
    out.environment = Environment::studio(Fog {
        color: [0.76, 0.82, 0.89],
        background: [0.64, 0.75, 0.88],
        near: 115.0,
        far: 290.0,
        blend_near: 0.0,
        blend_far: 0.65,
    });
    out.lights = LevelLights::default();

    // Register BeamNG studio materials
    let floor_mat = register_dev_material(&mut out, "procedural/dev_beamng_floor.gf", bake_beamng_floor_texture(), true, true);
    let wall_mat = register_dev_material(&mut out, "procedural/dev_height_wall.gf", bake_height_wall_texture(), true, false);
    let pad_upgraded_mat = register_dev_material(&mut out, "procedural/dev_pad_upgraded.gf", bake_pedestal_pad_texture([64, 224, 146]), false, true);
    let pad_custom_mat = register_dev_material(&mut out, "procedural/dev_pad_custom.gf", bake_pedestal_pad_texture([82, 212, 255]), false, true);
    let pad_pending_mat = register_dev_material(&mut out, "procedural/dev_pad_pending.gf", bake_pedestal_pad_texture([242, 142, 42]), false, true);

    let catalog = showcase_catalog();

    // Group catalog requirements by donor level so each donor `.lvl` is opened ONCE!
    let mut donor_order: Vec<&'static str> = Vec::new();
    let mut donor_char_models: HashMap<&'static str, HashSet<&'static str>> = HashMap::new();
    let mut donor_needs_static: HashSet<&'static str> = HashSet::new();
    for entry in &catalog {
        let donor = match entry {
            ShowcaseEntry::Char(c) => {
                donor_char_models.entry(c.donor).or_default().insert(c.model);
                c.donor
            }
            ShowcaseEntry::Static(s) => {
                donor_needs_static.insert(s.donor);
                s.donor
            }
        };
        if !donor_order.contains(&donor) {
            donor_order.push(donor);
        }
    }

    // Load each donor level once: merge filtered characters into `out.characters` and
    // cache static geometry / levels for any static prop entries.
    let mut merged_models: HashMap<(&'static str, String), usize> = HashMap::new();
    let mut donor_levels: HashMap<&'static str, (Level, Option<StaticGeometry>)> = HashMap::new();

    for (donor_idx, &donor_name) in donor_order.iter().enumerate() {
        let Ok(level) = Level::load(dir, donor_name) else {
            log::warn!("dev playground: donor level {donor_name} unavailable, skipping");
            continue;
        };
        if let Some(wanted_models) = donor_char_models.get(donor_name) {
            if let Ok(mut chars) = Characters::read(&level) {
                // Keep ONE representative CharacterModel per requested model name in this donor.
                let mut picked_names: Vec<String> = Vec::new();
                let mut kept_chars = Vec::new();
                let mut kept_mesh_ptrs: HashSet<Ptr> = HashSet::new();
                for ch in chars.characters {
                    let Some(mname) = level
                        .scene
                        .nodes
                        .get(ch.node)
                        .and_then(|n| n.character.as_ref())
                        .and_then(|ci| ci.model.as_deref())
                    else {
                        continue;
                    };
                    let matched = wanted_models.iter().find(|w| w.eq_ignore_ascii_case(mname));
                    let Some(&canon) = matched else { continue };
                    let key_name = canon.to_ascii_lowercase();
                    if picked_names.contains(&key_name) {
                        continue;
                    }
                    for entry in ch.objects.iter().flatten() {
                        kept_mesh_ptrs.insert(entry.mesh);
                    }
                    for tbl in ch.object_tables.values() {
                        for entry in tbl.objects.iter().flatten() {
                            kept_mesh_ptrs.insert(entry.mesh);
                        }
                    }
                    picked_names.push(key_name);
                    kept_chars.push(ch);
                }
                if !kept_chars.is_empty() {
                    chars.characters = kept_chars;
                    chars.meshes.retain(|ptr, _| kept_mesh_ptrs.contains(ptr));
                    let donor_scene = CharacterSceneData::build_with_rework(&level, chars, &mut out, modern, mesh_rework, resolve);
                    let new_indices = out.characters.merge_donor((donor_idx + 1) as u32, donor_scene);
                    for (mname, idx) in picked_names.into_iter().zip(new_indices) {
                        merged_models.insert((donor_name, mname), idx);
                    }
                }
            }
        }
        if donor_needs_static.contains(donor_name) {
            let geo = StaticGeometry::read(&level).ok();
            donor_levels.insert(donor_name, (level, geo));
        }
    }

    out.characters.set_lighting(Lighting::studio());

    // Place every showcase item along the straight X-axis inspection line (`y = 0`),
    // automatically widening bay spacing for oversized models (e.g. Hoodlum Dirigible) so
    // nothing ever crowds or overlaps a neighbor's pedestal!
    let mut bay_idx = 0usize;
    let mut cursor_x = 0.0f32;
    let mut prev_half_x = 1.6f32;
    let mut pad_placements: Vec<(f32, f32, UpgradeStatus)> = Vec::new();

    for entry in &catalog {
        match entry {
            ShowcaseEntry::Char(spec) => {
                let Some(&model_idx) = merged_models.get(&(spec.donor, spec.model.to_ascii_lowercase())) else {
                    continue;
                };
                let hidden = spec.keep_objects.and_then(|keep| {
                    let st = spec.state?;
                    let set = out.characters.hidden_channels_except_objects(model_idx, st, spec.frame, keep);
                    (!set.is_empty()).then(|| Arc::new(set))
                });
                let rot_z = Mat4::from_rotation_z(spec.yaw_deg.to_radians());
                let probe_rt = out.characters.runtime_for_model(model_idx, spec.state, spec.frame, rot_z, hidden.clone());
                let (bounds_mod, tris_mod) = out.characters.measure_pose(&[probe_rt.clone()], Vec3::new(0.0, -5.0, 1.5), true, true);
                let (bounds_orig, tris_orig) = out.characters.measure_pose(&[probe_rt.clone()], Vec3::new(0.0, -5.0, 1.5), false, false);
                let Some((lo, hi)) = bounds_mod.or(bounds_orig) else {
                    continue;
                };
                let size = (hi - lo).max(Vec3::splat(0.15));
                let half_x = (size.x * 0.5 + 0.65).max(1.6);
                let bay_x = if bay_idx == 0 {
                    0.0
                } else {
                    cursor_x + (prev_half_x + half_x + 0.6).max(BAY_SPACING)
                };
                cursor_x = bay_x;
                prev_half_x = half_x;

                let cx = (lo.x + hi.x) * 0.5;
                let cy = (lo.y + hi.y) * 0.5;
                let target_bottom_z = spec.hover_z.unwrap_or(0.015);
                let offset = Vec3::new(bay_x - cx, -cy, target_bottom_z - lo.z);
                let base_transform = Mat4::from_translation(offset) * rot_z;

                let (has_builtin, has_external, content_hash) = out.characters.inspect_runtime_upgrade(&probe_rt);
                let status = if has_external {
                    UpgradeStatus::CustomObj
                } else if has_builtin {
                    UpgradeStatus::BuiltIn
                } else {
                    UpgradeStatus::Original2003
                };

                let placed_rt = out.characters.runtime_for_model(model_idx, spec.state, spec.frame, base_transform, hidden);
                let rt_index = out.dev_showcase_runtimes.len();
                out.dev_showcase_runtimes.push(placed_rt);

                let top_z = target_bottom_z + size.z;
                let focus = Vec3::new(bay_x, 0.0, target_bottom_z + size.z * 0.5);
                let dist = (size.x.max(size.y).max(size.z) * 1.95).clamp(2.35, 11.5);
                let inspect_eye = Vec3::new(bay_x - dist * 0.22, -dist, (focus.z + dist * 0.24).clamp(1.15, 6.2));

                out.dev_showcase.push(DevShowcaseItem {
                    bay: bay_idx + 1,
                    title: spec.title.to_owned(),
                    subtitle: spec.subtitle.to_owned(),
                    category: spec.category,
                    donor_level: spec.donor.to_owned(),
                    internal_name: spec.model.to_owned(),
                    usage_note: spec.usage_note.to_owned(),
                    content_hash,
                    status,
                    orig_tris: tris_orig,
                    modern_tris: tris_mod,
                    pad_center: Vec3::new(bay_x, 0.0, 0.0),
                    focus,
                    size,
                    top_z,
                    inspect_eye,
                    runtime_index: Some(rt_index),
                    pivot: Vec3::new(bay_x, 0.0, focus.z),
                    base_transform,
                });
                pad_placements.push((bay_x, half_x.min(3.2).max(1.45), status));
                bay_idx += 1;
            }
            ShowcaseEntry::Static(spec) => {
                let Some((level, Some(geo))) = donor_levels.get(spec.donor) else { continue };
                // Pick the most compact standalone prop mesh matching `tex_substr` (avoiding giant merged room walls!)
                let mut best_static: Option<((usize, u32, u32), Ptr, &r3_data::level::geometry::Mesh, String, Vec3, Vec3)> = None;
                for (&ptr, m) in &geo.meshes {
                    if m.look_at != 0 || m.vertices.is_empty() || m.parts.is_empty() {
                        continue;
                    }
                    let tris: usize = m.parts.iter().map(|p| p.triangles.len()).sum();
                    if tris < 8 || tris > 400 {
                        continue;
                    }
                    let tex = m
                        .parts
                        .first()
                        .and_then(|p| p.material)
                        .and_then(|mp| geo.materials.get(&mp))
                        .and_then(|mat| mat.layers.first())
                        .and_then(|l| TextureInfo::read(&level.memory, l.texture).ok())
                        .map(|ti| ti.name.to_ascii_lowercase().replace('\\', "/"))
                        .unwrap_or_default();
                    if !tex.contains(spec.tex_substr) {
                        continue;
                    }
                    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
                    let mut ref_verts = 0usize;
                    for p in &m.parts {
                        for tri in &p.triangles {
                            for &vi in tri {
                                if let Some(&raw) = m.vertices.get(vi as usize) {
                                    let v = Vec3::from(raw);
                                    lo = lo.min(v);
                                    hi = hi.max(v);
                                    ref_verts += 1;
                                }
                            }
                        }
                    }
                    if ref_verts == 0 {
                        continue;
                    }
                    let sz = hi - lo;
                    let max_dim = sz.x.max(sz.y).max(sz.z);
                    if max_dim > 5.2 || max_dim < 0.2 {
                        continue;
                    }
                    // Deterministically prefer compact human-scale standalone props (breaks HashMap ties cleanly)
                    let score = (tris, (max_dim * 100.0) as u32, ptr.offset);
                    if best_static.as_ref().is_none_or(|b| score < b.0) {
                        best_static = Some((score, ptr, m, tex, lo, hi));
                    }
                }
                let Some((_, _ptr, mesh, tex_name, lo, hi)) = best_static else { continue };
                let hash = crate::rework_mesh::mesh_content_hash(level, mesh, &geo.materials);
                let rw_static = mesh_rework.load(hash).and_then(|r| r.ok());
                let raw_size = (hi - lo).max(Vec3::splat(0.15));
                let half_x = (raw_size.x * 0.5 + 0.65).max(1.6);
                let bay_x = if bay_idx == 0 {
                    0.0
                } else {
                    cursor_x + (prev_half_x + half_x + 0.6).max(BAY_SPACING)
                };
                cursor_x = bay_x;
                prev_half_x = half_x;

                let cx = (lo.x + hi.x) * 0.5;
                let cy = (lo.y + hi.y) * 0.5;
                let target_bottom_z = spec.hover_z.unwrap_or(0.015);
                let offset = Vec3::new(bay_x - cx, -cy, target_bottom_z - lo.z);
                let xform = Mat4::from_translation(offset);
                let nmat = Mat3::IDENTITY;

                let mut orig_tris = 0usize;
                let mut modern_tris = 0usize;
                let mut has_custom = false;
                let mut has_builtin = false;

                for (part_idx, part) in mesh.parts.iter().enumerate() {
                    let material = part.material.and_then(|p| geo.materials.get(&p));
                    let mat_slot = out.add_material(level, material, Some(mesh), modern, resolve);
                    let layers: Vec<_> = material.map(|m| m.layers.iter().take(2).collect()).unwrap_or_default();

                    let start = out.vertices.len() as u32;
                    let mut p_lo = Vec3::splat(f32::INFINITY);
                    let mut p_hi = Vec3::splat(f32::NEG_INFINITY);
                    for (t, tri) in part.triangles.iter().enumerate() {
                        let p0 = xform.transform_point3(Vec3::from(mesh.vertices[tri[0] as usize]));
                        let p1 = xform.transform_point3(Vec3::from(mesh.vertices[tri[1] as usize]));
                        let p2 = xform.transform_point3(Vec3::from(mesh.vertices[tri[2] as usize]));
                        let face_n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Z);
                        for (c, &vi) in tri.iter().enumerate() {
                            let wp = xform.transform_point3(Vec3::from(mesh.vertices[vi as usize]));
                            let vn = mesh
                                .normals
                                .get(vi as usize)
                                .map(|&n| (nmat * Vec3::from(n)).normalize_or(face_n))
                                .unwrap_or(face_n);
                            let mut uvs = [[0.0; 2]; 2];
                            for (k, layer) in layers.iter().enumerate() {
                                if !part.uv_maps.is_empty() {
                                    let map = &part.uv_maps[layer.uv_map as usize % part.uv_maps.len()];
                                    let [u, v] = part.uvs[map[t][c] as usize];
                                    uvs[k] = [u, 1.0 - v];
                                }
                            }
                            // Neutral studio lit vertex color (`0.88` base + subtle directional shade)
                            let shade = (0.58 + 0.42 * vn.dot(Vec3::new(-0.32, -0.56, 0.76).normalize()).max(0.0)).clamp(0.42, 1.0);
                            p_lo = p_lo.min(wp);
                            p_hi = p_hi.max(wp);
                            out.vertices.push(Vertex {
                                position: wp.into(),
                                color: [shade, shade, shade, 1.0],
                                uv0: uvs[0],
                                uv1: uvs[1],
                                weights: [1.0; 2],
                                wind: [0.0; 4],
                                normal: vn.into(),
                            });
                        }
                    }
                    let end = out.vertices.len() as u32;
                    let part_orig_tris = (end - start) as usize / 3;
                    orig_tris += part_orig_tris;

                    let mut mod_range = None;
                    let mut mod_mat = None;
                    if let Some(rw) = rw_static.as_ref() {
                        if let Some(rw_part) = rw.parts.iter().find(|p| p.part_index == part_idx) {
                            let m_start = out.vertices.len() as u32;
                            for &(vi, uv0) in &rw_part.corners {
                                let Some(&lp) = rw.vertices.get(vi as usize) else { continue };
                                let wp = xform.transform_point3(lp);
                                let vn = rw.normals.get(vi as usize).copied().unwrap_or(Vec3::Z).normalize_or(Vec3::Z);
                                let shade = (0.58 + 0.42 * vn.dot(Vec3::new(-0.32, -0.56, 0.76).normalize()).max(0.0)).clamp(0.42, 1.0);
                                out.vertices.push(Vertex {
                                    position: wp.into(),
                                    color: [shade, shade, shade, 1.0],
                                    uv0,
                                    uv1: uv0,
                                    weights: [1.0; 2],
                                    wind: [0.0; 4],
                                    normal: vn.into(),
                                });
                            }
                            let m_end = out.vertices.len() as u32;
                            if m_end > m_start {
                                mod_range = Some(m_start..m_end);
                                modern_tris += (m_end - m_start) as usize / 3;
                                has_custom = true;
                            }
                        }
                    }
                    if mod_range.is_none() && super::factory_crate::is_standalone_factory_crate(mesh, &tex_name) {
                        let (r, mat) = super::factory_crate::append_factory_crate_modern_geometry(
                            &mut out,
                            mesh,
                            xform,
                            [0.96, 0.96, 0.96, 1.0],
                        );
                        modern_tris += (r.end - r.start) as usize / 3;
                        mod_range = Some(r);
                        mod_mat = Some(mat);
                        has_builtin = true;
                    }
                    if mod_range.is_none() {
                        modern_tris += part_orig_tris;
                    }
                    if end > start {
                        out.draws.push(DrawData {
                            vertices: start..end,
                            modern_vertices: mod_range,
                            modern_material: mod_mat,
                            node: 0,
                            sector: None,
                            material: mat_slot,
                            center: ((p_lo + p_hi) * 0.5).into(),
                            lo: p_lo.into(),
                            hi: p_hi.into(),
                            plane: None,
                            initially_hidden: false,
                            double_sided: false,
                            is_flame: false,
                            is_cauldron_legacy: false,
                            modern_only: false,
                            reflection_only: false,
                            no_reflection: false,
                            diamond_material: None,
                        });
                        out.triangles += part_orig_tris;
                        out.modern_triangles += modern_tris;
                    }
                }

                let status = if has_custom {
                    UpgradeStatus::CustomObj
                } else if has_builtin {
                    UpgradeStatus::BuiltIn
                } else {
                    UpgradeStatus::Original2003
                };
                let top_z = target_bottom_z + raw_size.z;
                let focus = Vec3::new(bay_x, 0.0, target_bottom_z + raw_size.z * 0.5);
                let dist = (raw_size.x.max(raw_size.y).max(raw_size.z) * 1.95).clamp(2.5, 8.6);
                let inspect_eye = Vec3::new(bay_x - dist * 0.22, -dist, (focus.z + dist * 0.24).clamp(1.15, 5.8));

                out.dev_showcase.push(DevShowcaseItem {
                    bay: bay_idx + 1,
                    title: spec.title.to_owned(),
                    subtitle: spec.subtitle.to_owned(),
                    category: spec.category,
                    donor_level: spec.donor.to_owned(),
                    internal_name: tex_name,
                    usage_note: spec.usage_note.to_owned(),
                    content_hash: hash,
                    status,
                    orig_tris,
                    modern_tris,
                    pad_center: Vec3::new(bay_x, 0.0, 0.0),
                    focus,
                    size: raw_size,
                    top_z,
                    inspect_eye,
                    runtime_index: None,
                    pivot: Vec3::new(bay_x, 0.0, focus.z),
                    base_transform: xform,
                });
                pad_placements.push((bay_x, half_x.min(3.2).max(1.45), status));
                bay_idx += 1;
            }
        }
    }

    // Build the BeamNG measurement floor, vertical height-ruler backdrop wall, and bay pads!
    let line_len = (cursor_x + prev_half_x + 4.0).max(24.0);
    let x_min = -18.0;
    let x_max = line_len + 18.0;
    let y_min = -26.0;
    let y_max = 18.0;

    // 1. BeamNG Measurement Grid Floor (`1 tile = 2.0 m × 2.0 m` exact!)
    //    Flip V (`-fy * 0.5`) so baked `"1M"` / `"0.5M"` / `"10CM"` labels read right-side-up!
    let tile_step = 8.0f32;
    let mut fx = x_min;
    while fx < x_max {
        let fx1 = (fx + tile_step).min(x_max);
        let mut fy = y_min;
        while fy < y_max {
            let fy1 = (fy + tile_step).min(y_max);
            let u0 = fx * 0.5;
            let u1 = fx1 * 0.5;
            let v0 = -fy * 0.5;
            let v1 = -fy1 * 0.5;
            push_quad(
                &mut out,
                floor_mat,
                [
                    (Vec3::new(fx, fy, 0.0), [u0, v0]),
                    (Vec3::new(fx1, fy, 0.0), [u1, v0]),
                    (Vec3::new(fx1, fy1, 0.0), [u1, v1]),
                    (Vec3::new(fx, fy1, 0.0), [u0, v1]),
                ],
                Vec3::Z,
                [0.96, 0.96, 0.96, 1.0],
            );
            fy = fy1;
        }
        fx = fx1;
    }

    // 2. Vertical Height Measurement Backdrop Wall right behind the inspection line (`y = +4.2 m`, `z = 0..4 m`)
    //    CCW winding facing `-Y` toward the inspection walkway (plus double-sided for rear inspection!)
    let wall_y = 4.2f32;
    let wall_h = 4.0f32;
    let wall_x0 = -6.0f32;
    let wall_x1 = line_len + 4.0;
    let mut wx = wall_x0;
    while wx < wall_x1 {
        let wx1 = (wx + 8.0).min(wall_x1);
        let u0 = (wx - wall_x0) / 4.0;
        let u1 = (wx1 - wall_x0) / 4.0;
        push_quad(
            &mut out,
            wall_mat,
            [
                (Vec3::new(wx, wall_y, 0.0), [u0, 1.0]),
                (Vec3::new(wx1, wall_y, 0.0), [u1, 1.0]),
                (Vec3::new(wx1, wall_y, wall_h), [u1, 0.0]),
                (Vec3::new(wx, wall_y, wall_h), [u0, 0.0]),
            ],
            -Vec3::Y,
            [0.96, 0.96, 0.96, 1.0],
        );
        if let Some(last) = out.draws.last_mut() {
            last.double_sided = true;
        }
        wx = wx1;
    }

    // 3. Flush Inspection Bay Pedestal Pads with status color bars
    for &(px, pad_half, status) in &pad_placements {
        let mat = match status {
            UpgradeStatus::BuiltIn => pad_upgraded_mat,
            UpgradeStatus::CustomObj => pad_custom_mat,
            UpgradeStatus::Original2003 => pad_pending_mat,
        };
        push_quad(
            &mut out,
            mat,
            [
                (Vec3::new(px - pad_half, -pad_half, 0.008), [0.0, 1.0]),
                (Vec3::new(px + pad_half, -pad_half, 0.008), [1.0, 1.0]),
                (Vec3::new(px + pad_half, pad_half, 0.008), [1.0, 0.0]),
                (Vec3::new(px - pad_half, pad_half, 0.008), [0.0, 0.0]),
            ],
            Vec3::Z,
            [0.96, 0.96, 0.96, 1.0],
        );
    }

    out.bounds = Some((Vec3::new(x_min, y_min, -1.0), Vec3::new(x_max, y_max, 12.0)));

    // Start camera framing the opening row of Upgraded Models (Shock Rocket, Cutscene Rocket, Conserve Cans!)
    let eye = Vec3::new(5.5, -6.2, 2.35);
    let target = Vec3::new(6.8, 0.2, 1.05);
    let dir = (target - eye).normalize();
    let start_cam = FlyCamera::new(eye, dir.y.atan2(dir.x), dir.z.clamp(-0.99, 0.99).asin());

    Ok((out, start_cam))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_playground_loads_lineup_and_toggles_updated_models() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = ModernMaterials::load(Path::new("/nonexistent"));
        let mesh_rework = MeshReworkIndex::default();
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let (data, _cam) = build_dev_playground(&dir, &modern, &mesh_rework, &mut |_| dummy())
            .expect("build_dev_playground must succeed");
        assert!(data.dev_showcase.len() >= 25, "expected comprehensive lineup, got {}", data.dev_showcase.len());
        let upgraded_count = data.dev_showcase.iter().filter(|i| i.status == UpgradeStatus::BuiltIn).count();
        assert!(upgraded_count >= 13, "expected Shock Rocket + Cutscene + 5 Cans + Open Can + 3 Gems + Roundflask Crate upgraded, got {upgraded_count}");
        // Verify Open Can excludes the 38 m light beam so its bounding box stays compact (~1 m)
        let open_can = data.dev_showcase.iter().find(|i| i.title.contains("Open Lid")).expect("Open Lid bay");
        assert!(open_can.size.z < 2.0, "Open Lid bay should exclude tall beam billboard, got size={:?}", open_can.size);
        // Verify updated_models=true vs false toggles geometry live on upgraded models!
        let (_, tris_on) = data.characters.measure_pose(&data.dev_showcase_runtimes, Vec3::new(5.0, -6.0, 2.0), true, true);
        let (_, tris_off) = data.characters.measure_pose(&data.dev_showcase_runtimes, Vec3::new(5.0, -6.0, 2.0), true, false);
        assert!(tris_on > tris_off + 1_200, "updated_models=true ({tris_on} tris) must render upgraded meshes vs false ({tris_off} tris)");
    }

    #[test]
    fn gpu_render_dev_playground_preview() {
        use egui_wgpu::wgpu;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("dev_playground_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("DEV_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1280, 720) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dev_playground_target"),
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

        let modern = ModernMaterials::load(Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            TextureLookup { source: None, images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]) }
        };

        let (data, start_cam) = build_dev_playground(&dir, &modern, &MeshReworkIndex::default(), &mut lookup)
            .expect("build_dev_playground");
        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &FlyCamera,
                           is_modern: bool,
                           updated_models: bool,
                           out_file: Option<&Path>| {
            scene.set_modern(&device, &queue, renderer, is_modern);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            assert_eq!(scene.updated_models(), updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.5, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.64, 0.75, 0.88, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(
                &device,
                &queue,
                &mut enc,
                &view,
                size,
                scene,
                &u,
                &wi,
                super::super::post::PostOverrides::default(),
            );
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if let Some(p) = out_file {
                crate::capture::save_png(&device, &queue, &tex, p).expect("save dev playground preview");
            }
        };

        // 1. Overview of Upgraded Models (Updated Models ON)
        render_shot(&mut renderer, &mut scene, &start_cam, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_upgraded_on.png")).as_deref());
        // 2. Exact same camera with Modern Lighting ON + Updated Models OFF (original 2003 meshes!)
        render_shot(&mut renderer, &mut scene, &start_cam, true, false, preview_dir.as_deref().map(|d| d.join("dev_playground_upgraded_off.png")).as_deref());
        // 3. Props & Recurring Queue camera (Crates, Barrel, Teensie Cage, Black Lum, Balloon, Matuvu!)
        let props_eye = Vec3::new(50.0, -7.8, 2.8);
        let props_tgt = Vec3::new(55.5, 0.0, 1.2);
        let pd = (props_tgt - props_eye).normalize();
        let cam_props = FlyCamera::new(props_eye, pd.y.atan2(pd.x), pd.z.clamp(-0.99, 0.99).asin());
        render_shot(&mut renderer, &mut scene, &cam_props, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_props.png")).as_deref());
        // 4. Characters & Hoodlums row camera (Rayman, Globox, Teensie, Hoodmonger, Slapdash, Hoodboom!)
        let chars_eye = Vec3::new(94.0, -8.2, 2.7);
        let chars_tgt = Vec3::new(101.0, 0.0, 1.3);
        let cd = (chars_tgt - chars_eye).normalize();
        let cam_chars = FlyCamera::new(chars_eye, cd.y.atan2(cd.x), cd.z.clamp(-0.99, 0.99).asin());
        render_shot(&mut renderer, &mut scene, &cam_chars, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_chars.png")).as_deref());
    }
}
