//! Colliders: the messages characters leave each other. A script writes one
//! into another character (`"Rayman".(SetColliderType(50, 14))`, then its
//! numbers, vectors and characters); the receiver notices it with
//! `HitByCollider()`, reads it with `GetColliderType()`, `GetColliderReal(i)`
//! and the like, and clears it with `ReinitCollider()`.
//!
//! The first number of every write is a priority: a message only replaces or
//! fills one of the same or a lower priority. That is how a cut scene keeps
//! the camera (priority 500) while Rayman tells it every tick how to follow
//! him (priority 100), until the cut scene hands it back. Which kinds there
//! are is the scripts' business: for Rayman 14 is the walk into a level, 13
//! a teleport, 0 being hurt; for the camera 3 is following Rayman.

use glam::Vec3;

use crate::value::Value;
use crate::world::{ActorId, World};

/// How many numbers, vectors and characters a message holds.
const SLOTS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    /// True from the moment a `SetCollider*` write is accepted until
    /// `HitByCollider()` consumes it (or `ReinitCollider()` clears it).
    /// Matches `Rayman3.exe` (`0x4f6aa7` -> `0x4622a0` / `0x462370`), where
    /// `HitByCollider()` resets the pending priority byte to 0 while leaving
    /// `kind`, `reals`, `vectors`, and `actors` intact for subsequent reads.
    pub hit: bool,
    pub priority: i32,
    pub kind: i32,
    pub reals: [f32; SLOTS],
    pub vectors: [Vec3; SLOTS],
    pub actors: [Option<ActorId>; SLOTS],
}

impl Collider {
    fn new(priority: i32, kind: i32) -> Collider {
        Collider {
            hit: true,
            priority,
            kind,
            reals: [0.0; SLOTS],
            vectors: [Vec3::ZERO; SLOTS],
            actors: [None; SLOTS],
        }
    }
}

fn slot(v: &Value) -> Option<usize> {
    usize::try_from(v.int()).ok().filter(|&i| i < SLOTS)
}

impl World {
    /// The message being written with `priority`, if it may be: none is
    /// waiting, or the waiting one doesn't rank higher.
    fn collider_to_fill(&mut self, a: ActorId, priority: i32) -> Option<&mut Collider> {
        let c = &mut self.actors[a].collider;
        match c {
            Some(m) if m.priority > priority => None,
            Some(m) => {
                m.hit = true;
                m.priority = priority;
                Some(m)
            }
            None => {
                *c = Some(Collider::new(priority, 0));
                c.as_mut()
            }
        }
    }

    pub(crate) fn collider_condition(&mut self, name: &str, me: ActorId) -> Option<bool> {
        Some(match name {
            "HitByCollider" => {
                let god_player = self.cheats.god_mode && self.is_player_actor(me);
                if let Some(c) = self.actors[me].collider.as_mut() {
                    let was_hit = c.hit;
                    c.hit = false;
                    c.priority = 0;
                    if god_player && c.kind == 0 {
                        false
                    } else {
                        was_hit
                    }
                } else {
                    false
                }
            }
            _ => return None,
        })
    }

    pub(crate) fn collider_function(&mut self, name: &str, args: &[Value], me: ActorId) -> Option<Value> {
        let c = self.actors[me].collider;
        let i = args.first().and_then(slot);
        Some(match name {
            "GetColliderType" => Value::Int(c.map_or(0, |c| c.kind)),
            "GetColliderReal" => Value::Float(c.zip(i).map_or(0.0, |(c, i)| c.reals[i])),
            "GetColliderVector" => Value::Vector(c.zip(i).map_or(Vec3::ZERO, |(c, i)| c.vectors[i])),
            "GetColliderActor" => match c.zip(i).and_then(|(c, i)| c.actors[i]) {
                Some(a) => Value::Ptr(Some(self.actors[a].data)),
                None => Value::NOBODY,
            },
            _ => return None,
        })
    }

    pub(crate) fn collider_procedure(&mut self, name: &str, args: &[Value], me: ActorId) -> bool {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let priority = arg(0).int();
        match name {
            "SetColliderType" => {
                let kind = arg(1).int();
                if let Some(m) = self.collider_to_fill(me, priority) {
                    m.kind = kind;
                }
            }
            "SetColliderReal" => {
                if let Some(i) = slot(&arg(1)) {
                    let mut value = arg(2).float();
                    let ohk_target = self.cheats.one_hit_kill
                        && i == 0
                        && value > 0.0
                        && !self.is_player_or_global(me)
                        && !self.is_system_actor(me);
                    if let Some(m) = self.collider_to_fill(me, priority) {
                        if ohk_target && m.kind == 0 {
                            value = value.max(255.0);
                        }
                        m.reals[i] = value;
                    }
                }
            }
            "SetColliderVector" => {
                if let Some(i) = slot(&arg(1)) {
                    let value = arg(2).vector();
                    if let Some(m) = self.collider_to_fill(me, priority) {
                        m.vectors[i] = value;
                    }
                }
            }
            "SetColliderActor" => {
                if let Some(i) = slot(&arg(1)) {
                    let who = self.actor_of_value(&arg(2));
                    if let Some(m) = self.collider_to_fill(me, priority) {
                        m.actors[i] = who;
                    }
                }
            }
            "ReinitCollider" => self.actors[me].collider = None,
            _ => return false,
        }
        true
    }
}
