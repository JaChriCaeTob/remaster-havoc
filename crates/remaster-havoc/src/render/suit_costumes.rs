//! Native 1024×1024 Laser-Washing Powder Suit Costume Redesign Engine.
//!
//! Takes the user's installed 256×256 `.gf` suit textures (bundling ZERO proprietary
//! game art in git) and upgrades ALL 5 of Rayman's powerup suit costumes into bespoke,
//! high-resolution 1024×1024 Albedo + OpenGL Tangent-Space Normal + Metallic + Roughness
//! PBR texture pairs tailored to each suit's unique construction and materials:
//!
//! 1. **Heavy Metal Fist** (`charact/raybody_forcefist.gf`) — Diamond-quilted crimson
//!    ballistic armor leather, cobalt ribbed collar with silver topstitching, forged
//!    brushed-gold riveted chest "O" ring, armored cleats & brushed steel clasp.
//! 2. **LockJaw** (`charact/raybody_grappin.gf`) — Electric-blue hex-ripstop insulated
//!    storm-tech weave, emerald quilted neoprene collar, machined brass-and-cyan coil
//!    chest "O", deep hexagonal grapple treads.
//! 3. **Vortex** (`charact/raybody_tornado.gf`) — Emerald aero-herringbone wind-runner
//!    twill with sweeping contour seams, tailored crimson aviator-leather collar,
//!    engraved cyclone-vane brushed gold chest "O", swept aero treads.
//! 4. **Shock Rocket** (`charact/ray_snipingfist.gf`) — Safety-orange aerospace Nomex
//!    ripstop flight suit with recessed thermal panels, cobalt ballistic-nylon collar,
//!    machined titanium bezel & luminous cream mission chest "O", ribbed thruster boots.
//! 5. **Throttle Copter** (`charact/raybody_superheli.gf`, embedded `[0..213/256]` body)
//!    — Golden-amber quilted aviator flight jumpsuit with stitched harness seams, royal
//!    purple waxed-leather collar, burnt-orange enameled & brass-bezel aviator chest "O".
//! 6. **Heavy Metal Gauntlets & Thrown Fist** (`charact/rayhands_forcefist.gf`) — Original
//!    model preserved; forged candy-crimson metallic lacquer with embossed swirl normal
//!    relief, machined beveled cuff, brushed mirror-chrome claws/spikes & 4-facet pyramid stud.
//! 7. **Vortex Cyclone Gauntlets & Thrown Fist** (`charact/rayhands_tornado.gf`) — Original
//!    model preserved; metallic-enamel emerald carapace, softly glowing golden cyclone swirl
//!    medallion, gloss checkered racing turbine collar, brushed chrome trim & crimson leather gloves.
//!
//! On every suit, Rayman's face, nose, smile, eyeballs, pupils, teeth, and mouth stay
//! clean, warm, and silky-smooth with Beer-Lambert SSS (zero smudges, flat glassy corneas).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, OnceLock};

use r3_data::gf::Image;

use super::hero_pbr::{HERO_PBR_SIZE, rnm_blend};
use super::texture::TextureData;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuitKind {
    HeavyMetal,
    LockJaw,
    Vortex,
    ShockRocket,
    Throttle,
}

impl SuitKind {
    pub fn from_texture_path(path: &str) -> Option<Self> {
        match path {
            "charact/raybody_forcefist.gf" => Some(Self::HeavyMetal),
            "charact/raybody_grappin.gf" => Some(Self::LockJaw),
            "charact/raybody_tornado.gf" => Some(Self::Vortex),
            "charact/ray_snipingfist.gf" => Some(Self::ShockRocket),
            "charact/raybody_superheli.gf" => Some(Self::Throttle),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn tag(self) -> &'static str {
        match self {
            Self::HeavyMetal => "heavy_metal",
            Self::LockJaw => "lockjaw",
            Self::Vortex => "vortex",
            Self::ShockRocket => "shock_rocket",
            Self::Throttle => "throttle",
        }
    }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393))
        .wrapping_add(y.wrapping_mul(668_265_263))
        ^ 0x27d4_eb2d;
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519_u32 as i32);
    h = h ^ (h >> 13);
    ((h as u32) & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy);
    let b = hash2(ix + 1, iy);
    let c = hash2(ix, iy + 1);
    let d = hash2(ix + 1, iy + 1);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

#[inline]
fn fbm2(x: f32, y: f32) -> f32 {
    value_noise(x, y) * 0.65 + value_noise(x * 2.07 + 13.7, y * 2.07 + 7.1) * 0.35
}

/// Fast clamped Catmull-Rom 1D weight.
#[inline]
fn catmull_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

fn sample_bicubic_rgb(src: &[u8], sw: usize, sh: usize, u: f32, v: f32) -> [f32; 3] {
    let fx = u.clamp(0.0, 1.0) * sw as f32 - 0.5;
    let fy = v.clamp(0.0, 1.0) * sh as f32 - 0.5;
    let ix = fx.floor() as isize;
    let iy = fy.floor() as isize;
    let wx = catmull_weights(fx - ix as f32);
    let wy = catmull_weights(fy - iy as f32);

    let mut acc = [0.0f32; 3];
    let mut lo = [1.0f32; 3];
    let mut hi = [0.0f32; 3];
    for dy in -1..=2isize {
        let py = (iy + dy).clamp(0, sh as isize - 1) as usize;
        let wy_k = wy[(dy + 1) as usize];
        for dx in -1..=2isize {
            let px = (ix + dx).clamp(0, sw as isize - 1) as usize;
            let w = wy_k * wx[(dx + 1) as usize];
            let o = (py * sw + px) * 4;
            for c in 0..3 {
                let val = src[o + c] as f32 * (1.0 / 255.0);
                acc[c] += val * w;
                if (0..=1).contains(&dx) && (0..=1).contains(&dy) {
                    lo[c] = lo[c].min(val);
                    hi[c] = hi[c].max(val);
                }
            }
        }
    }
    // Anti-ringing clamp to the 2×2 bilinear neighborhood
    for c in 0..3 {
        acc[c] = acc[c].clamp((lo[c] - 0.03).max(0.0), (hi[c] + 0.03).min(1.0));
    }
    acc
}

/// Evaluates an isotropic 2D hexagonal grid distance to cell border (`0.0` = border line, `1.0` = cell center).
#[inline]
fn hex_border_dist(x: f32, y: f32) -> f32 {
    const S3: f32 = 1.7320508;
    let r = [1.0f32, S3];
    let h = [0.5f32, S3 * 0.5];
    let ax = (x.rem_euclid(r[0])) - h[0];
    let ay = (y.rem_euclid(r[1])) - h[1];
    let bx = ((x - h[0]).rem_euclid(r[0])) - h[0];
    let by = ((y - h[1]).rem_euclid(r[1])) - h[1];
    let (px, py) = if ax * ax + ay * ay < bx * bx + by * by { (ax, ay) } else { (bx, by) };
    let apx = px.abs();
    let apy = py.abs();
    let d = apx.max(apx * 0.5 + apy * (S3 * 0.5));
    (0.5 - d).clamp(0.0, 0.5) * 2.0
}

#[inline]
fn is_hood_collar_pixel(suit: SuitKind, rgb: [f32; 3], u: f32, v: f32) -> f32 {
    // Geometric prior: hood collar occupies the upper-left triangle of `u >= 0.6133, v < 0.7461`
    // plus the narrow lapel fold sweeping down-right past the grommet `(0.929, 0.277)`.
    // Combine with exact installed hue separation so seam borders are razor-clean!
    let [r, g, b] = rgb;
    let hue_score = match suit {
        // Blue hood vs crimson torso
        SuitKind::HeavyMetal => smoothstep(-0.08, 0.14, b - r),
        // Emerald green hood vs cobalt blue torso
        SuitKind::LockJaw => smoothstep(-0.06, 0.12, g - b * 0.92),
        // Crimson red hood vs emerald green torso
        SuitKind::Vortex => smoothstep(-0.06, 0.14, r - g),
        // Cobalt blue hood vs safety orange torso
        SuitKind::ShockRocket => smoothstep(-0.08, 0.14, b - r * 0.95),
        // Royal purple hood vs golden-yellow torso
        SuitKind::Throttle => smoothstep(-0.05, 0.14, b - g * 0.85),
    };
    // Guard lower chest/belly area so shadows never accidentally trigger hood classification
    let geom_guard = 1.0 - smoothstep(0.46, 0.58, v + (u - 0.613) * 0.45);
    (hue_score * (0.35 + 0.65 * geom_guard)).clamp(0.0, 1.0)
}

#[inline]
fn is_chest_o_pixel(suit: SuitKind, rgb: [f32; 3], u: f32, v: f32) -> (f32, f32, f32) {
    // Chest "O" ring wraps at the right edge of the torso region around `(0.992, 0.458)`.
    // Returns `(ring_mask, radial_t in 0..1 across ring width, angle_rad)`.
    let du = u - 0.994;
    let dv = v - 0.462;
    let r_dist = du.hypot(dv);
    let ang = dv.atan2(du);
    let geom_ring = smoothstep(0.044, 0.054, r_dist) * (1.0 - smoothstep(0.104, 0.118, r_dist));
    if geom_ring <= 0.001 {
        return (0.0, 0.5, ang);
    }
    let [r, g, b] = rgb;
    let luma = r * 0.299 + g * 0.587 + b * 0.114;
    let color_match = match suit {
        // Bright yellow/gold O on crimson, blue, or green torso
        SuitKind::HeavyMetal | SuitKind::LockJaw | SuitKind::Vortex => {
            smoothstep(0.42, 0.62, r * 0.6 + g * 0.5 - b * 0.45)
        }
        // Bright cream-white O on orange torso
        SuitKind::ShockRocket => smoothstep(0.76, 0.88, luma) * smoothstep(0.45, 0.72, b),
        // Vibrant burnt-orange O on golden-yellow torso
        SuitKind::Throttle => smoothstep(0.18, 0.36, r - g),
    };
    let radial_t = ((r_dist - 0.050) / 0.056).clamp(0.0, 1.0);
    ((geom_ring * color_match).clamp(0.0, 1.0), radial_t, ang)
}

/// Evaluates per-suit procedural surface height (`0..1`), `(metallic, roughness)`, and
/// subtle albedo tint/shading modulation `(albedo_mul, albedo_add)` in normalized Rayman
/// base atlas UV `(u, v)` in `[0..1, 0..1]`.
fn eval_suit_pixel(
    suit: SuitKind,
    u: f32,
    v: f32,
    base_rgb: [f32; 3],
) -> (f32, f32, f32, [f32; 3], [f32; 3]) {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    // 1. Face / nose / smile (`u < 0.4883, v < 0.3750`)
    if u < 0.4883 && v < 0.3750 {
        let [r, g, b] = base_rgb;
        // Detect warm peachy skin vs colored suit hair-root/bandana triangle in top-right!
        let is_skin = smoothstep(0.06, 0.18, r - b) * smoothstep(-0.08, 0.06, r - g * 0.85);
        if is_skin > 0.5 {
            // Smooth velvety matte skin with delicate micro-pores, zero sweaty plastic shine
            let pore = (value_noise(u * 260.0, v * 260.0) - 0.5) * 0.024;
            return (0.5 + pore, 0.0, 0.83, [1.0, 1.0, 1.0], [0.0; 3]);
        } else {
            // Suit hair/bandana edge in top-right corner of face quad: soft silky-matte hair / trim
            let strand = (v * 95.0 + value_noise(u * 40.0, v * 12.0) * 1.5).sin() * 0.10;
            return (0.5 + strand, 0.0, 0.67, [1.0 + strand * 0.06; 3], [0.0; 3]);
        }
    }

    // 2. Hair strands (`u in [0.4883..0.6133], v < 0.5000`)
    if (0.4883..0.6133).contains(&u) && v < 0.5000 {
        let s1 = (u * 380.0 + value_noise(u * 30.0, v * 8.0) * 3.2).sin();
        let s2 = (u * 760.0 + value_noise(u * 55.0, v * 14.0) * 2.0).sin();
        let h = 0.5 + s1 * 0.12 + s2 * 0.06;
        let sheen = 1.0 + s1 * 0.04;
        return (h, 0.0, 0.67, [sheen; 3], [0.0; 3]);
    }

    // 3. Glossy black pupils (`u in [0.3672..0.4883], v in [0.3750..0.5000]`) & eyeballs (`u < 0.25, v in [0.50..0.75]`)
    if (v >= 0.3750 && v < 0.5000 && u >= 0.3672 && u < 0.4883)
        || (v >= 0.5000 && v < 0.7500 && u < 0.2500)
    {
        return (0.5, 0.0, 0.07, [1.0; 3], [0.0; 3]);
    }

    // 4. Braided drawstring cord & trim (`u < 0.3672, v in [0.3750..0.5000]`)
    if u < 0.3672 && v >= 0.3750 && v < 0.5000 {
        let diag1 = ((u * 210.0 + v * 150.0) * TAU * 0.35).sin();
        let diag2 = ((u * 210.0 - v * 150.0) * TAU * 0.35).sin();
        let braid = (diag1 * 0.55 + diag2 * 0.45) * 0.32;
        let mul = 1.0 + braid * 0.18;
        return (0.5 + braid, 0.04, 0.72, [mul; 3], [0.0; 3]);
    }

    // 5. Enamel teeth & wet inner mouth (`u in [0.25..0.375], v in [0.50..0.75]`)
    if (0.2500..0.3750).contains(&u) && v >= 0.5000 && v < 0.7500 {
        let r = if v < 0.6250 { 0.15 } else { 0.13 };
        return (0.5, 0.0, r, [1.0; 3], [0.0; 3]);
    }

    // 6. Small skin/trim strip (`u in [0.375..0.4727], v in [0.50..0.75]`)
    if (0.3750..0.4727).contains(&u) && v >= 0.5000 && v < 0.7500 {
        let grain = (fbm2(u * 140.0, v * 140.0) - 0.5) * 0.06;
        return (0.5 + grain, 0.0, 0.83, [1.0; 3], [0.0; 3]);
    }

    // 7. Bespoke Rubber Sneaker Sole Tread (`u in [0.4727..0.6133], v in [0.50..0.75]`)
    if (0.4727..0.6133).contains(&u) && v >= 0.5000 && v < 0.7500 {
        let su = (u - 0.5430) / 0.068;
        let sv = (v - 0.6250) / 0.122;
        let in_sole = 1.0 - smoothstep(0.76, 0.94, su.abs().powf(2.6) + sv.abs().powf(2.6));
        let tread = match suit {
            SuitKind::HeavyMetal => {
                // Aggressive heavy V-chevron combat lugs
                let chev = ((sv * 11.0 + su.abs() * 3.8).rem_euclid(1.0) - 0.5).abs();
                smoothstep(0.16, 0.28, chev)
            }
            SuitKind::LockJaw => {
                // Deep interlocking hexagonal anti-slip grapple lugs
                smoothstep(0.12, 0.28, hex_border_dist(su * 5.0, sv * 9.0))
            }
            SuitKind::Vortex => {
                // Swept aerodynamic curved chevron turbine channels
                let arc = ((sv * 12.0 - su * su * 3.5).rem_euclid(1.0) - 0.5).abs();
                smoothstep(0.14, 0.26, arc)
            }
            SuitKind::ShockRocket => {
                // Precision aerospace horizontal thruster bars + center channel
                let bars = ((sv * 13.0).rem_euclid(1.0) - 0.5).abs();
                let split = smoothstep(0.06, 0.14, su.abs());
                smoothstep(0.14, 0.24, bars) * (0.35 + 0.65 * split)
            }
            SuitKind::Throttle => {
                // Classic diamond-lugged aviator flight-boot tread
                let d1 = ((sv * 10.0 + su * 6.0).rem_euclid(1.0) - 0.5).abs();
                let d2 = ((sv * 10.0 - su * 6.0).rem_euclid(1.0) - 0.5).abs();
                smoothstep(0.12, 0.24, d1.min(d2))
            }
        };
        let rubber = (value_noise(u * 320.0, v * 320.0) - 0.5) * 0.08;
        let h = 0.22 + (0.68 * tread) * in_sole + 0.45 * (1.0 - in_sole) + rubber;
        let ao = 0.72 + 0.34 * (tread * in_sole + (1.0 - in_sole));
        return (h, 0.02, 0.78 - 0.06 * tread, [ao; 3], [0.0; 3]);
    }

    // 8. Gloves (`u < 0.5781, v >= 0.7500`) — tailored tactical leather/weave gloves per suit!
    if u < 0.5781 && v >= 0.7500 {
        let grain = (fbm2(u * 210.0, v * 210.0) - 0.5) * 0.16;
        let seam = match suit {
            SuitKind::LockJaw => (hex_border_dist(u * 90.0, v * 90.0) - 0.5) * 0.12,
            SuitKind::ShockRocket => {
                let gx = ((u * 130.0).rem_euclid(1.0) - 0.5).abs();
                let gy = ((v * 130.0).rem_euclid(1.0) - 0.5).abs();
                (smoothstep(0.06, 0.16, gx.min(gy)) - 0.5) * 0.10
            }
            SuitKind::Throttle => (u * 90.0).sin() * 0.08,
            _ => 0.0,
        };
        let h = 0.50 + grain + seam;
        let rough = match suit {
            SuitKind::HeavyMetal => 0.46,
            SuitKind::LockJaw => 0.52,
            SuitKind::Vortex => 0.48,
            SuitKind::ShockRocket => 0.56,
            SuitKind::Throttle => 0.48,
        };
        let mul = 1.0 + (grain + seam) * 0.25;
        return (h, 0.04, rough, [mul; 3], [0.0; 3]);
    }

    // 9. Sneakers (`u >= 0.5781, v >= 0.7461`)
    if u >= 0.5781 && v >= 0.7461 {
        // 9a. Faceted jewel heel gem at `(0.8746, 0.9377)`, tilted -25.5 deg, in tiny metal bezel!
        let gdu = u - 0.8746;
        let gdv = v - 0.9377;
        let ang = (-25.5f32).to_radians();
        let (sa, ca) = ang.sin_cos();
        let gx = gdu * ca + gdv * sa;
        let gy = -gdu * sa + gdv * ca;
        let gr = (gx / 0.033).hypot(gy / 0.023);
        if gr < 1.24 {
            if gr < 0.94 {
                // Glossy dome jewel
                let dome = (1.0 - gr * gr).max(0.0).sqrt();
                return (0.45 + 0.50 * dome, 0.12, 0.10, [1.08, 1.06, 1.04], [0.02; 3]);
            } else {
                // Machined metallic bezel rim around the heel gem
                let rim = 1.0 - ((gr - 1.09).abs() / 0.15).clamp(0.0, 1.0);
                return (0.50 + 0.32 * rim, 0.88, 0.22, [0.78, 0.80, 0.84], [0.06; 3]);
            }
        }

        // 9b. Machined 3-bar brushed metallic vent clasp (`u [0.928..0.990], v [0.756..0.822]`)
        if (0.928..=0.990).contains(&u) && (0.756..=0.822).contains(&v) {
            let cu = (u - 0.959) / 0.031;
            let cv = (v - 0.789) / 0.033;
            let edge_d = cu.abs().max(cv.abs());
            let frame = smoothstep(0.76, 0.88, edge_d) * (1.0 - smoothstep(0.95, 1.02, edge_d));
            let bar_wave = ((cv + 0.72) * 2.2).rem_euclid(1.0);
            let bar = if cu.abs() < 0.76 && cv.abs() < 0.76 {
                smoothstep(0.18, 0.34, bar_wave) * (1.0 - smoothstep(0.68, 0.84, bar_wave))
            } else {
                0.0
            };
            let raised = frame.max(bar);
            let brush = (value_noise(u * 420.0, v * 48.0) - 0.5) * 0.06;
            let h = 0.22 + 0.68 * raised + brush;
            let tint = match suit {
                SuitKind::Vortex | SuitKind::Throttle => [0.95, 0.86, 0.68], // warm brushed brass-steel
                _ => [0.88, 0.92, 0.98], // brushed titanium-chrome
            };
            let mul = 0.45 + 0.65 * raised;
            return (
                h,
                0.88 * raised + 0.35 * (1.0 - raised),
                0.20 + 0.35 * (1.0 - raised),
                [tint[0] * mul, tint[1] * mul, tint[2] * mul],
                [0.0; 3],
            );
        }

        // 9c. Sneaker Vamp (`r_vamp < 1.0`) vs Molded Rubber Bumper/Midsole
        let vdu = ((u - 0.7148) / 0.1720).abs();
        let vdv = ((v - 0.7420).max(0.0) / 0.1815).abs();
        let r_vamp = (vdu.powf(2.08) + vdv.powf(2.08)).powf(1.0 / 2.08);
        if r_vamp < 1.03 {
            // Double-stitched leather welt tracking right inside the vamp perimeter!
            let stitch_band = (1.0 - ((r_vamp - 0.915).abs() / 0.038).clamp(0.0, 1.0)).powi(2);
            let dash = ((u + v) * 240.0).sin() * 0.5 + 0.5;
            let stitch = stitch_band * smoothstep(0.32, 0.65, dash);
            let groove = 1.0 - ((r_vamp - 0.965).abs() / 0.025).clamp(0.0, 1.0);

            let weave = match suit {
                SuitKind::HeavyMetal => {
                    let q1 = ((u * 95.0 + v * 95.0).rem_euclid(1.0) - 0.5).abs();
                    let q2 = ((u * 95.0 - v * 95.0).rem_euclid(1.0) - 0.5).abs();
                    smoothstep(0.06, 0.18, q1.min(q2)) * 0.22 - 0.11
                }
                SuitKind::LockJaw => (hex_border_dist(u * 110.0, v * 110.0) - 0.5) * 0.22,
                SuitKind::Vortex => (u * 180.0 - v * 90.0).sin() * 0.08 + (fbm2(u * 200.0, v * 200.0) - 0.5) * 0.10,
                SuitKind::ShockRocket => {
                    let rx = ((u * 150.0).rem_euclid(1.0) - 0.5).abs();
                    let ry = ((v * 150.0).rem_euclid(1.0) - 0.5).abs();
                    (smoothstep(0.08, 0.18, rx.min(ry)) - 0.5) * 0.18
                }
                SuitKind::Throttle => (fbm2(u * 180.0, v * 180.0) - 0.5) * 0.16 + ((v * 110.0).sin() * 0.07),
            };
            let h = 0.52 + weave - groove * 0.26 + stitch * 0.22;
            let mul = 1.0 + weave * 0.35 - groove * 0.22 + stitch * 0.14;
            let rough = match suit {
                SuitKind::HeavyMetal => 0.44,
                SuitKind::ShockRocket => 0.52,
                _ => 0.56,
            };
            return (h, if suit == SuitKind::HeavyMetal { 0.16 } else { 0.04 }, rough, [mul; 3], [0.0; 3]);
        }

        // White/colored vulcanized rubber midsole & ankle cuff with fine molded welt
        let peb = (fbm2(u * 260.0, v * 260.0) - 0.5) * 0.12;
        let rib = (1.0 - ((v - 0.965).abs() / 0.014).clamp(0.0, 1.0)) * 0.18;
        let h = 0.50 + peb + rib;
        return (h, 0.02, 0.44, [1.0 + peb * 0.20 + rib * 0.12; 3], [0.0; 3]);
    }

    // 10. HERO SUIT TORSO, HOOD COLLAR, CHROME GROMMET & CHEST "O" (`u >= 0.6133, v < 0.7461`)
    if u >= 0.6133 && v < 0.7461 {
        // 10a. Machined metallic drawstring eyelet grommet at `(0.9290, 0.2766)`
        let ed = (u - 0.9290).hypot(v - 0.2766);
        if ed < 0.0235 {
            if ed < 0.0085 {
                // Dark recessed grommet hole
                return (0.10, 0.10, 0.75, [0.22; 3], [0.0; 3]);
            } else if ed < 0.0185 {
                // Raised 3D toroidal polished metallic eyelet
                let t = (ed - 0.0085) / 0.0100;
                let profile = (t * std::f32::consts::PI).sin();
                let tint = match suit {
                    SuitKind::Vortex | SuitKind::Throttle => [0.98, 0.86, 0.62],
                    _ => [0.90, 0.94, 1.0],
                };
                return (0.40 + 0.55 * profile, 0.92, 0.18, tint, [0.05; 3]);
            } else {
                // Dark stitched recess seat around grommet
                return (0.28, 0.05, 0.72, [0.68; 3], [0.0; 3]);
            }
        }

        // 10b. Redesigned Metallic / Enameled Chest "O" Emblem!
        let (o_mask, o_rad, o_ang) = is_chest_o_pixel(suit, base_rgb, u, v);
        if o_mask > 0.35 {
            // Crisp beveled profile across ring width (raised chamfered inner & outer rims!)
            let bevel = smoothstep(0.0, 0.16, o_rad) * (1.0 - smoothstep(0.84, 1.0, o_rad));
            let rim_edge = (1.0 - ((o_rad - 0.10).abs() / 0.09).clamp(0.0, 1.0))
                .max(1.0 - ((o_rad - 0.90).abs() / 0.09).clamp(0.0, 1.0));
            let brush = (value_noise(o_ang * 24.0, o_rad * 45.0) - 0.5) * 0.05;

            let (h, met, rough, mul, add) = match suit {
                SuitKind::HeavyMetal => {
                    // Forged brushed-gold armor ring + 6 domed titanium micro-rivets!
                    let seg = ((o_ang / TAU + 1.0) * 8.0).rem_euclid(1.0) - 0.5;
                    let r_riv = (seg * 1.8).hypot((o_rad - 0.50) * 2.2);
                    let rivet = (1.0 - smoothstep(0.16, 0.32, r_riv)) * 0.28;
                    let hh = 0.55 + 0.30 * bevel + rivet + brush;
                    let mm = 1.02 + 0.10 * bevel + rivet * 0.35;
                    (hh, 0.88, 0.22, [mm, mm * 0.98, mm * 0.92], [0.02, 0.015, 0.0])
                }
                SuitKind::LockJaw => {
                    // Machined brass-gold electrostatic coil ring with recessed cyan-lit center channel!
                    let groove = 1.0 - ((o_rad - 0.50).abs() / 0.16).clamp(0.0, 1.0);
                    let hh = 0.58 + 0.28 * bevel - groove * 0.22 + brush;
                    let add_c = [0.02 * groove, 0.24 * groove, 0.32 * groove];
                    let mul_c = [1.0 - 0.28 * groove, 1.02, 1.05 + 0.25 * groove];
                    (hh, 0.84 * (1.0 - 0.45 * groove), 0.24, mul_c, add_c)
                }
                SuitKind::Vortex => {
                    // Engraved brushed-gold cyclone medallion with diagonal swept turbine-vane grooves!
                    let vane = (o_ang * 10.0 + o_rad * 5.0).sin() * 0.5 + 0.5;
                    let cut = smoothstep(0.72, 0.92, vane) * bevel * 0.22;
                    let hh = 0.58 + 0.30 * bevel - cut + brush;
                    let mm = 1.04 - cut * 0.55;
                    (hh, 0.88, 0.22, [mm, mm * 0.99, mm * 0.94], [0.015, 0.01, 0.0])
                }
                SuitKind::ShockRocket => {
                    // Machined brushed-titanium inner/outer bezel framing a luminous satin aerospace ring!
                    let hh = 0.56 + 0.32 * bevel + 0.14 * rim_edge + brush;
                    let met = 0.24 + 0.68 * rim_edge;
                    let rough = 0.26 - 0.08 * rim_edge;
                    let mul = 1.05 - 0.12 * rim_edge;
                    (hh, met, rough, [mul, mul, mul * 1.02], [0.04, 0.035, 0.02])
                }
                SuitKind::Throttle => {
                    // Burnt-orange enameled aviator crest inside polished brushed-brass twin bezel rings!
                    let hh = 0.54 + 0.28 * bevel + 0.18 * rim_edge + brush;
                    let met = 0.14 + 0.76 * rim_edge;
                    let rough = 0.28 - 0.08 * rim_edge;
                    let mul = if rim_edge > 0.35 { [1.10, 0.96, 0.64] } else { [1.04, 1.02, 1.0] };
                    (hh, met, rough, mul, [0.01, 0.005, 0.0])
                }
            };
            return (h, met, rough, mul, add);
        }

        // 10c. Hood Collar vs Torso Suit Redesign!
        let hood_w = is_hood_collar_pixel(suit, base_rgb, u, v);
        // Subtle seam shadow & topstitching right along the hood-collar / torso boundary!
        let collar_edge = (1.0 - (hood_w - 0.5).abs() * 2.0).powi(2);

        if hood_w > 0.5 {
            // TAILORED HOOD COLLAR per suit
            let (weave_h, met, rough, mul) = match suit {
                SuitKind::HeavyMetal => {
                    // Reinforced cobalt ribbed ballistic-leather collar + silver contrast double-stitching
                    let rib = ((u * 130.0 - v * 115.0).sin() * 0.5 + 0.5) * 0.18;
                    let grain = (fbm2(u * 230.0, v * 230.0) - 0.5) * 0.10;
                    let st = collar_edge * smoothstep(0.3, 0.7, ((u + v) * 260.0).sin() * 0.5 + 0.5);
                    (0.50 + rib + grain + st * 0.16, 0.06, 0.58, [1.0 + rib * 0.25 + st * 0.24; 3])
                }
                SuitKind::LockJaw => {
                    // Weatherproof emerald quilted neoprene/canvas collar
                    let hex = (hex_border_dist(u * 105.0, v * 105.0) - 0.5) * 0.20;
                    let twill = ((u * 280.0 + v * 280.0).sin()) * 0.05;
                    (0.50 + hex + twill, 0.03, 0.62, [1.0 + hex * 0.26; 3])
                }
                SuitKind::Vortex => {
                    // Tailored crimson aviator-leather collar with fine parallel wind-fluted ribs
                    let flute = ((u * 90.0 + v * 135.0).sin()) * 0.12;
                    let leather = (fbm2(u * 240.0, v * 240.0) - 0.5) * 0.12;
                    (0.50 + flute + leather, 0.04, 0.52, [1.0 + flute * 0.20 + leather * 0.18; 3])
                }
                SuitKind::ShockRocket => {
                    // Cobalt Cordura ballistic-nylon flight collar with micro-grid weave
                    let gx = ((u * 220.0).rem_euclid(1.0) - 0.5).abs();
                    let gy = ((v * 220.0).rem_euclid(1.0) - 0.5).abs();
                    let grid = (smoothstep(0.08, 0.20, gx.min(gy)) - 0.5) * 0.18;
                    (0.50 + grid, 0.05, 0.66, [1.0 + grid * 0.24; 3])
                }
                SuitKind::Throttle => {
                    // Royal-purple waxed aviator leather collar with golden contrast edge stitch
                    let leather = (fbm2(u * 220.0, v * 220.0) - 0.5) * 0.14;
                    let st = collar_edge * smoothstep(0.3, 0.7, ((u + v) * 260.0).sin() * 0.5 + 0.5);
                    let m = 1.0 + leather * 0.22;
                    (
                        0.50 + leather + st * 0.18,
                        0.05,
                        0.52,
                        [m + st * 0.30, m + st * 0.22, m - st * 0.08],
                    )
                }
            };
            return (weave_h - collar_edge * 0.14, met, rough, mul, [0.0; 3]);
        }

        // BESPOKE REDESIGNED TORSO FABRIC / ARMOR per suit!
        match suit {
            SuitKind::HeavyMetal => {
                // Heavy diamond-quilted armored crimson leather gambeson + tiny corner metal studs!
                let du = u * 34.0;
                let dv = v * 34.0;
                let q1 = ((du + dv).rem_euclid(1.0) - 0.5).abs();
                let q2 = ((du - dv).rem_euclid(1.0) - 0.5).abs();
                let q_seam = smoothstep(0.04, 0.15, q1.min(q2));
                // Pillowed diamond cushion puffiness between stitch grooves
                let pillow = (q1 * q2 * 4.0).clamp(0.0, 1.0).sqrt();
                // Tiny metallic rivet studs at diamond cross-intersections
                let corner_d = q1.hypot(q2);
                let stud = 1.0 - smoothstep(0.045, 0.095, corner_d);
                let grain = (fbm2(u * 260.0, v * 260.0) - 0.5) * 0.08;
                let h = 0.26 + 0.44 * q_seam * (0.65 + 0.35 * pillow) + 0.30 * stud + grain;
                let ao = 0.76 + 0.28 * q_seam + 0.06 * pillow;
                let met = 0.06 + 0.82 * stud;
                let rough = 0.56 - 0.32 * stud;
                let mul = [
                    ao * (1.0 - 0.15 * stud) + 0.18 * stud,
                    ao * (1.0 - 0.15 * stud) + 0.20 * stud,
                    ao * (1.0 - 0.15 * stud) + 0.24 * stud,
                ];
                return (h, met, rough, mul, [0.0; 3]);
            }
            SuitKind::LockJaw => {
                // High-tech electric-blue hexagonal ripstop storm-suit + recessed vertical conduit seam panels!
                let hex = hex_border_dist(u * 68.0, v * 68.0);
                let hex_cell = smoothstep(0.08, 0.26, hex);
                // Architectural vertical/angled panel seams across the chest/back
                let panel_d = ((u - 0.765).abs()).min((u - 0.875).abs());
                let panel_groove = 1.0 - smoothstep(0.003, 0.009, panel_d);
                let pipe_glow = (1.0 - smoothstep(0.008, 0.014, panel_d)) * (1.0 - panel_groove);
                let h = 0.36 + 0.30 * hex_cell - 0.24 * panel_groove + 0.10 * pipe_glow;
                let ao = 0.86 + 0.18 * hex_cell - 0.26 * panel_groove;
                let add = [0.0, 0.06 * pipe_glow, 0.10 * pipe_glow];
                return (h, 0.08 + 0.25 * pipe_glow, 0.60 - 0.10 * pipe_glow, [ao; 3], add);
            }
            SuitKind::Vortex => {
                // Emerald aerodynamic chevron-herringbone wind-runner twill + curved contour piping!
                let col = (u * 56.0).floor();
                let flip = if (col as i32) & 1 == 0 { 1.0 } else { -1.0 };
                let herr = ((v * 110.0 + flip * (u * 56.0).fract() * 2.0) * TAU).sin() * 0.5 + 0.5;
                // Sweeping curved wind-seam contour line
                let curve_d = ((v - 0.42 - (u - 0.78) * 0.55).abs()).min((v - 0.58 - (u - 0.78) * 0.35).abs());
                let seam = 1.0 - smoothstep(0.003, 0.009, curve_d);
                let gold_thread = (1.0 - smoothstep(0.009, 0.014, curve_d)) * (1.0 - seam)
                    * smoothstep(0.35, 0.65, (u * 380.0).sin() * 0.5 + 0.5);
                let h = 0.40 + 0.22 * herr - 0.22 * seam + 0.14 * gold_thread;
                let ao = 0.90 + 0.13 * herr - 0.22 * seam;
                let mul = [ao + 0.22 * gold_thread, ao + 0.18 * gold_thread, ao - 0.08 * gold_thread];
                return (h, 0.04 + 0.40 * gold_thread, 0.70 - 0.18 * gold_thread, mul, [0.0; 3]);
            }
            SuitKind::ShockRocket => {
                // Aerospace safety-orange Nomex ripstop micro-grid + recessed thermal-shield panel seams!
                let rx = ((u * 96.0).rem_euclid(1.0) - 0.5).abs();
                let ry = ((v * 96.0).rem_euclid(1.0) - 0.5).abs();
                let ripstop = smoothstep(0.05, 0.14, rx.min(ry));
                let micro = ((u * 288.0).sin() * (v * 288.0).sin()) * 0.04;
                // Crisp horizontal & angled aerospace thermal-panel seams
                let p1 = (v - 0.38).abs();
                let p2 = (v - 0.60).abs();
                let p3 = (u - 0.79).abs();
                let seam_d = p1.min(p2).min(p3);
                let seam = 1.0 - smoothstep(0.0025, 0.0075, seam_d);
                let stitch = (1.0 - smoothstep(0.008, 0.013, seam_d)) * (1.0 - seam)
                    * smoothstep(0.35, 0.65, ((u + v) * 340.0).sin() * 0.5 + 0.5);
                let h = 0.38 + 0.22 * ripstop + micro - 0.24 * seam + 0.12 * stitch;
                let ao = 0.88 + 0.15 * ripstop - 0.25 * seam + 0.08 * stitch;
                return (h, 0.05, 0.66, [ao; 3], [0.0; 3]);
            }
            SuitKind::Throttle => {
                // Vintage-futuristic golden-amber quilted aviator bomber flight-suit + canvas weave + harness straps!
                let rib_phase = (v * 28.0).rem_euclid(1.0);
                let quilt_groove = 1.0 - smoothstep(0.05, 0.14, (rib_phase - 0.5).abs());
                let pillow = (rib_phase * std::f32::consts::PI).sin();
                let canvas = ((u * 260.0).sin() * 0.5 + (v * 260.0).sin() * 0.5) * 0.05;
                // Vertical stitched flight-harness seam track
                let harness_d = (u - 0.785).abs();
                let harness = 1.0 - smoothstep(0.018, 0.026, harness_d);
                let harness_edge = 1.0 - smoothstep(0.015, 0.022, (harness_d - 0.018).abs());
                let h = 0.34 + 0.26 * pillow - 0.18 * quilt_groove + 0.18 * harness + canvas;
                let ao = 0.88 + 0.14 * pillow - 0.18 * quilt_groove - 0.12 * harness_edge;
                let mul = [
                    ao * (1.0 - 0.10 * harness),
                    ao * (1.0 - 0.18 * harness),
                    ao * (1.0 - 0.28 * harness),
                ];
                return (h, 0.04 + 0.06 * harness, 0.66 - 0.12 * harness, mul, [0.0; 3]);
            }
        }
    }

    // Fallback
    (0.5, 0.0, 0.65, [1.0; 3], [0.0; 3])
}

/// Builds a matched pair of **1024×1024** `(redesigned_albedo, pbr_normal_met_rough)` images
/// for one of Rayman's 5 Laser-Washing Powder suit costumes from the user's installed `.gf`.
pub fn build_redesigned_suit_pair(
    suit: SuitKind,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> (Image, Image) {
    let w = HERO_PBR_SIZE as usize;
    let h = HERO_PBR_SIZE as usize;
    let is_superheli = suit == SuitKind::Throttle;
    let sub = 213.0 / 256.0;

    // Pass 1: evaluate upscaled base color, redesigned albedo, procedural heightfield, metallic, roughness
    let mut alb = vec![0u8; w * h * 4];
    let mut height = vec![0.5f32; w * h];
    let mut met_buf = vec![0.0f32; w * h];
    let mut rough_buf = vec![0.5f32; w * h];
    let mut base_luma = vec![0.5f32; w * h];

    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;
            let base = sample_bicubic_rgb(src_rgba, sw, sh, u, v);
            base_luma[idx] = base[0] * 0.299 + base[1] * 0.587 + base[2] * 0.114;

            let (su, sv, inside) = if is_superheli {
                if u < sub && v < sub {
                    (u / sub, v / sub, true)
                } else {
                    (u, v, false)
                }
            } else {
                (u, v, true)
            };

            let (ht, met, rough, mul, add) = if inside {
                eval_suit_pixel(suit, su, sv, base)
            } else {
                // Outer superheli margin fallback (helmet/visor/wings are replaced by Sculta in Modern mode,
                // keep clean brushed metallic fallback for any remaining edge texels).
                let is_visor = u > sub && v > 0.62;
                let brush = (value_noise(u * 320.0, v * 80.0) - 0.5) * 0.08;
                if is_visor {
                    (0.5, 0.85, 0.14, [1.0; 3], [0.0; 3])
                } else {
                    (0.5 + brush, 0.55, 0.28, [1.0 + brush * 0.2; 3], [0.0; 3])
                }
            };

            height[idx] = ht;
            met_buf[idx] = met;
            rough_buf[idx] = rough;

            let o = idx * 4;
            for c in 0..3 {
                let col = (base[c] * mul[c] + add[c]).clamp(0.0, 1.0);
                alb[o + c] = (col * 255.0).round() as u8;
            }
            alb[o + 3] = 255;
        }
    }

    // Pass 2: compute crisp OpenGL tangent-space normals from procedural heightfield
    // RNM-blended with gentle zone-masked luminance relief from the installed base texture!
    let mut pbr = vec![0u8; w * h * 4];
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let ym2 = y.saturating_sub(3);
        let yp2 = (y + 3).min(h - 1);
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let xm2 = x.saturating_sub(3);
            let xp2 = (x + 3).min(w - 1);
            let u = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;

            // Procedural high-res detail normal (`nx = -dh/du`, `ny = -dh/dv`)
            let dhx = (height[y * w + xp] - height[y * w + xm]) * 3.8;
            let dhy = (height[yp * w + x] - height[ym * w + x]) * 3.8;
            let dinv = 1.0 / (dhx * dhx + dhy * dhy + 1.0).sqrt();
            let detail_n = [-dhx * dinv, -dhy * dinv, dinv];

            // Gentle macro luminance relief from installed texture (zero on eyes/pupils, gentle on face)
            let (su, sv, inside) = if is_superheli {
                if u < sub && v < sub { (u / sub, v / sub, true) } else { (u, v, false) }
            } else {
                (u, v, true)
            };
            let sw_luma = if inside {
                super::hero_rayman::rayman_sobel_weight(su, sv) * 0.55
            } else {
                0.35
            };
            let final_n = if sw_luma > 0.001 {
                let gx = (base_luma[y * w + xp2] - base_luma[y * w + xm2]) * (sw_luma * 2.2);
                let gy = (base_luma[yp2 * w + x] - base_luma[ym2 * w + x]) * (sw_luma * 2.2);
                let binv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                rnm_blend([-gx * binv, -gy * binv, binv], detail_n)
            } else {
                detail_n
            };

            let o = idx * 4;
            pbr[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 2] = (met_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 3] = (rough_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    (
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: alb },
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: pbr },
    )
}

/// Builds a bespoke **1024×1024** UV-exact forged metallic crimson-lacquer & mirror-brushed
/// steel-chrome PBR pair for Ubisoft's original `charact/rayhands_forcefist.gf` (covers Rayman's
/// worn 7-bone Heavy Metal gauntlets `slot 34`, thrown Heavy Metal Fist `YAM_Poing slot 0`,
/// and all 20 first-pickup cutscene knuckle/finger pieces `slots 99..=118`).
pub fn build_redesigned_forcefist_hands_pair(
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> (Image, Image) {
    let w = HERO_PBR_SIZE as usize;
    let h = HERO_PBR_SIZE as usize;
    let mut alb = vec![0u8; w * h * 4];
    let mut height = vec![0.5f32; w * h];
    let mut met_buf = vec![0.75f32; w * h];
    let mut rough_buf = vec![0.22f32; w * h];
    let mut base_luma = vec![0.5f32; w * h];
    let mut sobel_gain_buf = vec![2.4f32; w * h];

    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;
            let base = sample_bicubic_rgb(src_rgba, sw, sh, u, v);
            let luma = base[0] * 0.299 + base[1] * 0.587 + base[2] * 0.114;
            base_luma[idx] = luma;

            let (ht, met, rough, sobel_g, mul, add) = if u >= 0.822 {
                // Exact right steel-chrome hardware column of `rayhands_forcefist.gf`:
                if v < 0.415 {
                    // Articulated chrome finger/claw segments + deep recessed black U-seam cutout
                    let seam_mask = 1.0 - smoothstep(0.10, 0.26, luma);
                    let micro = (fbm2(u * 95.0, v * 95.0) - 0.5) * 0.032;
                    let ht = (0.56 + micro) * (1.0 - seam_mask) + 0.08 * seam_mask;
                    let met = 0.96 * (1.0 - seam_mask) + 0.22 * seam_mask;
                    let rough = 0.14 * (1.0 - seam_mask) + 0.72 * seam_mask;
                    let m = 1.04 + micro * 0.35;
                    (ht, met, rough, 2.0, [m * 0.97, m * 1.00, (m * 1.04).min(1.14)], [0.02 * (1.0 - seam_mask); 3])
                } else if v < 0.540 {
                    // 4-Faceted Machined Chrome Pyramid Knuckle Stud (`[0.86..0.97, 0.42..0.53]`)
                    let dx = (u - 0.916) / 0.056;
                    let dy = (v - 0.474) / 0.056;
                    let pyr = (1.0 - dx.abs().max(dy.abs())).clamp(0.0, 1.0);
                    let micro = (fbm2(u * 140.0, v * 140.0) - 0.5) * 0.02;
                    let rim_dark = 1.0 - smoothstep(0.05, 0.18, pyr);
                    let ht = 0.22 + 0.68 * pyr + micro;
                    let met = 0.97 * (1.0 - 0.55 * rim_dark);
                    let rough = 0.12 + 0.35 * rim_dark;
                    (ht, met, rough, 0.9, [1.04, 1.06, 1.09], [0.02 * pyr; 3])
                } else if v < 0.700 {
                    // Polished Convex Steel Dome / Spike Tip Cap (`center = (0.916, 0.618)`)
                    let dx = (u - 0.916) / 0.068;
                    let dy = (v - 0.618) / 0.068;
                    let r2 = dx * dx + dy * dy;
                    let dome = (1.0 - r2).max(0.0).sqrt();
                    let micro = (fbm2(u * 110.0, v * 110.0) - 0.5) * 0.02;
                    (0.32 + 0.52 * dome + micro, 0.96, 0.13 + 0.14 * (1.0 - dome), 1.0, [1.03, 1.05, 1.08], [0.015; 3])
                } else if v < 0.860 {
                    // Crimson Armored Wrist Socket + Deep Matte Recessed Black Bore
                    let is_hole = 1.0 - smoothstep(0.08, 0.22, luma);
                    let hammer = (fbm2(u * 68.0, v * 68.0) - 0.5) * 0.04;
                    let ht = (0.56 + hammer) * (1.0 - is_hole) + 0.06 * is_hole;
                    let met = 0.76 * (1.0 - is_hole) + 0.10 * is_hole;
                    let rough = 0.21 * (1.0 - is_hole) + 0.86 * is_hole;
                    (ht, met, rough, 2.2, [1.03, 0.96, 0.96], [0.0; 3])
                } else {
                    // Conical Brushed-Chrome Battle Spikes (sleek mirror-forged steel sheen)
                    let micro = (fbm2(u * 100.0, v * 100.0) - 0.5) * 0.028;
                    let m = 1.05 + micro * 0.35;
                    (0.56 + micro, 0.97, 0.13 + micro.abs() * 0.25, 1.6, [m * 0.97, m * 1.00, m * 1.05], [0.022; 3])
                }
            } else if v >= 0.828 {
                // Bottom Beveled Metallic Crimson Wrist Cuff (clean machined top lip bevel,
                // preserving Ubisoft's original lower scrollwork without stamping fake dots!)
                let lip_bevel = smoothstep(0.828, 0.848, v) * (1.0 - smoothstep(0.848, 0.882, v));
                let hammer = (fbm2(u * 64.0, v * 64.0) - 0.5) * 0.036;
                let swirl_hi = smoothstep(0.22, 0.46, luma);
                let ht = 0.48 + 0.20 * lip_bevel + 0.12 * swirl_hi + hammer;
                let met = (0.76 + 0.14 * lip_bevel + 0.08 * swirl_hi).min(0.95);
                let rough = (0.21 - 0.05 * lip_bevel - 0.03 * swirl_hi).clamp(0.14, 0.34);
                let m = 1.02 + 0.09 * lip_bevel + 0.07 * swirl_hi;
                (ht, met, rough, 2.2, [m * 1.04, m * 0.95, m * 0.95], [0.015 * lip_bevel, 0.0, 0.0])
            } else {
                // Main Forged Candy-Crimson Embossed Armor Shell:
                // Smooth isotropic forged-metal micro-grain + crisp embossed scrollwork relief + candy metallic lacquer!
                let hammer = (fbm2(u * 58.0, v * 58.0) - 0.5) * 0.042;
                let ridge = smoothstep(0.24, 0.48, luma);
                let groove = 1.0 - smoothstep(0.08, 0.22, luma);
                let ht = 0.50 + hammer + 0.14 * ridge - 0.12 * groove;
                let met = (0.75 + 0.13 * ridge - 0.16 * groove).clamp(0.48, 0.92);
                let rough = (0.20 - 0.04 * ridge + 0.14 * groove + hammer.abs() * 0.15).clamp(0.14, 0.46);
                let m = 1.04 + 0.10 * ridge - 0.10 * groove + hammer * 0.18;
                (ht, met, rough, 2.3, [m * 1.04, m * 0.95, m * 0.94], [0.018 * ridge, 0.004 * ridge, 0.0])
            };

            height[idx] = ht;
            met_buf[idx] = met;
            rough_buf[idx] = rough;
            sobel_gain_buf[idx] = sobel_g;
            let o = idx * 4;
            for c in 0..3 {
                alb[o + c] = ((base[c] * mul[c] + add[c]).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            alb[o + 3] = 255;
        }
    }

    let mut pbr = vec![0u8; w * h * 4];
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let ym2 = y.saturating_sub(3);
        let yp2 = (y + 3).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let xm2 = x.saturating_sub(3);
            let xp2 = (x + 3).min(w - 1);
            let idx = y * w + x;

            let dhx = (height[y * w + xp] - height[y * w + xm]) * 2.2;
            let dhy = (height[yp * w + x] - height[ym * w + x]) * 2.2;
            let dinv = 1.0 / (dhx * dhx + dhy * dhy + 1.0).sqrt();
            let detail_n = [-dhx * dinv, -dhy * dinv, dinv];

            let sg = sobel_gain_buf[idx];
            let gx = (base_luma[y * w + xp2] - base_luma[y * w + xm2]) * sg;
            let gy = (base_luma[yp2 * w + x] - base_luma[ym2 * w + x]) * sg;
            let binv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let final_n = rnm_blend([-gx * binv, -gy * binv, binv], detail_n);

            let o = idx * 4;
            pbr[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 2] = (met_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 3] = (rough_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    (
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: alb },
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: pbr },
    )
}

/// Builds a bespoke **1024×1024** UV-exact PBR + emissive cyclone medallion pair for Ubisoft's
/// original `charact/rayhands_tornado.gf` (covers Rayman's worn 7-bone Vortex gauntlets `slot 36`,
/// thrown Vortex Tornado Fist `YAM_Poing slot 2`, and cutscene pieces `slots 130..=132`).
///
/// Exact UV material zoning verified directly from `rayhands_tornado.gf`:
/// - Top strip (`u < 0.825, v < 0.375`): Supple satin-pebbled crimson racing leather gloves
/// - Middle & bottom-right (`v in [0.375..0.825]` or `u >= 0.448, v >= 0.825`):
///   - Glossy metallic-enamel emerald cyclone carapace with aero brushed grain & lime bevels
///   - Iconic Vortex red/yellow spiral medallion (`(0.242, 0.625)`): embossed candy-crimson
///     swirl bands + subtly self-emissive golden cyclone energy core!
///   - Recessed black socket cutouts: deep matte cavity shadows
/// - Bottom-left (`u < 0.275, v >= 0.825`): Gloss ceramic-enamel black-and-white checkered
///   racing turbine collar with engraved tile seam relief
/// - Bottom-center trim (`u in [0.265..0.448], v >= 0.915`): Brushed mirror-chrome trim bar & eyelet
pub fn build_redesigned_tornado_hands_pair(
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> (Image, Image) {
    let w = HERO_PBR_SIZE as usize;
    let h = HERO_PBR_SIZE as usize;
    let mut alb = vec![0u8; w * h * 4];
    let mut height = vec![0.5f32; w * h];
    let mut met_buf = vec![0.40f32; w * h];
    let mut rough_buf = vec![0.26f32; w * h];
    let mut base_luma = vec![0.5f32; w * h];
    let mut sobel_gain_buf = vec![2.4f32; w * h];

    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;
            let base = sample_bicubic_rgb(src_rgba, sw, sh, u, v);
            let [r, g, b] = base;
            let luma = r * 0.299 + g * 0.587 + b * 0.114;
            base_luma[idx] = luma;

            let (ht, met, rough, sobel_g, mul, add) = if u < 0.828 && v < 0.376 {
                // Supple satin-pebbled crimson racing leather gloves (`slot 36` & thrown fist fingers)
                let pebble = (fbm2(u * 210.0, v * 210.0) - 0.5) * 0.12;
                let fine = (value_noise(u * 420.0, v * 420.0) - 0.5) * 0.05;
                let knuckle_hi = smoothstep(0.24, 0.52, luma);
                let ht = 0.50 + pebble + fine + 0.08 * knuckle_hi;
                let met = 0.04;
                let rough = (0.42 - 0.06 * knuckle_hi + pebble.abs() * 0.22).clamp(0.30, 0.54);
                let m = 1.02 + pebble * 0.20 + 0.04 * knuckle_hi;
                (ht, met, rough, 2.2, [m * 1.03, m * 0.96, m * 0.96], [0.0; 3])
            } else if u < 0.272 && v >= 0.825 {
                // Gloss ceramic-enamel black-and-white checkered racing turbine collar!
                let is_white = smoothstep(0.32, 0.62, luma);
                let brush = (value_noise(u * 240.0, v * 80.0) - 0.5) * 0.04;
                let ht = 0.48 + 0.14 * is_white + brush;
                let met = 0.36 * (1.0 - is_white) + 0.24 * is_white;
                let rough = 0.22 * (1.0 - is_white) + 0.16 * is_white;
                let m = 1.04 * is_white + 0.92 * (1.0 - is_white);
                (ht, met, rough, 3.4, [m, m, (m * 1.02).min(1.08)], [0.015 * is_white; 3])
            } else if (0.268..0.448).contains(&u) && v >= 0.915 {
                // Machined brushed-chrome trim bar & circular rivet eyelet!
                let brush = (value_noise(u * 320.0, v * 65.0) - 0.5) * 0.06;
                let is_dark = 1.0 - smoothstep(0.14, 0.34, luma);
                let ht = (0.60 + brush) * (1.0 - is_dark) + 0.14 * is_dark;
                let met = 0.95 * (1.0 - 0.60 * is_dark);
                let rough = 0.15 + 0.45 * is_dark;
                (ht, met, rough, 2.8, [1.03, 1.05, 1.08], [0.02 * (1.0 - is_dark); 3])
            } else if v >= 0.376 {
                // Emerald Metallic-Enamel Cyclone Carapace + Iconic Vortex Swirl Medallion + Cutout Ports!
                let dark_port = 1.0 - smoothstep(0.05, 0.14, luma);
                let med_d = (u - 0.242).hypot(v - 0.625);
                let in_med = med_d < 0.138 && (r - g * 0.82 > 0.06 || (r > 0.58 && g > 0.48 && b < 0.36));

                if dark_port > 0.65 && !in_med {
                    // Matte recessed finger/thumb port shadow cavities
                    (0.06, 0.10, 0.86, 2.0, [0.75; 3], [0.0; 3])
                } else if in_med {
                    // Iconic Red & Golden-Yellow Vortex Cyclone Medallion!
                    let is_gold = smoothstep(0.45, 0.72, g) * smoothstep(0.55, 0.78, r) * (1.0 - smoothstep(0.25, 0.48, b));
                    let med_bevel = (1.0 - smoothstep(0.095, 0.138, med_d)) * 0.24;
                    let ht = 0.62 + med_bevel + 0.14 * is_gold;
                    if is_gold > 0.55 {
                        // Subtle warm golden self-emissive glow (`t1.a < 0.045` tag -> `t1.b` = glow intensity!)
                        // Produces tasteful warm cyclone sheen (`~0.42` emissive mask -> `+0.40x` albedo)
                        (ht, 0.42, 0.022, 2.6, [1.06, 1.04, 0.92], [0.04, 0.03, 0.0])
                    } else {
                        // Glossy candy-crimson metallic swirl rings
                        (ht, 0.68, 0.17, 3.0, [1.06, 0.96, 0.98], [0.02, 0.0, 0.0])
                    }
                } else {
                    // Metallic pearlescent emerald aerodynamic carapace with brushed aero grain & bright rim bevels!
                    let aero = (value_noise(u * 260.0 + v * 70.0, v * 55.0) - 0.5) * 0.05;
                    let flake = (fbm2(u * 130.0, v * 130.0) - 0.5) * 0.06;
                    let edge_hi = smoothstep(0.44, 0.70, g - r * 0.35);
                    let ht = 0.50 + aero + flake + 0.18 * edge_hi;
                    let met = (0.56 + 0.16 * edge_hi).min(0.84);
                    let rough = (0.21 - 0.04 * edge_hi + flake.abs() * 0.18).clamp(0.14, 0.34);
                    let m = 1.03 + 0.09 * edge_hi + aero * 0.28;
                    (ht, met, rough, 3.2, [m * 0.94, m * 1.05, m * 0.96], [0.0, 0.015 * edge_hi, 0.005 * edge_hi])
                }
            } else {
                // Unused upper-right black padding
                (0.50, 0.10, 0.70, 1.0, [1.0; 3], [0.0; 3])
            };

            height[idx] = ht;
            met_buf[idx] = met;
            rough_buf[idx] = rough;
            sobel_gain_buf[idx] = sobel_g;
            let o = idx * 4;
            for c in 0..3 {
                alb[o + c] = ((base[c] * mul[c] + add[c]).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            alb[o + 3] = 255;
        }
    }

    let mut pbr = vec![0u8; w * h * 4];
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let ym2 = y.saturating_sub(3);
        let yp2 = (y + 3).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let xm2 = x.saturating_sub(3);
            let xp2 = (x + 3).min(w - 1);
            let idx = y * w + x;

            let dhx = (height[y * w + xp] - height[y * w + xm]) * 3.5;
            let dhy = (height[yp * w + x] - height[ym * w + x]) * 3.5;
            let dinv = 1.0 / (dhx * dhx + dhy * dhy + 1.0).sqrt();
            let detail_n = [-dhx * dinv, -dhy * dinv, dinv];

            let sg = sobel_gain_buf[idx];
            let gx = (base_luma[y * w + xp2] - base_luma[y * w + xm2]) * sg;
            let gy = (base_luma[yp2 * w + x] - base_luma[ym2 * w + x]) * sg;
            let binv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let final_n = rnm_blend([-gx * binv, -gy * binv, binv], detail_n);

            let o = idx * 4;
            pbr[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 2] = (met_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 3] = (rough_buf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    (
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: alb },
        Image { width: HERO_PBR_SIZE, height: HERO_PBR_SIZE, rgba: pbr },
    )
}

fn suit_pair_cache() -> &'static Mutex<HashMap<(String, usize), (Arc<TextureData>, Arc<TextureData>)>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, usize), (Arc<TextureData>, Arc<TextureData>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns a globally cached 1024×1024 `(albedo_texdata, pbr_texdata)` pair for any of the
/// 5 redesigned Laser-Washing Powder suit costumes, Heavy Metal gauntlets/fist, or Vortex gauntlets/fist.
pub fn cached_redesigned_suit_pair(
    tex_path: &str,
    src_bytes: &[u8],
    sw: usize,
    sh: usize,
) -> Option<(TextureData, TextureData)> {
    let suit = SuitKind::from_texture_path(tex_path);
    let is_forcefist_hands = tex_path == "charact/rayhands_forcefist.gf";
    let is_tornado_hands = tex_path == "charact/rayhands_tornado.gf";
    if suit.is_none() && !is_forcefist_hands && !is_tornado_hands {
        return None;
    }
    let key = (tex_path.to_owned(), src_bytes.len());
    if let Some((a, p)) = suit_pair_cache().lock().ok().and_then(|g| g.get(&key).cloned()) {
        return Some(((*a).clone(), (*p).clone()));
    }
    let (alb_img, pbr_img) = if let Some(sk) = suit {
        build_redesigned_suit_pair(sk, src_bytes, sw, sh)
    } else if is_forcefist_hands {
        build_redesigned_forcefist_hands_pair(src_bytes, sw, sh)
    } else {
        build_redesigned_tornado_hands_pair(src_bytes, sw, sh)
    };
    let alb_td = TextureData::from_images(vec![alb_img])?;
    let pbr_td = TextureData::from_images(vec![pbr_img])?;
    if let Ok(mut g) = suit_pair_cache().lock() {
        g.insert(key, (Arc::new(alb_td.clone()), Arc::new(pbr_td.clone())));
    }
    Some((alb_td, pbr_td))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_suits_generate_distinct_1024_pbr_pairs_with_clean_eyes() {
        // Synthetic 64×64 test texture with peach face, suit colors & bright yellow O
        let sw = 64usize;
        let sh = 64usize;
        let mut src = vec![0u8; sw * sh * 4];
        for y in 0..sh {
            let v = (y as f32 + 0.5) / sh as f32;
            for x in 0..sw {
                let u = (x as f32 + 0.5) / sw as f32;
                let o = (y * sw + x) * 4;
                let col = if u < 0.48 && v < 0.37 {
                    [235, 185, 130, 255]
                } else if u >= 0.61 && v < 0.74 {
                    if (u - 0.99).hypot(v - 0.46) < 0.10 {
                        [245, 220, 40, 255]
                    } else if v < 0.25 {
                        [40, 90, 210, 255]
                    } else {
                        [190, 35, 35, 255]
                    }
                } else {
                    [200, 200, 200, 255]
                };
                src[o..o + 4].copy_from_slice(&col);
            }
        }

        for suit in [
            SuitKind::HeavyMetal,
            SuitKind::LockJaw,
            SuitKind::Vortex,
            SuitKind::ShockRocket,
            SuitKind::Throttle,
        ] {
            let (alb, pbr) = build_redesigned_suit_pair(suit, &src, sw, sh);
            assert_eq!((alb.width, alb.height), (HERO_PBR_SIZE, HERO_PBR_SIZE));
            assert_eq!((pbr.width, pbr.height), (HERO_PBR_SIZE, HERO_PBR_SIZE));

            // Eyeballs & pupils must remain strictly flat glossy corneas (`nx ≈ 128, ny ≈ 128, rough ≈ 0.07`).
            let scale = if suit == SuitKind::Throttle { 213.0 / 256.0 } else { 1.0 };
            let ex = ((0.12 * scale) * HERO_PBR_SIZE as f32) as usize;
            let ey = ((0.62 * scale) * HERO_PBR_SIZE as f32) as usize;
            let eo = (ey * HERO_PBR_SIZE as usize + ex) * 4;
            assert!((pbr.rgba[eo] as i32 - 128).abs() <= 2, "{suit:?} eyeball normal X must stay flat");
            assert!((pbr.rgba[eo + 1] as i32 - 128).abs() <= 2, "{suit:?} eyeball normal Y must stay flat");
            assert!(pbr.rgba[eo + 3] <= 24, "{suit:?} eyeball must stay glossy, got {}", pbr.rgba[eo + 3]);

            // Metallic drawstring grommet must have metallic >= 200.
            let gx = ((0.9290 + 0.013) * scale * HERO_PBR_SIZE as f32) as usize;
            let gy = (0.2766 * scale * HERO_PBR_SIZE as f32) as usize;
            let go = (gy * HERO_PBR_SIZE as usize + gx) * 4;
            assert!(pbr.rgba[go + 2] >= 200, "{suit:?} grommet ring must be metallic, got {}", pbr.rgba[go + 2]);
        }

        // Heavy Metal & Vortex gauntlets textures also build cleanly at 1024×1024 with distinct PBR zones.
        let (ga, gp) = build_redesigned_forcefist_hands_pair(&src, sw, sh);
        assert_eq!((ga.width, ga.height), (HERO_PBR_SIZE, HERO_PBR_SIZE));
        let sp_o = (200 * HERO_PBR_SIZE as usize + 940) * 4;
        assert!(gp.rgba[sp_o + 2] >= 220, "Forcefist chrome spike strip must be metallic");

        let (va, vp) = build_redesigned_tornado_hands_pair(&src, sw, sh);
        assert_eq!((va.width, va.height), (HERO_PBR_SIZE, HERO_PBR_SIZE));
        let ch_o = (970 * HERO_PBR_SIZE as usize + 350) * 4;
        assert!(vp.rgba[ch_o + 2] >= 210, "Vortex chrome trim bar must be metallic");
    }
}
