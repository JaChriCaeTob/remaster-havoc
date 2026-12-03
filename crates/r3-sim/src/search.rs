//! What scripts look for around a character: the nearest one with some
//! custom bits set (`PersoLePlusProche`, and `…Extended` for the upper 32
//! bits), within the range the mind gave (`ACTIndiquePlageValeur`) and
//! leaving out the one it named (`SetCharacterNotResearched`). The exe
//! searches the characters of the sector and its neighbours (0x4d2860,
//! 0x4d22b0); here every character in the level is a candidate, which only
//! differs past the neighbouring sectors.
use crate::value::Value;
use crate::world::{ActorId, World};

/// What the mind thinking now searches; each mind starts its turn with none
/// of it (0x45d6e0 clears both before the reflex).
#[derive(Debug, Clone, Copy, Default)]
pub struct Search {
    /// Nearer than this is left out, farther than that too (0: no limit).
    pub range: (f32, f32),
    pub skip: Option<ActorId>,
}

impl World {
    pub(crate) fn search_function(&mut self, name: &str, args: &[Value], me: ActorId) -> Option<Value> {
        let shift = match name {
            "PersoLePlusProche" => 0,
            "PersoLePlusProcheExtended" => 32,
            _ => return None,
        };
        let mask = (args.first().map_or(0, |v| v.int()) as u32 as u64) << shift;
        Some(Value::Ptr(self.nearest(me, mask).map(|a| self.actors[a].data)))
    }

    /// The character nearest to `me` with all the custom bits of `mask` set,
    /// within the search range.
    pub fn nearest(&self, me: ActorId, mask: u64) -> Option<ActorId> {
        let from = self.actors[me].position();
        let (near, far) = self.search.range;
        let mut best: Option<(ActorId, f32)> = None;
        for (i, a) in self.actors.iter().enumerate() {
            if i == me || Some(i) == self.search.skip || !a.active || a.template || a.custom_bits & mask != mask {
                continue;
            }
            let d = a.position().distance(from);
            // a limit of about 0 is none (0x4d27ae)
            let inside = (near.abs() < 1e-3 || d > near) && (far.abs() < 1e-3 || d < far);
            if inside && best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }
}
