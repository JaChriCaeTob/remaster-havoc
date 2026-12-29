//! Bespoke 1024×1024 MaterialCraft PBR + tangent-space normal specification for **Rayman**
//! (`YLT_RaymanModel`, `charact/rayman.gf` + all 5 Laser-Washing Powder powerup suit color
//! swaps via preserved `skin_textures`, plus `charact/raybody_superheli.gf`).
//!
//! Zero proprietary game art is bundled: `assets/hero_rayman_pbr.png` contains strictly
//! procedural surface micro-detail (`RG` = tangent-space normal XY with flat `(128, 128)`,
//! `B` = metallic, `A` = roughness), paired at runtime with the user's installed `.gf` albedo
//! and RNM-blended with zone-masked Scharr/Sobel relief normals from `tex0` luminance.

use super::hero_pbr::HeroPbrSpec;

/// Embedded 1024×1024 RGBA MaterialCraft PBR + normal detail map for Rayman.
pub const HERO_RAYMAN_PBR_PNG: &[u8] = include_bytes!("../../assets/hero_rayman_pbr.png");

/// Exact verified UV sub-rectangle of the embedded Rayman base atlas inside
/// `charact/raybody_superheli.gf` (`213 × 213` pixels out of `256 × 256` = `0.83203125`).
pub const SUPERHELI_SUBRECT: [f32; 4] = [0.0, 0.0, 213.0 / 256.0, 213.0 / 256.0];

/// Returns the Hero PBR material specification for `charact/rayman.gf` (and automatically
/// covers all 5 Laser-Washing Powder powerup suit swaps via preserved `skin_textures`).
pub fn hero_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/rayman.gf",
        pbr_tex_path: "procedural/hero_rayman_pbr.gf",
        pbr_png: HERO_RAYMAN_PBR_PNG,
        normal_strength: 1.15,
        sss: 0.58,
        sss_tint: [0.0, 0.0, 0.0],
        sobel_weight: rayman_sobel_weight,
        subrect: None,
        vertex_detail_scale: None,
        flat_pbr: None,
    }
}

/// Returns the Hero PBR material specification for `charact/raybody_superheli.gf`, mapping
/// Rayman's 1024×1024 PBR atlas onto the verified `[0..213/256, 0..213/256]` sub-rectangle
/// while giving the Super-Heli helmet/visor/jetpack margin strips a smooth metallic-enamel finish.
pub fn superheli_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/raybody_superheli.gf",
        pbr_tex_path: "procedural/hero_rayman_superheli_pbr.gf",
        pbr_png: HERO_RAYMAN_PBR_PNG,
        normal_strength: 1.15,
        sss: 0.52,
        sss_tint: [0.0, 0.0, 0.0],
        sobel_weight: rayman_superheli_sobel_weight,
        subrect: Some(SUPERHELI_SUBRECT),
        vertex_detail_scale: None,
        flat_pbr: None,
    }
}

/// Hero PBR specification for Rayman's original Heavy Metal Fist gauntlets & thrown fist
/// (`charact/rayhands_forcefist.gf`, paired with the bespoke 1024×1024 forged crimson-enamel
/// & brushed-chrome PBR atlas in `suit_costumes.rs`).
pub fn forcefist_hands_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/rayhands_forcefist.gf",
        pbr_tex_path: "procedural/hero_rayhands_forcefist_pbr.gf",
        pbr_png: &[],
        normal_strength: 1.22,
        sss: 0.0,
        sss_tint: [0.0, 0.0, 0.0],
        sobel_weight: |_, _| 0.72,
        subrect: None,
        vertex_detail_scale: None,
        flat_pbr: Some((0.76, 0.22)),
    }
}

/// Hero PBR + 2-iteration Loop smoothing specification for Rayman's LockJaw green
/// articulated leather gloves (`charact/rayhands_grappin.gf`; steel gauntlet clamps are
/// replaced with high-res Sculta armor in `powerup_gear.rs`).
pub fn grappin_hands_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/rayhands_grappin.gf",
        pbr_tex_path: "procedural/hero_rayhands_grappin_pbr.gf",
        pbr_png: &[],
        normal_strength: 0.85,
        sss: 0.0,
        sss_tint: [0.0, 0.0, 0.0],
        sobel_weight: |_, _| 0.58,
        subrect: None,
        vertex_detail_scale: None,
        flat_pbr: Some((0.04, 0.48)),
    }
}

/// Quantized (`×10000`) rest-pose vertex set of `YAM_Poing slot 2` (the thrown Vortex Tornado Fist)
/// paired with its per-vertex part tag (`0` = crimson fingers/thumb, `1` = shared thumb-socket seam,
/// `2` = emerald carapace/checkered rear collar, `3` = brushed-chrome underside bar & hub).
///
/// Ubisoft left `YAM_Poing slot 2` with obsolete prototype UVs that misaligned against the final
/// 2003 `charact/rayhands_tornado.gf` atlas (mapping the carapace across the red gloves + top-right
/// black void and collapsing all 104 finger triangles onto a single green pixel), while Rayman's worn
/// Vortex gauntlets (`slot 36`) and cutscene pieces (`slots 130..=132`) were properly re-UV'd.
/// Minimum 3D distance to every other `rayhands_tornado.gf` mesh is `>= 0.0266` (`266` quantized units),
/// so a `±40` (`0.004u`) match tags `YAM_Poing slot 2` cleanly with 0 false positives while leaving
/// Rayman's worn hands (`1.0`) 100% untouched.
const POING_VORTEX_VERTS: [([i16; 3], u8); 145] = [
    ([1027, -308, -1882], 3), ([1032, 321, -1937], 3), ([1032, 290, -2300], 3), ([1029, -41, -2454], 3),
    ([1027, -339, -2245], 3), ([-1032, -290, -1882], 3), ([-1027, 339, -1937], 3), ([-1027, 308, -2300], 3),
    ([-1030, -23, -2454], 3), ([-1032, -321, -2245], 3), ([-3474, 32, -281], 2), ([-2210, 73, -1894], 2),
    ([2163, 125, -1972], 2), ([3622, 117, -373], 2), ([2532, 70, 1722], 2), ([36, 29, 2453], 2),
    ([-2480, 14, 1559], 2), ([-3789, -1975, -278], 2), ([-2402, -1962, -1881], 2), ([2375, -1925, -1978], 2),
    ([3960, -1916, -403], 1), ([2787, -1928, 1878], 2), ([64, -1950, 2699], 2), ([-2688, -1969, 1746], 2),
    ([-3129, -3691, -289], 2), ([-1966, -3679, -1838], 2), ([2, -3664, -1986], 2), ([2014, -3649, -1922], 2),
    ([3322, -3641, -393], 2), ([2364, -3651, 1483], 2), ([69, -3670, 2194], 2), ([-2197, -3686, 1425], 2),
    ([621, -4224, -1006], 2), ([1074, -4221, -213], 2), ([484, -4226, 914], 2), ([-624, -4234, 835], 2),
    ([-1126, -4238, -200], 2), ([-487, -4232, -1085], 2), ([-11, -3002, -85], 2), ([-1914, -3016, -290], 2),
    ([-1476, -4240, -925], 2), ([-1570, -4241, 398], 2), ([-2334, -4247, 344], 2), ([-2669, -4249, -345], 2),
    ([-2240, -4245, -979], 2), ([1970, -2987, -352], 2), ([2508, -4209, -1133], 2), ([2919, -4207, -286], 2),
    ([2392, -4211, 494], 2), ([1452, -4218, 427], 2), ([1568, -4216, -1200], 2), ([3166, -1011, 845], 2),
    ([3457, -1921, 575], 2), ([3034, -1058, -1176], 1), ([3190, -1920, -1167], 2), ([-57, 3516, -366], 2),
    ([-1425, 3095, -346], 2), ([-873, 3091, -1256], 2), ([864, 3120, -1279], 2), ([1477, 3144, -374], 2),
    ([1039, 3149, 462], 2), ([-40, 3135, 774], 2), ([-1012, 3114, 420], 2), ([-2547, 1712, -313], 2),
    ([-1474, 1712, -1638], 2), ([1436, 1761, -1679], 2), ([2646, 1799, -364], 2), ([1850, 1804, 1070], 2),
    ([-11, 1780, 1580], 2), ([-1819, 1741, 967], 2), ([-649, 3909, -366], 2), ([-454, 3918, -23], 2),
    ([-60, 3926, 80], 2), ([421, 3932, -48], 2), ([557, 3929, -378], 2), ([364, 3920, -770], 2),
    ([-68, 3912, -831], 2), ([-492, 3906, -760], 2), ([3258, -418, -382], 1), ([3102, -925, 359], 1),
    ([3022, -953, -862], 1), ([3262, -1851, -790], 2), ([3390, -1842, 37], 1), ([-1592, -3811, -72], 0),
    ([-646, -3612, -54], 0), ([-2055, -3589, 6], 0), ([-2377, -3414, -475], 0), ([1554, -3980, -1989], 0),
    ([1822, -4673, -2470], 0), ([1297, -5132, -1855], 0), ([1985, -5162, -1951], 0), ([2103, -5146, -225], 0),
    ([2535, -4968, -360], 0), ([866, -4458, -2090], 0), ([1504, -5021, -380], 0), ([1828, -4314, -911], 0),
    ([1868, -3776, 410], 0), ([1216, -3754, -32], 0), ([1250, -4718, -607], 0), ([1274, -3545, -697], 0),
    ([2178, -3553, -664], 0), ([2438, -3688, -49], 0), ([2546, -4593, -694], 0), ([3164, -2499, -1998], 0),
    ([2963, -2484, -918], 0), ([2679, -1985, -1218], 0), ([4143, -1580, -602], 0), ([3703, -937, -1202], 0),
    ([2768, -1527, -1664], 0), ([3674, -2700, -1356], 0), ([3906, -2162, -1951], 0), ([288, -3482, -676], 0),
    ([-2024, -3186, -1235], 0), ([-590, -3423, -693], 0), ([446, -3800, 2], 0), ([2353, -4580, -2141], 0),
    ([3312, -1557, -2070], 0), ([-44, -3788, 592], 0), ([-1492, -3527, -887], 0), ([-200, -4258, -1923], 0),
    ([85, -4824, -2370], 0), ([-659, -5210, -1908], 0), ([206, -5286, -1962], 0), ([-505, -5367, -55], 0),
    ([118, -5398, -61], 0), ([-964, -4468, -1962], 0), ([-855, -4761, -474], 0), ([-253, -4441, -826], 0),
    ([452, -4924, -543], 0), ([503, -4826, -2023], 0), ([-1356, -3895, -1634], 0), ([-1198, -4412, -2066], 0),
    ([-1824, -4877, -2096], 0), ([-1345, -5084, -1814], 0), ([-2028, -4973, -346], 0), ([-1432, -4449, -540], 0),
    ([-1947, -3922, -2031], 0), ([-2513, -4706, -594], 0), ([-1774, -4162, -943], 0), ([-2372, -4218, -921], 0),
    ([-874, -4553, -1687], 0), ([1223, -4688, -2364], 0), ([-558, -4818, -2351], 0), ([-1605, -4266, -2205], 0),
    ([4093, -1220, -979], 0),
];

/// Per-vertex tag passed via `in.extra.y` on `charact/rayhands_tornado.gf`:
/// - `1.00`: Rayman's worn Vortex gauntlets (`slot 36`) & cutscene pieces (`slots 130..=132`) — untouched!
/// - `0.05` / `0.20` / `0.50` / `0.75`: `YAM_Poing slot 2` (fingers / thumb seam / carapace / chrome bar),
///   enabling exact per-part UV repair onto the 1024px `rayhands_tornado.gf` PBR atlas in `level.wgsl`.
fn tornado_hands_vertex_tag(p: glam::Vec3) -> f32 {
    if p.x.abs() > 0.43 || p.y < -0.56 || p.y > 0.41 || p.z < -0.26 || p.z > 0.29 {
        return 1.0;
    }
    let qx = (p.x * 10_000.0).round() as i32;
    let qy = (p.y * 10_000.0).round() as i32;
    let qz = (p.z * 10_000.0).round() as i32;
    for &([vx, vy, vz], tag) in &POING_VORTEX_VERTS {
        if (qx - vx as i32).abs() <= 40 && (qy - vy as i32).abs() <= 40 && (qz - vz as i32).abs() <= 40 {
            return match tag {
                0 => 0.05, // crimson leather fingers & thumb
                1 => 0.20, // shared thumb-socket boundary
                3 => 0.75, // underside brushed-chrome bar & hub
                _ => 0.50, // emerald carapace & checkered rear collar
            };
        }
    }
    1.0
}

/// Hero PBR specification for Rayman's original Vortex gauntlets & thrown tornado fist
/// (`charact/rayhands_tornado.gf`, paired with the bespoke 1024×1024 metallic emerald,
/// glowing cyclone medallion, checkered enamel & pebbled crimson leather PBR atlas in
/// `suit_costumes.rs`).
pub fn tornado_hands_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/rayhands_tornado.gf",
        pbr_tex_path: "procedural/hero_rayhands_tornado_pbr.gf",
        pbr_png: &[],
        normal_strength: 1.18,
        sss: 0.0,
        // Sentinel `sss_tint[0] == -1.0` (with `sss == 0.0`) activates exact UV repair in
        // `level.wgsl` strictly for `YAM_Poing slot 2` (`in.extra.y < 0.88`).
        sss_tint: [-1.0, 0.0, 0.0],
        sobel_weight: |_, _| 0.68,
        subrect: None,
        vertex_detail_scale: Some(tornado_hands_vertex_tag),
        flat_pbr: Some((0.42, 0.26)),
    }
}

/// Per-UV weight scaling the multi-scale Scharr/Sobel relief normal extracted from the
/// user's installed `charact/rayman.gf` luminance before RNM blending onto `HERO_RAYMAN_PBR_PNG`.
///
/// Exact UV layout (`u` left→right `0..1`, `v` top→bottom `0..1`):
/// - Face / nose / smile (`u < 0.4883, v < 0.3750`): `0.15` (soft velvety skin without darkening painted smile/cheek shading)
/// - Golden hair tufts (`u [0.4883..0.6133], v < 0.5000`): `0.40`
/// - Chrome drawstring eyelet (`(0.9290, 0.2766)`, `r < 0.024`): `0.20`
/// - Red hood collar & purple hoodie torso + chest "O" (`u >= 0.6133, v < 0.7461`): `0.95`
/// - Hoodie drawstring cord & ribbed trim (`u < 0.3672, v [0.3750..0.5000]`): `0.90`
/// - Glossy black pupils & white eyeballs: `0.0` (strictly smooth glass-like cornea)
/// - Enamel teeth (`0.45`) & wet inner mouth (`0.35`)
/// - Small skin strip (`u [0.3750..0.4727], v [0.5000..0.7500]`): `0.40`
/// - Rubber sneaker sole tread (`u [0.4727..0.6133], v [0.5000..0.7500]`): `1.45`
/// - White Rayman gloves (`u < 0.5781, v >= 0.7500`): `0.70`
/// - Yellow-and-white sneakers (`u >= 0.5781, v >= 0.7461`): yellow vamp `1.15`,
///   white rubber bumper/cuff `0.85`, metallic vent clasp `0.30`, crimson heel gem `0.15`.
pub fn rayman_sobel_weight(u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    // 1. Metallic chrome drawstring eyelet inside the red hood collar:
    //    keep Sobel gentle so the baked 3D chrome grommet torus normal stays crisp.
    if (u - 0.9290).hypot(v - 0.2766) < 0.024 {
        return 0.20;
    }

    // 2. Red hood collar, purple hoodie torso & embroidered chest "O".
    if u >= 0.6133 && v < 0.7461 {
        return 0.95;
    }

    // 3. Peachy face, iconic nose & painted smile crease: keep Sobel very gentle so
    //    Rayman's painted cheek shading stays velvety-matte without micro-cavity smudging.
    if u < 0.4883 && v < 0.3750 {
        return 0.08;
    }

    // 4. Golden hair tufts (upper & lower vertical swatches).
    if (0.4883..0.6133).contains(&u) && v < 0.5000 {
        return 0.26;
    }

    // 5. Middle-upper strip (`v in [0.3750..0.5000]`): drawstring cord vs glossy black pupils.
    if v >= 0.3750 && v < 0.5000 {
        if u < 0.3672 {
            return 0.90;
        }
        // Glossy black pupils (`u in [0.3672..0.4883]`): strictly zero Sobel bump.
        return 0.0;
    }

    // 6. Iconic yellow-and-white sneakers (`u >= 0.5781, v >= 0.7461`).
    if u >= 0.5781 && v >= 0.7461 {
        // Glossy crimson heel gem at `(0.8746, 0.9377)`, tilted -25.5 deg:
        // suppress Sobel so the painted white highlight dot doesn't dent the smooth jewel dome.
        let gdu = u - 0.8746;
        let gdv = v - 0.9377;
        let ang = (-25.5f32).to_radians();
        let (sa, ca) = ang.sin_cos();
        let gx = gdu * ca + gdv * sa;
        let gy = -gdu * sa + gdv * ca;
        if (gx / 0.035).hypot(gy / 0.025) < 1.0 {
            return 0.15;
        }

        // Brushed metallic vent / lace clasp (`u [0.930..0.988], v [0.758..0.820]`):
        // let the baked 3D brushed-steel louver bars dominate cleanly.
        if (0.930..=0.988).contains(&u) && (0.758..=0.820).contains(&v) {
            return 0.30;
        }

        // Yellow suede/canvas vamp & embossed golden swirl superellipse.
        let vdu = ((u - 0.7148) / 0.1720).abs();
        let vdv = ((v - 0.7420).max(0.0) / 0.1815).abs();
        let r_vamp = (vdu.powf(2.08) + vdv.powf(2.08)).powf(1.0 / 2.08);
        if r_vamp < 1.02 {
            return 1.15;
        }

        // White vulcanized rubber bumper / midsole & right cuff.
        return 0.85;
    }

    // 7. White Rayman gloves (`u < 0.5781, v >= 0.7500`): plush matte cotton.
    if v >= 0.7500 {
        return 0.32;
    }

    // 8. Middle-lower strip (`v in [0.5000..0.7500]`, `u < 0.6133`):
    //    white eyeballs, teeth/mouth, small skin strip, and rubber sole tread.
    if u < 0.2500 {
        // Glossy white eyeballs: strictly zero Sobel bump.
        0.0
    } else if u < 0.3750 {
        if v < 0.6250 {
            0.45 // smooth glossy enamel teeth
        } else {
            0.35 // wet inner mouth
        }
    } else if u < 0.4727 {
        0.14 // small skin strip
    } else {
        1.45 // molded vulcanized rubber sneaker sole tread
    }
}

/// Per-UV Scharr/Sobel relief weight for `charact/raybody_superheli.gf`.
///
/// Remaps the embedded `[0..213/256, 0..213/256]` Rayman body quadrant straight to
/// [`rayman_sobel_weight`] and assigns clean metallic/visor weights to the surrounding
/// Super-Heli helmet, glass visor, dome orb, and armor fin panels.
pub fn rayman_superheli_sobel_weight(u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let [u0, v0, u1, v1] = SUPERHELI_SUBRECT;

    if u >= u0 && u < u1 && v >= v0 && v < v1 {
        let su = (u - u0) / (u1 - u0);
        let sv = (v - v0) / (v1 - v0);
        return rayman_sobel_weight(su, sv);
    }

    // Outer Super-Heli suit margin panels:
    if u >= u1 {
        if v >= 0.633 {
            0.25 // glossy curved helmet visor glass & chrome bezel
        } else if v >= 0.262 {
            0.55 // golden-amber helmet/pack dome & silver top clasp
        } else {
            0.45 // upper-right visor band & dark trim
        }
    } else {
        0.70 // bottom-left yellow/purple Super-Heli wing & armor strap panels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::hero_pbr::{HERO_PBR_SIZE, build_blended_hero_pbr_image, decode_rgba_png};

    fn sample_px(rgba: &[u8], w: u32, h: u32, u: f32, v: f32) -> [u8; 4] {
        let x = ((u.clamp(0.0, 0.9999) * w as f32) as u32).min(w - 1);
        let y = ((v.clamp(0.0, 0.9999) * h as f32) as u32).min(h - 1);
        let o = ((y * w + x) * 4) as usize;
        [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
    }

    fn region_stats(rgba: &[u8], w: u32, h: u32, u0: f32, v0: f32, u1: f32, v1: f32) -> (f32, f32, f32, f32) {
        let x0 = ((u0 * w as f32).round() as u32).min(w);
        let x1 = ((u1 * w as f32).round() as u32).min(w);
        let y0 = ((v0 * h as f32).round() as u32).min(h);
        let y1 = ((v1 * h as f32).round() as u32).min(h);
        let mut sum_r = 0.0f64;
        let mut sum_m = 0.0f64;
        let mut max_m = 0.0f32;
        let mut sum_nz = 0.0f64;
        let mut count = 0u64;
        for y in y0..y1 {
            for x in x0..x1 {
                let o = ((y * w + x) * 4) as usize;
                let nx = rgba[o] as f32 / 255.0 * 2.0 - 1.0;
                let ny = rgba[o + 1] as f32 / 255.0 * 2.0 - 1.0;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                let m = rgba[o + 2] as f32 / 255.0;
                let r = rgba[o + 3] as f32 / 255.0;
                sum_r += r as f64;
                sum_m += m as f64;
                if m > max_m {
                    max_m = m;
                }
                sum_nz += nz as f64;
                count += 1;
            }
        }
        assert!(count > 0, "empty test region");
        let n = count as f64;
        ((sum_r / n) as f32, (sum_m / n) as f32, max_m, (sum_nz / n) as f32)
    }

    #[test]
    fn hero_rayman_pbr_png_has_exact_dimensions_and_valid_zones() {
        let (w, h, rgba) = decode_rgba_png(HERO_RAYMAN_PBR_PNG);
        assert_eq!((w, h), (HERO_PBR_SIZE, HERO_PBR_SIZE));
        assert_eq!(rgba.len(), (HERO_PBR_SIZE * HERO_PBR_SIZE * 4) as usize);

        // 1. Face / nose / smile: velvety matte skin roughness (~0.80..0.86), dielectric, ultra-fine pores.
        let (r_face, m_face, _, nz_face) = region_stats(&rgba, w, h, 0.02, 0.02, 0.46, 0.35);
        assert!((0.80..=0.87).contains(&r_face), "face roughness {r_face} out of expected [0.80..0.87]");
        assert!(m_face < 0.01, "face must be non-metallic, got {m_face}");
        assert!(nz_face > 0.995, "face micro-pores should remain delicate/velvety, got nz={nz_face}");

        // 2. Golden hair tufts: natural silky-matte vertical hair strands (~0.63..0.73).
        let (r_hair, m_hair, _, nz_hair) = region_stats(&rgba, w, h, 0.50, 0.02, 0.60, 0.48);
        assert!((0.63..=0.73).contains(&r_hair), "hair roughness {r_hair} out of expected [0.63..0.73]");
        assert!(m_hair < 0.01);
        assert!(nz_hair < 0.996, "hair should have longitudinal strand normal relief, got nz={nz_hair}");

        // 3a. Hoodie cotton-fleece twill fabric: plush matte (~0.82..0.88), non-metallic.
        let (r_hood, m_hood, _, nz_hood) = region_stats(&rgba, w, h, 0.63, 0.02, 0.85, 0.22);
        assert!((0.82..=0.88).contains(&r_hood), "hoodie roughness {r_hood} out of expected [0.82..0.88]");
        assert!(m_hood < 0.01);
        assert!(nz_hood < 0.99, "hoodie should have woven twill relief, got nz={nz_hood}");

        // 3b. Chrome drawstring eyelet at (0.9290, 0.2766): metallic ring (>= 0.85, rough <= 0.22) + dark hole (~0.70).
        let eyelet_ring = sample_px(&rgba, w, h, 0.9290 + 0.0134, 0.2766);
        assert!(eyelet_ring[2] as f32 / 255.0 >= 0.85, "eyelet ring must be metallic chrome, got {:?}", eyelet_ring);
        assert!(eyelet_ring[3] as f32 / 255.0 <= 0.22, "eyelet ring must be polished chrome, got {:?}", eyelet_ring);
        let eyelet_hole = sample_px(&rgba, w, h, 0.9290, 0.2766);
        assert!((0.64..=0.76).contains(&(eyelet_hole[3] as f32 / 255.0)), "eyelet hole roughness unexpected: {:?}", eyelet_hole);

        // 3c. Embroidered chest "O" satin stitch (~0.62 roughness, lower than matte hoodie).
        let chest_o = sample_px(&rgba, w, h, 0.912, 0.455);
        let r_o = chest_o[3] as f32 / 255.0;
        assert!((0.58..=0.66).contains(&r_o), "chest O embroidery roughness {r_o} out of expected [0.58..0.66]");

        // 4. Drawstring cord & ribbed trim (~0.73..0.80).
        let (r_cord, m_cord, _, nz_cord) = region_stats(&rgba, w, h, 0.02, 0.39, 0.35, 0.49);
        assert!((0.72..=0.80).contains(&r_cord), "cord roughness {r_cord} out of range");
        assert!(m_cord < 0.01);
        assert!(nz_cord < 0.96, "cord should have braided rope relief, got nz={nz_cord}");

        // 5. Glossy black pupils & white eyeballs: strictly flat normal (128, 128), metallic=0, roughness=0.08!
        for &(u, v) in &[(0.42, 0.44), (0.38, 0.40), (0.47, 0.48), (0.12, 0.62), (0.04, 0.54), (0.22, 0.72)] {
            let px = sample_px(&rgba, w, h, u, v);
            assert_eq!(px[0], 128, "eye/pupil normal X must be strictly flat 128 at ({u},{v})");
            assert_eq!(px[1], 128, "eye/pupil normal Y must be strictly flat 128 at ({u},{v})");
            assert_eq!(px[2], 0, "eye/pupil metallic must be 0 at ({u},{v})");
            assert!((px[3] as f32 / 255.0 - 0.08).abs() < 0.01, "eye/pupil roughness must be ~0.08 at ({u},{v}), got {}", px[3]);
        }

        // 6. Enamel teeth (~0.16) & wet inner mouth (~0.14).
        let (r_teeth, _, _, _) = region_stats(&rgba, w, h, 0.27, 0.52, 0.36, 0.60);
        let (r_mouth, _, _, _) = region_stats(&rgba, w, h, 0.27, 0.65, 0.36, 0.73);
        assert!((0.14..=0.19).contains(&r_teeth), "teeth roughness {r_teeth} out of range");
        assert!((0.12..=0.17).contains(&r_mouth), "mouth roughness {r_mouth} out of range");

        // 7. Small skin strip (~0.80..0.87).
        let (r_strip, _, _, _) = region_stats(&rgba, w, h, 0.39, 0.52, 0.46, 0.73);
        assert!((0.80..=0.87).contains(&r_strip), "skin strip roughness {r_strip} out of range");

        // 8. Rubber sneaker sole tread (~0.75..0.82) with crisp tread relief.
        let (r_sole, m_sole, _, nz_sole) = region_stats(&rgba, w, h, 0.49, 0.53, 0.59, 0.72);
        assert!((0.74..=0.83).contains(&r_sole), "sole roughness {r_sole} out of range");
        assert!(m_sole < 0.01);
        assert!(nz_sole < 0.96, "sole should have crisp tread bar normals, got nz={nz_sole}");

        // 9. White Rayman gloves (~0.82..0.90) plush matte cotton.
        let (r_glv, m_glv, _, _) = region_stats(&rgba, w, h, 0.02, 0.77, 0.56, 0.98);
        assert!((0.82..=0.90).contains(&r_glv), "glove roughness {r_glv} out of [0.82..0.90]");
        assert!(m_glv < 0.01);

        // 10. Sneaker yellow vamp (~0.56..0.66), white rubber bumper (~0.40..0.48),
        //     crimson heel gem (rough ~0.12, metal ~0.08), brushed metallic vent clasp (metal ~0.85, rough ~0.24).
        let (r_vamp, _, _, _) = region_stats(&rgba, w, h, 0.60, 0.76, 0.82, 0.87);
        assert!((0.56..=0.66).contains(&r_vamp), "sneaker vamp roughness {r_vamp} out of [0.56..0.66]");
        let (r_bump, _, _, _) = region_stats(&rgba, w, h, 0.60, 0.94, 0.80, 0.99);
        assert!((0.40..=0.48).contains(&r_bump), "sneaker bumper roughness {r_bump} out of [0.40..0.48]");

        let gem_px = sample_px(&rgba, w, h, 0.8746, 0.9377);
        assert!((gem_px[3] as f32 / 255.0 - 0.12).abs() < 0.02, "heel gem roughness expected ~0.12, got {:?}", gem_px);
        assert!((gem_px[2] as f32 / 255.0 - 0.08).abs() < 0.02, "heel gem metallic expected ~0.08, got {:?}", gem_px);

        let clasp_bar = sample_px(&rgba, w, h, 0.959, 0.7836);
        assert!(clasp_bar[2] as f32 / 255.0 >= 0.80, "vent clasp bar must be brushed metal (~0.85), got {:?}", clasp_bar);
        assert!((0.18..=0.30).contains(&(clasp_bar[3] as f32 / 255.0)), "vent clasp bar roughness expected ~0.24, got {:?}", clasp_bar);
    }

    #[test]
    fn sobel_weights_match_zones_and_zero_out_eyes() {
        // Eyes & pupils strictly zero so corneas never pick up Sobel bump noise.
        assert_eq!(rayman_sobel_weight(0.42, 0.44), 0.0);
        assert_eq!(rayman_sobel_weight(0.12, 0.62), 0.0);

        // Key material zones.
        assert!((rayman_sobel_weight(0.20, 0.18) - 0.08).abs() < 1e-5); // face
        assert!((rayman_sobel_weight(0.55, 0.25) - 0.26).abs() < 1e-5); // hair
        assert!((rayman_sobel_weight(0.75, 0.45) - 0.95).abs() < 1e-5); // hoodie
        assert!((rayman_sobel_weight(0.929, 0.2766) - 0.20).abs() < 1e-5); // chrome eyelet
        assert!((rayman_sobel_weight(0.20, 0.43) - 0.90).abs() < 1e-5); // drawstring cord
        assert!((rayman_sobel_weight(0.31, 0.56) - 0.45).abs() < 1e-5); // teeth
        assert!((rayman_sobel_weight(0.31, 0.68) - 0.35).abs() < 1e-5); // mouth
        assert!((rayman_sobel_weight(0.42, 0.62) - 0.14).abs() < 1e-5); // small skin strip
        assert!((rayman_sobel_weight(0.54, 0.62) - 1.45).abs() < 1e-5); // rubber sole tread
        assert!((rayman_sobel_weight(0.25, 0.88) - 0.32).abs() < 1e-5); // white gloves
        assert!((rayman_sobel_weight(0.72, 0.82) - 1.15).abs() < 1e-5); // yellow sneaker vamp
        assert!((rayman_sobel_weight(0.8746, 0.9377) - 0.15).abs() < 1e-5); // crimson heel gem
        assert!((rayman_sobel_weight(0.959, 0.7836) - 0.30).abs() < 1e-5); // metallic vent clasp
    }

    #[test]
    fn superheli_subrect_remaps_rayman_zones_and_handles_outer_panels() {
        let spec = superheli_pbr_spec();
        assert_eq!(spec.target_tex, "charact/raybody_superheli.gf");
        assert_eq!(spec.subrect, Some(SUPERHELI_SUBRECT));
        let s = SUPERHELI_SUBRECT[2];
        assert!((s - 0.83203125).abs() < 1e-6);

        // Embedded eyeball & pupil inside Super-Heli subrect stay strictly 0.0 Sobel weight.
        assert_eq!(rayman_superheli_sobel_weight(0.12 * s, 0.62 * s), 0.0);
        assert_eq!(rayman_superheli_sobel_weight(0.42 * s, 0.44 * s), 0.0);
        // Embedded sole tread & chrome eyelet remap 1:1.
        assert!((rayman_superheli_sobel_weight(0.54 * s, 0.62 * s) - 1.45).abs() < 1e-5);
        assert!((rayman_superheli_sobel_weight(0.929 * s, 0.2766 * s) - 0.20).abs() < 1e-5);
        // Outer Super-Heli visor & armor panels stay in sane non-zero ranges.
        assert!((rayman_superheli_sobel_weight(0.92, 0.80) - 0.25).abs() < 1e-5);
        assert!((rayman_superheli_sobel_weight(0.92, 0.45) - 0.55).abs() < 1e-5);
        assert!((rayman_superheli_sobel_weight(0.40, 0.92) - 0.70).abs() < 1e-5);

        // Smoke-test blending with a synthetic 256×256 checkerboard albedo to ensure
        // subrect remapping & RNM blending keep embedded eyeballs flat & visor glossy.
        let mut fake_albedo = vec![128u8; 256 * 256 * 4];
        for y in 0..256 {
            for x in 0..256 {
                let v = if ((x / 8) + (y / 8)) % 2 == 0 { 220u8 } else { 40u8 };
                let o = (y * 256 + x) * 4;
                fake_albedo[o] = v;
                fake_albedo[o + 1] = v;
                fake_albedo[o + 2] = v;
                fake_albedo[o + 3] = 255;
            }
        }
        let img = build_blended_hero_pbr_image(&spec, Some((&fake_albedo, 256, 256)));
        assert_eq!((img.width, img.height), (HERO_PBR_SIZE, HERO_PBR_SIZE));
        let eye_px = sample_px(&img.rgba, img.width, img.height, 0.12 * s, 0.62 * s);
        assert!((eye_px[0] as i32 - 128).abs() <= 1, "Super-Heli embedded eyeball should remain flat: {:?}", eye_px);
        assert!((eye_px[1] as i32 - 128).abs() <= 1, "Super-Heli embedded eyeball should remain flat: {:?}", eye_px);
        let visor_px = sample_px(&img.rgba, img.width, img.height, 0.92, 0.80);
        assert!(visor_px[2] as f32 / 255.0 > 0.75, "Super-Heli visor should be metallic: {:?}", visor_px);
    }

    #[test]
    fn hero_rayman_specs_preserve_expected_metadata() {
        let base = hero_pbr_spec();
        assert_eq!(base.target_tex, "charact/rayman.gf");
        assert_eq!(base.pbr_tex_path, "procedural/hero_rayman_pbr.gf");
        assert_eq!(base.subrect, None);
        assert!((base.normal_strength - 1.15).abs() < 1e-6);
        assert!((base.sss - 0.58).abs() < 1e-6);
        assert_eq!(base.sss_tint, [0.0, 0.0, 0.0]);

        let heli = superheli_pbr_spec();
        assert_eq!(heli.target_tex, "charact/raybody_superheli.gf");
        assert_eq!(heli.pbr_tex_path, "procedural/hero_rayman_superheli_pbr.gf");
        assert!((heli.normal_strength - 1.15).abs() < 1e-6);
        assert!((heli.sss - 0.52).abs() < 1e-6);
        assert_eq!(heli.sss_tint, [0.0, 0.0, 0.0]);
    }
}
