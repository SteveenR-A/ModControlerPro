use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::detector::FileMapping;
use super::storage::{atomic_copy, checked_join};
use crate::error::AppError;

pub struct Extractor;

impl Extractor {
    pub fn find_7z_binary() -> Option<PathBuf> {
        // 1. Scoop shim
        if let Some(base_dir) = dirs_fallback() {
            let scoop_7z = base_dir.join("scoop/shims/7z.exe");
            if scoop_7z.exists() {
                return Some(scoop_7z);
            }
        }
        // 2. Program Files
        let pf_7z = PathBuf::from("C:\\Program Files\\7-Zip\\7z.exe");
        if pf_7z.exists() {
            return Some(pf_7z);
        }
        let pf86_7z = PathBuf::from("C:\\Program Files (x86)\\7-Zip\\7z.exe");
        if pf86_7z.exists() {
            return Some(pf86_7z);
        }
        // 3. System PATH
        if let Ok(output) = Command::new("where").arg("7z").output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = stdout.lines().next() {
                    let p = PathBuf::from(first_line.trim());
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    pub fn list_archive_entries(archive_path: &Path) -> Result<Vec<String>, AppError> {
        let ext = archive_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == "zip" {
            let file = File::open(archive_path)?;
            let mut archive = zip::ZipArchive::new(file)?;
            let mut entries = Vec::new();
            for i in 0..archive.len() {
                let entry = archive.by_index(i)?;
                entries.push(entry.name().to_string());
            }
            return Ok(entries);
        }

        if ext == "7z" {
            let mut entries = Vec::new();
            sevenz_rust::decompress_file_with_extract_fn(
                archive_path,
                "",
                |entry, _reader, _dest| {
                    entries.push(entry.name().to_string());
                    Ok(true)
                },
            )
            .map_err(|e| AppError::Archive(format!("Error leyendo 7z: {}", e)))?;
            return Ok(entries);
        }

        // Fallback para .rar u otros con 7z.exe externo
        if let Some(seven_zip) = Self::find_7z_binary() {
            let output = Command::new(seven_zip)
                .args(["l", "-slt", &archive_path.to_string_lossy()])
                .output()?;

            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let mut entries = Vec::new();
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    if let Some(path_val) = trimmed.strip_prefix("Path = ") {
                        let p = path_val.trim();
                        if !p.is_empty() && p != archive_path.to_string_lossy() {
                            entries.push(p.to_string());
                        }
                    }
                }
                return Ok(entries);
            }
        }

        Err(AppError::Archive(format!(
            "Formato no soportado nativamente ({}) o 7-Zip no encontrado para descomprimir.",
            ext
        )))
    }

    pub fn extract_archive(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths(archive_path, dest_dir, mappings, false)
    }

    /// Repair an existing catalog without flattening its stored variant/shader paths.
    pub fn extract_archive_preserving_paths(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths(archive_path, dest_dir, mappings, true)
    }

    fn extract_with_paths(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
        preserve_paths: bool,
    ) -> Result<Vec<PathBuf>, AppError> {
        if mappings.is_empty() {
            return Err(AppError::Archive("No hay archivos seleccionados".into()));
        }
        fs::create_dir_all(dest_dir)?;
        let staging = tempfile::tempdir_in(dest_dir)?;
        let ext = archive_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mut outputs = Vec::new();
        let mut names = std::collections::HashSet::new();
        for mapping in mappings {
            let duplicate = mappings
                .iter()
                .filter(|m| m.file_name.eq_ignore_ascii_case(&mapping.file_name))
                .count()
                > 1;
            let structured = mapping
                .target_relative_path
                .to_lowercase()
                .starts_with("wax/")
                || mapping
                    .target_relative_path
                    .to_lowercase()
                    .starts_with("reshade-shaders/");
            let relative = if preserve_paths {
                &mapping.target_relative_path
            } else if duplicate {
                &mapping.internal_path
            } else if structured {
                &mapping.target_relative_path
            } else {
                &mapping.file_name
            };
            if !names.insert(relative.to_lowercase()) {
                return Err(AppError::Archive(format!(
                    "Destino duplicado en el archivo: {relative}"
                )));
            }
            outputs.push((
                mapping,
                checked_join(staging.path(), relative)?,
                checked_join(dest_dir, relative)?,
            ));
        }
        let mut extracted = std::collections::HashSet::new();
        let entries = Self::list_archive_entries(archive_path)?;
        for mapping in mappings {
            if !entries
                .iter()
                .any(|e| e.replace('\\', "/") == mapping.internal_path.replace('\\', "/"))
            {
                return Err(AppError::Archive(format!(
                    "Entrada no encontrada: {}",
                    mapping.internal_path
                )));
            }
        }
        if ext == "zip" {
            let mut archive = zip::ZipArchive::new(File::open(archive_path)?)?;
            for (mapping, staged, _) in &outputs {
                let index = (0..archive.len())
                    .find(|i| {
                        archive
                            .by_index(*i)
                            .map(|e| {
                                e.name().replace('\\', "/")
                                    == mapping.internal_path.replace('\\', "/")
                            })
                            .unwrap_or(false)
                    })
                    .ok_or_else(|| {
                        AppError::Archive(format!(
                            "Entrada no encontrada: {}",
                            mapping.internal_path
                        ))
                    })?;
                let mut entry = archive.by_index(index)?;
                fs::create_dir_all(staged.parent().unwrap())?;
                std::io::copy(&mut entry, &mut File::create(staged)?)?;
                extracted.insert(mapping.internal_path.replace('\\', "/"));
            }
        } else if ext == "7z" {
            sevenz_rust::decompress_file_with_extract_fn(
                archive_path,
                staging.path(),
                |entry, reader, _| {
                    let name = entry.name().replace('\\', "/");
                    for (mapping, staged, _) in &outputs {
                        if name == mapping.internal_path.replace('\\', "/") {
                            fs::create_dir_all(staged.parent().unwrap())?;
                            std::io::copy(reader, &mut File::create(staged)?)?;
                            extracted.insert(name.clone());
                            break;
                        }
                    }
                    Ok(true)
                },
            )
            .map_err(|e| AppError::Archive(format!("Error extrayendo 7z: {e}")))?;
        } else {
            let binary = Self::find_7z_binary()
                .ok_or_else(|| AppError::Archive("7-Zip no encontrado".into()))?;
            for (mapping, staged, _) in &outputs {
                // Exact path, wildcard expansion disabled, one entry per invocation.
                let output = Command::new(&binary)
                    .arg("x")
                    .arg("-so")
                    .arg("-spd")
                    .arg(archive_path)
                    .arg(&mapping.internal_path)
                    .output()?;
                if !output.status.success() {
                    return Err(AppError::Archive(format!(
                        "No se pudo extraer {}",
                        mapping.internal_path
                    )));
                }
                fs::create_dir_all(staged.parent().unwrap())?;
                fs::write(staged, output.stdout)?;
                extracted.insert(mapping.internal_path.replace('\\', "/"));
            }
        }
        for (mapping, _, _) in &outputs {
            if !extracted.contains(&mapping.internal_path.replace('\\', "/")) {
                return Err(AppError::Archive(format!(
                    "Entrada no encontrada: {}",
                    mapping.internal_path
                )));
            }
        }
        let mut files = Vec::new();
        for (_, staged, target) in outputs {
            atomic_copy(&staged, &target)?;
            files.push(target);
        }
        Ok(files)
    }
}

fn dirs_fallback() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from)
}
