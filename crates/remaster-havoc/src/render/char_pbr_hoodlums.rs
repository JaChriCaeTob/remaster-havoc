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
            classify: |_, v, rgb, _| {
                if v < 0.22 {
                    MatSample::new(MatKind::WoodHewn, 1.20)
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
            normal_strength: 1.16,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: classify_spinneroo,
        },
        "charact/caggarde_ball_mul.gf" => CharPbrSpec {
            key: "caggarde_ball_mul",
            normal_strength: 1.08,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |_, _, _, _| MatSample::new(MatKind::MetalIron, 0.72),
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
            normal_strength: 1.14,
            sss: 0.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
            vertex_detail_scale: None,
            classify: |u, v, rgb, _| {
                if u < 0.44 && v > 0.54 {
                    MatSample::with_intensity(MatKind::MetalBrassGold, 0.48, 0.85)
                } else if u > 0.66 && v > 0.72 {
                    if (0.68..0.84).contains(&u) && (0.82..0.96).contains(&v) && (is_hoodlum_glow_eye(rgb) || is_white_eye_pixel(rgb)) {
                        MatSample::glow(0.84)
                    } else if is_stitch_accent(rgb) {
                        MatSample::new(MatKind::Stitching, 1.32)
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
    // Circular glass pressure-gauge dial (`(0.502, 0.305)`) + riveted canister & brass fittings (`u 0.45..0.85, v < 0.56`)
    if (u - 0.502).hypot(v - 0.305) < 0.036 {
        return MatSample::eye();
    }
    if (0.45..0.85).contains(&u) && (0.04..0.56).contains(&v) && luma(rgb) > 0.06 {
        if is_gold_brass_pixel(rgb) {
            return MatSample::with_intensity(MatKind::MetalBrassGold, 0.72, 1.05);
        }
        if is_cool_metal_pixel(rgb) || (u < 0.56 && v < 0.38) || (u >= 0.55 && v >= 0.24) {
            return MatSample::with_intensity(MatKind::MetalIron, 0.76, 1.08);
        }
    }
    // Hand-hewn wooden rifle grip rungs (`u 0.42..0.53, v 0.50..0.76`)
    if (0.42..0.53).contains(&u) && (0.50..0.76).contains(&v) {
        return MatSample::new(MatKind::WoodHewn, 1.24);
    }
    // Glowing eye peering out of lower-left orange hood (`u 0.26..0.36, v 0.66..0.78`)
    if (0.26..0.36).contains(&u) && (0.66..0.78).contains(&v) && (is_hoodlum_glow_eye(rgb) || is_white_eye_pixel(rgb)) {
        return MatSample::glow(0.88);
    }
    // Stitched leather trim patches vs rich orange patterned cloak & hand-loomed burlap
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.44)
    } else if (u < 0.46 && v < 0.48) || (u >= 0.52 && v < 0.46) {
        MatSample::new(MatKind::VelvetCloth, 1.16)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.18)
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
    // Center glossy eyeball (`(0.415, 0.455)` — verified on UV sheet!)
    if (u - 0.415).hypot(v - 0.455) < 0.048 {
        return MatSample::eye();
    }
    // Upper-right grenade bottle icon (`u > 0.75, v < 0.25`): blue glass & crossed leather straps
    if u > 0.75 && v < 0.25 {
        return if rgb[2] > rgb[0] * 1.15 {
            MatSample::eye()
        } else {
            MatSample::new(MatKind::Leather, 0.95)
        };
    }
    // Upper-right iron grate (`u > 0.75, v 0.25..0.42`)
    if u > 0.75 && v < 0.42 {
        return MatSample::new(MatKind::MetalIron, 0.75);
    }
    // Bottom decorative leather & brass trim strip (`v > 0.78, u < 0.75`)
    if v > 0.78 && u < 0.75 {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 0.72)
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
    // Upper-left leather belt & brass buckle (`u < 0.50, v < 0.14`)
    if u < 0.50 && v < 0.14 {
        return if is_gold_brass_pixel(rgb) {
            MatSample::new(MatKind::MetalBrassGold, 0.70)
        } else {
            MatSample::new(MatKind::Leather, 1.05)
        };
    }
    // Bottom-right riveted steel propeller housing (`u >= 0.46, v >= 0.72`)
    if u >= 0.46 && v >= 0.72 {
        return MatSample::new(MatKind::MetalIron, 0.68);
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
    // Glossy eyeball (`u 0.56..0.67, v 0.56..0.70` — verified on UV sheet!)
    if (0.56..0.67).contains(&u) && (0.56..0.70).contains(&v) {
        return MatSample::eye();
    }
    // Bottom-right snarling mouth & teeth strip (`u > 0.75, v > 0.78`)
    if u > 0.75 && v > 0.78 {
        return MatSample::new(MatKind::TeethMouth, 0.55);
    }
    // Gleaming embroidered golden moons & stars strictly on the 3 crimson starry robe panels
    // (`u < 0.25`, `u 0.27..0.55 & v >= 0.52`, `u 0.55..0.75 & v >= 0.74`).
    // Keeps the yellow-green scalloped cloth shoulder cape (`u >= 0.65, v < 0.76`) and stitched
    // gloves (`u 0.25..0.60, v < 0.36`) 100% plush woven fabric instead of shiny metal!
    let on_crimson_robe = u < 0.25 || ((0.27..0.55).contains(&u) && v >= 0.52) || ((0.55..0.75).contains(&u) && v >= 0.74);
    if on_crimson_robe && is_gold_brass_pixel(rgb) && luma(rgb) > 0.46 {
        return MatSample::new(MatKind::MetalBrassGold, 0.72);
    }
    // Plush starry velvet wizard robe vs rustic burlap hood, cape & stitched gloves
    if on_crimson_robe {
        MatSample::new(MatKind::VelvetCloth, 1.06)
    } else if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.35)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.08)
    }
}

fn classify_grim_keeper(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Bottom-left eyeball
    if u < 0.12 && v > 0.88 {
        return MatSample::eye();
    }
    // Mid-left hammered bronze pauldron orb (`u < 0.28, v 0.48..0.76`)
    if u < 0.28 && (0.48..0.76).contains(&v) {
        return MatSample::with_intensity(MatKind::MetalBrassGold, 0.45, 0.85);
    }
    // Center metal grill / teeth clasp (`u 0.44..0.74, v 0.50..0.74`)
    if (0.44..0.74).contains(&u) && (0.50..0.74).contains(&v) {
        return MatSample::new(MatKind::MetalIron, 0.72);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.40)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.14)
    }
}

fn classify_heckler_body(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Both glossy eyes (`(0.13..0.16, 0.12..0.16)` upper collar eye + `(0.37..0.45, 0.50..0.58)` main eyeball)
    if ((0.12..0.17).contains(&u) && (0.11..0.17).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.22))
        || ((0.37..0.45).contains(&u) && (0.50..0.58).contains(&v) && (is_white_eye_pixel(rgb) || luma(rgb) < 0.22))
    {
        return MatSample::eye();
    }
    // Heavy twisted hemp waist rope belt (`v 0.28..0.40`)
    if (0.28..0.40).contains(&v) && (is_stitch_accent(rgb) || (rgb[0] > 0.36 && rgb[1] > 0.24 && rgb[2] < 0.24)) {
        return MatSample::new(MatKind::Stitching, 1.48);
    }
    // Forged iron grommet eyelets along belt seam (`v 0.38..0.46`)
    if (0.38..0.46).contains(&v) && is_cool_metal_pixel(rgb) && luma(rgb) > 0.38 {
        return MatSample::new(MatKind::MetalIron, 1.22);
    }
    // Weathered leather gloves & boots (`u < 0.40, v >= 0.64`)
    if u < 0.40 && v >= 0.64 && rgb[0] > rgb[2] * 1.45 {
        return MatSample::new(MatKind::Leather, 1.12);
    }
    // Burnished bronze armor rim (`u 0.40..0.52, v 0.56..0.96`)
    if (0.40..0.52).contains(&u) && (0.56..0.96).contains(&v) && rgb[0] > rgb[2] * 1.35 {
        return MatSample::with_intensity(MatKind::MetalBrassGold, 0.62, 0.96);
    }
    if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.42)
    } else if v < 0.20 || ((0.40..0.50).contains(&v) && rgb[0] > rgb[2] * 1.65) {
        MatSample::new(MatKind::VelvetCloth, 1.14)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.18)
    }
}

fn classify_heckler_helmet(u: f32, v: f32, rgb: [f32; 3], _a: f32) -> MatSample {
    // Upper-right perforated riveted iron helmet faceplate (`u >= 0.48, v < 0.50`):
    // moderate high-pass Sobel keeps rivets & holes crisp while dark hole occlusion
    // inside `MetalIron` turns painted black air-holes into genuine deep shadowed holes!
    if u >= 0.48 && v < 0.50 {
        return MatSample::new(MatKind::MetalIron, 0.65);
    }
    // Lower-right weathered forged iron neck cowl (`u >= 0.48, v >= 0.50`)
    if u >= 0.48 {
        return MatSample::new(MatKind::MetalIron, 0.60);
    }
    // Left half: riveted forged steel armor ribs over thick stitched brown saddle-leather harness
    if is_cool_metal_pixel(rgb) || u < 0.08 {
        MatSample::new(MatKind::MetalIron, 0.68)
    } else {
        MatSample::new(MatKind::Leather, 1.05)
    }
}

fn classify_spinneroo(u: f32, v: f32, rgb: [f32; 3], a: f32) -> MatSample {
    // Glowing yellow hoodlum eyes peering under chainmail hood (`u 0.64..0.88, v 0.72..0.90`)
    if (0.64..0.88).contains(&u) && (0.72..0.90).contains(&v) && (is_hoodlum_glow_eye(rgb) || is_white_eye_pixel(rgb)) {
        return MatSample::glow(0.88);
    }
    // Thick brown leather waist belt & forged steel buckle (`v 0.24..0.46`)
    if (0.24..0.46).contains(&v) {
        return if (0.20..0.35).contains(&u) && (is_cool_metal_pixel(rgb) || a < 0.72) {
            MatSample::new(MatKind::MetalIron, 0.72)
        } else {
            MatSample::new(MatKind::Leather, 1.08)
        };
    }
    // Authentic interlocking steel chainmail zones (verified on `caggarde_bodymul.gf`!)
    let in_chainmail = v < 0.24 || (u >= 0.50 && (0.48..0.72).contains(&v)) || (u < 0.42 && (0.48..0.72).contains(&v));
    if in_chainmail && (a < 0.88 || is_cool_metal_pixel(rgb)) {
        return MatSample::new(MatKind::Chainmail, 0.65);
    }
    // Ubisoft's artist-authored chrome alpha mask (`a < 0.72`) identifies steel armor bands precisely!
    if a < 0.72 || is_cool_metal_pixel(rgb) {
        MatSample::new(MatKind::MetalIron, 0.68)
    } else if is_gold_brass_pixel(rgb) {
        MatSample::new(MatKind::MetalBrassGold, 0.70)
    } else if is_stitch_accent(rgb) {
        MatSample::new(MatKind::Stitching, 1.38)
    } else {
        MatSample::new(MatKind::BurlapCloth, 1.12)
    }
}
