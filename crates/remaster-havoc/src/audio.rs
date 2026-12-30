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
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use glam::Vec3;
use r3_data::sound::{ArchiveKind, AudioArchives, DecodedAudio, EventAction, LangTag, ResolvedSound, SoundBank, Uuid, WaveKey};
use r3_sim::sound::DEFAULT_ROLLOFF;
use r3_sim::{ActorId, SoundCategory, SoundCommand, World};

use crate::settings::AudioSettings;
use crate::water_activity::WaterSoundEvent;

const MAX_VOICES: usize = 96;

/// Process-wide cache of parsed `FIXE.HXC` base sound banks keyed by canonical
/// `data_dir` path so level transitions avoid re-reading and re-parsing `FIXE.HXC`.
static FIXE_BANK_CACHE: OnceLock<Mutex<HashMap<PathBuf, SoundBank>>> = OnceLock::new();

/// Loads `FIXE.HXC` + `<level_name>.HXC` (plus any `trans/<level_name>.HXC`),
/// reusing a cached parsed `FIXE.HXC` base bank across level loads.
#[allow(dead_code)]
pub fn load_sound_bank_cached(data_dir: &Path, level_name: &str) -> r3_data::Result<SoundBank> {
    let key = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let cache = FIXE_BANK_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cached = {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&key).cloned()
    };
    let mut bank = match cached {
        Some(b) => b,
        None => {
            let loaded = SoundBank::load_for_level(data_dir, "FIXE")?;
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(key, loaded.clone());
            loaded
        }
    };
    if !level_name.eq_ignore_ascii_case("fix") && !level_name.eq_ignore_ascii_case("fixe") {
        bank.merge_named_bank(data_dir, level_name)?;
    }
    Ok(bank)
}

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
    /// First segment to jump back to when wrapping a looping multi-segment
    /// playlist (skips leading `*_In` intro segments after the first pass).
    loop_start_idx: usize,
    loop_playlist: bool,
    /// True for continuous background ambiance theme beds (`Play_ALt_*`,
    /// `Play_ALb_*`, `Play_AL_*`, or `CProgramResData` on `Ambiance`) that
    /// crossfade each other on the Ambiance bus; false for 2D one-shots and
    /// overlay loops (`Play_BDr_Timer*`, `Play_BDb_Timer*`, weather overlays,
    /// earthquakes, arena crowd cheers/boos).
    is_ambiance_bed: bool,
    /// Built-in DARE global semaphore ID (`CEventResData.params[1]`).
    semaphore: Option<u32>,
    /// Playback speed / pitch multiplier (`1.0` nominal; `1.0 ± params[0]` on
    /// pitch-jittered SFX like footsteps and impacts).
    pitch_ratio: f64,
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
    /// Parallel to `active`: `(target_uuid, first_wav_uuid, actor)` so
    /// `EventAction::Stop` can evict stopped voices from `snapshot` immediately
    /// on the main thread without waiting for the next audio callback.
    active_meta: Vec<(Uuid, Option<Uuid>, Option<ActorId>)>,
    /// Audible active `(semaphore_id, category)` pairs (excludes out-of-range
    /// silent looping emitters so distant loops never block nearby sounds).
    active_semaphores: Vec<(u32, SoundCategory)>,
}

/// Lock-free real-time music beat/bass telemetry shared between the audio
/// callback and the viewer/simulation thread.
#[derive(Default)]
struct MusicBeatShared {
    beat_pulse_bits: AtomicU32,
    bass_energy_bits: AtomicU32,
    beat_count: AtomicU32,
    active: AtomicBool,
}

impl MusicBeatShared {
    fn store(&self, beat_pulse: f32, bass_energy: f32, beat_count: u32, active: bool) {
        self.beat_pulse_bits.store(beat_pulse.to_bits(), Ordering::Relaxed);
        self.bass_energy_bits.store(bass_energy.to_bits(), Ordering::Relaxed);
        self.beat_count.store(beat_count, Ordering::Relaxed);
        self.active.store(active, Ordering::Relaxed);
    }

    fn load(&self) -> (f32, f32, u32, bool) {
        (
            f32::from_bits(self.beat_pulse_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.bass_energy_bits.load(Ordering::Relaxed)),
            self.beat_count.load(Ordering::Relaxed),
            self.active.load(Ordering::Relaxed),
        )
    }
}

/// Zero-allocation low-pass bass envelope + kick onset detector run on
/// `SoundCategory::Music` samples inside the audio mixer callback.
struct MusicBeatTracker {
    lp1: f32,
    lp2: f32,
    lp_alpha: f32,
    fast_env: f32,
    slow_env: f32,
    beat_pulse: f32,
    bass_energy: f32,
    cooldown: f32,
    beat_count: u32,
    warmup: f32,
}

impl MusicBeatTracker {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        // 2-pole ~165 Hz low-pass isolates disco kick drums and bassline.
        let lp_alpha = 1.0 - (-2.0 * std::f32::consts::PI * 165.0 / sr).exp();
        Self {
            lp1: 0.0,
            lp2: 0.0,
            lp_alpha,
            fast_env: 0.0,
            slow_env: 0.05,
            beat_pulse: 0.0,
            bass_energy: 0.0,
            cooldown: 0.0,
            beat_count: 0,
            warmup: 0.0,
        }
    }

    #[inline]
    fn process_sample(&mut self, music_mono: f32, has_music: bool, dt: f32) {
        if !has_music {
            self.lp1 = 0.0;
            self.lp2 = 0.0;
            self.fast_env *= (1.0 - dt * 10.0).max(0.0);
            self.beat_pulse *= (1.0 - dt * 8.0).max(0.0);
            self.bass_energy *= (1.0 - dt * 8.0).max(0.0);
            self.cooldown = (self.cooldown - dt).max(0.0);
            self.warmup = 0.0;
            return;
        }
        self.lp1 += (music_mono - self.lp1) * self.lp_alpha;
        self.lp2 += (self.lp1 - self.lp2) * self.lp_alpha;
        // Blend heavy low-pass bass (82%) with subtle full-band transient (18%)
        // so both kick drums and punchy funky snares register crisply.
        let level = self.lp2.abs() * 0.82 + music_mono.abs() * 0.18;
        let fast_coeff = if level > self.fast_env { dt * 65.0 } else { dt * 12.0 }.min(1.0);
        self.fast_env += (level - self.fast_env) * fast_coeff;

        self.warmup = (self.warmup + dt).min(1.0);
        let slow_rate = if self.warmup < 0.35 { 6.0 } else { 1.45 };
        self.slow_env += (self.fast_env - self.slow_env) * (dt * slow_rate).min(1.0);

        self.cooldown = (self.cooldown - dt).max(0.0);
        let baseline = self.slow_env.max(0.022);
        if self.fast_env > baseline * 1.36 && self.fast_env > 0.026 && self.cooldown <= 0.0 {
            self.beat_pulse = 1.0;
            self.beat_count = self.beat_count.wrapping_add(1);
            // 240 ms refractory guard cleanly tracks 110..145 BPM disco beats without double-triggering.
            self.cooldown = 0.24;
        } else {
            self.beat_pulse *= (1.0 - dt * 6.8).max(0.0);
        }

        let target_bass = ((self.fast_env / baseline - 0.50) * 0.68).clamp(0.0, 1.0);
        self.bass_energy += (target_bass - self.bass_energy) * (dt * 14.0).min(1.0);
    }
}

struct InFlightEntry {
    event_id: u32,
    target_uuid: Uuid,
    wav_uuids: Vec<Uuid>,
    category: SoundCategory,
    actor: Option<ActorId>,
    semaphore: Option<u32>,
    looping: bool,
    is_ambiance_bed: bool,
    voice_gen: u64,
}

/// Biome-aware environmental acoustics (Schroeder stereo reverb + underwater
/// low-pass submersion filter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioEnvironment {
    /// Wet reverb mix on 3D SFX & voices (`0.0` = dry/classic, `0.0..=0.45`).
    pub wet: f32,
    /// Comb filter feedback controlling decay length (`0.45..=0.88`).
    pub room_size: f32,
    /// High-frequency damping inside the reverb tail (`0.15..=0.85`).
    pub damping: f32,
    /// Submersion factor (`0.0` = air, `1.0` = underwater muffled low-pass).
    pub underwater: f32,
}

impl AudioEnvironment {
    pub const DRY: Self = Self { wet: 0.0, room_size: 0.5, damping: 0.5, underwater: 0.0 };

    /// Computes a biome-tuned acoustic environment for `level_name`.
    /// Classic 2003 mode (`!modern`) stays completely dry.
    pub fn for_level(level_name: &str, underwater: bool, modern: bool) -> Self {
        if !modern {
            return Self::DRY;
        }
        let n = level_name.to_ascii_lowercase();
        if n.starts_with("menu") {
            return Self::DRY;
        }
        if underwater {
            return Self { wet: 0.26, room_size: 0.74, damping: 0.78, underwater: 1.0 };
        }
        if n.starts_with("knaar_") {
            // Deep desert cavern stone echo
            Self { wet: 0.29, room_size: 0.84, damping: 0.28, underwater: 0.0 }
        } else if n.starts_with("flash_") {
            // Crystalline temple / Heart of the World shimmering hall
            Self { wet: 0.27, room_size: 0.82, damping: 0.20, underwater: 0.0 }
        } else if n.starts_with("fact_") || n.starts_with("snipe_") || n.starts_with("tower_") {
            // Resonant Hoodlum industrial foundry / Tower of the Leptys
            Self { wet: 0.24, room_size: 0.78, damping: 0.32, underwater: 0.0 }
        } else if n.starts_with("intro_") {
            // Enchanted Fairy Council stone sanctuary
            Self { wet: 0.21, room_size: 0.75, damping: 0.36, underwater: 0.0 }
        } else if n.starts_with("swamp_") || n.starts_with("moor_") {
            // Damp Bog of Murk wetlands & Razoff's mansion
            Self { wet: 0.19, room_size: 0.72, damping: 0.52, underwater: 0.0 }
        } else if n.starts_with("mount_") || n.starts_with("lept_") {
            // Wide alpine canyon reflections
            Self { wet: 0.17, room_size: 0.76, damping: 0.40, underwater: 0.0 }
        } else if n.starts_with("wood_") {
            // Airy Clearleaf Forest early reflections
            Self { wet: 0.11, room_size: 0.58, damping: 0.58, underwater: 0.0 }
        } else {
            Self { wet: 0.12, room_size: 0.62, damping: 0.50, underwater: 0.0 }
        }
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(16)], idx: 0, filter_store: 0.0 }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * (1.0 - damp) + self.filter_store * damp;
        if self.filter_store.abs() < 1e-18 {
            self.filter_store = 0.0;
        }
        let next = input + self.filter_store * feedback;
        self.buf[self.idx] = if next.abs() < 1e-18 { 0.0 } else { next };
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(8)], idx: 0 }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buf[self.idx];
        let output = -input + buf_out;
        let next = input + buf_out * 0.5;
        self.buf[self.idx] = if next.abs() < 1e-18 { 0.0 } else { next };
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

/// Lock-free, zero-allocation stereo Schroeder reverb + cascaded underwater LPF.
struct EnvDsp {
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    /// Smoothed current acoustic parameters.
    cur: AudioEnvironment,
    target: AudioEnvironment,
    /// Two-stage stereo 1-pole low-pass state for underwater muffling (~520 Hz).
    lp1_l: f32,
    lp1_r: f32,
    lp2_l: f32,
    lp2_r: f32,
    lp_alpha: f32,
    /// Envelope tracker so idle dry reverb skips DSP with zero CPU overhead.
    tail_energy: f32,
}

impl EnvDsp {
    fn new(sample_rate: f32) -> Self {
        let scale = (sample_rate / 44100.0).clamp(0.5, 4.0);
        let s = |n: usize| ((n as f32 * scale).round() as usize).max(16);
        let cutoff_hz = 520.0f32;
        let lp_alpha = 1.0 - (-2.0 * std::f32::consts::PI * cutoff_hz / sample_rate.max(8000.0)).exp();
        Self {
            combs_l: [CombFilter::new(s(1116)), CombFilter::new(s(1188)), CombFilter::new(s(1277)), CombFilter::new(s(1356))],
            combs_r: [CombFilter::new(s(1139)), CombFilter::new(s(1211)), CombFilter::new(s(1300)), CombFilter::new(s(1379))],
            allpass_l: [AllpassFilter::new(s(556)), AllpassFilter::new(s(441))],
            allpass_r: [AllpassFilter::new(s(579)), AllpassFilter::new(s(464))],
            cur: AudioEnvironment::DRY,
            target: AudioEnvironment::DRY,
            lp1_l: 0.0,
            lp1_r: 0.0,
            lp2_l: 0.0,
            lp2_r: 0.0,
            lp_alpha,
            tail_energy: 0.0,
        }
    }

    #[inline]
    fn process_frame(&mut self, dry_l: f32, dry_r: f32, send_l: f32, send_r: f32, dt: f32) -> (f32, f32) {
        let slew = (dt * 6.0).min(1.0);
        self.cur.wet += (self.target.wet - self.cur.wet) * slew;
        self.cur.room_size += (self.target.room_size - self.cur.room_size) * slew;
        self.cur.damping += (self.target.damping - self.cur.damping) * slew;
        self.cur.underwater += (self.target.underwater - self.cur.underwater) * slew;

        let mut out_l = dry_l;
        let mut out_r = dry_r;

        let send_mag = send_l.abs() + send_r.abs();
        if self.cur.wet > 1e-4 || self.tail_energy > 1e-5 {
            // Feed mono-weighted stereo sum with subtle cross-coupling into Schroeder comb bank
            let in_l = (send_l * 0.72 + send_r * 0.28) * 0.24;
            let in_r = (send_r * 0.72 + send_l * 0.28) * 0.24;
            let fb = self.cur.room_size.clamp(0.40, 0.88);
            let damp = self.cur.damping.clamp(0.10, 0.88);

            let mut wl = 0.0f32;
            let mut wr = 0.0f32;
            for c in &mut self.combs_l {
                wl += c.process(in_l, fb, damp);
            }
            for c in &mut self.combs_r {
                wr += c.process(in_r, fb, damp);
            }
            for a in &mut self.allpass_l {
                wl = a.process(wl);
            }
            for a in &mut self.allpass_r {
                wr = a.process(wr);
            }

            let wet_gain = self.cur.wet.clamp(0.0, 0.45);
            out_l += wl * wet_gain;
            out_r += wr * wet_gain;

            let mag = (wl.abs() + wr.abs()).max(send_mag);
            self.tail_energy = self.tail_energy * 0.9992 + mag * 0.0008;
            if self.tail_energy < 1e-7 && self.cur.wet <= 1e-4 {
                self.tail_energy = 0.0;
            }
        }

        // Smooth 2-pole underwater low-pass filter (~520 Hz), bypassed cleanly in air.
        if self.cur.underwater > 1e-4 {
            let a = self.lp_alpha;
            self.lp1_l += (out_l - self.lp1_l) * a;
            self.lp1_r += (out_r - self.lp1_r) * a;
            self.lp2_l += (self.lp1_l - self.lp2_l) * a;
            self.lp2_r += (self.lp1_r - self.lp2_r) * a;
            let u = self.cur.underwater.clamp(0.0, 1.0);
            // Gentle overall gain dip (~-1.5 dB) + warm low-pass submersion
            out_l = out_l * (1.0 - u) + self.lp2_l * (u * 0.88);
            out_r = out_r * (1.0 - u) + self.lp2_r * (u * 0.88);
        } else {
            self.lp1_l = out_l;
            self.lp1_r = out_r;
            self.lp2_l = out_l;
            self.lp2_r = out_r;
        }

        (out_l, out_r)
    }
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
    SetBackgroundMuted(bool),
    SetEnvironment(AudioEnvironment),
    UpdateFrame {
        listener_pos: Vec3,
        listener_right: Vec3,
        player_pos: Option<Vec3>,
        fast_forward: bool,
        actor_positions: Vec<(ActorId, Vec3)>,
    },
}

struct MixerState {
    sample_rate: f32,
    voices: Vec<Voice>,
    listener_pos: Vec3,
    listener_right: Vec3,
    /// Player world position (`Rayman` / main actor), used alongside
    /// `listener_pos` for 3D distance rolloff so fixed overhead boss cameras
    /// (50+ units away, e.g. `Wood_50`) still hear arena SFX near Rayman clearly.
    player_pos: Option<Vec3>,
    /// Per-category script volumes (`0.0..=1.0`): `[Sound, Voice, Music, Ambiance, Menu]`.
    script_volumes: [f32; 5],
    script_volume_targets: [f32; 5],
    script_volume_rates: [f32; 5],
    stereo: bool,
    prev_music_fade_out: f32,
    user: AudioSettings,
    /// Separate window-focus background mute (Alt+Tab) so muting on focus loss
    /// never alters `user.muted` and survives `SetUserSettings` updates.
    bg_muted: bool,
    /// Smooth ~15 ms anti-click gain envelope driven by `bg_muted`.
    bg_gain: f32,
    /// Temporary mute while fast-forwarding a cutscene.
    fast_forward_muted: bool,
    /// Environmental stereo Schroeder reverb + underwater low-pass filter.
    env_dsp: EnvDsp,
    /// Real-time music bass/beat analyzer for music-reactive screen effects.
    beat_tracker: MusicBeatTracker,
    beat_shared: Arc<MusicBeatShared>,
    /// Shared status snapshot updated via non-blocking `try_lock`.
    snapshot: Arc<Mutex<AudioSnapshot>>,
    /// Shared in-flight decode map; handles are removed only once the voice is
    /// accepted into `self.voices` and published, preventing a 1-frame drop.
    in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
    /// Handles waiting to be removed from `in_flight` whenever `try_lock()`
    /// momentarily contends on the realtime audio callback.
    pending_in_flight_removals: Vec<i32>,
}

impl MixerState {
    fn new(
        sample_rate: f32,
        user: AudioSettings,
        snapshot: Arc<Mutex<AudioSnapshot>>,
        in_flight: Arc<Mutex<HashMap<i32, InFlightEntry>>>,
        beat_shared: Arc<MusicBeatShared>,
    ) -> Self {
        Self {
            sample_rate,
            voices: Vec::with_capacity(MAX_VOICES),
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            player_pos: None,
            script_volumes: [1.0; 5],
            script_volume_targets: [1.0; 5],
            script_volume_rates: [0.0; 5],
            stereo: true,
            prev_music_fade_out: 1.0,
            user,
            bg_muted: false,
            bg_gain: 1.0,
            fast_forward_muted: false,
            env_dsp: EnvDsp::new(sample_rate),
            beat_tracker: MusicBeatTracker::new(sample_rate),
            beat_shared,
            snapshot,
            in_flight,
            pending_in_flight_removals: Vec::new(),
        }
    }

    fn clear_in_flight(&mut self, handle: i32) {
        self.pending_in_flight_removals.push(handle);
        self.flush_in_flight_removals();
    }

    fn flush_in_flight_removals(&mut self) {
        if self.pending_in_flight_removals.is_empty() {
            return;
        }
        if let Ok(mut map) = self.in_flight.try_lock() {
            for handle in self.pending_in_flight_removals.drain(..) {
                map.remove(&handle);
            }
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
            MixerOp::SetBackgroundMuted(muted) => {
                self.bg_muted = muted;
            }
            MixerOp::SetEnvironment(env) => {
                self.env_dsp.target = env;
            }
            MixerOp::UpdateFrame {
                listener_pos,
                listener_right,
                player_pos,
                fast_forward,
                actor_positions,
            } => {
                self.fast_forward_muted = fast_forward;
                if fast_forward {
                    self.voices.retain(|v| {
                        v.category == SoundCategory::Music
                            || (v.category == SoundCategory::Ambiance && v.is_ambiance_bed)
                    });
                }
                self.listener_pos = listener_pos;
                self.listener_right = listener_right.normalize_or(Vec3::X);
                self.player_pos = player_pos;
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
        // Music: ignore if the exact same track is already playing, otherwise
        // smoothly crossfade out previous music tracks.
        if voice.category == SoundCategory::Music {
            if self.voices.iter().any(|v| v.category == SoundCategory::Music && v.event_id == voice.event_id && !v.is_fading_out()) {
                self.clear_in_flight(handle);
                return;
            }
            let fade = self.prev_music_fade_out.clamp(0.15, 3.0);
            for existing in &mut self.voices {
                if existing.category == SoundCategory::Music && !existing.is_fading_out() {
                    existing.start_fade_out(fade);
                }
            }
        } else if voice.category == SoundCategory::Ambiance {
            // Ambiance theme beds (`Play_ALt_*`, `Play_ALb_*`, `Play_AL_*`)
            // crossfade previous theme beds, whereas 2D overlay loops and
            // one-shots sent via `SND_SendAmbianceRequest` (`Play_BDr_Timer*`,
            // `Play_BDb_Timer*`, weather layers, earthquakes, crowd reactions)
            // follow DARE's multi-voice 2D Ambiance bus (`Rayman3.exe`
            // `0x40bb4d..0x40bb5c`) and layer cleanly without cutting off the
            // background bed or each other.
            if voice.is_ambiance_bed {
                if self.voices.iter().any(|v| v.category == SoundCategory::Ambiance && v.event_id == voice.event_id && !v.is_fading_out()) {
                    self.clear_in_flight(handle);
                    return;
                }
                let fade = self.prev_music_fade_out.clamp(0.15, 3.0);
                for existing in &mut self.voices {
                    if existing.category == SoundCategory::Ambiance && existing.is_ambiance_bed && !existing.is_fading_out() {
                        existing.start_fade_out(fade);
                    }
                }
            } else if voice.loop_playlist {
                // Never stack duplicate copies of the same looping 2D overlay
                // (e.g. `Play_BDb_Timer01/02/03`, `Play_BDb_TimerOffAlert01`, rain/wind).
                if self.voices.iter().any(|v| {
                    v.category == SoundCategory::Ambiance
                        && v.loop_playlist
                        && !v.is_fading_out()
                        && (v.event_id == voice.event_id || v.target_uuid == voice.target_uuid)
                }) {
                    self.clear_in_flight(handle);
                    return;
                }
            }
        }

        // Voice dialogue: ignore duplicate re-triggers of the exact same active
        // line (prevents stutter loops), otherwise replace any previous line cleanly.
        if voice.category == SoundCategory::Voice {
            if self.voices.iter().any(|v| v.category == SoundCategory::Voice && v.event_id == voice.event_id && !v.is_fading_out() && !v.paused) {
                self.clear_in_flight(handle);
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
                self.clear_in_flight(handle);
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
                self.clear_in_flight(handle);
                return;
            }
            if same_count >= 2 {
                if let Some(idx) = oldest_idx {
                    self.voices[idx].start_fade_out(0.03);
                }
            }
        }

        if self.voices.len() >= MAX_VOICES {
            // Prefer evicting fading-out SFX, then the farthest 3D one-shot SFX,
            // then the farthest silent out-of-range looping 3D SFX, then the
            // farthest 3D SFX, so 2D HUD SFX (gem chimes, suit alerts), nearby
            // looping rivers/fires, jingles, voices, and music survive cleanly.
            let listener_dist = |pos: Vec3| -> f32 {
                let cd = pos.distance(self.listener_pos);
                match self.player_pos {
                    Some(pp) => cd.min(pos.distance(pp)),
                    None => cd,
                }
            };
            let evict_idx = self
                .voices
                .iter()
                .position(|v| matches!(v.category, SoundCategory::Sound) && v.is_fading_out())
                .or_else(|| {
                    self.voices
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| matches!(v.category, SoundCategory::Sound) && !v.loop_playlist && v.position.is_some())
                        .max_by(|(_, a), (_, b)| {
                            listener_dist(a.position.unwrap()).total_cmp(&listener_dist(b.position.unwrap()))
                        })
                        .map(|(i, _)| i)
                })
                .or_else(|| {
                    self.voices
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| {
                            matches!(v.category, SoundCategory::Sound)
                                && v.position.is_some_and(|p| listener_dist(p) >= v.rolloff.1)
                        })
                        .max_by(|(_, a), (_, b)| {
                            listener_dist(a.position.unwrap()).total_cmp(&listener_dist(b.position.unwrap()))
                        })
                        .map(|(i, _)| i)
                })
                .or_else(|| {
                    self.voices
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| matches!(v.category, SoundCategory::Sound) && v.position.is_some())
                        .max_by(|(_, a), (_, b)| {
                            listener_dist(a.position.unwrap()).total_cmp(&listener_dist(b.position.unwrap()))
                        })
                        .map(|(i, _)| i)
                })
                .or_else(|| self.voices.iter().position(|v| matches!(v.category, SoundCategory::Sound)))
                .unwrap_or(0);
            self.voices.remove(evict_idx);
        }
        self.voices.push(voice);
        self.publish_snapshot();
        self.clear_in_flight(handle);
    }

    fn publish_snapshot(&self) {
        if let Ok(mut snap) = self.snapshot.try_lock() {
            snap.voice_playing = self.voices.iter().any(|v| v.category == SoundCategory::Voice && !v.is_fading_out() && !v.paused);
            snap.music_playing = self.voices.iter().any(|v| v.category == SoundCategory::Music && !v.is_fading_out() && !v.paused);
            snap.active.clear();
            snap.active_meta.clear();
            snap.active_semaphores.clear();
            for v in &self.voices {
                if !v.is_fading_out() && !v.paused {
                    snap.active.push((v.event_id, v.handle, v.category));
                    snap.active_meta.push((v.target_uuid, v.playlist.first().map(|s| s.wav_uuid), v.actor));
                    if let Some(sem) = v.semaphore {
                        let audible = v.position.is_none_or(|p| {
                            let cd = p.distance(self.listener_pos);
                            let d = self.player_pos.map_or(cd, |pp| cd.min(p.distance(pp)));
                            d < v.rolloff.1
                        });
                        if audible {
                            snap.active_semaphores.push((sem, v.category));
                        }
                    }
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

        let mut had_music_any = false;
        let music_audible = !self.user.muted
            && !self.bg_muted
            && !self.fast_forward_muted
            && self.user.master > 0.001
            && self.user.music > 0.005;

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
            let mut rev_l = 0.0f32;
            let mut rev_r = 0.0f32;
            let mut music_mono = 0.0f32;
            let mut has_music_frame = false;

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

                // Compute 3D attenuation and stereo panning. Use the closer of
                // the camera and the player for distance rolloff (so distant
                // overhead boss cameras never mute arena floor SFX near Rayman),
                // while keeping stereo pan aligned with the camera's view.
                let (gain_l, gain_r) = if let Some(pos) = v.position {
                    let delta = pos - self.listener_pos;
                    let cam_dist = delta.length();
                    let dist = match self.player_pos {
                        Some(pp) => cam_dist.min(pos.distance(pp)),
                        None => cam_dist,
                    };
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
                    } else if self.stereo && cam_dist > 0.05 {
                        let pan = (delta / cam_dist).dot(self.listener_right).clamp(-1.0, 1.0);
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
                        v.segment_idx = v.loop_start_idx.min(v.playlist.len().saturating_sub(1));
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
                let linear_gain = bus_gain * duck * v.fade_gain * seg.gain_linear;
                let scale = linear_gain * (1.0 / 32768.0);
                let is_music = v.category == SoundCategory::Music;
                // Keep beat analysis volume-normalized against the user's Music slider
                // so lowering music volume still pulses smoothly unless muted.
                let music_norm_gain = if is_music && music_audible {
                    v.fade_gain * seg.gain_linear
                } else {
                    0.0
                };
                let music_norm_scale = music_norm_gain * (1.0 / 32768.0);
                // 3D world SFX send full signal to biome reverb; dialogue gets a subtle room glue;
                // stereo music, jingles, and crisp menu clicks stay dry.
                let rev_send = match v.category {
                    SoundCategory::Sound => {
                        if v.position.is_some() { 1.0 } else { 0.22 }
                    }
                    SoundCategory::Voice => 0.48,
                    SoundCategory::Music | SoundCategory::Ambiance | SoundCategory::Jingle | SoundCategory::Menu => 0.0,
                };
                // Gate on pre-PCM-normalization linear gain (-120 dB floor), never on
                // `scale` (which already divides by 32768 and would hard-mute quiet SFX,
                // gem chimes, and powerup jingles whenever Master volume is set low!).
                let mix_audible = linear_gain > 1e-6 && (gain_l > 0.0 || gain_r > 0.0);
                let beat_audible = music_norm_gain > 1e-6;
                if mix_audible || beat_audible {
                    if src_ch == 1 {
                        let s0 = seg.audio.samples[idx0] as f32;
                        let s1 = seg.audio.samples[idx1] as f32;
                        let raw = s0 + (s1 - s0) * frac;
                        if beat_audible {
                            music_mono += raw * music_norm_scale;
                            has_music_frame = true;
                        }
                        if mix_audible {
                            let s = raw * scale;
                            let vl = s * gain_l;
                            let vr = s * gain_r;
                            sum_l += vl;
                            sum_r += vr;
                            rev_l += vl * rev_send;
                            rev_r += vr * rev_send;
                        }
                    } else {
                        let l0 = seg.audio.samples[idx0 * 2] as f32;
                        let r0 = seg.audio.samples[idx0 * 2 + 1] as f32;
                        let l1 = seg.audio.samples[idx1 * 2] as f32;
                        let r1 = seg.audio.samples[idx1 * 2 + 1] as f32;
                        let raw_l = l0 + (l1 - l0) * frac;
                        let raw_r = r0 + (r1 - r0) * frac;
                        if beat_audible {
                            music_mono += 0.5 * (raw_l + raw_r) * music_norm_scale;
                            has_music_frame = true;
                        }
                        if mix_audible {
                            let sl = raw_l * scale;
                            let sr = raw_r * scale;
                            let (vl, vr) = if v.position.is_some() {
                                let mono = 0.5 * (sl + sr);
                                (mono * gain_l, mono * gain_r)
                            } else if self.stereo {
                                (sl, sr)
                            } else {
                                let mono = 0.5 * (sl + sr);
                                (mono, mono)
                            };
                            sum_l += vl;
                            sum_r += vr;
                            rev_l += vl * rev_send;
                            rev_r += vr * rev_send;
                        }
                    }
                }

                v.cursor += (seg.audio.sample_rate as f64 * v.pitch_ratio) / self.sample_rate as f64;
                if (v.cursor as usize) >= src_frames {
                    if seg.looping && v.playlist.len() == 1 && v.loop_playlist {
                        v.cursor -= src_frames as f64;
                    } else if v.segment_idx + 1 < v.playlist.len() {
                        v.segment_idx += 1;
                        v.cursor = 0.0;
                    } else if v.loop_playlist {
                        v.segment_idx = v.loop_start_idx.min(v.playlist.len().saturating_sub(1));
                        v.cursor = 0.0;
                    } else {
                        self.voices.swap_remove(i);
                        continue;
                    }
                }
                i += 1;
            }

            if has_music_frame {
                had_music_any = true;
            }
            self.beat_tracker.process_sample(music_mono, has_music_frame, dt);

            // Smooth ~15 ms background-mute envelope (silences both dry voices and
            // reverb tails cleanly on Alt+Tab without audible clicks or pops).
            let bg_target = if self.bg_muted { 0.0 } else { 1.0 };
            if self.bg_gain < bg_target {
                self.bg_gain = (self.bg_gain + dt * 65.0).min(bg_target);
            } else if self.bg_gain > bg_target {
                self.bg_gain = (self.bg_gain - dt * 65.0).max(bg_target);
            }

            // Apply biome environmental Schroeder reverb + underwater low-pass filter,
            // background-mute envelope, then gentle soft-limiter to prevent digital clipping.
            let (fx_l, fx_r) = self.env_dsp.process_frame(sum_l, sum_r, rev_l, rev_r, dt);
            let out_l = soft_clip(fx_l * self.bg_gain);
            let out_r = soft_clip(fx_r * self.bg_gain);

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

        self.beat_shared.store(
            self.beat_tracker.beat_pulse,
            self.beat_tracker.bass_energy,
            self.beat_tracker.beat_count,
            had_music_any,
        );
        self.publish_snapshot();
        self.flush_in_flight_removals();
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
    semaphore: Option<u32>,
    pitch_ratio: f64,
    /// Generation counter for `SoundCategory::Voice` so superseded lines are
    /// dropped before reaching the mixer.
    voice_gen: u64,
}

/// Shared rate-limit & spatialization rule for repetitive ambient creatures,
/// enemy idle vocalizations, and patrol banter so multiple actors across
/// nearby rooms/floors never chorus-stack or spam every animation cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AmbientThrottle {
    /// Shared cooldown group bucket (events in the same group share one timer).
    group: u32,
    /// Minimum quiet gap across all actors in the level (milliseconds).
    global_cooldown_ms: u64,
    /// Minimum quiet gap for the same actor (milliseconds).
    per_actor_cooldown_ms: u64,
    /// Optional room-scaled 3D rolloff `(near, far)` to stop cross-wall bleed.
    rolloff: Option<(f32, f32)>,
    /// Suppress while story/cutscene `Voice` dialogue is active.
    suppress_during_voice: bool,
}

/// Ambient Knaaren patrol/taunt voicelines (`Play_VD_KN30_Kna2_07_01..10`)
/// emitted by `EbK_Knaaren_Simple` and `ODA_BotKnaaren` across the Knaaren levels.
fn is_knaaren_banter_voice(event_id: u32) -> bool {
    matches!(event_id, 0x0063_0028..=0x0063_002d | 0x0063_0043..=0x0063_0046)
}

/// Repetitive ambient Globox laughs, giggles, and drunk chuckles emitted from
/// `Mic_mGlobox` idle/float loops (`rule[1]` 64-tick timer, `rule[12]` per-tick
/// `RandomInt(1, 5)`, and looping `globox.state32/34/36/39` animation events).
/// Excludes all story/cutscene Globox dialogue (`Play_VD_*`).
fn is_globox_ambient_laugh(event_id: u32) -> bool {
    matches!(
        event_id,
        0x0039_0004 // Play_VOr_GloCrazy01
            | 0x0039_0005 // Play_VOr_GloDrunk01
            | 0x0039_0008 // Play_VOr_GloHappy01
            | 0x0039_0012 // Play_VO_GloDrunk01
            | 0x0039_0013 // Play_VOr_GloSuperHappy01
            | 0x0040_00d7 // Play_VDr_GENE_Glob_00_03 (drunk idle babble/laugh)
            | 0x0040_00dc // Play_VDr_GENE_Glob_00_07 (drunk float laugh)
    )
}

/// Ambient trapped-Teensie cage help cries (`Play_VOr_P*Help01`) emitted by
/// looping cage idle animations (`SET_mTeensy` `state[0]` loops every 1.07s
/// with `repeat_interval == 0` across multi-cage rooms like `Knaar_30`).
fn is_cage_help_cry(event_id: u32) -> bool {
    matches!(
        event_id,
        0x0043_0005 // Play_VOr_PWoHelp01 (Wood Teensie cage)
            | 0x0043_0009 // Play_VOr_PMrHelp01 (Marsh/Swamp Teensie cage)
            | 0x0043_0010 // Play_VOr_PHaHelp01 (Hoodlum HQ Teensie cage)
            | 0x0043_0012 // Play_VOr_PtzHelp01 (Desert/Knaaren/Generic Teensie cage)
            | 0x0043_001a // Play_VOr_PMoHelp01 (Mountain Teensie cage)
    )
}

/// Returns the ambient rate-limiting / room-rolloff policy for repetitive
/// enemy, companion, cage, and background creature sounds. Combat hit/attack
/// cues and story dialogue (`Play_VD_*` outside patrol banter) return `None`.
fn ambient_throttle_rule(event_id: u32) -> Option<AmbientThrottle> {
    if is_knaaren_banter_voice(event_id) {
        return Some(AmbientThrottle {
            group: 1,
            global_cooldown_ms: 18_000,
            per_actor_cooldown_ms: 24_000,
            rolloff: Some((5.0, 30.0)),
            suppress_during_voice: true,
        });
    }
    if is_globox_ambient_laugh(event_id) {
        return Some(AmbientThrottle {
            group: 4,
            global_cooldown_ms: 10_000,
            per_actor_cooldown_ms: 10_000,
            rolloff: None,
            suppress_during_voice: true,
        });
    }
    if is_cage_help_cry(event_id) {
        return Some(AmbientThrottle {
            group: 5,
            global_cooldown_ms: 12_000,
            per_actor_cooldown_ms: 14_000,
            rolloff: Some((5.0, 30.0)),
            suppress_during_voice: true,
        });
    }
    match event_id {
        // Knaaren ambient patrol threats, growls, sniggers, panting, and calls
        // (`Knaaren.st11`/`st27` fire `Play_VOr_KnThreat01` 3x per 2.5-3.7s cycle
        // across 9-16 Knaaren actors in `Knaar_30`/`Knaar_45`!).
        0x0027_0001 // Play_VOr_KnCall01
            | 0x0027_0002 // Play_VOr_KnGrown01
            | 0x0027_0007 // Play_VOr_KnSnigger01
            | 0x0027_0008 // Play_VOr_KnPant01
            | 0x0027_0014 // Play_VOr_KnThreat01
        => Some(AmbientThrottle {
            group: 2,
            global_cooldown_ms: 3_800,
            per_actor_cooldown_ms: 5_500,
            rolloff: Some((4.0, 28.0)),
            suppress_during_voice: true,
        }),
        // Knaaren bone/body creaks, squeaks, and jaw snaps (fired 3x per
        // `st11`/`st27` cycle alongside threats -> 52-92x in 10s!).
        0x001d_0001 // Play_PKr_BodySqueak01
            | 0x001d_0002 // Play_PKr_OpenMouth01
            | 0x001d_0003 // Play_PKr_CloseMouth01
            | 0x001d_0007 // Play_PKr_BodyCreak01
            | 0x001d_0008 // Play_PKr_BodyCreak02
            | 0x001d_0009 // Play_PKr_BodyCreak03
        => Some(AmbientThrottle {
            group: 3,
            global_cooldown_ms: 2_400,
            per_actor_cooldown_ms: 3_800,
            rolloff: Some((3.5, 22.0)),
            suppress_during_voice: false,
        }),
        // Hoodlum idle breathing, thinking, sniggering, and groaning loops.
        0x0014_0015 // Play_VOr_CSniBreathe01
            | 0x0014_0043 // Play_VOr_CSniThink01
            | 0x0015_000a // Play_VOr_CBfSnigger01
            | 0x004d_000c // Play_VOr_CBoGroan01
            | 0x002d_0009 // Play_VOr_XoPant01
        => Some(AmbientThrottle {
            group: 6,
            global_cooldown_ms: 4_500,
            per_actor_cooldown_ms: 6_500,
            rolloff: Some((4.0, 28.0)),
            suppress_during_voice: true,
        }),
        // Rayman idle breathing / panting loops.
        0x000d_0004 // Play_VOr_RmPant01
            | 0x000d_0009 // Play_VOr_RmBreathe01
        => Some(AmbientThrottle {
            group: 7,
            global_cooldown_ms: 4_500,
            per_actor_cooldown_ms: 4_500,
            rolloff: None,
            suppress_during_voice: true,
        }),
        // Ambient cave bats & dungeon rats/mice.
        0x004e_0003 // Play_PVr_Bat01
        => Some(AmbientThrottle {
            group: 8,
            global_cooldown_ms: 3_500,
            per_actor_cooldown_ms: 5_000,
            rolloff: Some((4.0, 28.0)),
            suppress_during_voice: false,
        }),
        0x004e_0002 // Play_PVr_Mouse01
        => Some(AmbientThrottle {
            group: 9,
            global_cooldown_ms: 3_500,
            per_actor_cooldown_ms: 5_000,
            rolloff: Some((3.5, 24.0)),
            suppress_during_voice: false,
        }),
        // Ambient wildlife / swamp / forest critters (each species gets its own bucket).
        0x004e_0004 // Play_PVr_Turtle01
            | 0x004e_0005 // Play_PVr_Tribelle01
            | 0x004e_000a // Play_PVr_Luisiane01
            | 0x004e_000f // Play_PVr_Chameleon01
            | 0x004e_0021 // Play_PVr_Fish01
            | 0x004e_002a // Play_PVr_ZozioSing01
            | 0x004e_002f // Play_PVr_UglyCry01
            | 0x004e_0037 // Play_PVr_ManoWait01
        => Some(AmbientThrottle {
            group: event_id,
            global_cooldown_ms: 3_500,
            per_actor_cooldown_ms: 5_000,
            rolloff: Some((4.0, 28.0)),
            suppress_during_voice: false,
        }),
        _ => None,
    }
}

/// Returns true when an event played on `SoundCategory::Ambiance` is a
/// continuous background ambiance bed (`CProgramResData` such as `Play_ALt_*` /
/// `Play_ALb_*`, or the 32s `Play_AL_*` ambient beds) rather than a 2D one-shot
/// or overlay loop emitted via `SND_SendAmbianceRequest` (e.g. `NIN_m_TrigChrono`
/// `Play_BDr_TimerOn/Off*`, `Play_BDb_Timer*`, `Play_BDb_TimerOffAlert01`,
/// weather layers, earthquakes, or arena crowd cheers/boos).
fn is_ambiance_theme_bed(event_name: &str, is_program: bool, one_shot: bool) -> bool {
    !one_shot && (is_program || r3_data::sound::is_ambiance_bed_name(event_name))
}

/// Returns true for one-shot music jingles, powerup pickup fanfares, and short
/// non-looping stingers/outros that must play once rather than loop infinitely.
fn is_one_shot_music(category: SoundCategory, event_name: &str, playlist: &[PlaylistSegment]) -> bool {
    if category == SoundCategory::Jingle {
        return true;
    }
    let lower = event_name.to_ascii_lowercase();
    if lower.starts_with("play_mj_")
        || lower.starts_with("play_mjt_")
        || lower.starts_with("play_mgr_")
        || lower.starts_with("play_mvt_rm_")
        || lower.ends_with("_ou")
        || lower.ends_with("_ou2")
        || lower.ends_with("_outro")
        || lower.ends_with("_01out")
    {
        return true;
    }
    if category == SoundCategory::Music && playlist.len() == 1 && !playlist[0].looping {
        return playlist[0].audio.duration_secs() < 8.0;
    }
    false
}

/// Authentic Rayman 3 water & footstep switch events in `FIXE.HXC`.
const EV_WATER_SPLASH_IN: u32 = 0x000e_0029;
const EV_RM_WALK_RIGHT: u32 = 0x000c_0000; // Play_SWs_RmRight (CSwitchResData)
const EV_RM_WALK_LEFT: u32 = 0x000c_0001;  // Play_SWs_RmLeft  (CSwitchResData)
const EV_RM_RUN_RIGHT: u32 = 0x000c_0002;  // Play_SRs_RmRight (CSwitchResData)
const EV_RM_RUN_LEFT: u32 = 0x000c_0003;   // Play_SRs_RmLeft  (CSwitchResData)
const EV_RM_LANDING: u32 = 0x000c_0004;    // Play_SLs_RmLanding (CSwitchResData)
/// `FIXE.HXC` `CSwitchResData` surface keys for Rayman's studio-recorded water footsteps.
const SWITCH_WATER_SOFT: u32 = 13; // *_RmWaterS1*
const SWITCH_WATER_HARD: u32 = 14; // *_RmWaterH1*
/// Synthetic event IDs for procedural water foley fallback clips (used only if `FIXE.HXC` lacks water waves).
const SYNTH_EV_WATER_JUMP: u32 = 0xF001_0001;
const SYNTH_EV_WATER_RUN: u32 = 0xF001_0002;
const SYNTH_EV_WATER_WALK: u32 = 0xF001_0003;

/// Pre-synthesized 44.1 kHz procedural water foley clips (6 varied variants each
/// for plunge splash, brisk running water footsteps, and gentle walking sloshes).
/// Synthesized once in <6 ms with zero realtime allocations during playback.
struct WaterFoleyBank {
    jump_splash: [Arc<DecodedAudio>; 6],
    run_step: [Arc<DecodedAudio>; 6],
    walk_step: [Arc<DecodedAudio>; 6],
    last_jump: usize,
    last_run: usize,
    last_walk: usize,
    next_handle: i32,
}

impl WaterFoleyBank {
    fn generate() -> Self {
        Self {
            jump_splash: [
                Arc::new(synth_water_jump(0x1142_9a31, 1.00)),
                Arc::new(synth_water_jump(0x278b_c4e7, 0.93)),
                Arc::new(synth_water_jump(0x3f91_62d5, 1.06)),
                Arc::new(synth_water_jump(0x4a29_e813, 0.97)),
                Arc::new(synth_water_jump(0x5c73_109f, 1.03)),
                Arc::new(synth_water_jump(0x6e4d_b5a9, 0.91)),
            ],
            run_step: [
                Arc::new(synth_water_run_step(0x5210_89ab, 0.94)),
                Arc::new(synth_water_run_step(0x63c4_d109, 1.05)),
                Arc::new(synth_water_run_step(0x74e8_3a55, 0.98)),
                Arc::new(synth_water_run_step(0x859a_f2c3, 1.09)),
                Arc::new(synth_water_run_step(0x97ab_4e11, 0.91)),
                Arc::new(synth_water_run_step(0xa8bc_7c2f, 1.02)),
            ],
            walk_step: [
                Arc::new(synth_water_walk_step(0x96b1_4017, 0.95)),
                Arc::new(synth_water_walk_step(0xa7d3_882b, 1.06)),
                Arc::new(synth_water_walk_step(0xb8f5_c64d, 0.99)),
                Arc::new(synth_water_walk_step(0xc917_1e79, 1.04)),
                Arc::new(synth_water_walk_step(0xda39_52a5, 0.92)),
                Arc::new(synth_water_walk_step(0xeb5b_94d1, 1.01)),
            ],
            last_jump: 0,
            last_run: 0,
            last_walk: 0,
            next_handle: -10_000,
        }
    }

    fn pick_non_repeating(rng: &mut u64, last: &mut usize, len: usize) -> usize {
        *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let step = 1 + (((*rng >> 33) as usize) % (len - 1).max(1));
        *last = (*last + step) % len;
        *last
    }

    fn alloc_handle(&mut self) -> i32 {
        let h = self.next_handle;
        self.next_handle = if self.next_handle <= -900_000 { -10_000 } else { self.next_handle - 1 };
        h
    }
}

/// Simple deterministic xorshift64 noise in `[-1.0, 1.0]`.
#[inline]
fn foley_noise(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 40) as f32 / ((1u64 << 24) as f32)) * 2.0 - 1.0
}

/// Paul Kellet 6-pole 1/f pink-noise filter: real water turbulence has a natural
/// ~-3 dB/octave pink energy distribution rather than harsh flat white noise.
struct PinkNoise {
    b0: f32,
    b1: f32,
    b2: f32,
    b3: f32,
    b4: f32,
    b5: f32,
    b6: f32,
}

impl PinkNoise {
    fn new() -> Self {
        Self { b0: 0.0, b1: 0.0, b2: 0.0, b3: 0.0, b4: 0.0, b5: 0.0, b6: 0.0 }
    }

    #[inline]
    fn step(&mut self, white: f32) -> f32 {
        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.1538520;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let out = self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362;
        self.b6 = white * 0.115926;
        out * 0.17
    }
}

/// Two-pole state-variable bandpass/lowpass helper for realistic liquid turbulence.
struct SvfFilter {
    low: f32,
    band: f32,
}

impl SvfFilter {
    fn new() -> Self {
        Self { low: 0.0, band: 0.0 }
    }

    #[inline]
    fn step(&mut self, input: f32, freq_hz: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let f = (2.0 * (std::f32::consts::PI * (freq_hz.clamp(30.0, sr * 0.42)) / sr).sin()).min(0.95);
        let damp = (1.0 / q.max(0.5)).clamp(0.15, 2.0);
        let high = input - self.low - damp * self.band;
        self.band += f * high;
        self.low += f * self.band;
        (self.low, self.band, high)
    }
}

/// Adds delicate, naturalistic scattered water-droplet micro-splashes & quiet
/// short liquid bubbles (real return-fall droplets hitting a pool surface —
/// zero synthetic tonal "bloop/laser" chirps).
#[allow(clippy::too_many_arguments)]
fn add_water_droplets(
    buf: &mut [f32],
    sr: f32,
    rng: &mut u64,
    drop_grains: usize,
    bubble_count: usize,
    t_min: f32,
    t_max: f32,
    pitch: f32,
    grain_amp: f32,
    bubble_amp: f32,
) {
    let n = buf.len();
    for _ in 0..drop_grains {
        let u0 = foley_noise(rng) * 0.5 + 0.5;
        let u1 = foley_noise(rng) * 0.5 + 0.5;
        let u2 = foley_noise(rng) * 0.5 + 0.5;
        let u3 = foley_noise(rng) * 0.5 + 0.5;
        let t_rel = u0.powf(1.28);
        let start = ((t_min + t_rel * (t_max - t_min)) * sr) as usize;
        let dur_s = 0.004 + u1 * 0.014;
        let len = ((dur_s * sr) as usize).max(16);
        let fc = (1150.0 + u2 * u2 * 4400.0) * pitch;
        let q = 1.15 + u3 * 1.45;
        let amp = grain_amp * (0.35 + 0.65 * u3) * (1.0 - 0.45 * t_rel);
        let mut svf = SvfFilter::new();
        for k in 0..len {
            let idx = start + k;
            if idx >= n {
                break;
            }
            let frac = k as f32 / len as f32;
            let env = (frac * 14.0).min(1.0) * (-frac * 5.8).exp();
            let w = foley_noise(rng);
            let (_, bp, _) = svf.step(w, fc * (1.0 + 0.22 * frac), q, sr);
            buf[idx] += bp * env * amp;
        }
    }
    for _ in 0..bubble_count {
        let u0 = foley_noise(rng) * 0.5 + 0.5;
        let u1 = foley_noise(rng) * 0.5 + 0.5;
        let u2 = foley_noise(rng) * 0.5 + 0.5;
        let u3 = foley_noise(rng) * 0.5 + 0.5;
        let start = ((t_min + u0.powf(1.15) * (t_max - t_min)) * sr) as usize;
        let dur_s = 0.006 + u1 * 0.011;
        let len = ((dur_s * sr) as usize).max(16);
        let f0 = (560.0 + u2 * u2 * 2200.0) * pitch;
        let chirp = 1.16 + u3 * 0.24;
        let amp = bubble_amp * (0.35 + 0.65 * u3);
        let mut phase = 0.0f32;
        for k in 0..len {
            let idx = start + k;
            if idx >= n {
                break;
            }
            let frac = k as f32 / len as f32;
            let env = (frac * 22.0).min(1.0) * (-frac * 6.8).exp();
            let freq = f0 * (1.0 + (chirp - 1.0) * frac);
            phase += std::f32::consts::TAU * freq / sr;
            buf[idx] += phase.sin() * env * amp;
        }
    }
}

fn finish_foley_pcm(buf: &[f32], sample_rate: u32, peak_gain: f32) -> DecodedAudio {
    let peak = buf.iter().fold(0.0f32, |m, &x| m.max(x.abs())).max(1e-4);
    let norm = (peak_gain / peak).min(3.0);
    let mut samples = Vec::with_capacity(buf.len());
    for &x in buf {
        let s = (x * norm * 1.15).tanh().clamp(-1.0, 1.0);
        samples.push((s * 32767.0).round() as i16);
    }
    DecodedAudio { sample_rate, channels: 1, samples }
}

/// Synthesizes a realistic, full-bodied water jump/plunge splash (~0.74s @ 44.1 kHz).
/// Zero tonal sine-drum transients: uses layered pink-noise hydrostatic displacement,
/// turbulent splash plume + delayed collapsing water crown, and falling droplet spray.
fn synth_water_jump(seed: u64, pitch: f32) -> DecodedAudio {
    let sr = 44100.0f32;
    let len = (0.74 * sr) as usize;
    let mut buf = vec![0.0f32; len];
    let mut rng = seed | 1;
    let mut pink_a = PinkNoise::new();
    let mut pink_b = PinkNoise::new();
    let mut svf_hydro = SvfFilter::new();
    let mut svf_body = SvfFilter::new();
    let mut svf_crown = SvfFilter::new();
    let mut svf_spray = SvfFilter::new();
    let mut svf_mod = SvfFilter::new();

    let crown_delay = 0.13 + (foley_noise(&mut rng) * 0.5 + 0.5) * 0.04;
    for (i, out) in buf.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let w1 = foley_noise(&mut rng);
        let w2 = foley_noise(&mut rng);
        let p1 = pink_a.step(w1);
        let p2 = pink_b.step(w2);
        let (mod_lp, _, _) = svf_mod.step(foley_noise(&mut rng), 20.0, 0.75, sr);
        let churn = (1.0 + mod_lp * 1.35).clamp(0.45, 1.65);

        // 1. Heavy non-tonal hydrostatic cavity rush (filtered low pink turbulence, 95..280 Hz)
        let hydro_env = (t / 0.016).min(1.0) * (-t * 6.8).exp();
        let hydro_f = (115.0 + 185.0 * (-t * 8.0).exp()) * pitch;
        let (hydro_lp, hydro_bp, _) = svf_hydro.step(p1, hydro_f, 0.92, sr);
        let hydro = (hydro_lp * 0.55 + hydro_bp * 0.75) * hydro_env * 1.15;

        // 2. Primary turbulent liquid surge (parting water column, 320..1250 Hz)
        let body_env = (t / 0.018).min(1.0) * (-t * 5.6).exp();
        let body_f = (360.0 + 880.0 * (-t * 4.8).exp()) * pitch;
        let (_, body_bp, _) = svf_body.step(p1, body_f, 1.05, sr);
        let body = body_bp * body_env * churn * 1.10;

        // 3. Secondary splash-crown collapse (~0.14s after entry as displaced water crashes back)
        let dt2 = (t - crown_delay).max(0.0);
        let crown_env = if t > crown_delay { (dt2 / 0.032).min(1.0) * (-dt2 * 6.2).exp() } else { 0.0 };
        let crown_f = (520.0 + 980.0 * (-dt2 * 5.5).exp()) * pitch;
        let (_, crown_bp, _) = svf_crown.step(p2, crown_f, 0.95, sr);
        let crown = crown_bp * crown_env * churn * 0.78;

        // 4. Aerated airborne water spray & foam sheet (2.1..5.8 kHz)
        let spray_env = (t / 0.014).min(1.0) * (-t * 5.8).exp() + crown_env * 0.42;
        let spray_f = (2200.0 + 3200.0 * (-t * 4.5).exp()) * pitch;
        let (_, spray_bp, _) = svf_spray.step(w2 * 0.55 + p2 * 0.45, spray_f, 0.78, sr);
        let spray = spray_bp * spray_env * 0.56;

        *out = hydro + body + crown + spray;
    }

    add_water_droplets(&mut buf, sr, &mut rng, 52, 16, 0.06, 0.70, pitch, 0.24, 0.068);
    finish_foley_pcm(&buf, 44100, 0.88)
}

/// Synthesizes a realistic, fluid running-through-water footstep (~0.26s @ 44.1 kHz).
/// Zero pitched drum-kick transients: blends brisk liquid parting turbulence,
/// forward water-kick foam sweep, and chaotic landing water droplets.
fn synth_water_run_step(seed: u64, pitch: f32) -> DecodedAudio {
    let sr = 44100.0f32;
    let len = (0.26 * sr) as usize;
    let mut buf = vec![0.0f32; len];
    let mut rng = seed | 1;
    let mut pink_a = PinkNoise::new();
    let mut pink_b = PinkNoise::new();
    let mut svf_part = SvfFilter::new();
    let mut svf_swish = SvfFilter::new();
    let mut svf_spray = SvfFilter::new();
    let mut svf_mod = SvfFilter::new();

    let kick_peak_t = 0.022 + (foley_noise(&mut rng) * 0.5 + 0.5) * 0.016;
    let spray_delay = 0.018 + (foley_noise(&mut rng) * 0.5 + 0.5) * 0.018;
    for (i, out) in buf.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let w1 = foley_noise(&mut rng);
        let w2 = foley_noise(&mut rng);
        let p1 = pink_a.step(w1);
        let p2 = pink_b.step(w2);
        let (mod_lp, _, _) = svf_mod.step(foley_noise(&mut rng), 26.0, 0.80, sr);
        let churn = (1.0 + mod_lp * 1.45).clamp(0.45, 1.70);

        // 1. Soft non-tonal liquid entry & water parting around the boot (240 -> 640 Hz, NO kick drum!)
        let part_env = (t / 0.016).min(1.0) * (-((t - 0.016).max(0.0)) * 14.5).exp();
        let part_f = (260.0 + 440.0 * (1.0 - (-t * 15.0).exp())) * pitch;
        let (_, part_bp, _) = svf_part.step(p1, part_f, 1.05, sr);
        let part = part_bp * part_env * churn * 0.92;

        // 2. Forward water swish & splash sheet flicked off the boot (680 -> 1850 Hz)
        let dt_sw = (t - kick_peak_t * 0.35).max(0.0);
        let swish_env = (dt_sw / 0.022).min(1.0) * (-((dt_sw - 0.022).max(0.0)) * 12.5).exp();
        let swish_f = (680.0 + 1350.0 * (1.0 - (-dt_sw * 14.0).exp())) * pitch;
        let (_, swish_bp, _) = svf_swish.step(p1 * 0.70 + w1 * 0.30, swish_f, 0.95, sr);
        let swish = swish_bp * swish_env * churn * 1.05;

        // 3. Crisp aerated foam & spray fan trailing the stride (2.2..5.4 kHz)
        let dt_sp = (t - spray_delay).max(0.0);
        let spray_env = if t > spray_delay {
            (dt_sp / 0.016).min(1.0) * (-dt_sp * 13.5).exp()
        } else {
            0.0
        };
        let spray_f = (2400.0 + 2800.0 * (-dt_sp * 9.0).exp()) * pitch;
        let (_, spray_bp, _) = svf_spray.step(w2 * 0.50 + p2 * 0.50, spray_f, 0.80, sr);
        let spray = spray_bp * spray_env * 0.62;

        *out = part + swish + spray;
    }

    add_water_droplets(&mut buf, sr, &mut rng, 24, 6, 0.035, 0.245, pitch, 0.26, 0.052);
    finish_foley_pcm(&buf, 44100, 0.74)
}

/// Synthesizes a realistic, gentle walking-through-water slosh footstep (~0.32s @ 44.1 kHz).
fn synth_water_walk_step(seed: u64, pitch: f32) -> DecodedAudio {
    let sr = 44100.0f32;
    let len = (0.32 * sr) as usize;
    let mut buf = vec![0.0f32; len];
    let mut rng = seed | 1;
    let mut pink_a = PinkNoise::new();
    let mut pink_b = PinkNoise::new();
    let mut svf_slosh = SvfFilter::new();
    let mut svf_lap = SvfFilter::new();
    let mut svf_mod = SvfFilter::new();

    for (i, out) in buf.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let p1 = pink_a.step(foley_noise(&mut rng));
        let p2 = pink_b.step(foley_noise(&mut rng));
        let (mod_lp, _, _) = svf_mod.step(foley_noise(&mut rng), 15.0, 0.75, sr);
        let swirl = (1.0 + mod_lp * 1.25).clamp(0.50, 1.55);

        // 1. Calm rolling low-mid liquid displacement (soft 38ms swell, smooth release)
        let slosh_env = (t / 0.038).min(1.0) * (-((t - 0.038).max(0.0)) * 9.5).exp();
        let slosh_f = (230.0 + 460.0 * (t * 3.8).min(1.0)) * pitch;
        let (_, slosh_bp, _) = svf_slosh.step(p1, slosh_f, 1.20, sr);
        let slosh = slosh_bp * slosh_env * swirl * 0.92;

        // 2. Gentle surface lap & ankle trickle
        let dt2 = (t - 0.028).max(0.0);
        let lap_env = if t > 0.028 { (dt2 / 0.032).min(1.0) * (-dt2 * 10.8).exp() } else { 0.0 };
        let lap_f = (1150.0 + 950.0 * (-dt2 * 6.5).exp()) * pitch;
        let (_, lap_bp, _) = svf_lap.step(p2, lap_f, 0.95, sr);
        let lap = lap_bp * lap_env * swirl * 0.34;

        *out = slosh + lap;
    }

    add_water_droplets(&mut buf, sr, &mut rng, 12, 4, 0.045, 0.29, pitch, 0.16, 0.040);
    finish_foley_pcm(&buf, 44100, 0.48)
}

/// Level-scoped native audio engine driven by `r3_sim::SoundCommand`s.
pub struct AudioEngine {
    bank: SoundBank,
    archives: Arc<AudioArchives>,
    cache: Arc<Mutex<HashMap<WaveKey, Arc<DecodedAudio>>>>,
    op_tx: Option<Sender<MixerOp>>,
    snapshot: Arc<Mutex<AudioSnapshot>>,
    beat_shared: Arc<MusicBeatShared>,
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
    /// Shared per-group cooldown timestamps for ambient enemy/creature/banter
    /// throttle rules (`ambient_throttle_rule`).
    ambient_group_last: HashMap<u32, std::time::Instant>,
    /// Per-(group, actor) cooldown timestamps for ambient throttle rules.
    ambient_actor_last: HashMap<(u32, ActorId), std::time::Instant>,
    /// Last pushed acoustic environment (only sends `MixerOp` on change).
    last_env: AudioEnvironment,
    /// Separate window-focus background mute flag (independent of `AudioSettings::muted`).
    bg_muted: bool,
    /// Live player-in-water surface state so Rayman's animation footstep events
    /// (`Play_SWs_Rm*`, `Play_SRs_Rm*`, `Play_SLs_RmLanding`) route directly to
    /// `FIXE.HXC`'s real studio-recorded water branches (keys 13 & 14).
    player_in_water: bool,
    player_water_deep: bool,
    /// Alternates left/right foot when triggering bank water footsteps directly.
    water_step_left: bool,
    /// Timestamp of the latest animation-triggered water footstep so `WaterActivity`
    /// never double-triggers on top of Rayman's animation footfalls.
    last_anim_water_step: Option<std::time::Instant>,
    /// Timestamp of the latest water footstep from *either* animation or `WaterActivity`,
    /// enforcing a natural minimum stride interval so water footsteps never flam/machine-gun.
    last_water_step_played: Option<std::time::Instant>,
    /// Pre-synthesized procedural water splash / run / walk foley bank (fallback).
    water_foley: WaterFoleyBank,
}

impl AudioEngine {
    /// Open audio playback for a level. Always succeeds (degrades to a silent
    /// no-op stream if no output device is available or `RH_NO_AUDIO=1`).
    pub fn start(data_dir: &Path, bank: SoundBank, archives: AudioArchives, user: AudioSettings, lang: LangTag) -> Self {
        let snapshot = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::<i32, InFlightEntry>::new()));
        let voice_gen = Arc::new(AtomicU64::new(0));
        let beat_shared = Arc::new(MusicBeatShared::default());

        let (op_tx, op_rx) = mpsc::channel::<MixerOp>();
        let (stream, sample_rate) = if std::env::var_os("RH_NO_AUDIO").is_some() {
            log::info!("audio: disabled via RH_NO_AUDIO");
            (None, 44100.0f32)
        } else {
            open_output_stream(user, snapshot.clone(), in_flight.clone(), beat_shared.clone(), op_rx)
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
                                // Hold `in_flight_bg` across `send(AddVoice)` so any concurrent
                                // `StopTarget`/`StopCategory`/`StopActor`/`StopAll` on the main
                                // thread is strictly ordered after `AddVoice` on `mixer_tx`.
                                if let Ok(map) = in_flight_bg.lock() {
                                    let still_valid = map.get(&handle).is_some_and(|e| {
                                        voice.category != SoundCategory::Voice
                                            || e.voice_gen == voice_gen_bg.load(Ordering::Acquire)
                                    });
                                    if still_valid && mixer_tx.send(MixerOp::AddVoice(voice)).is_ok() {
                                        // Mixer will remove `handle` from `in_flight` once
                                        // the voice is added and published to `snapshot`.
                                        handed_to_mixer = true;
                                    }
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
            beat_shared,
            in_flight,
            voice_gen,
            decode_tx,
            _stream: stream,
            rng: 0x517c_c1b7_2722_0a95,
            data_dir: data_dir.to_path_buf(),
            lang,
            ambient_group_last: HashMap::new(),
            ambient_actor_last: HashMap::new(),
            last_env: AudioEnvironment::DRY,
            bg_muted: false,
            player_in_water: false,
            player_water_deep: false,
            water_step_left: false,
            last_anim_water_step: None,
            last_water_step_played: None,
            water_foley: WaterFoleyBank::generate(),
        }
    }

    /// Updates whether Rayman's boots are currently touching water (`in_water`) and
    /// wading deeper (`deep`), routing Rayman's animation footstep switches directly
    /// to `FIXE.HXC`'s studio-recorded water footstep waves (`SW/SR/SL_RmWater*`).
    pub fn set_player_water_state(&mut self, in_water: bool, deep: bool) {
        self.player_in_water = in_water;
        self.player_water_deep = deep;
    }

    /// Plays a spatialized 3D water interaction sound (jumping/diving splash,
    /// running water footstep, or walking water footstep) using Rayman 3's
    /// authentic studio-recorded `FIXE.HXC` water samples (`Play_BLr_SplashIn01`,
    /// `SR_RmWater*`, `SW_RmWater*`, `SL_RmWater*`), falling back to procedural
    /// liquid foley only when the bank lacks them.
    pub fn play_water_sound(&mut self, event: WaterSoundEvent) {
        if self.op_tx.is_none() {
            return;
        }
        let rolloff = (8.0, 42.0);
        match event {
            WaterSoundEvent::JumpSplash { pos, intensity } => {
                let gain = intensity.clamp(0.45, 1.25);
                let already_playing_bank = self.is_event_active_on_bus(SoundCategory::Sound, EV_WATER_SPLASH_IN);
                let mut played_bank = false;
                if !already_playing_bank {
                    self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    if let Some(resolved) = self.bank.resolve(EV_WATER_SPLASH_IN, self.lang, self.rng) {
                        if self.play_resolved_water_clip(resolved, pos, rolloff, gain * 0.95) {
                            played_bank = true;
                        }
                    }
                }
                if !played_bank && !already_playing_bank {
                    let idx = WaterFoleyBank::pick_non_repeating(
                        &mut self.rng,
                        &mut self.water_foley.last_jump,
                        self.water_foley.jump_splash.len(),
                    );
                    let clip = self.water_foley.jump_splash[idx].clone();
                    self.play_foley_clip(SYNTH_EV_WATER_JUMP, clip, pos, rolloff, gain * 0.85);
                }
            }
            WaterSoundEvent::RunStep { pos, speed } => {
                // Defer to Rayman's animation-synced studio water footsteps whenever
                // animation footfalls are actively firing (zero double-triggering),
                // and enforce a natural minimum step spacing (~240 ms) so running in
                // water never flams or sounds drum-like.
                if self.last_anim_water_step.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(520)) {
                    return;
                }
                if self.last_water_step_played.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(240)) {
                    return;
                }
                self.water_step_left = !self.water_step_left;
                let ev_id = if self.water_step_left { EV_RM_RUN_LEFT } else { EV_RM_RUN_RIGHT };
                let sw_key = if self.player_water_deep || speed > 8.5 { SWITCH_WATER_HARD } else { SWITCH_WATER_SOFT };
                self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let jitter = 0.92 + (((self.rng >> 20) & 0xff) as f32 / 255.0) * 0.16;
                // `FIXE.HXC` `SR_RmWater*` waves carry a quiet 0.31 bank gain; lift them
                // to a crisp, natural running-through-water volume (~-25 dBFS RMS).
                let bank_gain = ((1.75 + ((speed - 5.8) / 7.5).clamp(0.0, 1.0) * 0.35) * jitter).clamp(1.60, 2.25);
                if let Some(resolved) = self.bank.resolve_switch(ev_id, sw_key, self.lang, self.rng) {
                    if self.play_resolved_water_clip(resolved, pos, rolloff, bank_gain) {
                        self.last_water_step_played = Some(std::time::Instant::now());
                        return;
                    }
                }
                let idx = WaterFoleyBank::pick_non_repeating(
                    &mut self.rng,
                    &mut self.water_foley.last_run,
                    self.water_foley.run_step.len(),
                );
                let clip = self.water_foley.run_step[idx].clone();
                self.play_foley_clip(SYNTH_EV_WATER_RUN, clip, pos, rolloff, 0.58 * jitter);
                self.last_water_step_played = Some(std::time::Instant::now());
            }
            WaterSoundEvent::WalkStep { pos, speed } => {
                // Defer to Rayman's animation-synced studio water walk steps when active,
                // and enforce natural walking cadence (~340 ms minimum spacing).
                if self.last_anim_water_step.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(780)) {
                    return;
                }
                if self.last_water_step_played.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(340)) {
                    return;
                }
                self.water_step_left = !self.water_step_left;
                let ev_id = if self.water_step_left { EV_RM_WALK_LEFT } else { EV_RM_WALK_RIGHT };
                let sw_key = if self.player_water_deep { SWITCH_WATER_HARD } else { SWITCH_WATER_SOFT };
                self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let jitter = 0.92 + (((self.rng >> 20) & 0xff) as f32 / 255.0) * 0.16;
                // `FIXE.HXC` `SW_RmWater*` waves carry a quiet 0.31 bank gain (`eff_rms ~ 0.016`);
                // lift them so gentle walking sloshes are clearly audible above music.
                let bank_gain = ((1.85 + (speed / 6.0).clamp(0.0, 1.0) * 0.35) * jitter).clamp(1.70, 2.35);
                if let Some(resolved) = self.bank.resolve_switch(ev_id, sw_key, self.lang, self.rng) {
                    if self.play_resolved_water_clip(resolved, pos, rolloff, bank_gain) {
                        self.last_water_step_played = Some(std::time::Instant::now());
                        return;
                    }
                }
                let idx = WaterFoleyBank::pick_non_repeating(
                    &mut self.rng,
                    &mut self.water_foley.last_walk,
                    self.water_foley.walk_step.len(),
                );
                let clip = self.water_foley.walk_step[idx].clone();
                self.play_foley_clip(SYNTH_EV_WATER_WALK, clip, pos, rolloff, 0.56 * jitter);
                self.last_water_step_played = Some(std::time::Instant::now());
            }
        }
    }

    fn play_resolved_water_clip(&mut self, resolved: ResolvedSound, pos: Vec3, rolloff: (f32, f32), gain_mul: f32) -> bool {
        let req = DecodeRequest {
            handle: self.water_foley.alloc_handle(),
            category: SoundCategory::Sound,
            resolved,
            actor: None,
            position: Some(pos),
            rolloff,
            semaphore: None,
            pitch_ratio: 1.0,
            voice_gen: 0,
        };
        if let Some(mut voice) = build_voice(&self.archives, &self.cache, req) {
            voice.fade_rate = 160.0;
            for seg in &mut voice.playlist {
                seg.gain_linear *= gain_mul;
            }
            self.send_op(MixerOp::AddVoice(voice));
            true
        } else {
            false
        }
    }

    fn play_foley_clip(&mut self, event_id: u32, audio: Arc<DecodedAudio>, pos: Vec3, rolloff: (f32, f32), gain_linear: f32) {
        let handle = self.water_foley.alloc_handle();
        let uuid: Uuid = (event_id, handle as u32);
        let voice = Voice {
            handle,
            event_id,
            target_uuid: uuid,
            category: SoundCategory::Sound,
            actor: None,
            position: Some(pos),
            rolloff,
            playlist: vec![PlaylistSegment {
                wav_uuid: uuid,
                audio,
                gain_linear,
                looping: false,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 0.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        };
        self.send_op(MixerOp::AddVoice(voice));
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

    /// Mutes or unmutes audio while the window is unfocused (Alt+Tab) without
    /// modifying the player's saved [`AudioSettings::muted`] preference.
    pub fn set_background_muted(&mut self, muted: bool) {
        if self.bg_muted != muted {
            self.bg_muted = muted;
            self.send_op(MixerOp::SetBackgroundMuted(muted));
        }
    }

    /// Returns whether audio is currently muted due to window focus loss.
    #[allow(dead_code)]
    pub fn is_background_muted(&self) -> bool {
        self.bg_muted
    }

    pub fn set_environment(&mut self, env: AudioEnvironment) {
        if self.last_env != env {
            self.last_env = env;
            self.send_op(MixerOp::SetEnvironment(env));
        }
    }

    /// Sync DARE event metadata (`Stop_*`, ambiance, jingle, and dialogue IDs)
    /// into `world`.
    pub fn sync_bank_info(&self, world: &mut World) {
        world.set_sound_bank_info(
            self.bank.stop_event_ids(),
            self.bank.ambiance_event_ids(),
            self.bank.jingle_event_ids(),
            self.bank.dialogue_event_ids(),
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
                map.retain(|_, e| {
                    e.category == SoundCategory::Music
                        || (e.category == SoundCategory::Ambiance && e.is_ambiance_bed)
                });
            }
        }

        let actor_positions: Vec<(ActorId, Vec3)> = world
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.active)
            .map(|(i, a)| (i, a.position()))
            .collect();

        let player_pos = world.main_actor.map(|id| world.actors[id].position());

        self.send_op(MixerOp::UpdateFrame {
            listener_pos,
            listener_right,
            player_pos,
            fast_forward,
            actor_positions,
        });

        // Coalesce same-frame Play + Stop pairs (target `Stop_*`, `StopCategory`,
        // or `StopAll` occurring later in the same tick), preventing 60Hz
        // stutter-pop spam and avoiding wasted background decodes.
        let mut cancelled_plays = vec![false; commands.len()];
        for i in 0..commands.len() {
            let SoundCommand::Play { category: play_cat, event_id: play_ev, actor: play_actor, .. } = commands[i] else {
                continue;
            };
            let Some(pev) = self.bank.event(play_ev) else { continue };
            if pev.action != EventAction::Play {
                continue;
            }
            let target = pev.target;
            for later in &commands[i + 1..] {
                match *later {
                    SoundCommand::StopAll => {
                        cancelled_plays[i] = true;
                        break;
                    }
                    SoundCommand::StopCategory(stop_cat) if stop_cat == play_cat => {
                        cancelled_plays[i] = true;
                        break;
                    }
                    SoundCommand::Play { event_id: stop_ev, actor: stop_actor, .. } => {
                        if let Some(sev) = self.bank.event(stop_ev) {
                            if sev.action == EventAction::Stop
                                && sev.target == target
                                && (stop_actor.is_none() || stop_actor == play_actor || play_actor.is_none())
                            {
                                cancelled_plays[i] = true;
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut loaded_bank = false;
        for (idx, cmd) in commands.into_iter().enumerate() {
            if cancelled_plays[idx] {
                continue;
            }
            if fast_forward {
                if let SoundCommand::Play { category, event_id, .. } = cmd {
                    let is_stop = self.bank.event(event_id).is_some_and(|e| e.action == EventAction::Stop);
                    let skip_non_bed_amb = category == SoundCategory::Ambiance
                        && !is_stop
                        && !self.bank.is_ambiance_bed(event_id);
                    if matches!(
                        category,
                        SoundCategory::Sound | SoundCategory::Voice | SoundCategory::Jingle | SoundCategory::Menu
                    ) || skip_non_bed_amb
                    {
                        continue;
                    }
                }
            }
            if matches!(cmd, SoundCommand::LoadBank(_)) {
                loaded_bank = true;
            }
            self.handle_command(cmd, listener_pos, player_pos);
        }
        if loaded_bank {
            self.sync_bank_info(world);
        }

        if fast_forward {
            let music_active = world.sound.current_music.is_some();
            world.set_sound_playback_state(false, music_active, &[], &[]);
            world.sound.set_music_beat_envelope(0.0, 0.0, 0, false);
        } else if self._stream.is_some() {
            // Only drive World's live playback state when we actually have a live
            // audio stream (otherwise keep World's headless fallback timers so
            // headless runs advance through voice-gated cutscenes!).
            let (mut vp, mut mp, mut events, mut handles) = match self.snapshot.lock() {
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
                    } else if e.category == SoundCategory::Music {
                        mp = true;
                    }
                    events.push(e.event_id);
                    handles.push(h);
                }
            }
            world.set_sound_playback_state(vp, mp, &events, &handles);
            let (beat_pulse, bass_energy, beat_count, live_beat) = self.beat_shared.load();
            world.sound.set_music_beat_envelope(beat_pulse, bass_energy, beat_count, live_beat && mp);
        } else {
            world.sound.set_music_beat_envelope(0.0, 0.0, 0, false);
        }
    }

    fn is_voice_bus_active(&self) -> bool {
        if let Ok(s) = self.snapshot.lock() {
            if s.voice_playing {
                return true;
            }
        }
        if let Ok(map) = self.in_flight.lock() {
            let cur_gen = self.voice_gen.load(Ordering::Acquire);
            if map.values().any(|e| e.category == SoundCategory::Voice && e.voice_gen == cur_gen) {
                return true;
            }
        }
        false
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

    fn is_semaphore_busy(&self, sem: u32) -> bool {
        if sem == 7 && self.is_voice_bus_active() {
            return true;
        }
        if let Ok(s) = self.snapshot.lock() {
            if s.active_semaphores.iter().any(|&(active_sem, _)| active_sem == sem) {
                return true;
            }
        }
        if let Ok(map) = self.in_flight.lock() {
            let cur_gen = self.voice_gen.load(Ordering::Acquire);
            if map.values().any(|e| {
                e.semaphore == Some(sem) && (e.category != SoundCategory::Voice || e.voice_gen == cur_gen)
            }) {
                return true;
            }
        }
        false
    }

    fn handle_command(&mut self, cmd: SoundCommand, listener_pos: Vec3, player_pos: Option<Vec3>) {
        match cmd {
            SoundCommand::Play { handle, category, event_id, actor, position, rolloff } => {
                // Check if this event is a Stop_* event in the DARE bank.
                let (semaphore, pitch_jitter) = if let Some(ev) = self.bank.event(event_id) {
                    if ev.action == EventAction::Stop {
                        let target = ev.target;
                        // Cancel any still-decoding in-flight request matching this target
                        // while holding `in_flight` across `send_op(StopTarget)` so no
                        // background decode can enqueue `AddVoice` after `StopTarget`.
                        {
                            let _guard = self.in_flight.lock().map(|mut map| {
                                map.retain(|_, e| {
                                    let matches_target = e.target_uuid == target || e.wav_uuids.contains(&target);
                                    let matches_actor = actor.is_none() || e.actor == actor || e.actor.is_none();
                                    !(matches_target && matches_actor)
                                });
                                map
                            });
                            self.send_op(MixerOp::StopTarget { target, actor });
                        }
                        if let Ok(mut snap) = self.snapshot.lock() {
                            let snap = &mut *snap;
                            let mut removed = false;
                            let mut i = 0;
                            while i < snap.active.len() {
                                let (ev_id, _, _) = snap.active[i];
                                let (v_target, v_wav, v_actor) =
                                    snap.active_meta.get(i).copied().unwrap_or(((0, 0), None, None));
                                let matches_target = v_target == target
                                    || v_wav == Some(target)
                                    || self.bank.event(ev_id).is_some_and(|e| e.target == target);
                                let matches_actor = actor.is_none() || v_actor == actor || v_actor.is_none();
                                if matches_target && matches_actor {
                                    snap.active.swap_remove(i);
                                    if i < snap.active_meta.len() {
                                        snap.active_meta.swap_remove(i);
                                    }
                                    removed = true;
                                } else {
                                    i += 1;
                                }
                            }
                            if removed {
                                snap.voice_playing = snap.active.iter().any(|&(_, _, c)| c == SoundCategory::Voice);
                                snap.music_playing = snap.active.iter().any(|&(_, _, c)| c == SoundCategory::Music);
                                let active = &snap.active;
                                let bank = &self.bank;
                                snap.active_semaphores.retain(|&(sem, cat)| {
                                    active.iter().any(|&(ev_id, _, c)| {
                                        c == cat && bank.event(ev_id).and_then(|e| e.semaphore_id()) == Some(sem)
                                    })
                                });
                            }
                        }
                        return;
                    }
                    (ev.semaphore_id(), ev.pitch_jitter())
                } else {
                    (None, 0.0)
                };

                // Avoid restarting music, looping/bed ambiance, or an identical voice line
                // that is already actively playing or decoding. One-shot 2D SFX emitted on
                // `SoundCategory::Ambiance` (e.g. `Play_BDr_TimerOn/Off*`) are allowed to
                // re-trigger cleanly.
                let is_ambiance_bed_ev = category == SoundCategory::Ambiance && self.bank.is_ambiance_bed(event_id);
                let dedup_on_bus = match category {
                    SoundCategory::Music | SoundCategory::Voice => true,
                    SoundCategory::Ambiance => is_ambiance_bed_ev || self.bank.is_looping_event(event_id),
                    _ => false,
                };
                if dedup_on_bus && self.is_event_active_on_bus(category, event_id) {
                    return;
                }

                // Player pickup chimes & HUD alerts are emitted either from a
                // parked cheap-character manager (`NIK_mPickup` 100-300u away from
                // the collected gem/crown!) or from Rayman/GenGratificator. Play
                // them as crisp 2D non-attenuated HUD SFX (`position = None`,
                // `actor = None`) so distance never silences them and rapid gem
                // trails arpeggiate cleanly without hitting the per-actor guard.
                let is_hud_2d_sfx = matches!(
                    event_id,
                    0x000b_0046 // Play_RSb_TimerOffAlert01 (suit expiry alert)
                    | 0x002a_008e // Play_BDb_TimerOffAlert01 (timer expiry alert)
                    | 0x002a_00ce // Play_BDr_LogoOff01 (Wood_50 Master Kaag arena switch cue)
                    | 0x002a_00cf // Play_BDr_LogoOn01 (Wood_50 Master Kaag blue light cue)
                    | 0x002a_00d0 // Play_BDr_SwitchActive01 (Wood_50 blue switch active)
                    | 0x002a_00d1 // Play_BDr_SignOn01 (Wood_50 arena sign cue)
                    | 0x002a_00d2 // Play_BDr_SwitchAlert01 (Wood_50 blue switch alert)
                    | 0x0055_0000 // Play_OI_PickUp01 (generic pickup)
                    | 0x0055_0014 // Play_OIr_Locket01 (cage medallion lock-in)
                    | 0x0055_0015 // Play_OI_Diamond01 (yellow/red/green gem)
                    | 0x0055_0016 // Play_OI_Diamond02 (gem)
                    | 0x0055_0017 // Play_OI_Diamond03 (gem)
                    | 0x0055_0018 // Play_OIr_Crown01 (crown jewel pickup via NIK_mPickup)
                    | 0x0055_0019 // Play_OIr_LocketGem01 (cage medallion chime)
                    | 0x0052_0025 // LAU_mLums red lum heal chime
                );

                // Never distance-cull looping 3D world SFX (`NIK_mGenSound` rivers,
                // waterfalls, fires, cauldrons, acid, lava, engines) on launch:
                // they are emitted once on tick 1 while Rayman is 100-450u away and
                // must fade in smoothly as he approaches!
                let is_looping_sfx = category == SoundCategory::Sound
                    && (self.bank.is_looping_event(event_id) || event_id == 0x000b_0046);

                // Unified ambient rate-limiting & room-scaled spatialization for
                // repetitive Knaaren banter/threats/creaks, Globox laughs, Teensie
                // cage cries, Hoodlum idle breathing, and background wildlife.
                let is_knaaren_banter = category == SoundCategory::Voice && is_knaaren_banter_voice(event_id);
                let throttle = if matches!(category, SoundCategory::Sound | SoundCategory::Voice) {
                    ambient_throttle_rule(event_id)
                } else {
                    None
                };
                if let Some(rule) = throttle {
                    if rule.suppress_during_voice && self.is_voice_bus_active() {
                        return;
                    }
                    if let Some(prev) = self.ambient_group_last.get(&rule.group) {
                        if prev.elapsed() < std::time::Duration::from_millis(rule.global_cooldown_ms) {
                            return;
                        }
                    }
                    if let Some(a) = actor {
                        if let Some(prev) = self.ambient_actor_last.get(&(rule.group, a)) {
                            if prev.elapsed() < std::time::Duration::from_millis(rule.per_actor_cooldown_ms) {
                                return;
                            }
                        }
                    }
                }

                let rolloff = throttle
                    .and_then(|r| r.rolloff)
                    .unwrap_or_else(|| rolloff.unwrap_or(DEFAULT_ROLLOFF));
                let dist = position.map(|pos| {
                    player_pos.map_or_else(
                        || pos.distance(listener_pos),
                        |pp| pos.distance(listener_pos).min(pos.distance(pp)),
                    )
                });

                // Skip faraway 3D *one-shot* SFX (and distant Knaaren banter) before
                // decoding; keep looping 3D world emitters alive so they fade in on approach.
                if (category == SoundCategory::Sound && !is_hud_2d_sfx && !is_looping_sfx) || is_knaaren_banter {
                    if let Some(d) = dist {
                        if d > rolloff.1 * 1.15 {
                            return;
                        }
                    }
                }

                // Honor DARE's built-in event semaphore (`CEventResData.params[1]`,
                // `Rayman3.exe` `0x40bb6f`) on `SoundCategory::Sound`: prevents
                // vocalizations/grunts (sem 7) from talking over active dialogue or
                // overlapping each other, and keeps timers/helico/wings (sem 2/3/4/5/8/11/12)
                // mutually exclusive without ever blocking scripted `Voice`/`Music`/`Jingle` lines.
                if category == SoundCategory::Sound {
                    let in_hearing_range = dist.is_none_or(|d| d < rolloff.1);
                    if let Some(sem) = semaphore {
                        if (!is_looping_sfx || in_hearing_range) && self.is_semaphore_busy(sem) {
                            return;
                        }
                    }
                }

                self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let is_rm_footstep = matches!(
                    event_id,
                    EV_RM_WALK_RIGHT | EV_RM_WALK_LEFT | EV_RM_RUN_RIGHT | EV_RM_RUN_LEFT | EV_RM_LANDING
                );
                let mut water_step_gain_boost = 1.0f32;
                let resolved = if is_rm_footstep && self.player_in_water {
                    // Enforce natural minimum cadence between animation water steps too,
                    // preventing rapid animation-blend double-hits.
                    let min_gap_ms = if matches!(event_id, EV_RM_WALK_RIGHT | EV_RM_WALK_LEFT) {
                        240
                    } else if event_id == EV_RM_LANDING {
                        120
                    } else {
                        180
                    };
                    if self.last_water_step_played.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(min_gap_ms)) {
                        return;
                    }
                    let sw_key = if self.player_water_deep || matches!(event_id, EV_RM_RUN_RIGHT | EV_RM_RUN_LEFT | EV_RM_LANDING) {
                        SWITCH_WATER_HARD
                    } else {
                        SWITCH_WATER_SOFT
                    };
                    let now = std::time::Instant::now();
                    self.last_anim_water_step = Some(now);
                    self.last_water_step_played = Some(now);
                    water_step_gain_boost = if matches!(event_id, EV_RM_WALK_RIGHT | EV_RM_WALK_LEFT) {
                        2.05
                    } else {
                        1.90
                    };
                    self.bank
                        .resolve_switch(event_id, sw_key, self.lang, self.rng)
                        .or_else(|| self.bank.resolve(event_id, self.lang, self.rng))
                } else {
                    self.bank.resolve(event_id, self.lang, self.rng)
                };
                let Some(mut resolved) = resolved else {
                    return;
                };
                if water_step_gain_boost != 1.0 {
                    for seg in &mut resolved.segments {
                        seg.gain_linear *= water_step_gain_boost;
                    }
                }
                if let Some(rule) = throttle {
                    let now = std::time::Instant::now();
                    self.ambient_group_last.insert(rule.group, now);
                    if let Some(a) = actor {
                        self.ambient_actor_last.insert((rule.group, a), now);
                    }
                }

                let voice_gen = if category == SoundCategory::Voice {
                    self.voice_gen.fetch_add(1, Ordering::AcqRel) + 1
                } else {
                    0
                };

                let pitch_ratio = if category == SoundCategory::Sound && !is_looping_sfx && pitch_jitter > 0.0 {
                    let u = (((self.rng >> 24) & 0xffff) as f64) / 65535.0;
                    (1.0 + (u * 2.0 - 1.0) * (pitch_jitter as f64)).clamp(0.70, 1.35)
                } else {
                    1.0
                };

                let resolved_looping = is_looping_sfx || resolved.segments.iter().any(|s| s.looping);
                let voice_position = ((matches!(category, SoundCategory::Sound) && !is_hud_2d_sfx) || is_knaaren_banter)
                    .then_some(position)
                    .flatten();
                let req = DecodeRequest {
                    handle,
                    category,
                    resolved,
                    actor: if is_hud_2d_sfx { None } else { actor },
                    position: voice_position,
                    rolloff,
                    semaphore,
                    pitch_ratio,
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
                        // frame sees it active (including semaphore occupancy)
                        // even before the next audio callback.
                        if let Ok(mut snap) = self.snapshot.lock() {
                            if voice.category == SoundCategory::Voice {
                                snap.voice_playing = true;
                            } else if voice.category == SoundCategory::Music {
                                snap.music_playing = true;
                            }
                            snap.active.push((voice.event_id, voice.handle, voice.category));
                            snap.active_meta.push((
                                voice.target_uuid,
                                voice.playlist.first().map(|s| s.wav_uuid),
                                voice.actor,
                            ));
                            if let Some(sem) = voice.semaphore {
                                if dist.is_none_or(|d| d < rolloff.1) {
                                    snap.active_semaphores.push((sem, voice.category));
                                }
                            }
                        }
                        self.send_op(MixerOp::AddVoice(voice));
                    }
                } else if let Some(tx) = &self.decode_tx {
                    let target_uuid = req.resolved.target_uuid;
                    let wav_uuids: Vec<Uuid> = req.resolved.segments.iter().map(|s| s.wav_uuid).collect();
                    let is_ambiance_bed = category == SoundCategory::Ambiance
                        && is_ambiance_theme_bed(&req.resolved.event_name, req.resolved.is_program, req.resolved.one_shot);
                    if let Ok(mut map) = self.in_flight.lock() {
                        map.insert(
                            handle,
                            InFlightEntry {
                                event_id,
                                target_uuid,
                                wav_uuids,
                                category,
                                actor,
                                semaphore: dist.is_none_or(|d| d < rolloff.1).then_some(semaphore).flatten(),
                                looping: resolved_looping,
                                is_ambiance_bed,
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
                {
                    let _guard = self.in_flight.lock().map(|mut map| {
                        map.retain(|_, e| e.category != cat);
                        map
                    });
                    self.send_op(MixerOp::StopCategory(cat));
                }
                if let Ok(mut snap) = self.snapshot.lock() {
                    let mut i = 0;
                    while i < snap.active.len() {
                        if snap.active[i].2 == cat {
                            snap.active.swap_remove(i);
                            if i < snap.active_meta.len() {
                                snap.active_meta.swap_remove(i);
                            }
                        } else {
                            i += 1;
                        }
                    }
                    snap.active_semaphores.retain(|&(_, c)| c != cat);
                    if cat == SoundCategory::Voice {
                        snap.voice_playing = false;
                    } else if cat == SoundCategory::Music {
                        snap.music_playing = false;
                    }
                }
            }
            SoundCommand::StopActor(actor) => {
                // Only cancel *looping* in-flight decodes on actor death/deactivation
                // (matching `MixerOp::StopActor`), so one-shot ADPCM death SFX emitted
                // right before `KillPerso(Me)` still finish playing cleanly.
                {
                    let _guard = self.in_flight.lock().map(|mut map| {
                        map.retain(|_, e| !(e.actor == Some(actor) && e.looping));
                        map
                    });
                    self.send_op(MixerOp::StopActor(actor));
                }
            }
            SoundCommand::StopAll => {
                self.voice_gen.fetch_add(1, Ordering::AcqRel);
                {
                    let _guard = self.in_flight.lock().map(|mut map| {
                        map.clear();
                        map
                    });
                    self.send_op(MixerOp::StopAll);
                }
                if let Ok(mut snap) = self.snapshot.lock() {
                    snap.voice_playing = false;
                    snap.music_playing = false;
                    snap.active.clear();
                    snap.active_meta.clear();
                    snap.active_semaphores.clear();
                }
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
                        // Keep decoded cache bounded (~384 unique waves), evicting
                        // unreferenced waves first so active/common SFX don't spike.
                        if c.len() > 384 {
                            c.retain(|_, v| Arc::strong_count(v) > 1);
                            if c.len() > 384 {
                                c.clear();
                            }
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

    let is_ambiance_bed = req.category == SoundCategory::Ambiance
        && is_ambiance_theme_bed(&req.resolved.event_name, req.resolved.is_program, req.resolved.one_shot);
    let is_one_shot = req.resolved.one_shot || is_one_shot_music(req.category, &req.resolved.event_name, &playlist);
    let loop_playlist = !is_one_shot
        && req.category != SoundCategory::Voice
        && (req.category == SoundCategory::Music
            || is_ambiance_bed
            || playlist.iter().any(|s| s.looping));
    let loop_start_idx = req.resolved.loop_start_idx.min(playlist.len().saturating_sub(1));
    let fade_in = req.category == SoundCategory::Music || is_ambiance_bed;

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
        loop_start_idx,
        loop_playlist,
        is_ambiance_bed,
        semaphore: req.semaphore,
        pitch_ratio: req.pitch_ratio,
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
    beat_shared: Arc<MusicBeatShared>,
    op_rx: Receiver<MixerOp>,
) -> (Option<cpal::Stream>, f32) {
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        log::warn!("audio: no default output device; continuing silently");
        return (None, 44100.0);
    };
    let mut config = match device.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("audio: default_output_config failed ({e}); continuing silently");
            return (None, 44100.0);
        }
    };
    let supported_fmt = |f: cpal::SampleFormat| {
        matches!(
            f,
            cpal::SampleFormat::F32
                | cpal::SampleFormat::I16
                | cpal::SampleFormat::U16
                | cpal::SampleFormat::I32
                | cpal::SampleFormat::U32
                | cpal::SampleFormat::F64
        )
    };
    if !supported_fmt(config.sample_format()) {
        if let Ok(mut ranges) = device.supported_output_configs() {
            if let Some(best) = ranges.find(|r| supported_fmt(r.sample_format()) && r.channels() >= 1) {
                config = best.with_max_sample_rate();
            }
        }
    }
    let sample_rate = config.sample_rate() as f32;
    let channels = config.channels() as usize;
    let mut mixer = MixerState::new(sample_rate, user, snapshot, in_flight, beat_shared);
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
        cpal::SampleFormat::F64 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [f64], _| {
                    while let Ok(op) = op_rx.try_recv() {
                        mixer.apply_op(op);
                    }
                    scratch.resize(data.len(), 0.0f32);
                    mixer.mix_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = src.clamp(-1.0, 1.0) as f64;
                    }
                },
                err_fn,
                None,
            )
        }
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
        cpal::SampleFormat::I32 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [i32], _| {
                    while let Ok(op) = op_rx.try_recv() {
                        mixer.apply_op(op);
                    }
                    scratch.resize(data.len(), 0.0f32);
                    mixer.mix_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) as f64 * i32::MAX as f64) as i32;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U32 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [u32], _| {
                    while let Ok(op) = op_rx.try_recv() {
                        mixer.apply_op(op);
                    }
                    scratch.resize(data.len(), 0.0f32);
                    mixer.mix_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = ((src.clamp(-1.0, 1.0) as f64 * 0.5 + 0.5) * u32::MAX as f64) as u32;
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
    fn water_foley_bank_synthesizes_distinct_jump_run_and_walk_waveforms() {
        let bank = WaterFoleyBank::generate();
        let rms = |a: &DecodedAudio| -> f32 {
            assert_eq!(a.sample_rate, 44100);
            assert_eq!(a.channels, 1);
            assert!(!a.samples.is_empty());
            let sum_sq: f64 = a.samples.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum();
            (sum_sq / a.samples.len() as f64).sqrt() as f32
        };
        let jump_rms = rms(&bank.jump_splash[0]);
        let run_rms = rms(&bank.run_step[0]);
        let walk_rms = rms(&bank.walk_step[0]);
        assert!(jump_rms > 0.05 && run_rms > 0.04 && walk_rms > 0.02, "water clips must be audible (jump={jump_rms:.3}, run={run_rms:.3}, walk={walk_rms:.3})");
        assert!(run_rms > walk_rms * 1.25, "running water footsteps must be noticeably livelier than walking sloshes (run={run_rms:.3}, walk={walk_rms:.3})");
        assert!(bank.jump_splash[0].duration_secs() > 0.55, "jump splash must have full plunge tail");
        assert_ne!(bank.run_step[0].samples, bank.run_step[1].samples, "step variants must differ naturally");
        assert_ne!(bank.walk_step[0].samples, bank.walk_step[1].samples, "walk variants must differ naturally");
    }

    #[test]
    fn installed_fixe_water_footsteps_and_splash_decode_cleanly() {
        let Some(data_dir) = r3_data::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "wood_10").expect("load wood_10 bank");
        let archives = AudioArchives::open(&data_dir).expect("open audio archives");
        let cases = [
            ("walk_L_soft", EV_RM_WALK_LEFT, Some(SWITCH_WATER_SOFT)),
            ("walk_R_soft", EV_RM_WALK_RIGHT, Some(SWITCH_WATER_SOFT)),
            ("walk_L_hard", EV_RM_WALK_LEFT, Some(SWITCH_WATER_HARD)),
            ("run_L_soft", EV_RM_RUN_LEFT, Some(SWITCH_WATER_SOFT)),
            ("run_R_hard", EV_RM_RUN_RIGHT, Some(SWITCH_WATER_HARD)),
            ("land_hard", EV_RM_LANDING, Some(SWITCH_WATER_HARD)),
            ("splash_in", EV_WATER_SPLASH_IN, None),
        ];
        for (label, ev, sw) in cases {
            let resolved = match sw {
                Some(k) => bank.resolve_switch(ev, k, *b"ENGL", 7),
                None => bank.resolve(ev, *b"ENGL", 7),
            }
            .unwrap_or_else(|| panic!("failed to resolve {label} ({ev:#x})"));
            assert!(!resolved.segments.is_empty(), "{label} has no segments");
            let seg = &resolved.segments[0];
            let dec = archives.decode(&seg.wave).unwrap_or_else(|e| panic!("decode {label} ({}): {e}", seg.wav_name));
            let rms = (dec.samples.iter().map(|&s| {
                let f = s as f32 / 32768.0;
                f * f
            }).sum::<f32>() / dec.samples.len().max(1) as f32).sqrt();
            let peak = dec.samples.iter().map(|&s| (s as f32 / 32768.0).abs()).fold(0.0f32, f32::max);
            eprintln!(
                "WATER_PCM {label}: wav={} sr={} ch={} dur={:.3}s gain={:.3} rms={:.4} peak={:.4} eff_rms={:.4}",
                seg.wav_name,
                dec.sample_rate,
                dec.channels,
                dec.duration_secs(),
                seg.gain_linear,
                rms,
                peak,
                rms * seg.gain_linear
            );
            assert!(dec.samples.len() > 200 && rms > 0.005, "{label} decoded empty/silent (rms={rms})");
        }
    }

    #[test]
    fn spatial_panning_and_rolloff() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap, inflight, beat);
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
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap.clone(), inflight, beat);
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
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), snap.clone(), inflight, beat);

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
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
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

    #[test]
    fn reverb_tail_decays_smoothly_without_nans() {
        let mut dsp = EnvDsp::new(48_000.0);
        let cave = AudioEnvironment::for_level("Knaar_10", false, true);
        assert!(cave.wet > 0.2 && cave.room_size > 0.8);
        dsp.cur = cave;
        dsp.target = cave;

        let dt = 1.0 / 48_000.0;
        // Feed a short 10ms impulse burst
        for _ in 0..480 {
            let (l, r) = dsp.process_frame(0.5, 0.5, 0.5, 0.5, dt);
            assert!(l.is_finite() && r.is_finite());
        }
        // Measure early reverb tail (50ms..150ms after burst) vs late tail (1.5s..1.6s)
        let mut early_energy = 0.0f32;
        for _ in 0..2400 {
            let _ = dsp.process_frame(0.0, 0.0, 0.0, 0.0, dt);
        }
        for _ in 0..4800 {
            let (l, r) = dsp.process_frame(0.0, 0.0, 0.0, 0.0, dt);
            assert!(l.is_finite() && r.is_finite());
            early_energy += l * l + r * r;
        }
        for _ in 0..64_000 {
            let _ = dsp.process_frame(0.0, 0.0, 0.0, 0.0, dt);
        }
        let mut late_energy = 0.0f32;
        for _ in 0..4800 {
            let (l, r) = dsp.process_frame(0.0, 0.0, 0.0, 0.0, dt);
            assert!(l.is_finite() && r.is_finite());
            late_energy += l * l + r * r;
        }
        assert!(early_energy > 0.01, "expected audible cave reverb tail: {early_energy}");
        assert!(late_energy < early_energy * 0.25, "expected smooth decay: early={early_energy}, late={late_energy}");
    }

    #[test]
    fn underwater_lowpass_attenuates_high_frequencies() {
        let sr = 48_000.0f32;
        let dt = 1.0 / sr;
        let measure_rms = |env: AudioEnvironment, freq_hz: f32| -> f32 {
            let mut dsp = EnvDsp::new(sr);
            dsp.cur = env;
            dsp.target = env;
            let mut sum_sq = 0.0f32;
            let n = 4800;
            for i in 0..n {
                let s = (2.0 * std::f32::consts::PI * freq_hz * i as f32 * dt).sin();
                let (l, _) = dsp.process_frame(s, s, 0.0, 0.0, dt);
                if i >= 480 {
                    sum_sq += l * l;
                }
            }
            (sum_sq / (n - 480) as f32).sqrt()
        };

        let uw = AudioEnvironment::for_level("Swamp_60", true, true);
        let dry_hi = measure_rms(AudioEnvironment::DRY, 6000.0);
        let uw_hi = measure_rms(uw, 6000.0);
        let uw_lo = measure_rms(uw, 180.0);

        assert!(dry_hi > 0.65, "dry 6 kHz signal must pass untouched: {dry_hi}");
        assert!(uw_hi < dry_hi * 0.15, "underwater LPF must strongly muffle 6 kHz: uw={uw_hi}, dry={dry_hi}");
        assert!(uw_lo > 0.45, "underwater LPF must preserve warm 180 Hz bass: {uw_lo}");
        // Classic mode must always stay completely dry
        assert_eq!(AudioEnvironment::for_level("Knaar_10", true, false), AudioEnvironment::DRY);
    }

    #[test]
    fn boss_camera_uses_player_distance_for_3d_rolloff() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap, in_flight, beat);
        // Simulate `Wood_50` overhead boss camera 55u away from arena center `(7.7, 1.2, -3.2)`
        // while Rayman stands near `(10.0, 0.0, -3.0)` (only 2.6u away!).
        let emitter = Vec3::new(7.7, 1.2, -3.2);
        let boss_cam = Vec3::new(48.0, 32.0, 18.0);
        let player = Vec3::new(10.0, 0.0, -3.0);
        assert!(emitter.distance(boss_cam) > DEFAULT_ROLLOFF.1);

        let make_voice = || Voice {
            handle: 1,
            event_id: 0x0012_0001,
            target_uuid: (3, 0x0012_0001),
            category: SoundCategory::Sound,
            actor: Some(1),
            position: Some(emitter),
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 0x0012_0001), audio: test_tone(48_000, 1024, 20_000), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        };

        // Without player position, 55u camera distance silences the emitter past far=50u.
        mixer.apply_op(MixerOp::UpdateFrame {
            listener_pos: boss_cam,
            listener_right: Vec3::X,
            player_pos: None,
            fast_forward: false,
            actor_positions: Vec::new(),
        });
        mixer.add_voice(make_voice());
        let mut buf_far = vec![0.0f32; 128 * 2];
        mixer.mix_into(&mut buf_far, 2);
        let peak_far = buf_far.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak_far < 1e-4, "without player_pos, 55u distant sound should attenuate to 0 (got {peak_far})");

        // With player_pos near the emitter, distance rolloff uses min(cam_dist, player_dist)
        // so arena SFX ring out clearly at full near-field level.
        mixer.apply_op(MixerOp::UpdateFrame {
            listener_pos: boss_cam,
            listener_right: Vec3::X,
            player_pos: Some(player),
            fast_forward: false,
            actor_positions: Vec::new(),
        });
        let mut buf_near = vec![0.0f32; 128 * 2];
        mixer.mix_into(&mut buf_near, 2);
        let peak_near = buf_near.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak_near > 0.25, "with player_pos near emitter, distant boss cam must still hear arena SFX clearly (got {peak_near})");
    }

    #[test]
    fn music_beat_tracker_locks_onto_disco_kicks() {
        let sr = 48_000.0f32;
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(sr, AudioSettings::default(), snap, in_flight, beat.clone());

        // Synthesize 2.5 seconds of 125 BPM (0.48s/beat) 75 Hz bass kicks over a soft pad.
        let total = (sr * 2.5) as usize;
        let mut pcm = Vec::with_capacity(total);
        for i in 0..total {
            let t = i as f32 / sr;
            let phase = t % 0.48;
            let kick_env = (-phase * 28.0).exp();
            let kick = (2.0 * std::f32::consts::PI * 75.0 * t).sin() * kick_env * 0.72;
            let pad = (2.0 * std::f32::consts::PI * 110.0 * t).sin() * 0.08;
            pcm.push(((kick + pad).clamp(-1.0, 1.0) * 32767.0) as i16);
        }
        let decoded = Arc::new(DecodedAudio { sample_rate: sr as u32, channels: 1, samples: pcm });
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x004b_0001,
            target_uuid: (3, 1),
            category: SoundCategory::Music,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 1), audio: decoded, gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 100.0,
            paused: false,
        });

        let mut max_pulse = 0.0f32;
        let mut max_bass = 0.0f32;
        let mut buf = vec![0.0f32; 480 * 2]; // 10 ms chunks
        for _ in 0..245 {
            mixer.mix_into(&mut buf, 2);
            let (p, b, _, active) = beat.load();
            if active {
                max_pulse = max_pulse.max(p);
                max_bass = max_bass.max(b);
            }
        }
        let (_, _, count, _) = beat.load();
        assert!(
            (4..=6).contains(&count),
            "2.5s of 125 BPM kicks should trigger ~5 beats, got {count}"
        );
        assert!(max_pulse > 0.75, "beat pulse must peak crisply on kicks (max_pulse={max_pulse:.2})");
        assert!(max_bass > 0.35, "bass energy must track low-end groove (max_bass={max_bass:.2})");

        // After the track ends, silence must decay beat_pulse and clear active.
        for _ in 0..60 {
            mixer.mix_into(&mut buf, 2);
        }
        let (p_end, _, _, active_end) = beat.load();
        assert!(!active_end && p_end < 0.05, "silence must clear beat tracker (active={active_end}, pulse={p_end:.3})");
    }

    #[test]
    fn one_shot_music_stingers_and_globox_ambient_laughs_classify_cleanly() {
        let short_audio = Arc::new(DecodedAudio { sample_rate: 48_000, channels: 1, samples: vec![0; 48_000 * 3] });
        let long_audio = Arc::new(DecodedAudio { sample_rate: 48_000, channels: 1, samples: vec![0; 48_000 * 30] });
        let seg_short = vec![PlaylistSegment { wav_uuid: (1, 1), audio: short_audio.clone(), gain_linear: 1.0, looping: false }];
        let seg_long_loop = vec![PlaylistSegment { wav_uuid: (1, 2), audio: long_audio.clone(), gain_linear: 1.0, looping: true }];
        let seg_long_once = vec![PlaylistSegment { wav_uuid: (1, 3), audio: long_audio, gain_linear: 1.0, looping: false }];

        // Riddle solved (`Play_MJ_*`), suit pickup (`Play_MVt_Rm_*`), outros (`*_Ou`),
        // and short (< 8s) single-segment stingers like Knaar_10's Gong Room yell must never loop.
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MJ_Rm_01TrickB", &seg_long_loop));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MVt_Rm_01SnipeB", &seg_long_loop));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MKt_Kn_01Yell", &seg_short));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MM_Area_Ou", &seg_long_loop));
        assert!(is_one_shot_music(SoundCategory::Jingle, "Play_Any", &seg_long_loop));
        // Full ambient/exploration music tracks must continue looping normally.
        assert!(!is_one_shot_music(SoundCategory::Music, "Play_MM_Kn_01Explo", &seg_long_loop));
        assert!(!is_one_shot_music(SoundCategory::Music, "Play_MM_Kn_01Explo", &seg_long_once));

        // Globox ambient/drunk laugh lines are throttled while story dialogue (`Play_VD_*`) is untouched.
        assert!(is_globox_ambient_laugh(0x0039_0004));
        assert!(is_globox_ambient_laugh(0x0039_0013));
        assert!(is_globox_ambient_laugh(0x0040_00d7));
        assert!(!is_globox_ambient_laugh(0x0040_0001));

        // All 5 Teensie cage help cries across worlds are classified for shared cooldown & 3D culling.
        for id in [0x0043_0005, 0x0043_0009, 0x0043_0010, 0x0043_0012, 0x0043_001a] {
            assert!(is_cage_help_cry(id), "expected cage help cry {id:#x} to be classified");
        }
        assert!(!is_cage_help_cry(0x0055_0015));
        assert!(!is_cage_help_cry(0x0047_0051));
    }

    #[test]
    fn low_master_volume_preserves_quiet_sfx_gems_and_powerdown_jingles() {
        let user = AudioSettings { master: 0.05, music: 0.8, sfx: 1.0, voice: 1.0, muted: false, ..AudioSettings::default() };
        let cases = [
            ("yellow_gem_Diamond01", SoundCategory::Sound, 0.546f32),
            ("green_gem_Diamond03", SoundCategory::Sound, 0.626),
            ("suit_PowerDown", SoundCategory::Jingle, 0.546),
            ("footstep_SRs_RmRight", SoundCategory::Sound, 0.310),
            ("ambiance_KnaarenDry", SoundCategory::Ambiance, 0.389),
            ("ducked_music", SoundCategory::Music, 0.450),
        ];
        for (label, cat, gain_linear) in cases {
            let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
            let in_flight = Arc::new(Mutex::new(HashMap::new()));
            let beat = Arc::new(MusicBeatShared::default());
            let mut mixer = MixerState::new(48_000.0, user, snap, in_flight, beat);
            mixer.add_voice(Voice {
                handle: 1,
                event_id: 0x0055_0015,
                target_uuid: (3, 1),
                category: cat,
                actor: None,
                position: None,
                rolloff: DEFAULT_ROLLOFF,
                playlist: vec![PlaylistSegment {
                    wav_uuid: (3, 1),
                    audio: test_tone(48_000, 512, 16_384),
                    gain_linear,
                    looping: false,
                }],
                segment_idx: 0,
                loop_start_idx: 0,
                loop_playlist: false,
                is_ambiance_bed: false,
                semaphore: None,
                pitch_ratio: 1.0,
                cursor: 0.0,
                fade_gain: 1.0,
                fade_target: 1.0,
                fade_rate: 300.0,
                paused: false,
            });
            let mut buf = vec![0.0f32; 128 * 2];
            mixer.mix_into(&mut buf, 2);
            let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(
                peak > 0.004,
                "{label} (cat={cat:?}, gain={gain_linear}) must stay audible at master=0.05 (peak={peak})"
            );
        }

        // Even at master=0.01 (1%), quiet 0.31-gain SFX must still mix cleanly instead of hard-gating to 0.
        let tiny_user = AudioSettings { master: 0.01, music: 0.5, sfx: 0.5, voice: 0.5, muted: false, ..AudioSettings::default() };
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, tiny_user, snap, in_flight, beat);
        mixer.add_voice(Voice {
            handle: 2,
            event_id: 0x000c_0002,
            target_uuid: (3, 2),
            category: SoundCategory::Sound,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 2),
                audio: test_tone(48_000, 512, 16_384),
                gain_linear: 0.31,
                looping: false,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        let mut buf = vec![0.0f32; 64 * 2];
        mixer.mix_into(&mut buf, 2);
        let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.0005, "1% master + 50% sfx quiet footstep must still mix cleanly (peak={peak})");
    }

    #[test]
    fn voice_eviction_preserves_2d_hud_sfx_and_clears_contended_in_flight() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap, in_flight.clone(), beat);

        // 1. Add a 2D HUD gem chime first, then fill all remaining slots with 3D world SFX.
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x0055_0015,
            target_uuid: (3, 1),
            category: SoundCategory::Sound,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 1), audio: test_tone(48_000, 48_000, 12_000), gain_linear: 0.55, looping: false }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        for i in 1..MAX_VOICES {
            mixer.add_voice(Voice {
                handle: (i + 1) as i32,
                event_id: 0x0027_0014,
                target_uuid: (3, 100 + i as u32),
                category: SoundCategory::Sound,
                actor: Some(i),
                position: Some(Vec3::new((i as f32) * 0.5, 0.0, 0.0)),
                rolloff: DEFAULT_ROLLOFF,
                playlist: vec![PlaylistSegment { wav_uuid: (3, 100 + i as u32), audio: test_tone(48_000, 48_000, 8_000), gain_linear: 0.5, looping: false }],
                segment_idx: 0,
                loop_start_idx: 0,
                loop_playlist: false,
                is_ambiance_bed: false,
                semaphore: None,
                pitch_ratio: 1.0,
                cursor: 0.0,
                fade_gain: 1.0,
                fade_target: 1.0,
                fade_rate: 300.0,
                paused: false,
            });
        }
        // Adding one more voice must evict the farthest 3D SFX (handle == MAX_VOICES), NOT the 2D gem chime!
        mixer.add_voice(Voice {
            handle: 999,
            event_id: 0x0055_0016,
            target_uuid: (3, 999),
            category: SoundCategory::Sound,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 999), audio: test_tone(48_000, 48_000, 12_000), gain_linear: 0.55, looping: false }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        assert!(mixer.voices.iter().any(|v| v.handle == 1), "2D HUD gem chime must survive 3D voice eviction");
        assert!(!mixer.voices.iter().any(|v| v.handle == MAX_VOICES as i32), "farthest 3D SFX should be evicted first");

        // 2. If `in_flight` is temporarily locked during `add_voice`, the next `mix_into` must still drain it.
        {
            let mut guard = in_flight.lock().unwrap();
            guard.insert(
                777,
                InFlightEntry {
                    event_id: 0x0047_0051,
                    target_uuid: (3, 777),
                    wav_uuids: vec![(3, 777)],
                    category: SoundCategory::Voice,
                    actor: None,
                    semaphore: Some(7),
                    looping: false,
                    is_ambiance_bed: false,
                    voice_gen: 1,
                },
            );
            mixer.add_voice(Voice {
                handle: 777,
                event_id: 0x0047_0051,
                target_uuid: (3, 777),
                category: SoundCategory::Voice,
                actor: None,
                position: None,
                rolloff: DEFAULT_ROLLOFF,
                playlist: vec![PlaylistSegment { wav_uuid: (3, 777), audio: test_tone(48_000, 4096, 10_000), gain_linear: 1.0, looping: false }],
                segment_idx: 0,
                loop_start_idx: 0,
                loop_playlist: false,
                is_ambiance_bed: false,
                semaphore: Some(7),
                pitch_ratio: 1.0,
                cursor: 0.0,
                fade_gain: 1.0,
                fade_target: 1.0,
                fade_rate: 300.0,
                paused: false,
            });
            assert!(guard.contains_key(&777), "locked map defers removal without blocking realtime thread");
        }
        let mut buf = vec![0.0f32; 64 * 2];
        mixer.mix_into(&mut buf, 2);
        assert!(!in_flight.lock().unwrap().contains_key(&777), "deferred in-flight removal must flush cleanly on next callback");
    }

    #[test]
    fn installed_knaar_30_gems_suit_jingles_and_ambiance_mix_cleanly_at_low_master() {
        let Some(data_dir) = r3_data::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "knaar_30").expect("load knaar_30 bank");
        let archives = AudioArchives::open(&data_dir).expect("open audio archives");
        let cache = Mutex::new(HashMap::new());
        let user = AudioSettings { master: 0.05, music: 0.8, sfx: 1.0, voice: 1.0, muted: false, ..AudioSettings::default() };
        let cases = [
            ("Play_OI_Diamond01", 0x0055_0015u32, SoundCategory::Sound),
            ("Play_OI_Diamond02", 0x0055_0016, SoundCategory::Sound),
            ("Play_OI_Diamond03", 0x0055_0017, SoundCategory::Sound),
            ("Play_RSb_TimerOffAlert01", 0x000b_0046, SoundCategory::Sound),
            ("Play_MJ_Rm_01PowerDown", 0x003b_0027, SoundCategory::Jingle),
            ("Play_MJ_Rm_01PowerUp", 0x003b_0028, SoundCategory::Jingle),
            ("Play_SRs_RmRight", 0x000c_0002, SoundCategory::Sound),
        ];
        for (label, ev_id, cat) in cases {
            let resolved = bank
                .resolve(ev_id, r3_data::sound::LANG_DE, 1)
                .unwrap_or_else(|| panic!("resolve {label} ({ev_id:#x})"));
            let voice = build_voice(
                &archives,
                &cache,
                DecodeRequest {
                    handle: 1,
                    category: cat,
                    resolved,
                    actor: None,
                    position: None,
                    rolloff: DEFAULT_ROLLOFF,
                    semaphore: None,
                    pitch_ratio: 1.0,
                    voice_gen: 0,
                },
            )
            .unwrap_or_else(|| panic!("build_voice {label}"));
            let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
            let in_flight = Arc::new(Mutex::new(HashMap::new()));
            let beat = Arc::new(MusicBeatShared::default());
            let mut mixer = MixerState::new(48_000.0, user, snap, in_flight, beat);
            mixer.add_voice(voice);
            // Mix 200ms (9600 frames) so both fade-in ramp and full transient play through.
            let mut buf = vec![0.0f32; 9600 * 2];
            mixer.mix_into(&mut buf, 2);
            let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(
                peak > 0.002,
                "{label} ({ev_id:#x}) must produce audible output at master=0.05 (peak={peak})"
            );
        }
    }

    #[test]
    fn playlist_loop_start_idx_plays_intro_once_then_loops_body() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap, in_flight, beat);

        // Segment 0 = 100-frame intro (amp 20_000), Segment 1 = 100-frame body (amp 5_000).
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x0045_0000,
            target_uuid: (3, 1),
            category: SoundCategory::Music,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![
                PlaylistSegment { wav_uuid: (3, 10), audio: test_tone(48_000, 100, 20_000), gain_linear: 1.0, looping: false },
                PlaylistSegment { wav_uuid: (3, 11), audio: test_tone(48_000, 100, 5_000), gain_linear: 1.0, looping: false },
            ],
            segment_idx: 0,
            loop_start_idx: 1,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 100.0,
            paused: false,
        });

        let mut buf = vec![0.0f32; 100 * 2];
        mixer.mix_into(&mut buf, 2);
        assert_eq!(mixer.voices[0].segment_idx, 1, "after intro finishes, must advance to body");
        // Mix through 3 full body lengths; must stay on segment 1 and never wrap back to intro 0!
        for _ in 0..3 {
            mixer.mix_into(&mut buf, 2);
            assert_eq!(mixer.voices[0].segment_idx, 1, "loop must wrap to loop_start_idx=1, skipping intro");
        }
    }

    #[test]
    fn knaaren_creatures_and_mjt_jingles_throttle_and_classify_properly() {
        // Knaaren patrol threats & body creaks must be rate-limited with room-scaled rolloff,
        // while combat hits/attacks stay immediate.
        let threat = ambient_throttle_rule(0x0027_0014).expect("Play_VOr_KnThreat01 must be throttled");
        assert!(threat.global_cooldown_ms >= 3_000 && threat.suppress_during_voice);
        assert!(threat.rolloff.is_some_and(|(_, far)| far <= 30.0));

        let creak2 = ambient_throttle_rule(0x001d_0008).expect("Play_PKr_BodyCreak02 must be throttled");
        let creak3 = ambient_throttle_rule(0x001d_0009).expect("Play_PKr_BodyCreak03 must be throttled");
        assert_eq!(creak2.group, creak3.group, "body creak variants must share one cooldown bucket");

        assert!(ambient_throttle_rule(0x0027_0000).is_none(), "Knaaren combat attack must stay immediate");
        assert!(ambient_throttle_rule(0x0027_0003).is_none(), "Knaaren combat pain must stay immediate");
        assert!(ambient_throttle_rule(0x004e_0002).is_some(), "Play_PVr_Mouse01 must be throttled");
        assert!(ambient_throttle_rule(0x004e_0003).is_some(), "Play_PVr_Bat01 must be throttled");
        assert!(ambient_throttle_rule(0x0014_0015).is_some(), "Play_VOr_CSniBreathe01 must be throttled");

        // `Play_MJt_*`, `Play_MGr_*`, `*_Ou2`, and `*_01Out` must never loop infinitely.
        let long = vec![PlaylistSegment { wav_uuid: (1, 1), audio: test_tone(48_000, 48_000 * 20, 4_000), gain_linear: 1.0, looping: false }];
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MJt_Plum_01Win", &long));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MJt_Plum_01Lose", &long));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MGr_Sk10_01Save", &long));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MGt_Sk10_01Out", &long));
        assert!(is_one_shot_music(SoundCategory::Music, "Play_MSt_Bg_01Speech_Ou2", &long));
        assert!(!is_one_shot_music(SoundCategory::Music, "Play_MGt_Sk10_01Disco", &long));
    }

    #[test]
    fn distant_silent_loop_does_not_occupy_semaphore_and_becomes_audible_on_approach() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap.clone(), in_flight, beat);

        // Place a looping 3D emitter 200u away (outside far=50u) carrying semaphore 7.
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x0039_001e,
            target_uuid: (3, 1),
            category: SoundCategory::Sound,
            actor: Some(2),
            position: Some(Vec3::new(200.0, 0.0, 0.0)),
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { wav_uuid: (3, 1), audio: test_tone(48_000, 1024, 16_000), gain_linear: 1.0, looping: true }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: Some(7),
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        assert!(
            snap.lock().unwrap().active_semaphores.is_empty(),
            "out-of-range silent loop must not block nearby sounds on semaphore 7"
        );

        let mut buf = vec![0.0f32; 128 * 2];
        mixer.mix_into(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0), "200u emitter must be silent while far");
        assert_eq!(mixer.voices.len(), 1, "looping emitter must remain alive while far");

        // Walk within 5u of the emitter -> it smoothly becomes audible and claims its semaphore!
        mixer.apply_op(MixerOp::UpdateFrame {
            listener_pos: Vec3::new(195.0, 0.0, 0.0),
            listener_right: Vec3::Y,
            player_pos: Some(Vec3::new(195.0, 0.0, 0.0)),
            fast_forward: false,
            actor_positions: Vec::new(),
        });
        mixer.mix_into(&mut buf, 2);
        let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.25, "looping emitter must become audible once approached (peak={peak})");
        assert!(
            snap.lock().unwrap().active_semaphores.contains(&(7, SoundCategory::Sound)),
            "audible voice must publish its semaphore"
        );
    }

    #[test]
    fn ambiance_one_shots_do_not_loop_and_layer_with_ambiance_bed() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap, in_flight, beat);

        // 1. Background ambiance bed (`Play_ALt_Flash01`, 0xee) loops continuously.
        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x0000_00ee,
            target_uuid: (3, 119),
            category: SoundCategory::Ambiance,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 112),
                audio: test_tone(48_000, 4800, 4_000),
                gain_linear: 1.0,
                looping: false,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: true,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 4.0,
            paused: false,
        });

        // 2. One-shot chime (`Play_BDr_TimerOn01`) + looping timer tick (`Play_BDb_Timer03`)
        //    both launch on `SoundCategory::Ambiance` without killing the bed or each other.
        mixer.add_voice(Voice {
            handle: 2,
            event_id: 0x002a_0083,
            target_uuid: (3, 0x2a00f0),
            category: SoundCategory::Ambiance,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 0x2a00f0),
                audio: test_tone(48_000, 2400, 12_000), // 50 ms
                gain_linear: 1.0,
                looping: false,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: Some(3),
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        mixer.add_voice(Voice {
            handle: 3,
            event_id: 0x002a_008b,
            target_uuid: (3, 0x2a0100),
            category: SoundCategory::Ambiance,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 0x2a0100),
                audio: test_tone(48_000, 2400, 12_000),
                gain_linear: 1.0,
                looping: true,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: Some(2),
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        assert_eq!(mixer.voices.len(), 3, "bed + one-shot chime + ticking loop must coexist");
        assert!(mixer.voices.iter().all(|v| !v.is_fading_out()), "non-bed Ambiance sounds must not fade out the bed or each other");

        // Advance 100 ms: one-shot TimerOn01 finishes cleanly, bed + Timer03 remain active.
        let mut buf = vec![0.0f32; 4800 * 2];
        mixer.mix_into(&mut buf, 2);
        assert!(!mixer.voices.iter().any(|v| v.event_id == 0x002a_0083), "one-shot TimerOn01 must finish naturally");
        assert!(mixer.voices.iter().any(|v| v.event_id == 0x0000_00ee), "background ambiance bed must keep playing");
        assert!(mixer.voices.iter().any(|v| v.event_id == 0x002a_008b), "looping Timer03 must keep playing until stopped");

        // 3. On timer expiry: Stop_BDb_Timer03 stops Timer03 and one-shot TimerOff01 plays once then finishes.
        mixer.apply_op(MixerOp::StopTarget { target: (3, 0x2a0100), actor: None });
        mixer.add_voice(Voice {
            handle: 4,
            event_id: 0x002a_0086,
            target_uuid: (3, 0x2a00fc),
            category: SoundCategory::Ambiance,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 0x2a00fc),
                audio: test_tone(48_000, 2400, 12_000), // 50 ms
                gain_linear: 1.0,
                looping: false,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: false,
            is_ambiance_bed: false,
            semaphore: Some(3),
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });
        // Mix 120 ms -> Timer03 finishes 60 ms fade-out and TimerOff01 finishes its 50 ms one-shot.
        let mut buf2 = vec![0.0f32; 5760 * 2];
        mixer.mix_into(&mut buf2, 2);
        assert_eq!(mixer.voices.len(), 1, "only background ambiance bed should remain after timer expiry");
        assert_eq!(mixer.voices[0].event_id, 0x0000_00ee);
    }

    #[test]
    fn installed_flash_10_trig_chrono_timer_off_stops_all_loops_and_goes_silent() {
        let Some(data_dir) = r3_data::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "flash_10").expect("load flash_10 bank");
        let archives = AudioArchives::open(&data_dir).expect("open audio archives");
        let cache = Mutex::new(HashMap::new());
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let mut mixer = MixerState::new(48_000.0, AudioSettings::default(), snap, in_flight, beat);

        let mut next_h = 1i32;
        let mut play_amb = |mixer: &mut MixerState, ev_id: u32| {
            let ev = bank.event(ev_id).unwrap_or_else(|| panic!("missing event {ev_id:#x}"));
            if ev.action == EventAction::Stop {
                mixer.apply_op(MixerOp::StopTarget { target: ev.target, actor: None });
                return;
            }
            let resolved = bank
                .resolve(ev_id, r3_data::sound::LANG_EN, 1)
                .unwrap_or_else(|| panic!("resolve {ev_id:#x}"));
            let h = next_h;
            next_h += 1;
            let voice = build_voice(
                &archives,
                &cache,
                DecodeRequest {
                    handle: h,
                    category: SoundCategory::Ambiance,
                    resolved,
                    actor: None,
                    position: None,
                    rolloff: DEFAULT_ROLLOFF,
                    semaphore: ev.semaphore_id(),
                    pitch_ratio: 1.0,
                    voice_gen: 0,
                },
            )
            .unwrap_or_else(|| panic!("build_voice {ev_id:#x}"));
            mixer.add_voice(voice);
        };

        // 1. `NIN_m_TrigChrono.rule[2]`: TimerOn01 (0.69s one-shot) + Timer03 (0.40s loop).
        play_amb(&mut mixer, 0x002a_0083);
        play_amb(&mut mixer, 0x002a_008b);
        assert_eq!(mixer.voices.len(), 2, "TimerOn01 and Timer03 must coexist on Ambiance");
        assert!(!mixer.voices[0].loop_playlist, "Play_BDr_TimerOn01 must NOT loop");
        assert!(mixer.voices[1].loop_playlist, "Play_BDb_Timer03 must loop");
        assert!(mixer.voices.iter().all(|v| !v.is_fading_out()), "Timer03 must not fade out TimerOn01");

        // Advance 1.0s -> TimerOn01 finishes naturally, Timer03 keeps looping.
        let mut buf = vec![0.0f32; 48_000 * 2];
        mixer.mix_into(&mut buf, 2);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].event_id, 0x002a_008b);

        // 2. Near expiry (`NIN_m_TrigChrono.rule[3]`): Stop_BDb_Timer03 + Play_BDb_TimerOffAlert01.
        play_amb(&mut mixer, 0x002a_008c);
        play_amb(&mut mixer, 0x002a_008e);
        mixer.mix_into(&mut buf, 2);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].event_id, 0x002a_008e);
        assert!(mixer.voices[0].loop_playlist, "Play_BDb_TimerOffAlert01 must loop until stopped");

        // 3. Timer expiry (`NIN_m_TrigChrono.rule[3]` else branch):
        //    Stop all 4 timer loops + play one-shot Play_BDr_TimerOff01 (0x2a0086, ~0.91s).
        for ev in [0x002a_0088u32, 0x002a_008a, 0x002a_008c, 0x002a_008f, 0x002a_0086] {
            play_amb(&mut mixer, ev);
        }
        let timer_off = mixer
            .voices
            .iter()
            .find(|v| v.event_id == 0x002a_0086)
            .expect("Play_BDr_TimerOff01 must be queued");
        assert!(!timer_off.loop_playlist, "Play_BDr_TimerOff01 MUST be a one-shot, not an infinite loop!");

        // First 200ms: TimerOff01 plays audibly while TimerOffAlert01 fades out.
        let mut early = vec![0.0f32; (48_000 / 5) * 2];
        mixer.mix_into(&mut early, 2);
        let early_peak = early.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(early_peak > 0.05, "Play_BDr_TimerOff01 should play audibly on expiry (peak={early_peak})");

        // Advance another 1.2s (past 0.91s duration of BD_TimerOff01): ALL timer voices must be gone!
        let mut after = vec![0.0f32; (48_000 * 12 / 10) * 2];
        mixer.mix_into(&mut after, 2);
        assert!(
            mixer.voices.is_empty(),
            "all timer/alert/TimerOff voices must terminate after expiry, still active: {:?}",
            mixer.voices.iter().map(|v| format!("{:#x}", v.event_id)).collect::<Vec<_>>()
        );

        // Next 0.5s must be completely silent!
        let mut silent = vec![0.0f32; 24_000 * 2];
        mixer.mix_into(&mut silent, 2);
        let silent_peak = silent.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert_eq!(silent_peak, 0.0, "mixer must stay completely silent after timer expiry (peak={silent_peak})");
    }

    #[test]
    fn background_mute_silences_smoothly_and_survives_user_settings_updates() {
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let in_flight = Arc::new(Mutex::new(HashMap::new()));
        let beat = Arc::new(MusicBeatShared::default());
        let user = AudioSettings::default();
        let mut mixer = MixerState::new(48_000.0, user, snap, in_flight, beat);

        mixer.add_voice(Voice {
            handle: 1,
            event_id: 0x0045_0001,
            target_uuid: (3, 1),
            category: SoundCategory::Music,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment {
                wav_uuid: (3, 1),
                audio: test_tone(48_000, 48_000, 16_000),
                gain_linear: 1.0,
                looping: true,
            }],
            segment_idx: 0,
            loop_start_idx: 0,
            loop_playlist: true,
            is_ambiance_bed: false,
            semaphore: None,
            pitch_ratio: 1.0,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 300.0,
            paused: false,
        });

        // Unmuted baseline produces strong output.
        let mut buf = vec![0.0f32; 256 * 2];
        mixer.mix_into(&mut buf, 2);
        let peak_on = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak_on > 0.25, "expected audible baseline (peak={peak_on})");

        // Mute in background -> ramps cleanly to exact silence within ~20 ms without touching `user.muted`.
        mixer.apply_op(MixerOp::SetBackgroundMuted(true));
        let mut ramp = vec![0.0f32; 1024 * 2];
        mixer.mix_into(&mut ramp, 2);
        buf.fill(0.0);
        mixer.mix_into(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0), "background mute must silence audio completely");
        assert!(!mixer.user.muted, "background mute must NOT alter saved AudioSettings::muted");

        // Updating user settings while background-muted must keep audio silenced.
        let louder = AudioSettings { master: 1.0, music: 1.0, sfx: 1.0, voice: 1.0, muted: false, ..AudioSettings::default() };
        mixer.apply_op(MixerOp::SetUserSettings(louder));
        buf.fill(0.0);
        mixer.mix_into(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0), "SetUserSettings must respect active bg_muted");

        // Unmuting on refocus smoothly restores audio.
        mixer.apply_op(MixerOp::SetBackgroundMuted(false));
        mixer.mix_into(&mut ramp, 2);
        buf.fill(0.0);
        mixer.mix_into(&mut buf, 2);
        let peak_restored = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak_restored > 0.25, "refocus unmute must restore audio cleanly (peak={peak_restored})");
    }

    #[test]
    fn load_sound_bank_cached_matches_direct_load() {
        let Some(data_dir) = r3_data::install::guess() else { return };
        let direct = SoundBank::load_for_level(&data_dir, "wood_10").expect("direct load wood_10");
        let cached_first = load_sound_bank_cached(&data_dir, "wood_10").expect("cached load 1 wood_10");
        let cached_second = load_sound_bank_cached(&data_dir, "wood_10").expect("cached load 2 wood_10");
        assert_eq!(cached_first.events.len(), direct.events.len());
        assert_eq!(cached_first.waves.len(), direct.waves.len());
        assert_eq!(cached_second.events.len(), direct.events.len());
        assert_eq!(cached_second.waves.len(), direct.waves.len());
    }
}
