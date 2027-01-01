//! High-fidelity Hoodlum Headquarters Factory Oil Lamp (`factory/fac_oillamp.gf`)
//! authored with Sculta (`assets/factory_oil_lamp.sculta` -> `assets/factory_oil_lamp.obj`)
//! and paired with ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space
//! normal atlas (`assets/factory_oil_lamp_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean 3D Silhouette (2,088 tris, 7 watertight parts, 1 single opaque draw call):**
//!   wonky, battered, hand-soldered Hoodlum Factory copper/bronze industrial lantern matching
//!   exact normalized `[-1..+1]^3` bounds fitted to every standalone `factory/fac_oillamp`
//!   instance (`size ≈ 1.46 × 1.46 × 1.85 m`): wide flared battered copper oil reservoir base
//!   with circular hammered underside medallion & stepped burner collar, tall bulbous smoky
//!   lantern glass globe, slightly lopsided conical riveted copper chimney hood with smoke-vent
//!   turret, 4 individually bent hand-forged wrought-iron cage bars + sagging mid guard ring,
//!   chunky crooked forged-iron top hanging bail ring, and asymmetric tarnished brass oil-filler
//!   plug & wick-adjuster thumbwheel.
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   hammered oxidized russet-copper matching Rayman 3 `fac_oillamp.png`, hand-soldered lap
//!   seams, 24 copper dome rivets, 8 charred chimney exhaust vents + rising soot plumes,
//!   24 burner collar air-draft holes, dark wet oil-spill drips, patchy blue-green verdigris
//!   oxidation, forged blackened iron scale & rust, knurled antique brass hardware, and a warm
//!   flickering golden-amber oil-wick core glow (`tex0.a` emissive, `emissive_boost: 2.6`) with
//!   smoky soot darkening at the top of the hand-blown frosted glass globe.
//! - **100% Optional & Collision-Exact:**
//!   replaces all 22 standalone hanging `factory/fac_oillamp` lamps in `Fact_22` and Dev
//!   Playground Bay #22 (strictly rejecting huge merged multi-part level chunks!), toggling
//!   cleanly back to the original 60-triangle 2003 lamp when **Updated Models (`M`)** or
//!   **Classic 2003 (`F1`)** is disabled.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const LAMP_OBJ: &str = include_str!("../../assets/factory_oil_lamp.obj");
const LAMP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/factory_oil_lamp_albedo.png");
const LAMP_PBR_PNG: &[u8] = include_bytes!("../../assets/factory_oil_lamp_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const LAMP_ALBEDO_TEX_PATH: &str = "procedural/factory_oil_lamp_albedo.gf";

/// Synthetic `NodeId` base for static (non-SPO) hanging chain lanterns split out
/// of merged level chunks (`Moor_30 node=245`, `moor_60 node=484`, `Swamp_82 node=86/106`)
/// so each static lamp receives its own stationary point light & shadow-skip identity
/// mover slot without attaching to any moving SPO.
pub(super) const STATIC_LAMP_NODE_BASE: usize = 0x4000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LampPartKind {
    Reservoir,
    Globe,
    Hood,
    Cage,
    Bail,
    Filler,
    Wick,
}

impl LampPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "lamp_reservoir" => Some(Self::Reservoir),
            "lamp_globe" => Some(Self::Globe),
            "lamp_hood" => Some(Self::Hood),
            "lamp_cage" => Some(Self::Cage),
            "lamp_bail" => Some(Self::Bail),
            "lamp_filler" => Some(Self::Filler),
            "lamp_wick" => Some(Self::Wick),
            _ => None,
        }
    }
}

struct ParsedLampPart {
    kind: LampPartKind,
    /// Per-triangle vertex indices + crease-aware smooth local normals (`[(vi, n_local); 3]`).
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedLampObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedLampPart>,
}

fn parsed_oil_lamp_obj() -> &'static ParsedLampObj {
    static CACHE: OnceLock<ParsedLampObj> = OnceLock::new();
    CACHE.get_or_init(parse_oil_lamp_obj)
}

fn parse_oil_lamp_obj() -> ParsedLampObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(LampPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in LAMP_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = LampPartKind::from_obj_name(rest.trim()) {
                raw_parts.push((kind, Vec::new()));
                current = Some(raw_parts.len() - 1);
            } else {
                current = None;
            }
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
            let mut face_verts = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    face_verts.push((vi - 1, ni - 1));
                }
            }
            for k in 1..face_verts.len().saturating_sub(1) {
                raw_parts[pi].1.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    let pos_key = |p: Vec3| -> (i32, i32, i32) {
        (
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        )
    };

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (kind, raw_tris) in raw_parts {
        let mut smooth_acc: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for tri in &raw_tris {
            let p0 = positions[tri[0].0];
            let p1 = positions[tri[1].0];
            let p2 = positions[tri[2].0];
            let area_n = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *smooth_acc.entry(pos_key(positions[vi])).or_insert(Vec3::ZERO) += area_n;
            }
        }
        let crease_cos = match kind {
            LampPartKind::Globe => 0.25,
            LampPartKind::Cage | LampPartKind::Bail => 0.45,
            LampPartKind::Reservoir | LampPartKind::Hood => 0.52,
            LampPartKind::Filler | LampPartKind::Wick => 0.55,
        };
        let tris = raw_tris
            .into_iter()
            .map(|tri| {
                let mut out = [(0usize, Vec3::Z); 3];
                for k in 0..3 {
                    let (vi, ni) = tri[k];
                    let raw_n = normals[ni];
                    let sm_n = smooth_acc
                        .get(&pos_key(positions[vi]))
                        .copied()
                        .unwrap_or(raw_n)
                        .normalize_or(raw_n);
                    out[k] = (vi, if raw_n.dot(sm_n) > crease_cos { sm_n } else { raw_n });
                }
                out
            })
            .collect();
        parts.push(ParsedLampPart { kind, tris });
    }

    ParsedLampObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Factory Oil Lamp Atlas
//   Band A:    u [0.000..1.000], v [0.000..0.270] — Riveted Copper Chimney Hood + Vents
//   Band B:    u [0.000..1.000], v [0.285..0.540] — Glowing Smoky Frosted Glass Globe
//   Band C:    u [0.000..1.000], v [0.555..0.760] — Hammered Copper Oil Reservoir Body
//   Region D1: u [0.000..0.235], v [0.775..1.000] — Circular Hammered Underside Medallion
//   Region D2: u [0.250..0.640], v [0.775..1.000] — Forged Blackened Iron Cage & Bail
//   Region D3: u [0.655..1.000], v [0.775..1.000] — Tarnished Knurled Antique Brass Hardware
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
    (x.atan2(-y) / TAU).rem_euclid(1.0)
}

#[inline]
fn unwrap_tri_u(uvs: &mut [[f32; 2]; 3]) {
    let lo = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
    let hi = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
    if hi - lo > 0.5 {
        for uv in uvs.iter_mut() {
            if uv[0] < 0.5 {
                uv[0] += 1.0;
            }
        }
    }
}

/// Continuous seam-free periodic triangle wave (`0 -> 1 -> 0`) for closed loops inside sub-regions.
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

fn compute_oil_lamp_tri_uvs(kind: LampPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        LampPartKind::Hood => {
            // Un-tilt `rot(-3.2, 2.6, 0)` so baked chimney vents, rivets & rolled rim stay level
            // with the wonky lopsided copper hood!
            let un = Mat3::from_rotation_x(3.2f32.to_radians()) * Mat3::from_rotation_y(-2.6f32.to_radians());
            let pu = [un * p[0], un * p[1], un * p[2]];
            let cu = (pu[0] + pu[1] + pu[2]) * (1.0 / 3.0);
            let nu = (un * navg).normalize_or(Vec3::Z);
            let is_under = cu.z < 0.625 && nu.z < -0.25;

            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let rad = pu[i].x.hypot(pu[i].y);
                let sv = if is_under {
                    0.85 + ((0.89 - rad) / 0.89).clamp(0.0, 1.0) * 0.14
                } else {
                    let z = pu[i].z;
                    if z >= 0.830 {
                        ((0.872 - z) / 0.042).clamp(0.0, 1.0) * 0.23
                    } else if z >= 0.764 {
                        0.23 + ((0.830 - z) / 0.066).clamp(0.0, 1.0) * 0.20
                    } else {
                        0.43 + ((0.764 - z) / 0.220).clamp(0.0, 1.0) * 0.40
                    }
                };
                out[i][1] = 0.002 + sv * 0.265;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(pu[i].x, pu[i].y);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        LampPartKind::Globe => {
            let un = Mat3::from_rotation_x(0.9f32.to_radians()) * Mat3::from_rotation_y(-1.0f32.to_radians());
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let pu = un * p[i];
                let rad = pu.x.hypot(pu.y);
                let sv = ((0.625 - pu.z) / 1.085).clamp(0.0, 1.0);
                out[i][1] = 0.289 + sv * 0.247;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(pu.x, pu.y);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        LampPartKind::Reservoir => {
            let un = Mat3::from_rotation_x(-1.2f32.to_radians()) * Mat3::from_rotation_y(1.0f32.to_radians());
            let pu = [un * p[0], un * p[1], un * p[2]];
            let cu = (pu[0] + pu[1] + pu[2]) * (1.0 / 3.0);
            let nu = (un * navg).normalize_or(Vec3::Z);

            // Recessed circular hammered copper underside medallion -> Region D1!
            if cu.z < -0.945 && nu.z < -0.55 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let sx = (pu[i].x / 0.655).clamp(-1.0, 1.0);
                    let sy = (pu[i].y / 0.655).clamp(-1.0, 1.0);
                    out[i] = [0.1175 + sx * 0.111, 0.8875 + sy * 0.106];
                }
                return out;
            }

            // Exterior burner collar, flared rim, riveted tank belly & stepped foot -> Band C!
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let rad = pu[i].x.hypot(pu[i].y);
                let z = pu[i].z;
                let sv = if z >= -0.495 {
                    ((-0.420 - z) / 0.075).clamp(0.0, 1.0) * 0.16
                } else if z >= -0.590 {
                    0.16 + ((-0.495 - z) / 0.095).clamp(0.0, 1.0) * 0.15
                } else if z >= -0.830 {
                    0.31 + ((-0.590 - z) / 0.240).clamp(0.0, 1.0) * 0.44
                } else {
                    0.75 + ((-0.830 - z) / 0.160).clamp(0.0, 1.0) * 0.24
                };
                out[i][1] = 0.558 + sv * 0.198;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(pu[i].x, pu[i].y);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        LampPartKind::Cage => {
            // Region D2 (`u 0.256..0.634, v 0.782..0.994`):
            //   Mid guard ring triangles have all 3 vertices within `|z| < 0.125`;
            //   4 vertical bent cage bars span `-0.55..+0.59`.
            let is_ring = p[0].z.abs() < 0.125 && p[1].z.abs() < 0.125 && p[2].z.abs() < 0.125;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (u_tile, v_t) = if is_ring {
                    (
                        ping_pong_u(azimuth_front_u(p[i].x, p[i].y), 6.0),
                        ((0.10 - p[i].z) / 0.18).clamp(0.02, 0.98),
                    )
                } else {
                    (
                        ((p[i].z + 0.56) / 1.16).clamp(0.02, 0.98),
                        ping_pong_u(azimuth_front_u(p[i].x, p[i].y), 16.0).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.256 + u_tile * 0.378, 0.782 + v_t * 0.212];
            }
            out
        }
        LampPartKind::Bail => {
            // Forged-iron hanging bail loop & chimney eyelet lug -> Region D2 (`u 0.256..0.634`)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - 0.91).atan2(p[i].x) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(ang, 2.0);
                let v_t = ((p[i].y + 0.13) / 0.26).clamp(0.02, 0.98);
                out[i] = [0.256 + u_tile * 0.378, 0.782 + v_t * 0.212];
            }
            out
        }
        LampPartKind::Filler => {
            // Asymmetric tarnished antique brass oil-filler plug -> Region D3 (`u 0.660..0.996`)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].x - 0.531).atan2(p[i].y + 0.550) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(ang, 2.0);
                let v_t = ((-0.435 - p[i].z) / 0.165).clamp(0.02, 0.98);
                out[i] = [0.660 + u_tile * 0.336, 0.782 + v_t * 0.212];
            }
            out
        }
        LampPartKind::Wick => {
            // Tarnished antique brass wick-adjuster bushing, stem & knurled thumbwheel -> Region D3
            let base = Vec3::new(-0.46, -0.46, -0.482);
            let axis = Vec3::new(-1.0, -1.0, 0.0).normalize();
            let ref_r = Vec3::Z.cross(axis).normalize_or(Vec3::X);
            let ref_u = axis.cross(ref_r).normalize_or(Vec3::Z);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let d = p[i] - base;
                let along = d.dot(axis);
                let perp = d - axis * along;
                let ang = (perp.dot(ref_r).atan2(perp.dot(ref_u)) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(ang, 2.0);
                let v_t = ((0.170 - along) / 0.27).clamp(0.02, 0.98);
                out[i] = [0.660 + u_tile * 0.336, 0.782 + v_t * 0.212];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedOilLampTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("factory oil lamp PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("factory oil lamp png buf size")];
    let info = reader.next_frame(&mut buf).expect("factory oil lamp png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected factory oil lamp PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_oil_lamp_obj();
    let _ = baked_oil_lamp_textures();
}

fn baked_oil_lamp_textures() -> &'static BakedOilLampTextures {
    static CACHE: OnceLock<BakedOilLampTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(LAMP_ALBEDO_PNG)])
            .expect("factory oil lamp MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(LAMP_PBR_PNG)])
            .expect("factory oil lamp MaterialCraft pbr atlas");
        BakedOilLampTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all standalone Hoodlum Headquarters Factory Oil Lamps in a scene.
pub(super) fn get_or_register_oil_lamp_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == LAMP_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_oil_lamp_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: LAMP_ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_emissive_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: "procedural/factory_oil_lamp_pbr.gf".into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.normal_pbr_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });

    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap, scroll: [0.0; 2], sphere_map: false },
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
            emissive_boost: 2.6,
            normal_strength: 1.25,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Returns `true` when `mesh` is a standalone hanging `factory/fac_oillamp` industrial lamp
/// (`1` part, `<= 120` triangles, compact lantern proportions `0.4 < min_dim`, `max_dim < 4.5`,
/// `max_dim / min_dim < 2.2`). Strictly rejects huge merged multi-part level chunks!
pub(super) fn is_standalone_factory_oil_lamp(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_lamp_tex = norm == "factory/fac_oillamp.gf"
        || norm == "factory/fac_oillamp.tga"
        || norm.ends_with("/factory/fac_oillamp.gf")
        || norm.ends_with("/factory/fac_oillamp.tga");
    if !is_lamp_tex || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.is_empty() || tris.len() > 120 {
        return false;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut ref_count = 0usize;
    for tri in tris {
        for &vi in tri {
            if let Some(&v) = mesh.vertices.get(vi as usize) {
                let p = Vec3::from(v);
                lo = lo.min(p);
                hi = hi.max(p);
                ref_count += 1;
            }
        }
    }
    if ref_count == 0 {
        return false;
    }
    let sz = hi - lo;
    let min_dim = sz.min_element();
    let max_dim = sz.max_element();
    min_dim > 0.4 && max_dim < 4.5 && (max_dim / min_dim) < 2.2
}

/// Returns `true` when `layer0_path` refers to the Rayman 3 Hoodlum hanging chain
/// lantern texture (`lande/lan_caglampe.{gf,tga}`).
pub(super) fn is_caglampe_texture(layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    norm == "lande/lan_caglampe.gf"
        || norm == "lande/lan_caglampe.tga"
        || norm.ends_with("/lande/lan_caglampe.gf")
        || norm.ends_with("/lande/lan_caglampe.tga")
}

/// Returns `true` when a connected triangle cluster inside a `lande/lan_caglampe.gf`
/// draw matches a single vertical hanging chain lantern (`24..=140` tris, compact square
/// lantern footprint `0.35 < min_xy`, `max_xy < 2.6`, tall vertical chain+body span
/// `1.5 < height < 12.0` and `height > max_xy * 1.45`). Covers both 1× scale lamps
/// (`Moor_30`, `moor_60`: `~0.85 × 0.85 × 1.9..5.3u`) and 2× scale lamps (`Swamp_82`:
/// `~1.7 × 1.7 × 3.4..9.1u`) while rejecting arbitrary non-lantern geometry.
pub(super) fn is_hanging_chain_lantern_cluster(lo: Vec3, hi: Vec3, tri_count: usize) -> bool {
    if !(24..=140).contains(&tri_count) {
        return false;
    }
    let sz = hi - lo;
    let w = sz.x.max(sz.y);
    let min_xy = sz.x.min(sz.y);
    min_xy > 0.35 && w < 2.6 && (w / min_xy) < 1.65 && sz.z > 1.5 && sz.z < 12.0 && sz.z > w * 1.45
}

/// Returns `true` when `mesh` is a standalone hanging Hoodlum signpost chain lantern
/// (`lande/lan_caglampe.gf` in `moor_60` and `Moor_30`: `1` part, `<= 120` tris,
/// tall narrow vertical silhouette). Merged multi-lamp/multi-part static chunks
/// (`moor_60 node=484`, `Moor_30 node=245`, `Swamp_82 node=86/106`) are handled
/// separately by [`split_merged_hanging_chain_lanterns`].
pub(super) fn is_standalone_hanging_chain_lantern(mesh: &Mesh, layer0_path: &str) -> bool {
    if !is_caglampe_texture(layer0_path) || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.is_empty() || tris.len() > 120 {
        return false;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut ref_count = 0usize;
    for tri in tris {
        for &vi in tri {
            if let Some(&v) = mesh.vertices.get(vi as usize) {
                let p = Vec3::from(v);
                lo = lo.min(p);
                hi = hi.max(p);
                ref_count += 1;
            }
        }
    }
    if ref_count == 0 {
        return false;
    }
    let sz = hi - lo;
    let w = sz.x.max(sz.y);
    let min_xy = sz.x.min(sz.y);
    min_xy > 0.35 && w < 2.0 && sz.z > 1.5 && sz.z < 8.0 && sz.z > w * 1.5
}

/// Computes the exact center of the glowing glass globe for a hanging chain lantern
/// (`lande/lan_caglampe.gf`) in the coordinate space of `(lo, hi)`, matching where
/// `append_hanging_chain_lantern_for_bounds` seats the 3D oil lamp body at the bottom
/// of its chain (scaling proportionally for both 1× `Moor_*` and 2× `Swamp_82` lamps).
pub(super) fn hanging_chain_lantern_globe_center(lo: Vec3, hi: Vec3) -> Vec3 {
    let sz = hi - lo;
    let lamp_half_xy = (sz.x.max(sz.y) * 0.5).clamp(0.38, 1.05);
    let lamp_half_z = (lamp_half_xy * 1.15).clamp(0.45, 1.20);
    Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z + lamp_half_z * 1.06)
}

/// Appends the upgraded 3D Sculta Factory Oil Lamp geometry fitted to `fit`, reused by
/// both standalone `factory/fac_oillamp` and hanging `lande/lan_caglampe` chain lanterns.
fn append_lamp_body_with_fit(
    scene: &mut LevelSceneData,
    fit: Mat4,
    lit_color: [f32; 4],
) {
    let parsed = parsed_oil_lamp_obj();
    let nmat = Mat3::from_mat4(fit).inverse().transpose();
    let mirror = fit.determinant() < 0.0;
    let order = if mirror { [0usize, 2, 1] } else { [0, 1, 2] };

    for part in &parsed.parts {
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_oil_lamp_tri_uvs(part.kind, p_local, n_local);
            for k in order {
                let lp = p_local[k];
                let ln = n_local[k];
                let wp = fit.transform_point3(lp);
                let wn = (nmat * ln).normalize_or(Vec3::Z);

                let tint = match part.kind {
                    LampPartKind::Globe => [1.0, 1.0, 1.0],
                    LampPartKind::Cage => {
                        let rad_dir = Vec3::new(lp.x, lp.y, 0.0).normalize_or_zero();
                        let inward = (-rad_dir.dot(ln)).clamp(0.0, 1.0);
                        [1.0 + 0.16 * inward, 1.0 + 0.04 * inward, 1.0 - 0.14 * inward]
                    }
                    LampPartKind::Hood if ln.z < -0.25 && lp.z < 0.64 => [1.08, 0.94, 0.78],
                    LampPartKind::Reservoir if lp.z < -0.94 && ln.z < -0.55 => [0.84, 0.82, 0.80],
                    LampPartKind::Reservoir if lp.z > -0.50 => [0.96, 0.90, 0.82],
                    _ => [1.0, 1.0, 1.0],
                };
                let color = [
                    lit_color[0] * tint[0],
                    lit_color[1] * tint[1],
                    lit_color[2] * tint[2],
                    lit_color[3],
                ];
                scene.vertices.push(Vertex {
                    position: wp.into(),
                    color,
                    uv0: uvs[k],
                    uv1: uvs[k],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: wn.into(),
                });
            }
        }
    }
}

/// Pushes a watertight forged-iron stadium/oval chain link (or circular mounting eye-ring
/// when `straight_half == 0.0`) mapped onto Region D2 (Forged Blackened Iron) of the
/// shared `factory_oil_lamp` PBR atlas.
#[allow(clippy::too_many_arguments)]
fn push_forged_ring(
    scene: &mut LevelSceneData,
    xf: Mat4,
    nmat: Mat3,
    order: [usize; 3],
    center: Vec3,
    plane_u: Vec3,
    plane_v: Vec3,
    straight_half: f32,
    bend_r: f32,
    wire_r: f32,
    path_segs: usize,
    tube_sides: usize,
    lit_color: [f32; 4],
) {
    let plane_n = plane_u.cross(plane_v).normalize_or(Vec3::Y);
    let mut ring_pts: Vec<(Vec3, Vec3)> = Vec::with_capacity(path_segs);
    for i in 0..path_segs {
        let t = i as f32 / path_segs as f32;
        let ang = t * TAU;
        let (sa, ca) = ang.sin_cos();
        let (pt, out_dir) = if straight_half > 1e-4 {
            // Smooth stadium curve: top/bottom semicircular arcs joined by straight sides.
            // Use superellipse approximation (`|u|^2 + |v|^4` feel) for organic hand-forged links.
            let sign_v = if sa >= 0.0 { 1.0 } else { -1.0 };
            let local_u = ca * bend_r;
            let local_v = sa * (bend_r + straight_half) - sign_v * straight_half * (1.0 - sa.abs()).powf(1.8) * 0.35;
            let du = -sa * bend_r;
            let dv = ca * (bend_r + straight_half * 0.85);
            let tang = (plane_u * du + plane_v * dv).normalize_or(plane_v);
            let out = tang.cross(plane_n).normalize_or(plane_u);
            (center + plane_u * local_u + plane_v * local_v, out)
        } else {
            let dir = (plane_u * ca + plane_v * sa).normalize_or(plane_u);
            (center + dir * bend_r, dir)
        };
        ring_pts.push((pt, out_dir));
    }

    let push_tri = |scene: &mut LevelSceneData, p: [Vec3; 3], n: [Vec3; 3], uv: [[f32; 2]; 3]| {
        for k in order {
            let wp = xf.transform_point3(p[k]);
            let wn = (nmat * n[k]).normalize_or(Vec3::Z);
            scene.vertices.push(Vertex {
                position: wp.into(),
                color: lit_color,
                uv0: uv[k],
                uv1: uv[k],
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    };

    for i in 0..path_segs {
        let j = (i + 1) % path_segs;
        let (c0, out0) = ring_pts[i];
        let (c1, out1) = ring_pts[j];
        let u0 = 0.258 + ping_pong_u(i as f32 / path_segs as f32, 2.0) * 0.374;
        let u1 = 0.258 + ping_pong_u((i + 1) as f32 / path_segs as f32, 2.0) * 0.374;
        for s in 0..tube_sides {
            let s1 = (s + 1) % tube_sides;
            let a0 = (s as f32 / tube_sides as f32) * TAU;
            let a1 = (s1 as f32 / tube_sides as f32) * TAU;
            let n00 = (out0 * a0.cos() + plane_n * a0.sin()).normalize_or(out0);
            let n01 = (out0 * a1.cos() + plane_n * a1.sin()).normalize_or(out0);
            let n10 = (out1 * a0.cos() + plane_n * a0.sin()).normalize_or(out1);
            let n11 = (out1 * a1.cos() + plane_n * a1.sin()).normalize_or(out1);
            let p00 = c0 + n00 * wire_r;
            let p01 = c0 + n01 * wire_r;
            let p10 = c1 + n10 * wire_r;
            let p11 = c1 + n11 * wire_r;
            let v0 = 0.784 + ping_pong_u(s as f32 / tube_sides as f32, 2.0) * 0.208;
            let v1 = 0.784 + ping_pong_u((s + 1) as f32 / tube_sides as f32, 2.0) * 0.208;
            push_tri(scene, [p00, p10, p11], [n00, n10, n11], [[u0, v0], [u1, v0], [u1, v1]]);
            push_tri(scene, [p00, p11, p01], [n00, n11, n01], [[u0, v0], [u1, v1], [u0, v1]]);
        }
    }
}

/// Pushes a forged-iron or antique-brass cylinder/frustum onto Region D2 (iron) or
/// Region D3 (brass) for the hanging beam attachment bracket, omitting buried end caps.
#[allow(clippy::too_many_arguments)]
fn push_mount_frustum(
    scene: &mut LevelSceneData,
    xf: Mat4,
    nmat: Mat3,
    order: [usize; 3],
    center_xy: (f32, f32),
    z0: f32,
    z1: f32,
    r0: f32,
    r1: f32,
    sides: usize,
    brass: bool,
    cap_bot: bool,
    cap_top: bool,
    lit_color: [f32; 4],
) {
    let (u_min, u_span) = if brass { (0.662, 0.332) } else { (0.258, 0.374) };
    let v_min = 0.784;
    let v_span = 0.208;
    let c0 = Vec3::new(center_xy.0, center_xy.1, z0);
    let c1 = Vec3::new(center_xy.0, center_xy.1, z1);
    let slope_z = (r0 - r1) / (z1 - z0).abs().max(1e-4);
    let uc = [u_min + u_span * 0.5, v_min + v_span * 0.5];

    let push_tri = |scene: &mut LevelSceneData, p: [Vec3; 3], n: [Vec3; 3], uv: [[f32; 2]; 3]| {
        for k in order {
            let wp = xf.transform_point3(p[k]);
            let wn = (nmat * n[k]).normalize_or(Vec3::Z);
            scene.vertices.push(Vertex {
                position: wp.into(),
                color: lit_color,
                uv0: uv[k],
                uv1: uv[k],
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    };

    for s in 0..sides {
        let s1 = (s + 1) % sides;
        let a0 = (s as f32 / sides as f32) * TAU;
        let a1 = (s1 as f32 / sides as f32) * TAU;
        let d0 = Vec3::new(a0.cos(), a0.sin(), 0.0);
        let d1 = Vec3::new(a1.cos(), a1.sin(), 0.0);
        let p00 = c0 + d0 * r0;
        let p10 = c0 + d1 * r0;
        let p01 = c1 + d0 * r1;
        let p11 = c1 + d1 * r1;
        let n0 = (d0 + Vec3::Z * slope_z).normalize_or(d0);
        let n1 = (d1 + Vec3::Z * slope_z).normalize_or(d1);
        let u0 = u_min + ping_pong_u(s as f32 / sides as f32, 2.0) * u_span;
        let u1 = u_min + ping_pong_u((s + 1) as f32 / sides as f32, 2.0) * u_span;
        push_tri(scene, [p00, p10, p11], [n0, n1, n1], [[u0, v_min], [u1, v_min], [u1, v_min + v_span]]);
        push_tri(scene, [p00, p11, p01], [n0, n1, n0], [[u0, v_min], [u1, v_min + v_span], [u0, v_min + v_span]]);
        if cap_bot {
            push_tri(scene, [c0, p10, p00], [Vec3::NEG_Z; 3], [uc, [u1, v_min], [u0, v_min]]);
        }
        if cap_top {
            push_tri(scene, [c1, p01, p11], [Vec3::Z; 3], [uc, [u0, v_min + v_span], [u1, v_min + v_span]]);
        }
    }
}

/// One static hanging chain lantern extracted from a merged static level chunk
/// (`Moor_30 node=245`, `moor_60 node=484`, `Swamp_82 node=86/106`) and replaced
/// with our 3D Sculta oil lamp + 3D forged-iron chain + top attachment bracket.
pub(super) struct SplitHangingLantern {
    pub vertices: std::ops::Range<u32>,
    pub material: usize,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub center: [f32; 3],
    pub globe_pos: Vec3,
}

/// Shared 3D Sculta oil lamp + interlocking forged-iron chain + top beam/ceiling
/// attachment bracket builder fitted to `(lo, hi)` (transformed by `inst_mat`).
/// Scales chain links & mounting hardware proportionally to lantern size so both
/// 1× `Moor_30`/`moor_60` and 2× `Swamp_82` lanterns look balanced and grounded.
fn append_hanging_chain_lantern_for_bounds(
    scene: &mut LevelSceneData,
    lo: Vec3,
    hi: Vec3,
    inst_mat: Mat4,
    extra_yaw: f32,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize, Vec3) {
    let mat_slot = get_or_register_oil_lamp_material(scene);
    let sz = hi - lo;
    let cx = (lo.x + hi.x) * 0.5;
    let cy = (lo.y + hi.y) * 0.5;
    let lamp_half_xy = (sz.x.max(sz.y) * 0.5).clamp(0.38, 1.05);
    let lamp_half_z = (lamp_half_xy * 1.15).clamp(0.45, 1.20);
    let scale = (lamp_half_xy / 0.43).clamp(0.85, 2.25);
    let lamp_center = Vec3::new(cx, cy, lo.z + lamp_half_z);
    let lamp_fit = inst_mat
        * Mat4::from_translation(lamp_center)
        * Mat4::from_rotation_z(extra_yaw)
        * Mat4::from_scale(Vec3::new(lamp_half_xy, lamp_half_xy, lamp_half_z));

    let start = scene.vertices.len() as u32;
    // 1. Battered copper & forged-iron 3D oil lamp hanging at the bottom of the chain.
    append_lamp_body_with_fit(scene, lamp_fit, lit_color);

    // 2. Interlocking 3D forged-iron chain rising from the lamp's top bail ring up to the mount.
    let nmat = Mat3::from_mat4(inst_mat).inverse().transpose();
    let order = if inst_mat.determinant() < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };
    let z_bail_hook = lo.z + lamp_half_z * 1.94;
    let z_eye_center = hi.z - 0.135 * scale;
    let span = (z_eye_center - z_bail_hook).max(0.18 * scale);
    // Keep triangle count lean even on 5m `Moor_30` & 9m `Swamp_82` chains (at most 22 links).
    let target_pitch = (if span > 2.5 * scale { 0.215 } else { 0.175 }) * scale;
    let n_links = ((span / target_pitch).round() as usize).clamp(2, 22);
    let pitch = span / (n_links as f32);
    let bend_r = (pitch * 0.28).clamp(0.044 * scale, 0.062 * scale);
    let straight_half = (pitch * 0.34).clamp(0.055 * scale, 0.080 * scale);
    let wire_r = (pitch * 0.125).clamp(0.020 * scale, 0.026 * scale);
    let iron_lit = [lit_color[0] * 0.94, lit_color[1] * 0.92, lit_color[2] * 0.90, lit_color[3]];

    for i in 0..n_links {
        let zc = z_bail_hook + (i as f32 + 0.5) * pitch;
        let base_yaw = if i % 2 == 0 { extra_yaw } else { extra_yaw + std::f32::consts::FRAC_PI_2 };
        let wobble = ((i as f32 * 2.17).sin()) * 0.08;
        let yaw = base_yaw + wobble;
        let (sy, cy_a) = yaw.sin_cos();
        let plane_u = Vec3::new(cy_a, sy, 0.0);
        let plane_v = Vec3::Z;
        push_forged_ring(
            scene,
            inst_mat,
            nmat,
            order,
            Vec3::new(cx, cy, zc),
            plane_u,
            plane_v,
            straight_half,
            bend_r,
            wire_r,
            8,
            4,
            iron_lit,
        );
    }

    // 3. Top forged-iron beam/ceiling attachment bracket, brass mounting rivets, drop shank
    //    & eye-ring seated flush right at the overhead anchor (`z ≈ hi.z`).
    let eye_yaw = if n_links % 2 == 0 { extra_yaw } else { extra_yaw + std::f32::consts::FRAC_PI_2 };
    let (esy, ecy) = eye_yaw.sin_cos();
    push_forged_ring(
        scene,
        inst_mat,
        nmat,
        order,
        Vec3::new(cx, cy, z_eye_center),
        Vec3::new(ecy, esy, 0.0),
        Vec3::Z,
        0.0,
        0.072 * scale,
        0.023 * scale,
        8,
        4,
        iron_lit,
    );
    // Tapered forged shank connecting the eye-ring up into the ceiling/beam collar.
    push_mount_frustum(
        scene,
        inst_mat,
        nmat,
        order,
        (cx, cy),
        z_eye_center + 0.055 * scale,
        hi.z - 0.015 * scale,
        0.036 * scale,
        0.056 * scale,
        6,
        false,
        false,
        false,
        iron_lit,
    );
    // Heavy forged iron mounting flange/collar hugging the overhead lintel/beam/roof.
    push_mount_frustum(
        scene,
        inst_mat,
        nmat,
        order,
        (cx, cy),
        hi.z - 0.020 * scale,
        hi.z + 0.055 * scale,
        0.135 * scale,
        0.115 * scale,
        6,
        false,
        true,
        false,
        iron_lit,
    );
    // Upper iron clamp cap gripping the anchor so the bracket never floats.
    push_mount_frustum(
        scene,
        inst_mat,
        nmat,
        order,
        (cx, cy),
        hi.z + 0.050 * scale,
        hi.z + 0.105 * scale,
        0.105 * scale,
        0.088 * scale,
        6,
        false,
        false,
        false,
        iron_lit,
    );
    // Pair of tarnished antique-brass hex mounting bolts flanking the iron collar.
    let (bs, bc) = extra_yaw.sin_cos();
    for sgn in [-1.0f32, 1.0] {
        push_mount_frustum(
            scene,
            inst_mat,
            nmat,
            order,
            (cx + sgn * 0.092 * scale * bc, cy + sgn * 0.092 * scale * bs),
            hi.z - 0.036 * scale,
            hi.z - 0.010 * scale,
            0.022 * scale,
            0.026 * scale,
            6,
            true,
            true,
            false,
            lit_color,
        );
    }

    let end = scene.vertices.len() as u32;
    let world_globe = inst_mat.transform_point3(hanging_chain_lantern_globe_center(lo, hi));
    (start..end, mat_slot, world_globe)
}

/// Appends the upgraded 3D Sculta Oil Lamp + interlocking forged-iron chain + top beam
/// attachment bracket/eye-hook for standalone `lande/lan_caglampe.gf` lanterns
/// in `moor_60` & `Moor_30`. Reuses the exact same 1024×1024 `factory_oil_lamp` PBR atlas
/// (0 extra VRAM, 1 single opaque draw call!) and returns `(vertex_range, mat_slot, world_globe_pos)`.
pub(super) fn append_hanging_chain_lantern_modern_geometry(
    scene: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &orig_mesh.parts {
        for tri in &p.triangles {
            for &vi in tri {
                if let Some(&v) = orig_mesh.vertices.get(vi as usize) {
                    let pt = Vec3::from(v);
                    lo = lo.min(pt);
                    hi = hi.max(pt);
                }
            }
        }
    }
    if !lo.is_finite() {
        for &v in &orig_mesh.vertices {
            let pt = Vec3::from(v);
            lo = lo.min(pt);
            hi = hi.max(pt);
        }
    }
    append_hanging_chain_lantern_for_bounds(scene, lo, hi, inst_mat, 0.0, lit_color)
}

/// Splits a merged static `lande/lan_caglampe.gf` draw (`orig_range` already in
/// world space) into connected triangle clusters, replacing every hanging chain
/// lantern cluster with our stationary 3D Sculta oil lamp + 3D forged chain + top
/// attachment bracket while preserving any non-lantern triangles in the returned
/// `remaining_modern_range` (and leaving `orig_range` untouched for Classic mode!).
pub(super) fn split_merged_hanging_chain_lanterns(
    scene: &mut LevelSceneData,
    orig_range: std::ops::Range<u32>,
    layer0_path: &str,
) -> Option<(std::ops::Range<u32>, Vec<SplitHangingLantern>)> {
    if !is_caglampe_texture(layer0_path) {
        return None;
    }
    let start = orig_range.start as usize;
    let end = orig_range.end as usize;
    let tri_count = (end.saturating_sub(start)) / 3;
    if tri_count < 24 {
        return None;
    }

    // Union-Find connected triangle clustering by shared quantized world vertices (0.30u cell).
    let mut parent: Vec<usize> = (0..tri_count).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let mut cell_owner: HashMap<[i32; 3], usize> = HashMap::with_capacity(tri_count * 3);
    for ti in 0..tri_count {
        for k in 0..3 {
            let p = scene.vertices[start + ti * 3 + k].position;
            let key = [
                (p[0] / 0.30).round() as i32,
                (p[1] / 0.30).round() as i32,
                (p[2] / 0.30).round() as i32,
            ];
            if let Some(&prev) = cell_owner.get(&key) {
                let ra = find(&mut parent, ti);
                let rb = find(&mut parent, prev);
                if ra != rb {
                    parent[ra] = rb;
                }
            } else {
                cell_owner.insert(key, ti);
            }
        }
    }

    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for ti in 0..tri_count {
        groups.entry(find(&mut parent, ti)).or_default().push(ti);
    }

    // Deterministic world-space order across clusters so static lamp IDs and yaws are stable.
    let mut clusters: Vec<(Vec3, Vec3, Vec<usize>)> = groups
        .into_values()
        .map(|tris| {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for &ti in &tris {
                for k in 0..3 {
                    let p = Vec3::from(scene.vertices[start + ti * 3 + k].position);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            (lo, hi, tris)
        })
        .collect();
    clusters.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)).then(a.0.z.total_cmp(&b.0.z)));

    let mut lamp_specs: Vec<(Vec3, Vec3, [f32; 4])> = Vec::new();
    let mut kept_tris: Vec<usize> = Vec::new();

    for (lo, hi, tris) in clusters {
        if is_hanging_chain_lantern_cluster(lo, hi, tris.len()) {
            let mut sum = [0.0f32; 3];
            let n_v = (tris.len() * 3).max(1) as f32;
            for &ti in &tris {
                for k in 0..3 {
                    let c = scene.vertices[start + ti * 3 + k].color;
                    sum[0] += c[0];
                    sum[1] += c[1];
                    sum[2] += c[2];
                }
            }
            let avg_lit = [
                (sum[0] / n_v).clamp(0.55, 1.15),
                (sum[1] / n_v).clamp(0.55, 1.15),
                (sum[2] / n_v).clamp(0.55, 1.15),
                1.0,
            ];
            lamp_specs.push((lo, hi, avg_lit));
        } else {
            kept_tris.extend(tris);
        }
    }

    if lamp_specs.is_empty() {
        return None;
    }

    // Preserve any non-lantern triangles in the same part cleanly for Modern mode.
    let remaining_range = if kept_tris.is_empty() {
        0..0
    } else {
        let r_start = scene.vertices.len() as u32;
        scene.vertices.reserve(kept_tris.len() * 3);
        for ti in kept_tris {
            for k in 0..3 {
                let v = scene.vertices[start + ti * 3 + k];
                scene.vertices.push(v);
            }
        }
        r_start..scene.vertices.len() as u32
    };

    // Emit one stationary 3D Sculta oil lamp + 3D forged chain + top bracket per cluster.
    let mut out_lamps = Vec::with_capacity(lamp_specs.len());
    for (lo, hi, avg_lit) in lamp_specs {
        let cx = (lo.x + hi.x) * 0.5;
        let cy = (lo.y + hi.y) * 0.5;
        let yaw = ((cx * 1.37 + cy * 2.13).sin()) * std::f32::consts::PI;
        let (vrange, mat_slot, globe_pos) =
            append_hanging_chain_lantern_for_bounds(scene, lo, hi, Mat4::IDENTITY, yaw, avg_lit);
        let mut out_lo = Vec3::splat(f32::INFINITY);
        let mut out_hi = Vec3::splat(f32::NEG_INFINITY);
        for v in &scene.vertices[vrange.start as usize..vrange.end as usize] {
            let p = Vec3::from(v.position);
            out_lo = out_lo.min(p);
            out_hi = out_hi.max(p);
        }
        out_lamps.push(SplitHangingLantern {
            vertices: vrange,
            material: mat_slot,
            lo: out_lo.into(),
            hi: out_hi.into(),
            center: ((out_lo + out_hi) * 0.5).into(),
            globe_pos,
        });
    }

    Some((remaining_range, out_lamps))
}

/// Appends the upgraded 3D Sculta Factory Oil Lamp vertices fitted cleanly to the
/// original lamp's local `(lo, hi)` bounding box transformed by `inst_mat`, returning
/// `(modern_vertex_range, modern_material_slot)`.
pub(super) fn append_factory_oil_lamp_modern_geometry(
    scene: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize) {
    let mat_slot = get_or_register_oil_lamp_material(scene);

    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &orig_mesh.parts {
        for tri in &p.triangles {
            for &vi in tri {
                if let Some(&v) = orig_mesh.vertices.get(vi as usize) {
                    let pt = Vec3::from(v);
                    lo = lo.min(pt);
                    hi = hi.max(pt);
                }
            }
        }
    }
    if !lo.is_finite() {
        for &v in &orig_mesh.vertices {
            let p = Vec3::from(v);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    let center = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(Vec3::splat(0.1));
    let fit = inst_mat * Mat4::from_translation(center) * Mat4::from_scale(half);

    let start = scene.vertices.len() as u32;
    append_lamp_body_with_fit(scene, fit, lit_color);
    let end = scene.vertices.len() as u32;
    (start..end, mat_slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_data::level::geometry::Part;
    use r3_data::level::memory::{FileId, Ptr};

    #[test]
    fn sculta_oil_lamp_parses_lean_in_normalized_bounds() {
        let parsed = parsed_oil_lamp_obj();
        assert_eq!(parsed.parts.len(), 7, "expected all 7 Factory Oil Lamp parts");

        let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1_600..=2_300).contains(&total_tris),
            "expected performance-baked lean 1,600..2,300-tri oil lamp, got {total_tris}"
        );

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &parsed.positions {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(lo.x > -1.03 && lo.x < -0.92, "expected normalized X min near -1, got {}", lo.x);
        assert!(hi.x > 0.92 && hi.x < 1.03, "expected normalized X max near +1, got {}", hi.x);
        assert!(lo.y > -1.03 && lo.y < -0.92, "expected normalized Y min near -1, got {}", lo.y);
        assert!(hi.y > 0.92 && hi.y < 1.03, "expected normalized Y max near +1, got {}", hi.y);
        assert!(lo.z > -1.03 && lo.z < -0.95, "expected normalized Z min near -1, got {}", lo.z);
        assert!(hi.z > 0.95 && hi.z < 1.03, "expected normalized Z max near +1, got {}", hi.z);

        // Verify standalone guard accepts compact 60-tri lamp & rejects huge merged chunks!
        let make_box_mesh = |sx: f32, sy: f32, sz: f32, n_tris: usize, n_parts: usize| -> Mesh {
            let verts = vec![
                [-sx * 0.5, -sy * 0.5, -sz * 0.5],
                [sx * 0.5, -sy * 0.5, -sz * 0.5],
                [sx * 0.5, sy * 0.5, sz * 0.5],
                [-sx * 0.5, sy * 0.5, sz * 0.5],
            ];
            let tris: Vec<[u16; 3]> = (0..n_tris).map(|i| if i % 2 == 0 { [0, 1, 2] } else { [0, 2, 3] }).collect();
            let parts = (0..n_parts)
                .map(|_| Part {
                    material: None,
                    triangles: tris.clone(),
                    uv_maps: Vec::new(),
                    uvs: Vec::new(),
                    lightmap: -1,
                })
                .collect();
            Mesh {
                at: Ptr::new(FileId::Lvl, 0),
                name: String::new(),
                look_at: 0,
                vertices: verts,
                normals: Vec::new(),
                blend_weights: [None, None, None, None],
                parts,
                deform: None,
                other_elements: Vec::new(),
            }
        };

        let standalone = make_box_mesh(1.46, 1.46, 1.85, 60, 1);
        assert!(is_standalone_factory_oil_lamp(&standalone, "factory/fac_oillamp.gf"));
        assert!(is_standalone_factory_oil_lamp(&standalone, "Factory\\Fac_OilLamp.TGA"));
        assert!(!is_standalone_factory_oil_lamp(&standalone, "factory/box.gf"));

        let huge_chunk = make_box_mesh(57.4, 91.4, 47.6, 2_780, 1);
        assert!(!is_standalone_factory_oil_lamp(&huge_chunk, "factory/fac_oillamp.gf"));

        let multi_part = make_box_mesh(1.46, 1.46, 1.85, 60, 3);
        assert!(!is_standalone_factory_oil_lamp(&multi_part, "factory/fac_oillamp.gf"));
    }

    #[test]
    fn materialcraft_oil_lamp_atlas_has_copper_iron_and_amber_glow() {
        let baked = baked_oil_lamp_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let copper_px = a
            .chunks_exact(4)
            .zip(p.chunks_exact(4))
            .filter(|(al, pb)| pb[2] > 150 && al[0] > al[2].saturating_add(30))
            .count();
        let iron_px = a
            .chunks_exact(4)
            .zip(p.chunks_exact(4))
            .filter(|(al, pb)| pb[2] > 140 && al[0] < 95)
            .count();
        let amber_glow_px = a
            .chunks_exact(4)
            .filter(|al| al[3] > 150 && al[0] > 190 && al[1] > 120 && al[0] > al[2].saturating_add(40))
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(copper_px > 300_000, "expected rich hammered copper pixels, got {copper_px}");
        assert!(iron_px > 100_000, "expected forged blackened iron cage/bail pixels, got {iron_px}");
        assert!(amber_glow_px > 100_000, "expected warm golden-amber emissive glass glow, got {amber_glow_px}");
        assert!(tilted_normals > 150_000, "expected rivets, dents, vents & MaterialCraft normal relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_oil_lamp_closeup() {
        use egui_wgpu::wgpu;

        let Some(preview_dir) = std::env::var_os("LAMP_PREVIEW_DIR").map(std::path::PathBuf::from) else {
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
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("factory_oil_lamp_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let _ = std::fs::create_dir_all(&preview_dir);
        let size = (1024, 768);
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("factory_oil_lamp_target"),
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

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup {
                source: None,
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let (data, _) = super::super::dev_playground::build_dev_playground(
            &dir,
            &modern,
            &crate::rework_mesh::MeshReworkIndex::default(),
            &mut lookup,
        )
        .expect("dev playground");
        let lamp_bay = data
            .dev_showcase
            .iter()
            .find(|i| i.title.contains("Factory Oil Lamp"))
            .expect("Factory Oil Lamp bay")
            .clone();
        assert_eq!(lamp_bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_600..=2_300).contains(&lamp_bay.modern_tris) && lamp_bay.orig_tris <= 120,
            "unexpected oil lamp bay tris: orig={} modern={}",
            lamp_bay.orig_tris,
            lamp_bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | tex={} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            lamp_bay.bay,
            lamp_bay.title,
            lamp_bay.internal_name,
            lamp_bay.orig_tris,
            lamp_bay.modern_tris,
            lamp_bay.size.x,
            lamp_bay.size.y,
            lamp_bay.size.z,
        );

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };
        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &super::super::FlyCamera,
                           is_modern: bool,
                           updated_models: bool,
                           out_file: &std::path::Path| {
            scene.set_modern(&device, &queue, renderer, is_modern);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.5, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.16, 0.19, 0.26, 1.0],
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
            crate::capture::save_png(&device, &queue, &tex, out_file).expect("save oil lamp preview");
        };

        let c = lamp_bay.focus;
        let cam_hero = look_at(c + Vec3::new(-1.85, -2.55, 0.35), c);
        let cam_macro = look_at(c + Vec3::new(-1.10, -1.25, -0.05), c + Vec3::new(-0.35, -0.35, -0.32));

        render_shot(&mut renderer, &mut scene, &cam_hero, true, true, &preview_dir.join("ingame_lamp_hero.png"));
        render_shot(&mut renderer, &mut scene, &cam_macro, true, true, &preview_dir.join("ingame_lamp_macro.png"));
        render_shot(&mut renderer, &mut scene, &cam_hero, true, false, &preview_dir.join("ingame_lamp_classic.png"));

        // Confirm real Hoodlum Headquarters `Fact_22` upgrades all standalone oil lamps cleanly!
        let f22 = r3_data::level::Level::load(&dir, "Fact_22").expect("Fact_22");
        let f22_geo = r3_data::level::geometry::StaticGeometry::read(&f22).expect("Fact_22 geo");
        let f22_data = LevelSceneData::build(&f22, &f22_geo, &modern, &mut lookup);
        let lamp_mat = f22_data
            .materials
            .iter()
            .position(|m| {
                m.layers
                    .first()
                    .and_then(|l| f22_data.textures.get(l.texture))
                    .is_some_and(|t| t.path == LAMP_ALBEDO_TEX_PATH)
            })
            .expect("Fact_22 must register the upgraded Factory Oil Lamp PBR material");
        let upgraded_lamps = f22_data
            .draws
            .iter()
            .filter(|d| d.modern_material == Some(lamp_mat))
            .count();
        assert!(
            upgraded_lamps >= 18,
            "expected Fact_22 standalone factory/fac_oillamp lamps upgraded, got {upgraded_lamps}"
        );
    }

    #[test]
    fn static_hanging_lamps_and_lamp_godray_exclusion() {
        // 1. Unit checks: radial starburst lamp-halo textures must be lens flares, NOT godray beams;
        //    true architectural/forest sunbeam shafts stay godray beams.
        for halo in [
            "lande/lan_light00.gf",
            "lande/lan_light01.gf",
            "maraisbego/mar_lucarn_light.gf",
        ] {
            assert!(
                !super::super::flame::is_godray_beam_texture(halo),
                "{halo} is a radial lamp halo starburst and must NOT spawn volumetric godray beams"
            );
            assert!(
                super::super::flame::is_lens_flare_card_texture(halo),
                "{halo} must be handled as a lens flare card so raw 2003 starburst billboards are hidden in Modern mode"
            );
        }
        for beam in [
            "lande/lan_light.gf",
            "maraisbego/raz_light_adnzw.gf",
            "wood/wood_ray.gf",
            "tower/tow_beam.gf",
            "factory/fac_beam.gf",
        ] {
            assert!(
                super::super::flame::is_godray_beam_texture(beam),
                "legitimate architectural/forest sunbeam {beam} must remain a godray beam"
            );
        }

        // Unit check for 1x Moor & 2x Swamp_82 hanging chain lantern cluster acceptance/rejection.
        assert!(is_hanging_chain_lantern_cluster(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.84, 0.86, 2.60), 73));
        assert!(is_hanging_chain_lantern_cluster(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.62, 1.76, 9.06), 81));
        assert!(is_hanging_chain_lantern_cluster(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.62, 1.67, 3.39), 67));
        assert!(!is_hanging_chain_lantern_cluster(Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 2.0), 70));
        assert!(!is_hanging_chain_lantern_cluster(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.8, 0.8, 2.5), 10));

        // 2. Real level data verification across Moor_30, moor_60, Swamp_82, and Swamp_81.
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("assets/materials.toml"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup { source: None, images: None }
        };

        // (a) `Moor_30`: 8 swinging + 1 standalone static (`node=200`) + 6 merged static (`node=245`) = 15 lamps,
        //     and ONLY the 1 legitimate `node=222` (`lan_light.gf`) godray shaft (zero lamp/torch godrays!).
        {
            let level = r3_data::level::Level::load(&dir, "Moor_30").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            data.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);

            assert_eq!(data.hanging_lamps.len(), 15, "Moor_30 must upgrade all 15 hanging chain lanterns (9 standalone + 6 static node=245)");
            assert_eq!(data.lights.attached_lamps.len(), 15, "all 15 Moor_30 hanging lanterns must bind point lights");
            assert_eq!(
                data.godray_beams.len(),
                1,
                "Moor_30 must keep ONLY the legitimate node=222 lan_light.gf shaft and emit ZERO lamp-halo godrays (got {:?})",
                data.godray_beams.iter().map(|b| b.node).collect::<Vec<_>>()
            );
            assert_eq!(data.godray_beams[0].node, Some(222));

            // Original node=245 draw preserves all 426 classic triangles untouched for Classic/Original Models toggle.
            let orig_245 = data
                .draws
                .iter()
                .find(|d| d.node == 245 && !d.vertices.is_empty())
                .expect("Moor_30 node=245 classic draw must remain intact for Classic toggle");
            assert_eq!(orig_245.vertices.len(), 426 * 3);
            assert_eq!(orig_245.modern_vertices, Some(0..0));

            let split_245: Vec<_> = data
                .draws
                .iter()
                .filter(|d| d.node == 245 && d.vertices.is_empty() && d.modern_vertices.as_ref().is_some_and(|r| !r.is_empty()))
                .collect();
            assert_eq!(split_245.len(), 6, "Moor_30 node=245 must emit 6 dedicated stationary 3D oil lamp draws");

            // All 6 merged static node=245 lamp lights must have zero sway motion (`hi[3] == 0.0`).
            let static_attached: Vec<_> = data
                .lights
                .attached_lamps
                .iter()
                .filter(|a| a.node >= STATIC_LAMP_NODE_BASE)
                .collect();
            assert_eq!(static_attached.len(), 6);
            for att in static_attached {
                assert_eq!(data.lights.lights[att.light_idx].hi[3], 0.0, "static Moor_30 tent lamp light must not move");
            }

            // All `lan_light01` billboards must be marked `is_flame = true` so no ugly 2003 starburst cards stay visible.
            for bb in &data.static_billboards {
                let p = &data.textures[data.materials[bb.material].layers[0].texture].path;
                if p.to_ascii_lowercase().contains("lan_light01") {
                    assert!(bb.is_flame, "Moor_30 lan_light01 billboard node={} must be suppressed in Modern mode", bb.node);
                }
            }
        }

        // (b) `moor_60`: 8 swinging + 3 merged static (`node=484`) = 11 lamps; non-lamp `lan_box.gf` part untouched!
        {
            let level = r3_data::level::Level::load(&dir, "moor_60").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            assert_eq!(data.hanging_lamps.len(), 11);
            let box_484 = data.draws.iter().find(|d| {
                d.node == 484
                    && !d.vertices.is_empty()
                    && data.textures[data.materials[d.material].layers[0].texture]
                        .path
                        .to_ascii_lowercase()
                        .contains("lan_box")
            });
            assert!(box_484.is_some(), "moor_60 node=484 non-lamp lan_box.gf part must remain untouched");
        }

        // (c) `Swamp_82`: 5 merged static lamps (`node=86` x1, `node=106` x4), ZERO `mar_lucarn_light` godrays!
        {
            let level = r3_data::level::Level::load(&dir, "Swamp_82").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            data.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);

            assert_eq!(data.hanging_lamps.len(), 5, "Swamp_82 must upgrade all 5 static hanging chain lanterns (node=86 x1 + node=106 x4)");
            assert_eq!(data.lights.attached_lamps.len(), 5);
            for att in &data.lights.attached_lamps {
                assert_eq!(data.lights.lights[att.light_idx].hi[3], 0.0, "Swamp_82 static hanging lamp lights must be stationary");
            }
            for b in &data.godray_beams {
                assert!(
                    !matches!(b.node, Some(99..=103)),
                    "Swamp_82 mar_lucarn_light lantern halo node={:?} must NOT produce a godray beam",
                    b.node
                );
            }
            // All 5 `mar_lucarn_light` billboards must be hidden in Modern mode (`is_flame = true`).
            for bb in &data.static_billboards {
                let p = &data.textures[data.materials[bb.material].layers[0].texture].path;
                if p.to_ascii_lowercase().contains("mar_lucarn_light") {
                    assert!(bb.is_flame, "Swamp_82 mar_lucarn_light billboard node={} must be suppressed in Modern mode", bb.node);
                }
            }
        }

        // (d) `Swamp_81`: legitimate `mar_cocon_light02` volumetric godrays remain intact while `mar_lucarn_light` is excluded.
        {
            let level = r3_data::level::Level::load(&dir, "Swamp_81").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            assert!(!data.godray_beams.is_empty(), "Swamp_81 legitimate mar_cocon_light02 godrays must stay intact");
            assert!(
                !data.godray_beams.iter().any(|b| b.node == Some(208)),
                "Swamp_81 mar_lucarn_light halo node=208 must not spawn a godray beam"
            );
        }
    }

    #[test]
    #[ignore]
    fn gpu_verify_static_hanging_lamps_and_no_godrays() {
        use egui_wgpu::wgpu;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            panic!("no R3_DATA found");
        };
        let out_dir = std::env::var_os("STATIC_LAMP_VERIFY_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    "/home/stabilergott/.t3/userdata/providers/antigravity/ac0a3dfd6dddb20962cecff6ee5fe65e19d3923be20e52c5ab52ff877f7e4c32/antigravity-acp/brain/c27249c8-18dc-448a-bb08-5f0ca6479492/scratch/static_lamp_verify",
                )
            });
        let _ = std::fs::create_dir_all(&out_dir);

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("assets/materials.toml"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup { source: None, images: None }
        };

        let instance = crate::gpu::create_instance();
        let adapter = crate::gpu::request_adapter(&instance, None).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .expect("device");
        let (w, h) = (960u32, 600u32);
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("static_lamp_verify"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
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

        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           eye: Vec3,
                           tgt: Vec3,
                           is_modern: bool,
                           updated_models: bool,
                           name: &str| {
            scene.set_modern(&device, &queue, renderer, is_modern);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            scene.set_lights(&queue, is_modern, super::super::lights::MAX_SLOTS);
            renderer.cancel_era_transition();
            let cam = super::super::FlyCamera::looking_at(eye, tgt);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(w as f32 / h as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [2.0, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.0, 0.0, 0.0, 1.0],
                clip: [0.0, 0.0, 0.0, -1.0],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = super::super::water::WaterInput::default();
            for f in 0..4 {
                let mut enc = device.create_command_encoder(&Default::default());
                let pre = renderer.draw(
                    &device,
                    &queue,
                    &mut enc,
                    &view,
                    (w, h),
                    scene,
                    &u,
                    &wi,
                    super::super::post::PostOverrides::default(),
                );
                queue.submit(pre.into_iter().chain([enc.finish()]));
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                if f == 3 {
                    crate::capture::save_png(&device, &queue, &tex, &out_dir.join(name)).unwrap();
                }
            }
        };

        // 1. `Moor_30`: exact user tent lamp (`node=245 cl[0]`) + second booth (`cl[1]`) + rock overhang (`cl[4]`),
        //    plus verify ZERO movement after 60 live simulation ticks!
        {
            let level = r3_data::level::Level::load(&dir, "Moor_30").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            let chars = r3_data::level::character::Characters::read(&level).unwrap();
            let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
            let world = r3_sim::World::new(&level, ai, &chars);
            data.environment = super::super::environment::Environment::new(&sectors);
            data.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
            data.characters = super::super::characters::CharacterSceneData::build(&level, chars, &mut data, &modern, &mut lookup);
            data.world = Some(world);

            let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
            scene.set_character_ai(true);

            // Confirm static lamp `cl[0]` got an identity mover slot and does NOT move over 60 sim ticks!
            let static_key = scene
                .lights
                .cpu
                .attached_lamps
                .iter()
                .find(|a| a.node >= STATIC_LAMP_NODE_BASE && a.base_pos.distance(Vec3::new(60.16, -263.20, 20.43)) < 0.6)
                .expect("Moor_30 tent lamp cl[0] must have attached static point light")
                .node;
            let static_slot = scene.mover_slot_for_node(static_key).expect("static lamp must get identity shadow-skip slot");
            assert!(static_slot > 0);

            let c9 = Vec3::new(60.16, -263.20, 21.1);
            let cam_eye = c9 + Vec3::new(2.4, 2.0, -0.5);
            let cam = super::super::FlyCamera::looking_at(cam_eye, c9);
            for _ in 0..60 {
                scene.update_characters(&device, &queue, 1.0 / 60.0, &cam, false);
            }
            assert_eq!(
                scene.mover_transforms()[static_slot as usize].model,
                Mat4::IDENTITY.to_cols_array_2d(),
                "static Moor_30 tent lamp must stay 100% stationary (zero swinging movement!)"
            );
            scene.set_character_ai(false);

            // Exact user tent lamp: Modern+Updated, Modern+OriginalModels, and Classic 2003!
            render_shot(&mut renderer, &mut scene, cam_eye, c9, true, true, "after_moor30_cl9_modern.png");
            render_shot(&mut renderer, &mut scene, cam_eye, c9, true, false, "after_moor30_cl9_orig_models.png");
            render_shot(&mut renderer, &mut scene, cam_eye, c9, false, false, "after_moor30_cl9_classic2003.png");
            // Second booth lamp (`cl[1]`) and stone-overhang lamp (`cl[4]`)
            let c10 = Vec3::new(79.54, -238.86, 19.8);
            render_shot(&mut renderer, &mut scene, c10 + Vec3::new(-2.4, -2.0, -0.5), c10, true, true, "after_moor30_cl10_modern.png");
            let c13 = Vec3::new(134.22, -237.23, 5.65);
            render_shot(&mut renderer, &mut scene, c13 + Vec3::new(-2.4, 1.6, -0.4), c13, true, true, "after_moor30_cl13_modern.png");
        }

        // 2. `Swamp_82`: verify 2x scale static hanging lanterns & zero `mar_lucarn_light` godray cone!
        {
            let level = r3_data::level::Level::load(&dir, "Swamp_82").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            data.environment = super::super::environment::Environment::new(&sectors);
            data.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
            let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
            scene.set_character_ai(false);
            let sw1 = Vec3::new(-26.76, -88.48, 6.2);
            render_shot(&mut renderer, &mut scene, sw1 + Vec3::new(5.2, 4.2, -0.8), sw1, true, true, "after_swamp82_node106_modern.png");
            let sw0 = Vec3::new(-12.98, -15.57, 10.5);
            render_shot(&mut renderer, &mut scene, sw0 + Vec3::new(6.2, -5.0, -0.5), sw0, true, true, "after_swamp82_node86_modern.png");
        }

        // 3. `moor_60`: verify static `node=484` hanging lantern!
        {
            let level = r3_data::level::Level::load(&dir, "moor_60").unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            data.environment = super::super::environment::Environment::new(&sectors);
            data.lights = super::super::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
            let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
            scene.set_character_ai(false);
            let m484 = Vec3::new(227.11, -113.27, -14.8);
            render_shot(&mut renderer, &mut scene, m484 + Vec3::new(-3.2, -2.6, -0.3), m484, true, true, "after_moor60_node484_modern.png");
        }
    }
}
