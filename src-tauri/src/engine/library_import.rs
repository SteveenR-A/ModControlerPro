use super::{catalog::GameCatalog, profiles::GameProfile, storage};
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct LibraryImportReport {
    pub imported: usize,
    pub skipped: usize,
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
}

/// Import only the selected game's library. Never trust absolute paths from another OS,
/// copy deployment records, overwrite an existing mod, or modify the source/game tree.
pub fn import_library(
    source_data: &Path,
    profile: &GameProfile,
) -> Result<LibraryImportReport, AppError> {
    let game_id = storage::relative_path(&profile.id)?;
    if game_id.components().count() != 1 {
        return Err(AppError::OperationDenied("ID de juego inválido".into()));
    }
    let source_library = storage::checked_join(source_data, &format!("library/{}", profile.id))?;
    let catalog_path = storage::checked_join(&source_library, "catalog.json")?;
    if !catalog_path.is_file() {
        return Err(AppError::NotFound(format!(
            "No hay catálogo de {} en la carpeta seleccionada",
            profile.name
        )));
    }
    let source = GameCatalog::load_or_create(&catalog_path)?;
    let library = profile.get_library_dir();
    fs::create_dir_all(&library)?;
    if fs::canonicalize(&source_library)? == fs::canonicalize(&library)? {
        return Err(AppError::OperationDenied(
            "Selecciona la biblioteca anterior, distinta de la actual".into(),
        ));
    }
    let destination_catalog = storage::checked_join(&library, "catalog.json")?;
    let mut destination = GameCatalog::load_or_create(&destination_catalog)?;
    let staging = tempfile::tempdir_in(&library)?;
    let mut report = LibraryImportReport::default();
    let mut pending = Vec::<(PathBuf, PathBuf)>::new();
    for (category, mods) in source.categories {
        for (name, mut item) in mods {
            if !profile.categories.iter().any(|c| c.id == category)
                || item
                    .components
                    .iter()
                    .any(|c| !profile.categories.iter().any(|p| p.id == c.category))
                || destination
                    .categories
                    .get(&category)
                    .is_some_and(|mods| mods.contains_key(&name))
            {
                report.skipped += 1;
                continue;
            }
            for value in [&category, &name] {
                if storage::relative_path(value)?.components().count() != 1 {
                    return Err(AppError::OperationDenied(
                        "Nombre de mod o categoría inválido".into(),
                    ));
                }
            }
            for file in item
                .files
                .iter()
                .chain(item.components.iter().flat_map(|c| &c.files))
                .chain(item.variants.iter().flat_map(|v| &v.files))
            {
                storage::relative_path(file)?;
            }
            let relative = format!("{category}/{name}");
            let target = storage::checked_join(&library, &relative)?;
            if target.exists() {
                report.skipped += 1;
                continue;
            }
            // Resolve the portable suffix of the old Windows path within this game's library.
            let old = item.path.replace('\\', "/");
            let marker = format!("/library/{}/", profile.id);
            let suffix = old
                .to_lowercase()
                .find(&marker.to_lowercase())
                .map(|index| &old[index + marker.len()..]);
            let mut candidates = vec![relative.clone()];
            if let Some(suffix) = suffix {
                candidates.insert(0, suffix.to_string());
            }
            let mut source_mod = None;
            for candidate in candidates {
                let path = storage::checked_join(&source_library, &candidate)?;
                if path.is_dir() {
                    source_mod = Some(path);
                    break;
                }
            }
            let Some(source_mod) = source_mod else {
                report.missing.push(format!("{category}/{name}"));
                continue;
            };
            if !item.has_library_files(&source_mod) {
                report.missing.push(format!("{category}/{name}"));
                continue;
            }
            let staged = staging.path().join(&relative);
            fs::create_dir_all(&staged)?;
            for entry in walkdir::WalkDir::new(&source_mod).follow_links(false) {
                let entry = entry.map_err(|e| AppError::Io(std::io::Error::other(e)))?;
                let relative_file = entry
                    .path()
                    .strip_prefix(&source_mod)
                    .map_err(|e| AppError::Custom(e.to_string()))?;
                if relative_file.as_os_str().is_empty() {
                    continue;
                }
                let checked = storage::checked_join(&source_mod, &relative_file.to_string_lossy())?;
                let output = staged.join(relative_file);
                if entry.file_type().is_dir() {
                    fs::create_dir_all(&output)?;
                } else if entry.file_type().is_file() {
                    storage::atomic_copy(&checked, &output)?;
                } else {
                    return Err(AppError::OperationDenied(
                        "La biblioteca contiene enlaces o archivos especiales".into(),
                    ));
                }
            }
            // Installed flags/backups from Windows are not authority over the Linux game.
            item.name = name;
            item.category = category.clone();
            item.path = target.to_string_lossy().into_owned();
            item.is_active = false;
            item.is_adopted = false;
            item.is_orphaned = false;
            item.quarantine_path = None;
            item.source_archive = None;
            for component in &mut item.components {
                component.is_active = false;
            }
            item.preview_image = if item.preview_hidden {
                None
            } else {
                GameCatalog::detect_preview_image(&staged)
            }
            .and_then(|image| {
                Path::new(&image)
                    .strip_prefix(&staged)
                    .ok()
                    .map(|relative| target.join(relative).to_string_lossy().into_owned())
            });
            item.size_bytes = GameCatalog::calculate_dir_size(&staged);
            if let Some(preview) = item.preview_image.as_ref() {
                if let Ok(relative) = Path::new(preview).strip_prefix(&target) {
                    if let Err(error) = super::images::read(&staged.join(relative)) {
                        report.warnings.push(format!(
                            "{category}/{}: portada no válida ({error})",
                            item.name
                        ));
                    }
                }
            }
            destination.add_or_update(item);
            pending.push((staged, target));
            report.imported += 1;
        }
    }
    let mut committed = Vec::new();
    let result = (|| -> Result<(), AppError> {
        for (staged, target) in &pending {
            fs::create_dir_all(target.parent().unwrap())?;
            fs::rename(staged, target)?;
            committed.push(target.clone());
        }
        if !pending.is_empty() {
            destination.save(&destination_catalog)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        for target in committed {
            let _ = fs::remove_dir_all(target);
        }
        return Err(error);
    }
    Ok(report)
}
