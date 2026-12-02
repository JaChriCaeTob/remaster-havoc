//! Characters (persos): what they look like and how they move.
//!
//! ```text
//! 3D data:            ptr initial state, ptr current state, ptr state,
//!                     ptr current object list, ptr initial object list,
//!                     ptr family
//! family:             ptr next, ptr previous, ptr header, u32 index,
//! (see `Family`)      0x10 list states, 0x1C list, 0x28 ptr default object
//!                     list, 0x2C list object lists, ..., 0x4E u8 animation bank
//! state (0x34):       ptr next in family, ptr animation reference,
//!                     list transitions, list prohibited states,
//!                     0x20 ptr next state (automatic), ptr, ptr, ptr,
//!                     u8, 0x31 u8 speed (frames a second), u8, u8
//! animation ref:      u16 frames, u8 speed, u8 channels, ptr events,
//!                     ptr morph data, 0x0C u16 animation (in the family's
//!                     bank), u8 events, u8
//! object list:        ptr next, ptr entries, ptr, u16 entry count, u16
//! object list entry:  ptr scale (3 × f32), ptr physical object, u32 a,
//! (0x14)              u16, u16, u32 b; the physical object is valid when
//!                     a or b is non-zero
//! ```
//!
//! A physical object leads to its meshes as for static geometry (visual set,
//! most detailed LOD). Fix characters (Rayman) are placed by the level
//! header's placement list instead of their scene node.

use std::collections::HashMap;

use super::anim::AnimBank;
use super::geometry::{Mat4, Material, Mesh};
use super::memory::{Memory, Ptr};
use super::scene::{NodeId, NodeKind};
use super::Level;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy)]
pub struct State {
    pub at: Ptr,
    /// Animation in the family's bank.
    pub animation: Option<u16>,
    /// Frames a second.
    pub speed: u8,
    /// The state that follows when the animation ends.
    pub next: Option<Ptr>,
}

#[derive(Debug, Clone, Copy)]
pub struct ObjectEntry {
    pub scale: [f32; 3],
    /// The mesh (most detailed LOD) of the entry's physical object.
    pub mesh: Ptr,
}

#[derive(Debug, Clone)]
pub struct CharacterModel {
    pub node: NodeId,
    /// World transformation of the character.
    pub transform: Mat4,
    /// Index into [`Characters::banks`].
    pub bank: usize,
    pub state: Option<Ptr>,
    pub states: HashMap<Ptr, State>,
    /// The current object list's entries, by index.
    pub objects: Vec<Option<ObjectEntry>>,
}

#[derive(Debug, Clone, Default)]
pub struct Characters {
    /// Bank 0 is the fix's, 1 to 4 the level's.
    pub banks: Vec<AnimBank>,
    pub characters: Vec<CharacterModel>,
    pub meshes: HashMap<Ptr, Mesh>,
    pub materials: HashMap<Ptr, Material>,
}

/// A pointer field that may hold a non-pointer value (such as −1).
fn loose_ptr(mem: &Memory, at: Ptr) -> Option<Ptr> {
    mem.pointer_at(at)
}

impl Characters {
    pub fn read(level: &Level) -> Result<Characters> {
        let mem = &level.memory;
        let mut out = Characters::default();
        let fix_banks = match level.fix.animation_bank {
            Some(p) => AnimBank::read_banks(mem, p, 1)?,
            None => vec![AnimBank::default()],
        };
        let level_banks = match level.header.animation_bank {
            Some(p) if Some(p) != level.fix.animation_bank => AnimBank::read_banks(mem, p, 4)?,
            _ => vec![fix_banks[0].clone(); 4],
        };
        out.banks = fix_banks.into_iter().chain(level_banks).collect();

        for (id, node) in level.scene.nodes.iter().enumerate() {
            if node.kind != NodeKind::Character {
                continue;
            }
            let Some(data_3d) = node.character.as_ref().and_then(|c| c.data_3d) else { continue };
            let mut c = mem.cursor(data_3d);
            c.ptr()?; // initial state
            let state = loose_ptr(mem, c.pos());
            c.skip(4)?;
            c.skip(4)?;
            let object_list = loose_ptr(mem, c.pos());
            c.skip(4)?;
            c.skip(4)?;
            let Some(family) = loose_ptr(mem, c.pos()) else { continue };
            let bank = mem.cursor(family.add(0x4E)).u8()? as usize;

            let states = read_states(mem, family)?;
            let mut objects = Vec::new();
            if let Some(list) = object_list {
                let mut l = mem.cursor(list);
                l.ptr()?;
                let entries = l.ptr()?;
                l.ptr()?;
                let count = l.u16()? as usize;
                if let Some(entries) = entries {
                    for i in 0..count {
                        let at = entries.add((i * 0x14) as u32);
                        objects.push(read_entry(mem, at, &mut out)?);
                    }
                }
            }
            let placement = level.header.fix_character_placements.iter().find(|(at, _)| *at == node.at).map(|(_, t)| t.columns);
            let transform = placement.unwrap_or_else(|| level.scene.world_transform(id));
            let state = state.filter(|s| states.contains_key(s));
            out.characters.push(CharacterModel { node: id, transform, bank: bank.min(out.banks.len() - 1), state, states, objects });
        }
        Ok(out)
    }
}

fn read_states(mem: &Memory, family: Ptr) -> Result<HashMap<Ptr, State>> {
    let mut f = mem.cursor(family.add(0x10));
    let list = f.list()?;
    let mut states = HashMap::new();
    let mut at = list.head;
    for _ in 0..list.count {
        let Some(s) = at else { break };
        let mut c = mem.cursor(s);
        let next_in_family = c.ptr()?;
        let anim_ref = c.ptr()?;
        let next = loose_ptr(mem, s.add(0x20));
        let speed = mem.cursor(s.add(0x31)).u8()?;
        let animation = match anim_ref {
            Some(r) => Some(mem.cursor(r.add(0x0C)).u16()?),
            None => None,
        };
        states.insert(s, State { at: s, animation, speed, next });
        at = next_in_family;
    }
    Ok(states)
}

fn read_entry(mem: &Memory, at: Ptr, out: &mut Characters) -> Result<Option<ObjectEntry>> {
    let mut c = mem.cursor(at);
    let scale_at = loose_ptr(mem, c.pos());
    c.skip(4)?;
    let physical = loose_ptr(mem, c.pos());
    c.skip(4)?;
    let a = c.u32()?;
    c.skip(4)?;
    let b = c.u32()?;
    let Some(physical) = physical.filter(|_| a != 0 || b != 0) else { return Ok(None) };
    let scale = match scale_at {
        Some(s) => {
            let mut s = mem.cursor(s);
            [s.f32()?, s.f32()?, s.f32()?]
        }
        None => [1.0; 3],
    };
    let Some(visual_set) = mem.cursor(physical).ptr()? else { return Ok(None) };
    let mut vs = mem.cursor(visual_set);
    vs.u32()?;
    let num_lods = vs.u16()?;
    let kind = vs.u16()?;
    if num_lods == 0 || kind != 0 {
        return Ok(None);
    }
    vs.ptr()?; // LOD distances
    let Some(lods) = vs.ptr()? else { return Ok(None) };
    let Some(mesh_at) = mem.cursor(lods).ptr()? else { return Ok(None) };
    if !out.meshes.contains_key(&mesh_at) {
        let mesh = Mesh::read(mem, mesh_at).map_err(|e| Error::Format(format!("character mesh {mesh_at}: {e}")))?;
        for m in mesh.parts.iter().filter_map(|p| p.material) {
            if !out.materials.contains_key(&m) {
                out.materials.insert(m, Material::read(mem, m)?);
            }
        }
        out.meshes.insert(mesh_at, mesh);
    }
    Ok(Some(ObjectEntry { scale, mesh: mesh_at }))
}
