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
    let parsed = parsed_oil_lamp_obj();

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
    let nmat = Mat3::from_mat4(fit).inverse().transpose();
    let mirror = fit.determinant() < 0.0;
    let order = if mirror { [0usize, 2, 1] } else { [0, 1, 2] };

    let start = scene.vertices.len() as u32;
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

                // Subtle local lantern-glow bounce & crevice shading:
                // - Inward-facing cage bar surfaces & hood underside catch warm amber glow
                //   from the oil flame; recessed burner collar & bottom foot get gentle AO.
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
}
