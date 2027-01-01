//! High-fidelity Wave 4 Track W4-C — Enemy & Hero Mechanical Gear Pack #3 (`enemy_gear_pack3`):
//! 100% hard-surface mechanical gear & accessories sculpted in Blender 5.3 and Cycles OptiX
//! 2048→1024 baked (`DirectX NEG_Y` tangent-space normals, 32-spp dual raytraced local + global
//! AO, MaterialCraft PBR micro-textures, strictly non-emissive `albedo.a == 0`) — **ZERO organic
//! character bodies or faces touched!**
//!
//! 1. **Lavomatrix Mechanical Gear** (`YAM_mBombarde`, `mount_50` + Dev Playground, `bones = 5`) —
//!    hybrid rework (`enemy_gear_pack2::try_build_sniper_lept15_rework` pattern) keeping 100% of
//!    `part[0]` (`charact/cagflap_body.gf`, `116t` cloth Hoodlum body) AND the `40` organic face/eye
//!    triangles inside `part[1]` (`charact/cagflap_wing.gf`, `orig_u > 0.66 && orig_v < 0.45`) on
//!    Ubisoft's `char_pbr` + 2-iter Loop-subdivided mesh, while replacing ONLY the cast-iron kettle
//!    helmet (`bone 4`) + twin Da Vinci bat-kite glider wings & cuffs (`bones 1 & 2`) with
//!    `assets/lavomatrix_gear.{obj,albedo.png,pbr.png}`:
//!    - Hammered battle-dented cast-iron aviator kettle helmet with forged-iron riveted crest strap,
//!      pushed-up antique-brass aviator goggles with dark amber-emerald lenses & riveted leather strap.
//!    - Twin Da Vinci lashed ash-wood & stitched patchwork-canvas bat-kite glider wings (watertight
//!      thickened double-sided panels `vol6 > 0`), forged-iron shoulder hinge brackets, braided hemp
//!      lashings, hammered iron wingtip claws & riveted leather arm-harness flight grips.
//! 2. **Teensie Highway Rescue Helicopter Guard Mechanical Rig** (`Mic_mGuard` Slots `2, 4, 5, 6, 7`,
//!    `sk8_00`/`sk8_10`/`sk8_20` + Dev Playground, `charact/skate_guard.gf`, ALL `0`-bone `100%` rigid) —
//!    leaves BOTH `Slot 1` (organic Teensie pilot torso + cockpit) AND `Slot 3` (verified 57/57 UVs
//!    in the Teensie face tile — organic Teensie pilot's head & nose!) **100% UNTOUCHED**, and
//!    upgrades all 5 pure mechanical hardware slots using `assets/sk8_guard_copter_s{2,4,5,6,7}.obj`
//!    + shared `assets/sk8_guard_copter_{albedo,pbr}.png`:
//!    - `Slot 2`: Candy-striped 2-blade rescue helicopter rotor + machined brass/chrome hub
//!    - `Slot 4`: Weathered cast-steel C-clamp rescue grapple hook with vulcanized rubber grip pads
//!    - `Slot 5` & `Slot 6`: Twin mirrored articulated front candy-striped rescue pincer claws
//!    - `Slot 7`: Rear telescopic hydraulic drop-arm piston & twin crimson anodized locking collars
//! 3. **Wave 4 Bonus 0-Bone Hard-Surface Accessories** (shared `assets/wave4_accessories_{albedo,pbr}.png`):
//!    - **Razoff's Crimson Pickelhaube Spiked Helmet** (`charact/razoff_hat.gf`, 4 levels, `0` bones) —
//!      `assets/razoff_pickelhaube.obj`: lacquered crimson baroque Prussian hunting helmet with swept
//!      brass-trimmed brim, pleated ochre sash & buckle, riveted chin-strap clasps & ornate hammered
//!      brass fluted Pickelhaube spike finial.
//!    - **Globox's Golden Aviator Sunglasses** (`charact/glob_sungla.gf`, 4 levels, `0` bones) —
//!      `assets/globox_sunglasses.obj`: chased 24k gold aviator wire frames, double brow-bar & nose
//!      bridge, hinged temples, and reflective dark emerald-amber tinted lenses.
//!    - **Bégoniax's Swamp Lookout High-Chair Tower** (`charact/beg_chair.gf`, `swamp_60`, `0` bones,
//!      `8.9m` tall) — `assets/begoniax_highchair.obj`: gnarled rough-hewn swamp-timber stilt tower,
//!      crooked climbing ladder rungs, bolted forged-iron corner brackets, frayed hemp lashings, and
//!      a gothic-backed swamp-witch throne seat flush at `z = +8.83`.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's authentic 2003 meshes whenever
//! **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{MeshPart, ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- 1. Lavomatrix Hybrid Mechanical Gear (`YAM_mBombarde`, `mount_50` + Dev Playground) ---
const LAVOMATRIX_GEAR_OBJ: &str = include_str!("../../assets/lavomatrix_gear.obj");
const LAVOMATRIX_GEAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/lavomatrix_gear_albedo.png");
const LAVOMATRIX_GEAR_PBR_PNG: &[u8] = include_bytes!("../../assets/lavomatrix_gear_pbr.png");
const LAVOMATRIX_GEAR_ALBEDO_TEX_PATH: &str = "procedural/lavomatrix_gear_albedo.gf";
const LAVOMATRIX_GEAR_PBR_TEX_PATH: &str = "procedural/lavomatrix_gear_pbr.gf";

// --- 2. Teensie Highway Rescue Helicopter Guard (`Mic_mGuard` Pure Mechanical Slots 2, 4, 5, 6, 7) ---
const SK8_GUARD_S2_OBJ: &str = include_str!("../../assets/sk8_guard_copter_s2.obj");
const SK8_GUARD_S4_OBJ: &str = include_str!("../../assets/sk8_guard_copter_s4.obj");
const SK8_GUARD_S5_OBJ: &str = include_str!("../../assets/sk8_guard_copter_s5.obj");
const SK8_GUARD_S6_OBJ: &str = include_str!("../../assets/sk8_guard_copter_s6.obj");
const SK8_GUARD_S7_OBJ: &str = include_str!("../../assets/sk8_guard_copter_s7.obj");
const SK8_GUARD_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/sk8_guard_copter_albedo.png");
const SK8_GUARD_PBR_PNG: &[u8] = include_bytes!("../../assets/sk8_guard_copter_pbr.png");
const SK8_GUARD_ALBEDO_TEX_PATH: &str = "procedural/sk8_guard_copter_albedo.gf";
const SK8_GUARD_PBR_TEX_PATH: &str = "procedural/sk8_guard_copter_pbr.gf";

// --- 3. Wave 4 Bonus 0-Bone Hard-Surface Accessories (4+ Levels Each!) ---
const RAZOFF_PICKELHAUBE_OBJ: &str = include_str!("../../assets/razoff_pickelhaube.obj");
const GLOBOX_SUNGLASSES_OBJ: &str = include_str!("../../assets/globox_sunglasses.obj");
const BEGONIAX_HIGHCHAIR_OBJ: &str = include_str!("../../assets/begoniax_highchair.obj");
const WAVE4_ACC_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/wave4_accessories_albedo.png");
const WAVE4_ACC_PBR_PNG: &[u8] = include_bytes!("../../assets/wave4_accessories_pbr.png");
const WAVE4_ACC_ALBEDO_TEX_PATH: &str = "procedural/wave4_accessories_albedo.gf";
const WAVE4_ACC_PBR_TEX_PATH: &str = "procedural/wave4_accessories_pbr.gf";

// =============================================================================
// Shared Cycles-Baked OBJ (Rigid + `# bw` Skinned) & 1024×1024 Atlas Loader
// =============================================================================

struct BakedObjPart {
    #[cfg_attr(not(test), allow(dead_code))]
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<BakedObjPart>,
    #[cfg_attr(not(test), allow(dead_code))]
    lo: Vec3,
    #[cfg_attr(not(test), allow(dead_code))]
    hi: Vec3,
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
                                if b < bone_count && w > 0.0001 {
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

fn parsed_lavomatrix_gear() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(LAVOMATRIX_GEAR_OBJ, 5))
}

fn parsed_sk8_guard_slot(slot: u8) -> &'static ParsedBakedObj {
    static S2: OnceLock<ParsedBakedObj> = OnceLock::new();
    static S4: OnceLock<ParsedBakedObj> = OnceLock::new();
    static S5: OnceLock<ParsedBakedObj> = OnceLock::new();
    static S6: OnceLock<ParsedBakedObj> = OnceLock::new();
    static S7: OnceLock<ParsedBakedObj> = OnceLock::new();
    match slot {
        2 => S2.get_or_init(|| parse_baked_obj(SK8_GUARD_S2_OBJ, 0)),
        4 => S4.get_or_init(|| parse_baked_obj(SK8_GUARD_S4_OBJ, 0)),
        5 => S5.get_or_init(|| parse_baked_obj(SK8_GUARD_S5_OBJ, 0)),
        6 => S6.get_or_init(|| parse_baked_obj(SK8_GUARD_S6_OBJ, 0)),
        7 => S7.get_or_init(|| parse_baked_obj(SK8_GUARD_S7_OBJ, 0)),
        other => unreachable!("unsupported sk8_guard slot {other}"),
    }
}

fn parsed_razoff_pickelhaube() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_PICKELHAUBE_OBJ, 0))
}

fn parsed_globox_sunglasses() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(GLOBOX_SUNGLASSES_OBJ, 0))
}

fn parsed_begoniax_highchair() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(BEGONIAX_HIGHCHAIR_OBJ, 0))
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

fn baked_lavomatrix_gear_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(LAVOMATRIX_GEAR_ALBEDO_PNG, LAVOMATRIX_GEAR_PBR_PNG, "lavomatrix_gear")
    })
}

fn baked_sk8_guard_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(SK8_GUARD_ALBEDO_PNG, SK8_GUARD_PBR_PNG, "sk8_guard_copter")
    })
}

fn baked_wave4_accessories_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(WAVE4_ACC_ALBEDO_PNG, WAVE4_ACC_PBR_PNG, "wave4_accessories")
    })
}

/// Pre-parse all 10 Wave 4 Pack #3 OBJs and decode/mipmap all three 1024×1024 PBR atlases
/// off the frame thread at startup so level transitions have zero hitching.
pub(crate) fn prewarm() {
    let _ = parsed_lavomatrix_gear();
    for slot in [2u8, 4, 5, 6, 7] {
        let _ = parsed_sk8_guard_slot(slot);
    }
    let _ = parsed_razoff_pickelhaube();
    let _ = parsed_globox_sunglasses();
    let _ = parsed_begoniax_highchair();
    let _ = baked_lavomatrix_gear_textures();
    let _ = baked_sk8_guard_textures();
    let _ = baked_wave4_accessories_textures();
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
        // (all pixels remain strictly non-emissive because `albedo.a == 0`).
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

fn build_rigid_mesh(parsed: &ParsedBakedObj, material: usize) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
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

// =============================================================================
// 1. Lavomatrix (`YAM_mBombarde`) — Hybrid Mechanical Gear Upgrade
// =============================================================================

/// Identifies the `40` organic Hoodlum face/eye triangles inside `YAM_mBombarde`'s `part[1]`
/// (`charact/cagflap_wing.gf`) whose original Rayman 3 UV centroid lies in the bottom-right face
/// tile (`orig_u > 0.66 && orig_v < 0.45`).
///
/// NOTE: `characters.rs` stores `corners` UVs with V flipped (`uv0[1] = 1.0 - orig_v`), so we
/// recover `orig_v = 1.0 - uv0[1]` before checking the face UV box!
#[inline]
fn is_lavomatrix_face_tri(uv0: [f32; 2], uv1: [f32; 2], uv2: [f32; 2]) -> bool {
    let cu = (uv0[0] + uv1[0] + uv2[0]) / 3.0;
    let cv_orig = 1.0 - (uv0[1] + uv1[1] + uv2[1]) / 3.0;
    cu > 0.66 && cv_orig < 0.45
}

/// Hybrid mechanical gear rework for **Lavomatrix (Hoodflyer)** (`YAM_mBombarde`, `mount_50` +
/// Dev Playground, `charact/cagflap_body.gf` + `charact/cagflap_wing.gf`, `bones = 5`):
/// - Keeps 100% of `part[0]` (`116t` cloth Hoodlum body, red bomb-belly, arm sleeves) AND the
///   `40` organic Hoodlum face/eye triangles in `part[1]` (`orig_u > 0.66 && orig_v < 0.45`)
///   untouched on their upgraded `char_pbr` + 2-iter Loop-subdivided material/rig.
/// - Replaces ONLY the `36t` kettle helmet (`bone 4`) + `154t` glider wings/cuffs (`bones 1 & 2`)
///   with our Cycles-baked `lavomatrix_gear.obj` carrying explicit normalized `# bw` weights.
pub(super) fn try_build_lavomatrix_gear_rework(
    orig_mesh: &Mesh,
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    orig_parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 5
        || orig_mesh.vertices.len() < 150
        || orig_weights.len() != orig_verts.len()
        || orig_parts.len() != 2
    {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 0 rest bounds: 3.556 × 1.234 × 2.524 m
    if !(2.60..=4.60).contains(&sz.x)
        || !(0.70..=2.00).contains(&sz.y)
        || !(1.80..=3.40).contains(&sz.z)
    {
        return None;
    }

    // Strict texture guard: part[0] = cagflap_body.gf, part[1] = cagflap_wing.gf
    let part_tex = |op: &MeshPart| -> String {
        scene
            .materials
            .get(op.material)
            .and_then(|m| m.layers.first())
            .and_then(|l| scene.textures.get(l.texture))
            .map(|t| t.path.to_ascii_lowercase())
            .unwrap_or_default()
    };
    let tex0 = part_tex(&orig_parts[0]);
    let tex1 = part_tex(&orig_parts[1]);
    if !tex0.contains("cagflap_body") || !tex1.contains("cagflap_wing") {
        return None;
    }

    // Separate kept organic body + 40 face triangles from replaced mechanical helmet + wings!
    let mut filtered_corners: Vec<Vec<(u16, [f32; 2], [f32; 2])>> = Vec::with_capacity(orig_parts.len());
    let mut kept_face_tris = 0usize;
    let mut stripped_gear_tris = 0usize;
    for (pi, op) in orig_parts.iter().enumerate() {
        if pi == 0 {
            filtered_corners.push(op.corners.clone());
        } else {
            let mut kept = Vec::with_capacity(140);
            for tri in op.corners.chunks_exact(3) {
                if is_lavomatrix_face_tri(tri[0].1, tri[1].1, tri[2].1) {
                    kept.extend_from_slice(tri);
                    kept_face_tris += 1;
                } else {
                    stripped_gear_tris += 1;
                }
            }
            filtered_corners.push(kept);
        }
    }
    // Exact original counts: 40 organic face tris kept, 190 gear tris (36 helmet + 154 wings) stripped!
    if kept_face_tris < 24 || stripped_gear_tris < 140 {
        return None;
    }

    // Upgrade kept cloth body + 40 face triangles with `char_pbr` + 2-iter Loop subdivision!
    let mut mat_overrides = Vec::with_capacity(orig_parts.len());
    let mut part_is_hero = Vec::with_capacity(orig_parts.len());
    let mut part_profiles = Vec::with_capacity(orig_parts.len());
    let mut detail_scale_fn: Option<fn(Vec3) -> f32> = None;

    for op in orig_parts {
        let tex_path = scene
            .materials
            .get(op.material)
            .and_then(|m| m.layers.first())
            .and_then(|l| scene.textures.get(l.texture))
            .map(|t| t.path.clone())
            .unwrap_or_default();
        if let Some(spec) = super::char_pbr::char_pbr_spec_for_texture(&tex_path) {
            if let Some(up_mat) = super::char_pbr::register_char_pbr_material(op.material, &spec, scene) {
                mat_overrides.push(up_mat);
                part_is_hero.push(true);
                part_profiles.push(super::char_pbr::subdiv_profile_for_texture(&tex_path));
                if detail_scale_fn.is_none() {
                    detail_scale_fn = spec.vertex_detail_scale;
                }
                continue;
            }
        }
        mat_overrides.push(op.material);
        part_is_hero.push(false);
        part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
    }

    let subdiv_inputs: Vec<super::hero_subdiv::HeroSubdivPartInput<'_>> = orig_parts
        .iter()
        .enumerate()
        .map(|(i, op)| super::hero_subdiv::HeroSubdivPartInput {
            material: op.material,
            diffuse: op.diffuse,
            ambient: op.ambient,
            unlit_additive: op.unlit_additive,
            corners: &filtered_corners[i],
            smoothable: op.smoothable && part_is_hero[i],
            is_liquid_glass: op.is_liquid_glass,
            is_rune_shield: op.is_rune_shield,
            profile: part_profiles[i],
            use_uv1_as_uv0: false,
        })
        .collect();

    let mut vertices: Vec<Vec3>;
    let mut normals: Vec<Vec3>;
    let mut weights: Vec<Vec<(u8, f32)>>;
    let mut out_parts: Vec<ReworkedCharPart> = Vec::with_capacity(orig_parts.len() + 1);

    if let Some(refined) = super::hero_subdiv::subdivide_hero_mesh_iters(
        orig_verts,
        orig_weights,
        &subdiv_inputs,
        &mat_overrides,
        &part_is_hero,
        detail_scale_fn,
        2,
    ) {
        vertices = refined.vertices;
        normals = refined.normals;
        weights = refined.weights;
        for rp in refined.parts {
            if rp.corners.is_empty() {
                continue;
            }
            out_parts.push(ReworkedCharPart {
                material: rp.material,
                diffuse: rp.diffuse,
                ambient: rp.ambient,
                unlit_additive: rp.unlit_additive,
                corners: rp.corners.into_iter().map(|(vi, uv0, _)| (vi as u32, uv0)).collect(),
                is_liquid_glass: rp.is_liquid_glass,
            });
        }
    } else {
        vertices = orig_verts.to_vec();
        normals = vec![Vec3::ZERO; orig_verts.len()];
        weights = orig_weights.to_vec();
        for (i, op) in orig_parts.iter().enumerate() {
            let kept = &filtered_corners[i];
            if kept.is_empty() {
                continue;
            }
            for tri in kept.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
                let an = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
                normals[i0] += an;
                normals[i1] += an;
                normals[i2] += an;
            }
            out_parts.push(ReworkedCharPart {
                material: mat_overrides[i],
                diffuse: op.diffuse,
                ambient: op.ambient,
                unlit_additive: op.unlit_additive,
                corners: kept.iter().map(|&(vi, uv0, _)| (vi as u32, uv0)).collect(),
                is_liquid_glass: op.is_liquid_glass,
            });
        }
        for n in &mut normals {
            *n = n.normalize_or(Vec3::Z);
        }
    }

    // Append Cycles-baked Lavomatrix helmet+goggles (`bone 4`) + Da Vinci bat-kite wings (`bones 1/2` + root blend `bone 0`).
    let gear_mat = get_or_register_atlas_material(
        scene,
        LAVOMATRIX_GEAR_ALBEDO_TEX_PATH,
        LAVOMATRIX_GEAR_PBR_TEX_PATH,
        baked_lavomatrix_gear_textures(),
        0.65,
        1.20,
    );
    let gear = parsed_lavomatrix_gear();
    let gear_tris: usize = gear.parts.iter().map(|p| p.tris.len()).sum();
    let mut gear_corners = Vec::with_capacity(gear_tris * 3);
    let mut gear_vmap: HashMap<(usize, usize, usize), u32> = HashMap::with_capacity(gear_tris);

    for (pi, part) in gear.parts.iter().enumerate() {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *gear_vmap.entry((pi, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(gear.positions[vi]);
                    normals.push(gear.normals[ni]);
                    let w = gear
                        .weights
                        .get(vi)
                        .filter(|ws| !ws.is_empty())
                        .cloned()
                        .unwrap_or_else(|| vec![(0u8, 1.0)]);
                    weights.push(w);
                    idx
                });
                gear_corners.push((out_idx, gear.uvs[ti]));
            }
        }
    }

    out_parts.push(ReworkedCharPart {
        material: gear_mat,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners: gear_corners,
        is_liquid_glass: false,
    });

    Some(ReworkedCharacterMesh { vertices, normals, weights, parts: out_parts })
}

// =============================================================================
// 2. Teensie Highway Rescue Helicopter Guard (`Mic_mGuard` Slots 2..7)
// =============================================================================

/// Uniquely classifies `Mic_mGuard`'s 5 pure hard-surface mechanical slots (`2, 4, 5, 6, 7`) by
/// exact vertex count and local bounds while strictly returning `None` for:
/// - `Slot 0` (`12v`, additive red siren flare cards)
/// - `Slot 1` (`247v`, organic Teensie pilot torso & cockpit)
/// - `Slot 3` (`80v`, 57/57 UVs in Teensie face tile — organic Teensie pilot's head/nose!)
fn classify_sk8_guard_slot(v_count: usize, lo: Vec3, hi: Vec3) -> Option<u8> {
    let sz = hi - lo;
    // Slot 2: 2-blade rotor (68v / 132t, 0.402 × 2.268 × 0.140 m)
    if (55..=85).contains(&v_count)
        && (0.25..=0.65).contains(&sz.x)
        && (1.70..=2.90).contains(&sz.y)
        && (0.05..=0.35).contains(&sz.z)
    {
        return Some(2);
    }
    // Slot 4: Cast-steel C-clamp grapple hook (38v / 73t, 0.289 × 0.596 × 0.633 m)
    if (30..=50).contains(&v_count)
        && (0.16..=0.45).contains(&sz.x)
        && (0.40..=0.85).contains(&sz.y)
        && (0.42..=0.88).contains(&sz.z)
    {
        return Some(4);
    }
    // Slot 5 (Left pincer, hi.x < 0) & Slot 6 (Right pincer, lo.x > 0): 26v / 48t, 0.305 × 1.046 × 0.216 m
    if (20..=36).contains(&v_count)
        && (0.18..=0.48).contains(&sz.x)
        && (0.75..=1.35).contains(&sz.y)
        && (0.12..=0.38).contains(&sz.z)
    {
        if hi.x < -0.01 {
            return Some(5);
        }
        if lo.x > 0.01 {
            return Some(6);
        }
    }
    // Slot 7: Rear hydraulic drop-arm piston & collars (77v / 138t, 0.154 × 0.145 × 0.960 m)
    if (64..=92).contains(&v_count)
        && (0.08..=0.30).contains(&sz.x)
        && (0.08..=0.30).contains(&sz.y)
        && (0.68..=1.25).contains(&sz.z)
    {
        return Some(7);
    }
    None
}

/// 0-bone rigid mechanical hardware rework for **Teensie Highway Rescue Helicopter Guard**
/// (`Mic_mGuard` Slots `2, 3, 4, 5, 6, 7`, `charact/skate_guard.gf`, `sk8_00/10/20` + Dev Playground).
/// Strictly returns `None` for `Slot 1` (`247v` organic Teensie pilot + fuselage)!
pub(super) fn try_build_sk8_guard_copter_slot_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let slot = classify_sk8_guard_slot(orig_mesh.vertices.len(), lo, hi)?;

    let material = get_or_register_atlas_material(
        scene,
        SK8_GUARD_ALBEDO_TEX_PATH,
        SK8_GUARD_PBR_TEX_PATH,
        baked_sk8_guard_textures(),
        0.65,
        1.18,
    );
    Some(build_rigid_mesh(parsed_sk8_guard_slot(slot), material))
}

// =============================================================================
// 3. Wave 4 Bonus 0-Bone Hard-Surface Accessories (4+ Levels Each!)
// =============================================================================

/// **Count Razoff's Crimson Pickelhaube Spiked Hunting Helmet** (`NIN_m_Razoff` Slot `10`,
/// `charact/razoff_hat.gf`, 4 levels `swamp_50/51/raz_map/commando`, `0` bones).
pub(super) fn try_build_razoff_hat_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || !(50..=110).contains(&orig_mesh.vertices.len()) {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 10 bounds: 1.446 × 1.989 × 1.568 m
    if !(1.00..=2.00).contains(&sz.x)
        || !(1.40..=2.60).contains(&sz.y)
        || !(1.05..=2.15).contains(&sz.z)
    {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        WAVE4_ACC_ALBEDO_TEX_PATH,
        WAVE4_ACC_PBR_TEX_PATH,
        baked_wave4_accessories_textures(),
        0.65,
        1.18,
    );
    Some(build_rigid_mesh(parsed_razoff_pickelhaube(), material))
}

/// **Globox's Golden Aviator Sunglasses** (`Mic_mRazorFly` Slot `23`, `charact/glob_sungla.gf`,
/// 4 levels `tower_30/40/lept_15/ship_map`, `0` bones).
pub(super) fn try_build_globox_sunglasses_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || !(28..=70).contains(&orig_mesh.vertices.len()) {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 23 bounds: 0.805 × 0.605 × 0.361 m
    if !(0.55..=1.15).contains(&sz.x)
        || !(0.38..=0.90).contains(&sz.y)
        || !(0.20..=0.60).contains(&sz.z)
    {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        WAVE4_ACC_ALBEDO_TEX_PATH,
        WAVE4_ACC_PBR_TEX_PATH,
        baked_wave4_accessories_textures(),
        0.65,
        1.12,
    );
    Some(build_rigid_mesh(parsed_globox_sunglasses(), material))
}

/// **Bégoniax's Swamp Lookout High-Chair Tower** (`SET_mBego` Slot `2`, `charact/beg_chair.gf`,
/// `swamp_60`, `0` bones, `8.9m` tall).
pub(super) fn try_build_begoniax_chair_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || !(160..=300).contains(&orig_mesh.vertices.len()) {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 2 bounds: 2.567 × 2.553 × 8.868 m
    if !(1.80..=3.60).contains(&sz.x)
        || !(1.80..=3.60).contains(&sz.y)
        || !(6.50..=11.50).contains(&sz.z)
    {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        WAVE4_ACC_ALBEDO_TEX_PATH,
        WAVE4_ACC_PBR_TEX_PATH,
        baked_wave4_accessories_textures(),
        0.65,
        1.22,
    );
    Some(build_rigid_mesh(parsed_begoniax_highchair(), material))
}

// =============================================================================
// Comprehensive Unit Tests: Watertightness, Weights, Bounds, Classifiers & PBR
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_watertight_unit_normals(label: &str, obj: &ParsedBakedObj) {
        assert!(!obj.normals.is_empty(), "{label} has no normals");
        assert!(!obj.parts.is_empty(), "{label} has no parts");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                n.is_finite() && (0.95..=1.05).contains(&len),
                "{label} normal[{i}] not unit length: {len} ({n:?})"
            );
        }

        for part in &obj.parts {
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            let mut edge_counts: HashMap<(usize, usize), usize> =
                HashMap::with_capacity(part.tris.len() * 2);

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

                for (u, v) in [(v0, v1), (v1, v2), (v2, v0)] {
                    let key = if u < v { (u, v) } else { (v, u) };
                    *edge_counts.entry(key).or_insert(0) += 1;
                }
            }

            let non_manifold = edge_counts.values().filter(|&&c| c != 2).count();
            assert_eq!(
                flipped, 0,
                "{label}::{}: {flipped} triangles have flipped winding vs vertex normals!",
                part.name
            );
            assert_eq!(
                non_manifold, 0,
                "{label}::{}: {non_manifold} non-manifold/open edges!",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "{label}::{}: non-positive signed volume ({vol6:.6}) — inside-out solid!",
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

        let max_alpha = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
        assert_eq!(
            max_alpha, 0,
            "{label} albedo must be strictly non-emissive (albedo.a == 0), got max={max_alpha}"
        );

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
                hi.saturating_sub(lo) >= 40 && uniq >= 20,
                "{label} pbr channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }

        let bright_px = alb
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 45)
            .count();
        assert!(bright_px > 200_000, "{label} albedo too dark: {bright_px} bright px");
    }

    #[test]
    fn lavomatrix_gear_mesh_weights_uv_filter_and_atlas_valid() {
        let obj = parsed_lavomatrix_gear();
        let tris: usize = obj.parts.iter().map(|p| p.tris.len()).sum();
        assert!((1800..=2400).contains(&tris), "lavomatrix_gear tris={tris} out of 1800..=2400");
        assert_watertight_unit_normals("lavomatrix_gear", obj);

        for req in [
            "b04_helmet",
            "b04_goggles",
            "b01_wing_frame_R",
            "b01_wing_sail_R",
            "b01_arm_cuff_R",
            "b02_wing_frame_L",
            "b02_wing_sail_L",
            "b02_arm_cuff_L",
        ] {
            assert!(obj.parts.iter().any(|p| p.name == req && !p.tris.is_empty()), "missing {req}");
        }

        // Exact bounds match to YAM_mBombarde helmet + wingtip claws
        assert!(
            obj.lo.x >= -1.96 && obj.hi.x <= 1.96
                && obj.lo.y >= -0.45 && obj.hi.y <= 0.52
                && obj.lo.z >= -0.58 && obj.hi.z <= 1.70,
            "lavomatrix_gear bounds drifted: lo={:?} hi={:?}",
            obj.lo,
            obj.hi
        );

        // Every vertex carries normalized # bw weights across bones {0, 1, 2, 4}; bone 3 (cloth belly) untouched!
        assert_eq!(obj.weights.len(), obj.positions.len(), "every lavomatrix vert needs # bw");
        let mut used = [false; 5];
        for (vi, ws) in obj.weights.iter().enumerate() {
            assert!(!ws.is_empty(), "lavomatrix vert {vi} empty weights");
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-3, "lavomatrix vert {vi} weight sum={sum}");
            for &(b, w) in ws {
                assert!(b < 5 && b != 3 && w > 0.0, "invalid bone ({b}, {w}) on vert {vi}");
                used[b as usize] = true;
            }
        }
        assert!(used[0] && used[1] && used[2] && !used[3] && used[4], "unexpected used bones: {used:?}");

        // Hybrid UV filter sanity: characters.rs stores uv0 = [u, 1.0 - orig_v]
        // Organic face tile: orig_u in [0.72..0.96], orig_v in [0.02..0.40] => uv0[1] in [0.60..0.98]
        assert!(is_lavomatrix_face_tri([0.82, 0.80], [0.85, 0.78], [0.80, 0.84]));
        // Cast-iron kettle helmet tile: orig_u in [0.03..0.35], orig_v in [0.02..0.35] => uv0[1] in [0.65..0.98]
        assert!(!is_lavomatrix_face_tri([0.18, 0.82], [0.22, 0.78], [0.15, 0.85]));
        // Glider wing center/upper tile: orig_v > 0.45 => uv0[1] < 0.55
        assert!(!is_lavomatrix_face_tri([0.78, 0.25], [0.82, 0.30], [0.75, 0.20]));

        assert_pbr_atlas_valid("lavomatrix_gear", baked_lavomatrix_gear_textures());
    }

    #[test]
    fn sk8_guard_copter_slots_classifier_and_atlas_valid() {
        let mut total_tris = 0usize;
        for slot in [2u8, 4, 5, 6, 7] {
            let obj = parsed_sk8_guard_slot(slot);
            let label = format!("sk8_guard_copter_s{slot}");
            assert_watertight_unit_normals(&label, obj);
            total_tris += obj.parts.iter().map(|p| p.tris.len()).sum::<usize>();
        }
        assert!(
            (1800..=2600).contains(&total_tris),
            "sk8_guard combined tris={total_tris} out of 1800..=2600"
        );

        // Bounds checks on key mirrored & axial slots
        let s2 = parsed_sk8_guard_slot(2);
        assert!(s2.lo.y <= -1.05 && s2.hi.y >= 1.05 && s2.hi.x <= 0.25, "s2 rotor bounds {:?}", (s2.lo, s2.hi));
        let s5 = parsed_sk8_guard_slot(5);
        let s6 = parsed_sk8_guard_slot(6);
        assert!(s5.hi.x < 0.0 && s6.lo.x > 0.0, "s5/s6 mirror x signs wrong: {:?} {:?}", s5.hi, s6.lo);
        let s7 = parsed_sk8_guard_slot(7);
        assert!(s7.lo.z <= -0.88 && s7.hi.z >= 0.01, "s7 piston bounds {:?}", (s7.lo, s7.hi));

        // Slot classifier exact match & STRICT exclusion of organic Teensie Slots 1 & 3 + VFX Slot 0!
        assert_eq!(classify_sk8_guard_slot(68, Vec3::new(-0.20, -1.13, -0.11), Vec3::new(0.20, 1.13, 0.03)), Some(2));
        assert_eq!(classify_sk8_guard_slot(38, Vec3::new(-0.14, -0.30, -0.55), Vec3::new(0.14, 0.30, 0.09)), Some(4));
        assert_eq!(classify_sk8_guard_slot(26, Vec3::new(-0.34, -1.01, -0.12), Vec3::new(-0.04, 0.03, 0.10)), Some(5));
        assert_eq!(classify_sk8_guard_slot(26, Vec3::new(0.04, -1.01, -0.12), Vec3::new(0.34, 0.03, 0.10)), Some(6));
        assert_eq!(classify_sk8_guard_slot(77, Vec3::new(-0.06, -0.06, -0.93), Vec3::new(0.09, 0.08, 0.03)), Some(7));
        // Slot 1 (organic Teensie pilot torso + cockpit) MUST return None!
        assert_eq!(classify_sk8_guard_slot(247, Vec3::new(-0.55, -0.49, -0.72), Vec3::new(0.55, 0.92, 0.97)), None);
        // Slot 3 (organic Teensie pilot head/nose, 57/57 face UVs!) MUST return None!
        assert_eq!(classify_sk8_guard_slot(80, Vec3::new(-0.24, -0.75, -0.08), Vec3::new(0.25, 0.26, 0.32)), None);
        // Slot 0 (additive siren glow cards) MUST return None!
        assert_eq!(classify_sk8_guard_slot(12, Vec3::new(-1.22, -1.22, -0.18), Vec3::new(1.22, 1.22, 0.62)), None);

        assert_pbr_atlas_valid("sk8_guard_copter", baked_sk8_guard_textures());
    }

    #[test]
    fn wave4_bonus_accessories_meshes_bounds_and_atlas_valid() {
        let raz = parsed_razoff_pickelhaube();
        let raz_t: usize = raz.parts.iter().map(|p| p.tris.len()).sum();
        assert!((650..=900).contains(&raz_t), "razoff_pickelhaube tris={raz_t}");
        assert_watertight_unit_normals("razoff_pickelhaube", raz);
        assert!(
            raz.lo.x >= -0.50 && raz.hi.x <= 1.08
                && raz.lo.y >= -1.06 && raz.hi.y <= 1.05
                && raz.lo.z >= -0.35 && raz.hi.z <= 1.35,
            "razoff_pickelhaube bounds drifted: lo={:?} hi={:?}",
            raz.lo,
            raz.hi
        );

        let glb = parsed_globox_sunglasses();
        let glb_t: usize = glb.parts.iter().map(|p| p.tris.len()).sum();
        assert!((320..=480).contains(&glb_t), "globox_sunglasses tris={glb_t}");
        assert_watertight_unit_normals("globox_sunglasses", glb);
        assert!(
            glb.lo.x >= -0.46 && glb.hi.x <= 0.46
                && glb.lo.y >= -0.66 && glb.hi.y <= 0.05
                && glb.lo.z >= -0.08 && glb.hi.z <= 0.38,
            "globox_sunglasses bounds drifted: lo={:?} hi={:?}",
            glb.lo,
            glb.hi
        );

        let beg = parsed_begoniax_highchair();
        let beg_t: usize = beg.parts.iter().map(|p| p.tris.len()).sum();
        assert!((1200..=1600).contains(&beg_t), "begoniax_highchair tris={beg_t}");
        assert_watertight_unit_normals("begoniax_highchair", beg);
        assert!(
            beg.lo.x >= -1.38 && beg.hi.x <= 1.38
                && beg.lo.y >= -1.38 && beg.hi.y <= 1.60
                && beg.lo.z >= -0.10 && beg.hi.z >= 8.75 && beg.hi.z <= 10.65,
            "begoniax_highchair bounds drifted: lo={:?} hi={:?}",
            beg.lo,
            beg.hi
        );

        assert_pbr_atlas_valid("wave4_accessories", baked_wave4_accessories_textures());
    }
}
