use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SourceType {
    Managed(String),
    Orphan,
    Vortex,
}

fn default_source_type() -> SourceType {
    SourceType::Orphan
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub mtime: u64,
    #[serde(default)]
    pub mtime_nanos: u32,
    pub size: u64,
    pub md5: String,
    #[serde(default = "default_source_type")]
    pub source: SourceType,
}

#[derive(Debug, Clone)]
pub struct HashCache {
    cache_path: PathBuf,
    entries: Arc<RwLock<HashMap<String, CacheEntry>>>,
    dirty: Arc<AtomicBool>,
}

impl HashCache {
    pub fn new<P: AsRef<Path>>(cache_path: P) -> Self {
        let cache_path = cache_path.as_ref().to_path_buf();
        let entries = if cache_path.exists() {
            match fs::read_to_string(&cache_path) {
                Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
                Err(_) => HashMap::new(),
            }
        } else {
            HashMap::new()
        };

        Self {
            cache_path,
            entries: Arc::new(RwLock::new(entries)),
            dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn get_hash(&self, file_path: &Path) -> Option<String> {
        if !file_path.exists() || !file_path.is_file() {
            return None;
        }

        let metadata = fs::metadata(file_path).ok()?;
        let size = metadata.len();
        let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        let mtime = modified.as_secs();
        let mtime_nanos = modified.subsec_nanos();

        let key = file_path.to_string_lossy().to_string();

        {
            let guard = self.entries.read().ok()?;
            if let Some(entry) = guard.get(&key) {
                if entry.mtime == mtime && entry.mtime_nanos == mtime_nanos && entry.size == size {
                    return Some(entry.md5.clone());
                }
            }
        }

        // Calculate MD5 in chunks
        let file = File::open(file_path).ok()?;
        let mut reader = BufReader::with_capacity(1024 * 1024 * 2, file); // 2MB buffer
        let mut hasher = Md5::new();
        let mut buffer = [0u8; 1024 * 64];

        loop {
            let bytes_read = reader.read(&mut buffer).ok()?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }

        let digest = format!("{:x}", hasher.finalize());

        let entry = CacheEntry {
            mtime,
            mtime_nanos,
            size,
            md5: digest.clone(),
            source: SourceType::Orphan,
        };

        if let Ok(mut guard) = self.entries.write() {
            guard.insert(key, entry);
            self.dirty.store(true, Ordering::Release);
        }

        Some(digest)
    }

    pub fn flush(&self) {
        if self.dirty.swap(false, Ordering::AcqRel) {
            if let Ok(guard) = self.entries.read() {
                self.save_internal(&guard);
            }
        }
    }

    pub fn set_source(&self, file_path: &Path, source: SourceType) {
        let key = file_path.to_string_lossy().to_string();
        if let Ok(mut guard) = self.entries.write() {
            if let Some(entry) = guard.get_mut(&key) {
                entry.source = source;
                self.dirty.store(false, Ordering::Release);
                self.save_internal(&guard);
            }
        }
    }

    pub fn get_source(&self, file_path: &Path) -> Option<SourceType> {
        let key = file_path.to_string_lossy().to_string();
        let guard = self.entries.read().ok()?;
        guard.get(&key).map(|e| e.source.clone())
    }

    fn save_internal(&self, entries: &HashMap<String, CacheEntry>) {
        if let Some(parent) = self.cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(entries) {
            let _ = super::storage::atomic_write(&self.cache_path, json.as_bytes());
        }
    }
}
