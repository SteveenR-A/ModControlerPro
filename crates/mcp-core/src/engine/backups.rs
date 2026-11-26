use super::storage;
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const RETAIN: usize = 10;

#[derive(Debug, Clone, Serialize)]
pub struct BackupEntry {
    pub name: String,
    pub size_bytes: u64,
}

fn directory(path: &Path) -> io::Result<PathBuf> {
    Ok(path
        .parent()
        .ok_or_else(|| io::Error::other("Ruta sin directorio"))?
        .join("history")
        .join(
            path.file_name()
                .ok_or_else(|| io::Error::other("Archivo sin nombre"))?,
        ))
}

pub fn list(path: &Path) -> io::Result<Vec<BackupEntry>> {
    let dir = directory(path)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.file_name().to_string_lossy().ends_with(".json") {
            entries.push(BackupEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                size_bytes: entry.metadata()?.len(),
            });
        }
    }
    entries.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(entries)
}

pub fn read(path: &Path, name: &str) -> io::Result<Vec<u8>> {
    if storage::relative_path(name)?.components().count() != 1 || !name.ends_with(".json") {
        return Err(io::Error::other("Nombre de copia inválido"));
    }
    fs::read(storage::checked_join(&directory(path)?, name)?)
}

/// Preserve the previous valid JSON before replacement; a corrupt original is never silently lost.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    serde_json::from_slice::<serde_json::Value>(bytes)?;
    if path.exists() {
        let old = fs::read(path)?;
        if old == bytes {
            return Ok(());
        }
        let dir = directory(path)?;
        fs::create_dir_all(&dir)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        // persist_noclobber prevents concurrent profile/catalog saves from losing a snapshot.
        let mut staged = tempfile::NamedTempFile::new_in(&dir)?;
        use io::Write;
        staged.write_all(&old)?;
        staged.as_file().sync_all()?;
        staged
            .persist_noclobber(dir.join(format!("{stamp:030}.json")))
            .map_err(|e| e.error)?;
    }
    storage::atomic_write(path, bytes)?;
    // Retention is best effort after the successful commit. Never report a failed save after committing.
    if let Ok(entries) = list(path) {
        for entry in entries.into_iter().skip(RETAIN) {
            if let Ok(dir) = directory(path) {
                let _ = fs::remove_file(dir.join(entry.name));
            }
        }
    }
    Ok(())
}
