use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::detector::FileMapping;
use super::storage::{atomic_copy, checked_join};
use crate::error::AppError;

pub const MAX_EXTRACTED_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_TOTAL_EXTRACTED_BYTES: u64 = 8 * 1024 * 1024 * 1024;

fn safe_archive_arg(archive_path: &Path) -> PathBuf {
    if archive_path.is_relative()
        && archive_path
            .to_string_lossy()
            .trim_start()
            .starts_with('-')
    {
        PathBuf::from(".").join(archive_path)
    } else {
        archive_path.to_path_buf()
    }
}

fn copy_bounded<R: Read + ?Sized, W: Write + ?Sized>(
    reader: &mut R,
    writer: &mut W,
    max_file_bytes: u64,
    remaining_total: &mut u64,
) -> Result<u64, AppError> {
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let chunk = n as u64;
        if written.saturating_add(chunk) > max_file_bytes {
            return Err(AppError::Archive(format!(
                "El archivo extraído supera el límite de seguridad ({max_file_bytes} bytes)"
            )));
        }
        if chunk > *remaining_total {
            return Err(AppError::Archive(
                "La extracción supera el límite total de tamaño permitido".into(),
            ));
        }
        writer.write_all(&buf[..n])?;
        written += chunk;
        *remaining_total -= chunk;
    }
    Ok(written)
}

pub struct Extractor;

impl Extractor {
    pub fn find_7z_binary() -> Option<PathBuf> {
        #[cfg(windows)]
        {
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
            return None;
        }

        #[cfg(unix)]
        {
            find_unix_binary(&["7zz", "7z", "7za"])
        }
    }

    pub fn find_unrar_binary() -> Option<PathBuf> {
        #[cfg(unix)]
        {
            return find_unix_binary(&["unrar", "unrar-free"]);
        }

        #[cfg(windows)]
        {
            if let Ok(output) = Command::new("where").arg("unrar").output() {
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
    }

    /// Devuelve la herramienta disponible para archivos `.rar` junto con su nombre legible.
    pub fn rar_extraction_tool() -> Option<(&'static str, PathBuf)> {
        if let Some(path) = Self::find_unrar_binary() {
            return Some(("unrar", path));
        }
        if let Some(path) = Self::find_7z_binary() {
            return Some(("7z", path));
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
                entries.push(entry.name()?.into_owned());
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

        let safe_archive = safe_archive_arg(archive_path);
        // Fallback para .rar u otros con 7z externo o unrar
        if let Some(seven_zip) = Self::find_7z_binary() {
            let output = Command::new(seven_zip)
                .args(["l", "-slt", "--"])
                .arg(&safe_archive)
                .output()?;

            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let mut entries = Vec::new();
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    if let Some(path_val) = trimmed.strip_prefix("Path = ") {
                        let p = path_val.trim();
                        if !p.is_empty() && p != archive_path.to_string_lossy() && p != safe_archive.to_string_lossy() {
                            entries.push(p.to_string());
                        }
                    }
                }
                return Ok(entries);
            }
        }

        if ext == "rar" {
            if let Some(unrar) = Self::find_unrar_binary() {
                let output = Command::new(unrar)
                    .args(["lb", "-p-", "--"])
                    .arg(&safe_archive)
                    .output()?;
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    let entries = stdout
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty() && !line.ends_with('/'))
                        .map(ToString::to_string)
                        .collect();
                    return Ok(entries);
                }
            }
            return Err(AppError::Archive(
                "No se encontró 7zz/7z/unrar para leer este archivo .rar. Instala 'p7zip'/'7zip' o 'unrar'."
                    .into(),
            ));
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
        Self::extract_with_paths(archive_path, dest_dir, mappings, false, false)
    }

    pub fn extract_archive_preserving_subfolders(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths(archive_path, dest_dir, mappings, false, true)
    }

    /// Repair an existing catalog without flattening its stored variant/shader paths.
    pub fn extract_archive_preserving_paths(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths(archive_path, dest_dir, mappings, true, false)
    }

    fn extract_with_paths(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
        preserve_paths: bool,
        preserve_subfolders: bool,
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths_and_limits_inner(
            archive_path,
            dest_dir,
            mappings,
            preserve_paths,
            preserve_subfolders,
            MAX_EXTRACTED_FILE_BYTES,
            MAX_TOTAL_EXTRACTED_BYTES,
        )
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn extract_with_paths_and_limits(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
        preserve_paths: bool,
        max_file_bytes: u64,
        max_total_bytes: u64,
    ) -> Result<Vec<PathBuf>, AppError> {
        Self::extract_with_paths_and_limits_inner(
            archive_path,
            dest_dir,
            mappings,
            preserve_paths,
            false,
            max_file_bytes,
            max_total_bytes,
        )
    }

    fn common_root_prefix(mappings: &[FileMapping]) -> Option<String> {
        let mut first_root: Option<String> = None;
        for m in mappings {
            let norm = m.internal_path.replace('\\', "/");
            let trimmed = norm.trim_start_matches('/');
            let Some((head, _)) = trimmed.split_once('/') else {
                return None;
            };
            if head.is_empty() {
                return None;
            }
            match &first_root {
                Some(r) if !r.eq_ignore_ascii_case(head) => return None,
                None => first_root = Some(head.to_string()),
                _ => {}
            }
        }
        first_root
    }

    fn extract_with_paths_and_limits_inner(
        archive_path: &Path,
        dest_dir: &Path,
        mappings: &[FileMapping],
        preserve_paths: bool,
        preserve_subfolders: bool,
        max_file_bytes: u64,
        max_total_bytes: u64,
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
        let common_root = if preserve_subfolders {
            Self::common_root_prefix(mappings)
        } else {
            None
        };
        let mut outputs = Vec::new();
        let mut names = std::collections::HashSet::new();
        for mapping in mappings {
            if mapping.internal_path.trim().starts_with('-') {
                return Err(AppError::Archive(
                    "Ruta interna inválida en el archivo".into(),
                ));
            }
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
            let owned_rel: String;
            let relative: &str = if preserve_paths {
                &mapping.target_relative_path
            } else if preserve_subfolders {
                let norm = mapping.internal_path.replace('\\', "/");
                let trimmed = norm.trim_start_matches('/');
                if let Some(ref root) = common_root {
                    let prefix = format!("{root}/");
                    owned_rel = trimmed
                        .strip_prefix(&prefix)
                        .unwrap_or(trimmed)
                        .to_string();
                } else {
                    owned_rel = trimmed.to_string();
                }
                if owned_rel.is_empty() {
                    &mapping.file_name
                } else {
                    &owned_rel
                }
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
        let mut remaining_total = max_total_bytes;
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
                let mut index = None;
                for i in 0..archive.len() {
                    let entry = archive.by_index(i)?;
                    if entry.name()?.replace('\\', "/") == mapping.internal_path.replace('\\', "/")
                    {
                        index = Some(i);
                        break;
                    }
                }
                let index = index.ok_or_else(|| {
                    AppError::Archive(format!("Entrada no encontrada: {}", mapping.internal_path))
                })?;
                let mut entry = archive.by_index(index)?;
                fs::create_dir_all(staged.parent().unwrap())?;
                let mut out_file = File::create(staged)?;
                copy_bounded(&mut entry, &mut out_file, max_file_bytes, &mut remaining_total)?;
                extracted.insert(mapping.internal_path.replace('\\', "/"));
            }
        } else if ext == "7z" {
            let mut limit_err: Option<AppError> = None;
            sevenz_rust::decompress_file_with_extract_fn(
                archive_path,
                staging.path(),
                |entry, reader, _| {
                    let name = entry.name().replace('\\', "/");
                    for (mapping, staged, _) in &outputs {
                        if name == mapping.internal_path.replace('\\', "/") {
                            fs::create_dir_all(staged.parent().unwrap())?;
                            let mut out_file = File::create(staged)?;
                            match copy_bounded(
                                reader,
                                &mut out_file,
                                max_file_bytes,
                                &mut remaining_total,
                            ) {
                                Ok(_) => {
                                    extracted.insert(name.clone());
                                }
                                Err(err) => {
                                    limit_err = Some(err);
                                    return Ok(false);
                                }
                            }
                            break;
                        }
                    }
                    Ok(true)
                },
            )
            .map_err(|e| AppError::Archive(format!("Error extrayendo 7z: {e}")))?;
            if let Some(err) = limit_err {
                return Err(err);
            }
        } else {
            let safe_archive = safe_archive_arg(archive_path);
            let seven_zip = Self::find_7z_binary();
            let unrar = if ext == "rar" {
                Self::find_unrar_binary()
            } else {
                None
            };
            if seven_zip.is_none() && unrar.is_none() {
                return Err(AppError::Archive(if ext == "rar" {
                    "No se encontró 7zz/7z ni unrar para extraer archivos .rar.".into()
                } else {
                    "7-Zip no encontrado".into()
                }));
            }
            // Fast single-pass extraction for solid .rar/7z archives before falling back per-file.
            let raw_extract = tempfile::tempdir_in(staging.path())?;
            let bulk_ok = if let Some(binary) = &seven_zip {
                let mut out_arg = std::ffi::OsString::from("-o");
                out_arg.push(raw_extract.path().as_os_str());
                Command::new(binary)
                    .arg("x")
                    .arg("-y")
                    .arg("-spd")
                    .arg(out_arg)
                    .arg("--")
                    .arg(&safe_archive)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            } else if let Some(unrar_bin) = &unrar {
                Command::new(unrar_bin)
                    .args(["x", "-y", "-inul", "-p-", "--"])
                    .arg(&safe_archive)
                    .arg(raw_extract.path())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            } else {
                false
            };

            if bulk_ok {
                for (mapping, staged, _) in &outputs {
                    let norm_internal = mapping.internal_path.replace('\\', "/");
                    let candidate = checked_join(raw_extract.path(), &norm_internal)?;
                    let meta = fs::symlink_metadata(&candidate).map_err(|_| {
                        AppError::Archive(format!("Entrada no encontrada: {}", mapping.internal_path))
                    })?;
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        return Err(AppError::Archive(format!(
                            "Entrada inválida o enlazada en el archivo: {}",
                            mapping.internal_path
                        )));
                    }
                    fs::create_dir_all(staged.parent().unwrap())?;
                    let mut src = File::open(&candidate)?;
                    let mut dst = File::create(staged)?;
                    copy_bounded(&mut src, &mut dst, max_file_bytes, &mut remaining_total)?;
                    extracted.insert(norm_internal);
                }
            } else {
                for (mapping, staged, _) in &outputs {
                    // Exact path, wildcard expansion disabled, streaming stdout to staged file.
                    fs::create_dir_all(staged.parent().unwrap())?;
                    let mut succeeded = false;
                    if let Some(binary) = &seven_zip {
                        let mut child = Command::new(binary)
                            .args(["x", "-so", "-spd", "--"])
                            .arg(&safe_archive)
                            .arg(&mapping.internal_path)
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()?;
                        let mut trial_remaining = remaining_total;
                        let copy_res = if let Some(mut stdout) = child.stdout.take() {
                            let mut out_file = File::create(staged)?;
                            copy_bounded(&mut stdout, &mut out_file, max_file_bytes, &mut trial_remaining)
                        } else {
                            Ok(0)
                        };
                        let status = child.wait()?;
                        if let Err(err) = copy_res {
                            let _ = fs::remove_file(staged);
                            return Err(err);
                        }
                        if status.success() {
                            remaining_total = trial_remaining;
                            succeeded = true;
                        } else {
                            let _ = fs::remove_file(staged);
                        }
                    }
                    if !succeeded {
                        if let Some(unrar_bin) = &unrar {
                            let mut child = Command::new(unrar_bin)
                                .args(["p", "-inul", "-p-", "--"])
                                .arg(&safe_archive)
                                .arg(&mapping.internal_path)
                                .stdout(Stdio::piped())
                                .stderr(Stdio::null())
                                .spawn()?;
                            let mut trial_remaining = remaining_total;
                            let copy_res = if let Some(mut stdout) = child.stdout.take() {
                                let mut out_file = File::create(staged)?;
                                copy_bounded(
                                    &mut stdout,
                                    &mut out_file,
                                    max_file_bytes,
                                    &mut trial_remaining,
                                )
                            } else {
                                Ok(0)
                            };
                            let status = child.wait()?;
                            if let Err(err) = copy_res {
                                let _ = fs::remove_file(staged);
                                return Err(err);
                            }
                            if status.success() {
                                remaining_total = trial_remaining;
                                succeeded = true;
                            } else {
                                let _ = fs::remove_file(staged);
                            }
                        }
                    }
                    if !succeeded {
                        return Err(AppError::Archive(format!(
                            "No se pudo extraer {}",
                            mapping.internal_path
                        )));
                    }
                    extracted.insert(mapping.internal_path.replace('\\', "/"));
                }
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

#[cfg(unix)]
fn find_unix_binary_in_dirs(names: &[&str], search_dirs: &[PathBuf]) -> Option<PathBuf> {
    for name in names {
        for dir in search_dirs {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(unix)]
fn find_unix_binary(names: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|raw| std::env::split_paths(&raw).collect())
        .unwrap_or_default();
    for fallback in [PathBuf::from("/usr/bin"), PathBuf::from("/usr/local/bin")] {
        if !dirs.contains(&fallback) {
            dirs.push(fallback);
        }
    }
    find_unix_binary_in_dirs(names, &dirs)
}

#[cfg(windows)]
fn dirs_fallback() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn unix_binary_lookup_prefers_priority_names() {
        let dir = tempfile::tempdir().unwrap();
        let seven_za = dir.path().join("7za");
        let seven_zz = dir.path().join("7zz");
        fs::write(&seven_za, b"").unwrap();
        fs::write(&seven_zz, b"").unwrap();

        let found = find_unix_binary_in_dirs(&["7zz", "7z", "7za"], &[dir.path().to_path_buf()]);
        assert_eq!(found, Some(seven_zz));
    }

    #[test]
    fn unix_binary_lookup_returns_none_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let found = find_unix_binary_in_dirs(&["unrar", "unrar-free"], &[dir.path().to_path_buf()]);
        assert_eq!(found, None);
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn copy_bounded_enforces_file_and_total_limits() {
        let data = vec![b'x'; 200];
        let mut out = Vec::new();
        let mut remaining = 500;
        let err = copy_bounded(&mut Cursor::new(&data), &mut out, 100, &mut remaining)
            .expect_err("expected per-file limit error");
        assert!(err.to_string().contains("límite"));

        let mut out2 = Vec::new();
        let mut small_total = 150;
        let err2 = copy_bounded(&mut Cursor::new(&data), &mut out2, 500, &mut small_total)
            .expect_err("expected total limit error");
        assert!(err2.to_string().contains("límite total"));
    }

    #[test]
    fn extractor_rejects_leading_dash_internal_path_and_zip_bomb_limits() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("mod.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("payload.bin", opts).unwrap();
            zw.write_all(&vec![0x55u8; 512]).unwrap();
            zw.finish().unwrap();
        }

        let bad_mapping = FileMapping {
            internal_path: "-so".into(),
            target_relative_path: "pl/payload.bin".into(),
            file_name: "payload.bin".into(),
        };
        let err = Extractor::extract_archive(&zip_path, &dir.path().join("out1"), &[bad_mapping])
            .expect_err("expected leading dash rejection");
        assert!(err.to_string().contains("inválida"));

        let valid_mapping = FileMapping {
            internal_path: "payload.bin".into(),
            target_relative_path: "pl/payload.bin".into(),
            file_name: "payload.bin".into(),
        };
        let err_limit = Extractor::extract_with_paths_and_limits(
            &zip_path,
            &dir.path().join("out2"),
            &[valid_mapping],
            false,
            128,
            1024,
        )
        .expect_err("expected zip bomb cap rejection");
        assert!(err_limit.to_string().contains("límite"));
    }
}
