# Remaster Havoc — AAA 3D Asset & Material Modeling Standard

This document codifies the mandatory quality bar and production workflow for all reworked 3D props, weapons, boss ordnance, vehicles, and world objects in **Remaster Havoc**.

**Reference Benchmark:** **Knaaren Bronze Gong** (`boss_props.rs`), **Céloche's Homing Torpedo** (`celoche_torpedo`), **Golden Teensie Crown Key** (`golden_key`), **Summit Mountain Storm Lantern** (`mountain_lantern`), **Mansion Gothic Floor Candelabra** (`mansion_candelabra`), **Rayman's Jet Funkyboard** (`funkyboard`), and **Organic Mushroom Giant Vortex Screw** (`vortex_screw`).

Every reworked asset **must** meet or exceed this standard. Primitive "blocky / Roblox-like" silhouettes, flat procedural sine-wave textures, or unbaked low-poly cages are strictly rejected.

---

## 1. Scope: Hard-Surface & Props vs. Characters

- **Characters & Enemies (Rayman, Globox, Murfy, André, Teensies, Hoodlums, Knaaren, Boss bodies):**
  - **Keep Ubisoft's authentic 2003 meshes** (with optional runtime Loop smoothing where appropriate) and upgrade them via runtime PBR materials, normal/bump maps, cloth sheen, skin + subsurface scattering (SSS), and metallic imperfections.
  - **Exception:** **Inorganic weapons, tools, and props held or worn by enemies/bosses** (e.g., sniper rifles, shields, pitchforks, cauldron hats, scepters, gongs, staves, blunderbusses, grenades) **and** standalone world props, vehicles, and small critters (Matuvu, Tribelle, Black Lum) get full high-fidelity 3D remastered models.
- **100% Optional & Toggleable:**
  - Every reworked model must toggle cleanly back to the authentic 2003 Ubisoft mesh whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.
  - Never alter gameplay collision bounds, platform landing heights (e.g., pin walkable decks flush to `orig_hi.z`), or animation bone rigs/pivots.

---

## 2. Mandatory Asset Creation Pipeline (High-Poly Sculpt -> Cycles Bake -> Lean Low-Poly)

Do **not** model tiny ornamental bolts, rivets, engravings, louvers, stitches, bark grain, or mushroom gills as dense runtime low-poly geometry. **Keep runtime low-poly meshes lean and bake surface richness into high-resolution normal, AO, roughness, and metallic maps.**

### Step 1: Reference & Dimension Match
1. Inspect the original 2003 mesh (`.obj` export from `r3-data`) and its original `.gf` texture(s) to preserve exact proportions, silhouettes, bounding box (`lo..hi`), pivot/origin, bone weights (if skinned), and iconic color/material language.
2. Note biome/level variants (e.g., `lan_pasdevis00.gf` Limestone vs. `wood_padvis.gf` Clearleaf Forest) and author dedicated per-biome atlases where the original game uses distinct materials.

### Step 2: Lean Low-Poly Mesh (`crates/remaster-havoc/assets/<prop>.obj`)
- **Author in Blender** (headless Python `bmesh` script via `flatpak run org.blender.Blender --background --python ...`) with clean, intentional, watertight silhouettes and smooth shading across curved surfaces + crisp bevels on hard edges.
- **Triangle budget:** Typically **700 – 3,000 triangles** per hero prop (1 draw call, single combined `.obj` with explicit `v`, `vt`, `vn`, and triangulated `f v/vt/vn`).
- **Organic silhouettes:** Organic props (mushrooms, plumes, foliage, carved ancient stone, worn timber) must feature genuine curvature, subtle asymmetry, and hand-crafted unevenness — never stiff flat CAD cylinders or straight architectural spokes where the original is organic.
- **Zero UV Overlaps & Zero Stretching:**
  - Unwrap cleanly in Blender with explicit non-overlapping UV islands (`0.01+` padding, `16 px` bake margin).
  - Never allow hidden internal closing faces or interior caps to overlap visible UV islands (omit hidden internal faces inside enclosed volumes, or verify zero UV island overlap).
  - Explicitly verify face normal orientation on open shells — never rely blindly on `recalc_face_normals` on an open shell.
  - Prioritize texel density on hero surfaces (front faces, carved reliefs, engravings, gills, decals).

### Step 3: High-Poly Sculpt & Physically-Based Material Authoring
- Sculpt a dedicated **High-Poly (HP)** counterpart (**20k – 120k triangles**) matching each LP sub-part 1:1 with real 3D physical relief:
  - Chamfers, beveled seams, recessed screw heads, carriage bolts, riveted straps, hammered metal dents, chipped stone bevels, wood plank gaps, rope/braid twists, chased metalwork, or organic mushroom *Lamellen* gills.
- Author rich **Blender Principled BSDF** materials per sub-material combining:
  - **MaterialCraft PBR micro-textures** (`crate_wood`, `metal_weathered`, `crate_wicker`, `crate_cork` box-projected via `ShaderNodeTexImage` with `projection = 'BOX'`) for authentic grain, wear, and surface imperfections.
  - **Multi-scale procedural detail** (Voronoi hammering/chisel marks, distorted noise wood/stone strata, oxidized verdigris, patina, moss, soot, edge scratches).
  - **Curvature edge-wear & crevice dirt** via `ShaderNodeNewGeometry.Pointiness` (bright rubbed metal/stone highlights on convex ridges) and `ShaderNodeAmbientOcclusion` (dark grime, rust, soot, or moss tucked into crevices).
  - **Physically plausible PBR ranges:**
    - Bare metals: `Metallic 0.78–0.96`, varied `Roughness 0.16–0.48` (polished crests vs. oxidized recesses).
    - Painted/enameled metal: `Metallic 0.05–0.25` on paint, rising to `0.85+` on chipped edges.
    - Wood, stone, fabric, organic mushroom/skin: `Metallic 0.00–0.06`, varied `Roughness 0.38–0.88`.

### Step 4: Per-Part Isolated 2048 -> 1024 Cycles Bake
- Bake via **Blender Cycles** (OptiX GPU when VRAM is available; automatic CPU + OpenImageDenoise fallback when VRAM is occupied):
  - Render at **2048×2048** (`BAKE_RES = 2048`) and 2× box-downsample to **1024×1024** (`FINAL_RES = 1024`) for crisp anti-aliased edges and zero aliasing shimmer.
  - Bake **per-part isolated** (`use_selected_to_active = True`, tuned `cage_extrusion` and `max_ray_distance` per sub-part) so closely spaced parts never bleed rays onto each other.
  - Bake **dual raytraced Ambient Occlusion** (32-sample local-distance AO + 32-sample global hemisphere AO) with all neighboring HP parts unhidden so real cross-part contact shadows bake cleanly into crevices.
  - **Exact Channel Packing & Polarity (MUST match `crates/remaster-havoc/src/render/level.wgsl`):**
    - `<prop>_albedo.png` (`1024×1024` RGBA8 sRGB): `RGB = Base Color × baked AO` (with emissive contribution where glowing), `A = emissive mask` (`0` on non-emissive surfaces).
    - `<prop>_pbr.png` (`1024×1024` RGBA8 Linear):
      - `R = Tangent Normal X` (`POS_X`)
      - `G = Tangent Normal Y` (**`NEG_Y` — DirectX tangent-space convention!** Matches `img_to_np` vertical flip + Rust OBJ loader storing `vt u v` as `[u, 1.0 - v]` and `level.wgsl`'s screen-derivative TBN basis!)
      - `B = Metallic` (`[0..1]`)
      - `A = Roughness` (`[0.08..0.96]`)
- **Critical Engine Guard (`level.wgsl::shade_pbr_character`):**
  - `emissive_boost <= 0.001` is reserved as an internal shader sentinel for `installed_albedo_mode`. Always set `emissive_boost >= 0.5` on baked PBR props (non-emissive pixels stay completely non-glowing because `albedo.a == 0`).

### Step 5: Mandatory Dual Visual Verification & Self-Critique
**No asset is considered done until it passes BOTH visual inspections:**
1. **Cycles AgX Studio Renders (`768×768`):**
   - Render at least 3 angles (**Hero 3/4**, **Top/Detail Close-Up**, and **Underside/Back Close-Up**) using the **actual baked 1024×1024 PNG atlases** on the exported low-poly mesh (never render the high-poly mesh as your preview!).
   - Inspect every PNG image directly and verify: zero black baking artifacts, zero inverted normals, zero UV seams or stretched projections, crisp baked normal depth, realistic material contrast, and authentic silhouette.
2. **Live Vulkan Engine Render (`cargo test --release -p remaster-havoc <module> -- --nocapture --test-threads=1`):**
   - Render the prop inside **Remaster Havoc's live Vulkan Dev Playground** (Modern vs. Classic 2003 side-by-side) and inspect the resulting screenshots!
   - Confirm exact world-space alignment, lighting/specular response, normal polarity (highlights catch light on the correct bevel side!), and zero regressions on neighboring bays.
   - Always audit baked `*_pbr.png` channel min/max/unique values so blank roughness/metallic bakes (e.g., from GPU OOM) can never slip through.

---

## 3. Code & Repository Hygiene

- **Dedicated 1024×1024 atlases for hero props:** Never cram multiple unrelated hero props onto one low-res shared atlas when doing so blurs detail.
- **Prewarming:** Register every new prop's `prewarm()` hook in `crates/remaster-havoc/src/render/mod.rs` so OBJ parsing and PNG mipmap decoding happen off the frame thread at startup with zero level-transition stutter.
- **Clean up obsolete sources:** Delete superseded `.sculta` or legacy combined atlas PNGs whenever a prop is promoted to a Blender Cycles-baked asset.
- **Vulkan GPU tests:** Always pass `--test-threads=1` when running `remaster-havoc` tests so headless Vulkan adapters do not contend across parallel tests.

---

## 4. Future Backlog

- **Full-Game Mesh Rework Discovery Pass:** Sweep all 61 levels (both static IPOs / 2D alpha props like grates/ropes/chains/fences/signs and dynamic character/world props across every world) to identify high-impact meshes that are strong candidates for reworking via our AAA modeling, Cycles-baked PBR material, or procedural shader pipeline (following the gong / torpedo / storm lantern / 3D grate / 3D rope net standard while keeping poly budgets lean and Classic 2003 / Original Models 100% toggleable).
