//! BeamNG-style Developer Model Showcase Playground (`__dev_playground`).
//!
//! Synthesizes a clean studio measurement grid floor (`1 m` / `0.5 m` / `10 cm`
//! BeamNG-style tile with safety-orange crosshairs and scale markings) plus
//! per-row vertical height-ruler backdrop walls, then organizes every distinct
//! renderable model in Rayman 3 across 6 compact, scale-matched showroom rows
//! so the map stays compact and easy to navigate while every model keeps a
//! crisp ruler right behind it.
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
    Creatures,
    Bosses,
    Titans,
}

impl ShowcaseCategory {
    pub const ALL: [Self; 6] = [
        Self::Upgraded,
        Self::Props,
        Self::Characters,
        Self::Creatures,
        Self::Bosses,
        Self::Titans,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Upgraded => "Powerups",
            Self::Props => "Props & Gear",
            Self::Characters => "Heroes & Hoodlums",
            Self::Creatures => "Creatures & Craft",
            Self::Bosses => "Bosses",
            Self::Titans => "Titans",
        }
    }

    /// 0-based showroom row index for this category (6 compact scale-matched rows).
    pub fn row_index(self) -> usize {
        match self {
            Self::Upgraded => 0,
            Self::Props => 1,
            Self::Characters => 2,
            Self::Creatures => 3,
            Self::Bosses => 4,
            Self::Titans => 5,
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
    /// 1-based showroom row (`1..=6`).
    pub row: usize,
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
    /// Center of the pedestal floor pad `(bay_x, row_y, 0.0)`.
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

/// Picks the showcase pedestal bay that a camera at `cam_pos` looking along
/// `cam_fwd` is inspecting across the multi-row showroom layout.
pub fn pick_bay_for_camera(cam_pos: Vec3, cam_fwd: Vec3, items: &[DevShowcaseItem]) -> Option<usize> {
    let fwd = cam_fwd.normalize_or(Vec3::Y);
    let mut best: Option<(usize, f32)> = None;
    for (idx, item) in items.iter().enumerate() {
        let to = item.focus - cam_pos;
        let dist = to.length();
        let along = to.dot(fwd);
        let score = if along > 0.0 {
            let ray_pt = cam_pos + fwd * along;
            let perp = ray_pt.distance(item.focus);
            let radius = (item.size.x.max(item.size.y).max(item.size.z) * 0.45).max(0.8);
            (perp / radius) * 3.0 + perp + dist * 0.22
        } else {
            10_000.0 + dist
        };
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((idx, score));
        }
    }
    best.map(|(i, _)| i)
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
    /// Character bay pinned to a specific skin texture (e.g. Standard vs Elite Hoodmonger
    /// sharing `YAM_M_CagouSnipeBase`) so both Classic and Modern show each colorway separately.
    CharWithSkin(CharSpec, &'static str),
    /// Character bay with an optional skin texture override AND object-table slot swaps
    /// (used to display all 5 of Rayman's Laser-Washing Powder powerup suits side-by-side!).
    CharWithSuit(CharSpec, Option<&'static str>, &'static [(u16, u16)]),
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
            title: "Classic Fist",
            subtitle: "Rayman's Default Throwing Glove (`YAM_Poing`)",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_Poing",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 24.0,
            usage_note: "All 61 levels · Default punch projectile",
        }),
        Char(CharSpec {
            title: "Heavy Metal Fist",
            subtitle: "Original Model · 1024px Forged Crimson Lacquer & Brushed Chrome Clearcoat PBR",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_Poing",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 24.0,
            usage_note: "All 61 levels · Heavy Metal Fist projectile",
        }),
        Char(CharSpec {
            title: "LockJaw Claw",
            subtitle: "Remodeled Sculta 3-Bone Articulated Bear-Trap Claw & Cyan Coil · 1024 PBR",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_Poing",
            state: Some(3),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 24.0,
            usage_note: "All 61 levels · LockJaw grapple projectile",
        }),
        Char(CharSpec {
            title: "Vortex Tornado Fist",
            subtitle: "Original Model · 1024px Metallic Emerald, Glowing Medallion & Checkered Enamel PBR",
            category: Upgraded,
            donor: "wood_10",
            model: "YAM_Poing",
            state: Some(4),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 24.0,
            usage_note: "All 61 levels · Vortex tornado projectile",
        }),
        Char(CharSpec {
            title: "Throttle Copter Rotor",
            subtitle: "Remodeled Sculta 9-Bone Folding Airfoil Helicopter Rotor & Hydraulic Mast · 1024 PBR",
            category: Upgraded,
            donor: "wood_10",
            model: "YLT_RaymanModel",
            state: Some(135),
            frame: 0.0,
            keep_objects: Some(&[48]),
            hover_z: Some(0.75),
            yaw_deg: 20.0,
            usage_note: "All 61 levels · Throttle Copter 9-bone folding rotor",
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
        Char(CharSpec {
            title: "Red Lum",
            subtitle: "Restorative Red Lum Health Collectible (`LAU_mLumGrappin`)",
            category: Upgraded,
            donor: "wood_10",
            model: "LAU_mLumGrappin",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "39 levels · 860+ lum instances",
        }),
        Char(CharSpec {
            title: "LockJaw Grapple Ring",
            subtitle: "Sculta 4-Bone Aerospace Steel Rotor Drone + Articulated Pincer Jaws · 1024 PBR",
            category: Upgraded,
            donor: "wood_10",
            model: "LAU_mLumGrappin",
            state: Some(2),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 18.0,
            usage_note: "39 levels · 860+ LockJaw swing anchors",
        }),
        Char(CharSpec {
            title: "Golden Teensie Key",
            subtitle: "Sculta Chased 24K Royal Filigree Crown Relic + Sapphire Cabochons · 1024 PBR",
            category: Upgraded,
            donor: "Flash_20",
            model: "LAU_mKey",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 20.0,
            usage_note: "3 levels · Longest Shortcut door keys",
        }),

        // =====================================================================
        // 2. HIGH-FREQUENCY RECURRING PROPS & COLLECTIBLES (Sequential Upgrade Queue!)
        // =====================================================================
        Char(CharSpec {
            title: "Piggy Bank",
            subtitle: "Hoodlum Wooden Piggy Bank · Coopered Oak + Pewter Steel + MaterialCraft PBR",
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
            subtitle: "Roundflask Crate · Wonky Hand-Hewn Timber + 28 Flasks + MaterialCraft PBR",
            category: Props,
            donor: "fact_40",
            tex_substr: "factory/box",
            hover_z: None,
            usage_note: "2 levels · 25+ instances",
        }),
        Char(CharSpec {
            title: "Plum Juice Barrel",
            subtitle: "Coopered Oak Vat · Baked Nails, Plum Sign & Spigot · MaterialCraft PBR",
            category: Props,
            donor: "wood_11",
            model: "Mic_mBarrel",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "10 levels · Mic_mBarrel + Intro",
        }),
        Char(CharSpec {
            title: "Teensie Cage",
            subtitle: "2-Bone Stitched Bat Balloon + Timber Prison Cage · MaterialCraft PBR",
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
            subtitle: "13-Bone Shaggy Fur Tufts + Glowing Yellow Eyes + Veined Wings · MaterialCraft PBR",
            category: Characters,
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
            subtitle: "Stitched Burlap-Suede Gores + Hemp Cinch + Tether · MaterialCraft PBR",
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
            subtitle: "Blender Organic Sculpt · OptiX Baked Bead-Scales + Gecko Suction Pads + Beer-Lambert SSS",
            category: Creatures,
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
            subtitle: "Velvety Crimson-Gold Wings + Baroque Cheek Spirals + Nectar Orbs · MaterialCraft PBR",
            category: Creatures,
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
            subtitle: "5-Bone Grumpy Podocrock Cap + Woody Spikes + Gills · MaterialCraft PBR",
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
            subtitle: "Hammered Copper + Wrought-Iron Cage + Amber Wick Glow · MaterialCraft PBR",
            category: Props,
            donor: "fact_22",
            tex_substr: "factory/fac_oillamp",
            hover_z: Some(1.15),
            usage_note: "22 instances in Hoodlum HQ",
        }),
        Static(StaticSpec {
            title: "Switchball",
            subtitle: "Dimpled Dual-State Enamel Orb + Forged Iron Belt · MaterialCraft PBR",
            category: Props,
            donor: "menu_20",
            tex_substr: "objets/switchball",
            hover_z: Some(0.95),
            usage_note: "3 levels · 5 instances",
        }),
        Static(StaticSpec {
            title: "Wooden Stake / Post",
            subtitle: "Gnarled Bark Plum-Post + Steel Collar + Squiggly Poster · MaterialCraft PBR",
            category: Props,
            donor: "wood_10",
            tex_substr: "charact/pieu2",
            hover_z: None,
            usage_note: "3 levels · Outdoor boundary prop",
        }),
        Char(CharSpec {
            title: "Forest Plum",
            subtitle: "Carryable Fruit · Waxy Aubergine Bloom + 6 Veined Leaves + Woody Stem · MaterialCraft PBR",
            category: Props,
            donor: "wood_10",
            model: "NIK_mPlum",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "3 levels · Throwable / impaleable plum",
        }),
        Char(CharSpec {
            title: "Hoodboom Bomb Bottle",
            subtitle: "Strapped Plum-Juice Grenade Flask · Alyx Glass + Raised Leather Normal Map",
            category: Props,
            donor: "wood_19",
            model: "LAU_mFioleCag_Sht",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 18.0,
            usage_note: "12 levels · Hoodboom & Sentinel grenade",
        }),
        Char(CharSpec {
            title: "Bégoniax's Potion Glob",
            subtitle: "Bubbling Swamp Transformation Brew Splash (`SET_mPotion`)",
            category: Props,
            donor: "Swamp_60",
            model: "SET_mPotion",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.75),
            yaw_deg: 0.0,
            usage_note: "Swamp_60 · Bégoniax toad-curse projectile",
        }),
        Char(CharSpec {
            title: "Hoodmonger Blunderbuss Shot",
            subtitle: "Glowing Hoodlum Projectile Bolt (`YAM_CagProjectile`)",
            category: Props,
            donor: "intro_15",
            model: "YAM_CagProjectile",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 35.0,
            usage_note: "30 levels · Hoodmonger gunfire bolt",
        }),
        Char(CharSpec {
            title: "Razoff's Harpoon",
            subtitle: "Sculta Barbed Bronze Broadhead + Whittled Walnut Shaft & Hemp Wrap · 1024 PBR",
            category: Props,
            donor: "Swamp_50",
            model: "NIN_m_Harpoon",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[1]),
            hover_z: Some(0.95),
            yaw_deg: 55.0,
            usage_note: "Swamp_50 · Razoff's Mansion weapon",
        }),
        Char(CharSpec {
            title: "Céloche Homing Torpedo",
            subtitle: "Sculta Riveted Submarine Hull + Ram-Spike + Glowing Aqua Lens · 1024 PBR",
            category: Props,
            donor: "moor_19",
            model: "SET_mTargetTorpedo",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 35.0,
            usage_note: "moor_19 · Céloche underwater torpedo",
        }),
        Char(CharSpec {
            title: "Hoodlum Cannonball",
            subtitle: "Sculta Stapled Cast-Iron Naval Bomb + Brass Turret & Burning Fuse · 1024 PBR",
            category: Props,
            donor: "Sea_10",
            model: "NIK_mCanonBall",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Sea_10 · Looming Sea warship projectile",
        }),
        Char(CharSpec {
            title: "Swamp Thorny Bramble",
            subtitle: "Retractable Bog of Murk Thorn Stalk (`ODA_mNewBramble`)",
            category: Props,
            donor: "Swamp_81",
            model: "ODA_mNewBramble",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Swamp_81 · Bog of Murk vine hazard",
        }),
        Char(CharSpec {
            title: "Hoodlum Ship Flag",
            subtitle: "Sculta Frost-Dusted Cedar Mast, Hemp Lashings & Iron Finial + Waving Banner · 1024 PBR",
            category: Props,
            donor: "Sea_10",
            model: "MAT_mFlag",
            state: Some(2),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 20.0,
            usage_note: "Sea_10 · Looming Sea banner prop",
        }),
        Char(CharSpec {
            title: "Factory Steam Grate",
            subtitle: "Sculta Open-Depth Wrought-Iron Boiler Exhaust Grate & Internal Louvers · 1024 PBR",
            category: Props,
            donor: "Fact_55",
            model: "MAT_mSteamWall",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "3 levels · 14 Hoodlum Headquarters steam vents",
        }),
        Static(StaticSpec {
            title: "Factory Floor Switch",
            subtitle: "Sculta Beveled Octagonal Hammered Copper Bezel & Weathered Olive-Oak Pad · 1024 PBR",
            category: Props,
            donor: "Fact_50",
            tex_substr: "objets/switch",
            hover_z: None,
            usage_note: "3 levels · 11+ Hoodlum HQ pressure switches",
        }),
        Static(StaticSpec {
            title: "Summit Mountain Lantern",
            subtitle: "Sculta Riveted Hexagonal Walnut & Iron Lantern + Glowing Amber Mantle · 1024 PBR",
            category: Props,
            donor: "Mount_50",
            tex_substr: "mountain/mo_lantern01",
            hover_z: None,
            usage_note: "Mount_50 · 31 Summit hanging/post lanterns",
        }),
        Static(StaticSpec {
            title: "Vortex Screw (Limestone)",
            subtitle: "Sculta Giant Carved Ancient Stone Helical Vortex Screw Platform · 1024 PBR",
            category: Props,
            donor: "moor_00",
            tex_substr: "lande/lan_pasdevis00",
            hover_z: None,
            usage_note: "4 levels · Livid Dead & Knaaren Vortex screws",
        }),
        Static(StaticSpec {
            title: "Vortex Screw (Forest)",
            subtitle: "Sculta Luminous Rose-Pink Spotted Cap & Carved Purple-Slate Helical Auger · 1024 PBR",
            category: Props,
            donor: "wood_10",
            tex_substr: "wood/wood_padvis",
            hover_z: None,
            usage_note: "3 levels · Clearleaf Forest Vortex screws",
        }),
        Char(CharSpec {
            title: "Teensie Highway Plank",
            subtitle: "Floating Interdimensional Track Segment (`Mic_mHiddenPlank`)",
            category: Props,
            donor: "sk8_00",
            model: "Mic_mHiddenPlank",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.55),
            yaw_deg: 24.0,
            usage_note: "3 levels · 297 Teensie Highway planks",
        }),
        Char(CharSpec {
            title: "Rayman's Shoe Kart",
            subtitle: "Oversized Drivable Sneaker Kart (`Mic_mRayKart`)",
            category: Props,
            donor: "moor_00",
            model: "Mic_mRayKart",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 28.0,
            usage_note: "4 levels · Shoe-chasing & Kart minigame",
        }),
        Char(CharSpec {
            title: "Plum-Juice Dispenser",
            subtitle: "8-Bone Rigid Jack-in-the-Box Hoodlum Contraption (`NIK_mPlum`)",
            category: Props,
            donor: "wood_10",
            model: "NIK_mPlum",
            state: Some(15),
            frame: 0.0,
            keep_objects: Some(&[2]),
            hover_z: None,
            yaw_deg: 20.0,
            usage_note: "3 levels · Clearleaf & Land of the Livid Dead",
        }),
        Char(CharSpec {
            title: "Razorfly Gunner Turret",
            subtitle: "First-Person Blunderbuss Turret Viewmodel (`Mic_mRazorFly` Slot 22)",
            category: Props,
            donor: "Tower_30",
            model: "Mic_mRazorFly",
            state: Some(4),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 155.0,
            usage_note: "4 levels · Tower, Leptys & Ship-Map turret sections",
        }),

        // =====================================================================
        // 3. CORE HEROES & RECURRING ENEMIES
        // =====================================================================
        Char(CharSpec {
            title: "Rayman",
            subtitle: "4× Loop-Subdivided Hero Mesh + 22 Morphs & 5 Powerup Skins · 1024px Cloth/Leather/Hair PBR + SSS",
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
        CharWithSuit(
            CharSpec {
                title: "Rayman (Heavy Metal Suit)",
                subtitle: "Redesigned 1024px Diamond-Quilted Crimson Suit + Original Gauntlets (1024px Clearcoat PBR)",
                category: Characters,
                donor: "wood_10",
                model: "YLT_RaymanModel",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "Red Laser-Washing Powder · Heavy Metal Fist",
            },
            Some("charact/raybody_forcefist.gf"),
            &[(51, 34)],
        ),
        CharWithSuit(
            CharSpec {
                title: "Rayman (LockJaw Suit)",
                subtitle: "Redesigned 1024px Hex-Ripstop Storm Suit + Sculta Riveted Steel LockJaw Clamps & Cyan Core",
                category: Characters,
                donor: "wood_10",
                model: "YLT_RaymanModel",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "Blue Laser-Washing Powder · LockJaw",
            },
            Some("charact/raybody_grappin.gf"),
            &[(51, 35)],
        ),
        CharWithSuit(
            CharSpec {
                title: "Rayman (Vortex Suit)",
                subtitle: "Redesigned 1024px Emerald Aero-Herringbone Suit + Original Gauntlets (1024px Glowing Cyclone PBR)",
                category: Characters,
                donor: "wood_10",
                model: "YLT_RaymanModel",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "Green Laser-Washing Powder · Vortex",
            },
            Some("charact/raybody_tornado.gf"),
            &[(51, 36)],
        ),
        CharWithSuit(
            CharSpec {
                title: "Rayman (Shock Rocket Suit)",
                subtitle: "Redesigned 1024px Safety-Orange Nomex Aerospace Flight Suit + Titanium Bezel Chest O",
                category: Characters,
                donor: "wood_10",
                model: "YLT_RaymanModel",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "Orange Laser-Washing Powder · Shock Rocket",
            },
            Some("charact/ray_snipingfist.gf"),
            &[],
        ),
        CharWithSuit(
            CharSpec {
                title: "Rayman (Throttle Copter Suit)",
                subtitle: "Redesigned 1024px Aviator Flight Suit + Sculta 5-Part Helmet, Real Translucent Visor & 9-Bone Rotor",
                category: Characters,
                donor: "wood_10",
                model: "YLT_RaymanModel",
                state: Some(135),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "Yellow Laser-Washing Powder · Throttle Copter",
            },
            None,
            &[(0, 37)],
        ),
        Char(CharSpec {
            title: "Globox",
            subtitle: "Loop-Subdivided Original Rig · 1024px Enhanced Texture + Subtle Scale PBR (Smooth Hands) + SSS",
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
            title: "Ice-Block Globox",
            subtitle: "Frozen Sliding Ice-Cube Globox (`Mic_mIceGlob`)",
            category: Characters,
            donor: "mount_4x",
            model: "Mic_mIceGlob",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 18.0,
            usage_note: "mount_4x · Summit Avalanche Run",
        }),
        Char(CharSpec {
            title: "Teensie",
            subtitle: "Loop-Subdivided Royal Robe & Metallic Gold Trim + Sculpted 3D Beveled Golden Crown + Nose SSS",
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
            title: "Forest Teensie (Freed)",
            subtitle: "Loop-Subdivided Woodland Teensie + Sculpted 3D Carved Crook Staff & Forest Hat (OptiX Cycles PBR)",
            category: Characters,
            donor: "wood_11",
            model: "ODA_mTeenWoodCage",
            state: Some(2),
            frame: 0.0,
            keep_objects: Some(&[0, 1, 2]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "10 levels · Freed forest cage Teensie",
        }),
        Char(CharSpec {
            title: "Murfy",
            subtitle: "Loop-Subdivided Original Rig · 1024px Enhanced Texture + Velvet/Skin SSS PBR + Translucent Wings",
            category: Characters,
            donor: "intro_15",
            model: "NIN_m_MurfyIntro15",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[6]),
            hover_z: Some(0.95),
            yaw_deg: 0.0,
            usage_note: "5 intro & sanctuary levels · Companion",
        }),
        Char(CharSpec {
            title: "André (Dark Lum Chief)",
            subtitle: "Loop-Subdivided Original Rig · 1024px Enhanced Texture + Roughness-Masked 3D Fur Shells + Wet Eye",
            category: Characters,
            donor: "intro_20",
            model: "NIN_m_DarkLumChief_Intro",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 0.0,
            usage_note: "3 key story levels · Main antagonist",
        }),
        CharWithSkin(
            CharSpec {
                title: "Hoodmonger (Standard)",
                subtitle: "Loop-Subdivided Original Rig + Remastered Blunderbuss · 1024px Woven Burlap/Stitch PBR + Sheen",
                category: Characters,
                donor: "wood_11",
                model: "YAM_M_CagouSnipeBase",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "23 levels · Standard cagsniper skin",
            },
            "charact/cagsniper.gf",
        ),
        CharWithSkin(
            CharSpec {
                title: "Hoodmonger Officer (Elite)",
                subtitle: "Loop-Subdivided Original Rig + Remastered Blunderbuss · 1024px Velvet Brocade & Gold Trim PBR",
                category: Characters,
                donor: "wood_11",
                model: "YAM_M_CagouSnipeBase",
                state: Some(0),
                frame: 0.0,
                keep_objects: None,
                hover_z: None,
                yaw_deg: 0.0,
                usage_note: "23 levels · Elite cagsniper_elite skin",
            },
            "charact/cagsniper_elite.gf",
        ),
        Char(CharSpec {
            title: "Hoodmonger Soldier",
            subtitle: "Loop-Subdivided Original Rig + Remastered Blunderbuss · 1024px Woven Burlap/Stitch PBR + Sheen",
            category: Characters,
            donor: "Wood_50",
            model: "YAM_M_CagouSnipeBase",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Boss & late levels · cagsniper2 variant",
        }),
        Char(CharSpec {
            title: "Hoodmonger (Leptys L15)",
            subtitle: "Loop-Subdivided Original Rig · 1024px Burlap/Weathered Iron/Brass Gauge PBR + Glowing Hood Eye",
            category: Characters,
            donor: "lept_15",
            model: "NIN_m_SniperLept_15",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "lept_15 · cagsniperl15 turret variant",
        }),
        Char(CharSpec {
            title: "Slapdash (Hoodblaster)",
            subtitle: "Loop-Subdivided Original Rig · 1024px Burlap/Stitch/Leather/Hewn Wood PBR + Cloth Sheen",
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
            subtitle: "Loop-Subdivided Original Rig · 1024px Burlap/Stitch/Metal/Wood Stilts PBR + Bomb Flask",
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
            title: "Hoodstyler (Hoodstormer)",
            subtitle: "Loop-Subdivided Original Rig · 1024px Burlap/Riveted Iron/Wood Barrel/Glass Goggle PBR",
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
            subtitle: "Loop-Subdivided Original Rig · 1024px Plush Starry Velvet + Metallic Gold Embroidery PBR",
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
            subtitle: "Loop-Subdivided Original Rig · 1024px Weathered Desert Hide SSS + Woven Hood/Bone PBR + Glowing Eyes",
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
            subtitle: "10-Bone Stitched Bat-Emblem Blimp + Planked Gondola + Bow Lantern · MaterialCraft PBR",
            category: Titans,
            donor: "wood_11",
            model: "YAM_mDirigible2",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.80),
            yaw_deg: 22.0,
            usage_note: "5 levels · 8 instances",
        }),

        // =====================================================================
        // 4. FAIRIES, CREATURES, ADDITIONAL HOODLUMS, TEENSIES & VEHICLES
        // =====================================================================
        Char(CharSpec {
            title: "Ludivine Fairy",
            subtitle: "Fairy Council Winged Sprite · Translucent Ladybug Wing Shader (`ludi_wing.gf`)",
            category: Creatures,
            donor: "intro_20",
            model: "NIN_m_Ludivine_Cine",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "intro_20 · Fairy Council",
        }),
        Char(CharSpec {
            title: "Fairy Lum",
            subtitle: "Glowing Fairy Council Guide Sprite",
            category: Creatures,
            donor: "intro_20",
            model: "NIN_m_FairyIntro",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 0.0,
            usage_note: "intro_20 · Fairy Council",
        }),
        Char(CharSpec {
            title: "Luisane (Blue Forest Fairy)",
            subtitle: "Luminous Blue Butterfly Fairy of Clearleaf Forest",
            category: Creatures,
            donor: "intro_15",
            model: "NIK_mLuisanes",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 0.0,
            usage_note: "3 levels · Fairy Forest",
        }),
        Char(CharSpec {
            title: "Grim Keeper (Bouclius)",
            subtitle: "Loop-Subdivided Hoodlum Defender + Sculpted 3D Iron-Banded Timber Shield (OptiX Cycles PBR)",
            category: Characters,
            donor: "Moor_30",
            model: "MAT_mBouclius",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Land of the Livid Dead & HQ",
        }),
        Char(CharSpec {
            title: "Heckler (Hoodlock)",
            subtitle: "Heavy Steel-Helmeted Armored Hoodlum Brute",
            category: Characters,
            donor: "Fact_50",
            model: "NIN_m_Hrolk",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0, 1]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "5 levels · Hoodlum HQ & Tower",
        }),
        Char(CharSpec {
            title: "Hoodlum Spinneroo",
            subtitle: "Loop-Subdivided Chainmail Guard + Sculpted 3D Cast-Iron Wrecking Kettlebells (OptiX PBR)",
            category: Characters,
            donor: "Fact_40",
            model: "Mic_mCaggarde",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "5 levels · Swamp, Summit & HQ",
        }),
        Char(CharSpec {
            title: "Lavomatrix (Hoodflyer)",
            subtitle: "Glider-Winged Bombardier Hoodlum (`YAM_mBombarde`)",
            category: Characters,
            donor: "mount_50",
            model: "YAM_mBombarde",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "mount_50 · Summit Beyond the Clouds",
        }),
        Char(CharSpec {
            title: "Hoodoctor / Grenadier Carrier",
            subtitle: "Plum-Juice Flask Carrier Hoodlum (`EbK_Cagoufiole_Sol`)",
            category: Characters,
            donor: "Fact_40",
            model: "EbK_Cagoufiole_Sol",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Moor & Hoodlum HQ",
        }),
        Char(CharSpec {
            title: "Muddibog",
            subtitle: "Bog of Murk Mud-Slinging Swamp Creature",
            category: Creatures,
            donor: "Swamp_81",
            model: "NIN_m_Muddy",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Bog of Murk",
        }),
        Char(CharSpec {
            title: "Ninja Crab",
            subtitle: "Clearleaf Forest Headband Martial-Arts Crab",
            category: Creatures,
            donor: "intro_15",
            model: "NIK_mNinjaCrab",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Fairy Forest & Council",
        }),
        Char(CharSpec {
            title: "Swamp Piranha",
            subtitle: "Snapping Bayou Carnivorous Fish",
            category: Creatures,
            donor: "Swamp_81",
            model: "SET_mPiranhaSolo",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.75),
            yaw_deg: 25.0,
            usage_note: "4 levels · Bog of Murk & Clearleaf",
        }),
        Char(CharSpec {
            title: "Mini Piranha Swarm",
            subtitle: "School of Snapping Bayou Baby Piranhas (`SET_mPiranhaBanc`)",
            category: Creatures,
            donor: "Swamp_60",
            model: "SET_mPiranhaBanc",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.65),
            yaw_deg: 18.0,
            usage_note: "4 levels · Bog of Murk waters",
        }),
        Char(CharSpec {
            title: "Bayou Fish",
            subtitle: "Ambient Underwater Fish (`ODA_ENV_Fish`)",
            category: Creatures,
            donor: "moor_19",
            model: "ODA_ENV_Fish",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 30.0,
            usage_note: "moor_19 · Land of the Livid Dead lake",
        }),
        Char(CharSpec {
            title: "Swamp Toad",
            subtitle: "Giant Bog of Murk / Fairy Forest Toad",
            category: Creatures,
            donor: "intro_10",
            model: "NIN_m_ToadIntro",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "4 levels · Intro & Bégoniax's Bayou",
        }),
        Char(CharSpec {
            title: "Crushed Minigame Toad",
            subtitle: "Bonus Crush Minigame Squatting Toad (`Mic_mCrushed`)",
            category: Creatures,
            donor: "crush",
            model: "Mic_mCrushed",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "crush · Bonus minigame character",
        }),
        Char(CharSpec {
            title: "Giant Forest Turtle",
            subtitle: "Rideable Clearleaf Forest Shell Turtle",
            category: Creatures,
            donor: "intro_15",
            model: "ODA_mNewTurtle",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 18.0,
            usage_note: "3 levels · Clearleaf & Moor",
        }),
        Char(CharSpec {
            title: "Cave Bat",
            subtitle: "Subterranean Cavern & Dungeon Bat",
            category: Creatures,
            donor: "Intro_17",
            model: "ODA_ENV_Bat",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(1.10),
            yaw_deg: 0.0,
            usage_note: "5 levels · Caves & Knaaren Tunnels",
        }),
        Char(CharSpec {
            title: "Moor Flock Birds (Zozio)",
            subtitle: "Spooky Flock of Livid Dead Crows (`ODA_mZozioBase`)",
            category: Creatures,
            donor: "moor_00",
            model: "ODA_mZozioBase",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(1.15),
            yaw_deg: 12.0,
            usage_note: "moor_00 · Land of the Livid Dead sky flock",
        }),
        Char(CharSpec {
            title: "Verdule (Forest Creature)",
            subtitle: "Clearleaf Forest Amphibian Creature (`ODA_mVerduleBase`)",
            category: Creatures,
            donor: "intro_15",
            model: "ODA_mVerduleBase",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "intro_15 · Clearleaf Forest",
        }),
        Char(CharSpec {
            title: "Mansion Mouse",
            subtitle: "Scurrying Dungeon & Council Mouse (`Mic_mMouse`)",
            category: Creatures,
            donor: "Swamp_50",
            model: "Mic_mMouse",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 24.0,
            usage_note: "5 levels · 34 instances",
        }),
        Char(CharSpec {
            title: "Swamp Water Strider",
            subtitle: "Skimming Bog Surface Insect (`Mic_WaterBug`)",
            category: Creatures,
            donor: "Swamp_60",
            model: "Mic_WaterBug",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 20.0,
            usage_note: "Swamp_60 · Bog of Murk ambient critter",
        }),
        Char(CharSpec {
            title: "Razoff's Giant Padlock",
            subtitle: "Forged Iron Mansion Door Padlock (`ODA_mUglyThing`)",
            category: Creatures,
            donor: "Swamp_50",
            model: "ODA_mUglyThing",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Swamp_50 · Razoff's Mansion",
        }),
        Char(CharSpec {
            title: "Francesco (Moor Critter)",
            subtitle: "Moor & Ship-Map Floating Creature (`NIN_m_FrancescoGoUp`)",
            category: Creatures,
            donor: "moor_19",
            model: "NIN_m_FrancescoGoUp",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 0.0,
            usage_note: "2 levels · Moor & Ship Minigame",
        }),
        Char(CharSpec {
            title: "Glute (Secret Critter)",
            subtitle: "Tower of the Leptys Secret Room Companion (`YAM_pBestGlute`)",
            category: Creatures,
            donor: "Tower_40",
            model: "YAM_pBestGlute",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 20.0,
            usage_note: "Tower_40 · Xowar Secret Room Easter Egg",
        }),
        Char(CharSpec {
            title: "Flabar (Secret Monster)",
            subtitle: "Tower of the Leptys Secret Room Creature (`MAT_mFlabarBase`)",
            category: Creatures,
            donor: "Tower_40",
            model: "MAT_mFlabarBase",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 18.0,
            usage_note: "Tower_40 · Xowar Secret Room Easter Egg",
        }),
        Char(CharSpec {
            title: "Knaaren Shadow Spirit",
            subtitle: "Spectral Desert Cavern Apparition (`Mic_mEvilShadow`)",
            category: Creatures,
            donor: "knaar_10",
            model: "Mic_mEvilShadow",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.60),
            yaw_deg: 0.0,
            usage_note: "3 levels · 17 Knaaren Tunnel apparitions",
        }),
        Char(CharSpec {
            title: "Teensie Ghost",
            subtitle: "Spectral Floating Teensie of the Land of the Livid Dead",
            category: Characters,
            donor: "Moor_00",
            model: "SET_mTeensyGhost",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: Some(0.75),
            yaw_deg: 0.0,
            usage_note: "3 levels · Land of the Livid Dead",
        }),
        Char(CharSpec {
            title: "Teensie Doctor — Otto Psi",
            subtitle: "Clearleaf Clear-Clinic Teensie Physician",
            category: Characters,
            donor: "flash_10",
            model: "LAU_mDocGestapo",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Doctor Clinics",
        }),
        Char(CharSpec {
            title: "Teensie Doctor — Roméo Patti",
            subtitle: "Groovy Beatnik Teensie Physician",
            category: Characters,
            donor: "flash_10",
            model: "LAU_mDocBeatnik",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Doctor Clinics",
        }),
        Char(CharSpec {
            title: "Teensie Doctor — Gonzo",
            subtitle: "Zen Martial-Arts Teensie Physician",
            category: Characters,
            donor: "flash_10",
            model: "LAU_mDocZen",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Doctor Clinics",
        }),
        Char(CharSpec {
            title: "Gumsi (Knaaren Child King)",
            subtitle: "Loop-Subdivided Child King + Sculpted 3D Sandstone/Gold Crown & Leptys Sceptre (OptiX PBR)",
            category: Characters,
            donor: "Knaar_60",
            model: "LAU_mGumsi",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Knaar_60 · Knaaren Arena",
        }),
        Char(CharSpec {
            title: "Grand Minimus (Tower Teensie)",
            subtitle: "Tower of the Leptys Caged Teensie Monarch (`teenmin.gf`)",
            category: Characters,
            donor: "Tower_10",
            model: "ODA_mTeenMInCage",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Tower_10 · Tower of the Leptys",
        }),
        Char(CharSpec {
            title: "Mountain Teensie",
            subtitle: "Summit Beyond the Clouds Teensie (`teenmout.gf`)",
            category: Characters,
            donor: "Tower_20",
            model: "ODA_mTeenMOutCage",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "3 levels · Summit & Tower",
        }),
        Char(CharSpec {
            title: "Teensie Highway Guard",
            subtitle: "Interdimensional Teensie Highway Sentinel (`Mic_mGuard`)",
            category: Characters,
            donor: "sk8_00",
            model: "Mic_mGuard",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "3 levels · Teensie Highways",
        }),
        Char(CharSpec {
            title: "Funkyboard",
            subtitle: "Sculta Twin-Rocker Baroque Wood Deck, Steel Rails & Jet Thruster · 1024 PBR",
            category: Props,
            donor: "sk8_00",
            model: "Mic_mRailsurf",
            state: Some(1),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: Some(0.55),
            yaw_deg: 35.0,
            usage_note: "4 levels · Teensie Highway & Summit",
        }),
        Char(CharSpec {
            title: "Armaguiddon Shuttle",
            subtitle: "Globox & Rayman's Flying Rocket-Ship (`Mic_mShuttleTower30`)",
            category: Creatures,
            donor: "Tower_30",
            model: "Mic_mShuttleTower30",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.80),
            yaw_deg: 24.0,
            usage_note: "2 levels · Tower_30 & Ship Minigame",
        }),
        Char(CharSpec {
            title: "Armored Ship (Razorfly)",
            subtitle: "Globox & Rayman's Final-Battle Armored Gunship (`Mic_mRazorFly`)",
            category: Creatures,
            donor: "Tower_30",
            model: "Mic_mRazorFly",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.85),
            yaw_deg: 22.0,
            usage_note: "4 levels · Tower_30, Tower_40 & lept_15",
        }),
        Char(CharSpec {
            title: "Giant Rolling Snowball",
            subtitle: "Colossal Avalanche Boulder (`SET_mGenSnowBall`)",
            category: Creatures,
            donor: "Sea_10",
            model: "SET_mGenSnowBall",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Summit & Looming Sea",
        }),
        Char(CharSpec {
            title: "Knaaren Gong",
            subtitle: "Sculpted 3D Hammered Oxidized Bronze Acoustic Gong & Braided Ropes (OptiX Cycles PBR)",
            category: Props,
            donor: "Knaar_10",
            model: "ODA_mGong",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "2 levels · Desert of the Knaaren",
        }),
        Char(CharSpec {
            title: "Razoff's Spiked Mine",
            subtitle: "Sculta Hammered Cast-Pewter Sea-Mine & 8 Forged Barbed Harpoon Spikes · 1024 PBR",
            category: Props,
            donor: "Swamp_50",
            model: "NIN_m_MineRazoff",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.80),
            yaw_deg: 0.0,
            usage_note: "3 levels · Razoff & Tower_40",
        }),
        Static(StaticSpec {
            title: "Mansion Gothic Candelabra",
            subtitle: "Sculta 3-Arm Wrought-Iron Pedestal, Triangular Drip Pans & Dripping Beeswax · 1024 PBR",
            category: Props,
            donor: "Swamp_50",
            tex_substr: "maraisbego/mar_candel",
            hover_z: None,
            usage_note: "2 levels · 9+ Razoff's Mansion floor candelabra",
        }),

        // =====================================================================
        // 5. ICONIC BOSSES (Ordered human-scale -> colossal so medium bosses sit side-by-side cleanly!)
        // =====================================================================
        Char(CharSpec {
            title: "Bégoniax",
            subtitle: "Loop-Subdivided Swamp Witch + Sculpted 3D Copper Cauldron Hat & Forged Pitchfork (OptiX PBR)",
            category: Bosses,
            donor: "Swamp_60",
            model: "SET_mBego",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Swamp_60 · Bog of Murk Boss",
        }),
        Char(CharSpec {
            title: "Count Razoff",
            subtitle: "Loop-Subdivided Hunter Boss + Sculpted 3D Victorian Sniper Rifle & Brass Scope (OptiX PBR)",
            category: Bosses,
            donor: "Swamp_50",
            model: "NIN_m_Razoff",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "3 levels · Razoff's Mansion Boss",
        }),
        Char(CharSpec {
            title: "Horrible Machine (Boss Fly)",
            subtitle: "Flying Hoodlum Mechanical Wasp-Bomb Drone (`SET_mTwinBF`)",
            category: Bosses,
            donor: "Knaar_70",
            model: "SET_mTwinBF",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: Some(0.95),
            yaw_deg: 18.0,
            usage_note: "3 levels · Desert, Summit & Tower",
        }),
        Char(CharSpec {
            title: "Xowar (Secret Monster)",
            subtitle: "Hidden Tower of the Leptys Secret Room Creature",
            category: Bosses,
            donor: "Tower_40",
            model: "YAM_mBestXowar",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Tower_40 · Legendary Secret Easter Egg",
        }),
        Char(CharSpec {
            title: "Reflux (Knaaren Champion)",
            subtitle: "Loop-Subdivided Arena Champion + Sculpted 3D Leptys Sceptre & Glowing Orb (OptiX PBR)",
            category: Bosses,
            donor: "Knaar_60",
            model: "LAU_mRefluxPremier",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Knaar_60 · Knaaren Arena Boss",
        }),
        Char(CharSpec {
            title: "Giant Crane Hand (Mano)",
            subtitle: "Massive Mechanical Rescue & Dungeon Crane (`ODA_ENV_Mano`)",
            category: Bosses,
            donor: "Swamp_60",
            model: "ODA_ENV_Mano",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 18.0,
            usage_note: "4 levels · Intro, Swamp & Looming Sea",
        }),
        Char(CharSpec {
            title: "Master Kaag",
            subtitle: "Clearleaf Forest Mechanical Stomping Walker Boss",
            category: Bosses,
            donor: "Wood_50",
            model: "LAU_mMastercagSnipe",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0, 12]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Wood_50 · Clearleaf Forest Boss",
        }),
        Char(CharSpec {
            title: "Reflux (Leptys Final — Tower)",
            subtitle: "Loop-Subdivided Mutated Giant + Sculpted 3D Leptys Sceptre & Glowing Orb (OptiX PBR)",
            category: Bosses,
            donor: "Tower_40",
            model: "YAM_mRefluxTow40",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[1, 13]),
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "Tower_40 · Final Boss Phases 1–3",
        }),
        Char(CharSpec {
            title: "Hoodlum Warship (Subcag)",
            subtitle: "Colossal Armored Hoodlum Battleship & Submarine (`NIK_mSubcagSea10`)",
            category: Titans,
            donor: "Sea_10",
            model: "NIK_mSubcagSea10",
            state: Some(0),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 24.0,
            usage_note: "2 levels · Looming Sea & Moor",
        }),
        Char(CharSpec {
            title: "Reflux (Winged Leptys — Finale)",
            subtitle: "Final Aerial Battle Winged Leptys Reflux",
            category: Titans,
            donor: "lept_15",
            model: "NIN_m_RefluxLept15",
            state: Some(0),
            frame: 0.0,
            keep_objects: Some(&[0, 1]),
            hover_z: Some(1.0),
            yaw_deg: 0.0,
            usage_note: "lept_15 · Final Boss Aerial Phase",
        }),
        Char(CharSpec {
            title: "Céloche",
            subtitle: "Colossal Amphibious Mechanical Tripod Submarine Boss",
            category: Titans,
            donor: "moor_19",
            model: "SET_mCeloche",
            state: Some(1),
            frame: 0.0,
            keep_objects: None,
            hover_z: None,
            yaw_deg: 0.0,
            usage_note: "moor_19 · Land of the Livid Dead Boss",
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

/// Generates a crisp 1024×1024 upper-tier Height Measurement Wall texture spanning
/// `16.0 m` wide × `16.0 m` tall (`z_lo_m .. z_lo_m + 16`) so the tall backdrop wall
/// behind giant bosses stays calm and moiré-free from a distance while displaying bold,
/// legible real-meter elevation bars (`5M`, `10M`, `15M`, `20M`, ..., `75M`).
fn bake_upper_height_wall_texture(z_lo_m: usize) -> Image {
    const S: usize = 1024;
    const SPAN_M: usize = 16;
    let mut rgba = vec![255u8; S * S * 4];
    let px_per_m = S / SPAN_M; // 64 px = 1.0 m (both X and Z!)
    let px_per_4m_x = px_per_m * 4; // 256 px = 4.0 m horizontally

    for y in 0..S {
        let h_px = (S - 1) - y;
        let m_from_bot = h_px / px_per_m;
        let abs_m = z_lo_m + m_from_bot;
        let mod_1m = h_px % px_per_m;
        let dist_1m = mod_1m.min(px_per_m - mod_1m);
        let nearest_m = z_lo_m + (h_px + px_per_m / 2) / px_per_m;
        let is_10m = nearest_m % 10 == 0;
        let is_5m = nearest_m % 5 == 0;

        for x in 0..S {
            let mod_x = x % px_per_4m_x;
            let dist_x = mod_x.min(px_per_4m_x - mod_x);
            let grain = (hash_px(x as u32, y as u32) - 0.5) * 3.0;
            // Calm 5 m tonal slate bands (no dense Venetian-blind moiré from afar!)
            let base = if (abs_m / 5) & 1 == 0 { 52.0 } else { 58.0 };
            let mut r = base + grain;
            let mut g = base + 5.0 + grain;
            let mut b = base + 14.0 + grain;

            // Subtle vertical 4 m architectural column seams
            if dist_x <= 2 {
                r += 14.0;
                g += 16.0;
                b += 20.0;
            }
            // Faint horizontal 1 m measurement ticks (subtle so they never shimmer!)
            if dist_1m <= 1 {
                r += 14.0;
                g += 16.0;
                b += 20.0;
            }
            // Bold safety-orange 5 m & extra-bold 10 m major elevation bars
            if is_10m && dist_1m <= 5 {
                r = 244.0;
                g = 144.0;
                b = 42.0;
            } else if is_5m && dist_1m <= 3 {
                r = 224.0;
                g = 134.0;
                b = 46.0;
            }

            let idx = (y * S + x) * 4;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }

    // Stamp large, crisp elevation labels at every 5 m (`5M, 10M, 15M, 20M, ...`) across two 8 m columns
    for rel_m in 0..=SPAN_M {
        let abs_m = z_lo_m + rel_m;
        if abs_m % 5 != 0 {
            continue;
        }
        let y_line = S.saturating_sub(rel_m * px_per_m);
        let scale = if abs_m % 10 == 0 { 7usize } else { 6usize };
        let text_h = 7 * scale;
        if y_line < text_h + 10 || y_line > S.saturating_sub(4) {
            continue;
        }
        let txt = format!("{abs_m}M");
        let col = if abs_m % 10 == 0 { [255u8, 186, 76] } else { [224u8, 232, 244] };
        let y_txt = y_line.saturating_sub(text_h + 8);
        for &x_off in &[28usize, S / 2 + 28] {
            stamp_text(&mut rgba, S, S, x_off, y_txt, scale, &txt, col);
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
        skin_layer1: Vec::new(),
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

    // Neutral studio daylight sky & gentle horizon mist (wide range so multi-row showroom & titans stay crisp)
    out.environment = Environment::studio(Fog {
        color: [0.76, 0.82, 0.89],
        background: [0.64, 0.75, 0.88],
        near: 220.0,
        far: 540.0,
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

    // Group catalog requirements by case-normalized donor level so each `.lvl` is opened ONCE!
    let mut donor_order: Vec<(String, &'static str)> = Vec::new();
    let mut donor_seen: HashSet<String> = HashSet::new();
    let mut donor_char_reqs: HashMap<String, Vec<(&'static str, Option<&'static str>)>> = HashMap::new();
    let mut donor_needs_static: HashSet<String> = HashSet::new();
    for entry in &catalog {
        let donor_raw = match entry {
            ShowcaseEntry::Char(c) => {
                let dkey = c.donor.to_ascii_lowercase();
                let list = donor_char_reqs.entry(dkey).or_default();
                let key = (c.model, None);
                if !list.iter().any(|&(m, s)| m.eq_ignore_ascii_case(key.0) && s == key.1) {
                    list.push(key);
                }
                c.donor
            }
            ShowcaseEntry::CharWithSkin(c, skin) => {
                let dkey = c.donor.to_ascii_lowercase();
                let list = donor_char_reqs.entry(dkey).or_default();
                let key = (c.model, Some(*skin));
                if !list.iter().any(|&(m, s)| m.eq_ignore_ascii_case(key.0) && s == key.1) {
                    list.push(key);
                }
                c.donor
            }
            ShowcaseEntry::CharWithSuit(c, skin, _) => {
                let dkey = c.donor.to_ascii_lowercase();
                let list = donor_char_reqs.entry(dkey).or_default();
                let key = (c.model, *skin);
                if !list.iter().any(|&(m, s)| m.eq_ignore_ascii_case(key.0) && s == key.1) {
                    list.push(key);
                }
                c.donor
            }
            ShowcaseEntry::Static(s) => {
                donor_needs_static.insert(s.donor.to_ascii_lowercase());
                s.donor
            }
        };
        let dkey = donor_raw.to_ascii_lowercase();
        if donor_seen.insert(dkey.clone()) {
            donor_order.push((dkey, donor_raw));
        }
    }

    // Load each donor level once: merge filtered characters into `out.characters` and
    // cache static geometry / levels for any static prop entries.
    let mut merged_models: HashMap<(String, String, Option<&'static str>), usize> = HashMap::new();
    let mut donor_levels: HashMap<String, (Level, Option<StaticGeometry>)> = HashMap::new();

    for (donor_idx, (donor_key, donor_name)) in donor_order.iter().enumerate() {
        let Ok(level) = Level::load(dir, donor_name) else {
            log::warn!("dev playground: donor level {donor_name} unavailable, skipping");
            continue;
        };
        if let Some(wanted_reqs) = donor_char_reqs.get(donor_key) {
            if let Ok(mut chars) = Characters::read(&level) {
                let tex_paths: HashMap<Ptr, String> = level
                    .textures()
                    .map(|t| (t.at, t.archive_path().to_ascii_lowercase()))
                    .collect();
                let mut picked_keys: Vec<(String, Option<&'static str>)> = Vec::new();
                let mut kept_chars = Vec::new();
                let mut kept_mesh_ptrs: HashSet<Ptr> = HashSet::new();
                let mut next_synth_off: u32 = 0x7100_0000;

                for &(req_model, req_skin) in wanted_reqs {
                    let Some(template_ch) = chars.characters.iter().find(|ch| {
                        level
                            .scene
                            .nodes
                            .get(ch.node)
                            .and_then(|n| n.character.as_ref())
                            .and_then(|ci| ci.model.as_deref())
                            .is_some_and(|m| m.eq_ignore_ascii_case(req_model))
                    }) else {
                        continue;
                    };
                    let mut ch = template_ch.clone();
                    if let Some(target_tex) = req_skin {
                        if let Some(target_ptr) = level
                            .textures()
                            .find(|t| t.archive_path().eq_ignore_ascii_case(target_tex))
                            .map(|t| t.at)
                        {
                            let mut remapped_meshes: HashMap<Ptr, Ptr> = HashMap::new();
                            let mut remap_entry = |entry: &mut r3_data::level::character::ObjectEntry| {
                                if let Some(&new_p) = remapped_meshes.get(&entry.mesh) {
                                    entry.mesh = new_p;
                                    return;
                                }
                                let Some(orig_mesh) = chars.meshes.get(&entry.mesh) else { return };
                                // Check whether any material on this mesh references `target_tex` in
                                // layer 0 or its skin animation list (e.g. `YAM_M_CagouSnipeBase` obj[16]).
                                let matches_skin = orig_mesh.parts.iter().any(|p| {
                                    p.material
                                        .and_then(|mp| chars.materials.get(&mp))
                                        .is_some_and(|mat| {
                                            mat.layers.iter().any(|l| {
                                                tex_paths.get(&l.texture).is_some_and(|tp| tp.eq_ignore_ascii_case(target_tex))
                                            }) || mat.animation.iter().any(|&(ap, _)| {
                                                ap.and_then(|p| tex_paths.get(&p))
                                                    .is_some_and(|tp| tp.eq_ignore_ascii_case(target_tex))
                                            })
                                        })
                                });
                                if !matches_skin {
                                    return;
                                }
                                let mut cloned_mesh = orig_mesh.clone();
                                for part in &mut cloned_mesh.parts {
                                    let Some(mp) = part.material else { continue };
                                    let Some(orig_mat) = chars.materials.get(&mp) else { continue };
                                    let mut cloned_mat = orig_mat.clone();
                                    if let Some(l0) = cloned_mat.layers.first_mut() {
                                        l0.texture = target_ptr;
                                    }
                                    cloned_mat.animation.clear();
                                    let new_mat_ptr = Ptr { file: mp.file, offset: next_synth_off };
                                    next_synth_off = next_synth_off.wrapping_add(16);
                                    cloned_mat.at = new_mat_ptr;
                                    chars.materials.insert(new_mat_ptr, cloned_mat);
                                    part.material = Some(new_mat_ptr);
                                }
                                let new_mesh_ptr = Ptr { file: entry.mesh.file, offset: next_synth_off };
                                next_synth_off = next_synth_off.wrapping_add(16);
                                chars.meshes.insert(new_mesh_ptr, cloned_mesh);
                                remapped_meshes.insert(entry.mesh, new_mesh_ptr);
                                entry.mesh = new_mesh_ptr;
                            };
                            for entry in ch.objects.iter_mut().flatten() {
                                remap_entry(entry);
                            }
                            for tbl in ch.object_tables.values_mut() {
                                for entry in tbl.objects.iter_mut().flatten() {
                                    remap_entry(entry);
                                }
                            }
                        }
                    }
                    for entry in ch.objects.iter().flatten() {
                        kept_mesh_ptrs.insert(entry.mesh);
                    }
                    for tbl in ch.object_tables.values() {
                        for entry in tbl.objects.iter().flatten() {
                            kept_mesh_ptrs.insert(entry.mesh);
                        }
                    }
                    picked_keys.push((req_model.to_ascii_lowercase(), req_skin));
                    kept_chars.push(ch);
                }
                if !kept_chars.is_empty() {
                    chars.characters = kept_chars;
                    chars.meshes.retain(|ptr, _| kept_mesh_ptrs.contains(ptr));
                    let donor_scene = CharacterSceneData::build_with_rework(&level, chars, &mut out, modern, mesh_rework, resolve);
                    let new_indices = out.characters.merge_donor((donor_idx + 1) as u32, donor_scene);
                    for ((mname, skin), idx) in picked_keys.into_iter().zip(new_indices) {
                        merged_models.insert((donor_key.clone(), mname, skin), idx);
                    }
                }
            }
        }
        if donor_needs_static.contains(donor_key) {
            let geo = StaticGeometry::read(&level).ok();
            donor_levels.insert(donor_key.clone(), (level, geo));
        }
    }

    out.characters.set_lighting(Lighting::studio());

    // =========================================================================
    // Pass 1: Measure every showcase entry and bucket into its showroom row
    //         (6 compact, scale-matched rows so the map never gets too wide!)
    // =========================================================================
    enum MeasuredKind<'a> {
        Char {
            spec: &'a CharSpec,
            model_idx: usize,
            hidden: Option<Arc<HashSet<i16>>>,
            swaps: &'static [(u16, u16)],
            rot_z: Mat4,
            tris_orig: usize,
            tris_mod: usize,
            status: UpgradeStatus,
            content_hash: u32,
        },
        Static {
            spec: &'a StaticSpec,
            donor_key: String,
            best_ptr: Ptr,
            tex_name: String,
            hash: u32,
        },
    }

    struct MeasuredBay<'a> {
        kind: MeasuredKind<'a>,
        lo: Vec3,
        hi: Vec3,
        size: Vec3,
        target_bottom_z: f32,
        half_x: f32,
        half_y: f32,
        top_z: f32,
        inspect_dist: f32,
    }

    const NUM_ROWS: usize = 6;
    let mut row_buckets: [Vec<MeasuredBay<'_>>; NUM_ROWS] = std::array::from_fn(|_| Vec::new());

    for entry in &catalog {
        match entry {
            ShowcaseEntry::Char(spec)
            | ShowcaseEntry::CharWithSkin(spec, _)
            | ShowcaseEntry::CharWithSuit(spec, _, _) => {
                let (skin_key, swaps): (Option<&'static str>, &'static [(u16, u16)]) = match entry {
                    ShowcaseEntry::CharWithSkin(_, s) => (Some(*s), &[]),
                    ShowcaseEntry::CharWithSuit(_, s, sw) => (*s, *sw),
                    _ => (None, &[]),
                };
                let key = (spec.donor.to_ascii_lowercase(), spec.model.to_ascii_lowercase(), skin_key);
                let Some(&model_idx) = merged_models.get(&key) else {
                    continue;
                };
                let hidden = spec.keep_objects.and_then(|keep| {
                    let st = spec.state?;
                    let set = out.characters.hidden_channels_except_objects(model_idx, st, spec.frame, keep);
                    (!set.is_empty()).then(|| Arc::new(set))
                });
                let rot_z = Mat4::from_rotation_z(spec.yaw_deg.to_radians());
                let mut probe_rt = out.characters.runtime_for_model(model_idx, spec.state, spec.frame, rot_z, hidden.clone());
                probe_rt.set_object_swaps(swaps);
                let (bounds_mod, tris_mod) = out.characters.measure_pose(&[probe_rt.clone()], Vec3::new(0.0, -5.0, 1.5), true, true);
                let (bounds_orig, tris_orig) = out.characters.measure_pose(&[probe_rt.clone()], Vec3::new(0.0, -5.0, 1.5), false, false);
                let Some((lo, hi)) = bounds_mod.or(bounds_orig) else {
                    continue;
                };
                let size = (hi - lo).max(Vec3::splat(0.15));
                let target_bottom_z = spec.hover_z.unwrap_or(0.015);
                let half_x = (size.x * 0.5 + 0.65).max(1.6);
                let half_y = size.y * 0.5;
                let top_z = target_bottom_z + size.z;
                let inspect_dist = (size.x.max(size.y).max(size.z) * 1.75).clamp(2.35, 86.0);
                let (has_builtin, has_external, content_hash) = out.characters.inspect_runtime_upgrade(&probe_rt);
                let status = if has_external {
                    UpgradeStatus::CustomObj
                } else if has_builtin {
                    UpgradeStatus::BuiltIn
                } else {
                    UpgradeStatus::Original2003
                };
                row_buckets[spec.category.row_index()].push(MeasuredBay {
                    kind: MeasuredKind::Char {
                        spec,
                        model_idx,
                        hidden,
                        swaps,
                        rot_z,
                        tris_orig,
                        tris_mod,
                        status,
                        content_hash,
                    },
                    lo,
                    hi,
                    size,
                    target_bottom_z,
                    half_x,
                    half_y,
                    top_z,
                    inspect_dist,
                });
            }
            ShowcaseEntry::Static(spec) => {
                let donor_key = spec.donor.to_ascii_lowercase();
                let Some((level, Some(geo))) = donor_levels.get(&donor_key) else { continue };
                // Pick the most compact standalone prop mesh matching `tex_substr` (avoiding giant merged room walls!)
                let mut best_static: Option<((usize, usize, u32, u32), Ptr, &r3_data::level::geometry::Mesh, String, Vec3, Vec3)> = None;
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
                    if max_dim > 9.8 || max_dim < 0.2 {
                        continue;
                    }
                    let prefers_builtin = super::industrial_props::is_standalone_factory_floor_switch(m, &tex)
                        || super::industrial_props::is_standalone_mountain_lantern(m, &tex)
                        || super::vortex_screw::detect_standalone_vortex_screw(m, &tex).is_some()
                        || super::action_props::is_standalone_mansion_candelabra(m, &tex);
                    let score = (if prefers_builtin { 0usize } else { 1usize }, tris, (max_dim * 100.0) as u32, ptr.offset);
                    if best_static.as_ref().is_none_or(|b| score < b.0) {
                        best_static = Some((score, ptr, m, tex, lo, hi));
                    }
                }
                let Some((_, best_ptr, mesh, tex_name, lo, hi)) = best_static else { continue };
                let hash = crate::rework_mesh::mesh_content_hash(level, mesh, &geo.materials);
                let size = (hi - lo).max(Vec3::splat(0.15));
                let target_bottom_z = spec.hover_z.unwrap_or(0.015);
                let half_x = (size.x * 0.5 + 0.65).max(1.6);
                let half_y = size.y * 0.5;
                let top_z = target_bottom_z + size.z;
                let inspect_dist = (size.x.max(size.y).max(size.z) * 1.95).clamp(2.5, 8.6);
                row_buckets[spec.category.row_index()].push(MeasuredBay {
                    kind: MeasuredKind::Static { spec, donor_key, best_ptr, tex_name, hash },
                    lo,
                    hi,
                    size,
                    target_bottom_z,
                    half_x,
                    half_y,
                    top_z,
                    inspect_dist,
                });
            }
        }
    }

    // =========================================================================
    // Pass 2: Compute exact per-row Y aisles, backdrop walls, and place bays!
    //         Each row starts cleanly at `x = 0.0` with its own height-ruler
    //         wall right behind its models, and enough aisle clearance that
    //         every bay's inspect camera sits strictly in front of the prior wall.
    // =========================================================================
    struct RowLayout {
        wall_y: f32,
        wall_h: f32,
        x_min: f32,
        x_max: f32,
    }

    let mut row_layouts: Vec<RowLayout> = Vec::new();
    let mut pad_placements: Vec<(f32, f32, f32, UpgradeStatus)> = Vec::new();
    let mut prev_wall_y = 0.0f32;
    let mut bay_idx = 0usize;

    for (row_idx, bays) in row_buckets.into_iter().enumerate() {
        if bays.is_empty() {
            continue;
        }
        let mut bay_xs = Vec::with_capacity(bays.len());
        let mut cursor_x = 0.0f32;
        let mut prev_half_x = 1.6f32;
        let mut max_half_y = 1.5f32;
        let mut max_top_z = 2.0f32;
        let mut max_dist = 3.5f32;

        for (i, b) in bays.iter().enumerate() {
            let bx = if i == 0 {
                0.0
            } else {
                cursor_x + (prev_half_x + b.half_x + 0.6).max(BAY_SPACING)
            };
            cursor_x = bx;
            prev_half_x = b.half_x;
            bay_xs.push(bx);
            max_half_y = max_half_y.max(b.half_y);
            max_top_z = max_top_z.max(b.top_z);
            max_dist = max_dist.max(b.inspect_dist);
        }

        let row_y = if row_layouts.is_empty() {
            0.0
        } else {
            ((prev_wall_y + max_dist.max(max_half_y + 6.0) + 5.0) * 0.5).ceil() * 2.0
        };
        let wall_y = ((row_y + max_half_y + 2.5).max(row_y + 3.5) * 0.5).ceil() * 2.0;
        let wall_h = if max_top_z <= 3.6 {
            4.0
        } else {
            ((max_top_z + 1.8) * 0.5).ceil() * 2.0
        };
        prev_wall_y = wall_y;

        let row_x_min = -(bays[0].half_x + 6.0).ceil().max(8.0);
        let row_x_max = (cursor_x + prev_half_x + 8.0).ceil();
        row_layouts.push(RowLayout { wall_y, wall_h, x_min: row_x_min, x_max: row_x_max });

        let display_row = row_idx + 1;
        for (b, bay_x) in bays.into_iter().zip(bay_xs) {
            let cx = (b.lo.x + b.hi.x) * 0.5;
            let cy = (b.lo.y + b.hi.y) * 0.5;
            let offset = Vec3::new(bay_x - cx, row_y - cy, b.target_bottom_z - b.lo.z);
            let focus = Vec3::new(bay_x, row_y, b.target_bottom_z + b.size.z * 0.5);
            let dist = b.inspect_dist;

            match b.kind {
                MeasuredKind::Char { spec, model_idx, hidden, swaps, rot_z, tris_orig, tris_mod, status, content_hash } => {
                    let base_transform = Mat4::from_translation(offset) * rot_z;
                    let mut placed_rt = out.characters.runtime_for_model(model_idx, spec.state, spec.frame, base_transform, hidden);
                    placed_rt.set_object_swaps(swaps);
                    let rt_index = out.dev_showcase_runtimes.len();
                    out.dev_showcase_runtimes.push(placed_rt);

                    let inspect_eye = Vec3::new(bay_x - dist * 0.22, row_y - dist, (focus.z + dist * 0.22).clamp(1.15, 42.0));
                    out.dev_showcase.push(DevShowcaseItem {
                        bay: bay_idx + 1,
                        row: display_row,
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
                        pad_center: Vec3::new(bay_x, row_y, 0.0),
                        focus,
                        size: b.size,
                        top_z: b.top_z,
                        inspect_eye,
                        runtime_index: Some(rt_index),
                        pivot: Vec3::new(bay_x, row_y, focus.z),
                        base_transform,
                    });
                    pad_placements.push((bay_x, row_y, b.half_x.clamp(1.45, 16.0), status));
                    bay_idx += 1;
                }
                MeasuredKind::Static { spec, donor_key, best_ptr, tex_name, hash } => {
                    let Some((level, Some(geo))) = donor_levels.get(&donor_key) else { continue };
                    let Some(mesh) = geo.meshes.get(&best_ptr) else { continue };
                    let rw_static = mesh_rework.load(hash).and_then(|r| r.ok());
                    let is_oil_lamp = super::factory_oil_lamp::is_standalone_factory_oil_lamp(mesh, &tex_name);
                    let lo = b.lo;
                    let hi = b.hi;
                    let raw_size = b.size;
                    let half_x = b.half_x;
                    let top_z = b.top_z;
                    let xform = Mat4::from_translation(offset);
                    let nmat = Mat3::IDENTITY;

                    let mut orig_tris = 0usize;
                    let mut modern_tris = 0usize;
                    let mut has_custom = false;
                    let mut has_builtin = false;

                // In `Fact_22`, each 2003 Factory Oil Lamp is split across TWO meshes: the 60-tri
                // frosted glass globe (`best_ptr`, missing 2 vertical 30° strips) AND ~286 tris of
                // opaque hammered copper reservoir, 2 vertical copper struts filling those slits,
                // and chimney hood baked into the parent room mesh. Pull that companion copper
                // housing around `best_ptr` for Classic / Updated Models OFF so Bay #22 shows the
                // complete, intact 2003 Factory Oil Lamp with zero missing vertical gaps!
                if is_oil_lamp {
                    let lamp_wm = geo
                        .instances
                        .iter()
                        .find(|inst| inst.mesh == best_ptr)
                        .map(|inst| Mat4::from_cols_array_2d(&level.scene.world_transform(inst.node)))
                        .unwrap_or(Mat4::IDENTITY);
                    let lamp_wm_inv = lamp_wm.inverse();
                    let globe_center = (lo + hi) * 0.5;
                    let mut h_mat_slot = None;
                    let h_start = out.vertices.len() as u32;
                    let mut h_lo = Vec3::splat(f32::INFINITY);
                    let mut h_hi = Vec3::splat(f32::NEG_INFINITY);

                    for inst in &geo.instances {
                        if inst.mesh == best_ptr {
                            continue;
                        }
                        let Some(rm) = geo.meshes.get(&inst.mesh) else { continue };
                        let r_tris: usize = rm.parts.iter().map(|p| p.triangles.len()).sum();
                        if r_tris <= 200 {
                            continue;
                        }
                        let room_to_lamp = lamp_wm_inv * Mat4::from_cols_array_2d(&level.scene.world_transform(inst.node));
                        let room_nmat = Mat3::from_mat4(room_to_lamp).inverse().transpose();
                        for rpart in &rm.parts {
                            let rmat = rpart.material.and_then(|p| geo.materials.get(&p));
                            let is_lamp_part = rmat
                                .and_then(|m| m.layers.first())
                                .and_then(|l| TextureInfo::read(&level.memory, l.texture).ok())
                                .is_some_and(|ti| ti.name.to_ascii_lowercase().replace('\\', "/").contains("fac_oillamp"));
                            if !is_lamp_part {
                                continue;
                            }
                            let r_layers: Vec<_> = rmat.map(|m| m.layers.iter().take(2).collect()).unwrap_or_default();
                            for (t, tri) in rpart.triangles.iter().enumerate() {
                                let l0 = room_to_lamp.transform_point3(Vec3::from(rm.vertices[tri[0] as usize]));
                                let l1 = room_to_lamp.transform_point3(Vec3::from(rm.vertices[tri[1] as usize]));
                                let l2 = room_to_lamp.transform_point3(Vec3::from(rm.vertices[tri[2] as usize]));
                                let lc = (l0 + l1 + l2) / 3.0;
                                let r_xy = (lc.x - globe_center.x).hypot(lc.y - globe_center.y);
                                // Keep copper oil reservoir, 2 vertical struts & chimney hood + curled bail (`lo.z-1.15 .. hi.z+0.86`),
                                // trimming the thin ceiling suspension rod above the top hanging ring.
                                if r_xy > 1.25 || lc.z < lo.z - 1.15 || lc.z > hi.z + 0.86 {
                                    continue;
                                }
                                if h_mat_slot.is_none() {
                                    let slot = out.add_material(level, rmat, Some(rm), modern, resolve);
                                    out.materials[slot].cull = false;
                                    out.materials[slot].modern = None;
                                    h_mat_slot = Some(slot);
                                }
                                let p0 = xform.transform_point3(l0);
                                let p1 = xform.transform_point3(l1);
                                let p2 = xform.transform_point3(l2);
                                let face_n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Z);
                                for (c, &vi) in tri.iter().enumerate() {
                                    let lp = room_to_lamp.transform_point3(Vec3::from(rm.vertices[vi as usize]));
                                    let wp = xform.transform_point3(lp);
                                    let vn = rm
                                        .normals
                                        .get(vi as usize)
                                        .map(|&n| (room_nmat * Vec3::from(n)).normalize_or(face_n))
                                        .unwrap_or(face_n);
                                    let mut uvs = [[0.0; 2]; 2];
                                    for (k, layer) in r_layers.iter().enumerate() {
                                        if !rpart.uv_maps.is_empty() {
                                            let map = &rpart.uv_maps[layer.uv_map as usize % rpart.uv_maps.len()];
                                            let [u, v] = rpart.uvs[map[t][c] as usize];
                                            uvs[k] = [u, 1.0 - v];
                                        }
                                    }
                                    let shade = (0.58 + 0.42 * vn.dot(Vec3::new(-0.32, -0.56, 0.76).normalize()).max(0.0)).clamp(0.42, 1.0);
                                    h_lo = h_lo.min(wp);
                                    h_hi = h_hi.max(wp);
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
                        }
                    }
                    let h_end = out.vertices.len() as u32;
                    if let Some(hms) = h_mat_slot.filter(|_| h_end > h_start) {
                        let h_tris = (h_end - h_start) as usize / 3;
                        orig_tris += h_tris;
                        out.draws.push(DrawData {
                            vertices: h_start..h_end,
                            // Empty modern range hides the old copper housing cleanly when Updated Models is ON!
                            modern_vertices: Some(0..0),
                            modern_material: None,
                            node: 0,
                            sector: None,
                            material: hms,
                            center: ((h_lo + h_hi) * 0.5).into(),
                            lo: h_lo.into(),
                            hi: h_hi.into(),
                            plane: None,
                            initially_hidden: false,
                            double_sided: true,
                            is_flame: false,
                            is_cauldron_legacy: false,
                            modern_only: false,
                            reflection_only: false,
                            no_reflection: false,
                            diamond_material: None,
                        });
                        out.triangles += h_tris;
                    }
                }

                for (part_idx, part) in mesh.parts.iter().enumerate() {
                    let material = part.material.and_then(|p| geo.materials.get(&p));
                    let mat_slot = out.add_material(level, material, Some(mesh), modern, resolve);
                    if is_oil_lamp {
                        // Standalone 60-tri frosted glass globe (`alpha ≈ 16..127`): force smooth
                        // translucent `Blend::Alpha` (`weighted = true`, zero 4× MSAA stipple or cutout discard!).
                        out.materials[mat_slot].layer0_op = 0;
                        out.materials[mat_slot].weighted = true;
                        out.materials[mat_slot].cull = false;
                        out.materials[mat_slot].modern = None;
                    }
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
                    if mod_range.is_none() {
                        let static_built = if super::factory_crate::is_standalone_factory_crate(mesh, &tex_name) {
                            Some(super::factory_crate::append_factory_crate_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::factory_oil_lamp::is_standalone_factory_oil_lamp(mesh, &tex_name) {
                            Some(super::factory_oil_lamp::append_factory_oil_lamp_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::switchball::is_standalone_switchball(mesh, &tex_name) {
                            Some(super::switchball::append_switchball_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::wooden_stake::is_standalone_wooden_stake(mesh, &tex_name) {
                            Some(super::wooden_stake::append_wooden_stake_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::industrial_props::is_standalone_factory_floor_switch(mesh, &tex_name) {
                            Some(super::industrial_props::append_factory_floor_switch_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::industrial_props::is_standalone_mountain_lantern(mesh, &tex_name) {
                            Some(super::industrial_props::append_mountain_lantern_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if let Some(biome) = super::vortex_screw::detect_standalone_vortex_screw(mesh, &tex_name) {
                            Some(super::vortex_screw::append_vortex_screw_modern_geometry(
                                &mut out,
                                mesh,
                                biome,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else if super::action_props::is_standalone_mansion_candelabra(mesh, &tex_name) {
                            Some(super::action_props::append_mansion_candelabra_modern_geometry(
                                &mut out,
                                mesh,
                                xform,
                                [0.96, 0.96, 0.96, 1.0],
                            ))
                        } else {
                            None
                        };
                        if let Some((r, mat)) = static_built {
                            modern_tris += (r.end - r.start) as usize / 3;
                            mod_range = Some(r);
                            mod_mat = Some(mat);
                            has_builtin = true;
                        }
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
                    let inspect_eye = Vec3::new(bay_x - dist * 0.22, row_y - dist, (focus.z + dist * 0.24).clamp(1.15, 5.8));

                    out.dev_showcase.push(DevShowcaseItem {
                        bay: bay_idx + 1,
                        row: display_row,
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
                        pad_center: Vec3::new(bay_x, row_y, 0.0),
                        focus,
                        size: raw_size,
                        top_z,
                        inspect_eye,
                        runtime_index: None,
                        pivot: Vec3::new(bay_x, row_y, focus.z),
                        base_transform: xform,
                    });
                    pad_placements.push((bay_x, row_y, half_x.min(3.2).max(1.45), status));
                    bay_idx += 1;
                }
            }
        }
    }

    // Build the BeamNG measurement floor, per-row height-ruler backdrop walls, and pedestal pads!
    let global_x_min = row_layouts.iter().map(|r| r.x_min).fold(-24.0f32, f32::min) - 16.0;
    let global_x_max = row_layouts.iter().map(|r| r.x_max).fold(32.0f32, f32::max) + 24.0;
    let global_y_min = -24.0f32;
    let global_y_max = row_layouts.iter().map(|r| r.wall_y).fold(16.0f32, f32::max) + 16.0;
    let max_wall_h = row_layouts.iter().map(|r| r.wall_h).fold(4.0f32, f32::max);

    // 1. BeamNG Measurement Grid Floor (`1 tile = 2.0 m × 2.0 m` exact!)
    //    Flip V (`-fy * 0.5`) so baked `"1M"` / `"0.5M"` / `"10CM"` labels read right-side-up!
    let tile_step = 16.0f32;
    let mut fx = global_x_min;
    while fx < global_x_max {
        let fx1 = (fx + tile_step).min(global_x_max);
        let mut fy = global_y_min;
        while fy < global_y_max {
            let fy1 = (fy + tile_step).min(global_y_max);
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

    // 2. Per-Row Vertical Height Measurement Backdrop Walls (`y = row.wall_y`, `z = 0..row.wall_h`)
    //    Each row gets a right-sized wall right behind its models so small props have a crisp
    //    0.5 m .. 3.5 m precision ruler directly behind them while tall rows & colossal titans
    //    scale up smoothly in 16 m elevation bands (sharing cached upper-band textures across rows!).
    let mut upper_mats: HashMap<usize, usize> = HashMap::new();
    for rl in &row_layouts {
        let wall_x0 = rl.x_min;
        let wall_x1 = rl.x_max;
        let wall_y = rl.wall_y;
        let mut wx = wall_x0;
        while wx < wall_x1 {
            let wx1 = (wx + 16.0).min(wall_x1);
            let u0 = (wx - wall_x0) / 4.0;
            let u1 = (wx1 - wall_x0) / 4.0;
            push_quad(
                &mut out,
                wall_mat,
                [
                    (Vec3::new(wx, wall_y, 0.0), [u0, 1.0]),
                    (Vec3::new(wx1, wall_y, 0.0), [u1, 1.0]),
                    (Vec3::new(wx1, wall_y, 4.0), [u1, 0.0]),
                    (Vec3::new(wx, wall_y, 4.0), [u0, 0.0]),
                ],
                -Vec3::Y,
                [0.96, 0.96, 0.96, 1.0],
            );
            if let Some(last) = out.draws.last_mut() {
                last.double_sided = true;
            }
            wx = wx1;
        }

        if rl.wall_h > 4.0 {
            let upper_bands = ((rl.wall_h - 4.0) / 16.0).ceil() as usize;
            for band in 0..upper_bands {
                let z0_m = 4 + band * 16;
                let z0 = z0_m as f32;
                let z1 = (z0 + 16.0).min(rl.wall_h);
                if z1 <= z0 + 0.05 {
                    break;
                }
                let v_top = 1.0 - (z1 - z0) / 16.0;
                let upper_mat = *upper_mats.entry(z0_m).or_insert_with(|| {
                    register_dev_material(
                        &mut out,
                        &format!("procedural/dev_height_wall_{z0_m}_{}.gf", z0_m + 16),
                        bake_upper_height_wall_texture(z0_m),
                        true,
                        false,
                    )
                });
                let mut ux = wall_x0;
                while ux < wall_x1 {
                    let ux1 = (ux + 32.0).min(wall_x1);
                    let u0 = (ux - wall_x0) / 16.0;
                    let u1 = (ux1 - wall_x0) / 16.0;
                    push_quad(
                        &mut out,
                        upper_mat,
                        [
                            (Vec3::new(ux, wall_y, z0), [u0, 1.0]),
                            (Vec3::new(ux1, wall_y, z0), [u1, 1.0]),
                            (Vec3::new(ux1, wall_y, z1), [u1, v_top]),
                            (Vec3::new(ux, wall_y, z1), [u0, v_top]),
                        ],
                        -Vec3::Y,
                        [0.96, 0.96, 0.96, 1.0],
                    );
                    if let Some(last) = out.draws.last_mut() {
                        last.double_sided = true;
                    }
                    ux = ux1;
                }
            }
        }
    }

    // 3. Flush Inspection Bay Pedestal Pads with status color bars across all rows
    for &(px, py, pad_half, status) in &pad_placements {
        let mat = match status {
            UpgradeStatus::BuiltIn => pad_upgraded_mat,
            UpgradeStatus::CustomObj => pad_custom_mat,
            UpgradeStatus::Original2003 => pad_pending_mat,
        };
        push_quad(
            &mut out,
            mat,
            [
                (Vec3::new(px - pad_half, py - pad_half, 0.008), [0.0, 1.0]),
                (Vec3::new(px + pad_half, py - pad_half, 0.008), [1.0, 1.0]),
                (Vec3::new(px + pad_half, py + pad_half, 0.008), [1.0, 0.0]),
                (Vec3::new(px - pad_half, py + pad_half, 0.008), [0.0, 0.0]),
            ],
            Vec3::Z,
            [0.96, 0.96, 0.96, 1.0],
        );
    }

    out.bounds = Some((
        Vec3::new(global_x_min, global_y_min, -1.0),
        Vec3::new(global_x_max, global_y_max, max_wall_h + 12.0),
    ));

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
        if std::env::var_os("DUMP_DEV_BAYS").is_some() {
            for b in &data.dev_showcase {
                eprintln!(
                    "BAY #{:3} | R{} | {:34} | {:10} | {:24} | orig={:5} mod={:5} | sz={:.2}x{:.2}x{:.2} | {:?}",
                    b.bay, b.row, b.title, b.donor_level, b.internal_name,
                    b.orig_tris, b.modern_tris, b.size.x, b.size.y, b.size.z, b.status
                );
            }
        }
        assert!(data.dev_showcase.len() >= 100, "expected full multi-row Rayman 3 model roster, got {}", data.dev_showcase.len());
        let upgraded_count = data.dev_showcase.iter().filter(|i| i.status == UpgradeStatus::BuiltIn).count();
        assert!(upgraded_count >= 25, "expected remastered props, weapons, vehicles, critters & Loop-subdiv PBR heroes upgraded, got {upgraded_count}");
        for expected in [
            "Heavy Metal Fist",
            "LockJaw Claw",
            "Vortex Tornado Fist",
            "Red Lum",
            "LockJaw Grapple Ring",
            "Golden Teensie Key",
            "Hoodboom Bomb Bottle",
            "Rayman's Shoe Kart",
            "Ice-Block Globox",
            "Forest Teensie (Freed)",
            "Murfy",
            "André (Dark Lum Chief)",
            "Hoodmonger (Standard)",
            "Hoodmonger Officer (Elite)",
            "Hoodmonger Soldier",
            "Hoodmonger (Leptys L15)",
            "Ludivine Fairy",
            "Grim Keeper (Bouclius)",
            "Knaaren Shadow Spirit",
            "Mansion Mouse",
            "Flabar (Secret Monster)",
            "Glute (Secret Critter)",
            "Armored Ship (Razorfly)",
            "Giant Crane Hand (Mano)",
            "Master Kaag",
            "Bégoniax",
            "Count Razoff",
            "Hoodlum Warship (Subcag)",
            "Céloche",
            "Reflux (Knaaren Champion)",
            "Xowar (Secret Monster)",
        ] {
            assert!(
                data.dev_showcase.iter().any(|i| i.title == expected),
                "expected Dev Playground bay {expected:?} to be present"
            );
        }
        // Verify Open Can excludes the 38 m light beam so its bounding box stays compact (~1 m)
        let open_can = data.dev_showcase.iter().find(|i| i.title.contains("Open Lid")).expect("Open Lid bay");
        assert!(open_can.size.z < 2.0, "Open Lid bay should exclude tall beam billboard, got size={:?}", open_can.size);
        // Verify updated_models=true vs false toggles geometry live on upgraded models
        let (_, tris_on) = data.characters.measure_pose(&data.dev_showcase_runtimes, Vec3::new(5.0, -6.0, 2.0), true, true);
        let (_, tris_off) = data.characters.measure_pose(&data.dev_showcase_runtimes, Vec3::new(5.0, -6.0, 2.0), true, false);
        let (_, tris_classic) = data.characters.measure_pose(&data.dev_showcase_runtimes, Vec3::new(5.0, -6.0, 2.0), false, false);
        assert_ne!(tris_on, tris_off, "toggling updated_models must swap upgraded geometry live");
        assert!(
            tris_on > tris_classic + 5_000 && tris_on < 490_000,
            "updated_models=true ({tris_on} tris) must upgrade over classic ({tris_classic} tris) while staying performance-lean!"
        );

        // Verify multi-row layout: 6 distinct parallel rows, compact horizontal width per row,
        // consistent `pad_center.y` within each row, zero camera/wall occlusion, and exact
        // `pick_bay_for_camera` selection for EVERY single bay across ALL rows!
        let mut row_ys: std::collections::BTreeMap<usize, f32> = Default::default();
        let mut row_max_x: std::collections::BTreeMap<usize, f32> = Default::default();
        for (i, bay) in data.dev_showcase.iter().enumerate() {
            if let Some(&ry) = row_ys.get(&bay.row) {
                assert!(
                    (bay.pad_center.y - ry).abs() < 1e-4,
                    "bay #{} ({}) must share row {} y={ry}, got {:?}",
                    bay.bay, bay.title, bay.row, bay.pad_center
                );
            } else {
                row_ys.insert(bay.row, bay.pad_center.y);
            }
            let mx = row_max_x.entry(bay.row).or_insert(0.0);
            *mx = mx.max(bay.pad_center.x);

            let dir = (bay.focus - bay.inspect_eye).normalize_or(Vec3::Y);
            assert!(dir.y > 0.2, "bay #{} ({}) inspect camera must face +Y toward pedestal", bay.bay, bay.title);
            let picked = pick_bay_for_camera(bay.inspect_eye, dir, &data.dev_showcase);
            assert_eq!(
                picked,
                Some(i),
                "bay #{} ({}) on row {} resolved to {:?} instead of itself!",
                bay.bay,
                bay.title,
                bay.row,
                picked.map(|p| &data.dev_showcase[p].title)
            );
        }
        assert_eq!(row_ys.len(), 6, "expected 6 multi-row showroom aisles, got {row_ys:?}");
        // Non-titan rows (rows 1..=5) must stay compact horizontally (< 220 m wide, vs 560+ m in single row!)
        for r in 1..=5 {
            assert!(
                row_max_x[&r] < 220.0,
                "row {r} should stay compact horizontally, got max_x={:.1}",
                row_max_x[&r]
            );
        }
        // Verify Factory Oil Lamp bay includes the full 2003 copper housing + frosted glass globe (~346 tris)
        let oil_lamp = data.dev_showcase.iter().find(|i| i.title == "Factory Oil Lamp").expect("Factory Oil Lamp bay");
        assert!(
            oil_lamp.orig_tris >= 300,
            "Factory Oil Lamp classic model must include companion 2003 copper housing + glass globe, got {} tris",
            oil_lamp.orig_tris
        );
        // Verify every row has a height-ruler backdrop wall strictly behind its deepest model
        // and rising above its tallest model, AND strictly behind the next row's inspect cameras!
        let wall_draws: Vec<_> = data
            .draws
            .iter()
            .filter(|d| data.textures[data.materials[d.material].layers[0].texture].path.contains("dev_height_wall"))
            .collect();
        let mut prev_wall_y: Option<f32> = None;
        for (&row, &ry) in &row_ys {
            let row_bays: Vec<_> = data.dev_showcase.iter().filter(|b| b.row == row).collect();
            let max_half_y = row_bays.iter().map(|b| b.size.y * 0.5).fold(0.0f32, f32::max);
            let max_top_z = row_bays.iter().map(|b| b.top_z).fold(0.0f32, f32::max);
            if let Some(pwy) = prev_wall_y {
                for b in &row_bays {
                    assert!(
                        b.inspect_eye.y > pwy + 1.0,
                        "row {row} bay {} inspect_eye.y={:.1} must clear previous row wall_y={pwy:.1}",
                        b.title, b.inspect_eye.y
                    );
                }
            }
            let next_ry = row_ys.get(&(row + 1)).copied().unwrap_or(f32::INFINITY);
            let row_walls: Vec<_> = wall_draws.iter().filter(|d| d.lo[1] > ry && d.lo[1] < next_ry).collect();
            assert!(!row_walls.is_empty(), "row {row} must have its own height-ruler backdrop wall");
            let wy = row_walls[0].lo[1];
            let wz = row_walls.iter().map(|d| d.hi[2]).fold(0.0f32, f32::max);
            assert!(
                wy >= ry + max_half_y + 2.0,
                "row {row} wall_y={wy:.1} must clear deepest model back={:.1}",
                ry + max_half_y
            );
            assert!(
                wz >= max_top_z,
                "row {row} wall_h={wz:.1} must rise above tallest model top_z={max_top_z:.1}"
            );
            prev_wall_y = Some(wy);
        }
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
        let size = if preview_dir.is_some()
            || std::env::var_os("SUIT_PREVIEW_DIR").is_some()
            || std::env::var_os("WAVE2_PREVIEW_DIR").is_some()
            || std::env::var_os("WAVE3_PREVIEW_DIR").is_some()
            || std::env::var_os("OVERNIGHT_PREVIEW_DIR").is_some()
            || std::env::var_os("MORNING_PREVIEW_DIR").is_some()
            || std::env::var_os("FIX_BATCH_PREVIEW_DIR").is_some()
        {
            (1280, 720)
        } else {
            (320, 240)
        };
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
        // 3. Row 2 Props camera (Piggy Bank, Factory Crate, Barrel, Teensie Cage, Balloon!)
        let props_anchor = scene.dev_showcase().iter().find(|b| b.title == "Piggy Bank").map(|b| b.pad_center).unwrap_or(Vec3::ZERO);
        let props_eye = props_anchor + Vec3::new(4.5, -8.5, 2.8);
        let props_tgt = props_anchor + Vec3::new(9.5, 0.0, 1.4);
        let pd = (props_tgt - props_eye).normalize();
        let cam_props = FlyCamera::new(props_eye, pd.y.atan2(pd.x), pd.z.clamp(-0.99, 0.99).asin());
        render_shot(&mut renderer, &mut scene, &cam_props, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_props.png")).as_deref());
        // 4. Row 3 Characters & Hoodlums camera (Rayman, Globox, Teensie, Hoodmongers!)
        let chars_anchor = scene.dev_showcase().iter().find(|b| b.title == "Rayman").map(|b| b.pad_center).unwrap_or(Vec3::ZERO);
        let chars_eye = chars_anchor + Vec3::new(4.5, -8.5, 2.7);
        let chars_tgt = chars_anchor + Vec3::new(10.5, 0.0, 1.4);
        let cd = (chars_tgt - chars_eye).normalize();
        let cam_chars = FlyCamera::new(chars_eye, cd.y.atan2(cd.x), cd.z.clamp(-0.99, 0.99).asin());
        render_shot(&mut renderer, &mut scene, &cam_chars, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_chars.png")).as_deref());
        // 4b. High aerial multi-row overview when capturing previews!
        if preview_dir.is_some() {
            let aerial_eye = Vec3::new(-22.0, -28.0, 42.0);
            let aerial_tgt = Vec3::new(48.0, 62.0, 2.0);
            let ad = (aerial_tgt - aerial_eye).normalize();
            let cam_aerial = FlyCamera::new(aerial_eye, ad.y.atan2(ad.x), ad.z.clamp(-0.99, 0.99).asin());
            render_shot(&mut renderer, &mut scene, &cam_aerial, true, true, preview_dir.as_deref().map(|d| d.join("dev_playground_multi_row_aerial.png")).as_deref());
        }

        // 5. Optional Wave 3 close-up captures (Rayman smooth hands, Slapdash smooth eye rims,
        //    Hoodmonger, Hoodboom, Hoodstyler, Hoodsorcerer) when `WAVE3_PREVIEW_DIR` is set.
        if let Some(w3_dir) = std::env::var_os("WAVE3_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&w3_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let shot = |renderer: &mut super::super::Renderer,
                        scene: &mut super::super::LevelScene,
                        title_sub: &str,
                        eye_off: Vec3,
                        tgt_off: Vec3,
                        fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title.contains(title_sub)) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    render_shot(renderer, scene, &c, true, true, Some(&w3_dir.join(fname)));
                }
            };
            shot(&mut renderer, &mut scene, "Rayman", Vec3::new(-0.55, -1.65, 0.25), Vec3::new(0.0, 0.0, 0.08), "rayman_smooth_macro.png");
            shot(&mut renderer, &mut scene, "Rayman", Vec3::new(0.85, -1.25, 0.05), Vec3::new(0.20, -0.05, -0.05), "rayman_hands_macro.png");
            shot(&mut renderer, &mut scene, "Slapdash", Vec3::new(-0.35, -1.10, 0.72), Vec3::new(-0.02, -0.05, 0.68), "slapdash_eyes_macro.png");
            shot(&mut renderer, &mut scene, "Hoodmonger (Standard)", Vec3::new(-0.85, -2.55, 0.45), Vec3::new(0.0, 0.0, 0.20), "hoodmonger_standard.png");
            shot(&mut renderer, &mut scene, "Hoodmonger Officer", Vec3::new(-0.85, -2.55, 0.45), Vec3::new(0.0, 0.0, 0.20), "hoodmonger_elite.png");
            shot(&mut renderer, &mut scene, "Hoodmonger Soldier", Vec3::new(-0.85, -2.55, 0.45), Vec3::new(0.0, 0.0, 0.20), "hoodmonger_soldier.png");
            shot(&mut renderer, &mut scene, "Leptys L15", Vec3::new(-0.85, -2.55, 0.45), Vec3::new(0.0, 0.0, 0.20), "hoodmonger_lept15.png");
            shot(&mut renderer, &mut scene, "Murfy", Vec3::new(-0.65, -2.05, 0.25), Vec3::new(0.0, 0.0, 0.05), "murfy_front.png");
            shot(&mut renderer, &mut scene, "André", Vec3::new(-0.55, -1.75, 0.20), Vec3::new(0.0, 0.0, 0.05), "andre_front.png");
            shot(&mut renderer, &mut scene, "Hoodboom", Vec3::new(-1.10, -3.55, 0.65), Vec3::new(0.0, 0.0, 0.20), "hoodboom_front.png");
            shot(&mut renderer, &mut scene, "Hoodboom", Vec3::new(-0.55, -1.65, 1.45), Vec3::new(0.0, 0.0, 1.25), "hoodboom_head_macro.png");
            shot(&mut renderer, &mut scene, "Hoodstyler", Vec3::new(-0.95, -2.75, 0.55), Vec3::new(0.0, 0.0, 0.15), "hoodstyler_front.png");
            shot(&mut renderer, &mut scene, "Hoodstyler", Vec3::new(1.55, 1.95, 0.75), Vec3::new(0.0, 0.0, 0.25), "hoodstyler_pack_back.png");
            shot(&mut renderer, &mut scene, "Hoodsorcerer", Vec3::new(-1.05, -3.15, 0.65), Vec3::new(0.0, 0.0, 0.30), "hoodsorcerer_front.png");
            shot(&mut renderer, &mut scene, "Hoodsorcerer", Vec3::new(-0.55, -1.50, 1.55), Vec3::new(0.0, 0.0, 1.35), "hoodsorcerer_hat_macro.png");
        }

        // 6. Optional Overnight Character Sculpt live Vulkan verification captures (front, side, back,
        //    classic toggle, and stepped animation frames for Murfy, André, all 4 Hoodmongers, Hoodboom, Knaaren!)
        if let Some(ov_dir) = std::env::var_os("OVERNIGHT_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&ov_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let mut render_ov = |title_sub: &str, eye_off: Vec3, tgt_off: Vec3, updated: bool, dt: f32, fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title.contains(title_sub)) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    scene.set_modern(&device, &queue, &mut renderer, true);
                    scene.set_updated_models(&device, &queue, &mut renderer, updated);
                    renderer.cancel_era_transition();
                    scene.update_characters(&device, &queue, dt, &c, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [c.position.x, c.position.y, c.position.z, 1.0],
                        time: [1.5, 1.0, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.64, 0.75, 0.88, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(scene.fog_at(c.position));
                    let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &ov_dir.join(fname)).expect("save overnight preview");
                }
            };
            // Murfy: front, 3/4, side, back, classic toggle, animated frame
            render_ov("Murfy", Vec3::new(0.0, -2.15, 0.25), Vec3::new(0.0, 0.0, 0.05), true, 0.0, "murfy_front.png");
            render_ov("Murfy", Vec3::new(-1.15, -1.75, 0.35), Vec3::new(0.0, 0.0, 0.05), true, 0.0, "murfy_3q.png");
            render_ov("Murfy", Vec3::new(1.95, 0.15, 0.20), Vec3::new(0.0, 0.0, 0.05), true, 0.0, "murfy_side.png");
            render_ov("Murfy", Vec3::new(0.0, 2.25, 0.30), Vec3::new(0.0, 0.0, 0.05), true, 0.0, "murfy_back.png");
            render_ov("Murfy", Vec3::new(-1.15, -1.75, 0.35), Vec3::new(0.0, 0.0, 0.05), false, 0.0, "murfy_classic.png");
            // André: front, 3/4, side, back, classic toggle
            render_ov("André", Vec3::new(0.0, -1.65, 0.18), Vec3::new(0.0, 0.0, 0.04), true, 0.0, "andre_front.png");
            render_ov("André", Vec3::new(-0.95, -1.35, 0.28), Vec3::new(0.0, 0.0, 0.04), true, 0.0, "andre_3q.png");
            render_ov("André", Vec3::new(1.55, 0.10, 0.15), Vec3::new(0.0, 0.0, 0.04), true, 0.0, "andre_side.png");
            render_ov("André", Vec3::new(0.0, 1.75, 0.22), Vec3::new(0.0, 0.0, 0.04), true, 0.0, "andre_back.png");
            render_ov("André", Vec3::new(-0.95, -1.35, 0.28), Vec3::new(0.0, 0.0, 0.04), false, 0.0, "andre_classic.png");
            // Hoodmongers (all 4 variations) + Hoodboom + Knaaren (ready for Waves 2 & 3!)
            render_ov("Hoodmonger (Standard)", Vec3::new(-0.95, -2.75, 0.45), Vec3::new(0.0, 0.0, 0.18), true, 0.0, "hm_standard.png");
            render_ov("Hoodmonger Officer", Vec3::new(-0.95, -2.75, 0.45), Vec3::new(0.0, 0.0, 0.18), true, 0.0, "hm_elite.png");
            render_ov("Hoodmonger Soldier", Vec3::new(-0.95, -2.75, 0.45), Vec3::new(0.0, 0.0, 0.18), true, 0.0, "hm_soldier.png");
            render_ov("Leptys L15", Vec3::new(-1.35, -3.15, 0.55), Vec3::new(-0.35, 0.0, 0.35), true, 0.0, "hm_lept15.png");
            render_ov("Hoodboom", Vec3::new(-1.10, -3.65, 0.65), Vec3::new(0.0, 0.0, 0.20), true, 0.0, "hoodboom_front.png");
            render_ov("Hoodboom", Vec3::new(-0.55, -1.65, 1.45), Vec3::new(0.0, 0.0, 1.25), true, 0.0, "hoodboom_head.png");
            render_ov("Knaaren", Vec3::new(-1.35, -4.45, 0.75), Vec3::new(0.0, 0.0, 0.15), true, 0.0, "knaaren_front.png");
            render_ov("Knaaren", Vec3::new(3.85, -0.45, 0.55), Vec3::new(0.0, 0.0, 0.15), true, 0.0, "knaaren_side.png");
            render_ov("Knaaren", Vec3::new(0.85, 4.15, 0.75), Vec3::new(0.0, 0.0, 0.15), true, 0.0, "knaaren_back.png");
            render_ov("Knaaren", Vec3::new(-0.55, -2.15, 2.05), Vec3::new(0.0, 0.0, 1.85), true, 0.0, "knaaren_head.png");
            render_ov("Knaaren", Vec3::new(-1.35, -4.45, 0.75), Vec3::new(0.0, 0.0, 0.15), false, 0.0, "knaaren_classic.png");
            // Stepped animation check (dt = 1.2s) for Murfy, André, Hoodmonger, Hoodboom, Knaaren!
            render_ov("Murfy", Vec3::new(-1.15, -1.75, 0.35), Vec3::new(0.0, 0.0, 0.05), true, 1.2, "murfy_anim.png");
            render_ov("André", Vec3::new(-0.95, -1.35, 0.28), Vec3::new(0.0, 0.0, 0.04), true, 0.0, "andre_anim.png");
            render_ov("Hoodmonger (Standard)", Vec3::new(-0.95, -2.75, 0.45), Vec3::new(0.0, 0.0, 0.18), true, 0.0, "hm_standard_anim.png");
            render_ov("Hoodboom", Vec3::new(-1.10, -3.65, 0.65), Vec3::new(0.0, 0.0, 0.20), true, 0.0, "hoodboom_anim.png");
            render_ov("Knaaren", Vec3::new(-1.25, -3.85, 0.75), Vec3::new(0.0, 0.0, 0.30), true, 0.0, "knaaren_anim.png");
        }

        // 7. Optional Morning Polish live Vulkan captures (André matte+lip clearance, Murfy smooth
        //    face/lips/eye-hoods, translucent ladybug wings on Murfy/André/Black Lum/Tribelle/Ludivine,
        //    and expanded Dev Playground showcase rows!)
        if let Some(m_dir) = std::env::var_os("MORNING_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&m_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let mut snap = |title_sub: &str, eye_off: Vec3, tgt_off: Vec3, dt: f32, fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title.contains(title_sub)) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    scene.set_modern(&device, &queue, &mut renderer, true);
                    scene.set_updated_models(&device, &queue, &mut renderer, true);
                    renderer.cancel_era_transition();
                    scene.update_characters(&device, &queue, dt, &c, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [c.position.x, c.position.y, c.position.z, 1.0],
                        time: [1.5, 1.0, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.64, 0.75, 0.88, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(scene.fog_at(c.position));
                    let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &m_dir.join(fname)).expect("save morning preview");
                }
            };
            // Murfy closeups & wings
            snap("Murfy", Vec3::new(0.0, -1.95, 0.30), Vec3::new(0.0, 0.0, 0.25), 0.0, "murfy_front.png");
            snap("Murfy", Vec3::new(-0.95, -1.55, 0.42), Vec3::new(0.0, 0.0, 0.28), 0.0, "murfy_3q.png");
            snap("Murfy", Vec3::new(1.75, -0.25, 0.32), Vec3::new(0.0, 0.0, 0.28), 0.0, "murfy_side.png");
            snap("Murfy", Vec3::new(0.25, 1.95, 0.35), Vec3::new(0.0, 0.0, 0.10), 0.0, "murfy_back_wings.png");
            // André closeups, lip clearance & wings
            snap("André", Vec3::new(0.0, -1.35, 0.12), Vec3::new(0.0, 0.0, 0.02), 0.0, "andre_front.png");
            snap("André", Vec3::new(-0.82, -1.12, 0.20), Vec3::new(0.0, 0.0, 0.02), 0.0, "andre_3q.png");
            snap("André", Vec3::new(1.30, -0.30, 0.14), Vec3::new(0.0, 0.0, 0.02), 0.0, "andre_side.png");
            snap("André", Vec3::new(0.25, 1.45, 0.24), Vec3::new(0.0, 0.0, 0.08), 0.0, "andre_back_wings.png");
            // Translucent ladybug wings on Black Lum, Tribelle, Ludivine
            snap("Black Lum", Vec3::new(-0.70, -1.15, 0.24), Vec3::new(0.0, 0.0, 0.04), 0.0, "black_lum_wings.png");
            snap("Tribelle", Vec3::new(-0.65, -1.45, 0.48), Vec3::new(0.0, 0.0, 0.08), 0.0, "tribelle_wings.png");
            snap("Ludivine Fairy", Vec3::new(-0.65, -1.45, 0.32), Vec3::new(0.0, 0.0, 0.05), 0.0, "ludivine_wings.png");
            // Expanded Dev Playground overviews (New Fairies/Hoodlums, Doctors/Props, Bosses!)
            snap("Grim Keeper", Vec3::new(-5.5, -9.5, 3.2), Vec3::new(4.5, 0.0, 1.1), 0.0, "dev_new_hoodlums.png");
            snap("Otto Psi", Vec3::new(-5.5, -9.5, 3.2), Vec3::new(5.0, 0.0, 1.1), 0.0, "dev_new_doctors.png");
            snap("Count Razoff", Vec3::new(-7.5, -13.5, 4.2), Vec3::new(5.5, 0.0, 1.8), 0.0, "dev_new_bosses_a.png");
            snap("Céloche", Vec3::new(-20.0, -56.0, 18.0), Vec3::new(0.0, 0.0, 6.0), 0.0, "dev_new_celoche.png");
            snap("Reflux (Leptys Final", Vec3::new(-9.0, -19.5, 6.2), Vec3::new(5.0, 0.0, 2.8), 0.0, "dev_new_bosses_b.png");
            // Stepped animation check for Murfy & André (checks tongue clearance during speech/idle!)
            snap("André", Vec3::new(-0.78, -1.08, 0.18), Vec3::new(0.0, 0.0, 0.02), 0.65, "andre_anim.png");
            snap("Murfy", Vec3::new(-0.92, -1.50, 0.40), Vec3::new(0.0, 0.0, 0.28), 0.0, "murfy_anim.png");
        }

        // 8. Optional Fix-Batch live Vulkan verification captures:
        //    - Classic 2003 & Modern-OFF Factory Oil Lamp (intact 346-tri copper housing + smooth frosted globe)
        //    - Knaaren Warrior (connected jaw in rest & roar animation + smooth non-wavy hood/chest)
        //    - Dev Playground straight platform row + taller recessed height-measurement wall behind bosses!
        if let Some(f_dir) = std::env::var_os("FIX_BATCH_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&f_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let mut snap_fx = |title_sub: &str, eye_off: Vec3, tgt_off: Vec3, is_modern: bool, updated: bool, dt: f32, fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title.contains(title_sub)) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    scene.set_modern(&device, &queue, &mut renderer, is_modern);
                    scene.set_updated_models(&device, &queue, &mut renderer, updated);
                    renderer.cancel_era_transition();
                    scene.update_characters(&device, &queue, dt, &c, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [c.position.x, c.position.y, c.position.z, 1.0],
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
                    u.set_fog(scene.fog_at(c.position));
                    let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &f_dir.join(fname)).expect("save fix batch preview");
                }
            };
            // Item 1: Factory Oil Lamp (Classic 2003, Modern + Updated OFF, Modern + Updated ON)
            snap_fx("Factory Oil Lamp", Vec3::new(-1.15, -4.35, 0.25), Vec3::new(0.0, 0.0, 0.05), false, false, 0.0, "oillamp_classic.png");
            snap_fx("Factory Oil Lamp", Vec3::new(-1.15, -4.35, 0.25), Vec3::new(0.0, 0.0, 0.05), true, false, 0.0, "oillamp_modern_off.png");
            snap_fx("Factory Oil Lamp", Vec3::new(-0.95, -3.15, 0.15), Vec3::new(0.0, 0.0, 0.0), true, true, 0.0, "oillamp_modern_on.png");
            // Item 2: Knaaren Warrior (front, side jaw profile matching user's screenshot, chest closeup, stepped roar anim)
            snap_fx("Knaaren", Vec3::new(-1.15, -4.45, 0.65), Vec3::new(0.0, 0.0, 0.20), true, true, 0.0, "knaaren_front.png");
            snap_fx("Knaaren", Vec3::new(1.85, -1.05, 1.95), Vec3::new(0.0, -0.35, 1.75), true, true, 0.0, "knaaren_jaw_side.png");
            snap_fx("Knaaren", Vec3::new(-0.85, -2.15, 1.15), Vec3::new(0.0, 0.0, 1.05), true, true, 0.0, "knaaren_chest_closeup.png");
            snap_fx("Knaaren", Vec3::new(1.95, -1.25, 1.95), Vec3::new(0.0, -0.35, 1.75), true, true, 1.35, "knaaren_anim_jaw.png");
            // Item 3: Dev Playground straight row + taller recessed wall (normal row + colossal bosses row!)
            snap_fx("Rayman", Vec3::new(-12.0, -18.0, 5.5), Vec3::new(6.0, 0.0, 2.5), true, true, 0.0, "dev_wall_overview.png");
            snap_fx("Reflux (Winged", Vec3::new(-24.0, -52.0, 16.0), Vec3::new(10.0, 0.0, 14.0), true, true, 0.0, "dev_bosses_row.png");
            snap_fx("Céloche", Vec3::new(-38.0, -76.0, 24.0), Vec3::new(-10.0, 0.0, 16.0), true, true, 0.0, "dev_celoche_row.png");
        }

        // 9. Optional Powerup Suits & Gear Redesign live Vulkan verification captures!
        if let Some(s_dir) = std::env::var_os("SUIT_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&s_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let mut snap_suit = |title_exact: &str, eye_off: Vec3, tgt_off: Vec3, is_modern: bool, updated: bool, fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title == title_exact) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    scene.set_modern(&device, &queue, &mut renderer, is_modern);
                    scene.set_updated_models(&device, &queue, &mut renderer, updated);
                    renderer.cancel_era_transition();
                    scene.update_characters(&device, &queue, 0.0, &c, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [c.position.x, c.position.y, c.position.z, 1.0],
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
                    u.set_fog(scene.fog_at(c.position));
                    let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &s_dir.join(fname)).expect("save suit preview");
                }
            };
            // All 5 redesigned Rayman powerup suits (3/4 hero views + close-up on Throttle translucent visor!)
            snap_suit("Rayman (Heavy Metal Suit)", Vec3::new(-0.85, -2.55, 0.28), Vec3::new(0.0, 0.0, 0.0), true, true, "01_suit_heavymetal.png");
            snap_suit("Rayman (LockJaw Suit)", Vec3::new(-0.85, -2.55, 0.28), Vec3::new(0.0, 0.0, 0.0), true, true, "02_suit_lockjaw.png");
            snap_suit("Rayman (Vortex Suit)", Vec3::new(-0.85, -2.55, 0.28), Vec3::new(0.0, 0.0, 0.0), true, true, "03_suit_vortex.png");
            snap_suit("Rayman (Shock Rocket Suit)", Vec3::new(-0.85, -2.55, 0.28), Vec3::new(0.0, 0.0, 0.0), true, true, "04_suit_shockrocket.png");
            snap_suit("Rayman (Throttle Copter Suit)", Vec3::new(-1.05, -2.85, 0.35), Vec3::new(0.0, 0.0, 0.15), true, true, "05_suit_throttle_full.png");
            snap_suit("Rayman (Throttle Copter Suit)", Vec3::new(-0.38, -1.15, 0.42), Vec3::new(0.0, -0.05, 0.25), true, true, "06_throttle_visor_closeup.png");
            snap_suit("Rayman (Throttle Copter Suit)", Vec3::new(0.05, -1.05, 0.32), Vec3::new(0.0, -0.05, 0.24), true, true, "07_throttle_visor_front.png");
            snap_suit("Rayman (Throttle Copter Suit)", Vec3::new(-1.05, -2.85, 0.35), Vec3::new(0.0, 0.0, 0.15), false, false, "08_throttle_classic.png");
            // Row 1 Powerup Gear closeups (plus Classic 2003 comparisons for Heavy Metal & Vortex)!
            snap_suit("Heavy Metal Fist", Vec3::new(-0.55, -1.25, 0.22), Vec3::new(0.0, 0.0, 0.02), true, true, "09_gear_heavymetal.png");
            snap_suit("Heavy Metal Fist", Vec3::new(-0.55, -1.25, 0.22), Vec3::new(0.0, 0.0, 0.02), false, false, "09b_gear_heavymetal_classic.png");
            snap_suit("LockJaw Claw", Vec3::new(-0.95, -1.55, 0.25), Vec3::new(0.0, 0.0, 0.0), true, true, "10_gear_lockjaw.png");
            snap_suit("Vortex Tornado Fist", Vec3::new(-0.58, -1.25, 0.32), Vec3::new(0.0, 0.0, 0.02), true, true, "11_gear_vortex.png");
            snap_suit("Vortex Tornado Fist", Vec3::new(-0.58, -1.25, 0.32), Vec3::new(0.0, 0.0, 0.02), false, false, "11b_gear_vortex_classic.png");
            snap_suit("Throttle Copter Rotor", Vec3::new(-0.65, -2.25, 0.55), Vec3::new(0.0, 0.0, 0.10), true, true, "12_gear_rotor.png");
        }

        // 10. Optional Wave 2 Hero Props & Shader live Vulkan verification captures!
        if let Some(w2_dir) = std::env::var_os("WAVE2_PREVIEW_DIR").map(std::path::PathBuf::from) {
            let _ = std::fs::create_dir_all(&w2_dir);
            let look_cam = |eye: Vec3, tgt: Vec3| -> FlyCamera {
                let d = (tgt - eye).normalize();
                FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
            };
            let bays = scene.dev_showcase().to_vec();
            let mut snap_w2 = |title_exact: &str, eye_off: Vec3, tgt_off: Vec3, is_modern: bool, updated: bool, fname: &str| {
                if let Some(bay) = bays.iter().find(|b| b.title == title_exact) {
                    let c = look_cam(bay.focus + eye_off, bay.focus + tgt_off);
                    scene.set_modern(&device, &queue, &mut renderer, is_modern);
                    scene.set_updated_models(&device, &queue, &mut renderer, updated);
                    renderer.cancel_era_transition();
                    scene.update_characters(&device, &queue, 0.0, &c, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [c.position.x, c.position.y, c.position.z, 1.0],
                        time: [2.2, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.64, 0.75, 0.88, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(scene.fog_at(c.position));
                    let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &w2_dir.join(fname)).expect("save wave2 preview");
                    eprintln!("W2 bay '{}' orig={} modern={} -> {}", bay.title, bay.orig_tris, bay.modern_tris, fname);
                }
            };
            // Teensie Highway Plank (3/4, close top deck, original 2003 comparison)
            snap_w2("Teensie Highway Plank", Vec3::new(-4.8, -8.5, 4.2), Vec3::new(0.0, 0.0, 0.0), true, true, "01_sk8_plank_3q.png");
            snap_w2("Teensie Highway Plank", Vec3::new(0.2, -5.2, 6.2), Vec3::new(0.0, 0.0, 0.0), true, true, "01b_sk8_plank_top.png");
            snap_w2("Teensie Highway Plank", Vec3::new(-4.8, -8.5, 4.2), Vec3::new(0.0, 0.0, 0.0), true, false, "01c_sk8_plank_orig.png");
            // Rayman's Shoe Kart (close 3/4 front, rear spoiler/vent/taillights, top, original 2003 comparison)
            snap_w2("Rayman's Shoe Kart", Vec3::new(-0.95, -1.55, 0.72), Vec3::new(0.0, 0.0, -0.05), true, true, "02_shoe_kart_3q.png");
            snap_w2("Rayman's Shoe Kart", Vec3::new(1.05, 1.45, 0.72), Vec3::new(0.0, 0.0, -0.05), true, true, "02b_shoe_kart_rear.png");
            snap_w2("Rayman's Shoe Kart", Vec3::new(-0.08, -0.55, 1.45), Vec3::new(0.0, 0.0, -0.05), true, true, "02d_shoe_kart_top.png");
            snap_w2("Rayman's Shoe Kart", Vec3::new(-0.95, -1.55, 0.72), Vec3::new(0.0, 0.0, -0.05), true, false, "02c_shoe_kart_orig.png");
            // Slapdash holding 3-bone Slap-Paddle (front, macro on cuff+handle, macro on mitten+thumb, original comparison)
            snap_w2("Slapdash (Hoodblaster)", Vec3::new(-1.05, -2.95, 0.45), Vec3::new(0.0, 0.0, 0.15), true, true, "03_slapdash_front.png");
            snap_w2("Slapdash (Hoodblaster)", Vec3::new(1.15, -1.65, 0.42), Vec3::new(0.25, -0.15, 0.22), true, true, "03b_slapdash_paddle.png");
            snap_w2("Slapdash (Hoodblaster)", Vec3::new(2.25, -1.85, 0.55), Vec3::new(1.25, -0.45, 0.22), true, true, "03d_slapdash_mitten.png");
            snap_w2("Slapdash (Hoodblaster)", Vec3::new(1.15, -1.65, 0.42), Vec3::new(0.25, -0.15, 0.22), true, false, "03c_slapdash_orig.png");
            // Razoff's Giant Padlock (front, 3/4, original comparison)
            snap_w2("Razoff's Giant Padlock", Vec3::new(0.0, -3.2, 0.25), Vec3::new(0.0, 0.0, 0.0), true, true, "04_padlock_front.png");
            snap_w2("Razoff's Giant Padlock", Vec3::new(-2.2, -2.5, 0.95), Vec3::new(0.0, 0.0, 0.0), true, true, "04b_padlock_3q.png");
            snap_w2("Razoff's Giant Padlock", Vec3::new(-2.2, -2.5, 0.95), Vec3::new(0.0, 0.0, 0.0), true, false, "04c_padlock_orig.png");
            // Hoodsorcerer (checking crystal/shield shader)
            snap_w2("Hoodsorcerer", Vec3::new(-1.25, -3.65, 0.65), Vec3::new(0.0, 0.0, 0.25), true, true, "05_hoodsorcerer.png");
            // Wave 3 Hero Props & Titans in Dev Playground!
            snap_w2("Hoodlum Warship (Subcag)", Vec3::new(-32.0, -52.0, 14.0), Vec3::new(0.0, 4.0, 0.0), true, true, "w3_01_warship_front34.png");
            snap_w2("Hoodlum Warship (Subcag)", Vec3::new(36.0, 46.0, 16.0), Vec3::new(0.0, 4.0, 0.0), true, true, "w3_01b_warship_rear34.png");
            snap_w2("Hoodlum Warship (Subcag)", Vec3::new(-32.0, -52.0, 14.0), Vec3::new(0.0, 4.0, 0.0), true, false, "w3_01c_warship_orig.png");
            snap_w2("Plum-Juice Dispenser", Vec3::new(-2.4, -4.6, 2.2), Vec3::new(0.0, 0.2, 0.5), true, true, "w3_02_plum_machine_3q.png");
            snap_w2("Plum-Juice Dispenser", Vec3::new(-2.4, -4.6, 2.2), Vec3::new(0.0, 0.2, 0.5), true, false, "w3_02b_plum_machine_orig.png");
            snap_w2("Razorfly Gunner Turret", Vec3::new(-1.2, -3.2, 0.8), Vec3::new(0.0, 0.0, 0.0), true, true, "w3_03_razorfly_turret_fpv.png");
            snap_w2("Razorfly Gunner Turret", Vec3::new(2.2, 2.4, 1.0), Vec3::new(0.0, 0.0, 0.0), true, true, "w3_03b_razorfly_turret_front.png");
            snap_w2("Teensie Ghost", Vec3::new(-0.9, -2.4, 0.35), Vec3::new(0.0, 0.0, 0.10), true, true, "w3_04_teensie_ghost_modern.png");
            snap_w2("Teensie Ghost", Vec3::new(-0.9, -2.4, 0.35), Vec3::new(0.0, 0.0, 0.10), true, false, "w3_04b_teensie_ghost_orig.png");
            // Wave 4 Heroes & Bosses in Dev Playground!
            if std::env::var_os("WAVE4_SHOTS").is_some() {
                snap_w2("Céloche", Vec3::new(-95.0, -145.0, 52.0), Vec3::new(0.0, 8.0, 12.0), true, true, "w4_01_celoche_front34.png");
                snap_w2("Céloche", Vec3::new(115.0, -95.0, 52.0), Vec3::new(0.0, 8.0, 12.0), true, true, "w4_01b_celoche_rear34.png");
                snap_w2("Céloche", Vec3::new(-42.0, -78.0, 32.0), Vec3::new(0.0, 4.0, 18.0), true, true, "w4_01d_celoche_head.png");
                snap_w2("Céloche", Vec3::new(-95.0, -145.0, 52.0), Vec3::new(0.0, 8.0, 12.0), true, false, "w4_01c_celoche_orig.png");
                snap_w2("Lavomatrix (Hoodflyer)", Vec3::new(-1.8, -3.2, 1.4), Vec3::new(0.0, 0.0, 0.25), true, true, "w4_02_lavomatrix_modern.png");
                snap_w2("Lavomatrix (Hoodflyer)", Vec3::new(1.8, 2.8, 1.5), Vec3::new(0.0, 0.0, 0.25), true, true, "w4_02b_lavomatrix_back.png");
                snap_w2("Lavomatrix (Hoodflyer)", Vec3::new(-1.8, -3.2, 1.4), Vec3::new(0.0, 0.0, 0.25), true, false, "w4_02c_lavomatrix_orig.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.85, -2.05, 0.55), Vec3::new(0.0, 0.0, -0.05), true, true, "w4_03_sk8_guard_front_left34.png");
                snap_w2("Teensie Highway Guard", Vec3::new( 1.85, -2.05, 0.55), Vec3::new(0.0, 0.0, -0.05), true, true, "w4_03_sk8_guard_front_right34.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-2.45,  0.05, 0.20), Vec3::new(0.0, 0.0, -0.05), true, true, "w4_03_sk8_guard_left_profile.png");
                snap_w2("Teensie Highway Guard", Vec3::new( 2.45,  0.05, 0.20), Vec3::new(0.0, 0.0, -0.05), true, true, "w4_03_sk8_guard_right_profile.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.85,  2.10, 0.55), Vec3::new(0.0, 0.0, -0.05), true, true, "w4_03_sk8_guard_rear_left34.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.25, -1.35, 1.75), Vec3::new(0.0, 0.0,  0.30), true, true, "w4_03_sk8_guard_top_rotor_cu.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.15, -1.45, -0.10), Vec3::new(0.0, -0.50, -0.35), true, true, "w4_03_sk8_guard_pincers_cu.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.15,  1.45, -0.15), Vec3::new(0.0,  0.55, -0.35), true, true, "w4_03_sk8_guard_crane_clamp_cu.png");
                snap_w2("Teensie Highway Guard", Vec3::new(-1.85, -2.05, 0.55), Vec3::new(0.0, 0.0, -0.05), true, false, "w4_03_sk8_guard_orig_front_left34.png");
                snap_w2("Count Razoff", Vec3::new(-1.1, -2.5, 0.9), Vec3::new(0.0, 0.0, 0.65), true, true, "w4_04_razoff_hat_modern.png");
            }
            // Wave 5 Rigid Character Gear Pack #4 in Dev Playground!
            if std::env::var_os("WAVE5_SHOTS").is_some() {
                snap_w2("Forest Teensie (Freed)", Vec3::new( 0.00, -2.05, 0.72), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_01_front.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-1.35, -1.65, 0.85), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_02_front_left34.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new( 1.35, -1.65, 0.85), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_03_front_right34.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-2.10,  0.05, 0.78), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_04_left_profile.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new( 2.10,  0.05, 0.78), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_05_right_profile.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-1.45,  1.65, 0.90), Vec3::new(0.0, 0.0, 0.55), true, true, "w5_hat_06_rear_left34.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-1.10, -1.45, 1.55), Vec3::new(0.0, 0.0, 0.58), true, true, "w5_hat_07_top_front34.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-0.95, -1.75, 0.55), Vec3::new(0.0, 0.0, 0.35), true, true, "w5_hat_08_low_front34.png");
                snap_w2("Forest Teensie (Freed)", Vec3::new(-1.35, -1.65, 0.85), Vec3::new(0.0, 0.0, 0.55), true, false, "w5_hat_09_orig_front34.png");
                snap_w2("Count Razoff", Vec3::new(-1.25, -2.45, 0.45), Vec3::new(0.0, 0.0, 0.25), true, true, "w5_pg_razoff_modern.png");
            }
        }
    }

    #[test]
    fn wave2_level_vulkan_preview() {
        let Some(out_dir) = std::env::var_os("WAVE2_LEVEL_PREVIEW_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let _ = std::fs::create_dir_all(&out_dir);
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
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("wave2_level_preview"),
            required_features: optional_hdr,
            required_limits: egui_wgpu::wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: egui_wgpu::wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };
        let size = (1280u32, 720u32);
        let fmt = egui_wgpu::wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&egui_wgpu::wgpu::TextureDescriptor {
            label: Some("wave2_level_target"),
            size: egui_wgpu::wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: egui_wgpu::wgpu::TextureDimension::D2,
            format: fmt,
            usage: egui_wgpu::wgpu::TextureUsages::RENDER_ATTACHMENT | egui_wgpu::wgpu::TextureUsages::COPY_SRC,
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

        let look_at = |eye: Vec3, tgt: Vec3| -> FlyCamera {
            let d = (tgt - eye).normalize_or(Vec3::Y);
            FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };

        let targets: &[(&str, &str, &str, f32)] = &[
            ("menu_20", "ptzblue_grid", "lvl_01_menu20_ptzblue_grid", 1.15),
            ("Flash_30", "ptz_grid.gf", "lvl_02_flash30_ptz_grid", 1.25),
            ("Flash_20", "ptz_grid01", "lvl_03_flash20_ptz_grid01", 1.05),
            ("Knaar_70", "dead_chaine_2", "lvl_04_knaar70_garland", 0.55),
            ("moor_60", "lan_dallemagic", "lvl_05_moor60_runes", 1.10),
            ("moor_60", "lan_magicdoor02", "lvl_06_moor60_portal", 1.35),
            ("Fact_40", "fac_rope", "lvl_07_fact40_rope", 0.70),
            ("mount_50", "mo_rope01", "lvl_08_mount50_rope", 0.75),
        ];

        let mut loaded_level: Option<(String, super::super::LevelScene, Vec<(String, Vec3, Vec3, Vec3, [f32; 3], usize, usize)>)> = None;
        if std::env::var_os("WAVE5_ONLY").is_none() {
        for &(lvl_name, tex_sub, out_stem, dist_mult) in targets {
            let need_load = loaded_level.as_ref().map(|(n, _, _)| n.as_str()) != Some(lvl_name);
            if need_load {
                let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                let mut draw_info = Vec::new();
                for d in &ldata.draws {
                    if d.initially_hidden {
                        continue;
                    }
                    let path = ldata
                        .materials
                        .get(d.material)
                        .and_then(|m| m.layers.first())
                        .and_then(|l| ldata.textures.get(l.texture))
                        .map(|t| t.path.to_ascii_lowercase())
                        .unwrap_or_default();
                    let lo = Vec3::from(d.lo);
                    let hi = Vec3::from(d.hi);
                    // Compute average face normal and average vertex color of the original draw
                    let mut nsum = Vec3::ZERO;
                    let mut csum = [0.0f32; 3];
                    let verts = &ldata.vertices[d.vertices.start as usize..d.vertices.end as usize];
                    for v in verts {
                        nsum += Vec3::from(v.normal);
                        csum[0] += v.color[0];
                        csum[1] += v.color[1];
                        csum[2] += v.color[2];
                    }
                    let cnt = verts.len().max(1) as f32;
                    let avg_c = [csum[0] / cnt, csum[1] / cnt, csum[2] / cnt];
                    let avg_n = nsum.normalize_or(Vec3::Y);
                    let orig_t = (d.vertices.end - d.vertices.start) as usize / 3;
                    let mod_t = d.modern_vertices.as_ref().map(|r| (r.end - r.start) as usize / 3).unwrap_or(orig_t);
                    draw_info.push((path, lo, hi, avg_n, avg_c, orig_t, mod_t));
                }
                let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                scene.set_character_ai(false);
                loaded_level = Some((lvl_name.to_string(), scene, draw_info));
            }

            let (_, scene, draw_info) = loaded_level.as_mut().unwrap();
            let sub_lc = tex_sub.to_ascii_lowercase();
            let matches: Vec<_> = draw_info
                .iter()
                .filter(|(p, _, _, _, _, _, _)| p.contains(&sub_lc))
                .collect();
            eprintln!("=== {lvl_name} '{tex_sub}': {} matching draws ===", matches.len());
            for (idx, (p, lo, hi, avg_n, avg_c, ot, mt)) in matches.iter().take(4).enumerate() {
                let ext = *hi - *lo;
                eprintln!(
                    "  [{idx}] {p} orig={ot} mod={mt} ext=({:.1},{:.1},{:.1}) avg_n=({:.2},{:.2},{:.2}) avg_vcol=({:.3},{:.3},{:.3})",
                    ext.x, ext.y, ext.z, avg_n.x, avg_n.y, avg_n.z, avg_c[0], avg_c[1], avg_c[2]
                );
            }
            // Pick the best non-giant upgraded draw (or largest if shader-only)
            let chosen = matches
                .iter()
                .copied()
                .max_by(|a, b| {
                    let a_up = (a.6 > a.5) as usize;
                    let b_up = (b.6 > b.5) as usize;
                    a_up.cmp(&b_up).then_with(|| a.6.cmp(&b.6))
                });
            let Some((_, lo, hi, avg_n, _, _, _)) = chosen else { continue };
            let center = (*lo + *hi) * 0.5;
            let ext = (*hi - *lo).max(Vec3::splat(0.5));
            let radius = (ext.length() * 0.5).clamp(1.5, 16.0);
            let mut side = avg_n.cross(Vec3::Z);
            if side.length_squared() < 1e-4 {
                side = Vec3::X;
            }
            side = side.normalize();
            let mut dir = *avg_n;
            if dir.z.abs() > 0.85 {
                dir = Vec3::new(0.45, -0.75, 0.55).normalize();
            } else {
                dir = (dir * 0.88 + side * 0.36 + Vec3::Z * 0.16).normalize();
            }
            // Render from both +dir and -dir so even if a wall is one-sided we see the lit front!
            for (tag, sign) in [("a", 1.0f32), ("b", -1.0f32)] {
                let d_vec = Vec3::new(dir.x * sign, dir.y * sign, dir.z.abs().max(0.15)).normalize();
                let eye = center + d_vec * (radius * dist_mult);
                let cam = look_at(eye, center);
                scene.set_modern(&device, &queue, &mut renderer, true);
                scene.set_updated_models(&device, &queue, &mut renderer, true);
                renderer.cancel_era_transition();
                scene.update_characters(&device, &queue, 0.0, &cam, false);
                let mut u = super::super::CameraUniform {
                    view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                    eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                    time: [2.4, 1.0, 0.0, 0.0],
                    fog_color: [0.0; 4],
                    fog: [0.0; 4],
                    background: [0.22, 0.28, 0.38, 1.0],
                    clip: [0.0; 4],
                    wind: super::super::wind::WindUniform::CALM,
                    water_boxes: [[0.0; 4]; 4],
                    water_zs: [-1.0e9; 4],
                    water_mask_rect: [0.0; 4],
                };
                u.set_fog(scene.fog_at(cam.position));
                let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                let mut enc = device.create_command_encoder(&Default::default());
                let pre = renderer.draw(&device, &queue, &mut enc, &view, size, scene, &u, &wi, super::super::post::PostOverrides::default());
                queue.submit(pre.into_iter().chain([enc.finish()]));
                let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                crate::capture::save_png(&device, &queue, &tex, &out_dir.join(format!("{out_stem}_{tag}.png")))
                    .expect("save wave2 level preview");
            }
        }
        }

        // Targeted live Vulkan action views for ALL Wave 5 static props, SPO setpieces & VFX shaders!
        if std::env::var_os("WAVE5_SHOTS").is_some() {
            // (level, tex_substr, out_stem, dist_mult, require_modern_verts)
            let w5_targets: &[(&str, &str, &str, f32, bool)] = &[
                // W5-A: Hoodlum HQ Armory, Industrial Props & Naval Rigging
                ("Fact_40", "fac_lantern1", "w5a_fact40_lantern", 1.35, true),
                ("Fact_50", "fac_target", "w5a_fact50_target", 1.25, true),
                ("Fact_50", "fac_boxguns", "w5a_fact50_boxguns", 1.25, true),
                ("Fact_50", "fac_dipstick", "w5a_fact50_gauge", 1.35, true),
                ("Fact_50", "w5a_armory_gun", "w5a_fact50_armory_guns", 1.35, true),
                ("Fact_50", "w5a_armory_shield", "w5a_fact50_armory_shields", 1.35, true),
                ("Fact_55", "fac_truck", "w5a_fact55_bombcart", 1.30, true),
                ("Fact_55", "fac_controlboard", "w5a_fact55_console", 1.25, true),
                ("Fact_55", "fac_steemwall", "w5a_fact55_vent", 1.35, true),
                ("Fact_22", "fac_brasero", "w5a_fact22_brazier", 1.35, true),
                ("Sea_10", "lum_rope", "w5a_sea10_navalrope", 1.15, true),
                ("Sea_10", "wood_chrome01", "w5d_sea10_chrome", 1.35, false),
                // W5-B: Fairy Council & Longest Shortcut Magic Architecture
                ("Intro_17", "con_padvis", "w5b_intro17_padvis_mush", 1.35, true),
                ("intro_20", "con_padvis", "w5b_intro20_padvis_stem", 1.35, true),
                ("intro_20", "con_bouncer", "w5b_intro20_bouncer", 1.25, true),
                ("intro_20", "con_jump.gf", "w5b_intro20_conjump", 1.35, true),
                ("intro_20", "con_porte.gf", "w5b_intro20_conporte", 1.25, true),
                ("flash_10", "ptz_pillar", "w5b_flash10_pillar", 1.25, true),
                ("flash_10", "ptz_woobler", "w5b_flash10_woobler", 1.25, true),
                // W5-C1: Mansion, Bayou & Alpine World Setpieces
                ("Swamp_50", "raz_oven", "w5c1_swamp50_hearth", 1.25, true),
                ("Swamp_50", "raz_weapons", "w5c1_swamp50_weapons", 1.25, true),
                ("Swamp_60", "mar_miror.gf", "w5c1_swamp60_mirror", 1.25, true),
                ("Swamp_60", "mar_book2", "w5c1_swamp60_books", 1.45, true),
                ("Swamp_81", "mar_dirigible", "w5c1_swamp81_dirig", 1.25, true),
                ("Swamp_81", "mar_boxgag", "w5c1_swamp81_boxgag", 1.25, true),
                ("mount_4x", "mo_telef1", "w5c1_mount4x_gondola", 1.25, true),
                ("mount_50", "snowman", "w5c1_mount50_snowman", 1.35, true),
                // W5-C2: Colossal Action Setpieces
                ("Tower_30", "tow_doorsfly.gf", "w5c2_tower30_blastdoor", 1.30, true),
                ("Tower_30", "tow_col1", "w5c2_tower30_col1", 1.30, true),
                ("Sk8_20", "sk8_machine", "w5c2_sk820_machine", 1.25, true),
                ("Knaar_20", "kaar_flyer", "w5c2_knaar20_flyer", 1.35, true),
                ("moor_19", "lan_lancerayon", "w5c2_moor19_rayturret", 1.35, true),
                ("Knaar_60", "iron01", "w5c2_knaar60_iron", 1.35, true),
                // W5-D: Boss Arena VFX, Carved Reliefs & Shaders
                ("Knaar_60", "beam_symb", "w5d_knaar60_goldvfx", 1.35, false),
                ("lept_15", "lep_waterfall", "w5d_lept15_cascade", 1.35, false),
                ("lept_15", "lep_veines", "w5d_lept15_veines", 1.35, false),
            ];
            let mut cached_w5: Option<(String, super::super::LevelScene, Vec<(Vec<String>, Vec3, Vec3, Vec3, usize, usize, bool)>)> = None;
            for &(lvl_name, tex_sub, out_stem, dist_mult, req_mod_v) in w5_targets {
                if cached_w5.as_ref().map(|(n, _, _)| n.as_str()) != Some(lvl_name) {
                    let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
                    let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                    let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                    let mut info = Vec::with_capacity(ldata.draws.len());
                    for d in &ldata.draws {
                        let mut paths = Vec::new();
                        for m_idx in [Some(d.material), d.modern_material].into_iter().flatten() {
                            if let Some(m) = ldata.materials.get(m_idx) {
                                for l in &m.layers {
                                    if let Some(t) = ldata.textures.get(l.texture) {
                                        paths.push(t.path.to_ascii_lowercase());
                                    }
                                }
                            }
                        }
                        let lo = Vec3::from(d.lo);
                        let hi = Vec3::from(d.hi);
                        let vrange = d.modern_vertices.as_ref().filter(|r| r.end > r.start).unwrap_or(&d.vertices);
                        let mut nsum = Vec3::ZERO;
                        for v in &ldata.vertices[vrange.start as usize..vrange.end as usize] {
                            nsum += Vec3::from(v.normal);
                        }
                        let orig_t = (d.vertices.end - d.vertices.start) as usize / 3;
                        let mod_t = d.modern_vertices.as_ref().map(|r| (r.end - r.start) as usize / 3).unwrap_or(0);
                        info.push((paths, lo, hi, nsum.normalize_or(Vec3::Y), orig_t, mod_t, d.initially_hidden));
                    }
                    let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                    sc.set_character_ai(false);
                    cached_w5 = Some((lvl_name.to_string(), sc, info));
                }
                let (_, sc, info) = cached_w5.as_mut().unwrap();
                let sub_lc = tex_sub.to_ascii_lowercase();
                let mut best: Option<(Vec3, Vec3, Vec3, usize)> = None;
                for (paths, lo, hi, avg_n, orig_t, mod_t, hidden) in info.iter() {
                    if *hidden {
                        continue;
                    }
                    let hits = paths.iter().any(|p| p.contains(&sub_lc));
                    if !hits {
                        continue;
                    }
                    if req_mod_v && *mod_t == 0 {
                        continue;
                    }
                    let ext = *hi - *lo;
                    let t_cnt = if *mod_t > 0 { *mod_t } else { *orig_t };
                    let compact_bonus = if ext.length() < 35.0 { 100_000 } else { 0 };
                    let score = compact_bonus + t_cnt;
                    if best.as_ref().is_none_or(|b| score > b.3) {
                        best = Some((*lo, *hi, *avg_n, score));
                    }
                }
                let Some((lo, hi, avg_n, score)) = best else {
                    eprintln!("WAVE5_SHOTS MISS: {lvl_name} '{tex_sub}'");
                    continue;
                };
                eprintln!("WAVE5_SHOTS HIT: {lvl_name} '{tex_sub}' score={score} ext=({:.1},{:.1},{:.1})", hi.x - lo.x, hi.y - lo.y, hi.z - lo.z);
                let center = (lo + hi) * 0.5;
                let radius = ((hi - lo).length() * 0.5).clamp(1.5, 16.0);
                let mut side = avg_n.cross(Vec3::Z);
                if side.length_squared() < 1e-4 {
                    side = Vec3::X;
                }
                side = side.normalize();
                let dir_v = if avg_n.z.abs() > 0.85 {
                    Vec3::new(0.45, -0.75, avg_n.z.signum() * 0.55).normalize()
                } else {
                    (avg_n * 0.85 + side * 0.40 + Vec3::Z * 0.18).normalize()
                };
                for (tag, sign) in [("a", 1.0f32), ("b", -1.0f32)] {
                    let dv = Vec3::new(dir_v.x * sign, dir_v.y * sign, dir_v.z.abs().max(0.14)).normalize();
                    let cam = look_at(center + dv * (radius * dist_mult), center);
                    sc.set_modern(&device, &queue, &mut renderer, true);
                    sc.set_updated_models(&device, &queue, &mut renderer, true);
                    renderer.cancel_era_transition();
                    sc.update_characters(&device, &queue, 0.0, &cam, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                        time: [2.4, 1.0, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.22, 0.28, 0.38, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(sc.fog_at(cam.position));
                    let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &sc, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &out_dir.join(format!("{out_stem}_{tag}.png"))).expect("save w5 lvl shot");
                }
            }
        }

        // Targeted live Vulkan verification shots for Wave 5 feedback fixes (padvis socket, con_porte Gothic arch,
        // mount_50 intact snowman with AI init ticks, and Sea_10 1-layer bare-chrome modern vs classic comparison).
        if std::env::var_os("WAVE5_FIX_SHOTS").is_some() {
            let render_lvl_shot = |renderer: &mut super::super::Renderer, sc: &mut super::super::LevelScene, eye: Vec3, tgt: Vec3, modern_mode: bool, updated: bool, fname: &str| {
                let cam = look_at(eye, tgt);
                sc.set_modern(&device, &queue, renderer, modern_mode);
                sc.set_updated_models(&device, &queue, renderer, updated);
                renderer.cancel_era_transition();
                sc.update_characters(&device, &queue, 0.0, &cam, false);
                let mut u = super::super::CameraUniform {
                    view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                    eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                    time: [2.4, 1.0, 0.0, 0.0],
                    fog_color: [0.0; 4],
                    fog: [0.0; 4],
                    background: [0.22, 0.28, 0.38, 1.0],
                    clip: [0.0; 4],
                    wind: super::super::wind::WindUniform::CALM,
                    water_boxes: [[0.0; 4]; 4],
                    water_zs: [-1.0e9; 4],
                    water_mask_rect: [0.0; 4],
                };
                u.set_fog(sc.fog_at(cam.position));
                let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                let mut enc = device.create_command_encoder(&Default::default());
                let pre = renderer.draw(&device, &queue, &mut enc, &view, size, sc, &u, &wi, super::super::post::PostOverrides::default());
                queue.submit(pre.into_iter().chain([enc.finish()]));
                let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                crate::capture::save_png(&device, &queue, &tex, &out_dir.join(fname)).expect("save w5fix shot");
            };

            // 1. intro_20: con_padvis socket cup close-up + con_porte pointed Gothic portal close-up
            {
                let lvl = r3_data::level::Level::load(&dir, "intro_20").expect("intro_20");
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                let mut padvis_box: Option<(Vec3, Vec3)> = None;
                let mut porte_box: Option<(Vec3, Vec3, Vec3)> = None;
                for d in &ldata.draws {
                    if d.initially_hidden { continue; }
                    let m = &ldata.materials[d.material];
                    let p0 = m.layers.first().and_then(|l| ldata.textures.get(l.texture)).map(|t| t.path.to_ascii_lowercase()).unwrap_or_default();
                    let lo = Vec3::from(d.lo);
                    let hi = Vec3::from(d.hi);
                    if p0.contains("con_padvis") && padvis_box.is_none() {
                        padvis_box = Some((lo, hi));
                    }
                    if p0.ends_with("con_porte.gf") && (hi - lo).length() < 35.0 && porte_box.is_none() {
                        let vr = d.modern_vertices.as_ref().unwrap_or(&d.vertices);
                        let mut nsum = Vec3::ZERO;
                        for v in &ldata.vertices[vr.start as usize..vr.end as usize] {
                            nsum += Vec3::from(v.normal);
                        }
                        porte_box = Some((lo, hi, nsum.normalize_or(Vec3::Y)));
                    }
                }
                let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                sc.set_character_ai(false);
                if let Some((lo, hi)) = padvis_box {
                    let c = (lo + hi) * 0.5;
                    let cup = Vec3::new(c.x, c.y, lo.z + 0.55);
                    render_lvl_shot(&mut renderer, &mut sc, cup + Vec3::new(2.2, -2.2, 2.8), cup, true, true, "w5fix_intro20_padvis_socket_a.png");
                    render_lvl_shot(&mut renderer, &mut sc, cup + Vec3::new(-2.0, 2.4, 2.4), cup, true, true, "w5fix_intro20_padvis_socket_b.png");
                }
                if let Some((lo, hi, avg_n)) = porte_box {
                    let c = (lo + hi) * 0.5;
                    let r = ((hi - lo).length() * 0.5).clamp(4.0, 14.0);
                    let side = avg_n.cross(Vec3::Z).normalize_or(Vec3::X);
                    let dv_a = (avg_n * 0.85 + side * 0.40 + Vec3::Z * 0.18).normalize();
                    let dv_b = (avg_n * 0.85 - side * 0.45 + Vec3::Z * 0.10).normalize();
                    render_lvl_shot(&mut renderer, &mut sc, c + dv_a * (r * 1.25), c, true, true, "w5fix_intro20_conporte_a.png");
                    render_lvl_shot(&mut renderer, &mut sc, c + dv_b * (r * 1.25), c, true, true, "w5fix_intro20_conporte_b.png");
                }
            }

            // 2. mount_50: sniper snowman with real `r3_sim::World` attached + AI init ticks
            //    (so destroyed SPO stages n353/n356 hide exactly as in live gameplay!)
            {
                let lvl = r3_data::level::Level::load(&dir, "mount_50").expect("mount_50");
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let sectors = r3_data::level::sector::Sector::read_all(&lvl.memory, &lvl.scene).unwrap();
                let chars = r3_data::level::character::Characters::read(&lvl).unwrap();
                let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&lvl).unwrap());
                let world = r3_sim::World::new(&lvl, ai, &chars);
                let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                ldata.environment = super::super::environment::Environment::new(&sectors);
                ldata.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &ldata.flames, &ldata.hanging_lamps);
                ldata.characters = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut ldata, &modern, &mut lookup);
                ldata.world = Some(world);
                let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                sc.set_character_ai(true);
                let tgt = Vec3::new(-9.7, 49.2, 89.2);
                let eye = tgt + Vec3::new(-5.8, -5.6, 2.4);
                let cam = look_at(eye, tgt);
                for _ in 0..8 {
                    sc.update_characters(&device, &queue, 1.0 / 60.0, &cam, false);
                }
                sc.set_character_ai(false);
                render_lvl_shot(&mut renderer, &mut sc, eye, tgt, true, true, "w5fix_mount50_snowman_modern.png");
                render_lvl_shot(&mut renderer, &mut sc, eye, tgt, true, false, "w5fix_mount50_snowman_orig.png");
                render_lvl_shot(&mut renderer, &mut sc, tgt + Vec3::new(5.6, -5.2, 1.8), tgt, true, true, "w5fix_mount50_snowman_side.png");
            }

            // 3. Sea_10: actual Wave 5 1-layer bare-chrome fixture on main ship (`node=57 p8`: cc[0] (-9.0,-15.0,89.0))
            //    + classic vs modern side-by-side!
            {
                let lvl = r3_data::level::Level::load(&dir, "Sea_10").expect("Sea_10");
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                sc.set_character_ai(false);
                let cap = Vec3::new(-9.0, -15.0, 89.2);
                let eye_cap = cap + Vec3::new(-4.8, -4.5, 2.8);
                render_lvl_shot(&mut renderer, &mut sc, eye_cap, cap, true, true, "w5fix_sea10_chrome1l_modern.png");
                render_lvl_shot(&mut renderer, &mut sc, eye_cap, cap, false, false, "w5fix_sea10_chrome1l_classic.png");
            }
        }

        // Targeted live Vulkan action views for Wave 3/4 static & SPO setpieces!
        if std::env::var_os("WAVE4_SHOTS").is_some() {
            let w4_targets: &[(&str, &str, &str, f32)] = &[
                ("Knaar_10", "kna_door03", "w4_lvl_knaar10_portcullis", 1.35),
                ("Knaar_70", "dead_head", "w4_lvl_knaar70_skull_brazier", 1.25),
                ("Knaar_10", "kna_eggbox", "w4_lvl_knaar10_eggbox", 1.45),
                ("Swamp_50", "raz_chair", "w4_lvl_swamp50_chair", 1.25),
                ("Swamp_50", "raz_clock2", "w4_lvl_swamp50_clock", 1.30),
                ("Swamp_50", "mar_baril", "w4_lvl_swamp50_barrel", 1.25),
                ("commando", "wood_varap", "w4_lvl_commando_vines", 0.55),
                ("intro_20", "con_varap", "w4_lvl_intro20_concile", 0.65),
            ];
            for &(lvl_name, tex_sub, out_stem, dist_mult) in w4_targets {
                let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                let mut best: Option<(Vec3, Vec3, Vec3, usize)> = None;
                let sub_lc = tex_sub.to_ascii_lowercase();
                for d in &ldata.draws {
                    if d.initially_hidden {
                        continue;
                    }
                    let mat = &ldata.materials[d.material];
                    let hits = mat.layers.iter().any(|l| {
                        ldata.textures.get(l.texture).is_some_and(|t| t.path.to_ascii_lowercase().contains(&sub_lc))
                    });
                    if !hits {
                        continue;
                    }
                    let mod_t = d.modern_vertices.as_ref().map(|r| (r.end - r.start) as usize / 3).unwrap_or(0);
                    if mod_t == 0 {
                        continue;
                    }
                    let ext = Vec3::from(d.hi) - Vec3::from(d.lo);
                    // Prefer compact standalone hero draws over giant room chunks
                    let score = if ext.length() < 35.0 { mod_t + 100_000 } else { mod_t };
                    if best.as_ref().is_none_or(|b| score > b.3) {
                        let lo = Vec3::from(d.lo);
                        let hi = Vec3::from(d.hi);
                        let mut nsum = Vec3::ZERO;
                        for v in &ldata.vertices[d.vertices.start as usize..d.vertices.end as usize] {
                            nsum += Vec3::from(v.normal);
                        }
                        best = Some((lo, hi, nsum.normalize_or(Vec3::Y), score));
                    }
                }
                let Some((lo, hi, avg_n, _)) = best else { continue };
                let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                sc.set_character_ai(false);
                let center = (lo + hi) * 0.5;
                let radius = ((hi - lo).length() * 0.5).clamp(1.5, 14.0);
                let mut side = avg_n.cross(Vec3::Z);
                if side.length_squared() < 1e-4 {
                    side = Vec3::X;
                }
                side = side.normalize();
                let dir_v = if avg_n.z.abs() > 0.85 {
                    Vec3::new(0.45, -0.75, avg_n.z.signum() * 0.55).normalize()
                } else {
                    (avg_n * 0.85 + side * 0.40 + Vec3::Z * 0.18).normalize()
                };
                for (tag, sign) in [("a", 1.0f32), ("b", -1.0f32)] {
                    let dv = Vec3::new(dir_v.x * sign, dir_v.y * sign, dir_v.z.abs().max(0.12)).normalize();
                    let cam = look_at(center + dv * (radius * dist_mult), center);
                    sc.set_modern(&device, &queue, &mut renderer, true);
                    sc.set_updated_models(&device, &queue, &mut renderer, true);
                    renderer.cancel_era_transition();
                    sc.update_characters(&device, &queue, 0.0, &cam, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                        time: [2.4, 1.0, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.22, 0.28, 0.38, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(sc.fog_at(cam.position));
                    let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &sc, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &out_dir.join(format!("{out_stem}_{tag}.png"))).expect("save w4 lvl shot");
                }
            }
        }

        // Targeted live Vulkan action views for Wave 3 breakable doors, Knaaren skulls/doors, & Teensie Highway laser planks!
        if std::env::var_os("SK8_REWORK_SHOTS").is_some() {
            // 1. Breakable doors (`moor_60` & `wood_11`) + Knaaren skulls (`Knaar_70`) + Bone Doors (`Knaar_10`)
            let w3_targets: &[(&str, &str, &str, f32)] = &[
                ("moor_60", "obj_breakable", "w3_lvl_moor60_breakdoor", 1.35),
                ("wood_11", "obj_breakable", "w3_lvl_wood11_breakdoor", 1.35),
                ("Knaar_70", "dead_head", "w3_lvl_knaar70_skull", 1.15),
                ("Knaar_10", "kna_door03", "w3_lvl_knaar10_bonedoor", 1.35),
                ("Knaar_10", "kna_varap", "w3p_lvl_knaar10_teeth", 0.55),
                ("Knaar_30", "kna_varap", "w3p_lvl_knaar30_teeth", 0.85),
            ];
            for &(lvl_name, tex_sub, out_stem, dist_mult) in w3_targets {
                let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
                let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
                let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
                let mut best: Option<(Vec3, Vec3, Vec3, usize)> = None;
                let sub_lc = tex_sub.to_ascii_lowercase();
                for d in &ldata.draws {
                    if d.initially_hidden {
                        continue;
                    }
                    let mat = &ldata.materials[d.material];
                    let hits = mat.layers.iter().any(|l| {
                        ldata.textures.get(l.texture).is_some_and(|t| t.path.to_ascii_lowercase().contains(&sub_lc))
                    });
                    if !hits {
                        continue;
                    }
                    let mod_t = d.modern_vertices.as_ref().map(|r| (r.end - r.start) as usize / 3).unwrap_or((d.vertices.end - d.vertices.start) as usize / 3);
                    if best.as_ref().is_none_or(|b| mod_t > b.3) {
                        let lo = Vec3::from(d.lo);
                        let hi = Vec3::from(d.hi);
                        let mut nsum = Vec3::ZERO;
                        for v in &ldata.vertices[d.vertices.start as usize..d.vertices.end as usize] {
                            nsum += Vec3::from(v.normal);
                        }
                        best = Some((lo, hi, nsum.normalize_or(Vec3::Y), mod_t));
                    }
                }
                let Some((lo, hi, avg_n, _)) = best else { continue };
                let mut sc = super::super::LevelScene::upload(&device, &queue, &mut renderer, ldata);
                sc.set_character_ai(false);
                let center = (lo + hi) * 0.5;
                let radius = ((hi - lo).length() * 0.5).clamp(1.2, 12.0);
                let mut side = avg_n.cross(Vec3::Z);
                if side.length_squared() < 1e-4 {
                    side = Vec3::X;
                }
                side = side.normalize();
                let dir_v = (avg_n * 0.85 + side * 0.40 + Vec3::Z * 0.18).normalize();
                for (tag, sign) in [("a", 1.0f32), ("b", -1.0f32)] {
                    let dv = Vec3::new(dir_v.x * sign, dir_v.y * sign, dir_v.z.abs().max(0.15)).normalize();
                    let cam = look_at(center + dv * (radius * dist_mult), center);
                    sc.set_modern(&device, &queue, &mut renderer, true);
                    sc.set_updated_models(&device, &queue, &mut renderer, true);
                    renderer.cancel_era_transition();
                    sc.update_characters(&device, &queue, 0.0, &cam, false);
                    let mut u = super::super::CameraUniform {
                        view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                        eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                        time: [2.4, 1.0, 0.0, 0.0],
                        fog_color: [0.0; 4],
                        fog: [0.0; 4],
                        background: [0.22, 0.28, 0.38, 1.0],
                        clip: [0.0; 4],
                        wind: super::super::wind::WindUniform::CALM,
                        water_boxes: [[0.0; 4]; 4],
                        water_zs: [-1.0e9; 4],
                        water_mask_rect: [0.0; 4],
                    };
                    u.set_fog(sc.fog_at(cam.position));
                    let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
                    let mut enc = device.create_command_encoder(&Default::default());
                    let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &sc, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                    let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                    crate::capture::save_png(&device, &queue, &tex, &out_dir.join(format!("{out_stem}_{tag}.png"))).expect("save w3 lvl shot");
                }
            }
        }
    }

    #[test]
    fn sprint24_dump_reference_pack() {
        let Some(out_root) = std::env::var_os("SPRINT24_DUMP_DIR").map(std::path::PathBuf::from) else {
            return;
        };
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
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("sprint24_dump"),
            required_features: optional_hdr,
            required_limits: egui_wgpu::wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: egui_wgpu::wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };
        let size = (768u32, 576u32);
        let fmt = egui_wgpu::wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&egui_wgpu::wgpu::TextureDescriptor {
            label: Some("sprint24_target"),
            size: egui_wgpu::wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: egui_wgpu::wgpu::TextureDimension::D2,
            format: fmt,
            usage: egui_wgpu::wgpu::TextureUsages::RENDER_ATTACHMENT | egui_wgpu::wgpu::TextureUsages::COPY_SRC,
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
            TextureLookup {
                source: None,
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let (data, _) = build_dev_playground(&dir, &modern, &MeshReworkIndex::default(), &mut lookup).expect("dev playground");
        let target_bays: &[usize] = &[
            33, 37, 38, 58, 66, 69, 73, 85, 86, 87, 89, 90, 91, 97, 99, 102, 103, 104, 105, 106, 107, 108, 111, 115,
        ];
        let ref_dir = out_root.join("ref");
        let shot_dir = out_root.join("shots");
        let _ = std::fs::create_dir_all(&ref_dir);
        let _ = std::fs::create_dir_all(&shot_dir);

        let dump_refs = std::env::var_os("SPRINT24_ONLY_SHOTS").is_none();
        if dump_refs {
            for &bnum in target_bays {
                if let Some(item) = data.dev_showcase.iter().find(|b| b.bay == bnum) {
                    if let Some(rt_idx) = item.runtime_index {
                        let tag = format!("bay_{bnum:03}_{}", item.internal_name);
                        data.characters.dump_runtime_reference(
                            &data.dev_showcase_runtimes[rt_idx],
                            &data,
                            &ref_dir,
                            &tag,
                        );
                    }
                }
            }
        }

        let bays_snap = data.dev_showcase.clone();
        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> FlyCamera {
            let d = (tgt - eye).normalize();
            FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };
        let filter_bays: Option<Vec<usize>> = std::env::var("SPRINT24_BAYS")
            .ok()
            .map(|s| s.split(',').filter_map(|p| p.trim().parse::<usize>().ok()).collect());
        let dt_val: f32 = std::env::var("SPRINT24_DT").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);

        for &bnum in target_bays {
            if let Some(ref flt) = filter_bays {
                if !flt.contains(&bnum) {
                    continue;
                }
            }
            let Some(bay) = bays_snap.iter().find(|b| b.bay == bnum) else { continue };
            let c = look_at(bay.inspect_eye, bay.focus);
            scene.set_modern(&device, &queue, &mut renderer, true);
            scene.set_updated_models(&device, &queue, &mut renderer, true);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, dt_val, &c, false);
            let mut u = super::super::CameraUniform {
                view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [c.position.x, c.position.y, c.position.z, 1.0],
                time: [1.5 + dt_val, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.64, 0.75, 0.88, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(c.position));
            let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            let out_p = shot_dir.join(format!("bay_{bnum:03}_modern.png"));
            crate::capture::save_png(&device, &queue, &tex, &out_p).expect("save sprint24 shot");
            eprintln!("Captured bay #{bnum:03} ({}) -> {}", bay.title, out_p.display());
        }
    }
}
