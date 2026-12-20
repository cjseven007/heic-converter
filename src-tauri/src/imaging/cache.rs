//! Disk cache for thumbnails and analysis results, so each photo is decoded once.
//! Entries are keyed by path + size + modified time, so an edited file gets a new entry.

use std::fs;
use std::path::{Path, PathBuf};

use super::analysis::Analysis;

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let _ = fs::create_dir_all(dir.join("thumbs"));
        let _ = fs::create_dir_all(dir.join("analysis"));
        let _ = fs::create_dir_all(dir.join("proxies"));
        Self { dir }
    }

    /// Stable key for the current version of a file (None if it can't be read).
    pub fn key(path: &Path) -> Option<String> {
        let meta = fs::metadata(path).ok()?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // FNV-1a: tiny, fast, and stable across Rust versions (unlike DefaultHasher)
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |bytes: &[u8]| {
            for b in bytes {
                h ^= *b as u64;
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        feed(path.to_string_lossy().as_bytes());
        feed(&meta.len().to_le_bytes());
        feed(&modified.to_le_bytes());
        Some(format!("{h:016x}"))
    }

    fn thumb_path(&self, key: &str, size: u32) -> PathBuf {
        self.dir.join("thumbs").join(format!("{key}-{size}.jpg"))
    }

    fn analysis_path(&self, key: &str) -> PathBuf {
        // Bump the version when the analysis changes so old results are recomputed
        self.dir.join("analysis").join(format!("{key}.v2.json"))
    }

    /// Where the H.264 playback copy of a video goes
    pub fn proxy_path(&self, key: &str) -> PathBuf {
        self.dir.join("proxies").join(format!("{key}.mp4"))
    }

    pub fn read_thumb(&self, key: &str, size: u32) -> Option<Vec<u8>> {
        fs::read(self.thumb_path(key, size)).ok()
    }

    pub fn write_thumb(&self, key: &str, size: u32, jpeg: &[u8]) {
        write_atomic(&self.thumb_path(key, size), jpeg);
    }

    pub fn read_analysis(&self, key: &str) -> Option<Analysis> {
        serde_json::from_slice(&fs::read(self.analysis_path(key)).ok()?).ok()
    }

    pub fn write_analysis(&self, key: &str, a: &Analysis) {
        if let Ok(json) = serde_json::to_vec(a) {
            write_atomic(&self.analysis_path(key), &json);
        }
    }

    /// Total bytes used on disk
    pub fn size(&self) -> u64 {
        ["thumbs", "analysis", "proxies"]
            .iter()
            .filter_map(|d| fs::read_dir(self.dir.join(d)).ok())
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    pub fn clear(&self) {
        for d in ["thumbs", "analysis", "proxies"] {
            let _ = fs::remove_dir_all(self.dir.join(d));
            let _ = fs::create_dir_all(self.dir.join(d));
        }
    }
}

/// Write to a temp file then rename, so a crash never leaves a half-written entry.
fn write_atomic(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() && fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}
