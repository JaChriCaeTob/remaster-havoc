//! High-fidelity MaterialCraft PBR + OpenGL/engine tangent-space normal detail
//! map specification for **Teensies** (`SET_mTeensy` / `NIK_mTeensy_*`,
//! `charact/teensy.gf`).
//!
//! At runtime, the engine retains the user's installed `charact/teensy.gf` as
//! `tex0` (albedo) and binds our `1024×1024` `assets/hero_teensie_pbr.png` as
//! `tex1`, RNM-blending it with zone-masked Sobel/Scharr luminance relief
//! extracted from the user's `teensy.gf` via [`teensie_sobel_weight`].
//!
//! ## UV Zone Layout (`u` left→right `0..1`, `v` top→bottom `0..1`)
//! - **Left Half (`u < 0.50`): Royal Brocade Teensie Robe**
//!   - **Burgundy Diamond-Quilted Upper-Left Brocade**: plush quilted velvet
//!     twill weave + recessed straight-line diagonal diamond stitching grooves
//!     (`roughness ~0.82..0.88`, `metallic = 0`, `sobel_weight = 1.20`).
//!   - **Pleated Forest-Green Royal Velvet Skirt**: heavy woven royal velvet /
//!     brocade fabric grain (`roughness ~0.80..0.86`, `metallic = 0`,
//!     `sobel_weight = 1.05`).
//!   - **Hammered Antique 24k Metallic-Gold Trim & Eyelets**: diagonal lapel
//!     ribbon, curved upper collar rim & spire, two protruding eyelet tabs,
//!     scalloped gothic-crown bottom hem with three punched circular eyelets,
//!     thin left piping, and lower burgundy-hem gold beads (`metallic ~0.88`,
//!     `roughness ~0.22..0.30`, raised grommet bevels + `metal_weathered`
//!     micro-hammering, `sobel_weight = 1.40`).
//! - **Right Half (`u >= 0.50`): Velvety Teensie Face, Cheek Swirl & Giant Nose**
//!   - **Storybook Velvety Skin**: ultra-fine organic pores (`roughness
//!     ~0.46..0.54`, `metallic = 0`, receives warm Beer-Lambert SSS `0.78`,
//!     `sobel_weight = 0.95`).
//!   - **Glossy Tiny Eye**: tilted oval centered at `(0.764, 0.200)` with
//!     strictly flat normal `(128, 128)`, mirror-smooth `roughness = 0.08`,
//!     `metallic = 0`, and `sobel_weight = 0.0`.
//!   - **Cheeky Grin / Mouth**: smooth damp crescent interior (`u [0.86..1.00],
//!     v [0.33..0.56]`, `roughness ~0.18`, `metallic = 0`, `sobel_weight = 0.35`).

use super::hero_pbr::HeroPbrSpec;

pub const HERO_TEENSIE_PBR_PNG: &[u8] = include_bytes!("../../assets/hero_teensie_pbr.png");

pub fn hero_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/teensy.gf",
        pbr_tex_path: "procedural/hero_teensie_pbr.gf",
        pbr_png: HERO_TEENSIE_PBR_PNG,
        normal_strength: 1.20,
        sss: 0.78,
        sss_tint: [0.0, 0.0, 0.0],
        sobel_weight: teensie_sobel_weight,
        subrect: None,
        vertex_detail_scale: None,
        flat_pbr: None,
    }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn sd_segment(u: f32, v: f32, ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
    let pax = u - ax;
    let pay = v - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-9);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    ((pax - bax * h).hypot(pay - bay * h), h)
}

#[inline]
fn sd_ellipse(u: f32, v: f32, cu: f32, cv: f32, ru: f32, rv: f32) -> f32 {
    ((u - cu) / ru).hypot((v - cv) / rv)
}

#[inline]
fn diagonal_center_u(v: f32) -> f32 {
    let t = ((v - 0.120) / (0.910 - 0.120)).clamp(0.0, 1.0);
    0.348 - 0.322 * t + 0.024 * t * t
}

#[inline]
fn diagonal_half_width_u(v: f32) -> f32 {
    let t = ((v - 0.120) / (0.910 - 0.120)).clamp(0.0, 1.0);
    0.043 - 0.008 * t - 0.005 * smoothstep(0.68, 0.86, v) * (1.0 - smoothstep(0.86, 0.92, v))
}

#[inline]
fn arch_up(u: f32, u0: f32, v0: f32, u1: f32, v1: f32, p: f32) -> f32 {
    let s = ((u - u0) / (u1 - u0).max(1e-6)).clamp(0.0, 1.0);
    v0 + (v1 - v0) * s.powf(p)
}

#[inline]
fn arch_dn(u: f32, u_pk: f32, v_pk: f32, u_tr: f32, v_tr: f32, p: f32) -> f32 {
    let s = ((u - u_pk) / (u_tr - u_pk).max(1e-6)).clamp(0.0, 1.0);
    v_tr + (v_pk - v_tr) * (1.0 - s).powf(p)
}

fn bottom_hem_top_v(u: f32) -> f32 {
    if u < 0.015 || u > 0.500 {
        0.999
    } else if u < 0.112 {
        0.876 + 0.09 * (u - 0.08)
    } else if u < 0.193 {
        arch_up(u, 0.112, 0.884, 0.193, 0.842, 1.55)
    } else if u < 0.232 {
        arch_dn(u, 0.193, 0.842, 0.232, 0.896, 1.85)
    } else if u < 0.289 {
        arch_up(u, 0.232, 0.896, 0.289, 0.863, 1.50)
    } else if u < 0.340 {
        arch_dn(u, 0.289, 0.863, 0.340, 0.914, 1.80)
    } else if u < 0.407 {
        arch_up(u, 0.340, 0.914, 0.407, 0.889, 1.55)
    } else if u < 0.456 {
        arch_dn(u, 0.407, 0.889, 0.456, 0.937, 1.85)
    } else {
        arch_up(u, 0.456, 0.937, 0.500, 0.916, 1.55)
    }
}

#[inline]
fn bottom_hem_bot_v(u: f32) -> f32 {
    (0.920 + 0.165 * u).min(1.0)
}

/// Analytic signed distance (negative inside solid gold trim & eyelet bezels)
/// for all metallic-gold embroidery on the left robe half (`u < 0.500`).
fn gold_solid_sdf(u: f32, v: f32) -> f32 {
    if u >= 0.500 {
        return 1.0;
    }
    // 1. Main diagonal lapel ribbon
    let uc = diagonal_center_u(v);
    let hw_u = diagonal_half_width_u(v);
    let du_diag = ((u - uc).abs() - hw_u) * 0.936;
    let sd_diag = du_diag.max((0.115 - v).max(v - 0.918));

    // 2. Curved upper gold collar rim
    let (d_c1, t_c1) = sd_segment(u, v, 0.345, 0.122, 0.422, 0.088);
    let sd_col1 = d_c1 - (0.024 - 0.010 * t_c1);
    let (d_c2, t_c2) = sd_segment(u, v, 0.422, 0.088, 0.494, 0.032);
    let sd_col2 = d_c2 - (0.014 - 0.004 * t_c2);

    // 3. Upper-left collar spire
    let (d_sp, t_sp) = sd_segment(u, v, 0.314, 0.126, 0.349, 0.030);
    let sd_spire = d_sp - (0.009 - 0.004 * t_sp);

    // 4. Two protruding rounded eyelet tabs on right side of diagonal lapel
    let (d_tb1, _) = sd_segment(u, v, 0.225, 0.448, 0.266, 0.446);
    let sd_tab1 = ((u - 0.266).hypot(v - 0.446) - 0.032).min(d_tb1 - 0.025);
    let (d_tb2, _) = sd_segment(u, v, 0.132, 0.686, 0.176, 0.684);
    let sd_tab2 = ((u - 0.176).hypot(v - 0.684) - 0.038).min(d_tb2 - 0.031);

    // 5. Bottom scalloped gothic-crown gold hem
    let v_top = bottom_hem_top_v(u);
    let v_bot = bottom_hem_bot_v(u);
    let sd_hem_v = (v_top - v).max(v - v_bot);
    let u_left_hem = (0.052 - 0.36 * (v - 0.905) - 0.036).max(0.016);
    let sd_hem = sd_hem_v.max((u_left_hem - u).max(u - 0.500));

    // 6. Thin left-edge gold piping
    let pipe_w = 0.0115 + 0.0035 * smoothstep(0.08, 0.18, v) * (1.0 - smoothstep(0.26, 0.34, v));
    let sd_pipe = (u - pipe_w).max((0.014 - v).max(v - 0.668));

    // 7. Two tiny rounded gold hem beads under burgundy quilted border
    let sd_bead1 = (sd_ellipse(u, v, 0.010, 0.674, 0.014, 0.019) - 1.0) * 0.016;
    let sd_bead2 = (sd_ellipse(u, v, 0.064, 0.692, 0.023, 0.017) - 1.0) * 0.018;

    sd_diag
        .min(sd_col1)
        .min(sd_col2)
        .min(sd_spire)
        .min(sd_tab1)
        .min(sd_tab2)
        .min(sd_hem)
        .min(sd_pipe)
        .min(sd_bead1)
        .min(sd_bead2)
}

#[inline]
fn is_burgundy_brocade(u: f32, v: f32) -> bool {
    if u >= 0.500 || v < 0.018 {
        return false;
    }
    let u_diag_left = if v >= 0.120 {
        diagonal_center_u(v) - diagonal_half_width_u(v)
    } else {
        0.349 - (0.349 - 0.305) * (v / 0.120)
    };
    let v_burg_bot = 0.676 + 0.28 * u;
    u < u_diag_left + 0.004 && v <= v_burg_bot
}

#[inline]
fn eye_elliptic_radius(u: f32, v: f32) -> f32 {
    // Tilted +24 degrees clockwise from vertical (top leans +u, bottom leans -u)
    const COS_A: f32 = 0.913_545_46;
    const SIN_A: f32 = 0.406_736_64;
    let du = u - 0.764;
    let dv = v - 0.200;
    let lx = du * COS_A + dv * SIN_A;
    let ly = -du * SIN_A + dv * COS_A;
    (lx / 0.026).hypot(ly / 0.040)
}

#[inline]
fn mouth_mask(u: f32, v: f32) -> f32 {
    let r_out = sd_ellipse(u, v, 1.036, 0.348, 0.160, 0.218);
    let r_in = sd_ellipse(u, v, 1.028, 0.342, 0.142, 0.143);
    let m_cresc = (1.0 - smoothstep(0.95, 1.04, r_out))
        * smoothstep(0.94, 1.03, r_in)
        * smoothstep(0.332, 0.348, v)
        * smoothstep(0.852, 0.868, u);
    let (d_dimp, _) = sd_segment(u, v, 0.862, 0.340, 0.896, 0.336);
    let m_dimp = (1.0 - smoothstep(0.004, 0.011, d_dimp)) * 0.72;
    m_cresc.max(m_dimp).clamp(0.0, 1.0)
}

/// Zone-masked Sobel/Scharr luminance relief weight for `charact/teensy.gf`.
///
/// Matches the exact UV zones of `hero_teensie_pbr.png`:
/// - Hammered metallic-gold trim & eyelet bezels: `1.40`
/// - Burgundy diamond-quilted upper-left brocade: `1.20`
/// - Pleated forest-green royal velvet skirt: `1.05`
/// - Velvety Teensie face, cheek swirl & nose: `0.95`
/// - Damp cheeky grin / mouth interior: `0.35`
/// - Glossy tiny eye oval (around `(0.764, 0.200)`): `0.00`
pub fn teensie_sobel_weight(u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    if u < 0.500 {
        if gold_solid_sdf(u, v) < 0.005 {
            1.40
        } else if is_burgundy_brocade(u, v) {
            1.20
        } else {
            1.05
        }
    } else {
        let m_mouth = mouth_mask(u, v);
        let w = 0.95 * (1.0 - m_mouth) + 0.35 * m_mouth;
        // Widen zero-Sobel exclusion past the 2.4-texel broad Sobel tap (`128×128` source)
        // so the sharp painted black->white eye contour never creates a sunken socket ring!
        let eye_gate = smoothstep(1.65, 2.25, eye_elliptic_radius(u, v));
        w * eye_gate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 1024;

    fn decode_pbr_rgba() -> Vec<u8> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(HERO_TEENSIE_PBR_PNG));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().expect("teensie PBR png header");
        let mut buf = vec![
            0u8;
            reader
                .output_buffer_size()
                .expect("teensie PBR png output buffer size")
        ];
        let info = reader.next_frame(&mut buf).expect("teensie PBR png decode");
        assert_eq!(info.width as usize, SIZE, "expected 1024px width");
        assert_eq!(info.height as usize, SIZE, "expected 1024px height");
        assert_eq!(
            info.color_type,
            png::ColorType::Rgba,
            "expected RGBA8 packed PBR + normal map"
        );
        buf[..info.buffer_size()].to_vec()
    }

    fn sample_uv(rgba: &[u8], u: f32, v: f32) -> [u8; 4] {
        let x = ((u * SIZE as f32) as usize).min(SIZE - 1);
        let y = ((v * SIZE as f32) as usize).min(SIZE - 1);
        let idx = (y * SIZE + x) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    }

    fn box_normal_and_roughness(
        rgba: &[u8],
        u0: f32,
        u1: f32,
        v0: f32,
        v1: f32,
        min_metallic: u8,
    ) -> (f32, f32, usize) {
        let x0 = ((u0 * SIZE as f32) as usize).min(SIZE);
        let x1 = ((u1 * SIZE as f32) as usize).min(SIZE);
        let y0 = ((v0 * SIZE as f32) as usize).min(SIZE);
        let y1 = ((v1 * SIZE as f32) as usize).min(SIZE);
        let mut dev_sum = 0.0f64;
        let mut rg_sum = 0.0f64;
        let mut count = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * SIZE + x) * 4;
                if rgba[idx + 2] < min_metallic {
                    continue;
                }
                let nx = (rgba[idx] as f64 - 128.0) / 127.0;
                let ny = (rgba[idx + 1] as f64 - 128.0) / 127.0;
                dev_sum += nx.hypot(ny);
                rg_sum += rgba[idx + 3] as f64 / 255.0;
                count += 1;
            }
        }
        assert!(count > 0, "expected non-empty sample box");
        ((dev_sum / count as f64) as f32, (rg_sum / count as f64) as f32, count)
    }

    #[test]
    fn spec_metadata_matches_teensie_texture() {
        let spec = hero_pbr_spec();
        assert_eq!(spec.target_tex, "charact/teensy.gf");
        assert_eq!(spec.pbr_tex_path, "procedural/hero_teensie_pbr.gf");
        assert!((spec.normal_strength - 1.20).abs() < 1e-6);
        assert!((spec.sss - 0.78).abs() < 1e-6);
        assert_eq!(spec.sss_tint, [0.0, 0.0, 0.0]);
        assert!(spec.subrect.is_none());
        assert!(!spec.pbr_png.is_empty());
    }

    #[test]
    fn pbr_png_dimensions_and_metallic_gold_coverage() {
        let rgba = decode_pbr_rgba();
        let half = SIZE / 2;
        let mut left_metallic = 0usize;
        let mut right_metallic = 0usize;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let m = rgba[(y * SIZE + x) * 4 + 2];
                if x < half {
                    if m >= 180 {
                        left_metallic += 1;
                    }
                } else if m > 0 {
                    right_metallic += 1;
                }
            }
        }
        let left_frac = left_metallic as f32 / (SIZE * half) as f32;
        assert!(
            left_frac > 0.03 && left_frac < 0.40,
            "left half gold trim metallic coverage should exceed 3% (got {:.2}%)",
            left_frac * 100.0
        );
        assert_eq!(
            right_metallic, 0,
            "face right half must have 0% metallic pixels"
        );

        // Spot-check diagonal lapel, bottom scalloped hem, tab grommet rim, and open holes
        let diag = sample_uv(&rgba, 0.20, 0.49);
        assert!(diag[2] >= 200, "diagonal gold lapel must be metallic: {diag:?}");
        assert!(
            (0.20..=0.34).contains(&(diag[3] as f32 / 255.0)),
            "diagonal gold roughness out of range: {diag:?}"
        );

        let hem = sample_uv(&rgba, 0.23, 0.93);
        assert!(hem[2] >= 200, "bottom gold hem must be metallic: {hem:?}");
        assert!(
            (0.20..=0.34).contains(&(hem[3] as f32 / 255.0)),
            "bottom gold hem roughness out of range: {hem:?}"
        );

        let tab_rim = sample_uv(&rgba, 0.285, 0.446);
        assert!(tab_rim[2] >= 180, "eyelet tab gold rim must be metallic: {tab_rim:?}");

        let tab_hole = sample_uv(&rgba, 0.266, 0.446);
        assert!(tab_hole[2] <= 15, "punched eyelet aperture should be non-metallic: {tab_hole:?}");
        let hem_hole = sample_uv(&rgba, 0.174, 0.912);
        assert!(hem_hole[2] <= 15, "hem eyelet aperture should be non-metallic: {hem_hole:?}");
    }

    #[test]
    fn glossy_eye_is_flat_and_mirror_smooth() {
        let rgba = decode_pbr_rgba();
        for &(u, v) in &[(0.764, 0.200), (0.770, 0.186), (0.758, 0.214)] {
            let px = sample_uv(&rgba, u, v);
            assert_eq!(px[0], 128, "eye normal X must be flat 128 at ({u}, {v}): {px:?}");
            assert_eq!(px[1], 128, "eye normal Y must be flat 128 at ({u}, {v}): {px:?}");
            assert_eq!(px[2], 0, "eye must be non-metallic at ({u}, {v}): {px:?}");
            let rough = px[3] as f32 / 255.0;
            assert!(
                rough <= 0.12,
                "eye roughness must be <= 0.12 at ({u}, {v}), got {rough:.3}"
            );
            assert_eq!(
                teensie_sobel_weight(u, v),
                0.0,
                "eye sobel_weight must be 0.0 at ({u}, {v})"
            );
        }
    }

    #[test]
    fn normal_relief_and_roughness_on_robe_trim_skin_and_mouth() {
        let rgba = decode_pbr_rgba();

        // Burgundy diamond-quilted brocade
        let (burg_dev, burg_rg, _) = box_normal_and_roughness(&rgba, 0.03, 0.17, 0.08, 0.35, 0);
        assert!(burg_dev > 0.06, "burgundy quilted brocade needs crisp normal relief: {burg_dev:.4}");
        assert!(
            (0.80..=0.90).contains(&burg_rg),
            "burgundy velvet roughness should be ~0.82..0.88, got {burg_rg:.3}"
        );

        // Pleated forest-green royal velvet skirt
        let (green_dev, green_rg, _) = box_normal_and_roughness(&rgba, 0.30, 0.48, 0.30, 0.78, 0);
        assert!(green_dev > 0.05, "green velvet skirt needs woven brocade relief: {green_dev:.4}");
        assert!(
            (0.78..=0.88).contains(&green_rg),
            "green velvet roughness should be ~0.80..0.86, got {green_rg:.3}"
        );

        // Hammered metallic-gold trim & eyelet bezels
        let (gold_dev, gold_rg, gold_cnt) =
            box_normal_and_roughness(&rgba, 0.00, 0.50, 0.00, 1.00, 200);
        assert!(gold_cnt > 25_000, "expected substantial gold trim coverage: {gold_cnt}");
        assert!(gold_dev > 0.08, "hammered gold trim needs embossed/hammered normal relief: {gold_dev:.4}");
        assert!(
            (0.20..=0.32).contains(&gold_rg),
            "hammered gold roughness should be ~0.22..0.30, got {gold_rg:.3}"
        );

        // Soft velvety Teensie face skin
        let (skin_dev, skin_rg, _) = box_normal_and_roughness(&rgba, 0.55, 0.72, 0.45, 0.78, 0);
        assert!(
            skin_dev > 0.015 && skin_dev < 0.15,
            "face skin should have ultra-fine organic pore relief, got {skin_dev:.4}"
        );
        assert!(
            (0.45..=0.56).contains(&skin_rg),
            "face skin roughness should be ~0.46..0.54, got {skin_rg:.3}"
        );

        // Cheeky grin / damp mouth interior
        let mouth = sample_uv(&rgba, 0.945, 0.510);
        let mouth_rg = mouth[3] as f32 / 255.0;
        assert!(
            mouth_rg <= 0.24,
            "damp mouth interior roughness should be ~0.18, got {mouth_rg:.3}"
        );
    }

    #[test]
    fn sobel_weight_matches_all_teensie_uv_zones() {
        assert!((teensie_sobel_weight(0.20, 0.49) - 1.40).abs() < 1e-5);
        assert!((teensie_sobel_weight(0.23, 0.93) - 1.40).abs() < 1e-5);
        assert!((teensie_sobel_weight(0.266, 0.446) - 1.40).abs() < 1e-5);
        assert!((teensie_sobel_weight(0.10, 0.22) - 1.20).abs() < 1e-5);
        assert!((teensie_sobel_weight(0.40, 0.55) - 1.05).abs() < 1e-5);
        assert!((teensie_sobel_weight(0.68, 0.55) - 0.95).abs() < 1e-5);
        assert_eq!(teensie_sobel_weight(0.764, 0.200), 0.0);
        let mouth_w = teensie_sobel_weight(0.945, 0.510);
        assert!(
            (mouth_w - 0.35).abs() < 0.03,
            "mouth sobel weight should be ~0.35, got {mouth_w:.3}"
        );
    }
}
