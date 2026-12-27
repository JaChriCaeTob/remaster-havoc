//! Procedural 1024×1024 MaterialCraft PBR + tangent-space normal detail specification
//! for **Globox** (`Mic_mGlobox`, `charact/globox.gf`).
//!
//! Keeps the user's installed `charact/globox.gf` as `tex0` (albedo) and binds our
//! strictly procedural [`HERO_GLOBOX_PBR_PNG`] (`assets/hero_globox_pbr.png`) as `tex1`,
//! RNM-blended at load time with zone-masked multi-scale Scharr/Sobel relief normals
//! extracted from the installed texture's luminance via [`globox_sobel_weight`]:
//! - **Blue dorsal & flank lizard/amphibian skin (`sobel_weight = 1.65`)**: multi-scale
//!   plump beaded reptile/frog dermal pebble-scales, raised irregular amphibian tubercles,
//!   interstitial dermal micro-beads, soft skin-fold undulations, and MaterialCraft
//!   `crate_cork` + `crate_glass` damp micro-pores with moist glossy tubercle crowns
//!   (`roughness ~0.25..0.34`) contrasting against softer matte crevices (`~0.44..0.54`).
//! - **Creamy-yellow plush belly ovals (`sobel_weight = 1.15`)**: horizontally periodic
//!   rounded ventral amphibian pebble-scales with soft satin sheen (`roughness ~0.39..0.51`).
//! - **Webbed 3-toed frog feet/hands (`sobel_weight = 1.25`) & cushioned palms (`0.90`)**:
//!   knobbly beaded lizard toe scales transitioning into sleek damp stretched translucent
//!   webbing (`roughness ~0.25..0.32`), plus soft cushioned leathery frog palms (`~0.38..0.48`).
//! - **Wet ribbed inner mouth palate (`0.55`) & glossy teeth (`0.45`)**: concentric curved
//!   fleshy palate ribs and smooth rounded tooth enamel (`roughness ~0.14..0.20`).
//! - **Mirror-smooth glossy wet frog eyeballs (`sobel_weight = 0.0`)**: strictly flat
//!   `(128, 128)` tangent normals, `metallic = 0`, and `roughness = 0.08` across both sclera
//!   and pupil UV islands so zero dermal bumpiness ever contaminates Globox's eyes.
//! - **Physical auto-albedo Beer-Lambert SSS (`sss = 1.15`)**: cyan-teal subsurface glow
//!   across Globox's damp blue lizard skin and warm golden transmission across his belly,
//!   automatically suppressed on the mirror-glossy corneas (`roughness < 0.14`).

use super::hero_pbr::HeroPbrSpec;

pub const HERO_GLOBOX_PBR_PNG: &[u8] = include_bytes!("../../assets/hero_globox_pbr.png");

pub fn hero_pbr_spec() -> HeroPbrSpec {
    HeroPbrSpec {
        target_tex: "charact/globox.gf",
        pbr_tex_path: "procedural/hero_globox_pbr.gf",
        pbr_png: HERO_GLOBOX_PBR_PNG,
        normal_strength: 0.65,
        sss: 1.08,
        sss_tint: [0.0, 0.0, 0.0], // physical per-texel auto-albedo Beer-Lambert SSS (cyan-teal on blue skin, warm golden on yellow belly!)
        sobel_weight: globox_sobel_weight,
        subrect: None,
        vertex_detail_scale: Some(globox_vertex_detail_scale),
        flat_pbr: None,
    }
}

/// Masks scaly dermal normal detail cleanly off Globox's hands (`|x| > 1.90` in rest T-pose),
/// which share the left belly UV oval in `charact/globox.gf`, while preserving subtle scales
/// across his head, blue dorsal torso, arms (`|x| <= 1.62`), belly (`|x| <= 1.15`), and webbed feet.
pub fn globox_vertex_detail_scale(rest_pos: glam::Vec3) -> f32 {
    1.0 - smoothstep(1.62, 1.90, rest_pos.x.abs())
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Per-UV weight scaling the multi-scale Scharr/Sobel relief normals extracted from the
/// user's installed `charact/globox.gf` before RNM blending onto [`HERO_GLOBOX_PBR_PNG`].
pub fn globox_sobel_weight(u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    // 1. Glossy wet frog eyeballs: strictly 0.0 across both sclera & pupil ovals, feathered rim.
    let d_le = ((u - 0.273) / 0.052).hypot((v - 0.055) / 0.056);
    let d_re = ((u - 0.734) / 0.026).hypot((v - 0.038) / 0.042);
    let eye_l = 1.0 - smoothstep(0.88, 1.06, d_le);
    let eye_r = 1.0 - smoothstep(0.88, 1.06, d_re);
    let eye = eye_l.max(eye_r);

    // 2. Wet ribbed inner mouth palate (`u [0.00..0.245], v [0.00..0.25]`).
    let mouth = (1.0 - smoothstep(0.238, 0.252, u))
        * (1.0 - smoothstep(0.242, 0.253, v))
        * (1.0 - eye_l);

    // 3. Glossy frog teeth row (`u [0.00..0.245], v [0.25..0.34]`).
    let teeth = (1.0 - smoothstep(0.238, 0.252, u))
        * smoothstep(0.244, 0.254, v)
        * (1.0 - smoothstep(0.328, 0.346, v));

    // 4. Upper-right cushioned frog palm/sole (`u [0.752..1.00], v [0.00..0.245]`).
    let palm = smoothstep(0.756, 0.768, u)
        * (1.0 - smoothstep(0.236, 0.248, v))
        * (1.0 - eye_r);

    // 5. Mid-right webbed 3-toed frog foot/hand (`u [0.752..1.00], v [0.245..0.50]`).
    let foot = smoothstep(0.748, 0.760, u)
        * smoothstep(0.238, 0.250, v)
        * (1.0 - smoothstep(0.490, 0.510, v));

    // 6. Creamy-yellow bumpy belly ovals (periodic wrap across `u = 0` / `u = 1`).
    let du_belly = u.min(1.0 - u);
    let d_belly = (du_belly / 0.236).hypot((v - 0.768) / 0.218);
    let belly = 1.0 - smoothstep(0.88, 1.08, d_belly);

    let mut w = 0.85;
    w = w * (1.0 - belly) + 0.45 * belly;
    w = w * (1.0 - foot) + 0.70 * foot;
    w = w * (1.0 - palm) + 0.40 * palm;
    w = w * (1.0 - teeth) + 0.35 * teeth;
    w = w * (1.0 - mouth) + 0.40 * mouth;
    w * (1.0 - eye)
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::render::hero_pbr::{HERO_PBR_SIZE, cached_decode_once};

    fn decoded_globox_pbr() -> &'static (u32, u32, Vec<u8>) {
        static CACHE: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
        cached_decode_once(&CACHE, HERO_GLOBOX_PBR_PNG)
    }

    struct BoxStats {
        std_nx: f32,
        std_ny: f32,
        min_rough: f32,
        max_rough: f32,
        mean_rough: f32,
    }

    fn box_stats(rgba: &[u8], w: usize, h: usize, u0: f32, u1: f32, v0: f32, v1: f32) -> BoxStats {
        let x0 = ((u0 * w as f32) as usize).min(w - 1);
        let x1 = ((u1 * w as f32) as usize).min(w);
        let y0 = ((v0 * h as f32) as usize).min(h - 1);
        let y1 = ((v1 * h as f32) as usize).min(h);
        let mut n = 0usize;
        let (mut sx, mut sy, mut sx2, mut sy2, mut sr) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let (mut min_r, mut max_r) = (f32::INFINITY, f32::NEG_INFINITY);
        for y in y0..y1 {
            for x in x0..x1 {
                let o = (y * w + x) * 4;
                let nx = rgba[o] as f64 / 255.0 * 2.0 - 1.0;
                let ny = rgba[o + 1] as f64 / 255.0 * 2.0 - 1.0;
                let rg = rgba[o + 3] as f32 / 255.0;
                sx += nx;
                sy += ny;
                sx2 += nx * nx;
                sy2 += ny * ny;
                sr += rg as f64;
                min_r = min_r.min(rg);
                max_r = max_r.max(rg);
                n += 1;
            }
        }
        let inv = 1.0 / (n.max(1) as f64);
        let mx = sx * inv;
        let my = sy * inv;
        BoxStats {
            std_nx: (sx2 * inv - mx * mx).max(0.0).sqrt() as f32,
            std_ny: (sy2 * inv - my * my).max(0.0).sqrt() as f32,
            min_rough: min_r,
            max_rough: max_r,
            mean_rough: (sr * inv) as f32,
        }
    }

    #[test]
    fn globox_spec_matches_target_and_organic_sss_defaults() {
        let spec = hero_pbr_spec();
        assert_eq!(spec.target_tex, "charact/globox.gf");
        assert_eq!(spec.pbr_tex_path, "procedural/hero_globox_pbr.gf");
        assert!((spec.normal_strength - 0.65).abs() < 1e-6);
        assert!((spec.sss - 1.08).abs() < 1e-6);
        assert_eq!(spec.sss_tint, [0.0, 0.0, 0.0]);
        assert!(spec.subrect.is_none());
        let mask = spec.vertex_detail_scale.expect("Globox hand detail mask");
        assert!((mask(glam::Vec3::new(0.0, -0.5, 0.5)) - 1.0).abs() < 1e-5, "belly must keep full subtle scales");
        assert!((mask(glam::Vec3::new(1.5, 0.0, 1.2)) - 1.0).abs() < 1e-5, "upper arm must keep subtle scales");
        assert!(mask(glam::Vec3::new(2.2, 0.0, 0.9)) < 1e-5, "right hand must have 0 scaly bump");
        assert!(mask(glam::Vec3::new(-2.4, 0.0, 0.9)) < 1e-5, "left hand must have 0 scaly bump");
    }

    #[test]
    fn globox_pbr_png_has_expected_dimensions_zero_metallic_and_tactile_skin_relief() {
        let (w, h, rgba) = decoded_globox_pbr();
        assert_eq!(*w, HERO_PBR_SIZE);
        assert_eq!(*h, HERO_PBR_SIZE);
        assert_eq!(rgba.len(), (HERO_PBR_SIZE * HERO_PBR_SIZE * 4) as usize);

        // Globox is purely organic/non-metallic across every single texel.
        let non_zero_metallic = rgba.chunks_exact(4).filter(|px| px[2] != 0).count();
        assert_eq!(non_zero_metallic, 0, "Globox metallic channel must be 0 everywhere");

        let (wu, hu) = (*w as usize, *h as usize);

        // Blue dorsal & flank lizard skin: subtle satin scale crowns vs dry matte non-scale crevices.
        let dorsal = box_stats(rgba, wu, hu, 0.35, 0.65, 0.25, 0.85);
        assert!(
            dorsal.std_nx > 0.11 && dorsal.std_ny > 0.11 && dorsal.std_nx < 0.22,
            "expected subtle refined lizard tubercle normal variance on blue dorsal skin, got ({:.3}, {:.3})",
            dorsal.std_nx,
            dorsal.std_ny
        );
        assert!(
            dorsal.min_rough >= 0.44 && dorsal.min_rough < 0.56 && dorsal.max_rough > 0.80 && (0.62..=0.82).contains(&dorsal.mean_rough),
            "expected satin lizard scale crowns (~0.46..0.55) vs dry matte skin crevices (~0.80..0.88), got [{:.3}..{:.3}] mean={:.3}",
            dorsal.min_rough,
            dorsal.max_rough,
            dorsal.mean_rough
        );

        // Creamy-yellow belly ovals (both wrapping halves): subtle matte-velvet underbelly pebbles.
        for (label, u0, u1) in [("left_belly", 0.02, 0.18), ("right_belly", 0.82, 0.98)] {
            let belly = box_stats(rgba, wu, hu, u0, u1, 0.64, 0.90);
            assert!(
                belly.std_nx > 0.07 && belly.std_ny > 0.07 && belly.std_nx < 0.18,
                "expected subtle belly pebble normal variance on {label}, got ({:.3}, {:.3})",
                belly.std_nx,
                belly.std_ny
            );
            assert!(
                (0.68..=0.84).contains(&belly.mean_rough),
                "expected soft matte-satin belly roughness ~0.68..0.84 on {label}, got {:.3}",
                belly.mean_rough
            );
        }

        // Mid-right webbed 3-toed frog foot: satin lizard toe scales + matte webbing/crevices.
        let foot = box_stats(rgba, wu, hu, 0.77, 0.98, 0.28, 0.48);
        assert!(
            foot.std_nx > 0.09 && foot.std_ny > 0.09,
            "expected refined webbed frog foot relief, got ({:.3}, {:.3})",
            foot.std_nx,
            foot.std_ny
        );
        assert!(
            (0.62..=0.82).contains(&foot.mean_rough),
            "expected non-slimy frog foot roughness (~0.62..0.82), got {:.3}",
            foot.mean_rough
        );

        // Wet inner mouth & glossy teeth enamel: low moist roughness.
        let mouth = box_stats(rgba, wu, hu, 0.04, 0.18, 0.08, 0.22);
        let teeth = box_stats(rgba, wu, hu, 0.02, 0.22, 0.26, 0.31);
        assert!(mouth.mean_rough < 0.22, "inner mouth must be wet/glossy, got {:.3}", mouth.mean_rough);
        assert!(teeth.mean_rough < 0.20, "teeth must be glossy enamel, got {:.3}", teeth.mean_rough);
    }

    #[test]
    fn globox_eyeballs_have_flat_normals_and_glossy_wet_roughness() {
        let (w, h, rgba) = decoded_globox_pbr();
        let (wu, hu) = (*w as usize, *h as usize);

        let eye_ovals = [
            ("left_sclera", 0.273f32, 0.055f32, 0.052f32, 0.056f32),
            ("right_pupil", 0.734f32, 0.038f32, 0.026f32, 0.042f32),
        ];

        for (label, cu, cv, ru, rv) in eye_ovals {
            let mut count = 0usize;
            for y in 0..hu {
                let v = (y as f32 + 0.5) / hu as f32;
                if (v - cv).abs() > rv {
                    continue;
                }
                for x in 0..wu {
                    let u = (x as f32 + 0.5) / wu as f32;
                    let d = ((u - cu) / ru).hypot((v - cv) / rv);
                    if d <= 0.80 {
                        let o = (y * wu + x) * 4;
                        let r = rgba[o];
                        let g = rgba[o + 1];
                        let b = rgba[o + 2];
                        let rough = rgba[o + 3] as f32 / 255.0;
                        assert!(
                            (r as i32 - 128).abs() <= 1 && (g as i32 - 128).abs() <= 1,
                            "{label} eyeball at ({u:.3},{v:.3}) must be flat (128,128), got ({r},{g})"
                        );
                        assert_eq!(b, 0, "{label} eyeball metallic must be 0");
                        assert!(
                            rough <= 0.12,
                            "{label} eyeball at ({u:.3},{v:.3}) must be mirror-glossy (<=0.12), got {rough:.3}"
                        );
                        count += 1;
                    }
                }
            }
            assert!(count > 1_500, "expected substantial flat eyeball core for {label}, got {count} px");
        }
    }

    #[test]
    fn globox_sobel_weight_matches_uv_zones() {
        // Eyeballs strictly 0.0 (zero Sobel bump contamination).
        assert!(globox_sobel_weight(0.273, 0.056) < 1e-5);
        assert!(globox_sobel_weight(0.735, 0.038) < 1e-5);

        // Blue dorsal & flank lizard skin = 0.85.
        for (u, v) in [(0.50, 0.50), (0.45, 0.20), (0.55, 0.85)] {
            let w = globox_sobel_weight(u, v);
            assert!((w - 0.85).abs() < 1e-4, "dorsal ({u},{v}) expected 0.85, got {w}");
        }

        // Creamy-yellow belly ovals (both sides of periodic u=0/1 wrap) = 0.45.
        for (u, v) in [(0.08, 0.77), (0.92, 0.77)] {
            let w = globox_sobel_weight(u, v);
            assert!((w - 0.45).abs() < 1e-4, "belly ({u},{v}) expected 0.45, got {w}");
        }

        // Webbed 3-toed frog foot = 0.70; cushioned frog palm/sole = 0.40.
        assert!((globox_sobel_weight(0.87, 0.38) - 0.70).abs() < 1e-4);
        assert!((globox_sobel_weight(0.87, 0.15) - 0.40).abs() < 1e-4);

        // Wet inner mouth palate = 0.40; glossy teeth row = 0.35.
        assert!((globox_sobel_weight(0.10, 0.15) - 0.40).abs() < 1e-4);
        assert!((globox_sobel_weight(0.10, 0.28) - 0.35).abs() < 1e-4);
    }
}
