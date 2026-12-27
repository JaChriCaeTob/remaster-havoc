//! Procedural PBR & High-Res Albedo Enhancement specs for **ALL Hoodlum Enemies &
//! Hoodlum Contraptions** (Hoodmongers Standard/Officer/Soldier/L15, Slapdash,
//! Hoodboom, Hoodstyler, Hoodsorcerer, Grim Keeper, Heckler, Spinneroo, Lavomatrix,
//! Hoodoctor, and vehicles/machines — keeping original 2003 geometry 100% intact).

use super::char_pbr::{
    is_cool_metal_pixel, is_gold_brass_pixel, is_hoodlum_glow_eye, is_stitch_accent,
    is_white_eye_pixel, luma, CharPbrSpec, MatKind, MatSample,
};

pub fn spec_for_texture(tex_path: &str) -> Option<CharPbrSpec> {
    let spec = match tex_path {
        // =====================================================================
        // Hoodmongers (Standard, Officer/Elite, Soldier, Leptys L15 Turret)
        // =====================================================================
        "charact/cagsniper.gf" => CharPbrSpec {
            key: "cagsniper",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_hoodmonger(u, v, rgb, false),
        },
        "charact/cagsniper_elite.gf" => CharPbrSpec {
            key: "cagsniper_elite",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_hoodmonger(u, v, rgb, true),
        },
        "charact/cagsniper2.gf" => CharPbrSpec {
            key: "cagsniper2",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| classify_hoodmonger(u, v, rgb, false),
        },
        "charact/cagsniperl15.gf" => CharPbrSpec {
            key: "cagsniperl15",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_hoodmonger_l15,
        },
        "charact/cagsniper_card.gf" => CharPbrSpec {
            key: "cagsniper_card",
            normal_strength: 0.70,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::PaperParchment, 0.65),
        },

        // =====================================================================
        // Slapdash (Hoodblaster) & Paddle
        // =====================================================================
        "charact/cagbaffe.gf" => CharPbrSpec {
            key: "cagbaffe",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_slapdash,
        },
        "charact/cagbaffe_baffe.gf" => CharPbrSpec {
            key: "cagbaffe_baffe",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if v < 0.22 {
                    MatSample::new(MatKind::WoodHewn, 1.20)
                } else if u >= 0.56 {
                    if is_gold_brass_pixel(rgb) {
                        MatSample::new(MatKind::MetalBrassGold, 1.15)
                    } else {
                        MatSample::new(MatKind::WoodHewn, 1.15)
                    }
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.40)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.05)
                }
            },
        },

        // =====================================================================
        // Hoodboom (Artilleur) & Wooden Stilts
        // =====================================================================
        "charact/cagartilleur.gf" => CharPbrSpec {
            key: "cagartilleur",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_hoodboom,
        },
        "charact/echasses.gf" => CharPbrSpec {
            key: "echasses",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                let rope1 = (0.10..0.42).contains(&u) && (0.44..0.74).contains(&v);
                let rope2 = (0.62..0.92).contains(&u) && (0.24..0.54).contains(&v);
                if (rope1 || rope2) && luma(rgb) > 0.38 {
                    MatSample::new(MatKind::Stitching, 1.40)
                } else {
                    MatSample::new(MatKind::WoodHewn, 1.25)
                }
            },
        },

        // =====================================================================
        // Hoodstyler (Hoodstormer) Body & Propeller Wing
        // =====================================================================
        "charact/cagoustic01.gf" => CharPbrSpec {
            key: "cagoustic01",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_hoodstyler_body,
        },
        "charact/cagoustic02.gf" => CharPbrSpec {
            key: "cagoustic02",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u >= 0.78 {
                    MatSample::new(MatKind::MetalIron, 1.32)
                } else if u < 0.24 {
                    MatSample::new(MatKind::WoodHewn, 1.20)
                } else if is_stitch_accent(rgb) && v > 0.75 {
                    MatSample::new(MatKind::Stitching, 1.35)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },

        // =====================================================================
        // Hoodsorcerer (Starry Velvet Cloak & Embroidered Moons/Stars)
        // =====================================================================
        "charact/cagsorcier.gf" => CharPbrSpec {
            key: "cagsorcier",
            normal_strength: 1.14,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_hoodsorcerer,
        },

        // =====================================================================
        // Grim Keeper (Bouclius) Body & Timber Shield
        // =====================================================================
        "charact/bouclius_body.gf" => CharPbrSpec {
            key: "bouclius_body",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_grim_keeper,
        },
        "charact/bouclius_shield.gf" => CharPbrSpec {
            key: "bouclius_shield",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_stitch_accent(rgb) || is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.35)
                } else {
                    MatSample::new(MatKind::WoodHewn, 1.30)
                }
            },
        },

        // =====================================================================
        // Heckler (Hoodlock) Body & Riveted Iron Helmet
        // =====================================================================
        "charact/hrolkbody.gf" => CharPbrSpec {
            key: "hrolkbody",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_heckler_body,
        },
        "charact/hrolkhelmet.gf" => CharPbrSpec {
            key: "hrolkhelmet",
            normal_strength: 1.24,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_heckler_helmet,
        },

        // =====================================================================
        // Hoodlum Spinneroo (Caggarde)
        // =====================================================================
        "charact/caggarde_bodymul.gf" => CharPbrSpec {
            key: "caggarde_bodymul",
            normal_strength: 1.20,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_spinneroo,
        },
        "charact/caggarde_ball_mul.gf" => CharPbrSpec {
            key: "caggarde_ball_mul",
            normal_strength: 1.15,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 1.15),
        },

        // =====================================================================
        // Lavomatrix (Hoodflyer) Body & Glider Wing
        // =====================================================================
        "charact/cagflap_body.gf" => CharPbrSpec {
            key: "cagflap_body",
            normal_strength: 1.14,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.42..0.64).contains(&u) && v > 0.64 && is_cool_metal_pixel(rgb) {
                    MatSample::new(MatKind::MetalIron, 1.25)
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.38)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.12)
                }
            },
        },
        "charact/cagflap_wing.gf" => CharPbrSpec {
            key: "cagflap_wing",
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.44 && v > 0.56 {
                    MatSample::new(MatKind::MetalBrassGold, 1.10)
                } else if u > 0.68 && v > 0.74 {
                    if is_hoodlum_glow_eye(rgb) {
                        MatSample::glow(0.80)
                    } else {
                        MatSample::new(MatKind::BurlapCloth, 1.10)
                    }
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.32)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },

        // =====================================================================
        // Hoodoctor / Grenadier Carrier (`cagoufiole.gf`)
        // =====================================================================
        "charact/cagoufiole.gf" => CharPbrSpec {
            key: "cagoufiole",
            normal_strength: 1.14,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.46..0.68).contains(&u) && (0.04..0.24).contains(&v) && is_white_eye_pixel(rgb) {
                    MatSample::glow(0.75)
                } else if u >= 0.24 && v >= 0.44 {
                    MatSample::new(MatKind::VelvetCloth, 1.12)
                } else if u < 0.24 && v >= 0.52 {
                    MatSample::new(MatKind::Leather, 1.05)
                } else if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.35)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },

        // =====================================================================
        // Hoodlum Vehicles, Contraptions & Aux Props
        // =====================================================================
        "charact/dirigible03.gf" => CharPbrSpec {
            key: "dirigible03",
            normal_strength: 1.12,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, rgb, _| {
                if is_stitch_accent(rgb) {
                    MatSample::new(MatKind::Stitching, 1.35)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.10)
                }
            },
        },
        "charact/mano01.gf" => CharPbrSpec {
            key: "mano01",
            normal_strength: 1.05,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::BurlapCloth, 1.05),
        },
        "charact/mano02.gf" => CharPbrSpec {
            key: "mano02",
            normal_strength: 1.05,
            sss: 0.35,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.64..0.90).contains(&u) && (0.38..0.68).contains(&v) && is_white_eye_pixel(rgb) {
                    MatSample::eye()
                } else if u > 0.34 && v < 0.30 {
                    MatSample::new(MatKind::SkinSoft, 0.65)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.05)
                }
            },
        },
        "charact/railsurf.gf" => CharPbrSpec {
            key: "railsurf",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u > 0.72 && v > 0.78 && rgb[0] > 0.65 && rgb[1] > 0.45 {
                    MatSample::glow(0.85)
                } else if u >= 0.50 && v < 0.65 {
                    MatSample::new(MatKind::MetalIron, 0.95)
                } else if is_gold_brass_pixel(rgb) {
                    MatSample::new(MatKind::MetalBrassGold, 1.10)
                } else {
                    MatSample::new(MatKind::WoodHewn, 1.05)
                }
            },
        },
        "charact/shuttle01.gf" => CharPbrSpec {
            key: "shuttle01",
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if (0.20..0.34).contains(&u) && (0.48..0.66).contains(&v) && rgb[2] > rgb[0] * 1.1 {
                    MatSample::eye()
                } else if u >= 0.50 && v >= 0.25 {
                    MatSample::new(MatKind::MetalIron, 1.25)
                } else if u >= 0.28 && v < 0.26 {
                    MatSample::new(MatKind::BurlapCloth, 1.05)
                } else {
                    MatSample::new(MatKind::BurlapCloth, 1.08)
                }
            },
        },
        "charact/grapmachine.gf" => CharPbrSpec {
            key: "grapmachine",
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 1.25),
        },
        "charact/plum_machine.gf" => CharPbrSpec {
            key: "plum_machine",
            normal_strength: 1.20,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, v, _, _| {
                if v < 0.46 {
                    MatSample::new(MatKind::MetalIron, 1.25)
                } else {
                    MatSample::new(MatKind::WoodHewn, 1.22)
                }
            },
        },

        _ => return None,
    };
    Some(spec)
}

fn classify_hoodmonger(u: f32, v: f32, rgb: [f32; 3], elite: bool) -> MatSample {
    // Bottom-left eye badge (`u < 0.12, v > 0.88`)
    if u < 0.12 && v > 0.88 {
        return if is_hoodlum_glow_eye(rgb) {
            MatSample::glow(0.82)
        } else {
            MatSample::eye()
        };
    }
    // Officer/Elite brocade & gold embroidery
    if elite {
        if is_gold_brass_pixel(rgb) && luma(rgb) > 0.46 {
            return MatSample::new(MatKind::MetalBrassGold, 1.15);
        }
        if is_stitch_accent(rgb) {
            return MatSample::new(MatKind::Stitching, 1.40);
        }
        return MatSample::new(MatKind::VelvetCloth, 1.12);
    }
    // Standard / Soldier: rustic hand-stitched burlap + dark hood seams
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.42)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.15)
    }
}

fn classify_hoodmonger_l15(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Upper-right riveted metal & brass gauge assembly (`u >= 0.48, v < 0.50`)
    if u >= 0.48 && v < 0.50 {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 1.20)
        } else {
            MatSample::new(MatKind::MetalIron, 1.25)
        };
    }
    // Glowing eye peering out of lower-left orange hood
    if (0.24..0.40).contains(&u) && (0.62..0.76).contains(&v) && (is_hoodlum_glow_eye(rgb) || is_white_eye_pixel(rgb)) {
        return MatSample::glow(0.84);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.42)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.15)
    }
}

fn classify_slapdash(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Bright glossy Slapdash eyeball (`u > 0.80, v 0.58..0.72`)
    if u > 0.80 && (0.58..0.72).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.16) {
        return MatSample::eye();
    }
    // Black leather belt & brass trim (`u 0.58..0.90, v 0.54..0.68`)
    if (0.58..0.86).contains(&u) && (0.54..0.68).contains(&v) {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 1.15)
        } else {
            MatSample::new(MatKind::Leather, 1.05)
        };
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.40)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.15)
    }
}

fn classify_hoodboom(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Center glossy eyeball (`(0.415, 0.560)`)
    if (u - 0.415).hypot(v - 0.560) < 0.055 {
        return MatSample::eye();
    }
    // Upper-right iron mesh & steel plates (`u > 0.75, v < 0.42`)
    if u > 0.75 && v < 0.42 {
        return MatSample::new(MatKind::MetalIron, 1.28);
    }
    // Bottom decorative leather & brass trim strip (`v > 0.78, u < 0.75`)
    if v > 0.78 && u < 0.75 {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 1.12)
        } else {
            MatSample::new(MatKind::Leather, 1.05)
        };
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.42)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.16)
    }
}

fn classify_hoodstyler_body(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Blue glass goggle lens (`(0.68, 0.14)`)
    if (u - 0.68).hypot(v - 0.14) < 0.052 {
        return MatSample::eye();
    }
    // Bottom-right riveted steel propeller housing (`u >= 0.46, v >= 0.72`)
    if u >= 0.46 && v >= 0.72 {
        return MatSample::new(MatKind::MetalIron, 1.30);
    }
    // Mid-right coopered wooden barrel staves (`u >= 0.46, v 0.38..0.72`)
    if u >= 0.46 && (0.38..0.72).contains(&v) {
        return MatSample::new(MatKind::WoodHewn, 1.24);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.40)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.14)
    }
}

fn classify_hoodsorcerer(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glossy eyeball (`u 0.68..0.80, v 0.56..0.70`)
    if (0.68..0.80).contains(&u) && (0.56..0.70).contains(&v) {
        return MatSample::eye();
    }
    // Bottom-right metallic clasps/teeth
    if u > 0.76 && v > 0.80 {
        return MatSample::new(MatKind::MetalBrassGold, 1.05);
    }
    // Gleaming embroidered golden moons & stars strictly on the crimson starry robe panels
    // (`u < 0.27` or `u 0.27..0.54, v > 0.52`), keeping the yellow-green scalloped cloth
    // shoulder cape, collar & gloves plush woven fabric instead of shiny metal!
    let on_crimson_robe = u < 0.27 || (u < 0.54 && v > 0.52);
    if on_crimson_robe && is_gold_brass_pixel(rgb) && luma(rgb) > 0.46 {
        return MatSample::new(MatKind::MetalBrassGold, 1.00);
    }
    // Plush starry velvet wizard robe & stitched hood/collar/gloves
    if u >= 0.68 && v < 0.56 {
        MatSample::new(MatKind::BurlapCloth, 1.08)
    } else {
        MatSample::new(MatKind::VelvetCloth, 1.04)
    }
}

fn classify_grim_keeper(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Bottom-left eyeball
    if u < 0.12 && v > 0.88 {
        return MatSample::eye();
    }
    // Mid-left hammered bronze pauldron orb (`u < 0.28, v 0.48..0.76`)
    if u < 0.28 && (0.48..0.76).contains(&v) {
        return MatSample::new(MatKind::MetalBrassGold, 1.12);
    }
    // Center metal grill / teeth clasp (`u 0.44..0.74, v 0.50..0.74`)
    if (0.44..0.74).contains(&u) && (0.50..0.74).contains(&v) {
        return MatSample::new(MatKind::MetalIron, 1.25);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.40)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.14)
    }
}

fn classify_heckler_body(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Center glossy eye (`u 0.34..0.46, v 0.48..0.60`)
    if (0.34..0.46).contains(&u) && (0.48..0.60).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.20) {
        return MatSample::eye();
    }
    // Heavy stitched hemp waist band (`v 0.28..0.46`)
    if (0.28..0.46).contains(&v) && is_stitch_accent(rgb) {
        return MatSample::new(MatKind::Stitching, 1.45);
    }
    // Bronze armor rim (`u 0.40..0.52, v 0.58..0.88`)
    if (0.40..0.52).contains(&u) && (0.58..0.88).contains(&v) {
        return MatSample::new(MatKind::MetalBrassGold, 1.15);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.40)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.15)
    }
}

fn classify_heckler_helmet(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Upper-right riveted iron helmet faceplate (`u >= 0.48, v < 0.50`)
    if u >= 0.48 && v < 0.50 {
        return MatSample::new(MatKind::MetalIron, 1.36);
    }
    // Lower-right weathered iron neck guard (`u >= 0.48, v >= 0.50`)
    if u >= 0.48 {
        return MatSample::new(MatKind::MetalIron, 1.28);
    }
    // Left half: riveted iron armor ribs over thick worn leather harness straps
    if is_cool_metal_pixel(rgb) || u < 0.12 {
        MatSample::new(MatKind::MetalIron, 1.30)
    } else {
        MatSample::new(MatKind::Leather, 1.16)
    }
}

fn classify_spinneroo(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Glowing yellow hoodlum eyes peering under armor (`u 0.64..0.84, v 0.62..0.74`)
    if (0.64..0.84).contains(&u) && (0.62..0.74).contains(&v) && is_hoodlum_glow_eye(rgb) {
        return MatSample::glow(0.86);
    }
    // Upper leather belt & brass buckle (`v < 0.28`)
    if v < 0.28 {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 1.18)
        } else {
            MatSample::new(MatKind::Leather, 1.10)
        };
    }
    // Steel armor plates & chainmail vs stitched dark cloth
    if is_cool_metal_pixel(rgb) {
        MatSample::new(MatKind::MetalIron, 1.28)
    } else if is_gold_brass_pixel(rgb) {
        MatSample::new(MatKind::MetalBrassGold, 1.15)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.12)
    }
}
