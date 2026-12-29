//! The levels' point lights as real lights.
//!
//! The levels' geometry has its lighting baked into vertex colours (radiosity
//! that already includes these lights), so on their own they are only a
//! starting point. Here every point light (spherical, hotspot and type 7
//! lights) also shines on the level at draw time, per pixel, with a normal
//! from the surface: it lights the walls and floors around it, and the
//! nearest few cast shadows (`light_pass.rs`).
//!
//! A level has hundreds to a couple of thousand of them, most reaching only a
//! few units. They are put in a grid of cells once, when the level loads; the
//! level shader looks up the cell of the pixel and loops over the lights in
//! it. Nothing is chosen per frame except which lights get shadows.
//!
//! Like in the game a light belongs to its sector: it only lights what lies
//! inside the sector's box (fading out in the last units, as the boxes are
//! only roughly where rooms end). Lights that reach very far (the game puts
//! them in as sky fill, for characters) are left out: they would only brighten
//! everything evenly.

use std::collections::HashMap;

use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3};
use r3_data::level::sector::{LightKind, Sector};

/// Lights that reach farther (units) than this don't light the level
/// (character-only sky fill).
pub const MAX_RANGE: f32 = 40.0;
/// Static-geometry spherical lights (`object_lighted & 0x01`, such as the
/// vibrant `far = 44..77` disco tunnel lights in `sk8_00`/`sk8_10`/`sk8_20`)
/// are kept up to this radius so large glowing chambers stay richly lit.
pub const MAX_STATIC_RANGE: f32 = 80.0;
/// How wide the grid's cells are, in units (wider when the level is big).
const CELL: f32 = 4.0;
/// The grid has at most this many cells.
const MAX_CELLS: usize = 1_500_000;
/// A cell lists at most this many lights (the brightest).
pub const MAX_PER_CELL: usize = 24;

/// Lights that cast shadows at once, at most.
pub const MAX_SLOTS: usize = 12;
/// Transient real-time dynamic point lights (bomb explosion flashes, shockwaves,
/// boss shield impact flares) passed alongside shadow slots every frame.
pub const MAX_DYNAMIC_LIGHTS: usize = 4;
/// Width and height of one face of a light's shadow map, in texels.
pub const MAP_SIZE: u32 = 768;
/// Nearest distance a point light's shadow map sees (units).
pub const NEAR: f32 = 0.15;
/// A little more than 90°, so the soft edge of a shadow has room at a seam.
const FOV: f32 = 92.0 * std::f32::consts::PI / 180.0;
/// Lights farther from the eye than their own reach plus this get no shadow.
pub(crate) const SHADOW_REACH: f32 = 36.0;

/// How strongly the lights shine on the level.
pub const STRENGTH: f32 = 0.52;
/// The share of the baked light that stays: the lights add to it.
pub const BAKED_SHARE: f32 = 0.86;

/// A point light as the shader reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuLight {
    /// xyz: where, w: radius of full strength (`near`)
    pub position_near: [f32; 4],
    /// rgb: colour (can be above 1, or negative), w: reach (`far`)
    pub color_far: [f32; 4],
    /// xyz: low corner of its sector's box, w: intensity (0 off, 1 on)
    pub lo_intensity: [f32; 4],
    /// xyz: high corner of its sector's box
    pub hi: [f32; 4],
}

impl GpuLight {
    pub fn position(&self) -> Vec3 {
        Vec3::from_slice(&self.position_near[..3])
    }

    pub fn far(&self) -> f32 {
        self.color_far[3]
    }

    pub fn color(&self) -> Vec3 {
        Vec3::from_slice(&self.color_far[..3])
    }

    /// How bright it is: the strongest positive part of its colour.
    pub fn brightness(&self) -> f32 {
        self.color().max_element().max(0.0)
    }
}

/// The grid of cells that list the lights reaching them.
#[derive(Debug, Clone, Default)]
pub struct Grid {
    pub origin: Vec3,
    pub cell: f32,
    pub dims: [u32; 3],
    /// Per cell (x fastest, then y, then z): where its lights start in
    /// `indices`, and how many there are.
    pub cells: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
}

/// What building the lights left out or cut, for the log.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub lights: usize,
    /// Left out for reaching very far.
    pub too_far: usize,
    pub cells: usize,
    pub entries: usize,
    pub fullest_cell: usize,
    /// Cell entries dropped for exceeding [`MAX_PER_CELL`].
    pub cut: usize,
}

/// A point light rigidly attached to a swinging/moving scene node (e.g. hanging
/// `lande/lan_caglampe.gf` signpost oil lanterns in `moor_60` & `moor_30`).
#[derive(Debug, Clone, Copy)]
pub struct AttachedLampLight {
    pub light_idx: usize,
    pub node: r3_data::level::scene::NodeId,
    pub base_pos: Vec3,
}

#[derive(Debug, Clone, Default)]
pub struct LevelLights {
    pub lights: Vec<GpuLight>,
    pub grid: Grid,
    pub stats: Stats,
    /// Point lights that track a moving SPO's transform delta each frame.
    pub attached_lamps: Vec<AttachedLampLight>,
}

/// Packed in `GpuLight::hi[3]`: roaring fireplace / hearth / brazier / torch motion.
pub const FLAME_MOTION_FIRE: f32 = 1.0;
/// Packed in `GpuLight::hi[3]`: slower, gentler candle / candelabra / chandelier flicker.
pub const FLAME_MOTION_CANDLE: f32 = 2.0;
/// Packed in `GpuLight::hi[3]`: swinging hanging oil lantern attached to a moving SPO.
pub const FLAME_MOTION_SWING_LAMP: f32 = 3.0;

impl LevelLights {
    /// Returns true when at least one point light in this level is linked to a
    /// live flickering fire or candle flame.
    pub fn has_animated_flames(&self) -> bool {
        self.lights.iter().any(|l| l.hi[3] >= 0.5)
    }

    /// Evaluates organic multi-harmonic flame position sway & warm brightness
    /// flicker for a single point light at elapsed timestamp `time`.
    /// Static non-flame lights (`hi[3] < 0.5`) are returned bit-identically unchanged.
    #[inline]
    pub fn animated_light(base: GpuLight, index: usize, time: f32) -> GpuLight {
        let mode = base.hi[3];
        if mode < 0.5 || base.lo_intensity[3] <= 0.0 {
            return base;
        }
        let seed = (index as f32) * 3.713
            + base.position_near[0] * 0.43
            + base.position_near[1] * 0.71
            + base.position_near[2] * 0.29;
        let is_fire = mode < 1.5;
        let (dx, dy, dz, flare) = if is_fire {
            // Lively organic fire tongue dance: irregular multi-frequency sway + ember flare
            let dx = 0.16 * (time * 4.3 + seed).sin()
                + 0.085 * (time * 9.7 + seed * 1.73).sin()
                + 0.040 * (time * 15.1 + seed * 2.91).cos();
            let dy = 0.16 * (time * 3.9 + seed * 1.31).cos()
                + 0.085 * (time * 8.9 + seed * 2.27).sin()
                + 0.040 * (time * 14.3 + seed * 0.77).sin();
            let dz = 0.13 * (time * 5.6 + seed * 0.93).sin()
                + 0.065 * (time * 11.3 + seed * 1.89).cos();
            let flare = 0.11 * (time * 6.2 + seed * 1.13).sin()
                + 0.058 * (time * 13.7 + seed * 2.41).sin()
                + 0.028 * (time * 21.3 + seed * 0.53).cos();
            (dx, dy, dz, flare)
        } else {
            // Gentler, slower candle/candelabra flame breath (weaker amplitude & half frequency)
            let dx = 0.048 * (time * 2.1 + seed).sin() + 0.024 * (time * 4.7 + seed * 1.81).sin();
            let dy = 0.048 * (time * 1.9 + seed * 1.39).cos() + 0.024 * (time * 4.3 + seed * 2.19).sin();
            let dz = 0.032 * (time * 2.7 + seed * 0.83).sin() + 0.015 * (time * 5.5 + seed * 1.61).cos();
            let flare = 0.040 * (time * 3.1 + seed * 1.17).sin() + 0.020 * (time * 6.8 + seed * 2.47).sin();
            (dx, dy, dz, flare)
        };
        let lo = Vec3::from_slice(&base.lo_intensity[..3]) + Vec3::splat(0.25);
        let hi = Vec3::from_slice(&base.hi[..3]) - Vec3::splat(0.25);
        let p = (base.position() + Vec3::new(dx, dy, dz)).clamp(lo.min(hi), hi.max(lo));
        // Subtle warm color shift: flares brighten golden-yellow, dips deepen amber-orange.
        let r_mul = (1.0 + flare * 0.85).clamp(0.75, 1.25);
        let g_mul = (1.0 + flare * 1.05).clamp(0.70, 1.30);
        let b_mul = (1.0 + flare * 1.25).clamp(0.65, 1.35);
        let mut out = base;
        out.position_near[0] = p.x;
        out.position_near[1] = p.y;
        out.position_near[2] = p.z;
        out.color_far[0] = (base.color_far[0] * r_mul).max(0.0);
        out.color_far[1] = (base.color_far[1] * g_mul).max(0.0);
        out.color_far[2] = (base.color_far[2] * b_mul).max(0.0);
        out
    }

    /// Evaluates all point lights at elapsed timestamp `time` into `out`.
    pub fn eval_animated_into(&self, time: f32, out: &mut Vec<GpuLight>) {
        out.clear();
        out.extend(
            self.lights
                .iter()
                .enumerate()
                .map(|(i, &l)| Self::animated_light(l, i, time)),
        );
    }

    pub fn new(sectors: &[Sector]) -> LevelLights {
        let mut lights: Vec<GpuLight> = Vec::new();
        let mut by_ptr: HashMap<r3_data::level::memory::Ptr, usize> = HashMap::new();
        let mut too_far = 0;
        for s in sectors {
            // Skip virtual graphic/sky backdrop sectors (they duplicate real-room
            // lights, e.g. 82/83 duplicates in `Flash_20` sector 4 & 434 in `Wood_10`).
            if s.is_virtual {
                continue;
            }
            let (lo, hi) = (Vec3::from(s.border.0), Vec3::from(s.border.1));
            if !lo.cmple(hi).all() {
                continue;
            }
            // the sector's box is only roughly the room: a unit more
            let (s_lo, s_hi) = (lo - Vec3::ONE, hi + Vec3::ONE);
            for l in &s.lights {
                if !matches!(l.kind, LightKind::Spherical | LightKind::Hotspot | LightKind::Other(7)) {
                    continue;
                }
                let color = Vec3::new(l.color[0], l.color[1], l.color[2]).max(Vec3::ZERO);
                let far = l.far.max(l.near);
                // Skip zero and CPA subtractive (negative-RGB) shadow-blob lights
                // (e.g. `Swamp_50` stairwell/corner negative lights) which carve
                // pitch-black circular holes out of modern lit walls.
                if color.max_element() <= 0.001 || far < 0.1 {
                    continue;
                }
                let max_range = if l.object_lighted & 0x01 != 0 { MAX_STATIC_RANGE } else { MAX_RANGE };
                if far > max_range {
                    too_far += 1;
                    continue;
                }
                // Deduplicate CPA lights shared across adjacent real sectors by unioning
                // their sector boxes so overlapping doorways are never double-lit.
                if let Some(&idx) = by_ptr.get(&l.at) {
                    let g = &mut lights[idx];
                    g.lo_intensity[0] = g.lo_intensity[0].min(s_lo.x);
                    g.lo_intensity[1] = g.lo_intensity[1].min(s_lo.y);
                    g.lo_intensity[2] = g.lo_intensity[2].min(s_lo.z);
                    if l.on {
                        g.lo_intensity[3] = 1.0;
                    }
                    g.hi[0] = g.hi[0].max(s_hi.x);
                    g.hi[1] = g.hi[1].max(s_hi.y);
                    g.hi[2] = g.hi[2].max(s_hi.z);
                    continue;
                }
                let p = l.transform.position();
                by_ptr.insert(l.at, lights.len());
                lights.push(GpuLight {
                    // Cap overly flat CPA `near` plateaus (e.g. `near=8, far=10`) to `0.42 * far`
                    // so room fill lights fall off naturally instead of forming flat washout balls
                    // that erase nearby fireplace/chandelier shadows.
                    position_near: [p[0], p[1], p[2], l.near.max(0.0).min(far * 0.42)],
                    color_far: [color.x, color.y, color.z, far],
                    lo_intensity: [s_lo.x, s_lo.y, s_lo.z, if l.on { 1.0 } else { 0.0 }],
                    hi: [s_hi.x, s_hi.y, s_hi.z, 0.0],
                });
            }
        }
        // the brightest first: they are the ones a crowded cell keeps
        lights.sort_by(|a, b| b.brightness().total_cmp(&a.brightness()));
        let (grid, mut stats) = build_grid(&lights);
        stats.lights = lights.len();
        stats.too_far = too_far;
        LevelLights { lights, grid, stats, attached_lamps: Vec::new() }
    }

    /// Builds level point lights from CPA sectors and automatically aligns
    /// fire/hearth/brazier/chandelier point lights to their true volumetric
    /// flame sources (`data.flames`) across all levels, merging duplicate
    /// front-offset hearth lights so fireplace grates and cages cast crisp
    /// shadows, and synthesizing warm/cyan/green lights for unlit braziers.
    #[cfg(test)]
    pub fn new_with_flames(sectors: &[Sector], flames: &[super::flame::FlameInstance]) -> LevelLights {
        let mut ll = Self::new(sectors);
        ll.align_to_flames(flames, sectors);
        ll
    }

    /// Builds level point lights aligned to volumetric flames AND binds/synthesizes
    /// warm moving point lights for swinging hanging lanterns (`data.hanging_lamps`)
    /// so light & cast shadows glide seamlessly as lanterns swing in the wind.
    pub fn new_with_flames_and_lamps(
        sectors: &[Sector],
        flames: &[super::flame::FlameInstance],
        hanging_lamps: &[(r3_data::level::scene::NodeId, Vec3)],
    ) -> LevelLights {
        let mut ll = Self::new(sectors);
        ll.align_to_flames(flames, sectors);
        ll.attach_hanging_lamp_lights(hanging_lamps, sectors);
        ll
    }

    /// Snaps nearby warm point lights (or synthesizes warm lantern lights when none
    /// exist) directly onto each swinging hanging lantern's glowing glass globe and
    /// records its `NodeId` so `LightPass` transforms the light & shadow map live.
    pub fn attach_hanging_lamp_lights(
        &mut self,
        hanging_lamps: &[(r3_data::level::scene::NodeId, Vec3)],
        sectors: &[Sector],
    ) {
        if hanging_lamps.is_empty() {
            return;
        }
        let mut remove_mask = vec![false; self.lights.len()];
        let mut tagged: Vec<(GpuLight, Option<(r3_data::level::scene::NodeId, Vec3)>)> =
            self.lights.iter().map(|&l| (l, None)).collect();
        let mut synth: Vec<(GpuLight, Option<(r3_data::level::scene::NodeId, Vec3)>)> = Vec::new();

        for &(node, globe_pos) in hanging_lamps {
            let is_static_lamp = node >= super::factory_oil_lamp::STATIC_LAMP_NODE_BASE;
            let motion_mode = if is_static_lamp { 0.0 } else { FLAME_MOTION_SWING_LAMP };
            let mut matches: Vec<(usize, f32)> = Vec::new();
            for (li, &(l, ref att)) in tagged.iter().enumerate() {
                if remove_mask[li] || att.is_some() || l.lo_intensity[3] <= 0.0 || l.far() > 14.0 {
                    continue;
                }
                let c = l.color();
                // Warm orange/yellow lantern light check (R >= B).
                if c.x < c.z * 0.9 {
                    continue;
                }
                let d = l.position().distance(globe_pos);
                if d <= 2.9 {
                    matches.push((li, d));
                }
            }

            if !matches.is_empty() {
                let primary_idx = matches
                    .iter()
                    .copied()
                    .max_by(|&(ia, _), &(ib, _)| {
                        let sa = tagged[ia].0.far() * tagged[ia].0.brightness().max(0.2);
                        let sb = tagged[ib].0.far() * tagged[ib].0.brightness().max(0.2);
                        sa.total_cmp(&sb)
                    })
                    .unwrap()
                    .0;

                let mut col = tagged[primary_idx].0.color();
                let mut far = tagged[primary_idx].0.far();
                let mut lo = Vec3::from_slice(&tagged[primary_idx].0.lo_intensity[..3]);
                let mut hi = Vec3::from_slice(&tagged[primary_idx].0.hi[..3]);
                for &(other_idx, _) in &matches {
                    if other_idx == primary_idx {
                        continue;
                    }
                    let ol = tagged[other_idx].0;
                    col = col.max(ol.color());
                    far = far.max(ol.far());
                    lo = lo.min(Vec3::from_slice(&ol.lo_intensity[..3]));
                    hi = hi.max(Vec3::from_slice(&ol.hi[..3]));
                    remove_mask[other_idx] = true;
                }
                // Warm glowing oil-lantern reach large enough for crisp ground/signpost/tent shadows
                // and wide enough to keep every cell in the swing arc populated in the light grid.
                let far = far.max(7.8);
                let pad = Vec3::splat(3.0);
                lo = lo.min(globe_pos - pad);
                hi = hi.max(globe_pos + pad);
                let peak = col.max_element();
                if peak > 0.01 && peak < 1.35 {
                    col *= 1.35 / peak;
                }
                tagged[primary_idx].0 = GpuLight {
                    position_near: [globe_pos.x, globe_pos.y, globe_pos.z, 0.55],
                    color_far: [col.x, col.y, col.z, far],
                    lo_intensity: [lo.x, lo.y, lo.z, 1.0],
                    hi: [hi.x, hi.y, hi.z, motion_mode],
                };
                tagged[primary_idx].1 = Some((node, globe_pos));
            } else {
                // Hanging lantern with no nearby CPA point light (e.g. `moor_30`, `moor_60`, `Swamp_82`):
                // synthesize a tasteful warm oil-lantern light anchored dead-center inside its globe.
                let far = 7.8f32;
                let mut best_box: Option<(f32, Vec3, Vec3)> = None;
                for s in sectors {
                    if s.is_virtual {
                        continue;
                    }
                    let lo = Vec3::from(s.border.0) - Vec3::splat(2.5);
                    let hi = Vec3::from(s.border.1) + Vec3::splat(2.5);
                    if lo.cmple(globe_pos).all() && globe_pos.cmple(hi).all() {
                        let vol = (hi - lo).element_product();
                        if best_box.is_none_or(|(bv, _, _)| vol < bv) {
                            best_box = Some((vol, lo, hi));
                        }
                    }
                }
                let (s_lo, s_hi) = best_box
                    .map(|(_, lo, hi)| (lo, hi))
                    .unwrap_or_else(|| (globe_pos - Vec3::splat(far), globe_pos + Vec3::splat(far)));
                synth.push((
                    GpuLight {
                        position_near: [globe_pos.x, globe_pos.y, globe_pos.z, 0.50],
                        color_far: [1.18, 0.66, 0.25, far],
                        lo_intensity: [s_lo.x, s_lo.y, s_lo.z, 1.0],
                        hi: [s_hi.x, s_hi.y, s_hi.z, motion_mode],
                    },
                    Some((node, globe_pos)),
                ));
            }
        }

        let mut kept: Vec<(GpuLight, Option<(r3_data::level::scene::NodeId, Vec3)>)> = tagged
            .into_iter()
            .enumerate()
            .filter_map(|(i, item)| (!remove_mask[i]).then_some(item))
            .collect();
        kept.extend(synth);
        kept.sort_by(|a, b| b.0.brightness().total_cmp(&a.0.brightness()));

        let mut lights = Vec::with_capacity(kept.len());
        let mut attached_lamps = Vec::new();
        for (idx, (l, att)) in kept.into_iter().enumerate() {
            lights.push(l);
            if let Some((node, base_pos)) = att {
                attached_lamps.push(AttachedLampLight { light_idx: idx, node, base_pos });
            }
        }
        let too_far = self.stats.too_far;
        let (grid, mut stats) = build_grid(&lights);
        stats.lights = lights.len();
        stats.too_far = too_far;
        self.lights = lights;
        self.grid = grid;
        self.stats = stats;
        self.attached_lamps = attached_lamps;
    }

    /// Automatically snaps offset fire/hearth/chandelier point lights onto
    /// their volumetric flame centroids, deduplicates stacked front-offset
    /// hearth lights that would wash out grate shadows, and synthesizes point
    /// lights for unlit large hearths/braziers/torches.
    pub fn align_to_flames(&mut self, flames: &[super::flame::FlameInstance], sectors: &[Sector]) {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Hue {
            Warm,
            CoolCyan,
            Green,
        }
        impl Hue {
            fn from_palette(p: u32) -> Option<Self> {
                match p {
                    0 => Some(Self::Warm),
                    1 | 7 => Some(Self::CoolCyan),
                    2 => Some(Self::Green),
                    _ => None,
                }
            }
            fn matches_light(self, c: Vec3) -> bool {
                match self {
                    Self::Warm => c.x >= c.z * 0.85,
                    Self::CoolCyan => c.z >= c.x * 0.80 || c.y >= c.x * 0.85,
                    Self::Green => c.y >= c.x * 0.85 && c.y >= c.z * 0.85,
                }
            }
            fn synth_color(self) -> [f32; 3] {
                match self {
                    Self::Warm => [1.45, 0.88, 0.38],
                    Self::CoolCyan => [0.42, 1.10, 1.42],
                    Self::Green => [0.48, 1.32, 0.44],
                }
            }
        }
        struct FlameCluster {
            hue: Hue,
            sum_pos: Vec3,
            sum_hh: f32,
            count: usize,
            max_r: f32,
            max_hh: f32,
        }
        impl FlameCluster {
            fn centroid(&self) -> Vec3 {
                self.sum_pos / (self.count.max(1) as f32)
            }
            fn target_pos(&self) -> Vec3 {
                let mean_hh = self.sum_hh / (self.count.max(1) as f32);
                let z_lift = if self.is_hearth() { mean_hh * 0.04 } else { mean_hh * 0.12 };
                self.centroid() + Vec3::Z * z_lift
            }
            fn is_hearth(&self) -> bool {
                self.max_r >= 0.75 || self.max_hh >= 1.15
            }
        }

        // 1. Cluster nearby luminous flames of the same hue into physical
        //    fixtures (multi-flame fireplaces, braziers, chandelier candle rings).
        let mut clusters: Vec<FlameCluster> = Vec::new();
        for f in flames {
            let Some(hue) = Hue::from_palette(f.palette) else { continue };
            let mut merged = false;
            for c in &mut clusters {
                if c.hue != hue {
                    continue;
                }
                let center = c.centroid();
                let dxy = (f.center.truncate() - center.truncate()).length();
                let dz = (f.center.z - center.z).abs();
                if dxy <= 3.2 && dz <= 2.2 {
                    c.sum_pos += f.center;
                    c.sum_hh += f.half_height;
                    c.count += 1;
                    c.max_r = c.max_r.max(f.radius);
                    c.max_hh = c.max_hh.max(f.half_height);
                    merged = true;
                    break;
                }
            }
            if !merged {
                clusters.push(FlameCluster {
                    hue,
                    sum_pos: f.center,
                    sum_hh: f.half_height,
                    count: 1,
                    max_r: f.radius,
                    max_hh: f.half_height,
                });
            }
        }
        if clusters.is_empty() {
            return;
        }

        // 2. Match each active CPA light to its single closest compatible flame cluster.
        let mut claimed: Vec<Vec<(usize, f32)>> = vec![Vec::new(); clusters.len()];
        for (li, l) in self.lights.iter().enumerate() {
            if l.lo_intensity[3] <= 0.0 {
                continue;
            }
            let pos = l.position();
            let col = l.color();
            let far = l.far();
            let mut best: Option<(usize, f32)> = None;
            for (ci, c) in clusters.iter().enumerate() {
                if !c.hue.matches_light(col) {
                    continue;
                }
                let is_hearth = c.is_hearth();
                let max_far = if is_hearth { 32.0 } else { 24.0 };
                if far > max_far {
                    continue;
                }
                let search_r = 4.6;
                let d = pos.distance(c.target_pos());
                if d <= search_r && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((ci, d));
                }
            }
            if let Some((ci, d)) = best {
                claimed[ci].push((li, d));
            }
        }

        // 3. Snap matched lights onto their true volumetric flame centers,
        //    deduplicating stacked front-offset hearth lights so fireplace
        //    grates/cages cast clean, unwashed shadows.
        let mut remove_mask = vec![false; self.lights.len()];
        let mut synth_lights: Vec<GpuLight> = Vec::new();
        let mut changed = false;

        for (ci, c) in clusters.iter().enumerate() {
            let target = c.target_pos();
            let is_hearth = c.is_hearth();
            let matches = &claimed[ci];
            if !matches.is_empty() {
                // Pick the highest-impact light for hearths, or closest/broadest for chandeliers.
                let primary_idx = if is_hearth {
                    matches
                        .iter()
                        .copied()
                        .max_by(|&(ia, _), &(ib, _)| {
                            let la = &self.lights[ia];
                            let lb = &self.lights[ib];
                            let sa = la.far() * la.brightness().sqrt() + if la.far() >= 6.0 { 10.0 } else { 0.0 };
                            let sb = lb.far() * lb.brightness().sqrt() + if lb.far() >= 6.0 { 10.0 } else { 0.0 };
                            sa.total_cmp(&sb)
                        })
                        .unwrap()
                        .0
                } else {
                    matches
                        .iter()
                        .copied()
                        .min_by(|&(ia, da), &(ib, db)| {
                            let ka = da - if self.lights[ia].far() >= 6.0 { 0.8 } else { 0.0 };
                            let kb = db - if self.lights[ib].far() >= 6.0 { 0.8 } else { 0.0 };
                            ka.total_cmp(&kb)
                        })
                        .unwrap()
                        .0
                };

                // Fold duplicate nearby lights belonging to the same fixture into the primary.
                let mut combined_col = self.lights[primary_idx].color();
                let mut combined_far = self.lights[primary_idx].far();
                let mut combined_lo = Vec3::from_slice(&self.lights[primary_idx].lo_intensity[..3]);
                let mut combined_hi = Vec3::from_slice(&self.lights[primary_idx].hi[..3]);
                let dedup_r = if is_hearth { 3.8 } else { 1.4 };
                for &(other_idx, dist) in matches {
                    if other_idx == primary_idx {
                        continue;
                    }
                    if dist <= dedup_r {
                        let ol = self.lights[other_idx];
                        combined_col = combined_col.max(ol.color());
                        combined_far = combined_far.max(ol.far());
                        combined_lo = combined_lo.min(Vec3::from_slice(&ol.lo_intensity[..3]));
                        combined_hi = combined_hi.max(Vec3::from_slice(&ol.hi[..3]));
                        remove_mask[other_idx] = true;
                    }
                }

                let p = &mut self.lights[primary_idx];
                if is_hearth {
                    // Large fireplaces/hearths: pull light directly inside the fire,
                    // tighten flat CPA `near` so shadow falloff looks physical, and
                    // keep reach generous enough to cast grate shadows across the room.
                    let min_far = if c.max_r >= 1.1 { 16.0 } else { 11.5 };
                    combined_far = combined_far.max(min_far);
                    let peak = combined_col.max_element();
                    if c.max_r >= 1.1 && peak > 0.01 && peak < 2.35 {
                        combined_col *= 2.35 / peak;
                    } else if peak > 2.75 {
                        combined_col *= 2.75 / peak;
                    }
                    p.position_near = [target.x, target.y, target.z, p.position_near[3].min(1.6)];
                    p.color_far = [combined_col.x, combined_col.y, combined_col.z, combined_far];
                    p.hi[3] = FLAME_MOTION_FIRE;
                } else {
                    // Chandeliers / candelabras / wall sconces: snap cleanly into the
                    // candle cluster centroid and tighten overly flat `near` plateaus.
                    p.position_near = [target.x, target.y, target.z, p.position_near[3].min(combined_far * 0.35)];
                    p.color_far = [combined_col.x, combined_col.y, combined_col.z, combined_far];
                    p.hi[3] = FLAME_MOTION_CANDLE;
                }
                let pad = Vec3::splat(if is_hearth { 2.5 } else { 1.5 });
                let lo = combined_lo.min(target - pad);
                let hi = combined_hi.max(target + pad);
                p.lo_intensity[0] = lo.x;
                p.lo_intensity[1] = lo.y;
                p.lo_intensity[2] = lo.z;
                p.hi[0] = hi.x;
                p.hi[1] = hi.y;
                p.hi[2] = hi.z;
                changed = true;
            } else if c.max_r >= 0.55 || c.max_hh >= 0.90 || c.count >= 2 {
                // Unlit brazier/hearth/torch or multi-candle candelabra cluster with no
                // matched CPA light within 4.6u: check if an active light already sits
                // nearby (tag it with flame motion!), otherwise synthesize a live flame light.
                let nearest_existing = self
                    .lights
                    .iter()
                    .enumerate()
                    .filter(|&(li, l)| {
                        !remove_mask[li]
                            && l.lo_intensity[3] > 0.0
                            && c.hue.matches_light(l.color())
                            && l.position().distance(target) <= 5.6
                    })
                    .min_by(|(_, a), (_, b)| {
                        a.position().distance_squared(target).total_cmp(&b.position().distance_squared(target))
                    })
                    .map(|(li, _)| li);
                if let Some(ei) = nearest_existing {
                    let motion = if is_hearth || c.max_r >= 0.55 || c.max_hh >= 0.90 {
                        FLAME_MOTION_FIRE
                    } else {
                        FLAME_MOTION_CANDLE
                    };
                    if self.lights[ei].hi[3] < 0.5 || (motion == FLAME_MOTION_FIRE && self.lights[ei].hi[3] > 1.5) {
                        self.lights[ei].hi[3] = motion;
                        changed = true;
                    }
                } else {
                    let is_fire = is_hearth || c.max_r >= 0.55 || c.max_hh >= 0.90;
                    let far = if is_fire {
                        (8.5 + c.max_r * 4.5).clamp(9.5, 16.0)
                    } else {
                        (7.5 + (c.count as f32) * 0.8).clamp(8.0, 11.5)
                    };
                    // Find tightest enclosing non-virtual sector box (so light stays in its room).
                    let mut best_box: Option<(f32, Vec3, Vec3)> = None;
                    for s in sectors {
                        if s.is_virtual {
                            continue;
                        }
                        let lo = Vec3::from(s.border.0) - Vec3::ONE;
                        let hi = Vec3::from(s.border.1) + Vec3::ONE;
                        if lo.cmple(target).all() && target.cmple(hi).all() {
                            let vol = (hi - lo).element_product();
                            if best_box.is_none_or(|(bv, _, _)| vol < bv) {
                                best_box = Some((vol, lo, hi));
                            }
                        }
                    }
                    let (s_lo, s_hi) = best_box
                        .map(|(_, lo, hi)| (lo, hi))
                        .unwrap_or_else(|| (target - Vec3::splat(far), target + Vec3::splat(far)));
                    let base_rgb = c.hue.synth_color();
                    let rgb = if is_fire { base_rgb } else { [base_rgb[0] * 0.78, base_rgb[1] * 0.76, base_rgb[2] * 0.72] };
                    synth_lights.push(GpuLight {
                        position_near: [target.x, target.y, target.z, if is_fire { 0.8 } else { 0.55 }],
                        color_far: [rgb[0], rgb[1], rgb[2], far],
                        lo_intensity: [s_lo.x, s_lo.y, s_lo.z, 1.0],
                        hi: [s_hi.x, s_hi.y, s_hi.z, if is_fire { FLAME_MOTION_FIRE } else { FLAME_MOTION_CANDLE }],
                    });
                    changed = true;
                }
            }
        }

        // 3b. Tame unclaimed front-of-hearth fake bounce fill lights (e.g. `Swamp_50`
        //     `light[2]` floating 7.4u in front of the dining fireplace at `col=(3,3,1.5)`):
        //     in 2003 (with no shadows) Ubisoft dropped floating warm fill spheres in
        //     front of fireplaces, which shine *backward* onto the grate and wash out
        //     the hearth's cast shadows. Keeping them as gentle warm room bounce
        //     lets the true behind-the-grate firelight cast crisp grate shadows!
        let mut any_claimed = vec![false; self.lights.len()];
        for list in &claimed {
            for &(li, _) in list {
                any_claimed[li] = true;
            }
        }
        for c in &clusters {
            if c.max_r < 1.1 {
                continue;
            }
            let target = c.target_pos();
            for (li, l) in self.lights.iter_mut().enumerate() {
                if remove_mask[li] || any_claimed[li] || l.lo_intensity[3] <= 0.0 {
                    continue;
                }
                let lp = l.position();
                let d = lp.distance(target);
                let dz = (lp.z - target.z).abs();
                if d > 3.6 && d <= 8.5 && dz <= 2.4 && d < l.far() && c.hue.matches_light(l.color()) {
                    // Check light's sector box actually overlaps the hearth.
                    let lo = Vec3::from_slice(&l.lo_intensity[..3]);
                    let hi = Vec3::from_slice(&l.hi[..3]);
                    if lo.cmple(target).all() && target.cmple(hi).all() {
                        let mut col = l.color() * 0.25;
                        let peak = col.max_element();
                        if peak > 0.55 {
                            col *= 0.55 / peak;
                        }
                        l.color_far[0] = col.x;
                        l.color_far[1] = col.y;
                        l.color_far[2] = col.z;
                        l.position_near[3] = l.position_near[3].min(1.5);
                        changed = true;
                    }
                }
            }
        }

        if !changed {
            return;
        }
        let mut kept: Vec<GpuLight> = self
            .lights
            .iter()
            .enumerate()
            .filter_map(|(i, &l)| (!remove_mask[i]).then_some(l))
            .collect();
        kept.extend(synth_lights);
        kept.sort_by(|a, b| b.brightness().total_cmp(&a.brightness()));
        let too_far = self.stats.too_far;
        let (grid, mut stats) = build_grid(&kept);
        stats.lights = kept.len();
        stats.too_far = too_far;
        self.lights = kept;
        self.grid = grid;
        self.stats = stats;
    }

    /// Chooses which lights cast shadows from the eye's place. `current` holds
    /// the light in each slot now; a light that still qualifies keeps its slot
    /// (a shadow map is expensive to make), and the others go to free slots.
    #[cfg(test)]
    pub fn choose_shadowed(&self, eye: Vec3, current: &[Option<u32>]) -> Vec<Option<u32>> {
        self.choose_shadowed_with_frustum(eye, None, current)
    }

    /// Frustum- and impact-aware shadow slot selector: prioritizes large, bright
    /// room lights intersecting the camera frustum over tiny behind-the-wall lamps
    /// and applies strong stickiness hysteresis so room shadows stay rock-solid.
    pub fn choose_shadowed_with_frustum(
        &self,
        eye: Vec3,
        frustum: Option<&super::camera::Frustum>,
        current: &[Option<u32>],
    ) -> Vec<Option<u32>> {
        let slots = current.len();
        let mut ranked: Vec<(f32, u32)> = Vec::new();
        for (i, l) in self.lights.iter().enumerate() {
            let dist = eye.distance(l.position());
            if l.lo_intensity[3] <= 0.0 || l.brightness() < 0.15 || dist > l.far() + SHADOW_REACH {
                continue;
            }
            // Balance distance to the light's lit volume against total room impact
            // (`brightness * reach`) so major chandeliers (`far=25..30`) beat tiny `far=5` bulbs.
            let reach_weight = (l.far() / 10.0).clamp(0.55, 2.60);
            let impact = (l.brightness().clamp(0.25, 2.8) * reach_weight).sqrt();
            let mut key = (dist - l.far() * 0.65).max(0.0) / impact;
            if let Some(f) = frustum {
                if f.intersects_sphere(l.position(), l.far()) {
                    key *= 0.62;
                }
            }
            // Strong hysteresis: an already-shadowed light keeps its slot unless
            // another light clearly dominates, eliminating shadow-slot thrashing.
            if current.contains(&Some(i as u32)) {
                key *= 0.45;
            }
            ranked.push((key, i as u32));
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        ranked.truncate(slots);
        let chosen: Vec<u32> = ranked.into_iter().map(|(_, i)| i).collect();
        let mut out: Vec<Option<u32>> = current.iter().map(|c| c.filter(|i| chosen.contains(i))).collect();
        for i in chosen {
            if !out.contains(&Some(i)) {
                if let Some(free) = out.iter_mut().find(|s| s.is_none()) {
                    *free = Some(i);
                }
            }
        }
        out
    }
}

fn build_grid(lights: &[GpuLight]) -> (Grid, Stats) {
    // where each light can reach: its sphere inside its sector's box
    let reach: Vec<Option<(Vec3, Vec3)>> = lights
        .iter()
        .map(|l| {
            let (p, far) = (l.position(), l.far());
            let lo = (p - Vec3::splat(far)).max(Vec3::from_slice(&l.lo_intensity[..3]));
            let hi = (p + Vec3::splat(far)).min(Vec3::from_slice(&l.hi[..3]));
            lo.cmple(hi).all().then_some((lo, hi))
        })
        .collect();
    let Some((lo, hi)) = reach.iter().flatten().copied().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else {
        return (Grid::default(), Stats::default());
    };
    let size = hi - lo;
    let mut cell = CELL;
    let dims_for = |cell: f32| (size / cell).floor().as_uvec3() + 1;
    while {
        let d = dims_for(cell);
        d.x as usize * d.y as usize * d.z as usize > MAX_CELLS
    } {
        cell *= 1.25;
    }
    let dims = dims_for(cell);
    let index = |c: glam::UVec3| (c.z as usize * dims.y as usize + c.y as usize) * dims.x as usize + c.x as usize;

    let mut lists: HashMap<usize, Vec<u32>> = HashMap::new();
    for (i, (l, r)) in lights.iter().zip(&reach).enumerate() {
        let Some((rlo, rhi)) = r else { continue };
        let (p, far) = (l.position(), l.far());
        let from = ((*rlo - lo) / cell).floor().as_uvec3().min(dims - 1);
        let to = ((*rhi - lo) / cell).floor().as_uvec3().min(dims - 1);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    // only cells the light's sphere touches
                    let cell_lo = lo + glam::UVec3::new(x, y, z).as_vec3() * cell;
                    let nearest = p.clamp(cell_lo, cell_lo + Vec3::splat(cell));
                    if nearest.distance(p) < far {
                        lists.entry(index(glam::UVec3::new(x, y, z))).or_default().push(i as u32);
                    }
                }
            }
        }
    }

    let mut cells = vec![[0u32; 2]; dims.x as usize * dims.y as usize * dims.z as usize];
    let mut indices = Vec::new();
    let mut stats = Stats { cells: cells.len(), ..Stats::default() };
    let mut keys: Vec<usize> = lists.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        let list = &lists[&k];
        // lights went in brightest first
        let kept = &list[..list.len().min(MAX_PER_CELL)];
        stats.cut += list.len() - kept.len();
        stats.fullest_cell = stats.fullest_cell.max(kept.len());
        cells[k] = [indices.len() as u32, kept.len() as u32];
        indices.extend_from_slice(kept);
    }
    stats.entries = indices.len();
    (Grid { origin: lo, cell, dims: dims.to_array(), cells, indices }, stats)
}

/// The directions the six faces of a light's shadow map look in, and their
/// "up": +X, -X, +Y, -Y, +Z, -Z (the shader picks the face the same way).
const FACES: [(Vec3, Vec3); 6] = [(Vec3::X, Vec3::Z), (Vec3::NEG_X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)];

/// The six view-projections of a light's shadow map.
pub fn face_matrices(position: Vec3, far: f32) -> [Mat4; 6] {
    let projection = directx::perspective(FOV, 1.0, NEAR, far.max(NEAR * 2.0));
    FACES.map(|(direction, up)| projection * view::look_to_mat4(position, direction, up))
}

/// The face that sees the direction `d` (from the light); the shader picks
/// the face the same way.
#[cfg(test)]
pub fn face_of(d: Vec3) -> usize {
    let a = d.abs();
    if a.x >= a.y && a.x >= a.z {
        if d.x > 0.0 { 0 } else { 1 }
    } else if a.y >= a.z {
        if d.y > 0.0 { 2 } else { 3 }
    } else if d.z > 0.0 {
        4
    } else {
        5
    }
}

/// Whether a box is at least partly in view of `m`.
pub fn box_in_view(m: &Mat4, lo: Vec3, hi: Vec3) -> bool {
    let mut outside = [true; 6];
    for k in 0..8 {
        let corner = Vec3::select(glam::BVec3::new(k & 1 != 0, k & 2 != 0, k & 4 != 0), hi, lo);
        let c = *m * corner.extend(1.0);
        let inside = [c.x >= -c.w, c.x <= c.w, c.y >= -c.w, c.y <= c.w, c.z >= 0.0, c.z <= c.w];
        for (o, i) in outside.iter_mut().zip(inside) {
            *o &= !i;
        }
    }
    !outside.iter().any(|&o| o)
}

/// Whether a box and a sphere touch.
pub fn box_touches_sphere(lo: Vec3, hi: Vec3, centre: Vec3, radius: f32) -> bool {
    centre.clamp(lo, hi).distance_squared(centre) <= radius * radius
}

/// What the shader reads about the lights as a whole.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GridUniform {
    /// xyz: the grid's low corner, w: a cell's width
    pub origin_cell: [f32; 4],
    pub dims: [u32; 4],
    /// x: how strongly the lights shine (0: off), y: the share of baked light that stays
    pub look: [f32; 4],
}

/// Which lights have a shadow map, and how to look into it, plus up to
/// [`MAX_DYNAMIC_LIGHTS`] real-time transient dynamic point lights.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SlotsUniform {
    /// Per slot: x the light's index, y 1 when its map is ready
    pub slots: [[f32; 4]; MAX_SLOTS],
    /// Per slot, six faces
    pub faces: [[[f32; 4]; 4]; MAX_SLOTS * 6],
    /// Transient dynamic lights: xyz = world position, w = reach radius (`<= 0` inactive).
    pub dyn_pos_radius: [[f32; 4]; MAX_DYNAMIC_LIGHTS],
    /// Transient dynamic lights: rgb = HDR colour, w = intensity.
    pub dyn_color_intensity: [[f32; 4]; MAX_DYNAMIC_LIGHTS],
}

impl SlotsUniform {
    pub const NONE: SlotsUniform = SlotsUniform {
        slots: [[0.0; 4]; MAX_SLOTS],
        faces: [[[0.0; 4]; 4]; MAX_SLOTS * 6],
        dyn_pos_radius: [[0.0; 4]; MAX_DYNAMIC_LIGHTS],
        dyn_color_intensity: [[0.0; 4]; MAX_DYNAMIC_LIGHTS],
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(at: Vec3, color: f32, near: f32, far: f32) -> GpuLight {
        GpuLight {
            position_near: [at.x, at.y, at.z, near],
            color_far: [color, color, color, far],
            lo_intensity: [-1000.0, -1000.0, -1000.0, 1.0],
            hi: [1000.0, 1000.0, 1000.0, 0.0],
        }
    }

    fn lights(list: Vec<GpuLight>) -> LevelLights {
        let (grid, stats) = build_grid(&list);
        LevelLights { lights: list, grid, stats, attached_lamps: Vec::new() }
    }

    /// The lights a point finds, the way the shader looks them up.
    fn at(l: &LevelLights, p: Vec3) -> Vec<u32> {
        let c = ((p - l.grid.origin) / l.grid.cell).floor();
        let d = Vec3::from_array(l.grid.dims.map(|d| d as f32));
        if c.cmplt(Vec3::ZERO).any() || c.cmpge(d).any() {
            return Vec::new();
        }
        let c = c.as_uvec3();
        let [start, count] = l.grid.cells[(c.z as usize * l.grid.dims[1] as usize + c.y as usize) * l.grid.dims[0] as usize + c.x as usize];
        l.grid.indices[start as usize..(start + count) as usize].to_vec()
    }

    #[test]
    fn a_cell_lists_the_lights_that_reach_it() {
        let l = lights(vec![light(Vec3::new(0.0, 0.0, 1.0), 1.0, 1.0, 5.0), light(Vec3::new(30.0, 0.0, 1.0), 1.0, 1.0, 5.0)]);
        assert_eq!(at(&l, Vec3::new(2.0, 1.0, 1.0)), vec![0]);
        assert_eq!(at(&l, Vec3::new(31.0, 0.0, 1.0)), vec![1]);
        // between them, and outside the grid, there are none
        assert!(at(&l, Vec3::new(15.0, 0.0, 1.0)).is_empty());
        assert!(at(&l, Vec3::new(-50.0, 0.0, 1.0)).is_empty());
    }

    #[test]
    fn a_light_is_in_every_cell_within_its_reach() {
        let p = Vec3::new(3.3, -2.1, 4.7);
        let l = lights(vec![light(p, 1.0, 1.0, 9.0)]);
        for k in 0..400 {
            let offset = Vec3::new(((k * 37) % 19) as f32 - 9.0, ((k * 53) % 19) as f32 - 9.0, ((k * 71) % 19) as f32 - 9.0) * 0.9;
            if offset.length() < 9.0 {
                assert_eq!(at(&l, p + offset), vec![0], "{offset}");
            }
        }
    }

    #[test]
    fn a_light_stays_inside_its_sectors_box() {
        let mut one = light(Vec3::new(0.0, 0.0, 1.0), 1.0, 1.0, 10.0);
        one.lo_intensity[..3].copy_from_slice(&[-2.0, -2.0, -2.0]);
        one.hi[..3].copy_from_slice(&[2.0, 2.0, 3.0]);
        let l = lights(vec![one]);
        assert_eq!(at(&l, Vec3::new(1.0, 1.0, 1.0)), vec![0]);
        // the grid covers only the box: past a wall there is nothing
        assert!(at(&l, Vec3::new(8.0, 0.0, 1.0)).is_empty());
    }

    #[test]
    fn a_crowded_cell_keeps_the_brightest_lights() {
        let mut list: Vec<GpuLight> = (0..MAX_PER_CELL + 8).map(|k| light(Vec3::new(0.1 * k as f32, 0.0, 0.0), 0.2 + k as f32 * 0.01, 1.0, 6.0)).collect();
        list.sort_by(|a, b| b.brightness().total_cmp(&a.brightness()));
        let l = lights(list);
        let found = at(&l, Vec3::ZERO);
        assert_eq!(found.len(), MAX_PER_CELL);
        assert!(l.stats.cut >= 8);
        // the dropped ones are the dimmest
        assert!(found.iter().all(|&i| (i as usize) < MAX_PER_CELL));
    }

    #[test]
    fn a_huge_level_gets_wider_cells_not_a_huge_grid() {
        let wide = |mut l: GpuLight| {
            l.lo_intensity[..3].copy_from_slice(&[-10000.0; 3]);
            l.hi[..3].copy_from_slice(&[10000.0; 3]);
            l
        };
        let l = lights(vec![wide(light(Vec3::new(0.0, 0.0, 0.0), 1.0, 1.0, 5.0)), wide(light(Vec3::new(4000.0, 4000.0, 400.0), 1.0, 1.0, 5.0))]);
        assert!(l.grid.cells.len() <= MAX_CELLS);
        assert!(l.grid.cell > CELL);
        assert_eq!(at(&l, Vec3::new(4000.0, 4001.0, 400.0)), vec![1]);
    }

    #[test]
    fn no_lights_make_an_empty_grid() {
        let l = lights(Vec::new());
        assert!(l.grid.cells.is_empty() && l.lights.is_empty());
        assert!(l.choose_shadowed(Vec3::ZERO, &[None; 3]).iter().all(|s| s.is_none()));
    }

    #[test]
    fn the_nearest_lights_get_the_shadows_and_keep_them() {
        let l = lights(vec![
            light(Vec3::new(2.0, 0.0, 0.0), 1.0, 2.0, 8.0),
            light(Vec3::new(20.0, 0.0, 0.0), 1.0, 2.0, 8.0),
            light(Vec3::new(500.0, 0.0, 0.0), 1.0, 2.0, 8.0),
            light(Vec3::new(1.0, 1.0, 0.0), 0.05, 2.0, 8.0),
        ]);
        let slots = l.choose_shadowed(Vec3::ZERO, &[None, None, None]);
        let used: Vec<u32> = slots.iter().flatten().copied().collect();
        // the far one and the nearly dark one are out
        let mut sorted = used.clone();
        sorted.sort();
        assert_eq!(sorted, vec![0, 1]);
        // moving a little changes nothing: the lights stay in their slots
        let again = l.choose_shadowed(Vec3::new(1.0, 0.0, 0.0), &slots);
        assert_eq!(again, slots);
        // when the eye moves away from one, its slot goes to a better light
        let moved = l.choose_shadowed(Vec3::new(500.0, 0.0, 0.0), &slots);
        assert_eq!(moved.iter().flatten().copied().collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn a_light_that_is_off_has_no_shadow() {
        let mut off = light(Vec3::ZERO, 1.0, 2.0, 8.0);
        off.lo_intensity[3] = 0.0;
        let l = lights(vec![off]);
        assert!(l.choose_shadowed(Vec3::ZERO, &[None]).iter().all(|s| s.is_none()));
    }

    #[test]
    fn high_impact_frustum_room_light_beats_tiny_behind_camera_bulb() {
        let l = lights(vec![
            // Tiny bulb 12u behind the camera (`-Y`)
            light(Vec3::new(0.0, -12.0, 0.0), 1.0, 1.0, 5.0),
            // Massive room chandelier 24u ahead in front of the camera (`+Y`)
            light(Vec3::new(0.0, 24.0, 4.0), 4.5, 4.0, 30.0),
        ]);
        let cam = super::super::camera::FlyCamera::new(Vec3::ZERO, std::f32::consts::FRAC_PI_2, 0.0);
        let frustum = super::super::camera::Frustum::from_view_proj(cam.view_proj(16.0 / 9.0));
        let slots = l.choose_shadowed_with_frustum(Vec3::ZERO, Some(&frustum), &[None]);
        assert_eq!(slots, vec![Some(1)], "in-frustum high-impact chandelier must win over tiny behind-camera bulb");
    }

    #[test]
    fn every_direction_lands_in_its_face() {
        let p = Vec3::new(5.0, -3.0, 2.0);
        let faces = face_matrices(p, 20.0);
        for k in 0..600u32 {
            // directions spread over the sphere
            let t = (k as f32 + 0.5) / 600.0;
            let (z, a) = (1.0 - 2.0 * t, k as f32 * 2.399963);
            let r = (1.0 - z * z).sqrt();
            let d = Vec3::new(r * a.cos(), r * a.sin(), z);
            let c = faces[face_of(d)] * (p + d * 6.0).extend(1.0);
            let n = c.truncate() / c.w;
            assert!(n.x.abs() <= 1.0 && n.y.abs() <= 1.0 && n.z > 0.0 && n.z < 1.0, "{d}: {n}");
        }
    }

    #[test]
    fn a_face_overlaps_its_neighbours_a_little() {
        // a point just past the seam of a face is still seen by it, for soft edges
        let p = Vec3::ZERO;
        let faces = face_matrices(p, 20.0);
        let on_seam = Vec3::new(5.0, 5.1, 0.0);
        assert_eq!(face_of(on_seam), 2);
        let c = faces[0] * on_seam.extend(1.0);
        assert!(c.w > 0.0 && (c.x / c.w).abs() <= 1.0 && (c.y / c.w).abs() <= 1.0);
    }

    #[test]
    fn boxes_are_tested_against_a_view_and_a_sphere() {
        let faces = face_matrices(Vec3::ZERO, 20.0);
        // in front of +X, within reach
        assert!(box_in_view(&faces[0], Vec3::new(5.0, -1.0, -1.0), Vec3::new(6.0, 1.0, 1.0)));
        // behind it
        assert!(!box_in_view(&faces[0], Vec3::new(-6.0, -1.0, -1.0), Vec3::new(-5.0, 1.0, 1.0)));
        // beyond the far plane
        assert!(!box_in_view(&faces[0], Vec3::new(30.0, -1.0, -1.0), Vec3::new(31.0, 1.0, 1.0)));
        assert!(box_touches_sphere(Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 1.0, 1.0), Vec3::ZERO, 5.5));
        assert!(!box_touches_sphere(Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 1.0, 1.0), Vec3::ZERO, 4.5));
    }

    #[test]
    fn the_uniforms_match_the_shader() {
        assert_eq!(std::mem::size_of::<GpuLight>(), 64);
        assert_eq!(std::mem::size_of::<GridUniform>(), 48);
        assert_eq!(
            std::mem::size_of::<SlotsUniform>(),
            MAX_SLOTS * 16 + MAX_SLOTS * 6 * 64 + MAX_DYNAMIC_LIGHTS * 32
        );
        // both shaders have the same numbers written out
        for shader in [include_str!("level.wgsl"), include_str!("water.wgsl")] {
            assert!(shader.contains(&format!("array<vec4<f32>, {MAX_SLOTS}>")) && shader.contains(&format!("array<mat4x4<f32>, {}>", MAX_SLOTS * 6)));
            assert!(shader.contains(&format!("dyn_pos_radius: array<vec4<f32>, {MAX_DYNAMIC_LIGHTS}>")));
            assert!(shader.contains(&format!("{MAP_SIZE}.0")) && shader.contains(&format!("{NEAR}")));
        }
    }

    /// Every level's lights make a grid within the limits (skipped without an install).
    #[test]
    fn every_level_builds_a_sane_grid() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else {
            eprintln!("no installed game found, skipping");
            return;
        };
        let mut worst = Stats::default();
        for name in r3_data::level::level_names(&dir).unwrap() {
            let level = r3_data::level::Level::load(&dir, &name).unwrap();
            let sectors = Sector::read_all(&level.memory, &level.scene).unwrap();
            let l = LevelLights::new(&sectors);
            let s = l.stats;
            eprintln!(
                "{name:12} lights {:4} (left out {:3}) cells {:7} cell {:4.1} entries {:6} fullest {:2} cut {:5}",
                s.lights, s.too_far, s.cells, l.grid.cell, s.entries, s.fullest_cell, s.cut
            );
            assert!(s.cells <= MAX_CELLS && s.fullest_cell <= MAX_PER_CELL);
            assert_eq!(l.grid.cells.len(), s.cells);
            assert!(l.grid.cells.iter().all(|&[start, count]| (start + count) as usize <= l.grid.indices.len()));
            assert!(l.grid.indices.iter().all(|&i| (i as usize) < l.lights.len()));
            worst.entries = worst.entries.max(s.entries);
            worst.cells = worst.cells.max(s.cells);
        }
        eprintln!("most cells {}, most entries {}", worst.cells, worst.entries);
    }

    #[test]
    fn align_to_flames_snaps_hearth_dedups_front_lights_and_synthesizes_unlit_brazier() {
        let flames = vec![
            // 3-flame fireplace cluster at (20, 8.5, -16.5) behind an iron grate at x=18.7
            super::super::flame::FlameInstance {
                center: Vec3::new(20.1, 8.9, -16.5),
                radius: 1.45,
                half_height: 1.80,
                palette: 0,
                seed: 1.0,
                sector: None,
                node: None,
            },
            super::super::flame::FlameInstance {
                center: Vec3::new(19.6, 8.3, -16.5),
                radius: 1.45,
                half_height: 1.80,
                palette: 0,
                seed: 2.0,
                sector: None,
                node: None,
            },
            super::super::flame::FlameInstance {
                center: Vec3::new(20.5, 8.3, -16.5),
                radius: 1.45,
                half_height: 1.80,
                palette: 0,
                seed: 3.0,
                sector: None,
                node: None,
            },
            // Separate unlit cyan brazier far away at (80, 0, 0)
            super::super::flame::FlameInstance {
                center: Vec3::new(80.0, 0.0, 0.0),
                radius: 1.10,
                half_height: 1.50,
                palette: 7,
                seed: 4.0,
                sector: None,
                node: None,
            },
        ];
        // Two offset front-of-grate lights sitting in front of x=18.7 (would wash out grate shadows!)
        let mut ll = lights(vec![
            light(Vec3::new(17.9, 8.4, -14.2), 1.3, 9.0, 13.8),
            light(Vec3::new(18.1, 8.6, -16.2), 1.9, 0.5, 5.0),
        ]);
        ll.align_to_flames(&flames, &[]);
        // Duplicate front lights collapsed into 1 centered inside the hearth + 1 synthesized cyan brazier = 2 lights.
        assert_eq!(ll.lights.len(), 2, "expected 1 merged hearth light + 1 synthesized brazier light");
        let hearth = ll.lights.iter().find(|l| l.position().x < 40.0).expect("hearth light");
        assert!(hearth.position().x > 19.8, "hearth light must sit behind grate inside fire (x={})", hearth.position().x);
        assert!(hearth.position_near[3] <= 1.61, "hearth near plateau must be tightened (near={})", hearth.position_near[3]);
        assert!(hearth.far() >= 15.9, "hearth reach must cover room (far={})", hearth.far());
        let brazier = ll.lights.iter().find(|l| l.position().x > 60.0).expect("synthesized brazier light");
        assert!(brazier.color().z > brazier.color().x, "cyan brazier must synthesize cyan light");
    }

    #[test]
    fn flash_20_excludes_virtual_sector_duplicates_and_keeps_tower_room_bright() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else {
            return;
        };
        let level = r3_data::level::Level::load(&dir, "Flash_20").unwrap();
        let sectors = Sector::read_all(&level.memory, &level.scene).unwrap();
        let ll = LevelLights::new(&sectors);
        let raw_point_lights: usize = sectors
            .iter()
            .flat_map(|s| &s.lights)
            .filter(|l| matches!(l.kind, LightKind::Spherical | LightKind::Hotspot | LightKind::Other(7)))
            .count();
        assert!(
            ll.lights.len() + 80 < raw_point_lights,
            "virtual/duplicate lights must be excluded in Flash_20 (deduped={}, raw={raw_point_lights})",
            ll.lights.len()
        );
        let char_lighting = super::super::lighting::Lighting::new(&sectors);
        let at_ray = char_lighting.at(Vec3::new(124.0, -201.0, -105.5));
        let top = at_ray.shade(Vec3::new(124.0, -201.0, -105.5), Vec3::Z);
        let side = at_ray.shade(Vec3::new(124.0, -201.0, -105.5), Vec3::X);
        assert!(top.x > 0.85 && side.x > 0.25, "Flash_20 tower room must light Rayman properly (top={top:?}, side={side:?})");
        let sun = super::super::lighting::sun_of(&at_ray);
        assert!(sun.travel.z < -0.90, "Flash_20 tower room sun must shine downward from overhead key light (sun={:?})", sun.travel);
    }
}
