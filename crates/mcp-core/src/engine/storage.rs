use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

/// Replace a file without exposing a truncated JSON file or writing through a hardlink.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Ruta sin directorio padre"))?;
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn atomic_copy(source: &Path, target: &Path) -> io::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("Ruta sin directorio padre"))?;
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    let mut reader = io::BufReader::with_capacity(256 * 1024, fs::File::open(source)?);
    io::copy(&mut reader, &mut staged)?;
    staged.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let is_shell_script = target
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("sh"));
        if let Ok(meta) = fs::metadata(source) {
            let mut mode = meta.permissions().mode();
            if is_shell_script {
                mode |= 0o755;
            }
            let _ = staged.as_file().set_permissions(fs::Permissions::from_mode(mode));
        } else if is_shell_script {
            let _ = staged.as_file().set_permissions(fs::Permissions::from_mode(0o755));
        }
    }
    staged.persist(target).map_err(|e| e.error)?;
    Ok(())
}

const HARDLINK_THRESHOLD_BYTES: u64 = 512 * 1024;

fn is_mutable_config_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "ini" | "cfg" | "conf" | "json" | "toml" | "yaml" | "yml" | "xml" | "txt" | "log"
    )
}

#[cfg(target_os = "linux")]
fn try_reflink_to_staged(source: &Path, staged: &Path) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;
    const FICLONE: libc::c_ulong = 0x4004_9409;
    let src = fs::File::open(source)?;
    let dst = fs::OpenOptions::new().write(true).open(staged)?;
    let rc = unsafe { libc::ioctl(dst.as_raw_fd(), FICLONE as _, src.as_raw_fd()) };
    if rc == 0 {
        dst.sync_all()?;
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(unix)]
fn same_volume(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(ma), Ok(mb)) => ma.dev() == mb.dev(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_volume(_a: &Path, _b: &Path) -> bool {
    false
}

/// Deploy a library mod file atomically onto `target`.
/// On Linux same-volume filesystems, attempts a CoW reflink (btrfs/xfs) first,
/// then an atomic hardlink for large immutable binary assets (>= 512 KiB),
/// falling back to `atomic_copy` across partitions or for mutable config files.
pub fn atomic_deploy(source: &Path, target: &Path) -> io::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("Ruta sin directorio padre"))?;
    fs::create_dir_all(parent)?;

    #[cfg(target_os = "linux")]
    {
        let staged = tempfile::NamedTempFile::new_in(parent)?;
        if try_reflink_to_staged(source, staged.path()).is_ok() {
            staged.persist(target).map_err(|e| e.error)?;
            return Ok(());
        }
    }

    let size = fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    if size >= HARDLINK_THRESHOLD_BYTES
        && !is_mutable_config_file(target)
        && same_volume(source, parent)
        && protect_hardlink_source(source)
    {
        let temp_dir = tempfile::Builder::new().prefix(".mcp-link-").tempdir_in(parent)?;
        let staged_link = temp_dir.path().join("staged");
        if fs::hard_link(source, &staged_link).is_ok() {
            fs::rename(&staged_link, target)?;
            return Ok(());
        }
    }

    atomic_copy(source, target)
}

#[cfg(unix)]
fn protect_hardlink_source(source: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = fs::metadata(source) else {
        return false;
    };
    let mut perms = meta.permissions();
    let mode = perms.mode();
    let ro_mode = mode & !0o222;
    if mode == ro_mode {
        return true;
    }
    perms.set_mode(ro_mode);
    fs::set_permissions(source, perms).is_ok()
}

#[cfg(not(unix))]
fn protect_hardlink_source(_source: &Path) -> bool {
    true
}

pub fn relative_path(value: &str) -> io::Result<PathBuf> {
    let normalized = value.replace('\\', "/");
    let path = PathBuf::from(&normalized);
    if normalized.is_empty()
        || normalized.contains(':')
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::other(format!("Ruta relativa inválida: {value}")));
    }
    Ok(path)
}

pub fn glob_matches(pattern: &str, value: &str) -> bool {
    let pattern = pattern.replace('\\', "/").to_lowercase();
    let value = value.replace('\\', "/").to_lowercase();
    // Windows' *.* also includes files without an extension.
    let pattern = pattern.replace("*.*", "*");
    if pattern == "*" {
        return true;
    }
    if !pattern.contains('?') {
        if let Some(suffix) = pattern.strip_prefix('*') {
            if !suffix.contains('*') {
                return value.ends_with(suffix);
            }
        } else if let Some(prefix) = pattern.strip_suffix('*') {
            if !prefix.contains('*') {
                return value.starts_with(prefix);
            }
        } else if !pattern.contains('*') {
            return value == pattern;
        }
    }
    let regex = format!(
        "^{}$",
        regex::escape(&pattern)
            .replace("\\*", ".*")
            .replace("\\?", ".")
    );
    regex::Regex::new(&regex)
        .map(|r| r.is_match(&value))
        .unwrap_or(false)
}

/// Do not follow symlinks or Windows junctions while modifying a game tree.
pub fn checked_join(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let mut current = root.to_path_buf();
    for component in relative_path(relative)?.components() {
        current.push(component);
        ensure_not_linked(&current)?;
    }
    Ok(current)
}

fn ensure_not_linked(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            #[cfg(windows)]
            let linked = {
                use std::os::windows::fs::MetadataExt;
                meta.file_attributes() & 0x400 != 0
            };
            #[cfg(not(windows))]
            let linked = meta.file_type().is_symlink();
            if linked {
                return Err(io::Error::other(format!(
                    "Ruta enlazada no permitida: {}",
                    path.display()
                )));
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Resolve a relative path under `root` while respecting existing on-disk casing
/// on case-sensitive filesystems (ext4/btrfs) and preserving symlink safety.
pub fn checked_join_case_insensitive(
    root: &Path,
    relative: &str,
) -> io::Result<(PathBuf, String)> {
    let mut current = root.to_path_buf();
    let mut resolved_parts = Vec::new();
    let mut missing_branch = false;

    for component in relative_path(relative)?.components() {
        let comp_str = component.as_os_str().to_string_lossy().to_string();
        if missing_branch {
            current.push(&comp_str);
            resolved_parts.push(comp_str);
            continue;
        }

        let exact = current.join(&comp_str);
        if ensure_not_linked(&exact)? {
            current = exact;
            resolved_parts.push(comp_str);
            continue;
        }

        let mut matched_name: Option<String> = None;
        if current.is_dir() {
            if let Ok(entries) = fs::read_dir(&current) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.eq_ignore_ascii_case(&comp_str) {
                        ensure_not_linked(&entry.path())?;
                        matched_name = Some(name);
                        break;
                    }
                }
            }
        }

        if let Some(actual_name) = matched_name {
            current.push(&actual_name);
            resolved_parts.push(actual_name);
        } else {
            missing_branch = true;
            current.push(&comp_str);
            resolved_parts.push(comp_str);
        }
    }

    Ok((current, resolved_parts.join("/")))
}

/// Convenience helper for resolving an existing directory inside `game_dir`
/// regardless of casing (`Data/PL` vs `data/pl`).
pub fn resolve_dir_case_insensitive(root: &Path, relative: &str) -> PathBuf {
    checked_join_case_insensitive(root, relative)
        .map(|(p, _)| p)
        .unwrap_or_else(|_| root.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_resolution_preserves_existing_casing() {
        let temp = tempfile::tempdir().unwrap();
        let existing = temp.path().join("Data").join("PL");
        fs::create_dir_all(&existing).unwrap();
        fs::write(existing.join("PL000D.DTT"), b"mesh").unwrap();

        let (resolved_dir, rel_dir) =
            checked_join_case_insensitive(temp.path(), "data/pl").unwrap();
        #[cfg(unix)]
        {
            assert_eq!(resolved_dir, existing);
            assert_eq!(rel_dir, "Data/PL");
        }
        #[cfg(windows)]
        {
            assert!(resolved_dir.is_dir());
            assert!(rel_dir.eq_ignore_ascii_case("Data/PL"));
        }

        let (resolved_file, rel_file) =
            checked_join_case_insensitive(temp.path(), "data/pl/pl000d.dtt").unwrap();
        #[cfg(unix)]
        {
            assert_eq!(resolved_file, existing.join("PL000D.DTT"));
            assert_eq!(rel_file, "Data/PL/PL000D.DTT");
        }
        #[cfg(windows)]
        {
            assert!(resolved_file.is_file());
            assert!(rel_file.eq_ignore_ascii_case("Data/PL/PL000D.DTT"));
        }

        let (new_file, rel_new) =
            checked_join_case_insensitive(temp.path(), "data/pl/new_mod.dat").unwrap();
        #[cfg(unix)]
        {
            assert_eq!(new_file, existing.join("new_mod.dat"));
            assert_eq!(rel_new, "Data/PL/new_mod.dat");
        }
        #[cfg(windows)]
        {
            assert_eq!(
                new_file.file_name().and_then(|n| n.to_str()),
                Some("new_mod.dat")
            );
            assert!(rel_new.eq_ignore_ascii_case("Data/PL/new_mod.dat"));
        }
    }

    #[test]
    fn atomic_deploy_links_large_binary_on_same_volume_and_copies_configs() {
        let temp = tempfile::tempdir().unwrap();
        let src_bin = temp.path().join("mod.pak");
        let dst_bin = temp.path().join("game").join("mod.pak");
        let big_payload = vec![0xABu8; 600 * 1024];
        fs::write(&src_bin, &big_payload).unwrap();

        atomic_deploy(&src_bin, &dst_bin).unwrap();
        assert_eq!(fs::read(&dst_bin).unwrap().len(), big_payload.len());

        let src_cfg = temp.path().join("ReShade.ini");
        let dst_cfg = temp.path().join("game").join("ReShade.ini");
        fs::write(&src_cfg, b"[GENERAL]\n").unwrap();
        atomic_deploy(&src_cfg, &dst_cfg).unwrap();
        assert_eq!(fs::read(&dst_cfg).unwrap(), b"[GENERAL]\n");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&src_bin).unwrap().permissions().mode();
            assert_eq!(mode & 0o222, 0, "hardlink source should be read-only");
            // Replacing with a new payload atomically still works over read-only targets
            let replacement = temp.path().join("mod_v2.pak");
            fs::write(&replacement, vec![0xCDu8; 600 * 1024]).unwrap();
            atomic_deploy(&replacement, &dst_bin).unwrap();
            assert_eq!(fs::read(&dst_bin).unwrap()[0], 0xCD);
        }
    }
}
