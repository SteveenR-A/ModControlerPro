use std::path::{Path, PathBuf};
use std::process::Command;

pub fn is_hyprland(desktop: &str, instance: &str) -> bool {
    !instance.is_empty()
        || desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("Hyprland"))
}

pub fn app_data_dir() -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let base = base.filter(|p| p.is_absolute()).ok_or_else(|| {
        std::io::Error::other("No se pudo determinar el directorio de datos del usuario")
    })?;
    Ok(base.join("ModControlerPro"))
}

pub fn open_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut command = Command::new("explorer");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    command.arg(path).spawn()?;
    Ok(())
}

pub fn launch_steam(app_id: u32) -> std::io::Result<()> {
    let url = format!("steam://rungameid/{app_id}");
    #[cfg(windows)]
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()?;
    #[cfg(target_os = "linux")]
    Command::new("xdg-open").arg(&url).spawn()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg(&url).spawn()?;
    Ok(())
}

pub fn open_url(url: &str) -> std::io::Result<()> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Solo se permiten enlaces http:// o https://",
        ));
    }
    #[cfg(windows)]
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", trimmed])
        .spawn()?;
    #[cfg(target_os = "linux")]
    Command::new("xdg-open").arg(trimmed).spawn()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg(trimmed).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_url_rejects_non_http_schemes() {
        for bad in ["", "   ", "file:///etc/passwd", "javascript:alert(1)", "ftp://example.com"] {
            let err = open_url(bad).expect_err("expected non-http(s) URL to be rejected");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        }
    }
}
