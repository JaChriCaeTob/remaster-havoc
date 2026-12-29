//! Readers for Rayman 3 (PC)'s Ubisoft DARE sound banks (`.HXC`) and audio
//! archives (`Data.hos` 16-bit PCM, `Data.hst` 4-bit Ubisoft ADPCM v8).
//!
//! Layout under `<data_dir>/World/Sound/`:
//! - `FIXE.HXC` + `<LEVEL>.HXC` (and `trans/<LEVEL>.HXC` for transition banks):
//!   binary resource containers holding `CEventResData`, `CPCWavResData`,
//!   `CPCWaveFileIdObj`, `CRandomResData`, `CSwitchResData`, and
//!   `CProgramResData`.
//! - `Data.hos`: concatenated RIFF WAVE payloads in 16-bit little-endian PCM
//!   (`format_tag == 1`), used mainly for short SFX.
//! - `Data.hst`: concatenated RIFF WAVE payloads in 4-bit Ubisoft ADPCM v8
//!   (`format_tag == 2`), used for music, ambiance, and voices.
//!
//! Script `SoundEventRef` / `DsgType::SoundEvent` values (`u32`) match
//! `CEventResData`'s `uuid_id` directly.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::{Error, Reader, Result};

/// A DARE resource identifier `(type_id, instance_id)`.
pub type Uuid = (u32, u32);

/// An 8-byte key identifying a `CPCWaveFileIdObj` across `.HXC` banks.
pub type WaveKey = [u8; 8];

/// A 4-byte language tag as stored in `.HXC` localization tables.
pub type LangTag = [u8; 4];

pub const LANG_EN: LangTag = *b"  ne";
pub const LANG_FR: LangTag = *b"  rf";
pub const LANG_DE: LangTag = *b"  ed";
pub const LANG_ES: LangTag = *b"  se";
pub const LANG_IT: LangTag = *b"  ti";

/// Which archive file holds a wave's sample data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchiveKind {
    /// `World/Sound/Data.hos` (usually 16-bit PCM).
    Hos,
    /// `World/Sound/Data.hst` (usually 4-bit Ubisoft ADPCM v8).
    Hst,
}

/// Audio sample encoding inside `Data.hos` / `Data.hst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaveCodec {
    Pcm16,
    UbiAdpcm,
}

/// Metadata for a single wave payload (`CPCWaveFileIdObj`).
#[derive(Debug, Clone)]
pub struct WaveInfo {
    pub key: WaveKey,
    pub gain_db: f32,
    pub archive: ArchiveKind,
    pub codec: WaveCodec,
    pub channels: u16,
    pub sample_rate: u32,
    /// Byte offset of the payload inside `Data.hos` or `Data.hst` (from the
    /// embedded `datx` chunk).
    pub data_offset: u32,
    /// Byte length of the payload (from `datx`).
    pub data_size: u32,
    /// Total decoded samples across all channels, when `ump3` is present.
    pub total_samples: Option<u32>,
}

impl WaveInfo {
    /// Approximate playback duration in seconds.
    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 || self.channels == 0 {
            return 0.0;
        }
        let frames = match self.codec {
            WaveCodec::Pcm16 => (self.data_size / (2 * self.channels as u32)) as f32,
            WaveCodec::UbiAdpcm => {
                if let Some(total) = self.total_samples {
                    (total / self.channels as u32) as f32
                } else {
                    // ~2 samples per byte across all channels
                    (self.data_size.saturating_sub(48) * 2 / self.channels as u32) as f32
                }
            }
        };
        frames / self.sample_rate as f32
    }
}

/// A logical wave resource (`CPCWavResData`), optionally localized by language.
#[derive(Debug, Clone)]
pub struct WavRes {
    pub uuid: Uuid,
    pub name: String,
    pub gain_db: f32,
    pub flags: u8,
    pub looping: bool,
    pub localized: bool,
    pub default_wave: WaveKey,
    pub localized_waves: Vec<(LangTag, WaveKey)>,
}

impl WavRes {
    /// Pick the wave key for `lang`, falling back to English and then `default_wave`.
    pub fn wave_key_for(&self, lang: LangTag) -> WaveKey {
        if self.localized && !self.localized_waves.is_empty() {
            if let Some((_, k)) = self.localized_waves.iter().find(|(t, _)| *t == lang) {
                return *k;
            }
            if lang != LANG_EN {
                if let Some((_, k)) = self.localized_waves.iter().find(|(t, _)| *t == LANG_EN) {
                    return *k;
                }
            }
            return self.localized_waves[0].1;
        }
        self.default_wave
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventAction {
    Play,
    Stop,
    Other(u32),
}

/// A DARE sound event (`CEventResData`), referenced by scripts via `uuid.1`.
#[derive(Debug, Clone)]
pub struct SoundEvent {
    pub uuid: Uuid,
    pub name: String,
    pub action: EventAction,
    pub target: Uuid,
    pub params: [f32; 4],
}

impl SoundEvent {
    /// Built-in DARE global semaphore ID (`CEventResData.params[1]`, verified
    /// against `Rayman3.exe` `0x40bb6f..0x40bc31`). When `Some(id)`, DARE limits
    /// concurrent playback across all events sharing `id` to 1 voice (e.g.
    /// `7` = vocalization/dialogue exclusivity across 732 events, `2/3/4` =
    /// countdown timers, `5` = Murfy's wings, `8/11/12` = Helico/Chain).
    pub fn semaphore_id(&self) -> Option<u32> {
        let v = self.params[1];
        (v.is_finite() && v > 0.0).then_some(v.round() as u32)
    }

    /// DARE per-trigger pitch randomization range (`CEventResData.params[0]`,
    /// e.g. `0.05..=0.20` on footsteps, impacts, and creature foley).
    pub fn pitch_jitter(&self) -> f32 {
        let v = self.params[0];
        if v.is_finite() && v > 0.0 {
            v.clamp(0.0, 0.35)
        } else {
            0.0
        }
    }
}

/// Weighted random selector (`CRandomResData`).
///
/// `gain_db` is Ubisoft DARE's container-level gain adjustment in dB
/// (`Rayman3.exe` `0x41d940..0x41da29`; 83 records carry `-3.03 dB`).
/// `empty_weight` is Ubisoft DARE's "play nothing / silence" weight (e.g.
/// `0.85` on `Play_VOr_PWoHelp01` cage cries and `0.60` on `Play_PVr_Turtle01`,
/// so those lines only trigger 15% and 40% of the time respectively).
#[derive(Debug, Clone)]
pub struct RandomRes {
    pub uuid: Uuid,
    pub gain_db: f32,
    pub empty_weight: f32,
    pub entries: Vec<(f32, Uuid)>,
}

/// Keyed switch selector (`CSwitchResData`).
#[derive(Debug, Clone)]
pub struct SwitchRes {
    pub uuid: Uuid,
    pub entries: Vec<(u32, Uuid)>,
}

/// A DARE theme/music program (`CProgramResData`). Its directory dependencies
/// list the theme's audio segments (`CPCWavResData` / `CRandomResData`).
#[derive(Debug, Clone)]
pub struct ProgramRes {
    pub uuid: Uuid,
    pub deps: Vec<Uuid>,
}

/// One resolved playable audio segment.
#[derive(Debug, Clone)]
pub struct ResolvedSegment {
    pub wav_uuid: Uuid,
    pub wav_name: String,
    pub wave: WaveInfo,
    pub gain_linear: f32,
    pub looping: bool,
}

/// Outcome of resolving a `Play_*` sound event ID to concrete audio segment(s).
#[derive(Debug, Clone)]
pub struct ResolvedSound {
    pub event_id: u32,
    pub event_name: String,
    pub target_uuid: Uuid,
    pub is_program: bool,
    /// True when a `CProgramResData` ends in DARE's `Silence_Stereo` sentinel
    /// (cutscene cues like `Play_MVt_Wd50_Cine01`, `Play_MVt_RXKn_01Cine`,
    /// `Play_MVt_Con_01ExploInBC`) and must play once rather than loop forever.
    pub one_shot: bool,
    /// First segment index to jump back to when looping a multi-segment music
    /// playlist, skipping past leading `*_In` intro segments after the first pass.
    pub loop_start_idx: usize,
    pub segments: Vec<ResolvedSegment>,
}

/// Merged DARE sound bank (`FIXE.HXC` + level `.HXC` files).
#[derive(Debug, Default, Clone)]
pub struct SoundBank {
    pub events: HashMap<u32, SoundEvent>,
    pub wavs: HashMap<Uuid, WavRes>,
    pub waves: HashMap<WaveKey, WaveInfo>,
    pub randoms: HashMap<Uuid, RandomRes>,
    pub switches: HashMap<Uuid, SwitchRes>,
    pub programs: HashMap<Uuid, ProgramRes>,
    /// Loaded `.HXC` filenames for diagnostics.
    pub loaded_files: Vec<String>,
}

impl SoundBank {
    /// Load `FIXE.HXC` and `<level_name>.HXC` (plus `trans/<level_name>.HXC`
    /// when a transition bank exists, e.g. `SWAMP_60` and `SWAMP_83`) from
    /// `<data_dir>/World/Sound/` (case-insensitive).
    pub fn load_for_level(data_dir: &Path, level_name: &str) -> Result<Self> {
        let mut bank = Self::default();
        let sound_dir = find_sound_dir(data_dir)
            .ok_or_else(|| Error::Format(format!("World/Sound directory not found under {}", data_dir.display())))?;

        if let Some(fixe) = find_hxc(&sound_dir, "FIXE") {
            bank.merge_hxc_file(&fixe)?;
        }
        if !level_name.eq_ignore_ascii_case("fix") && !level_name.eq_ignore_ascii_case("fixe") {
            for path in find_all_hxc(&sound_dir, level_name) {
                bank.merge_hxc_file(&path)?;
            }
        }
        Ok(bank)
    }

    /// Merge a single named `.HXC` bank (plus any matching `trans/` companion
    /// bank, without re-parsing `FIXE.HXC`).
    pub fn merge_named_bank(&mut self, data_dir: &Path, bank_name: &str) -> Result<usize> {
        let sound_dir = find_sound_dir(data_dir)
            .ok_or_else(|| Error::Format(format!("World/Sound directory not found under {}", data_dir.display())))?;
        let mut total = 0usize;
        for path in find_all_hxc(&sound_dir, bank_name) {
            let label = hxc_label(&sound_dir, &path);
            if self.loaded_files.iter().any(|f| f.eq_ignore_ascii_case(&label)) {
                continue;
            }
            total += self.merge_hxc_file_labeled(&path, label)?;
        }
        Ok(total)
    }

    /// All `Stop_*` event IDs in this bank.
    pub fn stop_event_ids(&self) -> std::collections::HashSet<u32> {
        self.events
            .iter()
            .filter_map(|(&id, ev)| (ev.action == EventAction::Stop).then_some(id))
            .collect()
    }

    /// True for continuous background ambiance beds (`Play_ALt_*`,
    /// `Play_ALb_*`, `Play_AL_*`, or any `Play_A*` `CProgramResData` theme)
    /// rather than 2D one-shots or overlay loops emitted via
    /// `SND_SendAmbianceRequest` (such as `NIN_m_TrigChrono`'s
    /// `Play_BDr_TimerOn/Off*`, `Play_BDb_Timer*`, `Play_BDb_TimerOffAlert01`,
    /// weather overlays, earthquakes, or arena crowd cheers/boos).
    pub fn is_ambiance_bed(&self, event_id: u32) -> bool {
        let Some(ev) = self.events.get(&event_id) else {
            return false;
        };
        if ev.action != EventAction::Play {
            return false;
        }
        is_ambiance_bed_name(&ev.name)
            || (self.programs.contains_key(&ev.target)
                && ev.name.len() >= 6
                && ev.name.as_bytes()[..5].eq_ignore_ascii_case(b"play_")
                && ev.name.as_bytes()[5].eq_ignore_ascii_case(&b'a'))
    }

    /// All continuous background ambiance bed event IDs in this bank
    /// (`Play_ALt_*`, `Play_ALb_*`, `Play_AL_*`, plus any `Play_A*`
    /// `CProgramResData`). One-shot ambient SFX (`Play_AEr_*`, `Play_AOr_*`,
    /// etc.) and 2D timer/switch SFX (`Play_BDr_*`, `Play_BDb_*`) are excluded
    /// so they never clobber `current_ambiance`.
    pub fn ambiance_event_ids(&self) -> std::collections::HashSet<u32> {
        self.events
            .keys()
            .copied()
            .filter(|&id| self.is_ambiance_bed(id))
            .collect()
    }

    /// All one-shot jingle and short music-stinger event IDs in this bank:
    /// `Play_MJ_*` jingles (riddle solved `TrickB/C`, cage dance, gems, death),
    /// `Play_MVt_Rm_*` suit pickup fanfares, and single-segment non-looping
    /// `Play_M*` stingers/outros under 8s (e.g. `Knaar_10`'s `Play_MKt_Kn_01Yell`
    /// on entering the Gong room). Keeping these off the looping `Music` bus
    /// prevents them from looping infinitely or overwriting `current_music`.
    pub fn jingle_event_ids(&self) -> std::collections::HashSet<u32> {
        let lang = LANG_EN;
        self.events
            .iter()
            .filter_map(|(&id, ev)| {
                if ev.action != EventAction::Play {
                    return None;
                }
                let lower = ev.name.to_ascii_lowercase();
                if lower.starts_with("play_mj_")
                    || lower.starts_with("play_mjt_")
                    || lower.starts_with("play_mgr_")
                    || lower.starts_with("play_mvt_rm_")
                    || lower.ends_with("_01out")
                {
                    return Some(id);
                }
                if lower.starts_with("play_m") {
                    if let Some(res) = self.resolve(id, lang, 1) {
                        let single_non_loop = res.segments.len() == 1 && !res.segments[0].looping;
                        if single_non_loop
                            && !res.one_shot
                            && (res.segments[0].wave.duration_secs() < 8.0
                                || is_outro_segment(&lower))
                        {
                            return Some(id);
                        }
                    }
                }
                None
            })
            .collect()
    }

    /// All `Play_VD_*` / `Play_VDr_*` voice dialogue event IDs in this bank
    /// (Ubisoft DARE's *Voix Dialogue* prefix, distinct from `Play_VO_*` /
    /// `Play_VOr_*` short character effort grunts). Scripts such as `Wood_50`'s
    /// stage-2 announcer (`LAU_mGestionSnipers_Wood50`) fire `Play_VD_*` via
    /// `SND_SendSoundRequest` while gating on `!SND_IsVoicePlaying()`, so
    /// routing these onto the `Voice` bus keeps `SND_IsVoicePlaying()` accurate
    /// and prevents overlapping dialogue lines.
    pub fn dialogue_event_ids(&self) -> std::collections::HashSet<u32> {
        self.events
            .iter()
            .filter_map(|(&id, ev)| {
                let n = ev.name.as_bytes();
                let is_dialogue = ev.action == EventAction::Play
                    && ((n.len() >= 8 && n[..8].eq_ignore_ascii_case(b"play_vd_"))
                        || (n.len() >= 9 && n[..9].eq_ignore_ascii_case(b"play_vdr_")));
                is_dialogue.then_some(id)
            })
            .collect()
    }

    /// Parse and merge an `.HXC` file into this bank. Returns the number of
    /// directory records parsed.
    pub fn merge_hxc_file(&mut self, path: &Path) -> Result<usize> {
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|fname| {
                if path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .is_some_and(|d| d.eq_ignore_ascii_case("trans"))
                {
                    format!("trans/{fname}")
                } else {
                    fname.to_string()
                }
            })
            .unwrap_or_default();
        self.merge_hxc_file_labeled(path, label)
    }

    fn merge_hxc_file_labeled(&mut self, path: &Path, label: String) -> Result<usize> {
        let data = std::fs::read(path)?;
        let n = self.merge_hxc_bytes(&data)?;
        if !label.is_empty() && !self.loaded_files.iter().any(|f| f.eq_ignore_ascii_case(&label)) {
            self.loaded_files.push(label);
        }
        Ok(n)
    }

    /// Parse and merge raw `.HXC` bytes into this bank.
    pub fn merge_hxc_bytes(&mut self, data: &[u8]) -> Result<usize> {
        if data.len() < 12 {
            return Err(Error::Format("HXC file too short".into()));
        }
        let sec1_size = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let dir_start = 4usize
            .checked_add(sec1_size)
            .filter(|&o| o <= data.len())
            .ok_or_else(|| Error::Format(format!("HXC section 1 size {sec1_size} exceeds file length {}", data.len())))?;

        let mut dir = Reader::new(&data[dir_start..]);
        let _version = dir.u32()?;
        let count = dir.u32()? as usize;

        for _ in 0..count {
            let class_len = dir.u32()? as usize;
            let class_bytes = dir.bytes(class_len)?;
            let class_name = std::str::from_utf8(class_bytes)
                .map_err(|_| Error::Format("invalid UTF-8 class name in HXC directory".into()))?;
            let uuid_type = dir.u32()?;
            let uuid_id = dir.u32()?;
            let offset = dir.u32()? as usize;
            let size = dir.u32()? as usize;
            let _flags = dir.u32()?;
            let dep_count = dir.u32()? as usize;
            let mut deps = Vec::with_capacity(dep_count);
            for _ in 0..dep_count {
                let dt = dir.u32()?;
                let di = dir.u32()?;
                deps.push((dt, di));
            }
            let lang_count = dir.u32()? as usize;
            for _ in 0..lang_count {
                let _tag = dir.bytes(4)?;
                let wcount = dir.u32()? as usize;
                let _wkeys = dir.bytes(wcount * 8)?;
            }

            let end = offset
                .checked_add(size)
                .filter(|&e| e <= data.len())
                .ok_or_else(|| Error::Format(format!("HXC record {class_name} range {offset}..+{size} out of bounds")))?;
            let rec = &data[offset..end];

            match class_name {
                "CEventResData" => {
                    let ev = parse_event_res(rec)?;
                    self.events.insert(ev.uuid.1, ev);
                }
                "CPCWavResData" => {
                    let wav = parse_wav_res(rec)?;
                    self.wavs.insert(wav.uuid, wav);
                }
                "CPCWaveFileIdObj" => {
                    if let Some(wave) = parse_wave_file_id(rec)? {
                        self.waves.insert(wave.key, wave);
                    }
                }
                "CRandomResData" => {
                    let rnd = parse_random_res(rec)?;
                    self.randoms.insert(rnd.uuid, rnd);
                }
                "CSwitchResData" => {
                    let sw = parse_switch_res(rec)?;
                    self.switches.insert(sw.uuid, sw);
                }
                "CProgramResData" => {
                    self.programs.insert((uuid_type, uuid_id), ProgramRes { uuid: (uuid_type, uuid_id), deps });
                }
                other => {
                    return Err(Error::Format(format!("unexpected HXC resource class `{other}`")));
                }
            }
        }

        if dir.pos != data.len() - dir_start {
            return Err(Error::Format(format!(
                "HXC trailing bytes: parsed {} of {} directory bytes",
                dir.pos,
                data.len() - dir_start
            )));
        }

        Ok(count)
    }

    pub fn event(&self, event_id: u32) -> Option<&SoundEvent> {
        self.events.get(&event_id)
    }

    /// If `event_id` is a `Stop_*` event, returns the target resource UUID it stops.
    pub fn stop_target(&self, event_id: u32) -> Option<Uuid> {
        let ev = self.events.get(&event_id)?;
        (ev.action == EventAction::Stop).then_some(ev.target)
    }

    /// Resolve a `Play_*` event ID to concrete audio segment(s), picking
    /// localized streams for `lang` and resolving random/switch/program graphs.
    pub fn resolve(&self, event_id: u32, lang: LangTag, rng_seed: u64) -> Option<ResolvedSound> {
        self.resolve_with_switch(event_id, None, lang, rng_seed)
    }

    /// Resolve a `Play_*` event ID while selecting an explicit DARE `CSwitchResData`
    /// surface/material branch `switch_key` (e.g. `13` = soft water, `14` = hard water
    /// on Rayman's `Play_SWs_Rm*`, `Play_SRs_Rm*`, and `Play_SLs_RmLanding` footstep banks).
    pub fn resolve_switch(&self, event_id: u32, switch_key: u32, lang: LangTag, rng_seed: u64) -> Option<ResolvedSound> {
        self.resolve_with_switch(event_id, Some(switch_key), lang, rng_seed)
    }

    /// Returns true if `event_id` is a `Play_*` event whose target graph contains
    /// any looping wave (`CPCWavResData.looping == true`). Used so 3D looping
    /// world emitters (`NIK_mGenSound` waterfalls, rivers, fires, cauldrons, acid)
    /// are never permanently discarded on tick 1 when the player spawns far away.
    pub fn is_looping_event(&self, event_id: u32) -> bool {
        let Some(ev) = self.events.get(&event_id) else {
            return false;
        };
        if ev.action != EventAction::Play {
            return false;
        }
        self.target_has_loop(ev.target, 0)
    }

    fn target_has_loop(&self, target: Uuid, depth: u8) -> bool {
        if depth > 8 {
            return false;
        }
        if let Some(wav) = self.wavs.get(&target) {
            return wav.looping;
        }
        if let Some(rnd) = self.randoms.get(&target) {
            return rnd.entries.iter().any(|&(_, child)| self.target_has_loop(child, depth + 1));
        }
        if let Some(sw) = self.switches.get(&target) {
            return sw.entries.iter().any(|&(_, child)| self.target_has_loop(child, depth + 1));
        }
        if let Some(prog) = self.programs.get(&target) {
            return prog.deps.iter().any(|&dep| self.target_has_loop(dep, depth + 1));
        }
        false
    }

    fn resolve_with_switch(&self, event_id: u32, switch_key: Option<u32>, lang: LangTag, rng_seed: u64) -> Option<ResolvedSound> {
        let ev = self.events.get(&event_id)?;
        if ev.action != EventAction::Play {
            return None;
        }
        let is_program = self.programs.contains_key(&ev.target);
        let mut segments = Vec::new();
        let mut one_shot = false;
        let mut loop_start_idx = 0usize;
        self.collect_target(
            ev.target,
            switch_key,
            lang,
            rng_seed,
            0.0,
            0,
            &mut segments,
            &mut one_shot,
            &mut loop_start_idx,
        );
        if segments.is_empty() {
            return None;
        }
        Some(ResolvedSound {
            event_id,
            event_name: ev.name.clone(),
            target_uuid: ev.target,
            is_program,
            one_shot,
            loop_start_idx,
            segments,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_target(
        &self,
        target: Uuid,
        switch_key: Option<u32>,
        lang: LangTag,
        rng_seed: u64,
        extra_gain_db: f32,
        depth: u8,
        out: &mut Vec<ResolvedSegment>,
        one_shot: &mut bool,
        loop_start_idx: &mut usize,
    ) {
        if depth > 8 {
            return;
        }
        if let Some(wav) = self.wavs.get(&target) {
            let key = wav.wave_key_for(lang);
            let wave = self
                .waves
                .get(&key)
                .or_else(|| self.waves.get(&wav.default_wave))
                .or_else(|| wav.localized_waves.iter().find_map(|(_, k)| self.waves.get(k)));
            if let Some(wave) = wave {
                let gain_db = wav.gain_db + wave.gain_db + extra_gain_db;
                let gain_linear = db_to_linear(gain_db);
                out.push(ResolvedSegment {
                    wav_uuid: wav.uuid,
                    wav_name: wav.name.clone(),
                    wave: wave.clone(),
                    gain_linear,
                    looping: wav.looping,
                });
            }
            return;
        }
        if let Some(rnd) = self.randoms.get(&target) {
            if rnd.entries.is_empty() {
                return;
            }
            let empty = rnd.empty_weight.max(0.0);
            let entries_total: f32 = rnd.entries.iter().map(|(w, _)| w.max(0.0)).sum();
            let total = empty + entries_total;
            let chosen = if total > 0.0 {
                let u = ((rng_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) as f32)
                    / ((1u64 << 31) as f32);
                let pick_val = u * total;
                if pick_val < empty {
                    // DARE silence slot: intentionally play nothing on this trigger.
                    return;
                }
                let mut acc = empty;
                let mut pick = rnd.entries.last().unwrap().1;
                for &(w, child) in &rnd.entries {
                    acc += w.max(0.0);
                    if pick_val <= acc {
                        pick = child;
                        break;
                    }
                }
                pick
            } else {
                rnd.entries[(rng_seed as usize) % rnd.entries.len()].1
            };
            let rnd_gain = if rnd.gain_db.is_finite() { rnd.gain_db } else { 0.0 };
            self.collect_target(
                chosen,
                switch_key,
                lang,
                rng_seed.wrapping_add(1),
                extra_gain_db + rnd_gain,
                depth + 1,
                out,
                one_shot,
                loop_start_idx,
            );
            return;
        }
        if let Some(sw) = self.switches.get(&target) {
            // Honor explicit surface switch key (e.g. 13/14 = Water Soft/Hard); otherwise
            // prefer key 0 (`Generic`, e.g. `SR_RmGeneric1L`) rather than `entries[0]`
            // (which in `FIXE.HXC` is key 33 `Fire` crackle!).
            let chosen = switch_key
                .and_then(|want| sw.entries.iter().find(|&&(k, _)| k == want))
                .or_else(|| sw.entries.iter().find(|&&(k, _)| k == 0))
                .or_else(|| sw.entries.first());
            if let Some(&(_, child)) = chosen {
                self.collect_target(
                    child,
                    switch_key,
                    lang,
                    rng_seed.wrapping_add(1),
                    extra_gain_db,
                    depth + 1,
                    out,
                    one_shot,
                    loop_start_idx,
                );
            }
            return;
        }
        if let Some(prog) = self.programs.get(&target) {
            let start = out.len();
            for (i, &dep) in prog.deps.iter().enumerate() {
                self.collect_target(
                    dep,
                    switch_key,
                    lang,
                    rng_seed.wrapping_add(i as u64 + 1),
                    extra_gain_db,
                    depth + 1,
                    out,
                    one_shot,
                    loop_start_idx,
                );
            }
            // 1. Cutscene cues (`Play_MVt_Wd50_Cine01/02`, `Play_MVt_RXKn_01..04Cine`,
            //    `Play_MVt_Con_01ExploInBC/CD/D`, `Play_MVt_Rm_01PowerGlove`) use DARE's
            //    2.51s `Silence_Stereo` wave as a one-shot end sentinel. Strip it when real
            //    audio segments are present and flag `one_shot` so the cue plays once cleanly
            //    without leading/trailing silence gaps or infinite looping.
            if out[start..].iter().any(|s| is_silence_sentinel(&s.wav_name)) {
                *one_shot = true;
                if out[start..].iter().any(|s| !is_silence_sentinel(&s.wav_name)) {
                    let mut idx = start;
                    while idx < out.len() {
                        if is_silence_sentinel(&out[idx].wav_name) {
                            out.remove(idx);
                        } else {
                            idx += 1;
                        }
                    }
                }
            }
            // 2. DARE music programs list outro segments (`*_Ou`, `*_Outro`, `*_Ou2`) alongside
            //    loop segments in directory order; drop outros from continuous playback
            //    whenever non-outro segments are present so loops don't abruptly end mid-cycle.
            if out.len() > start + 1 {
                let has_non_outro = out[start..].iter().any(|s| !is_outro_segment(&s.wav_name));
                if has_non_outro {
                    let mut idx = start;
                    while idx < out.len() {
                        if is_outro_segment(&out[idx].wav_name) {
                            out.remove(idx);
                        } else {
                            idx += 1;
                        }
                    }
                }
            }
            // 3. Several DARE music programs store their `*_In` intro segment at the end of
            //    the directory dependency list (`Play_MLt_Sea10`, `Play_MSt_SwRz_01Explo`,
            //    `Play_MSt_SwBg_01Explo_In`, `Play_MKt_LepKn_01Statue`, `Play_MCt_Phi_02Meet`,
            //    `Play_MIt_Con_*`). Move intros to the front (stable partition) and record
            //    `loop_start_idx` so the intro plays once and subsequent loop cycles wrap
            //    straight into the main body.
            if out.len() > start + 1 {
                let intro_count = out[start..].iter().filter(|s| is_intro_segment(&s.wav_name)).count();
                if intro_count > 0 && intro_count < out.len() - start {
                    let mut intros = Vec::with_capacity(intro_count);
                    let mut body = Vec::with_capacity(out.len() - start - intro_count);
                    for seg in out.drain(start..) {
                        if is_intro_segment(&seg.wav_name) {
                            intros.push(seg);
                        } else {
                            body.push(seg);
                        }
                    }
                    out.extend(intros);
                    out.extend(body);
                    if start == 0 {
                        *loop_start_idx = intro_count;
                    }
                }
            }
        }
    }
}

/// True for Ubisoft DARE continuous background ambiance bed event names
/// (`Play_AL_*`, `Play_ALt_*`, `Play_ALb_*`).
pub fn is_ambiance_bed_name(name: &str) -> bool {
    let n = name.as_bytes();
    n.len() >= 8
        && n[..5].eq_ignore_ascii_case(b"play_")
        && n[5..7].eq_ignore_ascii_case(b"al")
        && matches!(n[7], b'_' | b't' | b'T' | b'b' | b'B')
}

fn is_silence_sentinel(name: &str) -> bool {
    name.eq_ignore_ascii_case("Silence_Stereo")
}

fn is_intro_segment(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with("_in") || lower.contains("_in_")
}

fn is_outro_segment(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with("_ou")
        || lower.ends_with("_ou2")
        || lower.ends_with("_outro")
        || lower.contains("_ou_")
}

fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() || db <= -96.0 {
        0.0
    } else {
        10.0f32.powf(db.clamp(-96.0, 12.0) / 20.0)
    }
}

fn read_f32(r: &mut Reader) -> Result<f32> {
    Ok(f32::from_le_bytes(r.bytes(4)?.try_into().unwrap()))
}

fn read_u16(r: &mut Reader) -> Result<u16> {
    Ok(u16::from_le_bytes(r.bytes(2)?.try_into().unwrap()))
}

fn read_lstr(r: &mut Reader) -> Result<String> {
    let n = r.u32()? as usize;
    let b = r.bytes(n)?;
    Ok(b.iter().map(|&c| c as char).collect())
}

fn skip_class_header(r: &mut Reader) -> Result<()> {
    let n = r.u32()? as usize;
    let _ = r.bytes(n)?;
    Ok(())
}

fn parse_event_res(rec: &[u8]) -> Result<SoundEvent> {
    let mut r = Reader::new(rec);
    skip_class_header(&mut r)?;
    let uuid = (r.u32()?, r.u32()?);
    let _ver = r.u32()?;
    let name = read_lstr(&mut r)?;
    let action = match r.u32()? {
        0 => EventAction::Play,
        1 => EventAction::Stop,
        other => EventAction::Other(other),
    };
    let target = (r.u32()?, r.u32()?);
    let params = [read_f32(&mut r)?, read_f32(&mut r)?, read_f32(&mut r)?, read_f32(&mut r)?];
    Ok(SoundEvent { uuid, name, action, target, params })
}

fn parse_wav_res(rec: &[u8]) -> Result<WavRes> {
    let mut r = Reader::new(rec);
    skip_class_header(&mut r)?;
    let uuid = (r.u32()?, r.u32()?);
    let _ver = r.u32()?;
    let name = read_lstr(&mut r)?;
    let gain_db = read_f32(&mut r)?;
    let _f1 = read_f32(&mut r)?;
    let _f2 = read_f32(&mut r)?;
    let flags = r.u8()?;
    let looping = (flags & 0x01) != 0;
    let localized = (flags & 0x02) != 0;
    let default_wave: WaveKey = r.bytes(8)?.try_into().unwrap();
    let mut localized_waves = Vec::new();
    if localized && r.pos + 4 <= rec.len() {
        let nlang = r.u32()? as usize;
        localized_waves.reserve(nlang);
        for _ in 0..nlang {
            let tag: LangTag = r.bytes(4)?.try_into().unwrap();
            let wk: WaveKey = r.bytes(8)?.try_into().unwrap();
            localized_waves.push((tag, wk));
        }
    }
    Ok(WavRes { uuid, name, gain_db, flags, looping, localized, default_wave, localized_waves })
}

fn parse_wave_file_id(rec: &[u8]) -> Result<Option<WaveInfo>> {
    let mut r = Reader::new(rec);
    skip_class_header(&mut r)?;
    let key: WaveKey = r.bytes(8)?.try_into().unwrap();
    let _ver = r.u32()?;
    let gain_db = read_f32(&mut r)?;
    let kind = r.u8()?;
    let fname = read_lstr(&mut r)?;
    let archive = match kind {
        1 => ArchiveKind::Hos,
        3 => ArchiveKind::Hst,
        _ => {
            if fname.to_ascii_lowercase().ends_with(".hos") {
                ArchiveKind::Hos
            } else {
                ArchiveKind::Hst
            }
        }
    };

    // Locate the embedded RIFF WAVE header.
    let rest = &rec[r.pos..];
    let Some(riff_off) = rest.windows(4).position(|w| w == b"RIFF") else {
        return Ok(None);
    };
    let riff = &rest[riff_off..];
    if riff.len() < 12 || &riff[8..12] != b"WAVE" {
        return Ok(None);
    }

    let mut codec = None;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut datx = None;
    let mut total_samples = None;

    let mut cr = Reader::new(&riff[12..]);
    while cr.pos + 8 <= riff.len() - 12 {
        let id = cr.bytes(4)?;
        let csz = cr.u32()? as usize;
        let payload = cr.bytes(csz.min(riff.len() - 12 - cr.pos))?;
        if (csz & 1) != 0 && cr.pos < riff.len() - 12 {
            let _ = cr.u8();
        }
        match id {
            b"fmt " if payload.len() >= 16 => {
                let mut fr = Reader::new(payload);
                let fmt_tag = read_u16(&mut fr)?;
                channels = read_u16(&mut fr)?;
                sample_rate = fr.u32()?;
                codec = match fmt_tag {
                    1 => Some(WaveCodec::Pcm16),
                    2 => Some(WaveCodec::UbiAdpcm),
                    _ => None,
                };
            }
            b"datx" if payload.len() >= 8 => {
                let mut dr = Reader::new(payload);
                let data_size = dr.u32()?;
                let data_offset = dr.u32()?;
                datx = Some((data_size, data_offset));
            }
            b"ump3" if payload.len() >= 8 => {
                let mut ur = Reader::new(payload);
                let _tag = ur.u32()?;
                total_samples = Some(ur.u32()?);
            }
            _ => {}
        }
    }

    let (Some(codec), Some((data_size, data_offset))) = (codec, datx) else {
        return Ok(None);
    };

    Ok(Some(WaveInfo {
        key,
        gain_db,
        archive,
        codec,
        channels,
        sample_rate,
        data_offset,
        data_size,
        total_samples,
    }))
}

fn parse_random_res(rec: &[u8]) -> Result<RandomRes> {
    let mut r = Reader::new(rec);
    skip_class_header(&mut r)?;
    let uuid = (r.u32()?, r.u32()?);
    let _ver = r.u32()?;
    let raw_gain_db = read_f32(&mut r)?;
    let gain_db = if raw_gain_db.is_finite() { raw_gain_db } else { 0.0 };
    let empty_weight = read_f32(&mut r)?;
    let count = r.u32()? as usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let weight = read_f32(&mut r)?;
        let target = (r.u32()?, r.u32()?);
        entries.push((weight, target));
    }
    Ok(RandomRes { uuid, gain_db, empty_weight, entries })
}

fn parse_switch_res(rec: &[u8]) -> Result<SwitchRes> {
    let mut r = Reader::new(rec);
    skip_class_header(&mut r)?;
    let uuid = (r.u32()?, r.u32()?);
    let _ver = r.u32()?;
    let _a = r.u32()?;
    let _b = r.u32()?;
    let _c = r.u32()?;
    let count = r.u32()? as usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let key = r.u32()?;
        let target = (r.u32()?, r.u32()?);
        entries.push((key, target));
    }
    Ok(SwitchRes { uuid, entries })
}

/// Decoded interleaved 16-bit signed PCM audio.
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

impl DecodedAudio {
    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 || self.channels == 0 {
            return 0.0;
        }
        (self.samples.len() / self.channels as usize) as f32 / self.sample_rate as f32
    }
}

/// Random-access reader for `World/Sound/Data.hos` and `World/Sound/Data.hst`.
pub struct AudioArchives {
    hos: Option<Mutex<File>>,
    hst: Option<Mutex<File>>,
}

impl AudioArchives {
    pub fn open(data_dir: &Path) -> Result<Self> {
        let sound_dir = find_sound_dir(data_dir)
            .ok_or_else(|| Error::Format(format!("World/Sound directory not found under {}", data_dir.display())))?;
        let hos = find_ci_file(&sound_dir, "Data.hos").map(File::open).transpose()?.map(Mutex::new);
        let hst = find_ci_file(&sound_dir, "Data.hst").map(File::open).transpose()?.map(Mutex::new);
        Ok(Self { hos, hst })
    }

    /// Read raw encoded bytes for `wave` from `Data.hos` or `Data.hst`.
    pub fn read_raw(&self, wave: &WaveInfo) -> Result<Vec<u8>> {
        let file = match wave.archive {
            ArchiveKind::Hos => self.hos.as_ref().ok_or_else(|| Error::Format("Data.hos not found".into()))?,
            ArchiveKind::Hst => self.hst.as_ref().ok_or_else(|| Error::Format("Data.hst not found".into()))?,
        };
        let mut f = file.lock().unwrap_or_else(|e| e.into_inner());
        f.seek(SeekFrom::Start(wave.data_offset as u64))?;
        let mut buf = vec![0u8; wave.data_size as usize];
        f.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Read and decode `wave` into interleaved 16-bit PCM.
    pub fn decode(&self, wave: &WaveInfo) -> Result<DecodedAudio> {
        let raw = self.read_raw(wave)?;
        let samples = match wave.codec {
            WaveCodec::Pcm16 => {
                let mut out = Vec::with_capacity(raw.len() / 2);
                for chunk in raw.chunks_exact(2) {
                    out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
                }
                out
            }
            WaveCodec::UbiAdpcm => decode_ubi_adpcm(&raw, wave.channels)?,
        };
        Ok(DecodedAudio {
            sample_rate: wave.sample_rate,
            channels: wave.channels,
            samples,
        })
    }
}

// ---------------------------------------------------------------------------
// 4-bit Ubisoft ADPCM v8 decoder (`Rayman3.exe` 0x42bf90 + 0x42c4d0)
// ---------------------------------------------------------------------------

const T_QUANT: [i32; 8] = [-100_000_000, 8, 269, 425, 545, 645, 745, 850];
const T_STEP: [i32; 8] = [-1536, 2314, 5243, 8192, 14336, 25354, 45445, 143626];
const T_EXP_P: [i32; 33] = [
    1024, 1031, 1053, 1076, 1099, 1123, 1148, 1172, 1198, 1224, 1251, 1278, 1306, 1334, 1363, 1393,
    1423, 1454, 1485, 1518, 1551, 1584, 1619, 1654, 1690, 1726, 1764, 1802, 1841, 1881, 1922, 1964,
    2007,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdpcmChannelState {
    pub f0: i32,
    pub yl: i32,
    pub pk0: i32,
    pub pk1: i32,
    pub a: [i16; 2],
    pub b: [i16; 4],
    pub sr: [i16; 2],
    pub dq: [i16; 5],
}

impl AdpcmChannelState {
    fn read(buf: &[u8]) -> Result<Self> {
        if buf.len() < 52 {
            return Err(Error::Format("truncated ADPCM sync state".into()));
        }
        let i32_at = |o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        let i16_at = |o: usize| i16::from_le_bytes(buf[o..o + 2].try_into().unwrap());
        Ok(Self {
            f0: i32_at(0),
            yl: i32_at(4),
            pk0: i32_at(8),
            pk1: i32_at(12),
            a: [i16_at(16), i16_at(18)],
            b: [i16_at(24), i16_at(26), i16_at(28), i16_at(30)],
            sr: [i16_at(32), i16_at(34)],
            dq: [i16_at(40), i16_at(42), i16_at(44), i16_at(46), i16_at(48)],
        })
    }

    /// Decode a single 4-bit ADPCM nibble (`0..=15`) matching `Rayman3.exe`
    /// `0x42bf90` bit-for-bit.
    #[inline]
    pub fn decode_nibble(&mut self, code: u8) -> i16 {
        let a0 = self.a[0] as i32;
        let a1 = self.a[1] as i32;
        let se_a = (a0 * self.sr[0] as i32 + a1 * self.sr[1] as i32) >> 10;
        let sez = (self.b[0] as i32 * self.dq[0] as i32
            + self.b[1] as i32 * self.dq[1] as i32
            + self.b[2] as i32 * self.dq[2] as i32
            + self.b[3] as i32 * self.dq[3] as i32)
            >> 10;

        let c = code as i32 - 7;
        let absc = c.unsigned_abs() as usize;
        let qval = T_QUANT[absc] + self.yl;
        let dq_new = if (qval & !0xff) > 0 {
            let shift = ((qval & !0xff) >> 8) as u32 & 31;
            let frac = ((qval & 0xff) >> 3) as usize;
            let exp = if c < 0 { -T_EXP_P[frac] } else { T_EXP_P[frac] };
            exp.wrapping_shl(shift) >> 10
        } else {
            0
        };

        let sr_new = (sez + dq_new + se_a) as i16;
        self.sr = [sr_new, self.sr[0]];
        let dq_new_16 = dq_new as i16;
        self.dq = [dq_new_16, self.dq[0], self.dq[1], self.dq[2], self.dq[3]];

        let pk_new = (sez + dq_new) as i16;

        // Update zero-predictor coefficients b[0..4] (MMX pmullw + paddsw + psraw 8).
        let d0: i16 = if dq_new_16 < 0 { -2048 } else { 2048 };
        for i in 0..4 {
            let sgn: i16 = if self.dq[i + 1] >= 0 { 1 } else { -1 };
            let prod = 255i16.wrapping_mul(self.b[i]);
            self.b[i] = prod.saturating_add(d0.wrapping_mul(sgn)) >> 8;
        }

        // Update log quantizer scale factor yl.
        self.yl = ((self.yl * 246 + T_STEP[absc]) >> 8).clamp(0x10f, 0xa00);

        // Update pole-predictor coefficients a[0..2].
        let (mut na0, mut na1) = if pk_new != 0 {
            let p0 = if pk_new < 0 { -1 } else { 1 };
            let p1 = if self.dq[1].saturating_add(self.pk0.clamp(i16::MIN as i32, i16::MAX as i32) as i16) < 0 {
                -1
            } else {
                1
            };
            let p2 = if self.dq[2].saturating_add(self.pk1.clamp(i16::MIN as i32, i16::MAX as i32) as i16) < 0 {
                -1
            } else {
                1
            };
            let f1 = p0 * p1;
            let f2 = p0 * p2;
            let a0_tmp = ((3072 * f1 + 255 * a0) as u32) >> 8;
            let na0 = a0_tmp as i16;
            let c4a0 = ((a0_tmp << 2) as i16).clamp(-2048, 2048) as i32;
            let diff = (1024 * f2 - c4a0 * f1) as i16 as i32;
            let na1 = ((254 * a1 + 2 * diff) >> 8) as i16;
            (na0, na1)
        } else {
            (((255 * a0) >> 8) as i16, ((254 * a1) >> 8) as i16)
        };

        if na1.abs() > 0x300 {
            na1 = if na1 >= 0 { 0x300 } else { -0x300 };
        }
        let lim = 0x3c0 - na1;
        if na0.abs() > lim {
            na0 = if na0 >= 0 { lim } else { -lim };
        }
        self.a = [na0, na1];
        self.pk1 = self.pk0;
        self.pk0 = sez;

        sr_new
    }
}

/// Decode a complete 4-bit Ubisoft ADPCM v8 payload from `Data.hst`.
pub fn decode_ubi_adpcm(data: &[u8], expected_channels: u16) -> Result<Vec<i16>> {
    if data.len() < 48 {
        return Err(Error::Format(format!("ADPCM payload too short ({} bytes)", data.len())));
    }
    let u32_at = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let version = u32_at(0);
    let total_samples = u32_at(4) as usize;
    let num_blocks = u32_at(8) as usize;
    let last_block_samples = u32_at(12) as usize;
    let block_samples = u32_at(16) as usize;
    let sync_period = u32_at(20).max(1) as usize;
    let bits_per_sample = u32_at(36);
    let channels = u32_at(44) as usize;

    if version != 8 || bits_per_sample != 4 {
        return Err(Error::Format(format!(
            "unsupported Ubi ADPCM header: version={version}, bits={bits_per_sample}"
        )));
    }
    if channels == 0 || channels > 2 {
        return Err(Error::Format(format!("unsupported Ubi ADPCM channel count: {channels}")));
    }
    if expected_channels != 0 && expected_channels as usize != channels {
        return Err(Error::Format(format!(
            "ADPCM channel mismatch: fmt={expected_channels}, stream={channels}"
        )));
    }

    let mut out = Vec::with_capacity(total_samples);
    let mut pos = 48usize;
    let mut states = [AdpcmChannelState {
        f0: 0,
        yl: 0x10f,
        pk0: 0,
        pk1: 0,
        a: [0; 2],
        b: [0; 4],
        sr: [0; 2],
        dq: [0; 5],
    }; 2];

    for block_idx in 0..num_blocks {
        if block_idx % sync_period == 0 {
            let need = channels * 52;
            if pos + need > data.len() {
                break;
            }
            for ch in 0..channels {
                states[ch] = AdpcmChannelState::read(&data[pos + ch * 52..pos + (ch + 1) * 52])?;
            }
            pos += need;
        }

        let ns = if block_idx + 1 == num_blocks && last_block_samples > 0 {
            last_block_samples
        } else {
            block_samples
        };
        let block_bytes = (ns * 4) / 8 + 1;
        if pos >= data.len() {
            break;
        }
        let end = (pos + block_bytes).min(data.len());
        let bdata = &data[pos..end];
        pos = end;

        // Nibble unpacker matching `Rayman3.exe` 0x42c4d0: read 8 bytes as two
        // LE u32s `(w0, w1)` and shift 4-bit nibbles from MSB of `(w0<<32)|w1`.
        let mut bp = 0usize;
        let mut q = 0u64;
        let mut bit = -4i32;

        if channels == 1 {
            for _ in 0..ns {
                if bit < 0 {
                    q = read_u32_pair(bdata, bp);
                    bp += 8;
                    bit = 60;
                }
                let code = ((q >> bit) & 0xf) as u8;
                bit -= 4;
                out.push(states[0].decode_nibble(code));
            }
        } else {
            for s in 0..ns {
                if bit < 0 {
                    q = read_u32_pair(bdata, bp);
                    bp += 8;
                    bit = 60;
                }
                let code = ((q >> bit) & 0xf) as u8;
                bit -= 4;
                out.push(states[s & 1].decode_nibble(code));
            }
        }
    }

    if out.len() > total_samples && total_samples > 0 {
        out.truncate(total_samples);
    }
    Ok(out)
}

#[inline]
fn read_u32_pair(buf: &[u8], off: usize) -> u64 {
    let mut tmp = [0u8; 8];
    let avail = buf.len().saturating_sub(off).min(8);
    if avail > 0 {
        tmp[..avail].copy_from_slice(&buf[off..off + avail]);
    }
    let w0 = u32::from_le_bytes(tmp[0..4].try_into().unwrap()) as u64;
    let w1 = u32::from_le_bytes(tmp[4..8].try_into().unwrap()) as u64;
    (w0 << 32) | w1
}

// ---------------------------------------------------------------------------
// Case-insensitive path lookup helpers
// ---------------------------------------------------------------------------

fn find_ci_entry(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let rd = std::fs::read_dir(dir).ok()?;
    for entry in rd.flatten() {
        if entry.file_name().to_str().is_some_and(|s| s.eq_ignore_ascii_case(name)) {
            return Some(entry.path());
        }
    }
    None
}

fn find_ci_file(dir: &Path, name: &str) -> Option<PathBuf> {
    find_ci_entry(dir, name).filter(|p| p.is_file())
}

fn find_sound_dir(data_dir: &Path) -> Option<PathBuf> {
    let world = find_ci_entry(data_dir, "World")?;
    find_ci_entry(&world, "Sound").filter(|p| p.is_dir())
}

fn find_hxc(sound_dir: &Path, stem: &str) -> Option<PathBuf> {
    find_all_hxc(sound_dir, stem).into_iter().next()
}

fn find_all_hxc(sound_dir: &Path, stem: &str) -> Vec<PathBuf> {
    let target = format!("{stem}.HXC");
    let mut out = Vec::new();
    if let Some(p) = find_ci_file(sound_dir, &target) {
        out.push(p);
    }
    if let Some(trans) = find_ci_entry(sound_dir, "trans").filter(|p| p.is_dir()) {
        if let Some(p) = find_ci_file(&trans, &target) {
            out.push(p);
        }
    }
    out
}

fn hxc_label(sound_dir: &Path, path: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(sound_dir) {
        return rel.to_string_lossy().replace('\\', "/");
    }
    path.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_hxc_banks() {
        let Some(data_dir) = crate::install::guess() else { return };
        let sound_dir = find_sound_dir(&data_dir).expect("World/Sound missing");

        let mut hxc_paths = Vec::new();
        for entry in std::fs::read_dir(&sound_dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hxc")) {
                hxc_paths.push(p);
            }
        }
        if let Some(trans) = find_ci_entry(&sound_dir, "trans").filter(|p| p.is_dir()) {
            for entry in std::fs::read_dir(&trans).unwrap().flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hxc")) {
                    hxc_paths.push(p);
                }
            }
        }
        assert!(hxc_paths.len() >= 60, "expected >=60 HXC files, found {}", hxc_paths.len());

        let mut total_records = 0usize;
        for p in &hxc_paths {
            let mut bank = SoundBank::default();
            let n = bank.merge_hxc_file(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            total_records += n;
        }
        assert!(total_records > 60_000, "expected >60k records across banks, got {total_records}");
    }

    #[test]
    fn resolve_and_decode_wood_10() {
        let Some(data_dir) = crate::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "wood_10").expect("load wood_10 sound bank");
        let archives = AudioArchives::open(&data_dir).expect("open Data.hos / Data.hst");

        // 0x000b0000 = Play_RSb_Helico01 (PCM in Data.hos)
        let helico = bank.resolve(0x000b_0000, LANG_EN, 1).expect("resolve Play_RSb_Helico01");
        assert_eq!(helico.event_name, "Play_RSb_Helico01");
        assert!(!helico.segments.is_empty());
        let pcm = archives.decode(&helico.segments[0].wave).expect("decode Helico PCM");
        assert!(pcm.samples.len() > 1000);
        assert!(pcm.samples.iter().any(|&s| s.abs() > 500), "decoded PCM should be non-silent");

        // 0x000000ec = Play_ALt_ForestD01 (ADPCM in Data.hst)
        let forest = bank.resolve(0x0000_00ec, LANG_EN, 1).expect("resolve Play_ALt_ForestD01");
        assert_eq!(forest.event_name, "Play_ALt_ForestD01");
        let adpcm = archives.decode(&forest.segments[0].wave).expect("decode Forest ADPCM");
        assert!(adpcm.samples.len() > 10_000);
        assert!(adpcm.samples.iter().any(|&s| s.abs() > 500), "decoded ADPCM should be non-silent");

        // Verify ADPCM state matches embedded sync states across mono & stereo streams.
        let mut checked_mono = 0;
        let mut checked_stereo = 0;
        let mut waves: Vec<&WaveInfo> = bank.waves.values().collect();
        waves.sort_by_key(|w| w.key);
        for wave in waves {
            if wave.codec != WaveCodec::UbiAdpcm {
                continue;
            }
            if (wave.channels == 1 && checked_mono >= 5) || (wave.channels == 2 && checked_stereo >= 5) {
                continue;
            }
            let raw = archives.read_raw(wave).expect("read raw ADPCM");
            let num_blocks = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
            let blk_samp = u32::from_le_bytes(raw[16..20].try_into().unwrap()) as usize;
            let sync_p = u32::from_le_bytes(raw[20..24].try_into().unwrap()).max(1) as usize;
            let ch = wave.channels as usize;
            if num_blocks < sync_p + 1 {
                continue;
            }
            let mut pos = 48usize;
            let mut st = [AdpcmChannelState::read(&raw[pos..pos + 52]).unwrap(); 2];
            if ch == 2 {
                st[1] = AdpcmChannelState::read(&raw[pos + 52..pos + 104]).unwrap();
            }
            pos += ch * 52;
            for _ in 0..sync_p {
                let bbytes = (blk_samp * 4) / 8 + 1;
                let bdata = &raw[pos..pos + bbytes];
                pos += bbytes;
                let mut bp = 0;
                let mut q = 0u64;
                let mut bit = -4i32;
                for s in 0..blk_samp {
                    if bit < 0 {
                        q = read_u32_pair(bdata, bp);
                        bp += 8;
                        bit = 60;
                    }
                    let code = ((q >> bit) & 0xf) as u8;
                    bit -= 4;
                    st[s % ch].decode_nibble(code);
                }
            }
            for c in 0..ch {
                let exp = AdpcmChannelState::read(&raw[pos + c * 52..pos + (c + 1) * 52]).unwrap();
                assert_eq!(st[c].yl, exp.yl, "yl mismatch");
                assert_eq!(st[c].dq, exp.dq, "dq mismatch");
                assert_eq!(st[c].b, exp.b, "b mismatch");
                assert!((st[c].a[0] - exp.a[0]).abs() <= 16, "a[0] drift: {} vs {}", st[c].a[0], exp.a[0]);
                assert!((st[c].a[1] - exp.a[1]).abs() <= 16, "a[1] drift: {} vs {}", st[c].a[1], exp.a[1]);
            }
            if ch == 1 {
                checked_mono += 1;
            } else {
                checked_stereo += 1;
            }
            if checked_mono >= 5 && checked_stereo >= 5 {
                break;
            }
        }
        assert!(checked_mono >= 5 && checked_stereo >= 5);
    }

    #[test]
    fn check_anim_sound_events_in_wood_10() {
        let Some(data_dir) = crate::install::guess() else { return };
        let level = crate::level::Level::load(&data_dir, "wood_10").expect("load wood_10");
        let chars = crate::level::character::Characters::read(&level).expect("read chars");
        let bank = SoundBank::load_for_level(&data_dir, "wood_10").expect("load sound bank");
        let mut total_kind0 = 0usize;
        let mut matched_direct = 0usize;
        for ch in &chars.characters {
            for st in ch.states.values() {
                for ev in &st.events {
                    if let Some(code) = ev.sound_event() {
                        total_kind0 += 1;
                        if bank.events.contains_key(&code) {
                            matched_direct += 1;
                        }
                    }
                }
            }
        }
        assert!(total_kind0 > 0);
        assert_eq!(matched_direct, total_kind0);
    }

    #[test]
    fn random_res_honors_empty_weight_silence() {
        let Some(data_dir) = crate::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "moor_00").expect("load moor_00 sound bank");
        // Cage "Help!" (`Play_VOr_PWoHelp01`, 0x0043_0005) has empty_weight = 0.85
        // (15% play probability) and Turtle (`Play_PVr_Turtle01`, 0x004e_0004) has
        // empty_weight = 0.60 (40% play probability).
        for (ev, min_pct, max_pct) in [(0x0043_0005u32, 8, 25), (0x004e_0004u32, 30, 52)] {
            if !bank.events.contains_key(&ev) {
                continue;
            }
            let plays = (0..1000u64)
                .filter(|&i| bank.resolve(ev, *b"ENGL", i.wrapping_mul(0x9e37_79b9_7f4a_7c15)).is_some())
                .count();
            let pct = plays / 10;
            assert!(
                (min_pct..=max_pct).contains(&pct),
                "event {ev:#x} played {pct}% of 1000 rolls (expected {min_pct}..={max_pct}%)"
            );
        }
    }

    #[test]
    fn footstep_switch_selects_real_water_and_generic_branches() {
        let Some(data_dir) = crate::install::guess() else { return };
        let bank = SoundBank::load_for_level(&data_dir, "wood_10").expect("load wood_10 sound bank");
        // Default resolution must hit `Generic` (key 0), NOT `Fire` (key 33)!
        let def_run = bank.resolve(0x000c_0003, *b"ENGL", 1).expect("resolve Play_SRs_RmLeft default");
        assert!(
            def_run.segments[0].wav_name.contains("Generic"),
            "default footstep must resolve to Generic, got {}",
            def_run.segments[0].wav_name
        );
        // Explicit water switch keys 13/14 must resolve to studio-recorded water walk/run/land samples!
        let walk_w = bank.resolve_switch(0x000c_0001, 13, *b"ENGL", 1).expect("resolve Play_SWs_RmLeft water");
        let run_w = bank.resolve_switch(0x000c_0002, 14, *b"ENGL", 1).expect("resolve Play_SRs_RmRight water");
        let land_w = bank.resolve_switch(0x000c_0004, 14, *b"ENGL", 1).expect("resolve Play_SLs_RmLanding water");
        assert!(walk_w.segments[0].wav_name.contains("Water"), "got {}", walk_w.segments[0].wav_name);
        assert!(run_w.segments[0].wav_name.contains("Water"), "got {}", run_w.segments[0].wav_name);
        assert!(land_w.segments[0].wav_name.contains("Water"), "got {}", land_w.segments[0].wav_name);
    }

    #[test]
    fn trans_banks_program_intros_silence_sentinels_random_gain_and_semaphores() {
        let Some(data_dir) = crate::install::guess() else { return };

        // 1. Transition companion banks (`trans/SWAMP_60.HXC`, `trans/SWAMP_83.HXC`) load alongside main banks.
        let swamp60 = SoundBank::load_for_level(&data_dir, "swamp_60").expect("load swamp_60");
        assert!(swamp60.events.contains_key(&0x000a_0086), "trans/SWAMP_60 Play_MSt_Bg_01Speech_Ou2 must load");
        assert!(swamp60.jingle_event_ids().contains(&0x000a_0086), "_Ou2 outro must classify as one-shot jingle");

        let swamp83 = SoundBank::load_for_level(&data_dir, "swamp_83").expect("load swamp_83");
        for id in [0x000a_0040u32, 0x000a_0041, 0x000a_007c] {
            assert!(swamp83.events.contains_key(&id), "trans/SWAMP_83 event {id:#x} must load");
        }

        // 2. `CProgramResData` with `Silence_Stereo` sentinel strips silence and flags `one_shot`.
        let intro20 = SoundBank::load_for_level(&data_dir, "intro_20").expect("load intro_20");
        let explo_bc = intro20.resolve(0x005b_001a, LANG_EN, 1).expect("Play_MVt_Con_01ExploInBC");
        assert!(explo_bc.one_shot, "Silence_Stereo cutscene cue must be one_shot");
        assert!(!explo_bc.segments.iter().any(|s| s.wav_name.eq_ignore_ascii_case("Silence_Stereo")));
        assert!(!intro20.jingle_event_ids().contains(&0x005b_001a), "cutscene cues replace music rather than ducking as jingles");

        let wood50 = SoundBank::load_for_level(&data_dir, "wood_50").expect("load wood_50");
        let cine01 = wood50.resolve(0x004b_0017, LANG_EN, 1).expect("Play_MVt_Wd50_Cine01");
        assert!(cine01.one_shot);
        assert_eq!(cine01.segments.len(), 1);
        assert_eq!(cine01.segments[0].wav_name, "MV_Wd50_Cine01");

        // 3. `CProgramResData` with out-of-order `*_In` intro reorders intro first and sets `loop_start_idx`.
        let sea10 = SoundBank::load_for_level(&data_dir, "sea_10").expect("load sea_10");
        let sea_theme = sea10.resolve(0x0045_0000, LANG_EN, 1).expect("Play_MLt_Sea10");
        assert!(!sea_theme.one_shot);
        assert!(sea_theme.segments[0].wav_name.ends_with("_In"), "intro must play first, got {:?}", sea_theme.segments[0].wav_name);
        assert_eq!(sea_theme.loop_start_idx, 1, "loop must skip intro on repeat");

        // 4. `Play_MJt_Plum_01Win/Lose` classify as jingles rather than looping music.
        let fixe = SoundBank::load_for_level(&data_dir, "wood_10").expect("load wood_10");
        let jingles = fixe.jingle_event_ids();
        for id in [0x003b_0029u32, 0x003b_002a, 0x003b_0047, 0x003b_0048] {
            if fixe.events.contains_key(&id) {
                assert!(jingles.contains(&id), "Play_MJt_* event {id:#x} must be a jingle");
            }
        }

        // 5. `CRandomResData` container `gain_db` (-3.03 dB) attenuates resolved segments.
        let has_attenuated_rnd = fixe.randoms.values().any(|r| r.gain_db < -2.5 && r.gain_db > -3.5);
        assert!(has_attenuated_rnd, "expected -3.03 dB CRandomResData records in FIXE/wood_10");
        for ev in fixe.events.values() {
            if let Some(rnd) = fixe.randoms.get(&ev.target) {
                if rnd.gain_db < -2.5 {
                    if let Some(res) = fixe.resolve(ev.uuid.1, LANG_EN, 7) {
                        let wav = &fixe.wavs[&res.segments[0].wav_uuid];
                        let base = db_to_linear(wav.gain_db + res.segments[0].wave.gain_db);
                        assert!(res.segments[0].gain_linear < base * 0.75, "expected -3 dB gain reduction on {}", ev.name);
                        break;
                    }
                }
            }
        }

        // 6. `is_looping_event` and `semaphore_id` reflect real DARE metadata.
        assert!(fixe.is_looping_event(0x000b_0000), "Play_RSb_Helico01 is looping");
        assert!(!fixe.is_looping_event(0x0055_0015), "Play_OI_Diamond01 is one-shot");
        assert_eq!(fixe.event(0x000b_0000).and_then(|e| e.semaphore_id()), Some(8));
        assert_eq!(fixe.event(0x000d_0006).and_then(|e| e.semaphore_id()), Some(7));
        assert_eq!(fixe.event(0x000d_0009).and_then(|e| e.semaphore_id()), Some(7));

        // 7. `flash_10` `NIN_m_TrigChrono` timer events: `Play_BDr_TimerOn/Off*` are
        //    non-looping one-shots (never ambiance beds), `Play_BDb_Timer*` &
        //    `Play_BDb_TimerOffAlert01` are looping overlays with matching `Stop_*`
        //    targets, and `Play_ALt_Flash01` (`0xee`) is a continuous ambiance bed.
        let flash10 = SoundBank::load_for_level(&data_dir, "flash_10").expect("load flash_10");
        for one_shot_ev in [0x002a_0083u32, 0x002a_0084, 0x002a_0085, 0x002a_0086] {
            assert!(!flash10.is_looping_event(one_shot_ev), "{one_shot_ev:#x} must be non-looping");
            assert!(!flash10.is_ambiance_bed(one_shot_ev), "{one_shot_ev:#x} must not be an ambiance bed");
        }
        for (play_ev, stop_ev) in [
            (0x002a_0087u32, 0x002a_0088u32),
            (0x002a_0089, 0x002a_008a),
            (0x002a_008b, 0x002a_008c),
            (0x002a_008e, 0x002a_008f),
        ] {
            assert!(flash10.is_looping_event(play_ev), "{play_ev:#x} must be looping");
            assert!(!flash10.is_ambiance_bed(play_ev), "{play_ev:#x} must not be an ambiance bed");
            assert_eq!(
                flash10.stop_target(stop_ev),
                flash10.event(play_ev).map(|e| e.target),
                "stop {stop_ev:#x} must target play {play_ev:#x}"
            );
        }
        assert!(flash10.is_ambiance_bed(0x0000_00ee), "Play_ALt_Flash01 must be an ambiance bed");
    }
}
