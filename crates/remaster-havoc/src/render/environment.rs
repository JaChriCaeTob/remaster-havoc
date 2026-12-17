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
        // Matches `Rayman3.exe` `0x4fff40` (`SECT_fn_p_stFindSectorOfPoint`):
        // highest priority among containing non-virtual sectors, breaking ties
        // by minimum distance from `p` to the sector AABB centre `(lo + hi) * 0.5`.
        let center_dist_sq = |s: &SectorFog| p.distance_squared((s.lo + s.hi) * 0.5);
        let inside = |s: &&SectorFog| !s.is_virtual && p.cmpge(s.lo).all() && p.cmple(s.hi).all();
        self.sectors
            .iter()
            .filter(inside)
            .max_by(|a, b| a.priority.cmp(&b.priority).then(center_dist_sq(b).total_cmp(&center_dist_sq(a))))
    }

    /// True when `p` sits inside a sector in `vis`, or outside all non-virtual sectors.
    pub fn is_point_visible(&self, vis: &HashSet<NodeId>, p: Vec3) -> bool {
        match self.sector_at(p) {
            Some(sec) => vis.contains(&sec.node),
            None => true,
        }
    }

    /// Set of sector `NodeId`s visible from `eye` (optionally anchored to the
    /// nearby `player` position when the 3rd-person camera clips slightly outside
    /// a smaller enclosed interior sector's border, e.g. `Swamp_60` Sector 117 cellar).
    /// Matches `Rayman3.exe` `0x4d05eb..0x4d0668`: draws the active sector and
    /// its authored `graphic_sectors` without unioning unrelated overlapping
    /// sectors (such as `moor_19` Sector 98 slicing into underwater tunnel Sector 66).
    /// Returns `None` when outside every sector (free camera high in the sky).
    pub fn visible_sectors(&self, eye: Vec3, player: Option<Vec3>) -> Option<HashSet<NodeId>> {
        let strictly_contains = |outer: &SectorFog, inner: &SectorFog| {
            inner.lo.cmpge(outer.lo).all() && inner.hi.cmple(outer.hi).all()
        };
        let contains = |s: &SectorFog, p: Vec3| p.cmpge(s.lo).all() && p.cmple(s.hi).all();
        let eye_sec = self.sector_at(eye);
        let active = match (eye_sec, player) {
            (Some(es), Some(pp)) if eye.distance(pp) < 18.0 => {
                if let Some(ps) = self.sector_at(pp) {
                    if ps.node != es.node && (ps.priority > es.priority || (ps.priority == es.priority && strictly_contains(es, ps))) {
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
        let mut vis = HashSet::with_capacity(active.graphic_sectors.len() + 8);
        let add_sector = |vis: &mut HashSet<NodeId>, s: &SectorFog| {
            vis.insert(s.node);
            for &g in &s.graphic_sectors {
                vis.insert(g);
            }
        };
        add_sector(&mut vis, active);
        // If the nearby player has already stepped outside `active` into an
        // adjacent equal-priority sector that does not strictly enclose
        // `active`, keep the player's sector visible so the ground beneath
        // Rayman never vanishes across a doorway threshold.
        if let Some(pp) = player.filter(|pp| eye.distance(*pp) < 18.0 && !contains(active, *pp)) {
            if let Some(ps) = self.sector_at(pp) {
                if ps.node != active.node && ps.priority == active.priority && !strictly_contains(ps, active) {
                    add_sector(&mut vis, ps);
                }
            }
        }
        // Respect each sector's authored `graphic_sectors` when the level
        // explicitly links virtual sectors (so zone-specific backdrop domes
        // like `moor_19`'s underwater Céloche dome `lvl:0x27f818` do not slice
        // into unrelated areas). Fall back to keeping all virtual sectors
        // visible only if no real sector in the level lists any virtual sector
        // or the active sector has an empty `graphic_sectors` list.
        let level_links_virtual = self.sectors.iter().any(|s| {
            !s.is_virtual
                && s.graphic_sectors
                    .iter()
                    .any(|g| self.sectors.iter().any(|v| v.is_virtual && v.node == *g))
        });
        if active.graphic_sectors.is_empty() || !level_links_virtual {
            for s in &self.sectors {
                if s.is_virtual {
                    vis.insert(s.node);
                }
            }
        }
        Some(vis)
    }

    /// The fog at `eye`: that of the sector containing it, the highest
    /// priority and then closest to sector centre (`0x4fff40`). Outside every
    /// sector with fog, the fog of the largest sector (the level's outdoors).
    pub fn fog_at(&self, eye: Vec3) -> Option<Fog> {
        let volume = |s: &SectorFog| (s.hi - s.lo).max(Vec3::ZERO).element_product();
        let center_dist_sq = |s: &SectorFog| eye.distance_squared((s.lo + s.hi) * 0.5);
        let inside = |s: &&SectorFog| !s.is_virtual && s.fog.is_some() && eye.cmpge(s.lo).all() && eye.cmple(s.hi).all();
        let best = self
            .sectors
            .iter()
            .filter(inside)
            .max_by(|a, b| a.priority.cmp(&b.priority).then(center_dist_sq(b).total_cmp(&center_dist_sq(a))));
        best.or_else(|| self.sectors.iter().filter(|s| s.fog.is_some()).max_by(|a, b| volume(a).total_cmp(&volume(b)))).and_then(|s| s.fog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_data::install;
    use r3_data::level::Level;

    #[test]
    fn moor_19_virtual_underwater_dome_culled_at_entrance() {
        let Some(root) = install::guess() else { return };
        let Some(dir) = install::data_dir(&root) else { return };
        let level = Level::load(&dir, "moor_19").unwrap();
        let sectors = Sector::read_all(&level.memory, &level.scene).unwrap();
        let env = Environment::new(&sectors);

        // Find the virtual underwater arena backdrop (`lvl:0x27f818`) and
        // entrance skybox (`lvl:0x25fcc4`) by their scene node addresses.
        let find_node = |off: u32| {
            level
                .scene
                .nodes
                .iter()
                .enumerate()
                .find(|(_, n)| n.at.offset == off)
                .map(|(i, _)| i)
        };
        let underwater_dome = find_node(0x27f818).expect("underwater virtual sector lvl:0x27f818");
        let entrance_sky = find_node(0x25fcc4).expect("entrance sky virtual sector lvl:0x25fcc4");

        // Near `XAP_Barrel` in the entrance area: underwater dome must NOT be
        // visible (otherwise it slices across the grass as a cyan wall), while
        // the entrance skybox stays visible.
        let vis_entrance = env
            .visible_sectors(Vec3::new(239.9, -191.0, -8.9), None)
            .expect("entrance position should be inside a sector");
        assert!(!vis_entrance.contains(&underwater_dome), "underwater backdrop dome must be culled at entrance");
        assert!(vis_entrance.contains(&entrance_sky), "entrance skybox must remain visible at entrance");

        // Inside the underwater Céloche arena: underwater dome MUST be visible.
        let vis_underwater = env
            .visible_sectors(Vec3::new(52.8, 54.0, -43.7), None)
            .expect("underwater position should be inside a sector");
        assert!(vis_underwater.contains(&underwater_dome), "underwater backdrop dome must stay visible underwater");
    }

    #[test]
    fn swamp_83_overlap_keeps_surrounding_world_visible() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(install::guess)
            .and_then(|d| install::data_dir(&d))
        else {
            return;
        };
        let level = Level::load(&dir, "swamp_83").unwrap();
        let sectors = Sector::read_all(&level.memory, &level.scene).unwrap();
        let env = Environment::new(&sectors);
        let eye = Vec3::new(-560.8, -53.7, -29.4);
        let vis = env
            .visible_sectors(eye, Some(Vec3::new(-563.0, -54.0, -34.0)))
            .expect("swamp_83 overlap eye must be in a sector");
        assert!(vis.contains(&194), "center-distance tie-breaker must select Sector 194 at {eye:.1?}");
        assert!(vis.contains(&189), "Sector 194's linked Sector 189 must remain visible");
    }

    #[test]
    fn moor_19_underwater_tunnel_culls_celoche_arena_sector_98() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(install::guess)
            .and_then(|d| install::data_dir(&d))
        else {
            return;
        };
        let level = Level::load(&dir, "moor_19").unwrap();
        let sectors = Sector::read_all(&level.memory, &level.scene).unwrap();
        let env = Environment::new(&sectors);
        let eye = Vec3::new(178.6, -57.5, -50.1);
        let vis = env
            .visible_sectors(eye, Some(Vec3::new(176.0, -58.0, -51.5)))
            .expect("moor_19 tunnel eye must be in a sector");
        assert!(vis.contains(&66), "underwater tunnel Sector 66 must be visible");
        assert!(!vis.contains(&98), "Céloche arena Sector 98 must NOT clip into underwater tunnel Sector 66");
    }
}
