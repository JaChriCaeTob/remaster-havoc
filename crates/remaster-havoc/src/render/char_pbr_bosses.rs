//! Procedural PBR & High-Res Albedo Enhancement specs for **Knaaren Warriors,
//! Ambient/Level Creatures, Minor Enemies, and ALL Bosses** (Bégoniax, Count Razoff,
//! Master Kaag, Céloche, Horrible Machine / Razorfly, Xowar, and all 3 Reflux forms —
//! keeping original 2003 geometry 100% intact).

use super::char_pbr::{
    is_cool_metal_pixel, is_gold_brass_pixel, is_hoodlum_glow_eye, is_stitch_accent,
    is_white_eye_pixel, luma, saturation, CharPbrSpec, MatKind, MatSample,
};
use crate::modern::FurLook;

const MUDDY_FUR: FurLook = FurLook {
    length: 0.062,
    density: 54.0,
    taper: 1.68,
    droop: 0.010,
    tip_tint: [0.58, 0.38, 0.18],
    layers: 10,
};

const XOWAR_FUR: FurLook = FurLook {
    length: 0.076,
    density: 52.0,
    taper: 1.65,
    droop: 0.014,
    tip_tint: [0.72, 0.34, 0.14],
    layers: 10,
};

const BAT_FUR: FurLook = FurLook {
    length: 0.038,
    density: 64.0,
    taper: 1.60,
    droop: 0.005,
    tip_tint: [0.32, 0.30, 0.34],
    layers: 8,
};

const MOUSE_FUR: FurLook = FurLook {
    length: 0.036,
    density: 68.0,
    taper: 1.55,
    droop: 0.005,
    tip_tint: [0.24, 0.34, 0.56],
    layers: 8,
};

const UGLY_FUR: FurLook = FurLook {
    length: 0.048,
    density: 60.0,
    taper: 1.65,
    droop: 0.007,
    tip_tint: [0.22, 0.36, 0.58],
    layers: 8,
};

const ZOZIO_FUR: FurLook = FurLook {
    length: 0.032,
    density: 70.0,
    taper: 1.72,
    droop: 0.004,
    tip_tint: [0.20, 0.40, 0.56],
    layers: 8,
};

pub fn spec_for_texture(tex_path: &str) -> Option<CharPbrSpec> {
    let spec = match tex_path {
        // =====================================================================
        // Knaaren Warrior & Acoustic Gong
        // =====================================================================
        "charact/knaaren01.gf" => CharPbrSpec {
            key: "knaaren01",
            normal_strength: 1.10,
            sss: 0.44,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_knaaren,
        },
        "charact/gong.gf" => CharPbrSpec {
            key: "gong",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                if u < 0.16 {
                    MatSample::new(MatKind::WoodHewn, 1.22)
                } else if u < 0.62 && v < 0.36 {
                    MatSample::new(MatKind::StoneCarved, 1.18)
                } else {
                    MatSample::new(MatKind::MetalBrassGold, 1.28)
                }
            },
        },

        // =====================================================================
        // Creatures & Minor Enemies
        // =====================================================================
        "charact/muddy.gf" => CharPbrSpec {
            key: "muddy",
            normal_strength: 1.05,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(MUDDY_FUR),
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.40..0.60).contains(&u) && (0.54..0.68).contains(&v) && (is_hoodlum_glow_eye(rgb) || rgb[1] > 0.52) {
                    MatSample::glow(0.86)
                } else if (0.40..0.60).contains(&u) && v >= 0.68 {
                    MatSample::new(MatKind::TeethMouth, 0.55)
                } else {
                    MatSample::new(MatKind::FurCoat, 1.05)
                }
            },
        },
        "charact/muddy_proj.gf" => CharPbrSpec {
            key: "muddy_proj",
            normal_strength: 0.95,
            sss: 0.25,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::SkinWarty, 0.95),
        },
        "charact/ninjacrab.gf" => CharPbrSpec {
            key: "ninjacrab",
            normal_strength: 1.06,
            sss: 0.34,
            sss_tint: [1.0, 0.30, 0.12],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Mirror-glossy stalk eyeballs (bottom-right eye + mid-center pupil badge)
                if (u >= 0.78 && (0.52..0.78).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.24))
                    || ((0.49..0.62).contains(&u) && (0.48..0.64).contains(&v) && luma(rgb) > 0.14)
                {
                    MatSample::eye()
                // Crisp woven matte cloth on ninja crest / spotted yellow headband (`u >= 0.752, v < 0.445`)
                } else if u >= 0.752 && v < 0.445 {
                    MatSample::new(MatKind::BurlapCloth, 0.96)
                // Wet calcified scarlet-vermilion crustacean carapace & articulated claws!
                } else {
                    MatSample::with_intensity(MatKind::CrabChitin, 0.72, 0.96)
                }
            },
        },
        "maraisbego/mar_subfish.gf" => CharPbrSpec {
            key: "mar_subfish",
            normal_strength: 0.98,
            sss: 0.36,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.20..0.42).contains(&u) && (0.44..0.66).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.22) {
                    MatSample::eye()
                } else {
                    MatSample::new(MatKind::ChitinShell, 0.85)
                }
            },
        },
        "mountain/snowball.gf" => CharPbrSpec {
            key: "snowball",
            normal_strength: 0.98,
            // Sentinel `sss = -2.0` activates the 360° Triplanar Sparkly Fluffy SSS Snow Shader in `level.wgsl`!
            sss: -2.0,
            sss_tint: [0.62, 0.86, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::SnowPacked, 0.85),
        },
        "charact/piranha.gf" => CharPbrSpec {
            key: "piranha",
            normal_strength: 1.12,
            sss: 0.35,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_piranha(u, v, rgb, true),
        },
        "charact/piranhapeti.gf" => CharPbrSpec {
            key: "piranhapeti",
            normal_strength: 1.04,
            sss: 0.42,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_piranha(u, v, rgb, false),
        },
        "charact/toad.gf" => CharPbrSpec {
            key: "toad",
            normal_strength: 0.96,
            sss: 0.62,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                if u < 0.30 && v < 0.28 {
                    MatSample::eye()
                } else if u < 0.74 && v < 0.28 {
                    MatSample::new(MatKind::TeethMouth, 0.45)
                } else {
                    MatSample::new(MatKind::SkinWarty, 0.96)
                }
            },
        },
        "charact/tortue.gf" => CharPbrSpec {
            key: "tortue",
            normal_strength: 1.04,
            sss: 0.38,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u > 0.72 && v > 0.50 && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if u < 0.50 && v > 0.50 {
                    MatSample::with_intensity(MatKind::SkinAmphibian, 0.72, 0.78)
                } else {
                    MatSample::new(MatKind::ChitinShell, 1.05)
                }
            },
        },
        "charact/bat_body.gf" => CharPbrSpec {
            key: "bat_body",
            normal_strength: 1.02,
            sss: 0.32,
            sss_tint: [0.42, 0.20, 0.18],
            fur: Some(BAT_FUR),
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.36 && v > 0.64 && rgb[0] > rgb[2] * 1.4 && rgb[0] > 0.35 {
                    MatSample::glow(0.80)
                } else if u >= 0.50 && v < 0.74 {
                    MatSample::new(MatKind::Leather, 1.05)
                } else if v > 0.78 && u > 0.35 {
                    MatSample::new(MatKind::TeethMouth, 0.60)
                } else {
                    MatSample::new(MatKind::FurCoat, 0.96)
                }
            },
        },
        "charact/mouse_body.gf" => CharPbrSpec {
            key: "mouse_body",
            normal_strength: 0.98,
            sss: 0.56,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(MOUSE_FUR),
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Top-left pink curled snout/ears (`u < 0.43, v < 0.29`) — fur-free!
                if u < 0.43 && v < 0.29 {
                    MatSample::new(MatKind::SkinSoft, 0.44)
                // Top-center glossy olive-green eye (`u 0.43..0.69, v < 0.29`) — fur-free!
                } else if u < 0.69 && v < 0.29 {
                    MatSample::eye()
                // Top-right warm pink/tan claws, paws & striped tail (`u >= 0.69, v < 0.64`) — fur-free!
                } else if u >= 0.69 && v < 0.64 && rgb[0] > rgb[2] * 1.08 {
                    MatSample::new(MatKind::SkinSoft, 0.46)
                // Midnight-blue swirly mouse coat -> plush 3D GPU shell fur!
                } else {
                    MatSample::new(MatKind::FurCoat, 0.98)
                }
            },
        },
        "charact/wbug_body.gf" => CharPbrSpec {
            key: "wbug_body",
            normal_strength: 1.12,
            sss: 0.32,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u > 0.74 && v > 0.64 && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else {
                    MatSample::new(MatKind::ChitinShell, 1.15)
                }
            },
        },
        "charact/wbug_antenna.gf" => CharPbrSpec {
            key: "wbug_antenna",
            normal_strength: 0.90,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::ChitinShell, 0.85),
        },
        "charact/zozio.gf" => CharPbrSpec {
            key: "zozio",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(ZOZIO_FUR),
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                // Bright orange beak & legs/feet (`u >= 0.66, v >= 0.58`) — strictly fur-free!
                if u >= 0.66 && v >= 0.58 {
                    MatSample::new(MatKind::TeethMouth, 0.55)
                // Alpha-cutout primary wing cards (`u < 0.66, v >= 0.58`): sleek feathered barbs, fur-free
                } else if v >= 0.58 {
                    MatSample::new(MatKind::HairStrands, 1.15)
                // Dark overlapping crow body plumage (`v < 0.58`) -> 3D GPU shell feather-fur!
                } else {
                    MatSample::new(MatKind::FeatherPlumage, 1.12)
                }
            },
        },
        "charact/verdule.gf" => CharPbrSpec {
            key: "verdule",
            normal_strength: 0.86,
            sss: 0.68,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.64..0.84).contains(&u) && (0.42..0.64).contains(&v) && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if u > 0.42 && v < 0.45 && rgb[0] > rgb[1] * 1.15 {
                    MatSample::new(MatKind::SkinSoft, 0.48)
                } else {
                    MatSample::with_intensity(MatKind::SkinAmphibian, 0.72, 0.72)
                }
            },
        },
        "charact/ugly_body.gf" => CharPbrSpec {
            key: "ugly_body",
            normal_strength: 1.00,
            sss: 0.48,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(UGLY_FUR),
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.24 && v < 0.24 && (is_hoodlum_glow_eye(rgb) || is_white_eye_pixel(rgb)) {
                    MatSample::eye()
                } else if u < 0.50 && v < 0.48 {
                    MatSample::new(MatKind::SkinSoft, 0.48)
                } else if (0.50..0.84).contains(&u) && v < 0.48 {
                    MatSample::new(MatKind::IceCrystal, 0.72)
                } else if u >= 0.50 && v >= 0.50 && luma(rgb) > 0.52 {
                    MatSample::new(MatKind::SkinSoft, 0.48)
                } else {
                    MatSample::new(MatKind::FurCoat, 0.98)
                }
            },
        },
        "charact/raz_padlock.gf" => CharPbrSpec {
            key: "raz_padlock",
            normal_strength: 1.24,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.25)
                } else {
                    MatSample::new(MatKind::MetalIron, 1.28)
                }
            },
        },
        "charact/francesco.gf" => CharPbrSpec {
            key: "francesco",
            normal_strength: 0.96,
            sss: 0.35,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.34..0.52).contains(&u) && v < 0.20 && luma(rgb) < 0.25 {
                    MatSample::eye()
                } else {
                    MatSample::new(MatKind::HairStrands, 0.96)
                }
            },
        },
        "charact/ronce_morph.gf" => CharPbrSpec {
            key: "ronce_morph",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::WoodHewn, 1.22),
        },
        "charact/warny.gf" => CharPbrSpec {
            key: "warny",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.52..0.72).contains(&u) && (0.24..0.46).contains(&v) && rgb[0] > 0.55 && rgb[1] < 0.35 {
                    MatSample::glow(0.92)
                } else if (0.50..0.76).contains(&u) && v < 0.52 {
                    MatSample::new(MatKind::MetalIron, 1.24)
                } else if v >= 0.52 {
                    MatSample::new(MatKind::WoodHewn, 1.25)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },

        // =====================================================================
        // Boss: Bégoniax
        // =====================================================================
        "charact/beg_cauldronheadmember.gf" => CharPbrSpec {
            key: "beg_cauldronheadmember",
            normal_strength: 1.00,
            sss: 0.56,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_begoniax_head,
        },
        "charact/beg_clothing.gf" => CharPbrSpec {
            key: "beg_clothing",
            normal_strength: 1.12,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Right vertical strip (`u >= 0.84`) is Bégoniax's wooden giant-fork handle!
                if u >= 0.84 && v < 0.82 {
                    MatSample::new(MatKind::WoodHewn, 1.18)
                } else if (0.48..0.72).contains(&u) && v < 0.44 && is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.35)
                } else if v > 0.82 && rgb[0] > rgb[1] * 1.20 {
                    MatSample::new(MatKind::VelvetCloth, 0.92)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },
        "charact/beg_chair.gf" => CharPbrSpec {
            key: "beg_chair",
            normal_strength: 1.20,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::WoodHewn, 1.24),
        },

        // =====================================================================
        // Boss: Count Razoff & Armory
        // =====================================================================
        "charact/razoff_body.gf" => CharPbrSpec {
            key: "razoff_body",
            normal_strength: 1.08,
            sss: 0.56,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_razoff_body,
        },
        "charact/razoff_hat.gf" => CharPbrSpec {
            key: "razoff_hat",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.26..0.74).contains(&u) && (0.18..0.68).contains(&v) && is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.25)
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.10)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 1.08)
                }
            },
        },
        "charact/razoff_gun.gf" => CharPbrSpec {
            key: "razoff_gun",
            normal_strength: 1.02,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_gold_brass_pixel(rgb) {
                    MatSample::with_intensity(MatKind::MetalBrassGold, 0.46, 0.85)
                } else if rgb[0] > rgb[2] * 1.55 && rgb[1] < 0.34 {
                    MatSample::new(MatKind::VelvetCloth, 0.95)
                } else {
                    MatSample::with_intensity(MatKind::MetalIron, 0.36, 0.85)
                }
            },
        },
        "charact/razoff_pupil.gf" => CharPbrSpec {
            key: "razoff_pupil",
            normal_strength: 0.20,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::eye(),
        },
        "charact/raz_ball.gf" => CharPbrSpec {
            key: "raz_ball",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 1.24),
        },
        "charact/raz_mine.gf" => CharPbrSpec {
            key: "raz_mine",
            normal_strength: 1.24,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 1.26),
        },

        // =====================================================================
        // Boss: Master Kaag
        // =====================================================================
        "charact/masterperso.gf" => CharPbrSpec {
            key: "masterperso",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Expressive wide-eyed Hoodlum pilot eyes (`u 0.56..0.70, v 0.12..0.25`)
                if (0.56..0.70).contains(&u) && (0.12..0.25).contains(&v) {
                    if is_white_eye_pixel(rgb) || is_hoodlum_glow_eye(rgb) {
                        MatSample::glow(0.62)
                    } else {
                        MatSample::eye()
                    }
                // Weathered planished bronze/brass armor dome (`u 0.34..0.68, v >= 0.66`)
                } else if (0.34..0.68).contains(&u) && v >= 0.66 {
                    MatSample::with_intensity(MatKind::MetalBrassGold, 0.52, 0.96)
                // Silver grommet eyelets along stitched seams
                } else if is_cool_metal_pixel(rgb) && luma(rgb) > 0.42 && ((0.20..0.38).contains(&v) || v > 0.78) {
                    MatSample::new(MatKind::MetalIron, 1.18)
                // Thick hand-sewn hemp stitching accents
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.44)
                // Weathered saddle-leather hood & gloves (warm terracotta-rust zones)
                } else if rgb[0] > 0.46 && rgb[0] > rgb[2] * 2.1 && rgb[1] < 0.36 {
                    MatSample::new(MatKind::Leather, 1.10)
                // Heavy hand-loomed Hoodlum burlap tunic & patched cloth
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.18)
                }
            },
        },
        "charact/masterportic.gf" => CharPbrSpec {
            key: "masterportic",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Left strip (`u < 0.22`) is stitched burlap sackcloth cladding on Kaag's legs/body!
                if u < 0.22 {
                    if is_stitch_accent(rgb) {
                        MatSample::new(MatKind::Stitching, 1.38)
                    } else {
                        MatSample::new(MatKind::BurlapCloth, 1.12)
                    }
                } else if (0.48..0.74).contains(&u) && (0.40..0.68).contains(&v) && is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 0.62)
                } else {
                    MatSample::new(MatKind::MetalIron, 0.62)
                }
            },
        },

        // =====================================================================
        // Boss: Céloche (Submarine Tripod)
        // =====================================================================
        "charact/celoche01.gf" => CharPbrSpec {
            key: "celoche01",
            normal_strength: 1.06,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 0.56),
        },
        "charact/celoche02.gf" => CharPbrSpec {
            key: "celoche02",
            normal_strength: 1.06,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 0.56),
        },
        "charact/celoche03.gf" => CharPbrSpec {
            key: "celoche03",
            normal_strength: 1.04,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.52 && v < 0.52 {
                    if (u - 0.25).hypot(v - 0.25) < 0.18 {
                        MatSample::eye() // glossy submarine porthole glass
                    } else if is_gold_brass_pixel(rgb) {
                        MatSample::new(MatKind::MetalBrassGold, 0.58)
                    } else {
                        MatSample::new(MatKind::MetalIron, 0.56)
                    }
                } else {
                    MatSample::new(MatKind::MetalIron, 0.56)
                }
            },
        },
        "charact/celoche04.gf" => CharPbrSpec {
            key: "celoche04",
            normal_strength: 1.04,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.24..0.52).contains(&u) && (0.20..0.72).contains(&v) && rgb[0] > rgb[2] * 1.4 {
                    MatSample::new(MatKind::Leather, 0.96)
                } else {
                    MatSample::new(MatKind::MetalIron, 0.56)
                }
            },
        },

        // =====================================================================
        // Boss: Horrible Machine (Boss Fly) & Razorfly
        // =====================================================================
        "charact/bossfly_body.gf" => CharPbrSpec {
            key: "bossfly_body",
            normal_strength: 1.04,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Glowing red skull-visor eyes (`u > 0.74, v 0.20..0.38`)
                if u > 0.74 && (0.20..0.38).contains(&v) && rgb[0] > 0.52 && rgb[1] < 0.28 {
                    MatSample::glow(0.94)
                // Round brass pressure-gauge glass dial (`(0.11, 0.68)`)
                } else if (u - 0.11).hypot(v - 0.68) < 0.105 && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if is_gold_brass_pixel(rgb) || (v > 0.48 && rgb[0] > rgb[2] * 1.25) {
                    MatSample::with_intensity(MatKind::MetalBrassGold, 0.42, 0.82)
                } else {
                    MatSample::new(MatKind::MetalIron, 0.58)
                }
            },
        },
        "charact/bossfly_propeller.gf" => CharPbrSpec {
            key: "bossfly_propeller",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, _, rgb, _| {
                if u > 0.54 && is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.26)
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.35)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.12)
                }
            },
        },
        "charact/razorfly01.gf" => CharPbrSpec {
            key: "razorfly01",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u > 0.52 && v < 0.56 && rgb[1] > rgb[2] * 1.15 && saturation(rgb) > 0.18 {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                } else {
                    MatSample::new(MatKind::MetalIron, 1.28)
                }
            },
        },
        "charact/razorfly02.gf" => CharPbrSpec {
            key: "razorfly02",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.50 && v < 0.34 {
                    MatSample::new(MatKind::WoodHewn, 1.15)
                } else if u < 0.48 && v < 0.48 {
                    MatSample::new(MatKind::BurlapCloth, 1.08)
                } else if u < 0.48 && (0.48..0.76).contains(&v) {
                    if is_white_eye_pixel(rgb) {
                        MatSample::eye() // gauge glass
                    } else {
                        MatSample::new(MatKind::MetalBrassGold, 0.62)
                    }
                } else {
                    MatSample::new(MatKind::MetalIron, 0.62)
                }
            },
        },
        "charact/razorfly_gun.gf" => CharPbrSpec {
            key: "razorfly_gun",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                if (0.30..0.68).contains(&u) && (0.34..0.68).contains(&v) {
                    MatSample::new(MatKind::BurlapCloth, 1.05)
                } else {
                    MatSample::new(MatKind::MetalIron, 1.28)
                }
            },
        },

        // =====================================================================
        // Secret Boss Monster: Xowar
        // =====================================================================
        "charact/xowar01.gf" => CharPbrSpec {
            key: "xowar01",
            normal_strength: 1.08,
            sss: 0.44,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(XOWAR_FUR),
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                if u < 0.12 && v > 0.88 {
                    MatSample::eye()
                } else if u > 0.88 && v < 0.16 {
                    MatSample::new(MatKind::TeethMouth, 0.45)
                } else if u > 0.50 && v < 0.52 {
                    MatSample::new(MatKind::SkinSoft, 0.52)
                } else {
                    MatSample::new(MatKind::FurCoat, 1.05)
                }
            },
        },
        "charact/xowar02.gf" => CharPbrSpec {
            key: "xowar02",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(XOWAR_FUR),
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::FurCoat, 1.08),
        },
        "charact/xowar03.gf" => CharPbrSpec {
            key: "xowar03",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(XOWAR_FUR),
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::FurCoat, 1.08),
        },

        // =====================================================================
        // Boss: Reflux (All 3 Boss Forms — Arena, Mutated Tower, Winged Finale)
        // =====================================================================
        "charact/ref_body.gf" => CharPbrSpec {
            key: "ref_body",
            normal_strength: 0.96,
            sss: 0.36,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, v, _, _| {
                if v < 0.28 || v > 0.76 {
                    MatSample::new(MatKind::VelvetCloth, 1.02)
                } else {
                    MatSample::new(MatKind::SkinDesertHide, 0.86)
                }
            },
        },
        "charact/ref_head.gf" => CharPbrSpec {
            key: "ref_head",
            normal_strength: 0.98,
            sss: 0.38,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.04..0.32).contains(&u) && (0.22..0.48).contains(&v) && is_white_eye_pixel(rgb) {
                    MatSample::glow(0.72)
                } else if u < 0.34 && (0.50..0.76).contains(&v) && luma(rgb) > 0.38 {
                    MatSample::new(MatKind::TeethMouth, 0.54)
                } else if u > 0.68 {
                    MatSample::new(MatKind::Leather, 0.96)
                } else {
                    MatSample::new(MatKind::SkinDesertHide, 0.88)
                }
            },
        },
        "charact/sceptreshine.gf" => CharPbrSpec {
            key: "sceptreshine",
            normal_strength: 0.65,
            sss: 0.72,
            sss_tint: [1.0, 0.68, 0.25],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                let y = luma(rgb);
                if y > 0.45 {
                    MatSample::glow((y * 0.92).clamp(0.42, 0.92))
                } else {
                    MatSample::new(MatKind::IceCrystal, 0.55)
                }
            },
        },
        "charact/ref_arms.gf" => CharPbrSpec {
            key: "ref_arms",
            normal_strength: 0.94,
            sss: 0.36,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.05)
                } else {
                    MatSample::new(MatKind::SkinDesertHide, 0.86)
                }
            },
        },
        "charact/ref_sceptre.gf" => CharPbrSpec {
            key: "ref_sceptre",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.24..0.52).contains(&u) && v < 0.22 && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.22)
                } else if is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.24)
                } else {
                    MatSample::new(MatKind::StoneCarved, 1.16)
                }
            },
        },
        "charact/ref_lum.gf" => CharPbrSpec {
            key: "ref_lum",
            normal_strength: 0.65,
            sss: 0.80,
            sss_tint: [0.35, 0.78, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                let y = luma(rgb);
                if y > 0.56 {
                    MatSample::glow((y * 0.95).clamp(0.45, 0.92))
                } else {
                    MatSample::new(MatKind::IceCrystal, 0.65)
                }
            },
        },
        "charact/reflux2_headmember.gf" => CharPbrSpec {
            key: "reflux2_headmember",
            normal_strength: 1.14,
            sss: 0.50,
            sss_tint: [0.85, 0.45, 0.22],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Molten amber-orange Leptys eyes & energy cracks!
                if rgb[0] > 0.68 && rgb[1] > 0.28 && rgb[2] < 0.30 && (rgb[0] - rgb[2]) > 0.38 {
                    MatSample::glow(0.92)
                } else if u < 0.44 && v > 0.58 {
                    MatSample::new(MatKind::MetalBrassGold, 1.20)
                } else {
                    MatSample::new(MatKind::SkinDesertHide, 1.08)
                }
            },
        },
        "charact/reflux_blob.gf" => CharPbrSpec {
            key: "reflux_blob",
            normal_strength: 1.05,
            sss: 0.60,
            sss_tint: [1.0, 0.52, 0.14],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if rgb[0] > 0.66 && rgb[1] > 0.36 && rgb[2] < 0.35 {
                    MatSample::glow(0.95)
                } else {
                    MatSample::new(MatKind::StoneCarved, 1.10)
                }
            },
        },

        _ => return None,
    };
    Some(spec)
}

fn classify_knaaren(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Upper-left Knaaren face (`u < 0.38, v < 0.48`)
    if u < 0.38 && v < 0.48 {
        if (0.14..0.32).contains(&u) && (0.14..0.28).contains(&v) && (is_white_eye_pixel(rgb) || is_hoodlum_glow_eye(rgb)) {
            return MatSample::glow(0.68);
        }
        if (0.04..0.35).contains(&u) && (0.34..0.46).contains(&v) && luma(rgb) > 0.38 {
            return MatSample::new(MatKind::TeethMouth, 0.62);
        }
        if v < 0.16 {
            return MatSample::new(MatKind::BurlapCloth, 1.12);
        }
        return MatSample::new(MatKind::SkinDesertHide, 1.02);
    }
    // Lower-left ochre woven Knaaren hood/cloak (`u < 0.38, v >= 0.48`)
    if u < 0.38 {
        return MatSample::new(MatKind::BurlapCloth, 1.15);
    }
    // Right runic wrap & bone charms (`u >= 0.68`)
    if u >= 0.68 {
        if luma(rgb) > 0.62 && saturation(rgb) < 0.25 {
            return MatSample::new(MatKind::StoneCarved, 1.08);
        }
        return MatSample::new(MatKind::BurlapCloth, 1.12);
    }
    // Center weathered desert hide arms & hands
    if luma(rgb) > 0.64 && v < 0.25 {
        MatSample::new(MatKind::TeethMouth, 0.58) // bone nails
    } else {
        MatSample::new(MatKind::SkinDesertHide, 1.02)
    }
}

fn classify_piranha(u: f32, v: f32, rgb: [f32; 3], armored: bool) -> MatSample {
    // Angry piranha eye (`piranha.gf` eye is at `u 0.20..0.48, v 0.28..0.52`; `piranhapeti.gf` at `0.38..0.56, 0.14..0.32`)
    let in_eye = if armored {
        (0.20..0.48).contains(&u) && (0.28..0.52).contains(&v)
    } else {
        (0.38..0.58).contains(&u) && (0.14..0.34).contains(&v)
    };
    if in_eye && (is_white_eye_pixel(rgb) || luma(rgb) < 0.22) {
        return MatSample::eye();
    }
    // Razor white teeth along right edge
    if u > 0.84 && v > 0.48 && luma(rgb) > 0.55 {
        return MatSample::new(MatKind::TeethMouth, 0.50);
    }
    // Armored jaw plate & glowing dive headlight on big Swamp Piranha
    if armored && v > 0.52 && u < 0.82 {
        if (u - 0.72).hypot(v - 0.88) < 0.095 && is_white_eye_pixel(rgb) {
            return MatSample::glow(0.88);
        }
        return MatSample::new(MatKind::MetalIron, 0.65);
    }
    MatSample::new(MatKind::ChitinShell, 0.82)
}

fn classify_begoniax_head(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Fiery orange-red witch hair tuft (`u 0.28..0.72, v 0.14..0.40`)
    if (0.28..0.72).contains(&u) && (0.14..0.40).contains(&v) && rgb[0] > rgb[1] * 1.40 {
        return MatSample::new(MatKind::HairStrands, 0.98);
    }
    // Leather wristbands on arms (`v 0.36..0.48`)
    if (0.36..0.48).contains(&v) && (u < 0.26 || u > 0.70) && rgb[0] > rgb[2] * 1.25 {
        return MatSample::new(MatKind::Leather, 0.95);
    }
    // Lower-left hammered antique copper cauldron (`u < 0.50, v >= 0.50`):
    // keep Sobel gentle (`0.28`) so painted shading never creates lumpy chrome blobs!
    if u < 0.50 && v >= 0.50 {
        return MatSample::with_intensity(MatKind::MetalBrassGold, 0.28, 0.72);
    }
    // Lower-right grumpy swamp-witch face (`u >= 0.50, v >= 0.50`)
    if u >= 0.50 && v >= 0.50 {
        if (0.64..0.90).contains(&u) && (0.62..0.76).contains(&v) && (is_white_eye_pixel(rgb) || is_hoodlum_glow_eye(rgb)) {
            return MatSample::eye();
        }
        return MatSample::new(MatKind::SkinWarty, 0.88);
    }
    // Upper pale warty hands
    MatSample::new(MatKind::SkinWarty, 0.80)
}

fn classify_razoff_body(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glossy eyeball (`u 0.34..0.46, v 0.45..0.58`)
    if (0.34..0.46).contains(&u) && (0.45..0.58).contains(&v) && is_white_eye_pixel(rgb) {
        return MatSample::eye();
    }
    // Upper-left mottled olive-green hunter skin & hands (`u < 0.48, v < 0.52`)
    if u < 0.48 && v < 0.52 {
        return MatSample::new(MatKind::SkinSoft, 0.55);
    }
    // Lower-left striped amber-gold satin breeches (`v 0.52..0.80`) & dark leather boots (`v >= 0.80`)
    if u < 0.45 {
        return if v < 0.80 {
            MatSample::new(MatKind::VelvetCloth, 0.98)
        } else {
            MatSample::new(MatKind::Leather, 1.00)
        };
    }
    // Right half: plush royal crimson hunting coat with gleaming 24k gold frog-braid embroidery!
    if is_gold_brass_pixel(rgb) && luma(rgb) > 0.44 {
        MatSample::new(MatKind::MetalBrassGold, 0.76)
    } else {
        MatSample::new(MatKind::VelvetCloth, 1.06)
    }
}
