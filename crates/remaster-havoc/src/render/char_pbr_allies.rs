//! Procedural PBR & High-Res Albedo Enhancement specs for **Companions, Story Allies,
//! Fairies, Ly, Regional Teensies, Teensie Doctors & Gumsi** (original 2003 geometry
//! preserved intact — zero geometry changes).

use super::char_pbr::{
    is_cool_metal_pixel, is_gold_brass_pixel, is_white_eye_pixel, luma, saturation, smoothstep,
    CharPbrSpec, MatKind, MatSample,
};
use crate::modern::FurLook;

/// Masks amphibian scales cleanly off Globox's hands (`|x| > 1.62` in rest pose),
/// which share the left belly UV oval in `charact/globox.gf`, so his hands stay silky-smooth.
pub fn globox_vertex_detail_scale(rest_pos: glam::Vec3) -> f32 {
    1.0 - smoothstep(1.62, 1.90, rest_pos.x.abs())
}

const ANDRE_FUR: FurLook = FurLook {
    length: 0.056,
    density: 58.0,
    taper: 1.72,
    droop: 0.008,
    tip_tint: [0.34, 0.38, 0.54],
    layers: 10,
};

const TEENMOUT_FUR: FurLook = FurLook {
    length: 0.036,
    density: 66.0,
    taper: 1.50,
    droop: 0.004,
    tip_tint: [0.84, 0.82, 0.78],
    layers: 8,
};

const FLAB_FUR: FurLook = FurLook {
    length: 0.062,
    density: 54.0,
    taper: 1.62,
    droop: 0.010,
    tip_tint: [0.22, 0.60, 0.74],
    layers: 10,
};

const GLUTE_FUR: FurLook = FurLook {
    length: 0.028,
    density: 72.0,
    taper: 1.62,
    droop: 0.003,
    tip_tint: [0.34, 0.76, 0.96],
    layers: 8,
};

pub fn spec_for_texture(tex_path: &str) -> Option<CharPbrSpec> {
    let spec = match tex_path {
        // =====================================================================
        // Globox & Friends
        // =====================================================================
        "charact/globox.gf" => CharPbrSpec {
            key: "globox",
            normal_strength: 0.72,
            sss: 0.76,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: Some(globox_vertex_detail_scale),
            classify: classify_globox,
        },
        "charact/globox_eyes.gf" => CharPbrSpec {
            key: "globox_eyes",
            normal_strength: 0.45,
            sss: 0.55,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_globox_eyes,
        },
        "charact/glob_sungla.gf" => CharPbrSpec {
            key: "glob_sungla",
            normal_strength: 0.85,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, v, _, _| {
                if v < 0.50 {
                    MatSample::eye()
                } else {
                    MatSample::new(MatKind::MetalBrassGold, 0.85)
                }
            },
        },
        "charact/iceglob.gf" => CharPbrSpec {
            key: "iceglob",
            normal_strength: 0.90,
            sss: 0.68,
            sss_tint: [0.46, 0.86, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::IceCrystal, 0.65),
        },
        "charact/chain_grapin.gf" => CharPbrSpec {
            key: "chain_grapin",
            normal_strength: 1.05,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 0.95),
        },
        "charact/flab_body.gf" => CharPbrSpec {
            key: "flab_body",
            normal_strength: 0.98,
            sss: 0.54,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(FLAB_FUR),
            vertex_detail_scale: None,
            classify: classify_flabar,
        },
        "charact/glute.gf" => CharPbrSpec {
            key: "glute",
            normal_strength: 0.88,
            sss: 0.56,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(GLUTE_FUR),
            vertex_detail_scale: None,
            classify: classify_glute,
        },
        "charact/dwarf_body.gf" => CharPbrSpec {
            key: "dwarf_body",
            normal_strength: 0.85,
            sss: 0.55,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u > 0.70 && v < 0.28 && luma(rgb) > 0.45 {
                    MatSample::eye()
                } else if u < 0.48 && v > 0.25 && v < 0.75 && luma(rgb) > 0.60 {
                    MatSample::new(MatKind::HairStrands, 0.80)
                } else if u < 0.48 {
                    MatSample::new(MatKind::BurlapCloth, 0.85)
                } else {
                    MatSample::new(MatKind::SkinSoft, 0.50)
                }
            },
        },

        // =====================================================================
        // Murfy & Manual
        // =====================================================================
        "charact/murfy.gf" => CharPbrSpec {
            key: "murfy",
            normal_strength: 0.88,
            sss: 0.64,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_murfy,
        },
        "charact/booklet.gf" => CharPbrSpec {
            key: "booklet",
            normal_strength: 0.85,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 0.85)
                } else {
                    MatSample::new(MatKind::PaperParchment, 0.75)
                }
            },
        },

        // =====================================================================
        // André (Dark Lum Chief)
        // =====================================================================
        "charact/darklumchief_01.gf" => CharPbrSpec {
            key: "darklumchief_01",
            normal_strength: 0.95,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(ANDRE_FUR),
            vertex_detail_scale: None,
            classify: classify_andre,
        },
        "charact/darklumchief_hair.gf" => CharPbrSpec {
            key: "darklumchief_hair",
            normal_strength: 0.85,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::HairStrands, 0.75),
        },
        "charact/darklumch_tongue.gf" => CharPbrSpec {
            key: "darklumch_tongue",
            normal_strength: 0.50,
            sss: 0.58,
            sss_tint: [0.95, 0.22, 0.52],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::TeethMouth, 0.25),
        },

        // =====================================================================
        // Fairies & Ly
        // =====================================================================
        "charact/ludivine.gf" => CharPbrSpec {
            key: "ludivine",
            normal_strength: 0.96,
            sss: 0.66,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_ludivine,
        },
        "charact/luisanes.gf" => CharPbrSpec {
            key: "luisanes",
            normal_strength: 0.75,
            sss: 0.76,
            sss_tint: [0.22, 0.78, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.34 && v < 0.42 && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if u > 0.50 && rgb[2] > 0.55 && luma(rgb) > 0.35 {
                    MatSample::glow(0.68)
                } else {
                    MatSample::new(MatKind::SkinSoft, 0.45)
                }
            },
        },
        "charact/fairylum.gf" => CharPbrSpec {
            key: "fairylum",
            normal_strength: 0.65,
            sss: 0.74,
            sss_tint: [1.0, 0.76, 0.46],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.28..0.52).contains(&u) && (0.14..0.38).contains(&v) && luma(rgb) < 0.32 {
                    MatSample::eye()
                } else if v > 0.60 && is_gold_brass_pixel(rgb) && luma(rgb) > 0.52 {
                    MatSample::glow(0.75)
                } else {
                    MatSample::new(MatKind::SkinSoft, 0.38)
                }
            },
        },
        "charact/ly_face.gf" => CharPbrSpec {
            key: "ly_face",
            normal_strength: 0.65,
            sss: 0.58,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.14..0.52).contains(&u) && (0.12..0.48).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.22) {
                    MatSample::eye()
                } else if u > 0.54 && v < 0.28 && rgb[2] > rgb[1] * 1.15 {
                    MatSample::new(MatKind::HairStrands, 0.65)
                } else if u > 0.66 && v > 0.76 && rgb[1] > rgb[0] * 1.2 {
                    MatSample::new(MatKind::VelvetCloth, 0.65)
                } else {
                    MatSample::new(MatKind::SkinSoft, 0.32)
                }
            },
        },
        "charact/ly_body.gf" => CharPbrSpec {
            key: "ly_body",
            normal_strength: 0.92,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, _, _| {
                if u > 0.66 && v < 0.48 {
                    MatSample::new(MatKind::Leather, 0.72)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 0.92)
                }
            },
        },

        // =====================================================================
        // Teensie Doctors, Regional Teensies & Highway Guard
        // =====================================================================
        "charact/tdoc_gestapo.gf" => CharPbrSpec {
            key: "tdoc_gestapo",
            normal_strength: 0.95,
            sss: 0.70,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_teensie_doc(u, v, rgb, true),
        },
        "charact/tdoc_beatnik.gf" => CharPbrSpec {
            key: "tdoc_beatnik",
            normal_strength: 0.92,
            sss: 0.70,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_teensie_doc(u, v, rgb, false),
        },
        "charact/tdoc_beatnik_hair.gf" => CharPbrSpec {
            key: "tdoc_beatnik_hair",
            normal_strength: 0.90,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::HairStrands, 0.85),
        },
        "charact/tdoc_zen.gf" => CharPbrSpec {
            key: "tdoc_zen",
            normal_strength: 0.92,
            sss: 0.70,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_teensie_doc(u, v, rgb, false),
        },
        "charact/teenmin.gf" => CharPbrSpec {
            key: "teenmin",
            normal_strength: 0.95,
            sss: 0.72,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.48 && v < 0.56 {
                    if (0.64..0.82).contains(&u) && (0.08..0.28).contains(&v) && luma(rgb) < 0.30 {
                        MatSample::eye()
                    } else {
                        MatSample::new(MatKind::SkinSoft, 0.42)
                    }
                } else if u >= 0.34 && u < 0.50 && v >= 0.56 {
                    MatSample::new(MatKind::WoodHewn, 1.05)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 0.92)
                }
            },
        },
        "charact/teenmout.gf" => CharPbrSpec {
            key: "teenmout",
            normal_strength: 0.95,
            sss: 0.72,
            sss_tint: [0.0, 0.0, 0.0],
            fur: Some(TEENMOUT_FUR),
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.36 {
                    MatSample::new(MatKind::FurCoat, 0.90)
                } else if u < 0.50 {
                    MatSample::new(MatKind::BurlapCloth, 1.05)
                } else if v < 0.50 {
                    if (0.66..0.84).contains(&u) && (0.06..0.24).contains(&v) && luma(rgb) < 0.32 {
                        MatSample::eye()
                    } else {
                        MatSample::new(MatKind::SkinSoft, 0.40)
                    }
                } else if v < 0.72 {
                    MatSample::new(MatKind::VelvetCloth, 0.85)
                } else {
                    MatSample::new(MatKind::Leather, 0.95)
                }
            },
        },
        "charact/teensi_forest.gf" => CharPbrSpec {
            key: "teensi_forest",
            normal_strength: 0.98,
            sss: 0.74,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.50 {
                    if (0.68..0.84).contains(&u) && (0.14..0.34).contains(&v) && luma(rgb) < 0.34 {
                        MatSample::eye()
                    } else {
                        MatSample::new(MatKind::SkinSoft, 0.42)
                    }
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.15)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 1.05)
                }
            },
        },
        "charact/twood_stick.gf" => CharPbrSpec {
            key: "twood_stick",
            normal_strength: 1.05,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::WoodHewn, 1.05),
        },
        "charact/skate_guard.gf" => CharPbrSpec {
            key: "skate_guard",
            normal_strength: 1.0,
            sss: 0.60,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.76 && v < 0.50 {
                    if (0.82..0.96).contains(&u) && (0.08..0.28).contains(&v) && luma(rgb) < 0.32 {
                        MatSample::eye()
                    } else {
                        MatSample::new(MatKind::SkinSoft, 0.42)
                    }
                } else if (0.14..0.52).contains(&u) {
                    MatSample::new(MatKind::MetalIron, 1.10)
                } else if u >= 0.48 && v >= 0.50 {
                    MatSample::new(MatKind::MetalBrassGold, 0.80)
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.05)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 0.90)
                }
            },
        },
        "charact/skate_guard02.gf" => CharPbrSpec {
            key: "skate_guard02",
            normal_strength: 0.60,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if rgb[0] > 0.32 {
                    MatSample::glow((rgb[0] * 0.95).clamp(0.35, 0.92))
                } else {
                    MatSample::new(MatKind::MetalIron, 0.65)
                }
            },
        },

        // =====================================================================
        // Gumsi (Knaaren Child King) & Leptys Sceptre
        // =====================================================================
        "charact/gum_head.gf" => CharPbrSpec {
            key: "gum_head",
            normal_strength: 0.96,
            sss: 0.48,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.48 && v < 0.50 {
                    // Claws / finger nails on hand
                    if is_gold_brass_pixel(rgb) && luma(rgb) > 0.50 {
                        MatSample::new(MatKind::TeethMouth, 0.65)
                    } else {
                        MatSample::new(MatKind::SkinDesertHide, 0.85)
                    }
                } else if u < 0.48 && v >= 0.54 {
                    if is_gold_brass_pixel(rgb) {
                        MatSample::new(MatKind::MetalBrassGold, 1.10)
                    } else {
                        MatSample::new(MatKind::VelvetCloth, 0.95)
                    }
                } else if (0.58..0.92).contains(&u) && (0.34..0.60).contains(&v) && (rgb[2] > 0.45 || is_gold_brass_pixel(rgb)) {
                    MatSample::eye()
                } else {
                    MatSample::new(MatKind::SkinDesertHide, 0.92)
                }
            },
        },
        "charact/gum_crown.gf" => CharPbrSpec {
            key: "gum_crown",
            normal_strength: 1.12,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.48 && v < 0.52 && (is_gold_brass_pixel(rgb) || (rgb[2] > rgb[0] * 1.15 && rgb[1] > 0.35)) {
                    MatSample::new(MatKind::MetalBrassGold, 1.25)
                } else {
                    MatSample::new(MatKind::StoneCarved, 1.18)
                }
            },
        },
        "charact/sceptre.gf" => CharPbrSpec {
            key: "sceptre",
            normal_strength: 1.12,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                // Glowing blue scarab jewel on left & glowing Leptys eye on right!
                if u < 0.48 && (0.38..0.88).contains(&v) && rgb[2] > rgb[0] * 1.35 && rgb[2] > 0.25 {
                    MatSample::glow((rgb[2] * 0.95).clamp(0.45, 0.90))
                } else if u >= 0.56 && (0.14..0.38).contains(&v) && rgb[2] > rgb[0] * 1.15 && luma(rgb) > 0.35 {
                    MatSample::glow(0.88)
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.15)
                } else if is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.15)
                } else {
                    MatSample::new(MatKind::StoneCarved, 1.10)
                }
            },
        },

        // =====================================================================
        // Rayman Extras
        // =====================================================================
        "charact/teen_ghost01_ad.gf" => CharPbrSpec {
            key: "teen_ghost01",
            normal_strength: 0.68,
            sss: 0.85,
            sss_tint: [0.32, 0.88, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.64..0.80).contains(&u) && (0.20..0.40).contains(&v) && luma(rgb) < 0.34 {
                    MatSample::eye()
                } else if u < 0.46 || luma(rgb) > 0.74 {
                    MatSample::glow(0.48)
                } else {
                    MatSample::new(MatKind::VelvetCloth, 0.62)
                }
            },
        },
        "charact/teen_ghost02_ad.gf" => CharPbrSpec {
            key: "teen_ghost02",
            normal_strength: 0.55,
            sss: 0.85,
            sss_tint: [0.32, 0.88, 1.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if luma(rgb) > 0.58 {
                    MatSample::glow(0.42)
                } else {
                    MatSample::new(MatKind::IceCrystal, 0.45)
                }
            },
        },
        "charact/ray_heli_rotor.gf" => CharPbrSpec {
            key: "ray_heli_rotor",
            normal_strength: 0.95,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 0.60)
                } else {
                    MatSample::new(MatKind::MetalIron, 0.65)
                }
            },
        },
        "charact/ray_tongue.gf" => CharPbrSpec {
            key: "ray_tongue",
            normal_strength: 0.45,
            sss: 0.62,
            sss_tint: [0.95, 0.32, 0.42],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::TeethMouth, 0.25),
        },

        _ => return None,
    };
    Some(spec)
}

fn classify_globox(u: f32, v: f32, _rgb: [f32; 3], _a: f32) -> MatSample {
    // 1. Glossy wet frog eyeballs (strictly flat mirror-smooth cornea, zero scales)
    let d_le = ((u - 0.273) / 0.054).hypot((v - 0.055) / 0.058);
    let d_re = ((u - 0.734) / 0.032).hypot((v - 0.038) / 0.046);
    if d_le < 1.0 || d_re < 1.0 {
        return MatSample::eye();
    }
    // 2. Damp inner mouth palate & tooth strip
    if u < 0.246 && v < 0.342 {
        return MatSample::new(MatKind::TeethMouth, 0.35);
    }
    // 3. Soft smooth frog palms (zero heavy scales)
    if u > 0.750 && v < 0.246 {
        return MatSample::new(MatKind::SkinSoft, 0.38);
    }
    // 4. Webbed frog feet (gentle scale texture)
    if u > 0.748 && v < 0.500 {
        return MatSample::with_intensity(MatKind::SkinAmphibian, 0.62, 0.70);
    }
    // 5. Creamy-yellow plush belly ovals (wraps horizontally across u=0 / u=1)
    let du_belly = u.min(1.0 - u);
    let d_belly = (du_belly / 0.238).hypot((v - 0.768) / 0.220);
    if d_belly < 1.0 {
        return MatSample::with_intensity(MatKind::SkinAmphibian, 0.36, 0.42);
    }
    // 6. Blue amphibian dorsal & flank skin (subtle smooth pebble scales, satin crowns, matte grooves)
    MatSample::with_intensity(MatKind::SkinAmphibian, 0.68, 0.78)
}

fn classify_globox_eyes(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // 4 blinking eye animation frames in 2×2 grid; bright cyan-white orb centers are glossy corneas.
    let lu = (u * 2.0).fract();
    let lv = (v * 2.0).fract();
    let dist = (lu - 0.50).hypot(lv - 0.50);
    if dist < 0.38 && (is_white_eye_pixel(rgb) || luma(rgb) > 0.52) {
        MatSample::eye()
    } else {
        MatSample::new(MatKind::SkinSoft, 0.35)
    }
}

fn classify_murfy(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Bottom-right glossy white eyeball & dark glossy pupil
    if u >= 0.68 && v >= 0.44 {
        return MatSample::eye();
    }
    // Spotted golden-yellow collar/gloves (`u 0.44..0.72, v 0.36..0.62`)
    if (0.44..0.72).contains(&u) && (0.36..0.62).contains(&v) && rgb[0] > 0.52 && rgb[1] > 0.42 && rgb[2] < 0.35 {
        return MatSample::new(MatKind::VelvetCloth, 0.85);
    }
    // Striped green-black tunic & burgundy collar (`u < 0.62, v < 0.48`)
    if u < 0.62 && v < 0.48 {
        return MatSample::new(MatKind::VelvetCloth, 0.96);
    }
    // White teeth inside Murfy's wide grin
    if v >= 0.52 && u < 0.68 && luma(rgb) > 0.80 && saturation(rgb) < 0.25 {
        return MatSample::new(MatKind::TeethMouth, 0.35);
    }
    // Smooth lime-green fairy skin (warm SSS, gentle Sobel so face never smudges)
    MatSample::new(MatKind::SkinSoft, 0.34)
}

fn classify_andre(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Giant bulging yellow-white angry eye (`u 0.14..0.52, v 0.10..0.49`) — ZERO fur!
    if (0.14..0.52).contains(&u) && (0.10..0.49).contains(&v) && luma(rgb) > 0.26 {
        return MatSample::eye();
    }
    // Snarling teeth band (`u < 0.50, v 0.49..0.68`) — ZERO fur!
    if u < 0.50 && (0.49..0.68).contains(&v) && luma(rgb) > 0.24 {
        return MatSample::new(MatKind::TeethMouth, 0.50);
    }
    // Small bright pupil specular dot (`u 0.50..0.66, v 0.80..0.96`)
    if (0.50..0.66).contains(&u) && (0.80..0.96).contains(&v) && luma(rgb) > 0.42 {
        return MatSample::eye();
    }
    // Shaggy midnight-blue Dark Lum fur coat (matte roughness ~0.90 + 3D fur shells!)
    MatSample::new(MatKind::FurCoat, 0.92)
}

fn classify_glute(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glossy eyes + pupils (`u < 0.31, v 0.42..0.61`) — strictly fur-free!
    if u < 0.31 && (0.42..0.61).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.24) {
        return MatSample::eye();
    }
    // Smooth glossy yellow-amber keratin beak (`v < 0.43`) — strictly fur-free!
    if v < 0.43 && rgb[0] > 0.42 && rgb[0] > rgb[2] * 1.28 {
        return MatSample::new(MatKind::TeethMouth, 0.42);
    }
    // Webbed orange-yellow feet & tail tip (`v >= 0.52`) — strictly fur-free!
    if v >= 0.52 && rgb[0] > 0.38 && rgb[0] > rgb[2] * 1.25 {
        return MatSample::new(MatKind::SkinSoft, 0.48);
    }
    // Soft downy blue-teal body, head crest & striped tail -> 3D GPU shell fur!
    MatSample::new(MatKind::FurCoat, 0.88)
}

fn classify_flabar(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glossy dark-blue-rimmed eye (`u > 0.84, v 0.58..0.72`) — strictly fur-free!
    if u > 0.84 && (0.58..0.72).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.24) {
        return MatSample::eye();
    }
    // Enamel claw/tooth tip (`u 0.36..0.46, v < 0.14`) — strictly fur-free!
    if (0.36..0.46).contains(&u) && v < 0.14 && luma(rgb) > 0.48 {
        return MatSample::new(MatKind::TeethMouth, 0.45);
    }
    // Ribbed dark-brown keratin horns (`u 0.51..0.82, v 0.42..0.78`) — strictly fur-free!
    if (0.51..0.82).contains(&u) && (0.42..0.78).contains(&v) && rgb[2] < rgb[0] + 0.08 && !(rgb[0] > 0.62 && rgb[1] > 0.38 && rgb[2] < 0.35) {
        return MatSample::new(MatKind::Leather, 1.08);
    }
    // Warm spotted orange-peach face (`u > 0.79, v > 0.51`) & limbs/paws — strictly fur-free!
    if (u > 0.79 && v > 0.51 && rgb[0] > rgb[2] * 1.12)
        || ((0.36..0.76).contains(&u) && v < 0.83 && rgb[0] > rgb[2] * 1.14)
    {
        return MatSample::new(MatKind::SkinSoft, 0.52);
    }
    // Lush deep-teal shaggy pelt -> 3D GPU shell fur!
    MatSample::new(MatKind::FurCoat, 0.96)
}

fn classify_ludivine(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glossy fairy eyes on bottom-right face (`u 0.600..0.668, v 0.760..0.818`, vivid blue iris + dark pupil)
    if (0.600..0.668).contains(&u)
        && (0.760..0.818).contains(&v)
        && (rgb[2] > rgb[0] + 0.08 || luma(rgb) < 0.25 || is_white_eye_pixel(rgb))
    {
        return MatSample::eye();
    }
    // Silky directional auburn hair locks (`u < 0.42, v 0.36..0.74`) & upper-right hair cap above brow
    if (u < 0.42 && (0.36..0.74).contains(&v))
        || (u >= 0.56 && (0.50..0.76).contains(&v) && luma(rgb) < 0.38)
    {
        return MatSample::new(MatKind::HairStrands, 0.84);
    }
    // Bottom-left scalloped crimson & embroidered gold diamond dress hem + gold pom-poms (`u < 0.52, v >= 0.74`)
    if u < 0.52 && v >= 0.74 {
        if is_gold_brass_pixel(rgb) && rgb[1] > 0.36 {
            return MatSample::new(MatKind::MetalBrassGold, 0.95);
        }
        return MatSample::new(MatKind::VelvetCloth, 1.02);
    }
    // Mid-left crimson velvet & gold brocade striped sash (`u < 0.57, v 0.24..0.38`)
    if u < 0.57 && (0.24..0.38).contains(&v) {
        if is_gold_brass_pixel(rgb) && rgb[1] > 0.38 {
            return MatSample::new(MatKind::MetalBrassGold, 0.92);
        }
        return MatSample::new(MatKind::VelvetCloth, 1.00);
    }
    // Center-right fairy hands (`u 0.41..0.80, v 0.38..0.74`) & bottom-right storybook porcelain face (`u >= 0.52, v >= 0.52`)
    if ((0.41..0.80).contains(&u) && (0.38..0.74).contains(&v) && rgb[0] > 0.28)
        || (u >= 0.52 && v >= 0.52 && luma(rgb) > 0.16)
    {
        return MatSample::new(MatKind::SkinSoft, 0.36);
    }
    // Deep-crimson mushroom-spotted plush velvet witch hat & pleated dress (fine twill + Charlie sheen!)
    if is_gold_brass_pixel(rgb) && rgb[1] > 0.42 {
        return MatSample::with_intensity(MatKind::VelvetCloth, 0.88, 1.08);
    }
    MatSample::new(MatKind::VelvetCloth, 1.02)
}

fn classify_teensie_doc(u: f32, v: f32, rgb: [f32; 3], is_otto: bool) -> MatSample {
    // Otto Psi's circular silver head-mirror tucked in the bottom-right corner (`u > 0.88, v > 0.86`)
    if is_otto && u > 0.88 && v > 0.86 {
        return MatSample::new(MatKind::MetalIron, 0.55);
    }
    // Right half: crisp woven hospital lab coat
    if u >= 0.47 {
        return MatSample::new(MatKind::VelvetCloth, 0.86);
    }
    // Upper-left: Teensie nose & face with glossy dark eye (`u 0.12..0.22, v 0.08..0.24`)
    if u < 0.25 && v < 0.48 {
        if (0.12..0.23).contains(&u) && (0.08..0.24).contains(&v) && luma(rgb) < 0.30 {
            return MatSample::eye();
        }
        return MatSample::new(MatKind::SkinSoft, 0.42);
    }
    // Upper-center (`u 0.25..0.47, v < 0.52`): dark leather coat/hat or velvet beanie
    if v < 0.52 {
        if is_otto && is_cool_metal_pixel(rgb) && luma(rgb) > 0.55 {
            return MatSample::new(MatKind::MetalIron, 0.65);
        }
        return MatSample::new(MatKind::Leather, 0.90);
    }
    // Lower-left trousers, vest & brass belt accents
    if is_gold_brass_pixel(rgb) {
        MatSample::new(MatKind::VelvetCloth, 0.96)
    } else {
        MatSample::new(MatKind::VelvetCloth, 0.92)
    }
}
