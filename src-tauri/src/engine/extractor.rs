use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::detector::FileMapping;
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
        fs::create_dir_all(dest_dir)?;
        let ext = archive_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        let mut extracted_files = Vec::new();

        if ext == "zip" {
            let file = File::open(archive_path)?;
            let mut archive = zip::ZipArchive::new(file)?;

            for mapping in mappings {
                // Buscar la entrada exacta
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i)?;
                    let norm_entry = entry.name().replace('\\', "/");
                    if norm_entry == mapping.internal_path
                        || norm_entry.ends_with(&mapping.file_name)
                    {
                        let outpath = dest_dir.join(&mapping.file_name);
                        if let Some(p) = outpath.parent() {
                            fs::create_dir_all(p)?;
                        }
                        let mut outfile = File::create(&outpath)?;
                        std::io::copy(&mut entry, &mut outfile)?;
                        extracted_files.push(outpath);
                        break;
                    }
                }
            }
            return Ok(extracted_files);
        }

        // Para 7z o RAR usamos 7z o sevenz-rust
        if ext == "7z" {
            let res = sevenz_rust::decompress_file_with_extract_fn(
                archive_path,
                dest_dir,
                |entry, reader, dest| {
                    let entry_name = entry.name().replace('\\', "/");
                    for mapping in mappings {
                        if entry_name == mapping.internal_path
                            || entry_name.ends_with(&mapping.file_name)
                        {
                            let outpath = dest.join(&mapping.file_name);
                            if let Some(p) = outpath.parent() {
                                let _ = fs::create_dir_all(p);
                            }
                            if let Ok(mut out) = File::create(&outpath) {
                                let mut buf = Vec::new();
                                if reader.read_to_end(&mut buf).is_ok() {
                                    let _ = out.write_all(&buf);
                                }
                            }
                            break;
                        }
                    }
                    Ok(true)
                },
            );
            if res.is_ok() {
                for m in mappings {
                    let p = dest_dir.join(&m.file_name);
                    if p.exists() {
                        extracted_files.push(p);
                    }
                }
                return Ok(extracted_files);
            }
        }

        // Fallback 7z CLI
        if let Some(seven_zip) = Self::find_7z_binary() {
            let mut cmd = Command::new(seven_zip);
            cmd.arg("e")
                .arg(archive_path)
                .arg(format!("-o{}", dest_dir.to_string_lossy()))
                .arg("-y")
                .arg("-r");

            for m in mappings {
                cmd.arg(&m.file_name);
            }

            let output = cmd.output()?;
            if output.status.success() {
                for m in mappings {
                    let p = dest_dir.join(&m.file_name);
                    if p.exists() {
                        extracted_files.push(p);
                    }
                }
                return Ok(extracted_files);
            }
        }

        Err(AppError::Archive(format!(
            "No se pudieron extraer los archivos seleccionados de {}",
            archive_path.display()
        )))
    }
}

fn dirs_fallback() -> Option<PathBuf> {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        Some(PathBuf::from(profile))
    } else if let Ok(home) = std::env::var("HOME") {
        Some(PathBuf::from(home))
    } else {
        None
    }
}
