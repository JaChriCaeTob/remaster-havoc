//! Native audio playback for Rayman 3's DARE sound banks and archives.
//!
//! Runs a stereo software mixer on `cpal`'s default output device with:
//! - lock-free command delivery to the realtime audio callback (the callback
//!   exclusively owns [`MixerState`], eliminating `try_lock` buffer dropouts),
//! - linear-interpolation resampling to the device sample rate,
//! - 3D positional panning and distance rolloff for SFX and voices,
//! - smooth crossfades for music and ambiance themes (including multi-part
//!   `CProgramResData` playlists),
//! - duplicate voice/looping-SFX suppression and stale-decode cancellation,
//! - live playback status sync (`SND_IsVoicePlaying`, `SND_IsMusicPlaying`,
//!   `IsSoundPlaying`, and handle states) back into `r3_sim::World`,
//! - background decoding of `Data.hst` ADPCM streams so the render loop never
//!   stutters, and
//! - graceful silent fallback when no audio device is available (e.g. headless
//!   capture or CI).

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_4;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use glam::Vec3;
use r3_data::sound::{ArchiveKind, AudioArchives, DecodedAudio, EventAction, LangTag, ResolvedSound, SoundBank, Uuid, WaveKey};
use r3_sim::sound::DEFAULT_ROLLOFF;
use r3_sim::{ActorId, SoundCategory, SoundCommand, World};

use crate::settings::AudioSettings;

const MAX_VOICES: usize = 48;

#[derive(Clone)]
struct PlaylistSegment {
    wav_uuid: Uuid,
    audio: Arc<DecodedAudio>,
    gain_linear: f32,
    looping: bool,
}

struct Voice {
    handle: i32,
    event_id: u32,
    target_uuid: Uuid,
    category: SoundCategory,
    actor: Option<ActorId>,
    position: Option<Vec3>,
    rolloff: (f32, f32),
    playlist: Vec<PlaylistSegment>,
    segment_idx: usize,
    loop_playlist: bool,
    cursor: f64,
    fade_gain: f32,
    fade_target: f32,
    fade_rate: f32,
    /// Paused by `SND_PauseAllRequests` / `SND_Pause*` (per-instance, matching
    /// `Rayman3.exe` `0x40a780`, so sounds launched *after* pause play normally).
    paused: bool,
}

impl Voice {
    fn start_fade_out(&mut self, secs: f32) {
        let secs = secs.max(0.02);
        self.fade_target = 0.0;
        self.fade_rate = (self.fade_gain.max(0.05)) / secs;
    }

    fn is_fading_out(&self) -> bool {
        self.fade_target <= 0.0
    }
}

/// Snapshot of active mixer state published by the audio callback for the main
/// thread to sync back into `r3_sim::World`.
#[derive(Clone, Default)]
struct AudioSnapshot {
    voice_playing: bool,
    music_playing: bool,
    /// Non-fading active `(event_id, handle, category)` entries.
    active: Vec<(u32, i32, SoundCategory)>,
}

struct InFlightEntry {
    event_id: u32,
    target_uuid: Uuid,
    wav_uuids: Vec<Uuid>,
    category: SoundCategory,
    actor: Option<ActorId>,
    voice_gen: u64,
}

/// Lock-free commands sent from the main thread and decode worker to the
/// realtime audio callback that exclusively owns [`MixerState`].
enum MixerOp {
    AddVoice(Voice),
    StopTarget { target: Uuid, actor: Option<ActorId> },
    StopCategory(SoundCategory),
    StopActor(ActorId),
    StopAll,
    SetVolume { category: SoundCategory, volume: f32, fade_secs: f32 },
    SetPaused { category: Option<SoundCategory>, paused: bool },
    SetPrevMusicFadeOut(f32),
    SetStereo(bool),
    SetUserSettings(AudioSettings),
    UpdateFrame {
        listener_pos: Vec3,
        listener_right: Vec3,
        fast_forward: bool,
        actor_positions: Vec<(ActorId, Vec3)>,
    },
}

struct MixerState {
    sample_rate: f32,
    voices: Vec<Voice>,
    listener_pos: Vec3,
    listener_right: Vec3,
    /// Per-category script volumes (`0.0..=1.0`): `[Sound, Voice, Music, Ambiance, Menu]`.
    script_volumes: [f32; 5],
    script_volume_targets: [f32; 5],
    script_volume_rates: [f32; 5],
    stereo: bool,
    prev_music_fade_out: f32,
    user: AudioSettings,
    /// Temporary mute while fast-forwarding a cutscene.
    fast_forward_muted: bool,
    /// Shared status snapshot updated via non-blocking `try_lock`.
    snapshot: Arc<Mutex<AudioSnapshot>>,
    /// Shared in-flight decode map; handles are removed only once the voice is
    /// accepted into `self.voices` and published, preventing a 1-frame drop.
    in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
}

impl MixerState {
    fn new(
        sample_rate: f32,
        user: AudioSettings,
        snapshot: Arc<Mutex<AudioSnapshot>>,
        in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
    ) -> Self {
        Self {
            sample_rate,
            voices: Vec::with_capacity(MAX_VOICES),
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            script_volumes: [1.0; 5],
            script_volume_targets: [1.0; 5],
            script_volume_rates: [0.0; 5],
            stereo: true,
            prev_music_fade_out: 1.0,
            user,
            fast_forward_muted: false,
            snapshot,
            in_flight,
        }
    }

    fn cat_index(cat: SoundCategory) -> usize {
        match cat {
            SoundCategory::Sound => 0,
            SoundCategory::Voice => 1,
            SoundCategory::Music | SoundCategory::Jingle => 2,
            SoundCategory::Ambiance => 3,
            SoundCategory::Menu => 4,
        }
    }

    fn effective_bus_gain(&self, cat: SoundCategory) -> f32 {
        if self.user.muted || self.fast_forward_muted {
            return 0.0;
        }
        if cat == SoundCategory::Jingle {
            // Gameplay jingles (powerup pickup/run-out `Play_MJ_Rm_01PowerDown`,
            // cage fanfares) must remain audible even when scripts fade the
            // Music bus or the player lowers music relative to SFX.
            return (self.user.master * self.user.sfx.max(self.user.music)).clamp(0.0, 2.0);
        }
        let user_cat = match cat {
            SoundCategory::Music => self.user.music,
            SoundCategory::Ambiance => self.user.music * 0.85,
            SoundCategory::Voice => self.user.voice,
            SoundCategory::Sound | SoundCategory::Menu | SoundCategory::Jingle => self.user.sfx,
        };
        (self.user.master * user_cat * self.script_volumes[Self::cat_index(cat)]).clamp(0.0, 2.0)
    }

    fn apply_op(&mut self, op: MixerOp) {
        match op {
            MixerOp::AddVoice(voice) => self.add_voice(voice),
            MixerOp::StopTarget { target, actor } => {
                for v in &mut self.voices {
                    let target_matches = v.target_uuid == target || v.playlist.iter().any(|s| s.wav_uuid == target);
                    if target_matches && (actor.is_none() || v.actor == actor || v.actor.is_none()) {
                        v.start_fade_out(0.06);
                    }
                }
            }
            MixerOp::StopCategory(cat) => {
                let fade = if matches!(cat, SoundCategory::Music | SoundCategory::Ambiance) {
                    self.prev_music_fade_out.clamp(0.1, 2.0)
                } else {
                    0.05
                };
                for v in &mut self.voices {
                    if v.category == cat {
                        v.start_fade_out(fade);
                    }
                }
            }
            MixerOp::StopActor(actor) => {
                for v in &mut self.voices {
                    if v.actor == Some(actor) && (v.loop_playlist || v.playlist.iter().any(|s| s.looping)) {
                        v.start_fade_out(0.06);
                    }
                }
            }
            MixerOp::StopAll => {
                for v in &mut self.voices {
                    v.start_fade_out(0.05);
                }
            }
            MixerOp::SetVolume { category, volume, fade_secs } => {
                let idx = Self::cat_index(category);
                let target = volume.clamp(0.0, 1.0);
                self.script_volume_targets[idx] = target;
                if fade_secs <= 0.01 {
                    self.script_volumes[idx] = target;
                    self.script_volume_rates[idx] = 0.0;
                } else {
                    self.script_volume_rates[idx] = (target - self.script_volumes[idx]).abs().max(0.01) / fade_secs;
                }
            }
            MixerOp::SetPaused { category, paused } => {
                // Only pause/resume currently active voice instances (`Rayman3.exe`
                // `0x40a780`): sounds launched *after* `SND_PauseAllRequests()`
                // (e.g. Teensie locket SFX & jingles) start unpaused and play normally.
                for v in &mut self.voices {
                    if category.is_none_or(|c| Self::cat_index(v.category) == Self::cat_index(c)) {
                        v.paused = paused;
                    }
                }
                self.publish_snapshot();
            }
            MixerOp::SetPrevMusicFadeOut(secs) => {
                self.prev_music_fade_out = secs.clamp(0.05, 5.0);
            }
            MixerOp::SetStereo(stereo) => {
                self.stereo = stereo;
            }
            MixerOp::SetUserSettings(user) => {
                self.user = user;
            }
            MixerOp::UpdateFrame {
                listener_pos,
                listener_right,
                fast_forward,
                actor_positions,
            } => {
                self.fast_forward_muted = fast_forward;
                if fast_forward {
                    self.voices.retain(|v| matches!(v.category, SoundCategory::Music | SoundCategory::Ambiance));
                }
                self.listener_pos = listener_pos;
                self.listener_right = listener_right.normalize_or(Vec3::X);
                for v in &mut self.voices {
                    if v.position.is_some() {
                        if let Some(a) = v.actor {
                            if let Some(&(_, pos)) = actor_positions.iter().find(|&&(id, _)| id == a) {
                                v.position = Some(pos);
                            }
                        }
                    }
                }
            }
        }
    }

    fn add_voice(&mut self, voice: Voice) {
        let handle = voice.handle;
        // Music and ambiance: ignore if the exact same track is already playing,
        // otherwise smoothly crossfade out previous tracks on the same bus.
        if matches!(voice.category, SoundCategory::Music | SoundCategory::Ambiance) {
            if self.voices.iter().any(|v| v.category == voice.category && v.event_id == voice.event_id && !v.is_fading_out()) {
                if let Ok(mut map) = self.in_flight.try_lock() {
                    map.remove(&handle);
                }
                return;
            }
            let fade = self.prev_music_fade_out.clamp(0.15, 3.0);
            for existing in &mut self.voices {
                if existing.category == voice.category && !existing.is_fading_out() {
                    existing.start_fade_out(fade);
                }
            }
        }

        // Voice dialogue: ignore duplicate re-triggers of the exact same active
        // line (prevents stutter loops), otherwise replace any previous line cleanly.
        if voice.category == SoundCategory::Voice {
            if self.voices.iter().any(|v| v.category == SoundCategory::Voice && v.event_id == voice.event_id && !v.is_fading_out() && !v.paused) {
                if let Ok(mut map) = self.in_flight.try_lock() {
                    map.remove(&handle);
                }
                return;
            }
            for existing in &mut self.voices {
                if existing.category == SoundCategory::Voice && !existing.is_fading_out() && !existing.paused {
                    existing.start_fade_out(0.04);
                }
            }
        }

        // Looping SFX: never stack duplicate copies of the same looping sound on
        // the same actor (prevents loud phasing/buzzing on wing/motor/aura loops).
        if voice.category == SoundCategory::Sound && voice.loop_playlist {
            if self.voices.iter().any(|v| {
                v.category == SoundCategory::Sound
                    && v.loop_playlist
                    && !v.is_fading_out()
                    && v.actor == voice.actor
                    && (v.event_id == voice.event_id || v.target_uuid == voice.target_uuid)
            }) {
                if let Ok(mut map) = self.in_flight.try_lock() {
                    map.remove(&handle);
                }
                return;
            }
        }

        // One-shot SFX per-actor retrigger / polyphony guard (matching DARE's
        // per-actor resource limits): scripts like `NIK_mPlum` fire bounce SFX
        // on every ground-contact tick during a 200ms settle window. Suppress
        // identical re-triggers within 110ms on the same actor and cap active
        // overlapping copies so rapid bounces never stack and clip loudly.
        if voice.category == SoundCategory::Sound && !voice.loop_playlist && voice.actor.is_some() {
            let mut same_count = 0usize;
            let mut oldest_idx = None;
            let mut too_soon = false;
            for (idx, v) in self.voices.iter().enumerate() {
                if v.category == SoundCategory::Sound
                    && !v.loop_playlist
                    && !v.is_fading_out()
                    && !v.paused
                    && v.actor == voice.actor
                    && (v.event_id == voice.event_id || v.target_uuid == voice.target_uuid)
                {
                    let elapsed_s = if v.segment_idx == 0 {
                        let rate = v.playlist.first().map_or(48_000.0, |s| s.audio.sample_rate.max(1) as f32);
                        v.cursor as f32 / rate
                    } else {
                        1.0
                    };
                    if elapsed_s < 0.11 {
                        too_soon = true;
                        break;
                    }
                    same_count += 1;
                    if oldest_idx.is_none() {
                        oldest_idx = Some(idx);
                    }
                }
            }
            if too_soon {
                if let Ok(mut map) = self.in_flight.try_lock() {
                    map.remove(&handle);
                }
                return;
            }
            if same_count >= 2 {
                if let Some(idx) = oldest_idx {
                    self.voices[idx].start_fade_out(0.03);
                }
            }
        }

        if self.voices.len() >= MAX_VOICES {
            // Drop the oldest non-music SFX voice.
            if let Some(idx) = self
                .voices
                .iter()
                .position(|v| matches!(v.category, SoundCategory::Sound) && v.is_fading_out())
                .or_else(|| self.voices.iter().position(|v| matches!(v.category, SoundCategory::Sound)))
            {
                self.voices.remove(idx);
            } else {
                self.voices.remove(0);
            }
        }
        self.voices.push(voice);
        self.publish_snapshot();
        if let Ok(mut map) = self.in_flight.try_lock() {
            map.remove(&handle);
        }
    }

    fn publish_snapshot(&self) {
        if let Ok(mut snap) = self.snapshot.try_lock() {
            snap.voice_playing = self.voices.iter().any(|v| v.category == SoundCategory::Voice && !v.is_fading_out() && !v.paused);
            snap.music_playing = self.voices.iter().any(|v| v.category == SoundCategory::Music && !v.is_fading_out() && !v.paused);
            snap.active.clear();
            for v in &self.voices {
                if !v.is_fading_out() && !v.paused {
                    snap.active.push((v.event_id, v.handle, v.category));
                }
            }
        }
    }

    fn mix_into(&mut self, out: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let frames = out.len() / channels;
        let dt = 1.0 / self.sample_rate;
        let jingle_active = self.voices.iter().any(|v| v.category == SoundCategory::Jingle && !v.is_fading_out() && !v.paused);

        for f in 0..frames {
            for idx in 0..5 {
                let rate = self.script_volume_rates[idx];
                if rate > 0.0 {
                    let cur = self.script_volumes[idx];
                    let target = self.script_volume_targets[idx];
                    if cur < target {
                        self.script_volumes[idx] = (cur + rate * dt).min(target);
                    } else if cur > target {
                        self.script_volumes[idx] = (cur - rate * dt).max(target);
                    }
                    if (self.script_volumes[idx] - target).abs() <= 1e-4 {
                        self.script_volumes[idx] = target;
                        self.script_volume_rates[idx] = 0.0;
                    }
                }
            }

            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;

            let mut i = 0;
            while i < self.voices.len() {
                if self.voices[i].paused {
                    i += 1;
                    continue;
                }

                let bus_gain = self.effective_bus_gain(self.voices[i].category);
                let duck = if jingle_active && self.voices[i].category == SoundCategory::Music { 0.25 } else { 1.0 };

                // Advance fade envelope.
                let v = &mut self.voices[i];
                if v.fade_gain < v.fade_target {
                    v.fade_gain = (v.fade_gain + v.fade_rate * dt).min(v.fade_target);
                } else if v.fade_gain > v.fade_target {
                    v.fade_gain = (v.fade_gain - v.fade_rate * dt).max(v.fade_target);
                }
                if v.fade_target <= 0.0 && v.fade_gain <= 1e-4 {
                    self.voices.swap_remove(i);
                    continue;
                }

                // Compute 3D attenuation and stereo panning.
                let (gain_l, gain_r) = if let Some(pos) = v.position {
                    let delta = pos - self.listener_pos;
                    let dist = delta.length();
                    let (near, far) = v.rolloff;
                    let atten = if dist <= near {
                        1.0
                    } else if dist >= far {
                        0.0
                    } else {
                        let t = (dist - near) / (far - near).max(0.01);
                        (1.0 - t) * (1.0 - t)
                    };
                    if atten <= 0.0 {
                        (0.0, 0.0)
                    } else if self.stereo && dist > 0.05 {
                        let pan = (delta / dist).dot(self.listener_right).clamp(-1.0, 1.0);
                        let angle = (pan + 1.0) * FRAC_PI_4;
                        (atten * angle.cos(), atten * angle.sin())
                    } else {
                        (atten * 0.7071, atten * 0.7071)
                    }
                } else {
                    (1.0, 1.0)
                };

                // Sample current playlist segment with linear interpolation.
                let Some(seg) = v.playlist.get(v.segment_idx) else {
                    self.voices.swap_remove(i);
                    continue;
                };
                let src_ch = seg.audio.channels.max(1) as usize;
                let src_frames = seg.audio.samples.len() / src_ch;
                if src_frames == 0 {
                    self.voices.swap_remove(i);
                    continue;
                }

                let idx0 = v.cursor as usize;
                if idx0 >= src_frames {
                    // Advance to next segment or loop.
                    if seg.looping && v.playlist.len() == 1 && v.loop_playlist {
                        v.cursor -= src_frames as f64;
                    } else if v.segment_idx + 1 < v.playlist.len() {
                        v.segment_idx += 1;
                        v.cursor = 0.0;
                    } else if v.loop_playlist {
                        v.segment_idx = 0;
                        v.cursor = 0.0;
                    } else {
                        self.voices.swap_remove(i);
                        continue;
                    }
                    i += 1;
                    continue;
                }

                let frac = (v.cursor - idx0 as f64) as f32;
                let idx1 = if idx0 + 1 < src_frames {
                    idx0 + 1
                } else if seg.looping && v.playlist.len() == 1 && v.loop_playlist {
                    0
                } else {
                    idx0
                };
                let scale = bus_gain * duck * v.fade_gain * seg.gain_linear * (1.0 / 32768.0);
                if scale > 1e-6 && (gain_l > 0.0 || gain_r > 0.0) {
                    if src_ch == 1 {
                        let s0 = seg.audio.samples[idx0] as f32;
                        let s1 = seg.audio.samples[idx1] as f32;
                        let s = (s0 + (s1 - s0) * frac) * scale;
                        sum_l += s * gain_l;
                        sum_r += s * gain_r;
                    } else {
                        let l0 = seg.audio.samples[idx0 * 2] as f32;
                        let r0 = seg.audio.samples[idx0 * 2 + 1] as f32;
                        let l1 = seg.audio.samples[idx1 * 2] as f32;
                        let r1 = seg.audio.samples[idx1 * 2 + 1] as f32;
                        let sl = (l0 + (l1 - l0) * frac) * scale;
                        let sr = (r0 + (r1 - r0) * frac) * scale;
                        if v.position.is_some() {
                            let mono = 0.5 * (sl + sr);
                            sum_l += mono * gain_l;
                            sum_r += mono * gain_r;
                        } else if self.stereo {
                            sum_l += sl;
                            sum_r += sr;
                        } else {
                            let mono = 0.5 * (sl + sr);
                            sum_l += mono;
                            sum_r += mono;
                        }
                    }
                }

                v.cursor += seg.audio.sample_rate as f64 / self.sample_rate as f64;
                if (v.cursor as usize) >= src_frames {
                    if seg.looping && v.playlist.len() == 1 && v.loop_playlist {
                        v.cursor -= src_frames as f64;
                    } else if v.segment_idx + 1 < v.playlist.len() {
                        v.segment_idx += 1;
                        v.cursor = 0.0;
                    } else if v.loop_playlist {
                        v.segment_idx = 0;
                        v.cursor = 0.0;
                    } else {
                        self.voices.swap_remove(i);
                        continue;
                    }
                }
                i += 1;
            }

            // Gentle soft-limiter to prevent digital clipping on loud mixes.
            let out_l = soft_clip(sum_l);
            let out_r = soft_clip(sum_r);

            let base = f * channels;
            if channels == 1 {
                out[base] = 0.5 * (out_l + out_r);
            } else {
                out[base] = out_l;
                out[base + 1] = out_r;
                for c in 2..channels {
                    out[base + c] = 0.0;
                }
            }
        }

        self.publish_snapshot();
    }
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    if x.abs() <= 0.85 {
        x
    } else {
        x.signum() * (0.85 + 0.15 * ((x.abs() - 0.85) / 0.15).tanh())
    }
}

struct DecodeRequest {
    handle: i32,
    category: SoundCategory,
    resolved: ResolvedSound,
    actor: Option<ActorId>,
    position: Option<Vec3>,
    rolloff: (f32, f32),
    /// Generation counter for `SoundCategory::Voice` so superseded lines are
    /// dropped before reaching the mixer.
    voice_gen: u64,
}

/// Ambient Knaaren patrol/taunt voicelines (`Play_VD_KN30_Kna2_07_01..10`)
/// emitted by `EbK_Knaaren_Simple` and `ODA_BotKnaaren` across the Knaaren levels.
fn is_knaaren_banter_voice(event_id: u32) -> bool {
    matches!(event_id, 0x0063_0028..=0x0063_002d | 0x0063_0043..=0x0063_0046)
}

/// Level-scoped native audio engine driven by `r3_sim::SoundCommand`s.
pub struct AudioEngine {
    bank: SoundBank,
    archives: Arc<AudioArchives>,
    cache: Arc<Mutex<HashMap<WaveKey, Arc<DecodedAudio>>>>,
    op_tx: Option<Sender<MixerOp>>,
    snapshot: Arc<Mutex<AudioSnapshot>>,
    /// Sounds currently queued/decoding on the background thread or awaiting
    /// mixer pickup.
    in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
    /// Monotonic generation for `SoundCategory::Voice` to cancel stale decodes.
    voice_gen: Arc<AtomicU64>,
    decode_tx: Option<Sender<DecodeRequest>>,
    /// Keeps the `cpal` stream alive until `AudioEngine` is dropped.
    _stream: Option<cpal::Stream>,
    rng: u64,
    data_dir: std::path::PathBuf,
    lang: LangTag,
    /// Shared cooldown timestamp for ambient Knaaren patrol/taunt voicelines
    /// (`Play_VD_KN30_Kna2_07_01..10`) so multiple Knaaren never chain taunts
    /// back-to-back across rooms with zero silence.
    last_knaaren_banter: Option<std::time::Instant>,
}

impl AudioEngine {
    /// Open audio playback for a level. Always succeeds (degrades to a silent
    /// no-op stream if no output device is available or `RH_NO_AUDIO=1`).
    pub fn start(data_dir: &Path, bank: SoundBank, archives: AudioArchives, user: AudioSettings, lang: LangTag) -> Self {
        let snapshot = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::<i32, InFlightEntry>::new()));
        let voice_gen = Arc::new(AtomicU64::new(0));

        let (op_tx, op_rx) = mpsc::channel::<MixerOp>();
        let (stream, sample_rate) = if std::env::var_os("RH_NO_AUDIO").is_some() {
            log::info!("audio: disabled via RH_NO_AUDIO");
            (None, 44100.0f32)
        } else {
            open_output_stream(user, snapshot.clone(), in_flight.clone(), op_rx)
        };

        let op_tx = stream.as_ref().map(|_| op_tx);
        let archives = Arc::new(archives);
        let cache = Arc::new(Mutex::new(HashMap::<WaveKey, Arc<DecodedAudio>>::new()));

        // Background worker for decoding longer ADPCM streams without blocking
        // the frame loop.
        let decode_tx = if let Some(mixer_tx) = op_tx.clone() {
            let (tx, rx) = mpsc::channel::<DecodeRequest>();
            let archives = archives.clone();
            let cache = cache.clone();
            let in_flight_bg = in_flight.clone();
            let voice_gen_bg = voice_gen.clone();
            std::thread::Builder::new()
                .name("r3-audio-decode".into())
                .spawn(move || {
                    while let Ok(req) = rx.recv() {
                        let handle = req.handle;
                        let cancelled_before = in_flight_bg
                            .lock()
                            .ok()
                            .is_some_and(|m| !m.contains_key(&handle));
                        let stale_voice = req.category == SoundCategory::Voice
                            && req.voice_gen != voice_gen_bg.load(Ordering::Acquire);
                        let mut handed_to_mixer = false;
                        if !cancelled_before && !stale_voice {
                            if let Some(voice) = build_voice(&archives, &cache, req) {
                                let still_valid = in_flight_bg.lock().ok().is_some_and(|m| {
                                    m.get(&handle).is_some_and(|e| {
                                        voice.category != SoundCategory::Voice
                                            || e.voice_gen == voice_gen_bg.load(Ordering::Acquire)
                                    })
                                });
                                if still_valid && mixer_tx.send(MixerOp::AddVoice(voice)).is_ok() {
                                    // Mixer will remove `handle` from `in_flight` once
                                    // the voice is added and published to `snapshot`.
                                    handed_to_mixer = true;
                                }
                            }
                        }
                        if !handed_to_mixer {
                            if let Ok(mut map) = in_flight_bg.lock() {
                                map.remove(&handle);
                            }
                        }
                    }
                })
                .ok();
            Some(tx)
        } else {
            None
        };

        log::info!(
            "audio: {} bank(s) ({:?}), {} events, {} waves, output {}",
            bank.loaded_files.len(),
            bank.loaded_files,
            bank.events.len(),
            bank.waves.len(),
            if stream.is_some() { format!("active @ {} Hz", sample_rate as u32) } else { "silent fallback".into() }
        );

        Self {
            bank,
            archives,
            cache,
            op_tx,
            snapshot,
            in_flight,
            voice_gen,
            decode_tx,
            _stream: stream,
            rng: 0x517c_c1b7_2722_0a95,
            data_dir: data_dir.to_path_buf(),
            lang,
            last_knaaren_banter: None,
        }
    }

    pub fn set_language(&mut self, lang: LangTag) {
        self.lang = lang;
    }

    fn send_op(&self, op: MixerOp) {
        if let Some(tx) = &self.op_tx {
            let _ = tx.send(op);
        }
    }

    pub fn set_user_settings(&mut self, user: AudioSettings) {
        self.send_op(MixerOp::SetUserSettings(user));
    }

    /// Sync DARE event metadata (`Stop_*`, ambiance, and jingle IDs) into `world`.
    pub fn sync_bank_info(&self, world: &mut World) {
        world.set_sound_bank_info(
            self.bank.stop_event_ids(),
            self.bank.ambiance_event_ids(),
            self.bank.jingle_event_ids(),
        );
    }

    /// Update listener transform, moving 3D actor emitters, process queued
    /// script/animation sound commands, and feed playback status back into `world`.
    /// When `fast_forward` is true (cutscene skip), audio output is muted,
    /// transient voices/SFX are dropped, and `world` sees voices as finished so
    /// voice-gated cutscenes advance immediately without stalling.
    pub fn update(&mut self, world: &mut World, listener_pos: Vec3, listener_right: Vec3, fast_forward: bool) {
        let commands = world.take_sound_commands();

        if fast_forward {
            self.voice_gen.fetch_add(1, Ordering::AcqRel);
            if let Ok(mut map) = self.in_flight.lock() {
                map.retain(|_, e| matches!(e.category, SoundCategory::Music | SoundCategory::Ambiance));
            }
        }

        let actor_positions: Vec<(ActorId, Vec3)> = world
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.active)
            .map(|(i, a)| (i, a.position()))
            .collect();

        self.send_op(MixerOp::UpdateFrame {
            listener_pos,
            listener_right,
            fast_forward,
            actor_positions,
        });

        for cmd in commands {
            if fast_forward
                && matches!(
                    cmd,
                    SoundCommand::Play {
                        category: SoundCategory::Sound | SoundCategory::Voice | SoundCategory::Jingle | SoundCategory::Menu,
                        ..
                    }
                )
            {
                continue;
            }
            self.handle_command(cmd, listener_pos);
        }

        if fast_forward {
            world.set_sound_playback_state(false, false, &[], &[]);
        } else if self._stream.is_some() {
            // Only drive World's live playback state when we actually have a live
            // audio stream (otherwise keep World's headless fallback timers so
            // headless runs advance through voice-gated cutscenes!).
            let (mut vp, mp, mut events, mut handles) = match self.snapshot.lock() {
                Ok(s) => {
                    let evs: Vec<u32> = s.active.iter().map(|&(e, _, _)| e).collect();
                    let hs: Vec<i32> = s.active.iter().map(|&(_, h, _)| h).collect();
                    (s.voice_playing, s.music_playing, evs, hs)
                }
                Err(_) => (false, false, Vec::new(), Vec::new()),
            };
            if let Ok(map) = self.in_flight.lock() {
                let cur_gen = self.voice_gen.load(Ordering::Acquire);
                for (&h, e) in map.iter() {
                    if e.category == SoundCategory::Voice && e.voice_gen != cur_gen {
                        continue;
                    }
                    if e.category == SoundCategory::Voice {
                        vp = true;
                    }
                    events.push(e.event_id);
                    handles.push(h);
                }
            }
            world.set_sound_playback_state(vp, mp, &events, &handles);
        }
    }

    fn is_event_active_on_bus(&self, category: SoundCategory, event_id: u32) -> bool {
        if let Ok(s) = self.snapshot.lock() {
            if s.active.iter().any(|&(ev, _, cat)| cat == category && ev == event_id) {
                return true;
            }
        }
        if let Ok(map) = self.in_flight.lock() {
            let cur_gen = self.voice_gen.load(Ordering::Acquire);
            if map.values().any(|e| {
                e.category == category && e.event_id == event_id && (e.category != SoundCategory::Voice || e.voice_gen == cur_gen)
            }) {
                return true;
            }
        }
        false
    }

    fn handle_command(&mut self, cmd: SoundCommand, listener_pos: Vec3) {
        match cmd {
            SoundCommand::Play { handle, category, event_id, actor, position, rolloff } => {
                // Check if this event is a Stop_* event in the DARE bank.
                if let Some(ev) = self.bank.event(event_id) {
                    if ev.action == EventAction::Stop {
                        let target = ev.target;
                        // Also cancel any still-decoding in-flight request matching this target.
                        if let Ok(mut map) = self.in_flight.lock() {
                            map.retain(|_, e| {
                                let matches_target = e.target_uuid == target || e.wav_uuids.contains(&target);
                                let matches_actor = actor.is_none() || e.actor == actor || e.actor.is_none();
                                !(matches_target && matches_actor)
                            });
                        }
                        self.send_op(MixerOp::StopTarget { target, actor });
                        return;
                    }
                }

                // Avoid restarting music, ambiance, or an identical voice line
                // that is already actively playing or decoding.
                if matches!(category, SoundCategory::Music | SoundCategory::Ambiance | SoundCategory::Voice)
                    && self.is_event_active_on_bus(category, event_id)
                {
                    return;
                }

                // Player pickup chimes & HUD alerts are emitted either from a
                // parked cheap-character manager (`NIK_mPickup` 100-300u away from
                // the collected gem!) or from Rayman/GenGratificator. Play them as
                // crisp 2D non-attenuated HUD SFX (`position = None`, `actor = None`)
                // so distance never silences them and rapid gem trails arpeggiate
                // cleanly without hitting the per-actor bounce retrigger guard.
                let is_hud_2d_sfx = matches!(
                    event_id,
                    0x000b_0046 // Play_RSb_TimerOffAlert01 (suit expiry alert)
                    | 0x0055_0000 // Play_OI_PickUp01 (generic pickup)
                    | 0x0055_0014 // Play_OIr_Locket01 (cage medallion lock-in)
                    | 0x0055_0015 // Play_OI_Diamond01 (yellow/red/green gem)
                    | 0x0055_0016 // Play_OI_Diamond02 (gem)
                    | 0x0055_0017 // Play_OI_Diamond03 (gem)
                    | 0x0055_0019 // Play_OIr_LocketGem01 (cage medallion chime)
                    | 0x0052_0025 // LAU_mLums red lum heal chime
                );

                // Ambient Knaaren patrol/taunt voicelines (`Play_VD_KN30_Kna2_07_01..10`)
                // are triggered independently every 8s by every `EbK_Knaaren_Simple`
                // and `ODA_BotKnaaren` in `Knaar_10`/`Knaar_20`/`Knaar_30`. Spatialize
                // and distance-cull them in 3D and enforce a shared banter cooldown
                // while keeping story/cutscene/companion dialogue crisp 2D.
                let is_knaaren_banter = category == SoundCategory::Voice && is_knaaren_banter_voice(event_id);
                if is_knaaren_banter {
                    if let Some(prev) = self.last_knaaren_banter {
                        if prev.elapsed() < std::time::Duration::from_secs(16) {
                            return;
                        }
                    }
                }

                // Skip faraway 3D one-shot SFX (and distant Knaaren banter) before decoding.
                let rolloff = if is_knaaren_banter {
                    (7.0, 36.0)
                } else {
                    rolloff.unwrap_or(DEFAULT_ROLLOFF)
                };
                if (category == SoundCategory::Sound && !is_hud_2d_sfx) || is_knaaren_banter {
                    if let Some(pos) = position {
                        if pos.distance(listener_pos) > rolloff.1 * 1.15 {
                            return;
                        }
                    }
                }

                self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let Some(resolved) = self.bank.resolve(event_id, self.lang, self.rng) else {
                    return;
                };
                if is_knaaren_banter {
                    self.last_knaaren_banter = Some(std::time::Instant::now());
                }

                let voice_gen = if category == SoundCategory::Voice {
                    self.voice_gen.fetch_add(1, Ordering::AcqRel) + 1
                } else {
                    0
                };

                let req = DecodeRequest {
                    handle,
                    category,
                    resolved,
                    actor: if is_hud_2d_sfx { None } else { actor },
                    position: ((matches!(category, SoundCategory::Sound) && !is_hud_2d_sfx) || is_knaaren_banter)
                        .then_some(position)
                        .flatten(),
                    rolloff,
                    voice_gen,
                };

                // Decode small cached/PCM SFX inline for zero latency; offload
                // Data.hst ADPCM music/voices to the decode worker thread.
                let is_small_pcm = req.resolved.segments.len() == 1
                    && req.resolved.segments[0].wave.archive == ArchiveKind::Hos
                    && req.resolved.segments[0].wave.data_size <= 131_072;

                if is_small_pcm {
                    if let Some(voice) = build_voice(&self.archives, &self.cache, req) {
                        // Also record immediately in the snapshot so the current
                        // frame sees it active even before the next callback.
                        if let Ok(mut snap) = self.snapshot.lock() {
                            if voice.category == SoundCategory::Voice {
                                snap.voice_playing = true;
                            } else if voice.category == SoundCategory::Music {
                                snap.music_playing = true;
                            }
                            snap.active.push((voice.event_id, voice.handle, voice.category));
                        }
                        self.send_op(MixerOp::AddVoice(voice));
                    }
                } else if let Some(tx) = &self.decode_tx {
                    let target_uuid = req.resolved.target_uuid;
                    let wav_uuids: Vec<Uuid> = req.resolved.segments.iter().map(|s| s.wav_uuid).collect();
                    if let Ok(mut map) = self.in_flight.lock() {
                        map.insert(
                            handle,
                            InFlightEntry {
                                event_id,
                                target_uuid,
                                wav_uuids,
                                category,
                                actor,
                                voice_gen,
                            },
                        );
                    }
                    if tx.send(req).is_err() {
                        if let Ok(mut map) = self.in_flight.lock() {
                            map.remove(&handle);
                        }
                    }
                }
            }
            SoundCommand::StopCategory(cat) => {
                if cat == SoundCategory::Voice {
                    self.voice_gen.fetch_add(1, Ordering::AcqRel);
                }
                if let Ok(mut map) = self.in_flight.lock() {
                    map.retain(|_, e| e.category != cat);
                }
                if let Ok(mut snap) = self.snapshot.lock() {
                    snap.active.retain(|&(_, _, c)| c != cat);
                    if cat == SoundCategory::Voice {
                        snap.voice_playing = false;
                    } else if cat == SoundCategory::Music {
                        snap.music_playing = false;
                    }
                }
                self.send_op(MixerOp::StopCategory(cat));
            }
            SoundCommand::StopActor(actor) => {
                if let Ok(mut map) = self.in_flight.lock() {
                    map.retain(|_, e| e.actor != Some(actor));
                }
                self.send_op(MixerOp::StopActor(actor));
            }
            SoundCommand::StopAll => {
                self.voice_gen.fetch_add(1, Ordering::AcqRel);
                if let Ok(mut map) = self.in_flight.lock() {
                    map.clear();
                }
                if let Ok(mut snap) = self.snapshot.lock() {
                    snap.voice_playing = false;
                    snap.music_playing = false;
                    snap.active.clear();
                }
                self.send_op(MixerOp::StopAll);
            }
            SoundCommand::SetVolume { category, volume, fade_secs } => {
                self.send_op(MixerOp::SetVolume { category, volume, fade_secs });
            }
            SoundCommand::SetPaused { category, paused } => {
                self.send_op(MixerOp::SetPaused { category, paused });
            }
            SoundCommand::SetPrevMusicFadeOut(secs) => {
                self.send_op(MixerOp::SetPrevMusicFadeOut(secs));
            }
            SoundCommand::SetStereo(stereo) => {
                self.send_op(MixerOp::SetStereo(stereo));
            }
            SoundCommand::LoadBank(name) => {
                let _ = self.bank.merge_named_bank(&self.data_dir, &name);
            }
            SoundCommand::UnloadBank(_) => {}
        }
    }
}

fn build_voice(
    archives: &AudioArchives,
    cache: &Mutex<HashMap<WaveKey, Arc<DecodedAudio>>>,
    req: DecodeRequest,
) -> Option<Voice> {
    let mut playlist = Vec::with_capacity(req.resolved.segments.len());
    for seg in &req.resolved.segments {
        let cached = cache.lock().ok().and_then(|c| c.get(&seg.wave.key).cloned());
        let audio = match cached {
            Some(a) => a,
            None => match archives.decode(&seg.wave) {
                Ok(decoded) => {
                    let arc = Arc::new(decoded);
                    if let Ok(mut c) = cache.lock() {
                        // Keep decoded cache bounded (~256 unique waves).
                        if c.len() > 256 {
                            c.clear();
                        }
                        c.insert(seg.wave.key, arc.clone());
                    }
                    arc
                }
                Err(e) => {
                    log::debug!("audio decode failed for {}: {e}", seg.wav_name);
                    continue;
                }
            },
        };
        let is_timer_alert = req.resolved.event_id == 0x000b_0046;
        // `RSb_TimerOffAlert01` is recorded at -31 dB RMS with flags=0x14 (non-looping)
        // even though it is stopped by `Stop_RSb_TimerOffAlert01` (0x000b0047) after 2s.
        // Boost to match normal SFX level and loop cleanly until stopped.
        let gain_linear = if is_timer_alert { seg.gain_linear * 3.0 } else { seg.gain_linear };
        let seg_looping = (seg.looping || is_timer_alert) && req.category != SoundCategory::Voice;
        playlist.push(PlaylistSegment {
            wav_uuid: seg.wav_uuid,
            audio,
            gain_linear,
            looping: seg_looping,
        });
    }
    if playlist.is_empty() {
        return None;
    }

    let is_jingle = req.category == SoundCategory::Jingle || req.resolved.event_name.starts_with("Play_MJ");
    let loop_playlist = !is_jingle
        && req.category != SoundCategory::Voice
        && (matches!(req.category, SoundCategory::Music | SoundCategory::Ambiance)
            || playlist.iter().any(|s| s.looping));
    let fade_in = matches!(req.category, SoundCategory::Music | SoundCategory::Ambiance);

    Some(Voice {
        handle: req.handle,
        event_id: req.resolved.event_id,
        target_uuid: req.resolved.target_uuid,
        category: req.category,
        actor: req.actor,
        position: req.position,
        rolloff: req.rolloff,
        playlist,
        segment_idx: 0,
        loop_playlist,
        cursor: 0.0,
        // Gentle 3ms anti-click ramp on SFX/voice starts; 250ms fade-in on music/ambiance.
        fade_gain: 0.0,
        fade_target: 1.0,
        fade_rate: if fade_in { 4.0 } else { 300.0 },
        paused: false,
    })
}

fn open_output_stream(
    user: AudioSettings,
    snapshot: Arc<Mutex<AudioSnapshot>>,
    in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
    op_rx: Receiver<MixerOp>,
) -> (Option<cpal::Stream>, f32) {
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        log::warn!("audio: no default output device; continuing silently");
        return (None, 44100.0);
    };
    let config = match device.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("audio: default_output_config failed ({e}); continuing silently");
            return (None, 44100.0);
        }
    };
    let sample_rate = config.sample_rate() as f32;
    let channels = config.channels() as usize;
    let mut mixer = MixerState::new(sample_rate, user, snapshot, in_flight);
    let err_fn = |err| log::warn!("audio stream error: {err}");

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            config.into(),
            move |data: &mut [f32], _| {
                while let Ok(op) = op_rx.try_recv() {
                    mixer.apply_op(op);
                }
                mixer.mix_into(data, channels);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [i16], _| {
                    while let Ok(op) = op_rx.try_recv() {
                        mixer.apply_op(op);
                    }
                    scratch.resize(data.len(), 0.0f32);
                    mixer.mix_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [u16], _| {
                    while let Ok(op) = op_rx.try_recv() {
                        mixer.apply_op(op);
                    }
                    scratch.resize(data.len(), 0.0f32);
                    mixer.mix_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = ((src.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
                    }
                },
                err_fn,
                None,
            )
        }
        other => {
            log::warn!("audio: unsupported sample format {other:?}; continuing silently");
            return (None, sample_rate);
        }
    };

    match stream {
        Ok(s) => {
            if let Err(e) = s.play() {
                log::warn!("audio: stream.play() failed ({e}); continuing silently");
                return (None, sample_rate);
            }
            (Some(s), sample_rate)
        }
        Err(e) => {
            log::warn!("audio: build_output_stream failed ({e}); continuing silently");
            (None, sample_rate)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_tone(sample_rate: u32, frames: usize, amp: i16) -> Arc<DecodedAudio> {
        Arc::new(DecodedAudio {
            sample_rate,
            channels: 1,
            samples: vec![amp; frames],
        })
    }

    #[test]
    fn spatial_panning_and_rolloff() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap, inflight);
        mixer.listener_pos = Vec3::ZERO;
        mixer.listener_right = Vec3::X;

        // Place a mono sound to the right of the listener within near radius.
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 1,
            target_uuid: (3, 1),
            category: SoundCategory::Sound,
            actor: None,
            position: Some(Vec3::new(3.0, 0.0, 0.0)),
            rolloff: (6.0, 50.0),
            playlist: vec![PlaylistSegment { wav_uuid: (3, 1), audio: test_tone(48000, 256, 16384), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_playlist: false,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 100.0,
            paused: false,
        });

        let mut buf = vec![0.0f32; 64 * 2];
        mixer.mix_into(&mut buf, 2);
        let l = buf[0];
        let r = buf[1];
        assert!(r > 0.4, "right channel should carry full signal: {r}");
        assert!(l.abs() < 0.01, "left channel should be near silent when panned hard right: {l}");

        // Move beyond far rolloff -> silent.
        mixer.voices[0].position = Some(Vec3::new(100.0, 0.0, 0.0));
        buf.fill(0.0);
        mixer.mix_into(&mut buf, 2);
        assert_eq!(buf[0], 0.0);
        assert_eq!(buf[1], 0.0);
    }

    #[test]
    fn music_crossfade_and_status_flags() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap.clone(), inflight);
        mixer.prev_music_fade_out = 0.2;

        let make_music = |id: u32| Voice {
            handle: id as i32,
            event_id: id,
            target_uuid: (3, id),
            category: SoundCategory::Music,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, id), audio: test_tone(48000, 48000, 12000), gain_linear: 1.0, looping: true }],
            segment_idx: 0,
            loop_playlist: true,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 4.0,
            paused: false,
        };

        mixer.add_voice(make_music(10));
        assert!(snap.lock().unwrap().music_playing);
        mixer.add_voice(make_music(20));
        assert_eq!(mixer.voices.len(), 2);
        assert!(mixer.voices[0].is_fading_out(), "previous music should fade out");
        assert!(!mixer.voices[1].is_fading_out());

        // Advance 0.3 seconds -> old music finishes fading and is removed.
        let mut buf = vec![0.0f32; (48000 * 3 / 10) * 2];
        mixer.mix_into(&mut buf, 2);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].event_id, 20);
        assert!(snap.lock().unwrap().music_playing);
    }

    #[test]
    fn duplicate_voice_and_looping_sfx_do_not_stutter_or_stack() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap.clone(), inflight);

        let make_voice = |handle: i32, ev: u32| Voice {
            handle,
            event_id: ev,
            target_uuid: (3, ev),
            category: SoundCategory::Voice,
            actor: Some(5),
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, ev), audio: test_tone(48000, 48000, 12000), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_playlist: false,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        };

        mixer.add_voice(make_voice(1, 0x470051));
        let mut buf = vec![0.0f32; 1024 * 2];
        mixer.mix_into(&mut buf, 2);
        let cursor_after = mixer.voices[0].cursor;
        // Re-triggering the exact same active voice event must NOT restart or stack it.
        mixer.add_voice(make_voice(2, 0x470051));
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].cursor, cursor_after);
        assert!(snap.lock().unwrap().active.iter().any(|&(ev, _, _)| ev == 0x470051));

        // Looping SFX on the same actor must not stack duplicate copies.
        let make_loop = |handle: i32| Voice {
            handle,
            event_id: 0x460002,
            target_uuid: (3, 0x460000),
            category: SoundCategory::Sound,
            actor: Some(7),
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 0x460000), audio: test_tone(48000, 4800, 8000), gain_linear: 1.0, looping: true }],
            segment_idx: 0,
            loop_playlist: true,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        };
        mixer.add_voice(make_loop(10));
        mixer.add_voice(make_loop(11));
        assert_eq!(mixer.voices.iter().filter(|v| v.event_id == 0x460002).count(), 1);

        // Rapid same-actor one-shot SFX spam (e.g. plum bouncing on every tick
        // while settling) must not stack overlapping voices within 110ms.
        let make_bounce = |handle: i32| Voice {
            handle,
            event_id: 0x370008,
            target_uuid: (3, 0x370008),
            category: SoundCategory::Sound,
            actor: Some(9),
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 0x370008), audio: test_tone(48000, 24000, 10000), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_playlist: false,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        };
        mixer.add_voice(make_bounce(12));
        mixer.add_voice(make_bounce(13));
        mixer.add_voice(make_bounce(14));
        assert_eq!(mixer.voices.iter().filter(|v| v.event_id == 0x370008).count(), 1);
        // After > 110ms (6000 frames @ 48 kHz), a genuine follow-up bounce plays normally.
        let mut bounce_buf = vec![0.0f32; 6000 * 2];
        mixer.mix_into(&mut bounce_buf, 2);
        mixer.add_voice(make_bounce(15));
        assert_eq!(mixer.voices.iter().filter(|v| v.event_id == 0x370008).count(), 2);

        // Pausing all requests must pause existing voices while letting newly
        // started sounds (like Teensie locket SFX/jingles) play normally.
        mixer.apply_op(MixerOp::SetPaused { category: None, paused: true });
        assert!(mixer.voices.iter().all(|v| v.paused));
        assert!(!snap.lock().unwrap().voice_playing, "paused voices must not block new voice checks");
        mixer.add_voice(Voice {
            handle: 20,
            event_id: 0x550014,
            target_uuid: (3, 0x550014),
            category: SoundCategory::Sound,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 0x550014), audio: test_tone(48000, 256, 16000), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_playlist: false,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        let mut locket_buf = vec![0.0f32; 64 * 2];
        mixer.mix_into(&mut locket_buf, 2);
        assert!(locket_buf.iter().any(|&s| s.abs() > 0.1), "sounds started after SND_PauseAllRequests must play");
    }

    #[test]
    fn knaaren_banter_voice_ids_are_classified_separately_from_story_voices() {
        for id in (0x0063_0028..=0x0063_002d).chain(0x0063_0043..=0x0063_0046) {
            assert!(is_knaaren_banter_voice(id), "expected Knaaren taunt {id:#x} to be rate-limited & 3D-culled");
        }
        // Story/cutscene/Globox/Murfy voices must never be classified as Knaaren patrol banter.
        for id in [0x0047_0051, 0x0063_0001, 0x0063_0027, 0x0063_002e, 0x0063_0042, 0x0063_0047] {
            assert!(!is_knaaren_banter_voice(id), "story voice {id:#x} must stay 2D and unthrottled");
        }
    }
}
