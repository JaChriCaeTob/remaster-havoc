//! High-fidelity Remastered Critters, Fairies, Piranhas & Swamp Bramble Pack (`critter_props`):
//! SIX iconic organic Rayman 3 world critters, magical fairies, aquatic predators, and swamp flora
//! sculpted in Blender 5.3 + Cycles OptiX 2048→1024 baked (512×512 for the Mini Piranha Swarm),
//! with smooth multi-bone `# bw` skinning transferred cleanly to match Ubisoft's exact skeletons:
//!
//! 1. **Swamp Thorny Bramble** (`ODA_mNewBramble` Slot 7, `charact/ronce_morph.gf`, 7 bones) —
//!    `assets/swamp_bramble.obj` + `assets/swamp_bramble_{albedo,pbr}.png` (`1024×1024`):
//!    gnarled twisting S-curved swamp briar spire with 5 fluted root buttresses, 24 sculpted
//!    curved 3D rose-briar thorns emerging from swollen dark-woody collar bases into rubbed
//!    bone-ivory tips, deeply fissured mahogany bark, and damp marsh moss in lower crevices.
//! 2. **Fairy Lum** (`NIN_m_FairyIntro` Slot 0, `charact/fairylum.gf`, 6 bones) —
//!    `assets/fairy_lum.obj` + `assets/fairy_lum_{albedo,pbr}.png` (`1024×1024`):
//!    adorable golden woodland sprite with flared pleated petal-skirt gown, radiant golden
//!    heart-star brooch, smooth sculpted pixie hood with twin golden hair wisps, expressive
//!    sapphire eyes, and scalloped veined golden fairy wings (`emissive_boost: 2.25`), keeping
//!    Ubisoft's original Slot 4 radial halo (`charact/fairylum_glow.gf`) glowing around her!
//! 3. **Luisane (Blue Forest Fairy Butterfly)** (`NIK_mLuisanes` Slot 0, `charact/luisanes.gf`, 0 bones) —
//!    `assets/luisane_butterfly.obj` + `assets/luisane_butterfly_{albedo,pbr}.png` (`1024×1024`):
//!    enchanting 3D sapphire-cobalt & luminous cyan fairy butterfly with buttery smooth 3D
//!    heart-curling filigree antennae & crystal orb tips, slender curved fairy abdomen, and
//!    cambered scalloped Morpho forewings & swallowtail hindwings with glowing cyan veins &
//!    eyespots (`emissive_boost: 2.40`).
//! 4. **Swamp Piranha** (`SET_mPiranhaSolo` Slot 0, `charact/piranha.gf`, 4 bones) —
//!    `assets/swamp_piranha.obj` + `assets/swamp_piranha_{albedo,pbr}.png` (`1024×1024`):
//!    pug-nosed ferocious predator with **real 3D sculpted interlocking razor teeth** (12 lower
//!    jaw fangs on `bone 2` + 9 upper jaw fangs on `bone 0`), sculpted overlapping iridescent
//!    metallic diamond fish scales, wet aquatic mucous sheen, fiery burnt-orange lips & wet
//!    crimson mouth/tongue, bulging crazed glossy white/red eyes, and 3D rayed dorsal & forked
//!    tail fins.
//! 5. **Mini Piranha Swarm** (`SET_mPiranhaBanc` Slot 0, `charact/piranhapeti.gf`, 15 bones) —
//!    `assets/mini_piranha_swarm.obj` + `assets/mini_piranha_swarm_{albedo,pbr}.png` (`512×512`):
//!    5 cleanly decimated 3D mini piranhas (still with chunky 3D geometric fangs!) derived from
//!    the sculpted Swamp Piranha, matched 1:1 onto Ubisoft's 5 rest-pose fish bounds with full
//!    15-bone (`5 × 3`: body+dorsal, lower jaw, tail) smooth skinning and emerald-teal grading.
//! 6. **Francesco** (`NIN_m_FrancescoGoUp` Slot 0, `charact/francesco.gf`, 6 bones) —
//!    `assets/francesco.obj` + `assets/francesco_{albedo,pbr}.png` (`1024×1024`):
//!    full 3D Moor toucan-ray gliding bird replacing Ubisoft's 44-tri 2D cards — sculpted
//!    curved golden toucan beak, crimson head with glossy sky-blue eyes, aerodynamic 7.38m
//!    3D cambered airfoil wings with layered sculpted primary feathers (`bones 2..5` smoothly
//!    multi-weighted), and a 3D pleated 5-tine scalloped crimson fan-tail with 5 gleaming 3D
//!    burnished-gold spherical finial orbs (`bone 1`).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

// --- Embedded Blender 5.3 Cycles-Baked Critter & Flora Assets ---
const SWAMP_BRAMBLE_OBJ: &str = include_str!("../../assets/swamp_bramble.obj");
const SWAMP_BRAMBLE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/swamp_bramble_albedo.png");
const SWAMP_BRAMBLE_PBR_PNG: &[u8] = include_bytes!("../../assets/swamp_bramble_pbr.png");
const SWAMP_BRAMBLE_ALBEDO_TEX_PATH: &str = "procedural/swamp_bramble_albedo.gf";
const SWAMP_BRAMBLE_PBR_TEX_PATH: &str = "procedural/swamp_bramble_pbr.gf";

const FAIRY_LUM_OBJ: &str = include_str!("../../assets/fairy_lum.obj");
const FAIRY_LUM_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/fairy_lum_albedo.png");
const FAIRY_LUM_PBR_PNG: &[u8] = include_bytes!("../../assets/fairy_lum_pbr.png");
const FAIRY_LUM_ALBEDO_TEX_PATH: &str = "procedural/fairy_lum_albedo.gf";
const FAIRY_LUM_PBR_TEX_PATH: &str = "procedural/fairy_lum_pbr.gf";

const LUISANE_OBJ: &str = include_str!("../../assets/luisane_butterfly.obj");
const LUISANE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/luisane_butterfly_albedo.png");
const LUISANE_PBR_PNG: &[u8] = include_bytes!("../../assets/luisane_butterfly_pbr.png");
const LUISANE_ALBEDO_TEX_PATH: &str = "procedural/luisane_butterfly_albedo.gf";
const LUISANE_PBR_TEX_PATH: &str = "procedural/luisane_butterfly_pbr.gf";

const SWAMP_PIRANHA_OBJ: &str = include_str!("../../assets/swamp_piranha.obj");
const SWAMP_PIRANHA_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/swamp_piranha_albedo.png");
const SWAMP_PIRANHA_PBR_PNG: &[u8] = include_bytes!("../../assets/swamp_piranha_pbr.png");
const SWAMP_PIRANHA_ALBEDO_TEX_PATH: &str = "procedural/swamp_piranha_albedo.gf";
const SWAMP_PIRANHA_PBR_TEX_PATH: &str = "procedural/swamp_piranha_pbr.gf";

const MINI_PIRANHA_SWARM_OBJ: &str = include_str!("../../assets/mini_piranha_swarm.obj");
const MINI_PIRANHA_SWARM_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/mini_piranha_swarm_albedo.png");
const MINI_PIRANHA_SWARM_PBR_PNG: &[u8] = include_bytes!("../../assets/mini_piranha_swarm_pbr.png");
const MINI_PIRANHA_SWARM_ALBEDO_TEX_PATH: &str = "procedural/mini_piranha_swarm_albedo.gf";
const MINI_PIRANHA_SWARM_PBR_TEX_PATH: &str = "procedural/mini_piranha_swarm_pbr.gf";

const FRANCESCO_OBJ: &str = include_str!("../../assets/francesco.obj");
const FRANCESCO_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/francesco_albedo.png");
const FRANCESCO_PBR_PNG: &[u8] = include_bytes!("../../assets/francesco_pbr.png");
const FRANCESCO_ALBEDO_TEX_PATH: &str = "procedural/francesco_albedo.gf";
const FRANCESCO_PBR_TEX_PATH: &str = "procedural/francesco_pbr.gf";

struct WeightedObjPart {
    #[allow(dead_code)]
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedWeightedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    /// Empty for 0-bone rigid meshes; otherwise 1:1 with `positions` parsed from `# bw` comments.
    weights_per_v: Vec<Vec<(u8, f32)>>,
    parts: Vec<WeightedObjPart>,
}

fn parse_weighted_baked_obj(src: &str) -> ParsedWeightedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(8192);
    let mut parts: Vec<WeightedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut bw_map: HashMap<usize, Vec<(u8, f32)>> = HashMap::new();

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# bw ") {
            let mut toks = rest.split_whitespace();
            let Some(vi) = toks.next().and_then(|s| s.parse::<usize>().ok()) else {
                continue;
            };
            let mut pairs = Vec::with_capacity(4);
            let mut sum = 0.0f32;
            for tok in toks {
                let Some((b_str, w_str)) = tok.split_once(':') else {
                    continue;
                };
                if let (Ok(b), Ok(w)) = (b_str.parse::<u8>(), w_str.parse::<f32>()) {
                    if w > 1e-4 && w.is_finite() {
                        pairs.push((b, w));
                        sum += w;
                    }
                }
            }
            if !pairs.is_empty() && sum > 1e-4 {
                for (_, w) in &mut pairs {
                    *w /= sum;
                }
                bw_map.insert(vi, pairs);
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(WeightedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
            cur = Some(parts.len() - 1);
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

    let weights_per_v = if bw_map.is_empty() {
        Vec::new()
    } else {
        (0..positions.len())
            .map(|vi| bw_map.remove(&vi).unwrap_or_else(|| vec![(0u8, 1.0)]))
            .collect()
    };

    ParsedWeightedBakedObj { positions, normals, uvs, weights_per_v, parts }
}

fn parsed_swamp_bramble() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(SWAMP_BRAMBLE_OBJ))
}

fn parsed_fairy_lum() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(FAIRY_LUM_OBJ))
}

fn parsed_luisane_butterfly() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(LUISANE_OBJ))
}

fn parsed_swamp_piranha() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(SWAMP_PIRANHA_OBJ))
}

fn parsed_mini_piranha_swarm() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(MINI_PIRANHA_SWARM_OBJ))
}

fn parsed_francesco() -> &'static ParsedWeightedBakedObj {
    static CACHE: OnceLock<ParsedWeightedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_weighted_baked_obj(FRANCESCO_OBJ))
}

struct BakedAtlasTextures {
    width: u32,
    height: u32,
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], expected_size: u32, label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().expect("critter_props PNG buf size")];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, expected_size, "{label} width mismatch");
    assert_eq!(info.height, expected_size, "{label} height mismatch");
    Image { width: info.width, height: info.height, rgba }
}

fn load_baked_atlas(albedo_png: &[u8], pbr_png: &[u8], expected_size: u32, label: &str) -> BakedAtlasTextures {
    let img0 = decode_rgba_png(albedo_png, expected_size, label);
    let img1 = decode_rgba_png(pbr_png, expected_size, label);
    let td0 = TextureData::from_images(vec![img0])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![img1])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures {
        width: expected_size,
        height: expected_size,
        albedo_emissive_mips: td0.mips,
        normal_pbr_mips: td1.mips,
    }
}

fn baked_swamp_bramble_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(SWAMP_BRAMBLE_ALBEDO_PNG, SWAMP_BRAMBLE_PBR_PNG, 1024, "swamp_bramble"))
}

fn baked_fairy_lum_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(FAIRY_LUM_ALBEDO_PNG, FAIRY_LUM_PBR_PNG, 1024, "fairy_lum"))
}

fn baked_luisane_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(LUISANE_ALBEDO_PNG, LUISANE_PBR_PNG, 1024, "luisane_butterfly"))
}

fn baked_swamp_piranha_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(SWAMP_PIRANHA_ALBEDO_PNG, SWAMP_PIRANHA_PBR_PNG, 1024, "swamp_piranha"))
}

fn baked_mini_piranha_swarm_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(MINI_PIRANHA_SWARM_ALBEDO_PNG, MINI_PIRANHA_SWARM_PBR_PNG, 512, "mini_piranha_swarm")
    })
}

fn baked_francesco_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(FRANCESCO_ALBEDO_PNG, FRANCESCO_PBR_PNG, 1024, "francesco"))
}

/// Prewarms all 6 Cycles-baked OBJ meshes and decoded RGBA PBR atlases off the frame thread.
pub(crate) fn prewarm() {
    let _ = parsed_swamp_bramble();
    let _ = parsed_fairy_lum();
    let _ = parsed_luisane_butterfly();
    let _ = parsed_swamp_piranha();
    let _ = parsed_mini_piranha_swarm();
    let _ = parsed_francesco();
    let _ = baked_swamp_bramble_textures();
    let _ = baked_fairy_lum_textures();
    let _ = baked_luisane_textures();
    let _ = baked_swamp_piranha_textures();
    let _ = baked_mini_piranha_swarm_textures();
    let _ = baked_francesco_textures();
}

fn get_or_register_organic_material(
    scene: &mut LevelSceneData,
    alb_path: &str,
    pbr_path: &str,
    baked: &BakedAtlasTextures,
    look: PbrCharacterOrganicLook,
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
            width: baked.width,
            height: baked.height,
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
            width: baked.width,
            height: baked.height,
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
        modern: Some(ModernLook::PbrCharacterOrganic(look)),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn mesh_size(orig_mesh: &Mesh) -> Vec3 {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &orig_mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    hi - lo
}

fn build_reworked_mesh(parsed: &ParsedWeightedBakedObj, material: usize, max_bone: Option<u8>) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let skinned = max_bone.is_some() && !parsed.weights_per_v.is_empty();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = if skinned { Vec::with_capacity(total_tris + 16) } else { Vec::new() };
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    if skinned {
                        let limit = max_bone.unwrap();
                        let w: Vec<(u8, f32)> = parsed.weights_per_v[vi]
                            .iter()
                            .copied()
                            .map(|(b, wt)| (b.min(limit), wt))
                            .collect();
                        weights.push(w);
                    }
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

/// Bay #37 — Swamp Thorny Bramble (`ODA_mNewBramble` Slot 7, `charact/ronce_morph.gf`, `bones = 7`).
pub(super) fn try_build_swamp_bramble_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 7 || orig_mesh.vertices.len() < 40 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.z < 5.0 || sz.z > 14.0 || sz.x < 1.2 || sz.x > 4.5 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        SWAMP_BRAMBLE_ALBEDO_TEX_PATH,
        SWAMP_BRAMBLE_PBR_TEX_PATH,
        baked_swamp_bramble_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 0.65,
            normal_strength: 1.26,
            sss: 0.14,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_swamp_bramble(), material, Some(6)))
}

/// Bay #86 — Fairy Lum (`NIN_m_FairyIntro` Slot 0, `charact/fairylum.gf`, `bones = 6`).
/// Preserves Ubisoft's Slot 4 radial additive halo (`charact/fairylum_glow.gf`) untouched around her!
pub(super) fn try_build_fairy_lum_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 6 || orig_mesh.vertices.len() < 20 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 0.45 || sz.x > 2.2 || sz.z < 0.35 || sz.z > 1.8 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        FAIRY_LUM_ALBEDO_TEX_PATH,
        FAIRY_LUM_PBR_TEX_PATH,
        baked_fairy_lum_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 2.25,
            normal_strength: 1.18,
            sss: 0.65,
            sss_tint: [1.0, 0.72, 0.22],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_fairy_lum(), material, Some(5)))
}

/// Bay #87 — Luisane Blue Forest Fairy Butterfly (`NIK_mLuisanes` Slot 0, `charact/luisanes.gf`, `bones = 0`).
pub(super) fn try_build_luisane_butterfly_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 20 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 0.40 || sz.x > 2.0 || sz.z < 0.35 || sz.z > 1.6 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        LUISANE_ALBEDO_TEX_PATH,
        LUISANE_PBR_TEX_PATH,
        baked_luisane_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 2.40,
            normal_strength: 1.20,
            sss: 0.62,
            sss_tint: [0.16, 0.72, 1.0],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_luisane_butterfly(), material, None))
}

/// Bay #90 — Swamp Piranha with 3D Sculpted Razor Teeth (`SET_mPiranhaSolo` Slot 0, `charact/piranha.gf`, `bones = 4`).
pub(super) fn try_build_swamp_piranha_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 || orig_mesh.vertices.len() < 80 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.y < 1.5 || sz.y > 4.5 || sz.z < 1.2 || sz.z > 3.6 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        SWAMP_PIRANHA_ALBEDO_TEX_PATH,
        SWAMP_PIRANHA_PBR_TEX_PATH,
        baked_swamp_piranha_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 1.20,
            normal_strength: 1.28,
            sss: 0.25,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_swamp_piranha(), material, Some(3)))
}

/// Bay #91 — Mini Piranha Swarm (`SET_mPiranhaBanc` Slot 0, `charact/piranhapeti.gf`, `bones = 15` = 5 fish × 3 bones).
pub(super) fn try_build_mini_piranha_swarm_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 15 || orig_mesh.vertices.len() < 150 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.z < 1.5 || sz.z > 5.0 || sz.y < 0.45 || sz.y > 1.8 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        MINI_PIRANHA_SWARM_ALBEDO_TEX_PATH,
        MINI_PIRANHA_SWARM_PBR_TEX_PATH,
        baked_mini_piranha_swarm_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 1.20,
            normal_strength: 1.22,
            sss: 0.28,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_mini_piranha_swarm(), material, Some(14)))
}

/// Bay #102 — Francesco Moor Gliding Toucan-Bird (`NIN_m_FrancescoGoUp` Slot 0, `charact/francesco.gf`, `bones = 6`).
pub(super) fn try_build_francesco_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 6 || orig_mesh.vertices.len() < 20 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 4.0 || sz.x > 11.0 || sz.y < 1.5 || sz.y > 5.0 {
        return None;
    }
    let material = get_or_register_organic_material(
        scene,
        FRANCESCO_ALBEDO_TEX_PATH,
        FRANCESCO_PBR_TEX_PATH,
        baked_francesco_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 1.35,
            normal_strength: 1.24,
            sss: 0.42,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    Some(build_reworked_mesh(parsed_francesco(), material, Some(5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_mesh(
        label: &str,
        parsed: &ParsedWeightedBakedObj,
        tri_range: std::ops::RangeInclusive<usize>,
        expected_bones: Option<u8>,
    ) {
        let rw = build_reworked_mesh(parsed, 0, expected_bones.map(|n| n - 1));
        assert_eq!(rw.parts.len(), 1, "{label}: expected 1 draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            tri_range.contains(&tris),
            "{label}: tris={tris} outside expected {tri_range:?}"
        );
        assert_eq!(rw.vertices.len(), rw.normals.len());
        for &n in &rw.normals {
            assert!((n.length() - 1.0).abs() < 1e-2, "{label}: non-unit normal {n:?}");
        }
        for &(_, uv) in &rw.parts[0].corners {
            assert!(uv[0].is_finite() && uv[1].is_finite());
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]), "{label}: UV out of [0..1]: {uv:?}");
        }
        if let Some(bone_count) = expected_bones {
            assert_eq!(rw.weights.len(), rw.vertices.len(), "{label}: weights len mismatch");
            let mut used = vec![false; bone_count as usize];
            for ws in &rw.weights {
                assert!(!ws.is_empty(), "{label}: empty bone weights");
                let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
                assert!((sum - 1.0).abs() < 1e-2, "{label}: weight sum={sum}");
                for &(b, w) in ws {
                    assert!(b < bone_count, "{label}: bone {b} >= {bone_count}");
                    assert!(w > 0.0);
                    used[b as usize] = true;
                }
            }
            for (b, hit) in used.iter().enumerate() {
                assert!(*hit, "{label}: bone {b} has zero weighted vertices!");
            }
        } else {
            assert!(rw.weights.is_empty(), "{label}: rigid mesh must have empty weights");
        }
    }

    fn verify_atlas(label: &str, tex: &BakedAtlasTextures, expected_sz: u32, expect_emissive: bool) {
        assert_eq!(tex.width, expected_sz);
        assert_eq!(tex.height, expected_sz);
        let expected_bytes = (expected_sz * expected_sz * 4) as usize;
        assert_eq!(tex.albedo_emissive_mips[0].len(), expected_bytes);
        assert_eq!(tex.normal_pbr_mips[0].len(), expected_bytes);

        let a = &tex.albedo_emissive_mips[0];
        let p = &tex.normal_pbr_mips[0];
        let max_rgb = a.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).max().unwrap_or(0);
        let max_em = a.chunks_exact(4).map(|c| c[3]).max().unwrap_or(0);
        assert!(max_rgb > 120, "{label}: albedo too dark/blank (max={max_rgb})");
        if expect_emissive {
            assert!(max_em > 80, "{label}: expected emissive glow mask (max_em={max_em})");
        }
        let tilted_nm = p
            .chunks_exact(4)
            .filter(|c| (c[0] as i32 - 128).abs() > 14 || (c[1] as i32 - 128).abs() > 14)
            .count();
        let rough_min = p.chunks_exact(4).map(|c| c[3]).min().unwrap_or(255);
        let rough_max = p.chunks_exact(4).map(|c| c[3]).max().unwrap_or(0);
        assert!(tilted_nm > 1500, "{label}: baked normal map looks flat ({tilted_nm} tilted px)");
        assert!(rough_max > rough_min + 24, "{label}: roughness range too flat ({rough_min}..{rough_max})");
    }

    #[test]
    fn critter_props_all_six_meshes_and_atlases_valid() {
        prewarm();
        verify_mesh("swamp_bramble", parsed_swamp_bramble(), 1600..=3000, Some(7));
        verify_mesh("fairy_lum", parsed_fairy_lum(), 800..=2000, Some(6));
        verify_mesh("luisane_butterfly", parsed_luisane_butterfly(), 800..=2200, None);
        verify_mesh("swamp_piranha", parsed_swamp_piranha(), 1300..=2800, Some(4));
        verify_mesh("mini_piranha_swarm", parsed_mini_piranha_swarm(), 900..=4200, Some(15));
        verify_mesh("francesco", parsed_francesco(), 1400..=3000, Some(6));

        verify_atlas("swamp_bramble", baked_swamp_bramble_textures(), 1024, false);
        verify_atlas("fairy_lum", baked_fairy_lum_textures(), 1024, true);
        verify_atlas("luisane_butterfly", baked_luisane_textures(), 1024, true);
        verify_atlas("swamp_piranha", baked_swamp_piranha_textures(), 1024, true);
        verify_atlas("mini_piranha_swarm", baked_mini_piranha_swarm_textures(), 512, true);
        verify_atlas("francesco", baked_francesco_textures(), 1024, true);
    }
}
