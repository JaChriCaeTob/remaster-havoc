//! Collision geometry of the level's static objects: what characters stand on
//! and bump into.
//!
//! Every static object (IPO) has a physical object with a *collide set*; the
//! collide set's last field points to a collision mesh (the zone for static
//! geometry, ZDR): vertices and elements of three kinds, triangles (with one
//! normal each), spheres and axis-aligned boxes (vertex indices for their
//! corners). Every element has a *game material*, which carries the *collide
//! material*: what the surface is (ground, wall, water, slippery, lava…).
//!
//! ```text
//! IPO:            ptr physical object, ptr radiosity
//! physical object ptr visual set, ptr collide set, ptr, ptr
//! collide set:    u32 zdm, u32 zdd, u32 zde, ptr zdr (the mesh)
//! mesh:           u16 vertices, u16 elements, u32, ptr vertices (3 × f32),
//!                 ptr element types (u16 each), ptr elements (ptr each), ptr,
//!                 ptr parallel boxes, f32 radius, 3 × f32 centre
//! triangles (1):  ptr material, ptr triangles (3 × i16), ptr normals (3 × f32 a face),
//!                 u16 count, i16 parallel box, u32, ptr, ptr, ptr, u16, u16
//! spheres (7):    ptr spheres, u16 count, i16: each f32 radius, ptr material, u16 centre vertex, u16
//! boxes (8):      ptr boxes, u16 count, i16: each u16 corner vertex ×2, ptr material
//! game material:  u32 sound material, ptr collide material (or -1)
//! collide material: u16 type, u16 identifier (flags), 3 × f32 direction, f32 coefficient, u32 type for the AI
//! ```

use std::collections::HashMap;

use super::geometry::Mat4;
use super::memory::{Cursor, Memory, Ptr};
use super::scene::{NodeId, NodeKind};
use super::Level;
use crate::{Error, Result};

/// Bits of a collide material's identifier.
pub mod flags {
    pub const SLIDE: u16 = 1 << 0;
    pub const TRAMPOLINE: u16 = 1 << 1;
    pub const GRABBABLE_LEDGE: u16 = 1 << 2;
    pub const WALL: u16 = 1 << 3;
    pub const HANGABLE_CEILING: u16 = 1 << 5;
    pub const CLIMBABLE_WALL: u16 = 1 << 6;
    pub const ELECTRIC: u16 = 1 << 7;
    pub const LAVA_DEATH: u16 = 1 << 8;
    pub const FALL_TRIGGER: u16 = 1 << 9;
    pub const HURT_TRIGGER: u16 = 1 << 10;
    pub const DEATH: u16 = 1 << 11;
    pub const WATER: u16 = 1 << 14;
    pub const NO_COLLISION: u16 = 1 << 15;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollideMaterial {
    pub kind: u16,
    /// A bit set: see [`flags`].
    pub flags: u16,
    pub direction: [f32; 3],
    pub coefficient: f32,
    /// What scripts see of the surface (`GetCollideMaterialType`).
    pub ai_type: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub sound: u32,
    pub collide: Option<CollideMaterial>,
}

impl Material {
    pub fn flags(&self) -> u16 {
        self.collide.map_or(0, |c| c.flags)
    }
}

/// Triangles of one material.
#[derive(Debug, Clone)]
pub struct Triangles {
    pub material: Option<Ptr>,
    /// Vertex indices.
    pub triangles: Vec<[u16; 3]>,
    /// The face normal of each triangle.
    pub normals: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy)]
pub struct Sphere {
    pub centre: u16,
    pub radius: f32,
    pub material: Option<Ptr>,
}

#[derive(Debug, Clone, Copy)]
pub struct AlignedBox {
    pub min: u16,
    pub max: u16,
    pub material: Option<Ptr>,
}

#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<Triangles>,
    pub spheres: Vec<Sphere>,
    pub boxes: Vec<AlignedBox>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.triangles.iter().map(|t| t.triangles.len()).sum()
    }
}

/// A static object's collision mesh, placed in the level.
#[derive(Debug, Clone)]
pub struct Instance {
    pub node: NodeId,
    pub transform: Mat4,
    pub mesh: Ptr,
}

/// All the collision geometry of a level's static objects.
#[derive(Debug, Default)]
pub struct Collision {
    pub instances: Vec<Instance>,
    pub meshes: HashMap<Ptr, Mesh>,
    pub materials: HashMap<Ptr, Material>,
}

/// A pointer field that may hold something that isn't one (the game stores -1).
fn loose(c: &mut Cursor) -> Result<Option<Ptr>> {
    let at = c.pos();
    c.u32()?;
    Ok(c.memory().pointer_at(at))
}

impl Collision {
    pub fn read(level: &Level) -> Result<Collision> {
        let mem = &level.memory;
        let mut out = Collision::default();
        for (id, node) in level.scene.nodes.iter().enumerate() {
            if !matches!(node.kind, NodeKind::Ipo | NodeKind::Ipo2) {
                continue;
            }
            let Some(data) = node.data else { continue };
            let Some(physical) = mem.cursor(data).ptr()? else { continue };
            let mut po = mem.cursor(physical);
            po.ptr()?; // visual set
            let Some(collide_set) = po.ptr()? else { continue };
            let mut set = mem.cursor(collide_set);
            set.skip(12)?; // zdm, zdd, zde
            let Some(zdr) = set.ptr()? else { continue };
            if !out.meshes.contains_key(&zdr) {
                let mesh = read_mesh(mem, zdr, &mut out.materials)?;
                out.meshes.insert(zdr, mesh);
            }
            out.instances.push(Instance { node: id, transform: level.scene.world_transform(id), mesh: zdr });
        }
        Ok(out)
    }

    /// Triangles of the level, all placed: for tests and the viewer's overview.
    pub fn triangle_count(&self) -> usize {
        self.instances.iter().map(|i| self.meshes[&i.mesh].triangle_count()).sum()
    }
}

const MAX_ELEMENTS: usize = 1 << 12;

fn read_mesh(mem: &Memory, at: Ptr, materials: &mut HashMap<Ptr, Material>) -> Result<Mesh> {
    let mut c = mem.cursor(at);
    let vertex_count = c.u16()? as usize;
    let element_count = c.u16()? as usize;
    c.u32()?;
    let vertices_at = c.ptr()?;
    let types_at = c.ptr()?;
    let elements_at = c.ptr()?;
    if element_count > MAX_ELEMENTS {
        return Err(Error::Format(format!("collision mesh at {at}: {element_count} elements")));
    }
    let mut mesh = Mesh::default();
    if let Some(v) = vertices_at {
        let mut c = mem.cursor(v);
        for _ in 0..vertex_count {
            mesh.vertices.push([c.f32()?, c.f32()?, c.f32()?]);
        }
    }
    let (Some(types_at), Some(elements_at)) = (types_at, elements_at) else { return Ok(mesh) };
    let mut types = mem.cursor(types_at);
    let kinds = (0..element_count).map(|_| types.u16()).collect::<Result<Vec<_>>>()?;
    for (i, kind) in kinds.into_iter().enumerate() {
        let Some(element) = mem.cursor(elements_at.add(i as u32 * 4)).ptr()? else { continue };
        let mut c = mem.cursor(element);
        match kind {
            1 => {
                let material = loose(&mut c)?;
                let triangles_at = c.ptr()?;
                let normals_at = c.ptr()?;
                let count = c.u16()? as usize;
                let mut triangles = Vec::with_capacity(count);
                if let Some(t) = triangles_at {
                    let mut c = mem.cursor(t);
                    for _ in 0..count {
                        triangles.push([c.u16()?, c.u16()?, c.u16()?]);
                    }
                }
                let mut normals = Vec::with_capacity(count);
                if let Some(n) = normals_at {
                    let mut c = mem.cursor(n);
                    for _ in 0..count {
                        normals.push([c.f32()?, c.f32()?, c.f32()?]);
                    }
                }
                if let Some(m) = material {
                    read_material(mem, m, materials)?;
                }
                mesh.triangles.push(Triangles { material, triangles, normals });
            }
            7 => {
                let list = c.ptr()?;
                let count = c.u16()? as usize;
                if let Some(l) = list {
                    let mut c = mem.cursor(l);
                    for _ in 0..count {
                        let radius = c.f32()?;
                        let material = loose(&mut c)?;
                        let centre = c.u16()?;
                        c.u16()?;
                        if let Some(m) = material {
                            read_material(mem, m, materials)?;
                        }
                        mesh.spheres.push(Sphere { centre, radius, material });
                    }
                }
            }
            8 => {
                let list = c.ptr()?;
                let count = c.u16()? as usize;
                if let Some(l) = list {
                    let mut c = mem.cursor(l);
                    for _ in 0..count {
                        let (min, max) = (c.u16()?, c.u16()?);
                        let material = loose(&mut c)?;
                        if let Some(m) = material {
                            read_material(mem, m, materials)?;
                        }
                        mesh.boxes.push(AlignedBox { min, max, material });
                    }
                }
            }
            // sprites, points, lines, cones…: nothing to stand on
            _ => {}
        }
    }
    Ok(mesh)
}

fn read_material(mem: &Memory, at: Ptr, materials: &mut HashMap<Ptr, Material>) -> Result<()> {
    if materials.contains_key(&at) {
        return Ok(());
    }
    let mut c = mem.cursor(at);
    let sound = c.u32()?;
    let collide = match loose(&mut c)? {
        Some(p) => {
            let mut c = mem.cursor(p);
            let (kind, flags) = (c.u16()?, c.u16()?);
            let direction = [c.f32()?, c.f32()?, c.f32()?];
            let coefficient = c.f32()?;
            let ai_type = c.u32()?;
            Some(CollideMaterial { kind, flags, direction, coefficient, ai_type })
        }
        None => None,
    };
    materials.insert(at, Material { sound, collide });
    Ok(())
}

/// What a character carries to collide with: for each kind of zone, its
/// meshes (see [`Mesh`]).
#[derive(Debug, Clone, Default)]
pub struct CollSet {
    /// Detection zones: what hurts others.
    pub zdd: Vec<Mesh>,
    /// Exchange zones.
    pub zde: Vec<Mesh>,
    /// Movement zones: the body that moves through the level.
    pub zdm: Vec<Mesh>,
    /// Static zones.
    pub zdr: Vec<Mesh>,
}

impl CollSet {
    /// Reads the collision set at `at` (the pointer at 0x14 of a character).
    /// Materials the meshes name are added to `materials`.
    pub fn read(mem: &Memory, at: Ptr, materials: &mut HashMap<Ptr, Material>) -> Result<CollSet> {
        let mut c = mem.cursor(at);
        let lists = [c.ptr()?, c.ptr()?, c.ptr()?, c.ptr()?];
        let mut read_list = |list: Option<Ptr>| -> Result<Vec<Mesh>> {
            let Some(list) = list else { return Ok(Vec::new()) };
            let header = mem.cursor(list).list()?;
            if header.count > 64 {
                return Err(Error::Format(format!("collision set at {at}: a zone list with {} entries", header.count)));
            }
            let mut meshes = Vec::new();
            let mut next = header.head;
            while let Some(entry) = next {
                if meshes.len() as u32 >= header.count {
                    break;
                }
                // a list that only goes forward: the next entry, then the mesh
                let mut e = mem.cursor(entry);
                next = e.ptr()?;
                if let Some(mesh) = e.ptr()? {
                    meshes.push(read_mesh(mem, mesh, materials)?);
                }
            }
            Ok(meshes)
        };
        // the order the game stores them in: detection, exchange, movement, static
        Ok(CollSet { zdd: read_list(lists[0])?, zde: read_list(lists[1])?, zdm: read_list(lists[2])?, zdr: read_list(lists[3])? })
    }
}
