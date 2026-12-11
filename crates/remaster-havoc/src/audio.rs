//! Native audio playback for Rayman 3's DARE sound banks and archives.
//!
//! Runs a stereo software mixer on `cpal`'s default output device with:
//! - linear-interpolation resampling to the device sample rate,
//! - 3D positional panning and distance rolloff for SFX and voices,
//! - smooth crossfades for music and ambiance themes (including multi-part
//!   `CProgramResData` playlists),
//! - background decoding of `Data.hst` ADPCM streams so the render loop never
//!   stutters, and
//! - graceful silent fallback when no audio device is available (e.g. headless
//!   capture or CI).

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_4;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use glam::Vec3;
use r3_data::sound::{ArchiveKind, AudioArchives, DecodedAudio, EventAction, LANG_EN, ResolvedSound, SoundBank, Uuid, WaveKey};
use r3_sim::sound::DEFAULT_ROLLOFF;
use r3_sim::{ActorId, SoundCategory, SoundCommand, World};

use crate::settings::AudioSettings;

const MAX_VOICES: usize = 48;

#[derive(Clone)]
struct PlaylistSegment {
    audio: Arc<DecodedAudio>,
    gain_linear: f32,
    looping: bool,
}

struct Voice {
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

struct MixerState {
    sample_rate: f32,
    voices: Vec<Voice>,
    listener_pos: Vec3,
    listener_right: Vec3,
    /// Per-category script volumes (`0.0..=1.0`): `[Sound, Voice, Music, Ambiance, Menu]`.
    script_volumes: [f32; 5],
    /// Per-category script pause flags.
    paused: [bool; 5],
    stereo: bool,
    prev_music_fade_out: f32,
    user: AudioSettings,
    /// Temporary mute while fast-forwarding a cutscene.
    fast_forward_muted: bool,
    /// Live status flags read by the main thread to update `World`.
    voice_playing: Arc<AtomicBool>,
    music_playing: Arc<AtomicBool>,
}

impl MixerState {
    fn new(sample_rate: f32, user: AudioSettings, voice_playing: Arc<AtomicBool>, music_playing: Arc<AtomicBool>) -> Self {
        Self {
            sample_rate,
            voices: Vec::with_capacity(MAX_VOICES),
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            script_volumes: [1.0; 5],
            paused: [false; 5],
            stereo: true,
            prev_music_fade_out: 1.0,
            user,
            fast_forward_muted: false,
            voice_playing,
            music_playing,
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
        let user_cat = match cat {
            SoundCategory::Music | SoundCategory::Jingle => self.user.music,
            SoundCategory::Ambiance => self.user.music * 0.85,
            SoundCategory::Voice => self.user.voice,
            SoundCategory::Sound | SoundCategory::Menu => self.user.sfx,
        };
        (self.user.master * user_cat * self.script_volumes[Self::cat_index(cat)]).clamp(0.0, 2.0)
    }

    fn add_voice(&mut self, voice: Voice) {
        // Music and ambiance crossfade out previous tracks of the same bus.
        if matches!(voice.category, SoundCategory::Music | SoundCategory::Ambiance) {
            let fade = self.prev_music_fade_out.clamp(0.15, 3.0);
            for existing in &mut self.voices {
                if existing.category == voice.category && !existing.is_fading_out() {
                    existing.start_fade_out(fade);
                }
            }
        }
        // Voice dialogue replaces any previous voice line cleanly.
        if voice.category == SoundCategory::Voice {
            for existing in &mut self.voices {
                if existing.category == SoundCategory::Voice && !existing.is_fading_out() {
                    existing.start_fade_out(0.05);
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
        self.refresh_status_flags();
    }

    fn refresh_status_flags(&self) {
        let vp = self.voices.iter().any(|v| v.category == SoundCategory::Voice && !v.is_fading_out());
        let mp = self.voices.iter().any(|v| v.category == SoundCategory::Music && !v.is_fading_out());
        self.voice_playing.store(vp, Ordering::Relaxed);
        self.music_playing.store(mp, Ordering::Relaxed);
    }

    fn mix_into(&mut self, out: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let frames = out.len() / channels;
        let dt = 1.0 / self.sample_rate;
        let jingle_active = self.voices.iter().any(|v| v.category == SoundCategory::Jingle && !v.is_fading_out());

        for f in 0..frames {
            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;

            let mut i = 0;
            while i < self.voices.len() {
                let cat_idx = Self::cat_index(self.voices[i].category);
                if self.paused[cat_idx] {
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
                    if seg.looping && v.playlist.len() == 1 {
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
                } else if seg.looping && v.playlist.len() == 1 {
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
                    if seg.looping && v.playlist.len() == 1 {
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

        self.refresh_status_flags();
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
    category: SoundCategory,
    resolved: ResolvedSound,
    actor: Option<ActorId>,
    position: Option<Vec3>,
    rolloff: (f32, f32),
}

/// Level-scoped native audio engine driven by `r3_sim::SoundCommand`s.
pub struct AudioEngine {
    bank: SoundBank,
    archives: Arc<AudioArchives>,
    cache: Arc<Mutex<HashMap<WaveKey, Arc<DecodedAudio>>>>,
    mixer: Arc<Mutex<MixerState>>,
    voice_playing: Arc<AtomicBool>,
    pending_voice_decodes: Arc<AtomicUsize>,
    music_playing: Arc<AtomicBool>,
    decode_tx: Option<Sender<DecodeRequest>>,
    /// Keeps the `cpal` stream alive until `AudioEngine` is dropped.
    _stream: Option<cpal::Stream>,
    rng: u64,
    data_dir: std::path::PathBuf,
}

impl AudioEngine {
    /// Open audio playback for a level. Always succeeds (degrades to a silent
    /// no-op stream if no output device is available or `RH_NO_AUDIO=1`).
    pub fn start(data_dir: &Path, bank: SoundBank, archives: AudioArchives, user: AudioSettings) -> Self {
        let voice_playing = Arc::new(AtomicBool::new(false));
        let pending_voice_decodes = Arc::new(AtomicUsize::new(0));
        let music_playing = Arc::new(AtomicBool::new(false));

        let (stream, sample_rate) = if std::env::var_os("RH_NO_AUDIO").is_some() {
            log::info!("audio: disabled via RH_NO_AUDIO");
            (None, 44100.0f32)
        } else {
            open_output_stream(user, voice_playing.clone(), music_playing.clone())
        };

        let mixer = match stream {
            Some((_, ref m)) => m.clone(),
            None => Arc::new(Mutex::new(MixerState::new(
                sample_rate,
                user,
                voice_playing.clone(),
                music_playing.clone(),
            ))),
        };
        let stream_handle = stream.map(|(s, _)| s);

        let archives = Arc::new(archives);
        let cache = Arc::new(Mutex::new(HashMap::<WaveKey, Arc<DecodedAudio>>::new()));

        // Background worker for decoding longer ADPCM streams without blocking
        // the frame loop.
        let (tx, rx) = mpsc::channel::<DecodeRequest>();
        {
            let archives = archives.clone();
            let cache = cache.clone();
            let mixer = mixer.clone();
            let pending_voice = pending_voice_decodes.clone();
            std::thread::Builder::new()
                .name("r3-audio-decode".into())
                .spawn(move || {
                    while let Ok(req) = rx.recv() {
                        let is_voice = req.category == SoundCategory::Voice;
                        if let Some(voice) = build_voice(&archives, &cache, req) {
                            if let Ok(mut m) = mixer.lock() {
                                m.add_voice(voice);
                            }
                        }
                        if is_voice {
                            pending_voice.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                })
                .ok();
        }

        log::info!(
            "audio: {} bank(s) ({:?}), {} events, {} waves, output {}",
            bank.loaded_files.len(),
            bank.loaded_files,
            bank.events.len(),
            bank.waves.len(),
            if stream_handle.is_some() { format!("active @ {} Hz", sample_rate as u32) } else { "silent fallback".into() }
        );

        Self {
            bank,
            archives,
            cache,
            mixer,
            voice_playing,
            pending_voice_decodes,
            music_playing,
            decode_tx: Some(tx),
            _stream: stream_handle,
            rng: 0x517c_c1b7_2722_0a95,
            data_dir: data_dir.to_path_buf(),
        }
    }

    pub fn set_user_settings(&mut self, user: AudioSettings) {
        if let Ok(mut m) = self.mixer.lock() {
            m.user = user;
        }
    }

    /// Update listener transform, moving 3D actor emitters, process queued
    /// script/animation sound commands, and feed playback status back into `world`.
    /// When `fast_forward` is true (cutscene skip), audio output is muted,
    /// transient voices/SFX are dropped, and `world` sees voices as finished so
    /// voice-gated cutscenes advance immediately without stalling.
    pub fn update(&mut self, world: &mut World, listener_pos: Vec3, listener_right: Vec3, fast_forward: bool) {
        let commands = world.take_sound_commands();

        if let Ok(mut m) = self.mixer.lock() {
            m.fast_forward_muted = fast_forward;
            if fast_forward {
                m.voices.retain(|v| matches!(v.category, SoundCategory::Music | SoundCategory::Ambiance));
                m.refresh_status_flags();
            }
            m.listener_pos = listener_pos;
            m.listener_right = listener_right.normalize_or(Vec3::X);
            for v in &mut m.voices {
                if v.position.is_some() {
                    if let Some(a) = v.actor {
                        if let Some(actor) = world.actors.get(a) {
                            v.position = Some(actor.position());
                        }
                    }
                }
            }
        }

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
            world.set_sound_playback_status(false, false);
        } else if self._stream.is_some() {
            // Only drive World's voice/music flags when we actually have a live
            // audio stream (otherwise keep World's headless fallback timer so
            // headless runs advance through voice-gated cutscenes!).
            let vp = self.voice_playing.load(Ordering::Relaxed) || self.pending_voice_decodes.load(Ordering::Relaxed) > 0;
            let mp = self.music_playing.load(Ordering::Relaxed);
            world.set_sound_playback_status(vp, mp);
        }
    }

    fn handle_command(&mut self, cmd: SoundCommand, listener_pos: Vec3) {
        match cmd {
            SoundCommand::Play { category, event_id, actor, position, rolloff, .. } => {
                // Check if this event is a Stop_* event in the DARE bank.
                if let Some(ev) = self.bank.event(event_id) {
                    if ev.action == EventAction::Stop {
                        let target = ev.target;
                        if let Ok(mut m) = self.mixer.lock() {
                            for v in &mut m.voices {
                                if v.target_uuid == target && (actor.is_none() || v.actor == actor || v.actor.is_none()) {
                                    v.start_fade_out(0.06);
                                }
                            }
                        }
                        return;
                    }
                }

                // Avoid restarting music or ambiance if the exact same event is
                // already actively playing.
                if matches!(category, SoundCategory::Music | SoundCategory::Ambiance) {
                    if let Ok(m) = self.mixer.lock() {
                        if m.voices.iter().any(|v| v.category == category && v.event_id == event_id && !v.is_fading_out()) {
                            return;
                        }
                    }
                }

                // Skip faraway 3D one-shot SFX before even decoding.
                let rolloff = rolloff.unwrap_or(DEFAULT_ROLLOFF);
                if category == SoundCategory::Sound {
                    if let Some(pos) = position {
                        if pos.distance(listener_pos) > rolloff.1 * 1.15 {
                            return;
                        }
                    }
                }

                self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let Some(resolved) = self.bank.resolve(event_id, LANG_EN, self.rng) else {
                    return;
                };

                let req = DecodeRequest {
                    category,
                    resolved,
                    actor,
                    position: matches!(category, SoundCategory::Sound).then_some(position).flatten(),
                    rolloff,
                };

                // Decode small cached/PCM SFX inline for zero latency; offload
                // Data.hst ADPCM music/voices to the decode worker thread.
                let is_small_pcm = req.resolved.segments.len() == 1
                    && req.resolved.segments[0].wave.archive == ArchiveKind::Hos
                    && req.resolved.segments[0].wave.data_size <= 131_072;

                if is_small_pcm {
                    if let Some(voice) = build_voice(&self.archives, &self.cache, req) {
                        if let Ok(mut m) = self.mixer.lock() {
                            m.add_voice(voice);
                        }
                    }
                } else if let Some(tx) = &self.decode_tx {
                    let is_voice = req.category == SoundCategory::Voice;
                    if is_voice {
                        self.pending_voice_decodes.fetch_add(1, Ordering::Relaxed);
                    }
                    if tx.send(req).is_err() && is_voice {
                        self.pending_voice_decodes.fetch_sub(1, Ordering::Relaxed);
                    }
                }
            }
            SoundCommand::StopCategory(cat) => {
                if let Ok(mut m) = self.mixer.lock() {
                    let fade = if matches!(cat, SoundCategory::Music | SoundCategory::Ambiance) {
                        m.prev_music_fade_out.clamp(0.1, 2.0)
                    } else {
                        0.05
                    };
                    for v in &mut m.voices {
                        if v.category == cat {
                            v.start_fade_out(fade);
                        }
                    }
                    m.refresh_status_flags();
                }
            }
            SoundCommand::StopActor(actor) => {
                if let Ok(mut m) = self.mixer.lock() {
                    for v in &mut m.voices {
                        if v.actor == Some(actor) && (v.loop_playlist || v.playlist.iter().any(|s| s.looping)) {
                            v.start_fade_out(0.06);
                        }
                    }
                    m.refresh_status_flags();
                }
            }
            SoundCommand::StopAll => {
                if let Ok(mut m) = self.mixer.lock() {
                    for v in &mut m.voices {
                        v.start_fade_out(0.05);
                    }
                    m.refresh_status_flags();
                }
            }
            SoundCommand::SetVolume { category, volume, .. } => {
                if let Ok(mut m) = self.mixer.lock() {
                    m.script_volumes[MixerState::cat_index(category)] = volume.clamp(0.0, 1.0);
                }
            }
            SoundCommand::SetPaused { category, paused } => {
                if let Ok(mut m) = self.mixer.lock() {
                    match category {
                        Some(c) => m.paused[MixerState::cat_index(c)] = paused,
                        None => m.paused = [paused; 5],
                    }
                }
            }
            SoundCommand::SetPrevMusicFadeOut(secs) => {
                if let Ok(mut m) = self.mixer.lock() {
                    m.prev_music_fade_out = secs.clamp(0.05, 5.0);
                }
            }
            SoundCommand::SetStereo(stereo) => {
                if let Ok(mut m) = self.mixer.lock() {
                    m.stereo = stereo;
                }
            }
            SoundCommand::LoadBank(name) => {
                if let Ok(extra) = SoundBank::load_for_level(&self.data_dir, &name) {
                    self.bank.events.extend(extra.events);
                    self.bank.wavs.extend(extra.wavs);
                    self.bank.waves.extend(extra.waves);
                    self.bank.randoms.extend(extra.randoms);
                    self.bank.switches.extend(extra.switches);
                    self.bank.programs.extend(extra.programs);
                }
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
        playlist.push(PlaylistSegment {
            audio,
            gain_linear: seg.gain_linear,
            looping: seg.looping,
        });
    }
    if playlist.is_empty() {
        return None;
    }

    let is_jingle = req.category == SoundCategory::Jingle || req.resolved.event_name.starts_with("Play_MJ");
    let loop_playlist = !is_jingle
        && (matches!(req.category, SoundCategory::Music | SoundCategory::Ambiance)
            || playlist.iter().any(|s| s.looping));
    let fade_in = matches!(req.category, SoundCategory::Music | SoundCategory::Ambiance);

    Some(Voice {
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
        fade_gain: if fade_in { 0.0 } else { 1.0 },
        fade_target: 1.0,
        fade_rate: if fade_in { 4.0 } else { 100.0 },
    })
}

fn open_output_stream(
    user: AudioSettings,
    voice_playing: Arc<AtomicBool>,
    music_playing: Arc<AtomicBool>,
) -> (Option<(cpal::Stream, Arc<Mutex<MixerState>>)>, f32) {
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
    let mixer = Arc::new(Mutex::new(MixerState::new(sample_rate, user, voice_playing, music_playing)));
    let err_fn = |err| log::warn!("audio stream error: {err}");

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let m = mixer.clone();
            device.build_output_stream(
                config.into(),
                move |data: &mut [f32], _| {
                    if let Ok(mut guard) = m.try_lock() {
                        guard.mix_into(data, channels);
                    } else {
                        data.fill(0.0);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let m = mixer.clone();
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [i16], _| {
                    scratch.resize(data.len(), 0.0f32);
                    if let Ok(mut guard) = m.try_lock() {
                        guard.mix_into(&mut scratch, channels);
                    } else {
                        scratch.fill(0.0);
                    }
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let m = mixer.clone();
            let mut scratch = Vec::new();
            device.build_output_stream(
                config.into(),
                move |data: &mut [u16], _| {
                    scratch.resize(data.len(), 0.0f32);
                    if let Ok(mut guard) = m.try_lock() {
                        guard.mix_into(&mut scratch, channels);
                    } else {
                        scratch.fill(0.0);
                    }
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
            (Some((s, mixer)), sample_rate)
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
        let vp = Arc::new(AtomicBool::new(false));
        let mp = Arc::new(AtomicBool::new(false));
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), vp, mp);
        mixer.listener_pos = Vec3::ZERO;
        mixer.listener_right = Vec3::X;

        // Place a mono sound to the right of the listener within near radius.
        mixer.add_voice(Voice {
            event_id: 1,
            target_uuid: (3, 1),
            category: SoundCategory::Sound,
            actor: None,
            position: Some(Vec3::new(3.0, 0.0, 0.0)),
            rolloff: (6.0, 50.0),
            playlist: vec![PlaylistSegment { audio: test_tone(48000, 256, 16384), gain_linear: 1.0, looping: false }],
            segment_idx: 0,
            loop_playlist: false,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 100.0,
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
        let vp = Arc::new(AtomicBool::new(false));
        let mp = Arc::new(AtomicBool::new(false));
        let mut mixer = MixerState::new(48000.0, AudioSettings::default(), vp.clone(), mp.clone());
        mixer.prev_music_fade_out = 0.2;

        let make_music = |id: u32| Voice {
            event_id: id,
            target_uuid: (3, id),
            category: SoundCategory::Music,
            actor: None,
            position: None,
            rolloff: DEFAULT_ROLLOFF,
            playlist: vec![PlaylistSegment { audio: test_tone(48000, 48000, 12000), gain_linear: 1.0, looping: true }],
            segment_idx: 0,
            loop_playlist: true,
            cursor: 0.0,
            fade_gain: 1.0,
            fade_target: 1.0,
            fade_rate: 4.0,
        };

        mixer.add_voice(make_music(10));
        assert!(mp.load(Ordering::Relaxed));
        mixer.add_voice(make_music(20));
        assert_eq!(mixer.voices.len(), 2);
        assert!(mixer.voices[0].is_fading_out(), "previous music should fade out");
        assert!(!mixer.voices[1].is_fading_out());

        // Advance 0.3 seconds -> old music finishes fading and is removed.
        let mut buf = vec![0.0f32; (48000 * 3 / 10) * 2];
        mixer.mix_into(&mut buf, 2);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].event_id, 20);
        assert!(mp.load(Ordering::Relaxed));
    }
}
