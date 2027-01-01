//! High-fidelity Wave 2 Hero Dynamic Props Pack (`hero_props_wave2`):
//! THREE iconic Rayman 3 campaign & Dev Playground dynamic props sculpted in
//! Blender 5.3 and Cycles OptiX 2048→1024 baked (`DirectX NEG_Y` tangent-space
//! normals, 32-spp dual raytraced local + global AO, physically-based roughness
//! and metallic maps):
//!
//! 1. **Rayman's Oversized Shoe Kart** (`Mic_mRayKart` / `Mic_mBadKart`, `fam = "kart"`,
//!    Slot `0`, `0` bones, `charact/rayman.gf` — `Moor_00`, `moor_60`, `Flash_20`,
//!    `Tower_10` + Dev Playground Props row) —
//!    `assets/shoe_kart.{obj,albedo.png,pbr.png}`:
//!    - Iconic Rayman 3 golden-yellow pebble-grain stitched leather sneaker upper with
//!      sculpted amber-orange spiral swirl appliqués on both flanks, white leather side
//!      trim stripes, stitched toe-cap seam, 5 pairs of brass eyelets with crossed woven
//!      cream athletic shoelaces & bow knot, plump padded white leather ankle collar rim,
//!      recessed dark-plum quilted kart cockpit seat cushion, thick cream-white vulcanized
//!      rubber foxing bumper & raised heel spoiler, twin chrome-bezeled glossy ruby-red
//!      fender taillights, brushed-aluminum 3-slat rear heel exhaust/vent louver grille,
//!      and authentic dark-grey molded rubber horizontal ribbed tread sole.
//!    - Triple-guarded matcher (`fam == "kart"` / `RayKart` / `BadKart`, `bones == 0`,
//!      exact Slot 0 bbox & explicit negative guard against `rayman`/`ray_cine`/`poing`)
//!      so Rayman himself is NEVER matched.
//!
//! 2. **Slapdash Mechanical Slap-Paddle** (`ODA_mBaffeSimple` / `ODA_mCagProj` Slot `1`
//!    [`3` bones] + `SET_mCeloche` / `Mic_mCelocheCine` Slot `2` [`0` bones],
//!    `charact/cagbaffe_baffe.gf` — 16 campaign levels / 70 instances + Dev Playground) —
//!    `assets/slapdash_paddle.{obj,albedo.png,pbr.png}`:
//!    - `bone 0`: Hand-hewn gnarled dark oak shaft with forged rusted-iron butt ferrule,
//!      spiral-wrapped worn dark leather grip bound with whipped hemp cord collars,
//!      riveted iron reinforcement splint straps with brass carriage bolts, coiled
//!      forged-steel torsion spring collar, and the iconic two-tier hammered & riveted
//!      antique-brass flared wrist funnel cuff.
//!    - `bone 2` ↔ `bone 1`: Oversized cupped Hoodlum slapping mitten with vibrant
//!      crimson-red woven burlap back, warm unbleached cream canvas palm with radiating
//!      tension creases, chunky sculpted `-X` slapping thumb (`bone 2`), flexing curled
//!      upper slapping fingers (`bone 1`), chunky 3D golden-hemp perimeter whip-stitches,
//!      and a studded leather knuckle reinforcement strap.
//!    - Supports BOTH the 3-bone skinned path (`ODA_mBaffeSimple` / `ODA_mCagProj` with
//!      smooth normalized `# bw` weights summing to 1.0) AND the 0-bone rigid path
//!      (`SET_mCeloche` Slot 2, cleanly scaled to exact original bounds).
//!
//! 3. **Razoff's Giant Forged Iron Padlock** (`ODA_mUglyThing` / `ODA_mUglyLocker`
//!    Slots `9, 10, 11`, `0` bones, `charact/raz_padlock.gf` — `Swamp_50` 18 instances +
//!    Dev Playground Creatures row) —
//!    `assets/razoff_padlock_{part0,part1,part2}.obj` + ONE shared 1024×1024 zero-overlap
//!    atlas `assets/razoff_padlock_{albedo,pbr}.png`:
//!    - `part0` (Slot `9`): Wall-mounted beveled gothic iron & tarnished pewter door hasp
//!      plate with forged D-ring staple loop and iconic domed slotted antique-brass lag bolts.
//!    - `part1` (Slot `10`): Heavy tapered trapezoidal hammered blackened wrought-iron
//!      padlock body with riveted corner reinforcement bands, top shackle-socket boss
//!      collars, aged verdigris-brass keyhole escutcheon, and deep 3D recessed keyhole.
//!    - `part2` (Slot `11`): Thick forged-steel arched shackle with brushed contact wear
//!      and riveted verdigris-brass locking collars preserving exact local pivots & staple
//!      interlock clearance.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
//! meshes whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::character::Characters;
use r3_data::level::geometry::{Mesh, Wrap};
use r3_data::level::memory::Ptr;
use r3_data::level::Level;

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- 1. Rayman's Oversized Shoe Kart (`Mic_mRayKart` / `Mic_mBadKart`, Slot 0) ---
const SHOE_KART_OBJ: &str = include_str!("../../assets/shoe_kart.obj");
const SHOE_KART_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/shoe_kart_albedo.png");
const SHOE_KART_PBR_PNG: &[u8] = include_bytes!("../../assets/shoe_kart_pbr.png");
const SHOE_KART_ALBEDO_TEX_PATH: &str = "procedural/shoe_kart_albedo.gf";
const SHOE_KART_PBR_TEX_PATH: &str = "procedural/shoe_kart_pbr.gf";

// --- 2. Slapdash Mechanical Slap-Paddle (`ODA_mBaffeSimple` Slot 1 / `SET_mCeloche` Slot 2) ---
const SLAPDASH_PADDLE_OBJ: &str = include_str!("../../assets/slapdash_paddle.obj");
const SLAPDASH_PADDLE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/slapdash_paddle_albedo.png");
const SLAPDASH_PADDLE_PBR_PNG: &[u8] = include_bytes!("../../assets/slapdash_paddle_pbr.png");
const SLAPDASH_PADDLE_ALBEDO_TEX_PATH: &str = "procedural/slapdash_paddle_albedo.gf";
const SLAPDASH_PADDLE_PBR_TEX_PATH: &str = "procedural/slapdash_paddle_pbr.gf";

// --- 3. Razoff's Giant Forged Iron Padlock (`ODA_mUglyThing` / `ODA_mUglyLocker` Slots 9-11) ---
const RAZOFF_PADLOCK_PART0_OBJ: &str = include_str!("../../assets/razoff_padlock_part0.obj");
const RAZOFF_PADLOCK_PART1_OBJ: &str = include_str!("../../assets/razoff_padlock_part1.obj");
const RAZOFF_PADLOCK_PART2_OBJ: &str = include_str!("../../assets/razoff_padlock_part2.obj");
const RAZOFF_PADLOCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razoff_padlock_albedo.png");
const RAZOFF_PADLOCK_PBR_PNG: &[u8] = include_bytes!("../../assets/razoff_padlock_pbr.png");
const RAZOFF_PADLOCK_ALBEDO_TEX_PATH: &str = "procedural/razoff_padlock_albedo.gf";
const RAZOFF_PADLOCK_PBR_TEX_PATH: &str = "procedural/razoff_padlock_pbr.gf";

// =============================================================================
// Shared Cycles-Baked OBJ (Rigid + `# bw` Skinned) & 1024×1024 Atlas Loader
// =============================================================================

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<BakedObjPart>,
    lo: Vec3,
    hi: Vec3,
}

fn fallback_bone_from_part_name(name: &str) -> u8 {
    if let Some(rest) = name.strip_prefix('b') {
        if let Some(digits) = rest.get(0..2) {
            if let Ok(b) = digits.parse::<u8>() {
                return b;
            }
        }
    }
    0
}

fn parse_baked_obj(src: &str, bone_count: u8) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(8192);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::new();
    let mut parts: Vec<BakedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if bone_count > 0 {
            if let Some(rest) = line.strip_prefix("# bw ") {
                let mut it = rest.split_whitespace();
                if let Some(vi) = it.next().and_then(|s| s.parse::<usize>().ok()) {
                    let mut ws: Vec<(u8, f32)> = Vec::new();
                    for pair in it {
                        if let Some((bs, ws_str)) = pair.split_once(':') {
                            if let (Ok(b), Ok(w)) = (bs.parse::<u8>(), ws_str.parse::<f32>()) {
                                if b < bone_count && w > 0.001 {
                                    ws.push((b, w));
                                }
                            }
                        }
                    }
                    if !ws.is_empty() {
                        let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
                        if sum > 0.0 {
                            for (_, w) in &mut ws {
                                *w /= sum;
                            }
                        }
                        ws.sort_by(|a, b| b.1.total_cmp(&a.1));
                        if vi >= weights.len() {
                            weights.resize_with(vi + 1, Vec::new);
                        }
                        weights[vi] = ws;
                    }
                }
                continue;
            }
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(BakedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
            cur = Some(parts.len() - 1);
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                let p = Vec3::new(x, y, z);
                lo = lo.min(p);
                hi = hi.max(p);
                positions.push(p);
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = cur else { continue };
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0
                    && vi <= positions.len()
                    && ti > 0
                    && ti <= uvs.len()
                    && ni > 0
                    && ni <= normals.len()
                {
                    fv.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    ParsedBakedObj { positions, normals, uvs, weights, parts, lo, hi }
}

fn parsed_shoe_kart() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(SHOE_KART_OBJ, 0))
}

fn parsed_slapdash_paddle() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(SLAPDASH_PADDLE_OBJ, 3))
}

fn parsed_razoff_padlock_part0() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_PADLOCK_PART0_OBJ, 0))
}

fn parsed_razoff_padlock_part1() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_PADLOCK_PART1_OBJ, 0))
}

fn parsed_razoff_padlock_part2() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_PADLOCK_PART2_OBJ, 0))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE, "{label} atlas width mismatch");
    assert_eq!(info.height, ATLAS_SIZE, "{label} atlas height mismatch");
    Image { width: info.width, height: info.height, rgba }
}

fn load_baked_atlas(albedo_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(albedo_png, label)])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png, label)])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_shoe_kart_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(SHOE_KART_ALBEDO_PNG, SHOE_KART_PBR_PNG, "shoe_kart"))
}

fn baked_slapdash_paddle_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(SLAPDASH_PADDLE_ALBEDO_PNG, SLAPDASH_PADDLE_PBR_PNG, "slapdash_paddle")
    })
}

fn baked_razoff_padlock_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(RAZOFF_PADLOCK_ALBEDO_PNG, RAZOFF_PADLOCK_PBR_PNG, "razoff_padlock")
    })
}

/// Pre-parse all Wave 2 Hero Dynamic Prop OBJs and decode/mipmap their 1024×1024 PBR atlases
/// off the frame thread at startup so level transitions have zero hitching.
pub(crate) fn prewarm() {
    let _ = parsed_shoe_kart();
    let _ = parsed_slapdash_paddle();
    let _ = parsed_razoff_padlock_part0();
    let _ = parsed_razoff_padlock_part1();
    let _ = parsed_razoff_padlock_part2();
    let _ = baked_shoe_kart_textures();
    let _ = baked_slapdash_paddle_textures();
    let _ = baked_razoff_padlock_textures();
}

fn get_or_register_atlas_material(
    scene: &mut LevelSceneData,
    alb_path: &str,
    pbr_path: &str,
    baked: &BakedAtlasTextures,
    emissive_boost: f32,
    normal_strength: f32,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: alb_path.into(),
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
        path: pbr_path.into(),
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

    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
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
        // `emissive_boost >= 0.5` is required by `level.wgsl::shade_pbr_character`
        // (non-emissive pixels stay strictly unlit because `albedo.a == 0`).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: emissive_boost.max(0.6),
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn mesh_bounds(orig_mesh: &Mesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &orig_mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn build_rigid_mesh(
    parsed: &ParsedBakedObj,
    material: usize,
    fit_bounds: Option<(Vec3, Vec3)>,
) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    let (scale, offset) = if let Some((dst_lo, dst_hi)) = fit_bounds {
        let src_sz = (parsed.hi - parsed.lo).max(Vec3::splat(1e-4));
        let dst_sz = dst_hi - dst_lo;
        let sc = dst_sz / src_sz;
        let off = dst_lo - parsed.lo * sc;
        (sc, off)
    } else {
        (Vec3::ONE, Vec3::ZERO)
    };
    let inv_scale = Vec3::new(
        if scale.x.abs() > 1e-4 { 1.0 / scale.x } else { 1.0 },
        if scale.y.abs() > 1e-4 { 1.0 / scale.y } else { 1.0 },
        if scale.z.abs() > 1e-4 { 1.0 / scale.z } else { 1.0 },
    );

    for part in &parsed.parts {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi] * scale + offset);
                    normals.push((parsed.normals[ni] * inv_scale).normalize_or(Vec3::Z));
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
    }

    ReworkedCharacterMesh {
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
    }
}

fn build_skinned_mesh(
    parsed: &ParsedBakedObj,
    bone_count: u8,
    material: usize,
) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for (pi, part) in parsed.parts.iter().enumerate() {
        let fb_bone = fallback_bone_from_part_name(&part.name).min(bone_count.saturating_sub(1));
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((pi, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    let w = parsed
                        .weights
                        .get(vi)
                        .filter(|ws| !ws.is_empty())
                        .cloned()
                        .unwrap_or_else(|| vec![(fb_bone, 1.0)]);
                    weights.push(w);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
    }

    ReworkedCharacterMesh {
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
    }
}

// =============================================================================
// 1. Rayman's Oversized Shoe Kart (`Mic_mRayKart` / `Mic_mBadKart`, Slot 0)
// =============================================================================

fn is_shoe_kart_mesh(mesh_ptr: Ptr, level: &Level, characters: &Characters) -> bool {
    let mut owned_by_kart = false;
    for ch in &characters.characters {
        let owns_mesh = ch.objects.iter().flatten().any(|e| e.mesh == mesh_ptr)
            || ch
                .object_tables
                .values()
                .any(|t| t.objects.iter().flatten().any(|e| e.mesh == mesh_ptr));
        if !owns_mesh {
            continue;
        }
        let info = level.scene.nodes.get(ch.node).and_then(|n| n.character.as_ref());
        let fam = info.and_then(|c| c.family.as_deref()).unwrap_or("");
        let model = info.and_then(|c| c.model.as_deref()).unwrap_or("");
        // Hard safety guard: NEVER accidentally replace any mesh owned by Rayman himself!
        if fam.eq_ignore_ascii_case("rayman")
            || fam.eq_ignore_ascii_case("ray_cine")
            || fam.eq_ignore_ascii_case("poing")
        {
            return false;
        }
        if fam.eq_ignore_ascii_case("kart")
            || model.contains("RayKart")
            || model.contains("BadKart")
        {
            owned_by_kart = true;
        }
    }
    owned_by_kart
}

/// Rayman's Oversized Shoe Kart (`Mic_mRayKart` / `Mic_mBadKart`, `fam == "kart"`,
/// Slot `0`, `0` bones, `charact/rayman.gf` in `Moor_00`, `moor_60`, `Flash_20`, `Tower_10`).
pub(super) fn try_replace_shoe_kart(
    mesh_ptr: Ptr,
    orig_mesh: &Mesh,
    bones: &[Mat4],
    level: &Level,
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || !(80..=200).contains(&orig_mesh.vertices.len()) {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    if !(0.35..=0.65).contains(&sz.x)
        || !(0.60..=0.95).contains(&sz.y)
        || !(0.22..=0.50).contains(&sz.z)
    {
        return None;
    }
    if !is_shoe_kart_mesh(mesh_ptr, level, characters) {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        SHOE_KART_ALBEDO_TEX_PATH,
        SHOE_KART_PBR_TEX_PATH,
        baked_shoe_kart_textures(),
        1.20,
        1.15,
    );
    Some(build_rigid_mesh(parsed_shoe_kart(), material, None))
}

// =============================================================================
// 2. Slapdash Mechanical Slap-Paddle (`charact/cagbaffe_baffe.gf`)
// =============================================================================

/// Slapdash Mechanical Slap-Paddle (`charact/cagbaffe_baffe.gf`):
/// - **3-bone skinned path** (`ODA_mBaffeSimple` / `ODA_mCagProj` Slot `1`): rigid shaft/cuff
///   on `bone 0` + smooth palm/thumb (`bone 2`) ↔ flexing slapping fingers (`bone 1`).
/// - **0-bone rigid path** (`SET_mCeloche` / `Mic_mCelocheCine` Slot `2`): cleanly scaled
///   to match Céloche's exact `orig_lo..orig_hi` bounds.
pub(super) fn try_replace_slapdash_paddle(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if orig_mesh.vertices.len() < 40 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    if !(0.95..=2.30).contains(&sz.x)
        || !(0.85..=2.10).contains(&sz.y)
        || !(3.60..=6.20).contains(&sz.z)
    {
        return None;
    }
    let parsed = parsed_slapdash_paddle();
    let material = get_or_register_atlas_material(
        scene,
        SLAPDASH_PADDLE_ALBEDO_TEX_PATH,
        SLAPDASH_PADDLE_PBR_TEX_PATH,
        baked_slapdash_paddle_textures(),
        0.65,
        1.18,
    );
    if bones.len() == 3 {
        Some(build_skinned_mesh(parsed, 3, material))
    } else if bones.is_empty() {
        Some(build_rigid_mesh(parsed, material, Some((lo, hi))))
    } else {
        None
    }
}

// =============================================================================
// 3. Razoff's Giant Forged Iron Padlock (`charact/raz_padlock.gf`, Slots 9-11)
// =============================================================================

/// Razoff's Giant Forged Iron Padlock (`ODA_mUglyThing` / `ODA_mUglyLocker` Slots `9, 10, 11`,
/// `0` bones, `charact/raz_padlock.gf` in `Swamp_50`), dispatching all 3 rigid sub-parts
/// cleanly by exact geometric bounding-box signature while sharing ONE 1024×1024 PBR atlas.
pub(super) fn try_replace_razoff_padlock(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 16 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;

    let parsed = if sz.z > 0.98 && sz.y > 0.40 && sz.x < 0.72 {
        // Slot 9: Wall-mounted beveled iron door hasp & D-staple loop (0.555 × 0.562 × 1.117)
        parsed_razoff_padlock_part0()
    } else if sz.x > 0.70 && sz.z > 0.72 && sz.y < 0.42 {
        // Slot 10: Heavy gothic forged-iron trapezoidal padlock body (0.823 × 0.308 × 0.910)
        parsed_razoff_padlock_part1()
    } else if sz.y < 0.26 && sz.z < 0.65 && sz.x > 0.45 && hi.x > 0.40 {
        // Slot 11: Thick forged-steel arched shackle (0.630 × 0.155 × 0.513)
        parsed_razoff_padlock_part2()
    } else {
        return None;
    };

    let material = get_or_register_atlas_material(
        scene,
        RAZOFF_PADLOCK_ALBEDO_TEX_PATH,
        RAZOFF_PADLOCK_PBR_TEX_PATH,
        baked_razoff_padlock_textures(),
        0.65,
        1.22,
    );
    Some(build_rigid_mesh(parsed, material, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_unit_normals(label: &str, obj: &ParsedBakedObj) {
        assert!(!obj.normals.is_empty(), "{label} has no normals");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                (0.95..=1.05).contains(&len),
                "{label} normal[{i}] not unit length: {len}"
            );
        }
        // Guard against inside-out / inverted solids that Cycles hides (double-sided)
        // but live Vulkan (`cull: true`) backface-culls!
        for part in &obj.parts {
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                let p0 = obj.positions[v0];
                let p1 = obj.positions[v1];
                let p2 = obj.positions[v2];
                let gn = (p1 - p0).cross(p2 - p0);
                let an = obj.normals[n0] + obj.normals[n1] + obj.normals[n2];
                if gn.dot(an) < -1e-6 {
                    flipped += 1;
                }
                let a = p0.as_dvec3();
                let b = p1.as_dvec3();
                let c = p2.as_dvec3();
                vol6 += a.dot(b.cross(c));
            }
            assert_eq!(
                flipped, 0,
                "{label}::{}: {flipped} triangles have flipped winding vs vertex normals!",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "{label}::{}: negative signed volume ({vol6:.6}) — inside-out solid will backface-cull in Vulkan!",
                part.name
            );
        }
    }

    fn assert_pbr_atlas_valid(label: &str, tex: &BakedAtlasTextures) {
        assert!(!tex.albedo_emissive_mips.is_empty(), "{label} empty albedo mips");
        assert!(!tex.normal_pbr_mips.is_empty(), "{label} empty pbr mips");
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        // Guard against blank/black/OOM bakes on EVERY PBR channel (Nx, Ny, Metallic, Roughness)
        for ch in 0..4 {
            let mut lo = 255u8;
            let mut hi = 0u8;
            let mut seen = [false; 256];
            for px in pbr.chunks_exact(4) {
                let v = px[ch];
                lo = lo.min(v);
                hi = hi.max(v);
                seen[v as usize] = true;
            }
            let uniq = seen.iter().filter(|&&b| b).count();
            assert!(
                hi.saturating_sub(lo) >= 40 && uniq >= 24,
                "{label} pbr channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }
        // Verify rich non-black albedo coverage
        let bright_px = alb
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 45)
            .count();
        assert!(bright_px > 200_000, "{label} albedo too dark: {bright_px} bright px");
    }

    #[test]
    fn wave2_hero_dynamic_props_meshes_weights_and_atlases_valid() {
        // 1. Shoe Kart
        let kart = parsed_shoe_kart();
        let kart_tris: usize = kart.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1400..=2600).contains(&kart_tris),
            "shoe_kart tri budget out of range: {kart_tris}"
        );
        assert_unit_normals("shoe_kart", kart);
        assert!(
            kart.lo.x >= -0.26 && kart.hi.x <= 0.26
                && kart.lo.y >= -0.39 && kart.hi.y <= 0.42
                && kart.lo.z >= -0.17 && kart.hi.z <= 0.21,
            "shoe_kart bounds drifted: lo={:?} hi={:?}",
            kart.lo,
            kart.hi
        );

        // 2. Slapdash Mechanical Slap-Paddle (3-bone skinned + 0-bone compatible)
        let paddle = parsed_slapdash_paddle();
        let paddle_tris: usize = paddle.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1100..=2000).contains(&paddle_tris),
            "slapdash_paddle tri budget out of range: {paddle_tris}"
        );
        assert_unit_normals("slapdash_paddle", paddle);
        assert_eq!(
            paddle.weights.len(),
            paddle.positions.len(),
            "every slapdash_paddle vertex must carry explicit 3-bone weights"
        );
        let mut used_bones = [false; 3];
        for (vi, ws) in paddle.weights.iter().enumerate() {
            assert!(!ws.is_empty(), "slapdash_paddle vert {vi} has empty weights");
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!(
                (sum - 1.0).abs() < 1e-3,
                "slapdash_paddle vert {vi} weight sum={sum} != 1.0"
            );
            for &(b, w) in ws {
                assert!(b < 3 && w > 0.0, "invalid bone weight ({b}, {w}) on vert {vi}");
                used_bones[b as usize] = true;
            }
        }
        assert!(
            used_bones.iter().all(|&u| u),
            "slapdash_paddle must weight all 3 bones, got {used_bones:?}"
        );

        // 3. Razoff's Giant Forged Iron Padlock (3 rigid parts, 1 shared atlas)
        let p0 = parsed_razoff_padlock_part0();
        let p1 = parsed_razoff_padlock_part1();
        let p2 = parsed_razoff_padlock_part2();
        let t0: usize = p0.parts.iter().map(|p| p.tris.len()).sum();
        let t1: usize = p1.parts.iter().map(|p| p.tris.len()).sum();
        let t2: usize = p2.parts.iter().map(|p| p.tris.len()).sum();
        let pad_total = t0 + t1 + t2;
        assert!(
            (950..=1800).contains(&pad_total),
            "razoff_padlock total tris out of range: {t0}+{t1}+{t2}={pad_total}"
        );
        assert_unit_normals("razoff_padlock_part0", p0);
        assert_unit_normals("razoff_padlock_part1", p1);
        assert_unit_normals("razoff_padlock_part2", p2);

        // Audit all 3 1024×1024 Cycles-baked PBR atlases
        assert_pbr_atlas_valid("shoe_kart", baked_shoe_kart_textures());
        assert_pbr_atlas_valid("slapdash_paddle", baked_slapdash_paddle_textures());
        assert_pbr_atlas_valid("razoff_padlock", baked_razoff_padlock_textures());
    }
}
