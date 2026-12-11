//! The sector environment around the camera: fog and the background colour.
//!
//! Each sector may hold a fog light. The fog of the sector the camera is in
//! applies to everything drawn, and its background colour fills the screen
//! behind the level (raymap does the same with this field).

use std::collections::HashSet;

use glam::Vec3;
use r3_data::level::scene::NodeId;
use r3_data::level::sector::Sector;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    pub background: [f32; 3],
    /// Distances where the fog starts and where it reaches `blend_far`.
    pub near: f32,
    pub far: f32,
    /// Fog amount (0..1) at `near` and from `far` on.
    pub blend_near: f32,
    pub blend_far: f32,
}

struct SectorFog {
    node: NodeId,
    lo: Vec3,
    hi: Vec3,
    priority: u8,
    is_virtual: bool,
    graphic_sectors: Vec<NodeId>,
    fog: Option<Fog>,
}

#[derive(Default)]
pub struct Environment {
    sectors: Vec<SectorFog>,
}

impl Environment {
    pub fn new(sectors: &[Sector]) -> Environment {
        let sectors = sectors
            .iter()
            .filter(|s| s.border.0.iter().zip(&s.border.1).all(|(lo, hi)| lo <= hi))
            .map(|s| SectorFog {
                node: s.node,
                lo: Vec3::from(s.border.0),
                hi: Vec3::from(s.border.1),
                priority: s.priority,
                is_virtual: s.is_virtual,
                graphic_sectors: s.graphic_sectors.clone(),
                fog: s.fog().map(|l| Fog {
                    color: [l.color[0], l.color[1], l.color[2]].map(|c| c.clamp(0.0, 1.0)),
                    background: [l.background_color[0], l.background_color[1], l.background_color[2]].map(|c| c.clamp(0.0, 1.0)),
                    near: l.near,
                    far: l.far,
                    // stored as 0..255
                    blend_near: (l.fog_blend_near / 255.0).clamp(0.0, 1.0),
                    blend_far: (l.fog_blend_far / 255.0).clamp(0.0, 1.0),
                }),
            })
            .collect();
        Environment { sectors }
    }

    fn sector_at(&self, p: Vec3) -> Option<&SectorFog> {
        let volume = |s: &SectorFog| (s.hi - s.lo).max(Vec3::ZERO).element_product();
        let inside = |s: &&SectorFog| !s.is_virtual && p.cmpge(s.lo).all() && p.cmple(s.hi).all();
        self.sectors
            .iter()
            .filter(inside)
            .max_by(|a, b| a.priority.cmp(&b.priority).then(volume(b).total_cmp(&volume(a))))
    }

    /// Set of sector `NodeId`s visible from `eye` (optionally anchored to the
    /// nearby `player` position when the 3rd-person camera clips slightly outside
    /// a smaller interior sector's border, e.g. `Swamp_60` Sector 117 cellar).
    /// Returns `None` when outside every sector (free camera high in the sky).
    pub fn visible_sectors(&self, eye: Vec3, player: Option<Vec3>) -> Option<HashSet<NodeId>> {
        let volume = |s: &SectorFog| (s.hi - s.lo).max(Vec3::ZERO).element_product();
        let eye_sec = self.sector_at(eye);
        let active = match (eye_sec, player) {
            (Some(es), Some(pp)) if eye.distance(pp) < 18.0 => {
                if let Some(ps) = self.sector_at(pp) {
                    if ps.node != es.node && (ps.priority > es.priority || (ps.priority == es.priority && volume(ps) < volume(es))) {
                        ps
                    } else {
                        es
                    }
                } else {
                    es
                }
            }
            (Some(es), _) => es,
            (None, Some(pp)) if eye.distance(pp) < 18.0 => self.sector_at(pp)?,
            (None, _) => return None,
        };
        let mut vis = HashSet::with_capacity(active.graphic_sectors.len() + 4);
        vis.insert(active.node);
        for &g in &active.graphic_sectors {
            vis.insert(g);
        }
        // Keep virtual sectors (sky domes / backdrop layers) visible.
        for s in &self.sectors {
            if s.is_virtual {
                vis.insert(s.node);
            }
        }
        Some(vis)
    }

    /// The fog at `eye`: that of the sector containing it, the highest
    /// priority and then the smallest sector first. Outside every sector with
    /// fog, the fog of the largest sector (the level's outdoors).
    pub fn fog_at(&self, eye: Vec3) -> Option<Fog> {
        let volume = |s: &SectorFog| (s.hi - s.lo).max(Vec3::ZERO).element_product();
        let inside = |s: &&SectorFog| s.fog.is_some() && eye.cmpge(s.lo).all() && eye.cmple(s.hi).all();
        let best = self.sectors.iter().filter(inside).max_by(|a, b| a.priority.cmp(&b.priority).then(volume(b).total_cmp(&volume(a))));
        best.or_else(|| self.sectors.iter().filter(|s| s.fog.is_some()).max_by(|a, b| volume(a).total_cmp(&volume(b)))).and_then(|s| s.fog)
    }
}
