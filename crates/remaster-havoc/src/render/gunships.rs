//! High-fidelity AAA Vehicles & Gunships Pack (`gunships`):
//! TWO iconic Rayman 3 Hoodlum scrap-metal & canvas hovering gunships, sculpted in
//! Blender 5.3 and Cycles OptiX 2048→1024 baked (DirectX `NEG_Y` tangent normals,
//! 32-spp raytraced local + global AO, MaterialCraft PBR roughness & metallic maps):
//!
//! 1. **Bay #106 — Armaguiddon Shuttle** (`Mic_mShuttleTower30`, Slot 0, `bones = 0`,
//!    `charact/razorfly01.gf` + `charact/shuttle01.gf`) —
//!    `assets/armaguiddon_shuttle.{obj,albedo.png,pbr.png}`:
//!    - Pointed riveted hammered-steel wedge-boat hull with crisp armored chine bumper rail,
//!      ribbed glowing amber prow headlight in a copper louver bezel, iconic two-flap draped
//!      olive-khaki canvas tarp with deep tension folds & chunky 3D crossed rawhide X-lacing,
//!      proud bolted centerline iron armor patch, perforated hammered copper dorsal & ventral
//!      vent plates, leather-coamed open cockpit with cowl pressure gauge, and twin ember-lit
//!      stern exhaust bells.
//!    - Twin bolted angled outrigger struts with clamped copper fuel lines feeding chunky
//!      hand-beaten bulbous side jet pods with woven steel wire-mesh front intake grilles,
//!      glowing warm-amber central turbine hubs, and glowing rear ember exhaust meshes.
//!    - Underside vertical bolted pylon, bulbous hammered-iron belly breech pod, and forward
//!      flared blunderbuss belly cannon with brass reinforcement hoops & glowing bore interior.
//!    - **Preserves Ubisoft's authentic 2003 Hoodlum Pilot** (`charact/shuttle01.gf` seated
//!      character component) cleanly smoothed via 2-iteration organic Loop subdivision and
//!      upgraded with `char_pbr` materials, gripping the remastered leather handlebars!
//!
//! 2. **Bay #107 — Armored Ship / Razorfly** (`Mic_mRazorFly`, Slot 0 ONLY, `bones = 14`,
//!    `charact/razorfly02.gf` + `charact/razorfly01.gf`) —
//!    `assets/razorfly_ship.{obj,albedo.png,pbr.png}`:
//!    - Cohesive hammered-iron, draped olive-canvas & riveted-copper hull matching `#106`,
//!      featuring Globox's wide open cockpit trough (zero clipping with `slot 2` Globox &
//!      `slot 5/26` Rayman!), sloped **hammered copper 5-gauge instrument dashboard** with
//!      3D pressure dials & glowing crimson indicator lamps, woven wire-mesh cockpit backrest,
//!      and stern turret pedestal crowned with a toothed brass azimuth swivel gear (`bone 0`).
//!    - **Showstopper Articulated Rear Gun Turret (`bones 1, 2, 3, 4`):** riveted hammered-iron
//!      turret breech sphere with brass elevation trunnions, top brass ring sight, and front
//!      copper gunner targeting dial (`bone 1`), twin articulated forged-steel & leather gunner
//!      grips aligned to Rayman's hands (`bones 2 & 3`), and a recoiling flared Hoodlum
//!      blunderbuss cannon barrel with brass barrel hoops & glowing bore (`bone 4`).
//!    - Twin articulated cockpit steering joysticks (`bones 5 & 6`), twin outrigger support
//!      struts (`bones 12 & 13`) & chunky bulbous wire-mesh jet pods (`bones 8 & 9`), plus the
//!      ventral bolted engine pylon (`bone 11`), hammered-iron propeller nacelle (`bone 10`),
//!      and **spinning 3-bladed weathered-cedar & stitched golden-ochre canvas windmill
//!      propeller** (`bone 7`)!
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::char_pbr;
use super::characters::{MeshPart, ReworkedCharPart, ReworkedCharacterMesh};
use super::hero_subdiv::{self, HeroSubdivPartInput, SubdivProfile};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- Bay #106: Armaguiddon Shuttle (`Mic_mShuttleTower30`, 0 bones) ---
const ARMAGUIDDON_SHUTTLE_OBJ: &str = include_str!("../../assets/armaguiddon_shuttle.obj");
const ARMAGUIDDON_SHUTTLE_ALBEDO_PNG: &[u8] =
    include_bytes!("../../assets/armaguiddon_shuttle_albedo.png");
const ARMAGUIDDON_SHUTTLE_PBR_PNG: &[u8] =
    include_bytes!("../../assets/armaguiddon_shuttle_pbr.png");
const ARMAGUIDDON_SHUTTLE_ALBEDO_TEX_PATH: &str = "procedural/armaguiddon_shuttle_albedo.gf";
const ARMAGUIDDON_SHUTTLE_PBR_TEX_PATH: &str = "procedural/armaguiddon_shuttle_pbr.gf";

// --- Bay #107: Armored Ship / Razorfly (`Mic_mRazorFly`, 14 bones) ---
const RAZORFLY_SHIP_OBJ: &str = include_str!("../../assets/razorfly_ship.obj");
const RAZORFLY_SHIP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razorfly_ship_albedo.png");
const RAZORFLY_SHIP_PBR_PNG: &[u8] = include_bytes!("../../assets/razorfly_ship_pbr.png");
const RAZORFLY_SHIP_ALBEDO_TEX_PATH: &str = "procedural/razorfly_ship_albedo.gf";
const RAZORFLY_SHIP_PBR_TEX_PATH: &str = "procedural/razorfly_ship_pbr.gf";

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<BakedObjPart>,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(10240);
    let mut parts: Vec<BakedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(BakedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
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
    ParsedBakedObj { positions, normals, uvs, parts }
}

fn parsed_armaguiddon_shuttle() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(ARMAGUIDDON_SHUTTLE_OBJ))
}

fn parsed_razorfly_ship() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZORFLY_SHIP_OBJ))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("gunships PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("gunships PNG size")];
    let info = reader.next_frame(&mut buf).expect("gunships PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected gunships PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn load_baked_atlas(albedo_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(albedo_png)])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png)])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_armaguiddon_shuttle_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(
            ARMAGUIDDON_SHUTTLE_ALBEDO_PNG,
            ARMAGUIDDON_SHUTTLE_PBR_PNG,
            "armaguiddon_shuttle",
        )
    })
}

fn baked_razorfly_ship_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(RAZORFLY_SHIP_ALBEDO_PNG, RAZORFLY_SHIP_PBR_PNG, "razorfly_ship")
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_armaguiddon_shuttle();
    let _ = parsed_razorfly_ship();
    let _ = baked_armaguiddon_shuttle_textures();
    let _ = baked_razorfly_ship_textures();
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost,
            normal_strength,
        })),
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

/// Extracts Ubisoft's authentic seated Hoodlum Pilot connected component (`max_z > 1.80`) from
/// `Mic_mShuttleTower30`'s `charact/shuttle01.gf` part, runs 2-iteration organic Loop subdivision,
/// upgrades its material with `char_pbr`, and appends it cleanly into the reworked shuttle mesh!
fn append_preserved_shuttle_pilot(
    orig_verts: &[Vec3],
    orig_parts: &[MeshPart],
    scene: &mut LevelSceneData,
    vertices: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    out_parts: &mut Vec<ReworkedCharPart>,
) {
    for op in orig_parts {
        let is_shuttle01 = scene
            .materials
            .get(op.material)
            .and_then(|m| m.layers.first())
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| t.path == "charact/shuttle01.gf");
        if !is_shuttle01 || op.corners.len() < 9 {
            continue;
        }

        // Partition this part's triangles by vertex connectivity so ONLY the seated Hoodlum Pilot
        // (comp[6], max_z ≈ +2.52) is preserved while hull/strut faces (max_z <= +1.31) are dropped.
        let mut adj: HashMap<u16, Vec<u16>> = HashMap::new();
        for tri in op.corners.chunks_exact(3) {
            let (a, b, c) = (tri[0].0, tri[1].0, tri[2].0);
            adj.entry(a).or_default().extend([b, c]);
            adj.entry(b).or_default().extend([a, c]);
            adj.entry(c).or_default().extend([a, b]);
        }
        let mut pilot_vert_set: HashMap<u16, u16> = HashMap::new();
        let mut visited: HashMap<u16, bool> = HashMap::new();
        let mut pilot_verts: Vec<Vec3> = Vec::new();
        for &start in adj.keys() {
            if visited.contains_key(&start) {
                continue;
            }
            let mut stack = vec![start];
            let mut comp = Vec::new();
            visited.insert(start, true);
            let mut max_z = f32::NEG_INFINITY;
            while let Some(u) = stack.pop() {
                comp.push(u);
                if let Some(&p) = orig_verts.get(u as usize) {
                    max_z = max_z.max(p.z);
                }
                if let Some(nbs) = adj.get(&u) {
                    for &nb in nbs {
                        if visited.insert(nb, true).is_none() {
                            stack.push(nb);
                        }
                    }
                }
            }
            if max_z > 1.80 {
                for vi in comp {
                    if let Some(&p) = orig_verts.get(vi as usize) {
                        let local_id = pilot_verts.len() as u16;
                        pilot_verts.push(p);
                        pilot_vert_set.insert(vi, local_id);
                    }
                }
            }
        }
        if pilot_verts.is_empty() {
            continue;
        }

        let mut pilot_corners: Vec<(u16, [f32; 2], [f32; 2])> = Vec::new();
        for tri in op.corners.chunks_exact(3) {
            if let (Some(&i0), Some(&i1), Some(&i2)) = (
                pilot_vert_set.get(&tri[0].0),
                pilot_vert_set.get(&tri[1].0),
                pilot_vert_set.get(&tri[2].0),
            ) {
                pilot_corners.push((i0, tri[0].1, tri[0].2));
                pilot_corners.push((i1, tri[1].1, tri[1].2));
                pilot_corners.push((i2, tri[2].1, tri[2].2));
            }
        }
        if pilot_corners.is_empty() {
            continue;
        }

        let pilot_mat = char_pbr::char_pbr_spec_for_texture("charact/shuttle01.gf")
            .and_then(|spec| char_pbr::register_char_pbr_material(op.material, &spec, scene))
            .unwrap_or(op.material);

        let empty_weights = vec![Vec::new(); pilot_verts.len()];
        let part_in = [HeroSubdivPartInput {
            material: pilot_mat,
            diffuse: op.diffuse,
            ambient: op.ambient,
            unlit_additive: op.unlit_additive,
            corners: &pilot_corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        }];
        let mat_ov = [pilot_mat];
        let hero_flags = [true];

        let base_off = vertices.len() as u32;
        if let Some(refined) = hero_subdiv::subdivide_hero_mesh_iters(
            &pilot_verts,
            &empty_weights,
            &part_in,
            &mat_ov,
            &hero_flags,
            None,
            2,
        ) {
            vertices.extend_from_slice(&refined.vertices);
            normals.extend_from_slice(&refined.normals);
            if let Some(rp) = refined.parts.into_iter().next() {
                let corners = rp
                    .corners
                    .into_iter()
                    .map(|(vi, uv0, _)| (base_off + vi as u32, uv0))
                    .collect();
                out_parts.push(ReworkedCharPart {
                    material: rp.material,
                    diffuse: rp.diffuse,
                    ambient: rp.ambient,
                    unlit_additive: rp.unlit_additive,
                    corners,
                    is_liquid_glass: false,
                });
            }
        } else {
            // Fallback: append un-subdivided pilot with area-weighted smooth normals
            let mut acc = vec![Vec3::ZERO; pilot_verts.len()];
            for tri in pilot_corners.chunks_exact(3) {
                let (p0, p1, p2) = (
                    pilot_verts[tri[0].0 as usize],
                    pilot_verts[tri[1].0 as usize],
                    pilot_verts[tri[2].0 as usize],
                );
                let n = (p1 - p0).cross(p2 - p0);
                for c in tri {
                    acc[c.0 as usize] += n;
                }
            }
            vertices.extend_from_slice(&pilot_verts);
            normals.extend(acc.into_iter().map(|n| n.normalize_or(Vec3::Z)));
            let corners =
                pilot_corners.into_iter().map(|(vi, uv0, _)| (base_off + vi as u32, uv0)).collect();
            out_parts.push(ReworkedCharPart {
                material: pilot_mat,
                diffuse: op.diffuse,
                ambient: op.ambient,
                unlit_additive: op.unlit_additive,
                corners,
                is_liquid_glass: false,
            });
        }
    }
}

/// Bay #106 — Armaguiddon Shuttle (`Mic_mShuttleTower30`, Slot 0, `bones = 0`,
/// `charact/razorfly01.gf` + `charact/shuttle01.gf`).
/// Replaces the 2003 gunship with our AAA Cycles-baked model while preserving Ubisoft's
/// authentic seated Hoodlum Pilot (2-iter organic Loop smoothed + `char_pbr` upgraded).
pub(super) fn try_build_armaguiddon_shuttle_rework(
    orig_mesh: &Mesh,
    orig_verts: &[Vec3],
    orig_parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 300 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 5.5 || sz.x > 10.5 || sz.y < 3.5 || sz.y > 7.5 || sz.z < 3.5 || sz.z > 7.0 {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        ARMAGUIDDON_SHUTTLE_ALBEDO_TEX_PATH,
        ARMAGUIDDON_SHUTTLE_PBR_TEX_PATH,
        baked_armaguiddon_shuttle_textures(),
        1.45,
        1.22,
    );
    let parsed = parsed_armaguiddon_shuttle();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 2048);
    let mut normals = Vec::with_capacity(total_tris + 2048);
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

    let mut out_parts = vec![ReworkedCharPart {
        material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners,
        is_liquid_glass: false,
    }];

    append_preserved_shuttle_pilot(
        orig_verts,
        orig_parts,
        scene,
        &mut vertices,
        &mut normals,
        &mut out_parts,
    );

    Some(ReworkedCharacterMesh { vertices, normals, weights: Vec::new(), parts: out_parts })
}

fn razorfly_bone_for_part(name: &str) -> u8 {
    match name {
        "b00_hull" => 0,
        "b01_turret_housing" => 1,
        "b02_turret_handle_l" => 2,
        "b03_turret_handle_r" => 3,
        "b04_turret_barrel" => 4,
        "b05_front_handle_r" => 5,
        "b06_front_handle_l" => 6,
        "b07_ventral_prop" => 7,
        "b08_pod_r" => 8,
        "b09_pod_l" => 9,
        "b10_ventral_pod" => 10,
        "b11_ventral_strut" => 11,
        "b12_strut_r" => 12,
        "b13_strut_l" => 13,
        _ => {
            // Fallback parse for `bNN_*` naming convention
            name.strip_prefix('b')
                .and_then(|s| s.get(..2))
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|&b| b < 14)
                .unwrap_or(0)
        }
    }
}

/// Bay #107 — Armored Ship / Razorfly (`Mic_mRazorFly`, Slot 0 ONLY, `bones = 14`,
/// `charact/razorfly02.gf` + `charact/razorfly01.gf`).
/// Maps all 14 rigid bone sub-parts 1:1 (hull, rear articulated turret housing + gunner
/// grips + recoiling blunderbuss barrel, front steering joysticks, spinning 3-bladed ventral
/// propeller + engine nacelle + pylon, and twin outrigger wing struts + bulbous jet pods).
pub(super) fn try_build_razorfly_ship_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 14 || orig_mesh.vertices.len() < 300 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 6.0 || sz.x > 11.5 || sz.y < 6.5 || sz.y > 12.0 || sz.z < 4.5 || sz.z > 9.0 {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        RAZORFLY_SHIP_ALBEDO_TEX_PATH,
        RAZORFLY_SHIP_PBR_TEX_PATH,
        baked_razorfly_ship_textures(),
        1.45,
        1.22,
    );
    let parsed = parsed_razorfly_ship();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let bone_idx = razorfly_bone_for_part(&part.name);
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((bone_idx, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    weights.push(vec![(bone_idx, 1.0)]);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gunships_baked_meshes_bones_and_atlases_valid() {
        let shuttle = parsed_armaguiddon_shuttle();
        let razorfly = parsed_razorfly_ship();

        let shuttle_tris: usize = shuttle.parts.iter().map(|p| p.tris.len()).sum();
        let razorfly_tris: usize = razorfly.parts.iter().map(|p| p.tris.len()).sum();
        assert!((2200..=3800).contains(&shuttle_tris), "armaguiddon_shuttle tris={shuttle_tris}");
        assert!((2600..=4400).contains(&razorfly_tris), "razorfly_ship tris={razorfly_tris}");
        assert!(!shuttle.uvs.is_empty() && !razorfly.uvs.is_empty());

        // Verify ALL 14 rigid bones (0..14) exist and are non-empty on razorfly_ship!
        let mut seen_bones = [false; 14];
        for p in &razorfly.parts {
            let b = razorfly_bone_for_part(&p.name) as usize;
            assert!(b < 14 && !p.tris.is_empty(), "invalid razorfly part {}", p.name);
            seen_bones[b] = true;
        }
        for (b, ok) in seen_bones.iter().enumerate() {
            assert!(*ok, "razorfly_ship missing bone[{b}] sub-part!");
        }

        // Verify rear turret (bone 1 + bone 4) and ventral propeller (bone 7) match 2003 bounds!
        let part_bounds = |name: &str| -> (Vec3, Vec3) {
            let p = razorfly.parts.iter().find(|p| p.name == name).expect(name);
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for tri in &p.tris {
                for &(vi, _, _) in tri {
                    let pos = razorfly.positions[vi];
                    lo = lo.min(pos);
                    hi = hi.max(pos);
                }
            }
            (lo, hi)
        };
        let (t1_lo, t1_hi) = part_bounds("b01_turret_housing");
        assert!(t1_lo.y > 2.0 && t1_hi.y < 3.65 && t1_lo.z > 0.35 && t1_hi.z < 1.95);
        let (t4_lo, t4_hi) = part_bounds("b04_turret_barrel");
        assert!(t4_lo.y > 3.0 && t4_hi.y < 4.35 && t4_lo.z > 0.95 && t4_hi.z < 1.95);
        let (p7_lo, p7_hi) = part_bounds("b07_ventral_prop");
        assert!(p7_lo.z < -4.0 && p7_hi.z > -1.3 && p7_hi.x > 1.35);

        // Verify 1024x1024 mip chains & non-blank PBR channels
        for (label, tex) in [
            ("shuttle", baked_armaguiddon_shuttle_textures()),
            ("razorfly", baked_razorfly_ship_textures()),
        ] {
            assert!(!tex.albedo_emissive_mips.is_empty(), "{label} missing albedo mips");
            assert!(!tex.normal_pbr_mips.is_empty(), "{label} missing pbr mips");
            assert_eq!(
                tex.albedo_emissive_mips[0].len(),
                (ATLAS_SIZE * ATLAS_SIZE * 4) as usize
            );
            assert_eq!(tex.normal_pbr_mips[0].len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        }
    }
}
