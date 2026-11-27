use crate::error::AppError;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageFormat, ImageReader, Limits};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::Command,
};

pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_DIMENSION: u32 = 8192;

/// Bound both the compressed input and the decoded allocation before accepting an image.
pub fn normalize(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(AppError::Custom(
            "La imagen debe ocupar entre 1 byte y 20 MiB".into(),
        ));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if !matches!(
        reader.format(),
        Some(
            ImageFormat::Png
                | ImageFormat::Jpeg
                | ImageFormat::WebP
                | ImageFormat::Gif
                | ImageFormat::Bmp
        )
    ) {
        return Err(AppError::Custom(
            "Formato no compatible. Usa PNG, JPEG, WebP, GIF o BMP".into(),
        ));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| AppError::Custom(format!("Imagen dañada o formato no compatible: {e}")))?;
    let mut output = Cursor::new(Vec::new());
    let image = if image.width() > 1920 || image.height() > 1920 {
        image.thumbnail(1920, 1920)
    } else {
        image
    };
    image
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|e| AppError::Custom(format!("No se pudo convertir la portada: {e}")))?;
    Ok(output.into_inner())
}

pub fn read(path: &Path) -> Result<Vec<u8>, AppError> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Custom("La imagen supera 20 MiB".into()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    normalize(&bytes)
}

pub fn from_base64(input: &str) -> Result<Vec<u8>, AppError> {
    if input.len() as u64 > MAX_IMAGE_BYTES * 4 / 3 + 128 {
        return Err(AppError::Custom("La imagen supera 20 MiB".into()));
    }
    let raw = input
        .split_once(";base64,")
        .map(|(_, data)| data)
        .unwrap_or(input);
    let bytes = STANDARD
        .decode(raw.trim())
        .map_err(|_| AppError::Custom("Base64 de imagen inválido".into()))?;
    normalize(&bytes)
}

pub fn data_url(path: &Path) -> Result<String, AppError> {
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(read(path)?)
    ))
}

/// Cache a validated PNG, migrating the old extension-only JPEG cache when possible.
pub fn cache_steam_cover(
    library: &Path,
    app_id: u64,
) -> Result<Option<std::path::PathBuf>, AppError> {
    let target = library.join("cover.png");
    if target.is_file() && read(&target).is_ok() {
        return Ok(Some(target));
    }
    let mut candidates = vec![library.join("cover.jpg")];
    if let Some(root) = super::steam_detector::SteamDetector::get_steam_install_path() {
        if let Some(local) =
            super::steam_detector::SteamDetector::get_local_steam_image(&root, app_id)
        {
            candidates.push(local);
        }
    }
    for path in candidates {
        if let Ok(bytes) = read(&path) {
            super::storage::atomic_write(&target, &bytes)?;
            return Ok(Some(target));
        }
    }
    Ok(None)
}

pub fn jpeg(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    let normalized = normalize(bytes)?;
    let image =
        image::load_from_memory(&normalized).map_err(|e| AppError::Custom(e.to_string()))?;
    let mut output = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image.to_rgb8())
        .write_to(&mut output, ImageFormat::Jpeg)
        .map_err(|e| AppError::Custom(e.to_string()))?;
    Ok(output.into_inner())
}

pub fn clipboard() -> Result<Vec<u8>, AppError> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| AppError::Custom(format!("No se pudo abrir el portapapeles: {e}")))?;
    let image = clipboard.get_image().map_err(|e| AppError::Custom(format!("No hay una imagen compatible en el portapapeles: {e}. Copia una captura y vuelve a intentar.")))?;
    if image.width > MAX_DIMENSION as usize
        || image.height > MAX_DIMENSION as usize
        || image.bytes.len() > 128 * 1024 * 1024
    {
        return Err(AppError::Custom(
            "La imagen del portapapeles supera los límites de resolución o memoria".into(),
        ));
    }
    let image = image::RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.bytes.into_owned(),
    )
    .ok_or_else(|| AppError::Custom("Datos de imagen de portapapeles inválidos".into()))?;
    let mut bytes = Cursor::new(Vec::new());
    let image = image::DynamicImage::ImageRgba8(image);
    let image = if image.width() > 1920 || image.height() > 1920 {
        image.thumbnail(1920, 1920)
    } else {
        image
    };
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|e| AppError::Custom(e.to_string()))?;
    Ok(bytes.into_inner())
}

pub fn store(
    profile: &super::profiles::GameProfile,
    category: &str,
    name: &str,
    bytes: &[u8],
) -> Result<super::catalog::ModItem, AppError> {
    let bytes = normalize(bytes)?;
    let catalog_path = profile.get_library_dir().join("catalog.json");
    let mut catalog = super::catalog::GameCatalog::load_or_create(&catalog_path)?;
    let item = catalog
        .get_mod_mut(category, name)
        .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
    let library = profile.get_library_dir();
    let relative = Path::new(&item.path).strip_prefix(&library).map_err(|_| {
        AppError::OperationDenied("La portada debe guardarse en la biblioteca del juego".into())
    })?;
    let directory = super::storage::checked_join(&library, &relative.to_string_lossy())?;
    std::fs::create_dir_all(&directory)?;
    let target = super::storage::checked_join(&directory, "preview.png")?;
    let previous = match std::fs::read(&target) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    super::storage::atomic_write(&target, &bytes)?;
    item.preview_image = Some(target.to_string_lossy().into_owned());
    let target_str = target.to_string_lossy().into_owned();
    if !item.preview_images.contains(&target_str) {
        item.preview_images.insert(0, target_str);
    }
    item.preview_hidden = false;
    item.preview_revision = item.preview_revision.saturating_add(1);
    let updated = item.clone();
    if let Err(error) = catalog.save(&catalog_path) {
        if let Some(previous) = previous {
            super::storage::atomic_write(&target, &previous)?;
        } else {
            std::fs::remove_file(&target)?;
        }
        return Err(error.into());
    }
    Ok(updated)
}

pub fn add_gallery_image(
    profile: &super::profiles::GameProfile,
    category: &str,
    name: &str,
    bytes: &[u8],
) -> Result<super::catalog::ModItem, AppError> {
    let bytes = normalize(bytes)?;
    let library = profile.get_library_dir();
    let catalog_path = library.join("catalog.json");
    let mut catalog = super::catalog::GameCatalog::load_or_create(&catalog_path)?;
    let item = catalog
        .get_mod_mut(category, name)
        .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
    let relative = Path::new(&item.path).strip_prefix(&library).map_err(|_| {
        AppError::OperationDenied("La captura debe guardarse en la biblioteca del juego".into())
    })?;
    let directory = super::storage::checked_join(&library, &relative.to_string_lossy())?;
    std::fs::create_dir_all(&directory)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let target = super::storage::checked_join(&directory, &format!("gallery_{stamp}.png"))?;
    super::storage::atomic_write(&target, &bytes)?;
    let target_str = target.to_string_lossy().into_owned();
    if !item.preview_images.contains(&target_str) {
        item.preview_images.push(target_str.clone());
    }
    if item.preview_image.is_none() || item.preview_hidden {
        item.preview_image = Some(target_str);
        item.preview_hidden = false;
    }
    item.preview_revision = item.preview_revision.saturating_add(1);
    let updated = item.clone();
    catalog.save(&catalog_path)?;
    Ok(updated)
}

pub fn set_active_preview(
    profile: &super::profiles::GameProfile,
    category: &str,
    name: &str,
    image_path: &str,
) -> Result<super::catalog::ModItem, AppError> {
    let library = profile.get_library_dir();
    let catalog_path = library.join("catalog.json");
    let mut catalog = super::catalog::GameCatalog::load_or_create(&catalog_path)?;
    let item = catalog
        .get_mod_mut(category, name)
        .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
    let mod_dir = Path::new(&item.path);
    let candidate = Path::new(image_path);
    if !candidate.is_file() || !candidate.starts_with(mod_dir) {
        return Err(AppError::OperationDenied(
            "La imagen seleccionada no pertenece a este mod".into(),
        ));
    }
    let candidate_str = candidate.to_string_lossy().into_owned();
    if !item.preview_images.contains(&candidate_str) {
        item.preview_images.push(candidate_str.clone());
    }
    item.preview_image = Some(candidate_str);
    item.preview_hidden = false;
    item.preview_revision = item.preview_revision.saturating_add(1);
    let updated = item.clone();
    catalog.save(&catalog_path)?;
    Ok(updated)
}

pub fn store_component_preview(
    profile: &super::profiles::GameProfile,
    category: &str,
    name: &str,
    component_id: &str,
    bytes: &[u8],
) -> Result<super::catalog::ModItem, AppError> {
    let bytes = normalize(bytes)?;
    let library = profile.get_library_dir();
    let catalog_path = library.join("catalog.json");
    let mut catalog = super::catalog::GameCatalog::load_or_create(&catalog_path)?;
    let item = catalog
        .get_mod_mut(category, name)
        .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
    let relative = Path::new(&item.path).strip_prefix(&library).map_err(|_| {
        AppError::OperationDenied("La portada debe guardarse en la biblioteca del juego".into())
    })?;
    let directory = super::storage::checked_join(&library, &relative.to_string_lossy())?;
    std::fs::create_dir_all(&directory)?;
    let safe_comp: String = component_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let target = super::storage::checked_join(&directory, &format!("preview_{safe_comp}.png"))?;
    super::storage::atomic_write(&target, &bytes)?;
    let target_str = target.to_string_lossy().into_owned();
    let comp = item
        .components
        .iter_mut()
        .find(|c| c.id == component_id)
        .ok_or_else(|| AppError::NotFound(format!("Paquete '{component_id}' no encontrado")))?;
    comp.preview_image = Some(target_str.clone());
    if !item.preview_images.contains(&target_str) {
        item.preview_images.push(target_str);
    }
    item.preview_revision = item.preview_revision.saturating_add(1);
    let updated = item.clone();
    catalog.save(&catalog_path)?;
    Ok(updated)
}

pub fn remove(
    profile: &super::profiles::GameProfile,
    category: &str,
    name: &str,
) -> Result<super::catalog::ModItem, AppError> {
    let library = profile.get_library_dir();
    let catalog_path = library.join("catalog.json");
    let mut catalog = super::catalog::GameCatalog::load_or_create(&catalog_path)?;
    let item = catalog
        .get_mod_mut(category, name)
        .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
    let mut removed = None;
    let mut staging = None;
    if let Some(preview) = &item.preview_image {
        let relative_directory = Path::new(&item.path).strip_prefix(&library).map_err(|_| {
            AppError::OperationDenied("Mod fuera de la biblioteca del juego".into())
        })?;
        let directory =
            super::storage::checked_join(&library, &relative_directory.to_string_lossy())?;
        let relative = Path::new(preview)
            .strip_prefix(&directory)
            .map_err(|_| AppError::OperationDenied("Portada fuera de la carpeta del mod".into()))?;
        let path = super::storage::checked_join(&directory, &relative.to_string_lossy())?;
        if path.exists() {
            let temp = tempfile::tempdir_in(&directory)?;
            let backup = temp.path().join("previous-image");
            std::fs::rename(&path, &backup)?;
            removed = Some((path, backup));
            staging = Some(temp);
        }
        let relative = relative.to_string_lossy().replace('\\', "/");
        item.files
            .retain(|file| file.replace('\\', "/") != relative);
    }
    item.preview_image = None;
    item.preview_hidden = true;
    item.preview_revision = item.preview_revision.saturating_add(1);
    let updated = item.clone();
    if let Err(error) = catalog.save(&catalog_path) {
        if let Some((original, backup)) = removed {
            if let Err(rollback) = std::fs::rename(&backup, &original) {
                let recovery = staging.take().expect("staged image").keep();
                return Err(AppError::Custom(format!(
                    "{error}. No se pudo recuperar la portada: {rollback}. Copia conservada en {}",
                    recovery.display()
                )));
            }
        }
        return Err(error.into());
    }
    Ok(updated)
}

#[derive(Debug, Clone, Default)]
pub struct CachedGameImages {
    pub icon: Option<PathBuf>,
    pub capsule: Option<PathBuf>,
    pub cover: Option<PathBuf>,
    pub has_custom_cover: bool,
}

/// Directorio aislado de caché visual por juego dentro de `app_data_dir()/cache/games/<game_id>`.
pub fn game_cache_dir(app_data_root: &Path, game_id: &str) -> Result<PathBuf, AppError> {
    let base = app_data_root.join("cache").join("games");
    Ok(super::storage::checked_join(&base, game_id)?)
}

/// Devuelve las rutas cacheadas en disco (`icon` cuadrado, `capsule` 600x900 y `cover` portada) para un juego.
pub fn cached_game_images(app_data_root: &Path, game_id: &str) -> CachedGameImages {
    let Ok(dir) = game_cache_dir(app_data_root, game_id) else {
        return CachedGameImages::default();
    };
    let custom_cover = dir.join("custom_cover.png");
    let has_custom_cover = custom_cover.is_file();
    let cover = if has_custom_cover {
        Some(custom_cover)
    } else {
        ["cover.png", "cover.jpg"]
            .into_iter()
            .map(|name| dir.join(name))
            .find(|p| p.is_file())
    };
    let capsule = ["capsule.png", "capsule.jpg"]
        .into_iter()
        .map(|name| dir.join(name))
        .find(|p| p.is_file());
    let icon = ["icon.png", "icon.jpg"]
        .into_iter()
        .map(|name| dir.join(name))
        .find(|p| p.is_file());
    CachedGameImages {
        icon,
        capsule,
        cover,
        has_custom_cover,
    }
}

/// Guarda una portada personalizada validada como PNG en `cache/games/<game_id>/custom_cover.png`.
pub fn store_game_cover(
    app_data_root: &Path,
    game_id: &str,
    source_path: &Path,
) -> Result<PathBuf, AppError> {
    let bytes = read(source_path)?;
    let dir = game_cache_dir(app_data_root, game_id)?;
    std::fs::create_dir_all(&dir)?;
    let target = dir.join("custom_cover.png");
    super::storage::atomic_write(&target, &bytes)?;
    Ok(target)
}

/// Elimina la portada personalizada de un juego (y la portada heredada si `clear_steam_cache` es true).
pub fn remove_game_cover(
    app_data_root: &Path,
    game_id: &str,
    clear_steam_cache: bool,
) -> Result<bool, AppError> {
    let dir = game_cache_dir(app_data_root, game_id)?;
    let mut removed = false;
    let mut targets = vec![dir.join("custom_cover.png")];
    if clear_steam_cache {
        targets.push(dir.join("cover.png"));
        targets.push(dir.join("cover.jpg"));
    }
    for path in targets {
        if path.is_file() {
            std::fs::remove_file(&path)?;
            removed = true;
        }
    }
    Ok(removed)
}

fn try_download_image_curl(url: &str, dir: &Path) -> Option<Vec<u8>> {
    let temp_dir = tempfile::tempdir_in(dir).ok()?;
    let tmp_file = temp_dir.path().join("download.img");
    let status = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "3",
            "--max-time",
            "8",
            "--max-filesize",
            "10485760",
            "--output",
        ])
        .arg(&tmp_file)
        .arg("--")
        .arg(url)
        .status()
        .ok()?;
    if !status.success() || !tmp_file.is_file() {
        return None;
    }
    read(&tmp_file).ok()
}

/// Resuelve y cachea icono, cápsula y portada desde Steam local, con descarga única opcional por `curl`.
pub fn cache_game_images_from_steam(
    app_data_root: &Path,
    game_id: &str,
    app_id: u64,
    allow_download: bool,
) -> CachedGameImages {
    let existing = cached_game_images(app_data_root, game_id);
    if existing.icon.is_some() && existing.capsule.is_some() && existing.cover.is_some() {
        return existing;
    }
    let Ok(dir) = game_cache_dir(app_data_root, game_id) else {
        return existing;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return existing;
    }

    let local = super::steam_detector::SteamDetector::find_local_steam_images_anywhere(app_id);

    let icon_target = dir.join("icon.png");
    if !icon_target.is_file() {
        if let Some(local_icon) = local.icon {
            if let Ok(bytes) = read(&local_icon) {
                let _ = super::storage::atomic_write(&icon_target, &bytes);
            }
        }
    }

    let capsule_target = dir.join("capsule.png");
    if !capsule_target.is_file() {
        let mut stored_capsule = false;
        if let Some(local_capsule) = local.capsule {
            if let Ok(bytes) = read(&local_capsule) {
                stored_capsule = super::storage::atomic_write(&capsule_target, &bytes).is_ok();
            }
        }
        if !stored_capsule && allow_download && !icon_target.is_file() {
            let urls = [
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"
                ),
                format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg"
                ),
            ];
            for url in urls {
                if let Some(bytes) = try_download_image_curl(&url, &dir) {
                    if super::storage::atomic_write(&capsule_target, &bytes).is_ok() {
                        break;
                    }
                }
            }
        }
    }

    let cover_target = dir.join("cover.png");
    if !cover_target.is_file() && !dir.join("custom_cover.png").is_file() {
        let mut stored_cover = false;
        if let Some(local_cover) = local.cover {
            if let Ok(bytes) = read(&local_cover) {
                stored_cover = super::storage::atomic_write(&cover_target, &bytes).is_ok();
            }
        }
        if !stored_cover && allow_download {
            let urls = [
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
                ),
                format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg"
                ),
            ];
            for url in urls {
                if let Some(bytes) = try_download_image_curl(&url, &dir) {
                    if super::storage::atomic_write(&cover_target, &bytes).is_ok() {
                        break;
                    }
                }
            }
        }
    }

    cached_game_images(app_data_root, game_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn custom_cover_overrides_and_removes_cleanly() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("source.png");
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(4, 4, Rgba([20, 120, 220, 255]));
        img.save(&src).unwrap();

        let dir = game_cache_dir(root.path(), "nier_automata").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let steam_cover = dir.join("cover.png");
        std::fs::copy(&src, &steam_cover).unwrap();

        let custom = store_game_cover(root.path(), "nier_automata", &src).unwrap();
        let state = cached_game_images(root.path(), "nier_automata");
        assert!(state.has_custom_cover);
        assert_eq!(state.cover, Some(custom));

        let removed = remove_game_cover(root.path(), "nier_automata", false).unwrap();
        assert!(removed);
        let restored = cached_game_images(root.path(), "nier_automata");
        assert!(!restored.has_custom_cover);
        assert_eq!(restored.cover, Some(steam_cover));
    }
}
