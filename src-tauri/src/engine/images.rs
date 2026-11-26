use crate::error::AppError;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageFormat, ImageReader, Limits};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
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
