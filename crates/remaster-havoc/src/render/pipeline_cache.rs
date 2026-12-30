//! Persistent on-disk GPU shader / pipeline cache (`wgpu::PipelineCache`).
//!
//! Stores driver-compiled graphics & compute PSO binaries keyed by adapter
//! (`wgpu::util::pipeline_cache_key`), render target formats, and a 64-bit
//! FNV-1a fingerprint over every WGSL shader source compiled into the engine.
//!
//! When supported by the active backend (Vulkan), subsequent launches skip
//! cold SPIR-V -> GPU ISA compilation across all ~65 render & compute
//! pipelines. Any driver update, GPU swap, or shader edit automatically
//! produces a fresh cache filename and prunes obsolete blobs.

use std::path::{Path, PathBuf};

use egui_wgpu::wgpu;

/// Every WGSL shader source compiled into `remaster-havoc`.
const ALL_WGSL_SOURCES: &[&str] = &[
    include_str!("ao.wgsl"),
    include_str!("crystal.wgsl"),
    include_str!("deform.wgsl"),
    include_str!("flame.wgsl"),
    include_str!("fur.wgsl"),
    include_str!("gi_probes.wgsl"),
    include_str!("godrays.wgsl"),
    include_str!("level.wgsl"),
    include_str!("motion.wgsl"),
    include_str!("outline.wgsl"),
    include_str!("particles.wgsl"),
    include_str!("post.wgsl"),
    include_str!("rain.wgsl"),
    include_str!("ripples.wgsl"),
    include_str!("scatter.wgsl"),
    include_str!("shadow.wgsl"),
    include_str!("shells.wgsl"),
    include_str!("skin.wgsl"),
    include_str!("tessellate.wgsl"),
    include_str!("water.wgsl"),
];

const CACHE_SCHEMA_VERSION: u64 = 1;

fn fnv1a_update(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Deterministic 64-bit fingerprint of all embedded WGSL shaders + target formats.
pub fn shader_fingerprint(
    surface_format: wgpu::TextureFormat,
    hdr_format: wgpu::TextureFormat,
) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = fnv1a_update(h, &CACHE_SCHEMA_VERSION.to_le_bytes());
    h = fnv1a_update(h, format!("{surface_format:?}|{hdr_format:?}|").as_bytes());
    for src in ALL_WGSL_SOURCES {
        h = fnv1a_update(h, &(src.len() as u64).to_le_bytes());
        h = fnv1a_update(h, src.as_bytes());
    }
    h
}

fn cache_dir() -> Option<PathBuf> {
    if let Some(dir) = crate::launcher::cache_dir() {
        return Some(dir.join("shaders"));
    }
    dirs::cache_dir().map(|d| d.join("remaster-havoc").join("shaders"))
}

fn sanitize_key(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub struct ShaderPipelineCache {
    cache: Option<wgpu::PipelineCache>,
    path: Option<PathBuf>,
    loaded_bytes: usize,
}

impl ShaderPipelineCache {
    /// Creates an inactive (no-op) cache wrapper for tests or adapters without `PIPELINE_CACHE`.
    pub fn disabled() -> Self {
        Self { cache: None, path: None, loaded_bytes: 0 }
    }

    /// Loads any existing on-disk PSO cache matching this adapter + shader build,
    /// returning a live `wgpu::PipelineCache` handle when the device supports
    /// `wgpu::Features::PIPELINE_CACHE`.
    pub fn open(
        device: &wgpu::Device,
        adapter_info: &wgpu::AdapterInfo,
        surface_format: wgpu::TextureFormat,
        hdr_format: wgpu::TextureFormat,
    ) -> Self {
        if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
            return Self::disabled();
        }
        let Some(adapter_key) = wgpu::util::pipeline_cache_key(adapter_info) else {
            return Self::disabled();
        };
        let hash = shader_fingerprint(surface_format, hdr_format);
        let file_name = format!("{}_{:016x}.bin", sanitize_key(&adapter_key), hash);
        let path = cache_dir().map(|d| d.join(&file_name));

        let existing = path.as_deref().and_then(|p| std::fs::read(p).ok()).filter(|b| !b.is_empty());
        let loaded_bytes = existing.as_ref().map_or(0, Vec::len);

        // SAFETY: `fallback: true` instructs wgpu/Vulkan to safely ignore incompatible
        // or corrupted driver cache blobs and fall back to compiling pipelines normally.
        let cache = unsafe {
            device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                label: Some("remaster-havoc shader pipeline cache"),
                data: existing.as_deref(),
                fallback: true,
            })
        };
        if loaded_bytes > 0 {
            log::info!(
                "GPU shader cache: loaded {} KB ({})",
                (loaded_bytes + 1023) / 1024,
                file_name
            );
        }
        Self { cache: Some(cache), path, loaded_bytes }
    }

    pub fn as_ref(&self) -> Option<&wgpu::PipelineCache> {
        self.cache.as_ref()
    }

    pub fn loaded_bytes(&self) -> usize {
        self.loaded_bytes
    }

    /// Atomically persists the populated driver PSO cache to disk and prunes
    /// superseded `.bin` shader caches from older builds.
    pub fn save(&self) {
        let (Some(cache), Some(path)) = (self.cache.as_ref(), self.path.as_deref()) else {
            return;
        };
        let Some(data) = cache.get_data() else {
            return;
        };
        if data.is_empty() {
            return;
        }
        // Avoid rewriting identical disk files on warm launches.
        if self.loaded_bytes == data.len() {
            if let Ok(prev) = std::fs::read(path) {
                if prev == data {
                    return;
                }
            }
        }
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                log::warn!("GPU shader cache: mkdir {}: {e}", parent.display());
                return;
            }
            prune_old_caches(parent, path);
        }
        let tmp = path.with_extension("bin.tmp");
        if let Err(e) = std::fs::write(&tmp, &data) {
            log::warn!("GPU shader cache: write {}: {e}", tmp.display());
            return;
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            log::warn!("GPU shader cache: rename {}: {e}", path.display());
            return;
        }
        log::info!(
            "GPU shader cache: saved {} KB to {}",
            (data.len() + 1023) / 1024,
            path.display()
        );
    }
}

fn prune_old_caches(dir: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let keep_name = keep.file_name();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.file_name() == keep_name {
            continue;
        }
        if p.extension().is_some_and(|ext| ext == "bin" || ext == "tmp") {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Removes all `.bin` GPU shader pipeline cache files in `cache_dir()`.
/// Returns the number of removed files (`Ok(0)` if the cache directory does not exist).
#[allow(dead_code)]
pub fn clear_shader_cache() -> Result<usize, String> {
    let Some(dir) = cache_dir() else {
        return Ok(0);
    };
    clear_shader_cache_in(&dir)
}

fn clear_shader_cache_in(dir: &Path) -> Result<usize, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("read shader cache dir {}: {e}", dir.display())),
    };
    let mut removed = 0usize;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read shader cache entry in {}: {e}", dir.display()))?;
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
        {
            std::fs::remove_file(&p)
                .map_err(|e| format!("remove shader cache {}: {e}", p.display()))?;
            removed += 1;
        }
    }
    if removed > 0 {
        log::info!("GPU shader cache: cleared {} file(s) from {}", removed, dir.display());
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_fingerprint_is_deterministic_and_format_sensitive() {
        let a = shader_fingerprint(wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rg11b10Ufloat);
        let b = shader_fingerprint(wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rg11b10Ufloat);
        let c = shader_fingerprint(wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba16Float);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, 0);
    }

    #[test]
    fn clear_shader_cache_removes_only_bin_files_and_handles_missing_dir() {
        let uniq = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "remaster_havoc_shader_cache_test_{}_{}",
            std::process::id(),
            uniq
        ));
        let _ = std::fs::remove_dir_all(&dir);

        // Missing directory cleanly returns Ok(0).
        assert_eq!(clear_shader_cache_in(&dir), Ok(0));

        std::fs::create_dir_all(&dir).expect("create temp shader cache dir");
        let bin_a = dir.join("vulkan_a.bin");
        let bin_b = dir.join("vulkan_b.BIN");
        let keep_txt = dir.join("notes.txt");
        let keep_dir = dir.join("nested.bin");
        std::fs::write(&bin_a, b"cache-a").expect("write a.bin");
        std::fs::write(&bin_b, b"cache-b").expect("write b.BIN");
        std::fs::write(&keep_txt, b"keep").expect("write notes.txt");
        std::fs::create_dir_all(&keep_dir).expect("create nested.bin dir");

        assert_eq!(clear_shader_cache_in(&dir), Ok(2));
        assert!(!bin_a.exists());
        assert!(!bin_b.exists());
        assert!(keep_txt.exists());
        assert!(keep_dir.exists());

        // Second clear finds nothing left to remove.
        assert_eq!(clear_shader_cache_in(&dir), Ok(0));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
