//! High-fidelity multi-part Sculta + 1024×1024 baked PBR powerup gear upgrades for
//! **Throttle Copter** and **LockJaw** (matching `rocket.rs`'s lean-geometry +
//! baked-normal-detail AAA standard while preserving Classic 2003 `F1` mode and 100%
//! of Rayman's original CPA skeletal animations!). Heavy Metal Fist and Vortex retain
//! Ubisoft's original 3D models with bespoke 1024×1024 PBR + clearcoat/emissive shaders
//! in `suit_costumes.rs`.
//!
//! Coverage:
//! - **Throttle Copter (Yellow Can):**
//!   - `slot 37` (`charact/raybody_superheli.gf`): Replaces the low-poly 2003 helmet/visor/wings
//!     on `bone 11` with a 5-part Sculta Aviator Flight Helmet (`crown_shell`, `ear_pod_r`,
//!     `ear_pod_l`, `visor_bezel`) + **real translucent blue-teal curved optical glass visor**
//!     (`ModernLook::Glass` -> `Blend::Crystal`) so Rayman's real eyes & pupils shine cleanly
//!     through the tinted visor!
//!   - `slot 48` (`charact/ray_heli_rotor.gf`): Full 9-bone Sculta Helicopter Turbo-Rotor
//!     (flanged base, telescopic hydraulic chrome mast, swashplate/golden turbine hub, and
//!     6-segment folding cambered airfoil blades with wingtips).
//!   - `slots 126..=129`: Modular 4-piece Throttle first-pickup cutscene helmet (`anim 130`),
//!     including the translucent tinted glass visor (`slot 128`) dropping over Rayman's eyes!
//! - **LockJaw (Blue Can):**
//!   - `YAM_Poing slot 3` & cutscene `slots 124/125`: 3-bone articulated heavy-iron Bear-Trap
//!     Claw rigged against exact `Anim 181` frame-0 skin matrices (with forged-iron fangs,
//!     riveted gunmetal hinge hub, chain shackle & glowing cyan electrostatic plasma core).
//!   - `slot 35`: Keeps Rayman's smooth 2× Loop-subdivided green fingers/gloves (`bones 1..=6`)
//!     and mounts high-res Sculta riveted steel LockJaw Gauntlet Clamps on `bone 3` & `bone 4`!
//!   - `slots 119..=121`: Matching high-res LockJaw cutscene clamp & jaw pieces (`anim 131`).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::character::Characters;
use r3_data::level::geometry::{Mesh, Wrap};
use r3_data::level::memory::Ptr;

use super::characters::{MeshPart, RefinedCharacterMesh, ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::TextureData;
use crate::modern::{GlassLook, ModernLook, PbrCharacterLook};

const THROTTLE_HELMET_OBJ: &str = include_str!("../../assets/throttle_helmet.obj");
const THROTTLE_ROTOR_OBJ: &str = include_str!("../../assets/throttle_rotor.obj");
const LOCKJAW_CLAW_OBJ: &str = include_str!("../../assets/lockjaw_claw.obj");
const LOCKJAW_WORN_OBJ: &str = include_str!("../../assets/lockjaw_worn.obj");

const ATLAS_SIZE: u32 = 1024;
const VISOR_TEX_SIZE: u32 = 256;

const THROTTLE_ALB_PATH: &str = "procedural/powerup_throttle_alb.gf";
const THROTTLE_PBR_PATH: &str = "procedural/powerup_throttle_pbr.gf";
const THROTTLE_VISOR_PATH: &str = "procedural/powerup_throttle_visor.gf";
const LOCKJAW_ALB_PATH: &str = "procedural/powerup_lockjaw_alb.gf";
const LOCKJAW_PBR_PATH: &str = "procedural/powerup_lockjaw_pbr.gf";

// =============================================================================
// Shared Sculta OBJ Parser
// =============================================================================

struct ObjPart {
    name: String,
    tris: Vec<[(usize, usize); 3]>,
}

struct ParsedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    parts: Vec<ObjPart>,
}

fn parse_sculta_obj(src: &str) -> ParsedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(2048);
    let mut parts: Vec<ObjPart> = Vec::new();
    let mut current: Option<usize> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(ObjPart { name: rest.trim().to_owned(), tris: Vec::new() });
            current = Some(parts.len() - 1);
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = current else { continue };
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    fv.push((vi - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }
    ParsedObj { positions, normals, parts }
}

fn parsed_throttle_helmet() -> &'static ParsedObj {
    static C: OnceLock<ParsedObj> = OnceLock::new();
    C.get_or_init(|| parse_sculta_obj(THROTTLE_HELMET_OBJ))
}
fn parsed_throttle_rotor() -> &'static ParsedObj {
    static C: OnceLock<ParsedObj> = OnceLock::new();
    C.get_or_init(|| parse_sculta_obj(THROTTLE_ROTOR_OBJ))
}
fn parsed_lockjaw_claw() -> &'static ParsedObj {
    static C: OnceLock<ParsedObj> = OnceLock::new();
    C.get_or_init(|| parse_sculta_obj(LOCKJAW_CLAW_OBJ))
}
fn parsed_lockjaw_worn() -> &'static ParsedObj {
    static C: OnceLock<ParsedObj> = OnceLock::new();
    C.get_or_init(|| parse_sculta_obj(LOCKJAW_WORN_OBJ))
}

// =============================================================================
// Procedural Noise & Baked PBR Atlas Helpers
// =============================================================================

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
fn vnoise(x: f32, y: f32) -> f32 {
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
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy
}

#[inline]
fn fbm(x: f32, y: f32) -> f32 {
    vnoise(x, y) * 0.62 + vnoise(x * 2.13 + 9.4, y * 2.13 + 5.7) * 0.28 + vnoise(x * 4.31 + 21.0, y * 4.31 + 14.3) * 0.10
}

struct BakedAtlas {
    albedo: TextureData,
    pbr: TextureData,
}

/// Evaluates a procedural `1024×1024` PBR atlas from a pixel shader returning
/// `(rgb, emissive, height, metallic, roughness)` and converts `height` into crisp
/// OpenGL tangent-space normals (`RG`) packed with `(B=metallic, A=roughness)`.
fn bake_procedural_atlas(
    size: u32,
    normal_gain: f32,
    eval: impl Fn(f32, f32) -> ([f32; 3], f32, f32, f32, f32),
) -> BakedAtlas {
    let w = size as usize;
    let h = size as usize;
    let mut alb = vec![0u8; w * h * 4];
    let mut hbuf = vec![0.5f32; w * h];
    let mut mbuf = vec![0.0f32; w * h];
    let mut rbuf = vec![0.5f32; w * h];

    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;
            let (rgb, em, ht, met, rough) = eval(u, v);
            hbuf[idx] = ht;
            mbuf[idx] = met;
            rbuf[idx] = rough;
            let o = idx * 4;
            alb[o] = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 3] = (em.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    let mut pbr = vec![0u8; w * h * 4];
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let idx = y * w + x;
            let gx = (hbuf[y * w + xp] - hbuf[y * w + xm]) * normal_gain;
            let gy = (hbuf[yp * w + x] - hbuf[ym * w + x]) * normal_gain;
            let inv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let o = idx * 4;
            pbr[o] = ((-gx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 1] = ((-gy * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 2] = (mbuf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr[o + 3] = (rbuf[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    let albedo = TextureData::from_images(vec![Image { width: size, height: size, rgba: alb }]).expect("baked albedo");
    let pbr_td = TextureData::from_images(vec![Image { width: size, height: size, rgba: pbr }]).expect("baked pbr");
    BakedAtlas { albedo, pbr: pbr_td }
}

fn register_pbr_atlas_material(
    alb_path: &str,
    pbr_path: &str,
    atlas: &BakedAtlas,
    emissive_boost: f32,
    normal_strength: f32,
    scene: &mut LevelSceneData,
) -> usize {
    let alb_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == alb_path) {
        pos
    } else {
        let s = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: alb_path.into(),
            source: None,
            data: atlas.albedo.clone(),
            transparent: false,
            light: false,
        });
        s
    };
    let pbr_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == pbr_path) {
        pos
    } else {
        let s = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: pbr_path.into(),
            source: None,
            data: atlas.pbr.clone(),
            transparent: false,
            light: false,
        });
        s
    };

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 2 && m.layers[0].texture == alb_slot && m.layers[1].texture == pbr_slot
    }) {
        return existing;
    }

    let clamp = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: alb_slot, wrap: clamp, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: pbr_slot, wrap: clamp, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost,
            normal_strength,
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

// =============================================================================
// 1. THROTTLE COPTER (Aviator Helmet + Translucent Tinted Visor + 9-Bone Rotor)
// =============================================================================

/// 1024×1024 4-quadrant baked Throttle Copter PBR Atlas:
/// - Q0 (`u < 0.5, v < 0.5`): Royal-purple metallic-enamel aviator helmet shell + aircraft seams, rivets & gold dorsal stripe
/// - Q1 (`u >= 0.5, v < 0.5`): Polar ear-pod dome (royal purple outer rim + bolts -> brushed chrome bezel -> glowing golden-amber acoustic dome!)
/// - Q2 (`u < 0.5, v >= 0.5`): Machined brushed gunmetal visor bezel & lathed chrome rotor mast + cyan forehead sensor glint
/// - Q3 (`u >= 0.5, v >= 0.5`): Golden-amber helicopter airfoil blades + stainless leading edge + royal purple tip stripes & flush rivets
fn throttle_atlas() -> &'static BakedAtlas {
    static ATLAS: OnceLock<BakedAtlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        bake_procedural_atlas(ATLAS_SIZE, 4.2, |u, v| {
            if u < 0.5 && v < 0.5 {
                // Q0: Royal-purple brushed metallic aviator helmet shell
                let lu = u * 2.0;
                let lv = v * 2.0;
                let brush = (vnoise(lu * 180.0, lv * 42.0) - 0.5) * 0.05;
                let micro = (fbm(lu * 70.0, lv * 70.0) - 0.5) * 0.05;
                // Aircraft panel seam lines + flush rivet rows along seams
                let seam_u = ((lu - 0.5).abs() - 0.16).abs().min((lu - 0.5).abs() - 0.34).abs();
                let seam_v = (lv - 0.36).abs().min((lv - 0.72).abs());
                let seam = 1.0 - smoothstep(0.004, 0.011, seam_u.min(seam_v));
                let riv_t = ((lv * 18.0).rem_euclid(1.0) - 0.5).abs();
                let riv_d = (((lu - 0.5).abs() - 0.19).abs() * 18.0).hypot(riv_t);
                let rivet = (1.0 - smoothstep(0.14, 0.28, riv_d)) * 0.25;
                // Golden aviator aero-racing stripes flanking dorsal crown (`|lu - 0.5| in [0.06..0.12]`)
                let stripe = smoothstep(0.055, 0.064, (lu - 0.5).abs()) * (1.0 - smoothstep(0.116, 0.125, (lu - 0.5).abs()))
                    * smoothstep(0.18, 0.25, lv) * (1.0 - smoothstep(0.82, 0.90, lv));
                let purp = [0.32 + brush * 0.4, 0.15 + brush * 0.3, 0.54 + brush * 0.5];
                let gold = [0.95, 0.68, 0.14];
                let mut col = [
                    purp[0] * (1.0 - stripe) + gold[0] * stripe,
                    purp[1] * (1.0 - stripe) + gold[1] * stripe,
                    purp[2] * (1.0 - stripe) + gold[2] * stripe,
                ];
                let ao = (1.0 - 0.36 * seam) + 0.12 * rivet;
                for c in &mut col { *c = (*c * ao).clamp(0.0, 1.0); }
                let ht = 0.52 + brush + micro - 0.32 * seam + 0.28 * rivet + 0.05 * stripe;
                let met = (0.46 + 0.16 * stripe + 0.42 * rivet).min(0.92);
                let rough = (0.27 - 0.06 * rivet + 0.18 * seam).clamp(0.14, 0.65);
                (col, 0.0, ht, met, rough)
            } else if u >= 0.5 && v < 0.5 {
                // Q1: Polar Ear-Pod Acoustic Dome (`center = (0.75, 0.25)`, radius `0.23`)
                let dx = (u - 0.75) / 0.235;
                let dy = (v - 0.25) / 0.235;
                let r = dx.hypot(dy);
                let ang = dy.atan2(dx);
                let brush = (vnoise(ang * 24.0, r * 120.0) - 0.5) * 0.05;
                if r < 0.66 {
                    // Luminous glowing golden-amber turbine acoustic orb core with etched rings!
                    let ring1 = 1.0 - smoothstep(0.015, 0.035, (r - 0.46).abs());
                    let ring2 = 1.0 - smoothstep(0.015, 0.035, (r - 0.26).abs());
                    let groove = ring1.max(ring2);
                    let warm = 1.0 - r * 0.35;
                    let col = [
                        (0.98 * warm + 0.10) * (1.0 - 0.22 * groove),
                        (0.68 * warm + 0.04) * (1.0 - 0.26 * groove),
                        (0.12 * warm) * (1.0 - 0.30 * groove),
                    ];
                    let em = (0.28 * (1.0 - r * 0.85)).max(0.04);
                    let ht = 0.62 + (1.0 - r * r).max(0.0).sqrt() * 0.15 - 0.26 * groove + brush;
                    (col, em, ht, 0.32, 0.18 + 0.18 * groove)
                } else if r < 0.80 {
                    // Polished brushed-chrome retaining bezel ring
                    let bev = ((r - 0.66) / 0.14 * PI).sin();
                    let col = [0.76 + brush, 0.81 + brush, 0.88 + brush];
                    (col, 0.0, 0.56 + 0.28 * bev + brush, 0.94, 0.17)
                } else {
                    // Royal-purple anodized outer acoustic housing (clean satin brushed metal)
                    let purp = [0.31 + brush * 0.4, 0.15 + brush * 0.3, 0.52 + brush * 0.5];
                    (purp, 0.0, 0.48 + brush, 0.50, 0.27)
                }
            } else if u < 0.5 && v >= 0.5 {
                // Q2: Brushed gunmetal visor brow bezel (`lu < 0.5`) & lathed chrome mast (`lu >= 0.5`)
                let lu = u * 2.0;
                let lv = (v - 0.5) * 2.0;
                if lu < 0.55 {
                    // Dark brushed aerospace gunmetal visor bezel + forehead cyan status indicator!
                    let brush = (vnoise(lu * 240.0, lv * 36.0) - 0.5) * 0.06;
                    let led_d = ((lu - 0.275) * 8.0).hypot((lv - 0.50) * 14.0);
                    let led = 1.0 - smoothstep(0.28, 0.46, led_d);
                    let seam = 1.0 - smoothstep(0.015, 0.032, (lv - 0.22).abs().min((lv - 0.78).abs()));
                    let col = [
                        (0.26 + brush) * (1.0 - led) + 0.18 * led,
                        (0.30 + brush) * (1.0 - led) + 0.95 * led,
                        (0.38 + brush) * (1.0 - led) + 0.92 * led,
                    ];
                    let ao = 1.0 - 0.30 * seam;
                    ([col[0] * ao, col[1] * ao, col[2] * ao], led * 0.65, 0.52 + brush - 0.22 * seam + 0.14 * led, 0.88 * (1.0 - led), 0.22)
                } else {
                    // Precision vertical-lathed stainless chrome hydraulic rotor mast
                    let lathe = (vnoise(lu * 32.0, lv * 380.0) - 0.5) * 0.08;
                    let ring = 1.0 - smoothstep(0.012, 0.028, (lv - 0.34).abs().min((lv - 0.66).abs()));
                    let v0 = (0.76 + lathe) * (1.0 - 0.28 * ring);
                    ([v0, v0 * 1.02, (v0 * 1.06).min(1.0)], 0.0, 0.54 + lathe - 0.25 * ring, 0.94, 0.17)
                }
            } else {
                // Q3: Golden-amber aviation helicopter airfoil blades (`lu = chord 0..1`, `lv = span 0..1`)
                let lu = (u - 0.5) * 2.0; // 0 = leading edge (-Y), 1 = trailing edge (+Y)
                let lv = (v - 0.5) * 2.0; // 0 = root, 1 = wingtip
                let brush = (vnoise(lu * 45.0, lv * 260.0) - 0.5) * 0.05;
                // Brushed stainless-steel anti-erosion leading edge strip (`lu < 0.22`)
                let lead = 1.0 - smoothstep(0.19, 0.23, lu);
                // Royal-purple aerodynamic warning stripe near wingtip (`lv in [0.76..0.90]`)
                let tip_stripe = smoothstep(0.75, 0.77, lv) * (1.0 - smoothstep(0.89, 0.91, lv)) * (1.0 - lead);
                // Structural spar seam & flush rivets along blade
                let spar = 1.0 - smoothstep(0.008, 0.018, (lu - 0.23).abs().min((lu - 0.68).abs()));
                let rib = 1.0 - smoothstep(0.007, 0.015, ((lv * 6.0).rem_euclid(1.0) - 0.5).abs());
                let gold = [0.96, 0.70, 0.13];
                let purp = [0.34, 0.16, 0.56];
                let steel = [0.78, 0.83, 0.90];
                let mut col = [
                    gold[0] * (1.0 - tip_stripe) + purp[0] * tip_stripe,
                    gold[1] * (1.0 - tip_stripe) + purp[1] * tip_stripe,
                    gold[2] * (1.0 - tip_stripe) + purp[2] * tip_stripe,
                ];
                for c in 0..3 {
                    col[c] = (col[c] * (1.0 - lead) + steel[c] * lead) * (1.0 - 0.22 * spar - 0.12 * rib) + brush * 0.3;
                }
                let ht = 0.54 + brush - 0.26 * spar - 0.16 * rib + 0.06 * lead;
                let met = (0.36 + 0.56 * lead).min(0.94);
                let rough = (0.26 - 0.08 * lead + 0.14 * spar).clamp(0.16, 0.55);
                (col, 0.0, ht, met, rough)
            }
        })
    })
}

/// Registers the real **translucent blue-teal curved optical polycarbonate visor** material
/// (`ModernLook::Glass` -> `Blend::Crystal` pass) so Rayman's actual eyes & glossy pupils
/// remain clearly visible right behind the curved tinted visor!
fn register_throttle_visor_material(scene: &mut LevelSceneData) -> usize {
    let tex_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == THROTTLE_VISOR_PATH) {
        pos
    } else {
        static VISOR_TD: OnceLock<TextureData> = OnceLock::new();
        let td = VISOR_TD.get_or_init(|| {
            let s = VISOR_TEX_SIZE as usize;
            let mut rgba = vec![0u8; s * s * 4];
            for y in 0..s {
                let v = (y as f32 + 0.5) / s as f32;
                for x in 0..s {
                    let u = (x as f32 + 0.5) / s as f32;
                    // Rich translucent blue-cyan / aqua-emerald flight visor tint:
                    // slightly deeper along the top brow & cheek rims for physical edge depth,
                    // crisp crystal-clear cyan-blue in the central eye window so Rayman's eyes pop!
                    let edge = ((u - 0.5).abs() * 2.0).max((v - 0.5).abs() * 2.0);
                    let rim = smoothstep(0.68, 1.0, edge);
                    let r = (18.0 * (1.0 - 0.35 * rim)) as u8;
                    let g = (172.0 * (1.0 - 0.24 * rim)) as u8;
                    let b = (182.0 * (1.0 - 0.18 * rim)) as u8;
                    let o = (y * s + x) * 4;
                    rgba[o] = r;
                    rgba[o + 1] = g;
                    rgba[o + 2] = b;
                    rgba[o + 3] = 255;
                }
            }
            TextureData::from_images(vec![Image { width: VISOR_TEX_SIZE, height: VISOR_TEX_SIZE, rgba }]).expect("visor tex")
        });
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: THROTTLE_VISOR_PATH.into(),
            source: None,
            data: td.clone(),
            transparent: false,
            light: false,
        });
        slot
    };

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 1 && m.layers[0].texture == tex_slot && m.glass().is_some()
    }) {
        return existing;
    }

    let clamp = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap: clamp, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::Glass(GlassLook {
            ior: 1.12,
            transparency: 0.92,
            bump: 0.015,
            specular: 1.40,
            scale: 1.0,
            imperfections: 0.0,
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn register_throttle_opaque_material(scene: &mut LevelSceneData) -> usize {
    register_pbr_atlas_material(THROTTLE_ALB_PATH, THROTTLE_PBR_PATH, throttle_atlas(), 2.2, 1.15, scene)
}

/// Classifies a triangle of `throttle_helmet.obj` into a clean atlas sub-region so
/// no triangle ever interpolates UVs across an atlas quadrant seam!
fn throttle_helmet_region(part: &str, c: Vec3) -> u8 {
    match part {
        "ear_pod_r" | "ear_pod_l" => {
            let ax = c.x.abs();
            if ax > 0.338 {
                0 // Outer glowing golden acoustic dome
            } else if ax > 0.308 {
                1 // Brushed chrome retaining bezel ring
            } else {
                2 // Anodized royal-purple cylindrical housing barrel
            }
        }
        _ => 0,
    }
}

/// Computes analytical UV for one vertex of `throttle_helmet.obj` inside its triangle's region.
fn throttle_helmet_uv(part: &str, region: u8, p: Vec3) -> [f32; 2] {
    match part {
        "crown_shell" => {
            // Q0: [0.01..0.49, 0.01..0.49] — top/rear dome spherical projection
            let u = ((p.x / 0.30) * 0.5 + 0.5).clamp(0.02, 0.98);
            let v = (((p.y + 0.14) / 0.60)).clamp(0.02, 0.98);
            [u * 0.48 + 0.01, v * 0.48 + 0.01]
        }
        "ear_pod_r" | "ear_pod_l" => {
            let dy = p.y - 0.068;
            let dz = p.z - 0.895;
            let r_yz = dy.hypot(dz);
            let ang = dz.atan2(dy);
            match region {
                0 => {
                    // Protruding golden acoustic dome -> Q1 inner orb (`r <= 0.62`)
                    let sc = (r_yz / 0.175).clamp(0.0, 0.62);
                    [0.75 + ang.cos() * sc * 0.230, 0.25 + ang.sin() * sc * 0.230]
                }
                1 => {
                    // Brushed chrome retaining bezel ring -> Q1 chrome band (`r in [0.68..0.78]`)
                    let t = ((0.338 - p.x.abs()) / 0.030).clamp(0.0, 1.0);
                    let sc = 0.68 + t * 0.10;
                    [0.75 + ang.cos() * sc * 0.230, 0.25 + ang.sin() * sc * 0.230]
                }
                _ => {
                    // Cylindrical anodized royal-purple barrel -> Q1 outer satin purple (`r in [0.83..0.96]`)
                    let t = ((0.308 - p.x.abs()) / 0.12).clamp(0.0, 1.0);
                    let sc = 0.83 + t * 0.13;
                    [0.75 + ang.cos() * sc * 0.230, 0.25 + ang.sin() * sc * 0.230]
                }
            }
        }
        "visor_bezel" => {
            // Q2 left half (`u in [0.02..0.26], v in [0.52..0.98]`) — center latch maps to cyan LED!
            let lu = ((p.x / 0.30) * 0.5 + 0.5).clamp(0.04, 0.96);
            let lv = (((p.z - 1.00) / 0.18)).clamp(0.04, 0.96);
            [0.01 + lu * 0.26, 0.51 + lv * 0.48]
        }
        "visor_glass" => {
            let u = ((p.x / 0.27) * 0.5 + 0.5).clamp(0.02, 0.98);
            let v = (((p.z - 0.86) / 0.28)).clamp(0.02, 0.98);
            [u, v]
        }
        _ => [0.25, 0.25],
    }
}

/// Appends the 5-part Sculta Throttle Copter Aviator Helmet (4 opaque PBR parts + 1 real
/// translucent blue-teal curved glass visor!) rigidly onto `bone 11` (Rayman's head) of
/// `slot 37`'s `RefinedCharacterMesh`!
pub(super) fn append_throttle_helmet_to_refined(rf: &mut RefinedCharacterMesh, scene: &mut LevelSceneData) {
    let parsed = parsed_throttle_helmet();
    let opaque_mat = register_throttle_opaque_material(scene);
    let visor_mat = register_throttle_visor_material(scene);

    let mut opaque_corners: Vec<(u16, [f32; 2], [f32; 2])> = Vec::with_capacity(4096);
    let mut visor_corners: Vec<(u16, [f32; 2], [f32; 2])> = Vec::with_capacity(600);
    let visor_center = Vec3::new(0.0, 0.072, 0.960);

    for part in &parsed.parts {
        let is_visor = part.name == "visor_glass";
        let mut vmap: HashMap<(u8, usize, usize), u16> = HashMap::with_capacity(part.tris.len());
        for &tri in &part.tris {
            let c = (parsed.positions[tri[0].0] + parsed.positions[tri[1].0] + parsed.positions[tri[2].0]) * (1.0 / 3.0);
            // For `visor_glass`, emit ONLY the smooth convex outer front surface so the
            // refractive glass shader samples `scene_bg` (Rayman's real eyes!) cleanly once!
            if is_visor {
                let n = (parsed.normals[tri[0].1] + parsed.normals[tri[1].1] + parsed.normals[tri[2].1]).normalize_or(Vec3::NEG_Y);
                let out_dir = (c - visor_center).normalize_or(Vec3::NEG_Y);
                if n.dot(out_dir) < 0.20 {
                    continue;
                }
            }
            let reg = throttle_helmet_region(&part.name, c);
            for k in 0..3 {
                let (vi, ni) = tri[k];
                let p = parsed.positions[vi];
                let uv = throttle_helmet_uv(&part.name, reg, p);
                let out_v = *vmap.entry((reg, vi, ni)).or_insert_with(|| {
                    let idx = rf.inner.vertices.len() as u16;
                    rf.inner.vertices.push(p);
                    rf.inner.normals.push(parsed.normals[ni]);
                    rf.inner.vertex_detail.push(1.0);
                    rf.inner.weights.push(vec![(11, 1.0)]);
                    rf.inner.weld_of.push(idx);
                    idx
                });
                if is_visor {
                    visor_corners.push((out_v, uv, uv));
                } else {
                    opaque_corners.push((out_v, uv, uv));
                }
            }
        }
    }
    rf.inner.weld_count = rf.inner.vertices.len();

    if !opaque_corners.is_empty() {
        rf.parts.push(MeshPart {
            material: opaque_mat,
            modern_material: None,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: opaque_corners,
            smoothable: false,
            is_liquid_glass: false,
            is_rune_shield: false,
        });
    }
    if !visor_corners.is_empty() {
        rf.parts.push(MeshPart {
            material: visor_mat,
            modern_material: None,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: visor_corners,
            smoothable: false,
            is_liquid_glass: false,
            is_rune_shield: false,
        });
    }
}

/// Builds the 9-bone Sculta Throttle Copter Helicopter Rotor (`slot 48`, `charact/ray_heli_rotor.gf`).
pub(super) fn try_build_throttle_rotor_rework(
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 9 {
        return None;
    }
    let parsed = parsed_throttle_rotor();
    let material = register_throttle_opaque_material(scene);

    let mut vertices = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(2048);
    let mut weights = Vec::with_capacity(2048);
    let mut corners = Vec::with_capacity(4096);

    for part in &parsed.parts {
        let bone: u8 = match part.name.as_str() {
            "b0_base" => 0,
            "b1_mast" => 1,
            "b2_hub" => 2,
            "b3_blade_r2" => 3,
            "b4_blade_r1" => 4,
            "b5_blade_r0" => 5,
            "b6_blade_l2" => 6,
            "b7_blade_l1" => 7,
            "b8_blade_l0" => 8,
            _ => continue,
        };
        let mut vmap: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(part.tris.len());
        for &tri in &part.tris {
            let c = (parsed.positions[tri[0].0] + parsed.positions[tri[1].0] + parsed.positions[tri[2].0]) * (1.0 / 3.0);
            let reg: u8 = if bone == 2 && c.z > 0.715 { 1 } else { 0 };
            for k in 0..3 {
                let (vi, ni) = tri[k];
                let p = parsed.positions[vi];
                let uv = match bone {
                    0 => {
                        // Royal-purple & chrome rotor mount base flange -> Q0
                        let u = ((p.x / 0.18) * 0.5 + 0.5).clamp(0.04, 0.96);
                        let v = ((p.y / 0.18) * 0.5 + 0.5).clamp(0.04, 0.96);
                        [u * 0.44 + 0.02, v * 0.44 + 0.02]
                    }
                    1 => {
                        // Precision vertical-lathed chrome hydraulic mast -> Q2 right half
                        let u = 0.30 + ((p.x.atan2(p.y) / TAU + 0.5).clamp(0.0, 1.0)) * 0.18;
                        let v = 0.52 + (((p.z - 0.05) / 0.34).clamp(0.0, 1.0)) * 0.46;
                        [u, v]
                    }
                    2 => {
                        // Golden turbine spinner hub dome vs brushed chrome mast collar -> Q1 / Q2
                        if reg == 1 {
                            let r = (p.x.hypot(p.y) / 0.22).clamp(0.0, 0.62);
                            let a = p.y.atan2(p.x);
                            [0.75 + a.cos() * r * 0.23, 0.25 + a.sin() * r * 0.23]
                        } else {
                            let u = 0.30 + ((p.x.atan2(p.y) / TAU + 0.5).clamp(0.0, 1.0)) * 0.18;
                            let v = 0.52 + (((p.z - 0.38) / 0.34).clamp(0.0, 1.0)) * 0.46;
                            [u, v]
                        }
                    }
                    _ => {
                        // Folding golden-amber & purple aviation airfoil rotor blades -> Q3
                        let chord_t = ((p.y + 0.12) / 0.24).clamp(0.0, 1.0);
                        let span_t = ((p.x.abs() - 0.15) / 1.03).clamp(0.0, 1.0);
                        [0.51 + chord_t * 0.48, 0.51 + span_t * 0.48]
                    }
                };
                let out_idx = *vmap.entry((reg, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(p);
                    normals.push(parsed.normals[ni]);
                    weights.push(vec![(bone, 1.0)]);
                    idx
                });
                corners.push((out_idx, uv));
            }
        }
    }

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

/// Builds the 4-piece Throttle Copter first-pickup transformation cutscene helmet (`slots 126..=129`,
/// `bones.is_empty()`, `anim 130`), including the translucent tinted glass visor (`slot 128`)!
pub(super) fn try_build_throttle_cutscene_rework(
    mesh_ptr: Ptr,
    bones: &[Mat4],
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let mut matched_slot: Option<u16> = None;
    for ch in &characters.characters {
        for &sl in &[126u16, 127, 128, 129] {
            if ch.objects.get(sl as usize).and_then(|o| *o).is_some_and(|e| e.mesh == mesh_ptr) {
                matched_slot = Some(sl);
                break;
            }
        }
        if matched_slot.is_some() {
            break;
        }
    }
    let slot = matched_slot?;
    let parsed = parsed_throttle_helmet();

    // Map each cutscene slot from our `slot 37` assembled helmet space cleanly into the
    // exact local hinge-pivot coordinates verified in our `anim 130` audit!
    let (wanted_parts, shift): (&[&str], Vec3) = match slot {
        126 => (&["ear_pod_r"], Vec3::new(-0.275, -0.068, -1.095)),
        127 => (&["ear_pod_l"], Vec3::new( 0.275, -0.068, -1.095)),
        128 => (&["visor_bezel", "visor_glass"], Vec3::new(0.0, -0.095, -1.115)),
        129 => (&["crown_shell"], Vec3::new(0.0, -0.155, -0.800)),
        _ => return None,
    };

    let opaque_mat = register_throttle_opaque_material(scene);
    let visor_mat = if slot == 128 { Some(register_throttle_visor_material(scene)) } else { None };
    let visor_center = Vec3::new(0.0, 0.072, 0.960);

    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut parts_out = Vec::new();

    for &pname in wanted_parts {
        let Some(part) = parsed.parts.iter().find(|p| p.name == pname) else { continue };
        let is_visor = pname == "visor_glass";
        let mut corners = Vec::with_capacity(part.tris.len() * 3);
        let mut vmap: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(part.tris.len());
        for &tri in &part.tris {
            let c = (parsed.positions[tri[0].0] + parsed.positions[tri[1].0] + parsed.positions[tri[2].0]) * (1.0 / 3.0);
            if is_visor {
                let n = (parsed.normals[tri[0].1] + parsed.normals[tri[1].1] + parsed.normals[tri[2].1]).normalize_or(Vec3::NEG_Y);
                if n.dot((c - visor_center).normalize_or(Vec3::NEG_Y)) < 0.20 {
                    continue;
                }
            }
            let reg = throttle_helmet_region(pname, c);
            for k in 0..3 {
                let (vi, ni) = tri[k];
                let p_asm = parsed.positions[vi];
                let uv = throttle_helmet_uv(pname, reg, p_asm);
                let out_idx = *vmap.entry((reg, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(p_asm + shift);
                    normals.push(parsed.normals[ni]);
                    idx
                });
                corners.push((out_idx, uv));
            }
        }
        if !corners.is_empty() {
            parts_out.push(ReworkedCharPart {
                material: if is_visor { visor_mat.unwrap() } else { opaque_mat },
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.0; 4],
                unlit_additive: false,
                corners,
                is_liquid_glass: false,
            });
        }
    }

    (!parts_out.is_empty()).then_some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts: parts_out,
    })
}

// =============================================================================
// 2. LOCKJAW (3-Bone Articulated Claw + Worn Gauntlet Clamps + Cutscene Pieces)
// =============================================================================

/// 1024×1024 baked LockJaw Weathered Forged-Iron + Electrostatic Cyan Core Atlas:
/// - Left half (`u < 0.5, v < 0.68`): Weathered dark blue-gunmetal riveted armor plates with hammer marks & scratches
/// - Right half (`u >= 0.5, v < 0.68`): Brushed forged chrome-steel jaw blades & honed razor fang edges
/// - Bottom band (`v >= 0.68`): Blazing electrostatic cyan plasma coil vents inside dark copper/steel louvers
fn lockjaw_atlas() -> &'static BakedAtlas {
    static ATLAS: OnceLock<BakedAtlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        bake_procedural_atlas(ATLAS_SIZE, 4.4, |u, v| {
            if v >= 0.68 {
                // Electrostatic cyan plasma coil core!
                let lu = u;
                let lv = (v - 0.68) / 0.32;
                let louver = ((lv * 6.0).rem_euclid(1.0) - 0.5).abs();
                let bar = 1.0 - smoothstep(0.14, 0.24, louver);
                let frame = 1.0 - smoothstep(0.06, 0.14, lu.min(1.0 - lu).min(lv).min(1.0 - lv));
                let cage = bar.max(frame);
                let pulse = 0.85 + 0.15 * (lu * 38.0).sin();
                let cyan = [0.16 * pulse, 0.90 * pulse, 1.0 * pulse];
                let metal = [0.22, 0.26, 0.34];
                let col = [
                    cyan[0] * (1.0 - cage) + metal[0] * cage,
                    cyan[1] * (1.0 - cage) + metal[1] * cage,
                    cyan[2] * (1.0 - cage) + metal[2] * cage,
                ];
                let em = (1.0 - cage) * 0.92;
                let ht = 0.26 + 0.58 * cage;
                (col, em, ht, 0.86 * cage, 0.24)
            } else if u < 0.5 {
                // Weathered forged blue-gunmetal riveted armor housing
                let lu = u * 2.0;
                let lv = v / 0.68;
                let hammer = (fbm(lu * 24.0, lv * 24.0) - 0.5) * 0.14;
                let scratch = (vnoise(lu * 190.0 + lv * 70.0, lv * 25.0) - 0.5) * 0.08;
                // Recessed armor seam & 4 corner domed forge rivets!
                let border = lu.min(1.0 - lu).min(lv).min(1.0 - lv);
                let seam = 1.0 - smoothstep(0.015, 0.042, border);
                let rx = ((lu - 0.12).abs()).min((lu - 0.88).abs());
                let ry = ((lv - 0.14).abs()).min((lv - 0.86).abs());
                let rivet = 1.0 - smoothstep(0.032, 0.056, rx.hypot(ry));
                let grime = (fbm(lu * 10.0 + 3.0, lv * 10.0) * 0.35 + seam * 0.55).clamp(0.0, 0.7);
                let base = [0.28 + hammer * 0.35 + scratch * 0.4, 0.35 + hammer * 0.35 + scratch * 0.4, 0.46 + hammer * 0.4 + scratch * 0.4];
                let col = [
                    (base[0] * (1.0 - grime * 0.45) + 0.32 * rivet).clamp(0.0, 1.0),
                    (base[1] * (1.0 - grime * 0.45) + 0.34 * rivet).clamp(0.0, 1.0),
                    (base[2] * (1.0 - grime * 0.42) + 0.38 * rivet).clamp(0.0, 1.0),
                ];
                let ht = 0.48 + hammer + scratch - 0.32 * seam + 0.36 * rivet;
                let met = (0.84 - grime * 0.28 + 0.12 * rivet).clamp(0.35, 0.95);
                let rough = (0.28 + grime * 0.36 - 0.08 * rivet).clamp(0.16, 0.72);
                (col, 0.0, ht, met, rough)
            } else {
                // Weathered forged steel bear-trap jaws (`lv < 0.62`) -> razor-honed chrome fangs (`lv >= 0.62`)!
                let lu = (u - 0.5) * 2.0;
                let lv = v / 0.68; // 0 = weathered dark-iron jaw arch, 1 = honed razor tooth tip!
                let brush = (vnoise(lu * 64.0, lv * 220.0) - 0.5) * 0.07;
                let hammer = (fbm(lu * 26.0, lv * 26.0) - 0.5) * 0.14 * (1.0 - lv * 0.65);
                let scratch = (vnoise(lu * 160.0 + lv * 90.0, lv * 32.0) - 0.5) * 0.06;
                let hone = smoothstep(0.58, 0.90, lv);
                let seam = (1.0 - smoothstep(0.015, 0.036, (lu - 0.12).abs().min((lu - 0.88).abs()))) * (1.0 - hone);
                let riv_d = ((lu - 0.22).abs().min((lu - 0.78).abs())).hypot(((lv * 3.0).rem_euclid(1.0) - 0.5).abs() / 3.0);
                let rivet = (1.0 - smoothstep(0.024, 0.044, riv_d)) * (1.0 - hone) * 0.34;
                let dark_iron = [0.36 + hammer * 0.3 + scratch * 0.3, 0.42 + hammer * 0.3 + scratch * 0.3, 0.50 + hammer * 0.35 + scratch * 0.3];
                let razor_steel = [0.76 + brush * 0.5, 0.81 + brush * 0.5, 0.88 + brush * 0.5];
                let ao = 1.0 - 0.36 * seam;
                let col = [
                    ((dark_iron[0] * (1.0 - hone) + razor_steel[0] * hone) * ao + 0.24 * rivet).clamp(0.12, 0.96),
                    ((dark_iron[1] * (1.0 - hone) + razor_steel[1] * hone) * ao + 0.26 * rivet).clamp(0.14, 0.97),
                    ((dark_iron[2] * (1.0 - hone) + razor_steel[2] * hone) * ao + 0.30 * rivet).clamp(0.18, 1.00),
                ];
                let ht = 0.48 + brush + hammer + scratch - 0.30 * seam + rivet;
                let met = (0.86 + 0.10 * hone).min(0.96);
                let rough = (0.31 - 0.16 * hone + 0.18 * seam).clamp(0.13, 0.58);
                (col, 0.0, ht, met, rough)
            }
        })
    })
}

fn register_lockjaw_material(scene: &mut LevelSceneData) -> usize {
    register_pbr_atlas_material(LOCKJAW_ALB_PATH, LOCKJAW_PBR_PATH, lockjaw_atlas(), 3.8, 1.20, scene)
}

fn find_lockjaw_anim181_skin_f0(mesh_ptr: Ptr, bones: &[Mat4], characters: &Characters) -> Option<[Mat4; 3]> {
    if bones.len() != 3 {
        return None;
    }
    for ch in &characters.characters {
        let Some((obj_slot, entry)) = ch
            .objects
            .iter()
            .enumerate()
            .find_map(|(i, o)| o.filter(|e| e.mesh == mesh_ptr).map(|e| (i as u16, e)))
        else {
            continue;
        };
        let Some(bank) = characters.banks.get(ch.bank) else { continue };
        // Prefer `Anim 181` (open flying LockJaw claw) on `YAM_Poing`
        if let Ok(pose) = bank.pose(181, 0.0) {
            if let Some((ci, _)) = pose.channels.iter().enumerate().find(|(_, c)| c.object == Some(obj_slot)) {
                let cw: Vec<Mat4> = pose.channels.iter().map(|c| Mat4::from_cols_array_2d(&c.world)).collect();
                let obj = cw[ci] * Mat4::from_scale(Vec3::from(entry.scale));
                let mut skin = [obj; 3];
                let mut linked = 0usize;
                for &(mc, b, link) in &pose.bone_links {
                    if mc == ci && b < 3 {
                        if let Some(&m) = cw.get(link) {
                            skin[b] = m * bones[b];
                            linked += 1;
                        }
                    }
                }
                if linked >= 2 {
                    return Some(skin);
                }
            }
        }
    }
    None
}

/// Builds the 3-bone articulated Sculta LockJaw Bear-Trap Claw for BOTH `YAM_Poing slot 3`
/// AND cutscene `slots 124/125` (`charact/rayhands_grappin.gf`, `bones.len() == 3`)!
pub(super) fn try_build_lockjaw_claw_rework(
    mesh_ptr: Ptr,
    mesh: &Mesh,
    bones: &[Mat4],
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 3 {
        return None;
    }
    // Check whether this is `YAM_Poing slot 3` (full size) or `YLT_RaymanModel slots 124/125` (0.78× scaled copy).
    let skin_f0 = if let Some(s) = find_lockjaw_anim181_skin_f0(mesh_ptr, bones, characters) {
        s
    } else {
        // Cutscene `slots 124/125`: derive skin_f0 from `YAM_Poing`'s Anim 181 scaled by exact AABB ratio!
        let mut poing_skin = None;
        let mut poing_h = 1.648f32;
        for ch in &characters.characters {
            if let Some(e) = ch.objects.get(3).and_then(|o| *o) {
                if let Some(pm) = characters.meshes.get(&e.mesh) {
                    if let Some(def) = &pm.deform {
                        if def.bones.len() == 3 {
                            let pb: Vec<Mat4> = def.bones.iter().map(|b| Mat4::from_cols_array_2d(b)).collect();
                            if let Some(sk) = find_lockjaw_anim181_skin_f0(e.mesh, &pb, characters) {
                                let (mut lo_z, mut hi_z) = (f32::INFINITY, f32::NEG_INFINITY);
                                for v in &pm.vertices { lo_z = lo_z.min(v[2]); hi_z = hi_z.max(v[2]); }
                                poing_h = (hi_z - lo_z).max(0.5);
                                poing_skin = Some(sk);
                                break;
                            }
                        }
                    }
                }
            }
        }
        let base_sk = poing_skin?;
        let (mut lo_z, mut hi_z) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &mesh.vertices { lo_z = lo_z.min(v[2]); hi_z = hi_z.max(v[2]); }
        let ratio = ((hi_z - lo_z) / poing_h).clamp(0.5, 1.5);
        let inv_ratio = Mat4::from_scale(Vec3::splat(1.0 / ratio));
        std::array::from_fn(|b| base_sk[b] * inv_ratio)
    };

    let parsed = parsed_lockjaw_claw();
    let material = register_lockjaw_material(scene);
    let inv_pos: [Mat4; 3] = std::array::from_fn(|b| skin_f0[b].inverse());
    let inv_nrm: [Mat3; 3] = std::array::from_fn(|b| Mat3::from_mat4(inv_pos[b]).inverse().transpose());

    let mut vertices = Vec::with_capacity(2400);
    let mut normals = Vec::with_capacity(2400);
    let mut weights = Vec::with_capacity(2400);
    let mut corners = Vec::with_capacity(7200);
    let mut vmap: HashMap<(u8, u8, usize, usize), u32> = HashMap::with_capacity(2400);

    for part in &parsed.parts {
        let bone: u8 = match part.name.as_str() {
            "b0_hub" => 0,
            "b1_lowjaw" => 1,
            "b2_upjaw" => 2,
            _ => continue,
        };
        let ip = inv_pos[bone as usize];
        let inr = inv_nrm[bone as usize];
        for &tri in &part.tris {
            let c = (parsed.positions[tri[0].0] + parsed.positions[tri[1].0] + parsed.positions[tri[2].0]) * (1.0 / 3.0);
            let fnrm = (parsed.normals[tri[0].1] + parsed.normals[tri[1].1] + parsed.normals[tri[2].1]).normalize_or(Vec3::Z);
            // Classify triangle region & dominant triplanar axis so ZERO vertical faces stretch or cross UV bands!
            let reg: u8 = match bone {
                0 => {
                    if c.y < -0.305 && c.x.hypot(c.z + 0.13) < 0.082 { 1 } else { 0 }
                }
                1 => {
                    // Lower jaw: sharpened tooth spikes (`c.z > -0.45 && c.y < -0.38`) vs forged steel arch
                    if c.z > -0.455 && c.y < -0.34 { 1 } else { 0 }
                }
                _ => {
                    // Upper jaw: hanging front/side razor fangs (`c.z < 0.36 && c.y < -0.46`) vs forged steel arch
                    if c.z < 0.365 && c.y < -0.44 { 1 } else { 0 }
                }
            };
            let ax_key: u8 = if fnrm.x.abs() >= fnrm.y.abs() && fnrm.x.abs() >= fnrm.z.abs() {
                0
            } else if fnrm.y.abs() >= fnrm.z.abs() {
                1
            } else {
                2
            };
            let split_key = (reg << 2) | ax_key;

            for k in 0..3 {
                let (vi, ni) = tri[k];
                let p = parsed.positions[vi];
                let uv = match bone {
                    0 => {
                        if reg == 1 {
                            let lu = ((p.x / 0.08) * 0.5 + 0.5).clamp(0.08, 0.92);
                            let lv = (((p.z + 0.13) / 0.08) * 0.5 + 0.5).clamp(0.08, 0.92);
                            [lu, 0.70 + lv * 0.28]
                        } else {
                            let (lu, lv) = match ax_key {
                                0 => (((p.y + 0.34) / 0.48), ((p.z + 0.35) / 0.52)),
                                1 => (((p.x / 0.24) * 0.5 + 0.5), ((p.z + 0.35) / 0.52)),
                                _ => (((p.x / 0.24) * 0.5 + 0.5), ((p.y + 0.34) / 0.48)),
                            };
                            [lu.clamp(0.04, 0.96) * 0.48 + 0.01, lv.clamp(0.04, 0.96) * 0.65 + 0.01]
                        }
                    }
                    1 => {
                        if reg == 1 {
                            // Honed silver lower fangs (`lv in [0.68..0.97]`)
                            let lu = ((p.x / 0.22) * 0.5 + 0.5).clamp(0.06, 0.94);
                            let lv = (0.68 + ((p.z + 0.48) / 0.24).clamp(0.0, 1.0) * 0.28).clamp(0.66, 0.97);
                            [0.51 + lu * 0.48, 0.01 + lv * 0.65]
                        } else {
                            // Weathered forged steel lower jaw frame (`lv in [0.04..0.54]`) with triplanar UVs!
                            let (lu, lv) = match ax_key {
                                0 => (((p.y + 0.88) / 0.78), ((p.z + 0.64) / 0.52)),
                                1 => (((p.x / 0.26) * 0.5 + 0.5), ((p.z + 0.64) / 0.52)),
                                _ => (((p.x / 0.26) * 0.5 + 0.5), ((p.y + 0.88) / 0.78)),
                            };
                            [0.51 + lu.clamp(0.04, 0.96) * 0.48, 0.01 + (lv.clamp(0.04, 0.96) * 0.52) * 0.65]
                        }
                    }
                    _ => {
                        if reg == 1 {
                            // Honed gleaming upper fang blades (`lv in [0.68..0.97]`)
                            let lu = ((p.x / 0.32) * 0.5 + 0.5).clamp(0.06, 0.94);
                            let lv = (0.68 + ((0.40 - p.z) / 0.36).clamp(0.0, 1.0) * 0.28).clamp(0.66, 0.97);
                            [0.51 + lu * 0.48, 0.01 + lv * 0.65]
                        } else {
                            // Weathered forged steel upper jaw arch (`lv in [0.04..0.54]`) with triplanar UVs!
                            let (lu, lv) = match ax_key {
                                0 => (((p.y + 0.92) / 1.02), ((p.z - 0.06) / 0.72)),
                                1 => (((p.x / 0.34) * 0.5 + 0.5), ((p.z - 0.06) / 0.72)),
                                _ => (((p.x / 0.34) * 0.5 + 0.5), ((p.y + 0.92) / 1.02)),
                            };
                            [0.51 + lu.clamp(0.04, 0.96) * 0.48, 0.01 + (lv.clamp(0.04, 0.96) * 0.52) * 0.65]
                        }
                    }
                };
                let out_idx = *vmap.entry((bone, split_key, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(ip.transform_point3(p));
                    normals.push((inr * parsed.normals[ni]).normalize_or(Vec3::Z));
                    weights.push(vec![(bone, 1.0)]);
                    idx
                });
                corners.push((out_idx, uv));
            }
        }
    }

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

/// Appends our sleek, form-fitting multi-part Sculta Worn LockJaw Claw-Clamps rigidly onto
/// `bone 3` (right palm) and mirrored onto `bone 4` (left palm) of `slot 35`'s `RefinedCharacterMesh`!
pub(super) fn append_lockjaw_worn_to_refined(rf: &mut RefinedCharacterMesh, scene: &mut LevelSceneData) {
    let parsed = parsed_lockjaw_worn();
    let material = register_lockjaw_material(scene);
    let mut corners: Vec<(u16, [f32; 2], [f32; 2])> = Vec::with_capacity(5400);

    for &(bone, mirror) in &[(3u8, false), (4u8, true)] {
        for part in &parsed.parts {
            let is_core = part.name == "lj_core";
            let is_fang = part.name.starts_with("lj_fang_");
            let is_hinge = part.name.starts_with("lj_hinge_");
            let mut vmap: HashMap<(u8, usize, usize), u16> = HashMap::with_capacity(part.tris.len());
            let order: [usize; 3] = if mirror { [0, 2, 1] } else { [0, 1, 2] };
            for &tri in &part.tris {
                let fnrm0 = (parsed.normals[tri[0].1] + parsed.normals[tri[1].1] + parsed.normals[tri[2].1]).normalize_or(Vec3::X);
                let ax_key: u8 = if fnrm0.x.abs() >= fnrm0.y.abs() && fnrm0.x.abs() >= fnrm0.z.abs() {
                    0
                } else if fnrm0.y.abs() >= fnrm0.z.abs() {
                    1
                } else {
                    2
                };
                for k in order {
                    let (vi, ni) = tri[k];
                    let p0 = parsed.positions[vi];
                    let n0 = parsed.normals[ni];
                    let p = if mirror { Vec3::new(-p0.x, p0.y, p0.z) } else { p0 };
                    let n = if mirror { Vec3::new(-n0.x, n0.y, n0.z) } else { n0 };

                    let uv = if is_core {
                        let lu = ((p0.y - 0.062) / 0.112).clamp(0.06, 0.94);
                        let lv = ((p0.z + 0.184) / 0.032).clamp(0.06, 0.94);
                        [lu, 0.70 + lv * 0.28]
                    } else if is_fang {
                        let lu = ((p0.y + 0.02) / 0.28).clamp(0.06, 0.94);
                        let lv = (0.68 + ((-p0.z - 0.282) / 0.070).clamp(0.0, 1.0) * 0.28).clamp(0.66, 0.97);
                        [0.51 + lu * 0.48, 0.01 + lv * 0.65]
                    } else if is_hinge {
                        let lu = ((p0.x - 0.60) / 0.09).clamp(0.06, 0.94);
                        let lv = (0.20 + ((p0.z + 0.21) / 0.08).clamp(0.0, 1.0) * 0.36).clamp(0.18, 0.56);
                        [0.51 + lu * 0.48, 0.01 + lv * 0.65]
                    } else {
                        // Triplanar UV mapping on contoured forged-gunmetal saddle (zero wall stretching!)
                        let (lu, lv) = match ax_key {
                            0 => (((p0.y + 0.10) / 0.44), ((p0.z + 0.32) / 0.29)),
                            1 => (((p0.x - 0.50) / 0.24), ((p0.z + 0.32) / 0.29)),
                            _ => (((p0.x - 0.50) / 0.24), ((p0.y + 0.10) / 0.44)),
                        };
                        [lu.clamp(0.04, 0.96) * 0.48 + 0.01, lv.clamp(0.04, 0.96) * 0.65 + 0.01]
                    };

                    let out_v = *vmap.entry((ax_key, vi, ni)).or_insert_with(|| {
                        let idx = rf.inner.vertices.len() as u16;
                        rf.inner.vertices.push(p);
                        rf.inner.normals.push(n);
                        rf.inner.vertex_detail.push(1.0);
                        rf.inner.weights.push(vec![(bone, 1.0)]);
                        rf.inner.weld_of.push(idx);
                        idx
                    });
                    corners.push((out_v, uv, uv));
                }
            }
        }
    }
    rf.inner.weld_count = rf.inner.vertices.len();

    if !corners.is_empty() {
        rf.parts.push(MeshPart {
            material,
            modern_material: None,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            smoothable: false,
            is_liquid_glass: false,
            is_rune_shield: false,
        });
    }
}

/// Builds high-res LockJaw first-pickup cutscene housing & jaws (`slots 119, 120, 121`, `anim 131`).
pub(super) fn try_build_lockjaw_cutscene_rework(
    mesh_ptr: Ptr,
    mesh: &Mesh,
    bones: &[Mat4],
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let mut matched: Option<u16> = None;
    for ch in &characters.characters {
        for &sl in &[119u16, 120, 121] {
            if ch.objects.get(sl as usize).and_then(|o| *o).is_some_and(|e| e.mesh == mesh_ptr) {
                matched = Some(sl);
                break;
            }
        }
        if matched.is_some() { break; }
    }
    let slot = matched?;
    let (mut t_lo, mut t_hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for v in &mesh.vertices {
        let p = Vec3::from(*v);
        t_lo = t_lo.min(p);
        t_hi = t_hi.max(p);
    }
    let t_center = (t_lo + t_hi) * 0.5;
    let t_size = (t_hi - t_lo).max(Vec3::splat(0.02));
    let material = register_lockjaw_material(scene);

    let (parsed, part_name, pre_rot) = match slot {
        119 => (parsed_lockjaw_worn(), "lj_saddle", Mat3::from_rotation_y(-PI * 0.5)),
        120 => (parsed_lockjaw_claw(), "b1_lowjaw", Mat3::from_rotation_z(-PI * 0.5)),
        121 => (parsed_lockjaw_claw(), "b1_lowjaw", Mat3::from_rotation_z(PI * 0.5)),
        _ => return None,
    };
    let part = parsed.parts.iter().find(|p| p.name == part_name)?;

    let (mut s_lo, mut s_hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &tri in &part.tris {
        for &(vi, _) in &tri {
            let p = pre_rot * parsed.positions[vi];
            s_lo = s_lo.min(p);
            s_hi = s_hi.max(p);
        }
    }
    let s_center = (s_lo + s_hi) * 0.5;
    let s_size = (s_hi - s_lo).max(Vec3::splat(0.02));
    let scale_v = t_size / s_size;

    let mut vertices = Vec::with_capacity(part.tris.len() * 2);
    let mut normals = Vec::with_capacity(part.tris.len() * 2);
    let mut corners = Vec::with_capacity(part.tris.len() * 3);
    let mut vmap: HashMap<(usize, usize), u32> = HashMap::with_capacity(part.tris.len());
    for &tri in &part.tris {
        for &(vi, ni) in &tri {
            let p_raw = pre_rot * parsed.positions[vi];
            let p_fit = (p_raw - s_center) * scale_v + t_center;
            let n_fit = ((pre_rot * parsed.normals[ni]) / scale_v).normalize_or(Vec3::Z);
            let uv = if slot == 119 {
                let lu = ((p_fit.x - t_lo.x) / t_size.x).clamp(0.03, 0.97);
                let lv = ((p_fit.z - t_lo.z) / t_size.z).clamp(0.03, 0.97);
                [lu * 0.48 + 0.01, lv * 0.65 + 0.01]
            } else {
                let lu = ((p_fit.z - t_lo.z) / t_size.z).clamp(0.03, 0.97);
                let lv = ((p_fit.x - t_lo.x) / t_size.x).clamp(0.03, 0.97);
                [0.51 + lu * 0.48, 0.01 + lv * 0.65]
            };
            let out_idx = *vmap.entry((vi, ni)).or_insert_with(|| {
                let idx = vertices.len() as u32;
                vertices.push(p_fit);
                normals.push(n_fit);
                idx
            });
            corners.push((out_idx, uv));
        }
    }

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

/// Returns true if a triangle in `slot 37` (`raybody_superheli.gf`) or `slot 35`
/// (`rayhands_grappin.gf`) belongs to the low-poly 2003 hard-surface powerup attachment
/// that is replaced by our high-res Sculta gear!
#[inline]
pub(super) fn should_strip_base_powerup_tri(tex0_path: &str, bone_count: usize, uv_tri: [[f32; 2]; 3]) -> bool {
    let u = (uv_tri[0][0] + uv_tri[1][0] + uv_tri[2][0]) * (1.0 / 3.0);
    let v = (uv_tri[0][1] + uv_tri[1][1] + uv_tri[2][1]) * (1.0 / 3.0);
    match tex0_path {
        // Throttle Copter (`slot 37`, 17 bones): strip outer helmet/visor/orb/wings outside [0..213/256]²
        "charact/raybody_superheli.gf" if bone_count == 17 => {
            let s = 213.0 / 256.0;
            u >= s || v >= s
        }
        // LockJaw worn hands (`slot 35`, 7 bones): keep Rayman's green articulated gloves (`u < 0.83 && v < 0.45`), strip boxy steel slabs
        "charact/rayhands_grappin.gf" if bone_count == 7 => !(u < 0.83 && v < 0.45),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_powerup_sculta_objs_parse_and_atlases_bake_cleanly() {
        assert_eq!(parsed_throttle_helmet().parts.len(), 5);
        assert_eq!(parsed_throttle_rotor().parts.len(), 9);
        assert_eq!(parsed_lockjaw_claw().parts.len(), 3);
        assert_eq!(parsed_lockjaw_worn().parts.len(), 8);

        assert_eq!(throttle_atlas().albedo.width, ATLAS_SIZE);
        assert_eq!(lockjaw_atlas().albedo.width, ATLAS_SIZE);
    }
}
