//! Real-time in-engine cutscene player (`StartCine`, `IsCinePlaying`,
//! `EndCine`, `CINEGetGenerateEvent`).
//!
//! Cutscenes are authored in each level's `CIN_tdstCinematiqueManager`
//! (`r3_data::level::cine::Cinematics`). Each active cutscene drives its
//! participating actors directly from the level's animation bank (`banks[1]`)
//! anchored at each track's `ref_node` world transform, fires timed voice /
//! fade / sound events as frames are crossed, and transitions each actor to
//! its `end_state` / `end_comport` upon completion.

use std::collections::HashMap;

use glam::Mat4;
use r3_data::level::cine::{CineTrack, Cinematics, Cinematique};
use r3_data::level::memory::Ptr;
use r3_data::level::Level;

use crate::sound::SoundCategory;
use crate::world::{custom_bits, ActorId, CineAnimOverride, World};

/// Loaded cutscene catalog and currently playing cutscenes for a [`World`].
#[derive(Debug, Clone, Default)]
pub struct CinePlayer {
    /// Cutscenes indexed by lowercase name.
    pub(crate) catalog: HashMap<String, Cinematique>,
    /// World transforms of every `ref_node` referenced by tracks in the level.
    pub(crate) ref_transforms: HashMap<Ptr, Mat4>,
    /// Currently playing cutscenes.
    pub(crate) active: Vec<ActiveCine>,
}

#[derive(Debug, Clone)]
pub(crate) struct ActiveCine {
    pub name: String,
    pub key: String,
    pub tracks: Vec<ActiveTrack>,
}

#[derive(Debug, Clone)]
pub(crate) struct ActiveTrack {
    pub actor: ActorId,
    pub bank: usize,
    pub a3d: u16,
    pub fps: f32,
    pub frames: f32,
    pub frame: f32,
    pub ref_transform: Mat4,
    pub end_state: Option<Ptr>,
    pub end_comport: Option<Ptr>,
    pub events: Vec<r3_data::level::cine::CineEvent>,
    pub finished: bool,
}

impl CinePlayer {
    pub fn from_level(level: &Level) -> CinePlayer {
        let cinematics = Cinematics::read(level).unwrap_or_default();
        let mut catalog = HashMap::new();
        let mut ref_transforms = HashMap::new();
        for c in cinematics.entries {
            for t in &c.tracks {
                if let Some(rn) = t.ref_node {
                    ref_transforms.entry(rn).or_insert_with(|| {
                        level
                            .scene
                            .nodes
                            .iter()
                            .position(|n| n.at == rn || n.data == Some(rn))
                            .map(|nid| Mat4::from_cols_array_2d(&level.scene.world_transform(nid)))
                            .unwrap_or(Mat4::IDENTITY)
                    });
                }
            }
            catalog.insert(c.name.to_ascii_lowercase(), c);
        }
        CinePlayer { catalog, ref_transforms, active: Vec::new() }
    }

    pub fn is_playing(&self, name: &str) -> bool {
        let key = name.trim().to_ascii_lowercase();
        if key.is_empty() {
            !self.active.is_empty()
        } else {
            self.active.iter().any(|c| c.key == key)
        }
    }

    pub fn active_names(&self) -> Vec<&str> {
        self.active.iter().map(|c| c.name.as_str()).collect()
    }
}

impl World {
    /// Starts a named in-engine cutscene (`StartCine("cine_intro17_01")`).
    pub fn start_cine(&mut self, name: &str) {
        let key = name.trim().to_ascii_lowercase();
        if key.is_empty() || self.cine.active.iter().any(|c| c.key == key) {
            return;
        }
        let Some(def) = self.cine.catalog.get(&key).cloned() else {
            log::debug!("StartCine({name:?}): not found in level cinematics");
            return;
        };
        let mut tracks = Vec::new();
        for t in &def.tracks {
            if let Some(at) = self.bind_cine_track(t) {
                tracks.push(at);
            }
        }
        if tracks.is_empty() {
            return;
        }
        log::info!("StartCine({:?}): {} track(s)", def.name, tracks.len());
        self.cine.active.push(ActiveCine { name: def.name, key, tracks });
    }

    fn bind_cine_track(&mut self, t: &CineTrack) -> Option<ActiveTrack> {
        let perso = t.perso?;
        let actor_id = *self.by_data.get(&perso)?;
        // Level bank 0 is `banks[1]` (fix is `banks[0]`). Fall back to bank 0 if needed.
        let bank = if self.banks.get(1).is_some_and(|b| (t.a3d as usize) < b.a3d.len()) {
            1
        } else if self.banks.first().is_some_and(|b| (t.a3d as usize) < b.a3d.len()) {
            0
        } else {
            return None;
        };
        let ref_transform = t.ref_node.and_then(|rn| self.cine.ref_transforms.get(&rn).copied()).unwrap_or(Mat4::IDENTITY);
        let frames = t
            .frames
            .max(self.banks[bank].frames(t.a3d as usize).unwrap_or(1) as u16)
            .max(1) as f32;
        let fps = (t.fps.max(1)) as f32;
        let actor = &mut self.actors[actor_id];
        actor.active = true;
        actor.spo_flags &= !2; // visible
        actor.custom_bits &= !(custom_bits::NO_ANIM | custom_bits::NOT_ON_SCREEN);
        actor.transform = ref_transform;
        actor.prev_transform = ref_transform;
        actor.speed = glam::Vec3::ZERO;
        actor.blend = None;
        actor.sub_anims.clear();
        actor.cine_anim = Some(CineAnimOverride { bank, a3d: t.a3d, frame: 0.0, fps });
        Some(ActiveTrack {
            actor: actor_id,
            bank,
            a3d: t.a3d,
            fps,
            frames,
            frame: 0.0,
            ref_transform,
            end_state: t.end_state,
            end_comport: t.end_comport,
            events: t.events.clone(),
            finished: false,
        })
    }

    /// Stops a playing cutscene early (`EndCine("cine_intro17_01")`).
    pub fn end_cine(&mut self, name: &str) {
        let key = name.trim().to_ascii_lowercase();
        let mut to_finish = Vec::new();
        let mut remaining = Vec::new();
        for c in std::mem::take(&mut self.cine.active) {
            if key.is_empty() || c.key == key {
                to_finish.push(c);
            } else {
                remaining.push(c);
            }
        }
        self.cine.active = remaining;
        for c in to_finish {
            self.finish_cine(c);
        }
    }

    /// Advances all playing cutscenes by `dt` seconds and emits their timed
    /// voice/fade/sound events.
    pub(crate) fn step_cines(&mut self, dt: f32) {
        self.cine_events.clear();
        if self.cine.active.is_empty() {
            return;
        }
        let mut active = std::mem::take(&mut self.cine.active);
        let mut completed = Vec::new();
        let mut sounds_to_emit: Vec<(u32, ActorId)> = Vec::new();

        for cine in &mut active {
            let mut all_done = true;
            for tr in &mut cine.tracks {
                if tr.finished {
                    continue;
                }
                let before = tr.frame;
                let after = before + dt * tr.fps;
                // Fire events crossed in [before, after) — include frame 0 on first tick.
                let first_tick = before == 0.0;
                for ev in &tr.events {
                    let f = ev.frame as f32;
                    let crossed = if first_tick { f >= 0.0 && f < after.max(0.5) } else { before <= f && f < after };
                    if !crossed {
                        continue;
                    }
                    match ev.id {
                        // Voice cue (`ODA_MultiCineTextLcher` checks `CINEGetGenerateEvent > 0`).
                        200 => {
                            self.cine_events.insert(cine.key.clone(), 1);
                        }
                        // Cutscene fade / bar cues (`CINEGetGenerateEvent < 0`).
                        201 => {
                            self.cine_events.entry(cine.key.clone()).or_insert(-1);
                        }
                        202 => {
                            self.cine_events.entry(cine.key.clone()).or_insert(-2);
                        }
                        // Embedded sound effect (`code == 0xfffffffd`, DARE event ID in `kind`).
                        _ if ev.code == 0xffff_fffd && ev.id < 200 && ev.kind != 0 && ev.kind != u32::MAX => {
                            sounds_to_emit.push((ev.kind, tr.actor));
                        }
                        _ => {}
                    }
                }
                tr.frame = after;
                let clamped = after.min((tr.frames - 1.0).max(0.0));
                if let Some(a) = self.actors.get_mut(tr.actor) {
                    a.transform = tr.ref_transform;
                    a.prev_transform = tr.ref_transform;
                    a.cine_anim = Some(CineAnimOverride { bank: tr.bank, a3d: tr.a3d, frame: clamped, fps: tr.fps });
                }
                if after >= tr.frames {
                    tr.finished = true;
                } else {
                    all_done = false;
                }
            }
            if all_done {
                completed.push(cine.key.clone());
            }
        }

        let mut remaining = Vec::new();
        let mut to_finish = Vec::new();
        for c in active {
            if completed.contains(&c.key) {
                to_finish.push(c);
            } else {
                remaining.push(c);
            }
        }
        self.cine.active = remaining;
        for c in to_finish {
            self.finish_cine(c);
        }
        for (event_id, actor_id) in sounds_to_emit {
            let pos = self.actors[actor_id].position();
            self.sound.emit_play(SoundCategory::Sound, event_id, Some(actor_id), Some(pos));
        }
    }

    fn finish_cine(&mut self, cine: ActiveCine) {
        log::info!("EndCine({:?})", cine.name);
        for tr in cine.tracks {
            // Leave actor at the final world position of its root channel (channel 0)
            // if available so it transitions cleanly into gameplay / next cine.
            let final_pos = self
                .banks
                .get(tr.bank)
                .and_then(|b| b.pose(tr.a3d as usize, (tr.frames - 1.0).max(0.0)).ok())
                .and_then(|p| p.channels.first().map(|c| glam::Mat4::from_cols_array_2d(&c.world)))
                .map(|m| (tr.ref_transform * m).w_axis.truncate());
            if let Some(a) = self.actors.get_mut(tr.actor) {
                a.cine_anim = None;
                if let Some(pos) = final_pos {
                    if pos.is_finite() {
                        a.set_position(pos);
                        a.prev_transform = a.transform;
                    }
                }
            }
            if let Some(st) = tr.end_state {
                if self.states.contains_key(&st) {
                    self.change_action_from(tr.actor, Some(st), false, 0.0, true);
                }
            }
            if let Some(cp) = tr.end_comport {
                self.change_comport(tr.actor, Some(Some(cp)), None);
            }
        }
    }
}
