use super::{backups, catalog::GameCatalog, profiles::GameProfile, storage};
use crate::error::AppError;
use std::path::Path;

pub fn restore_catalog(profile: &GameProfile, name: &str) -> Result<(), AppError> {
    let library = profile.get_library_dir();
    let path = library.join("catalog.json");
    let mut restored: GameCatalog = serde_json::from_slice(&backups::read(&path, name)?)?;
    for (category, mods) in &mut restored.categories {
        if !profile.categories.iter().any(|c| &c.id == category) {
            return Err(AppError::OperationDenied(
                "La copia contiene categorías ajenas al juego".into(),
            ));
        }
        for (mod_name, item) in mods {
            if storage::relative_path(mod_name)?.components().count() != 1
                || item.name != *mod_name
                || item.category != *category
            {
                return Err(AppError::OperationDenied(
                    "Identidad de mod inválida en la copia".into(),
                ));
            }
            // Do not trust absolute paths in an edited/copied snapshot.
            let relative = Path::new(&item.path).strip_prefix(&library).map_err(|_| {
                AppError::OperationDenied(
                    "La copia apunta fuera de la biblioteca de este juego".into(),
                )
            })?;
            let directory = storage::checked_join(&library, &relative.to_string_lossy())?;
            for file in item
                .files
                .iter()
                .chain(item.components.iter().flat_map(|c| &c.files))
                .chain(item.variants.iter().flat_map(|v| &v.files))
            {
                storage::checked_join(&directory, file)?;
            }
            if item
                .components
                .iter()
                .any(|c| !profile.categories.iter().any(|p| p.id == c.category))
            {
                return Err(AppError::OperationDenied(
                    "Componente ajeno al perfil".into(),
                ));
            }
            if let Some(preview) = &item.preview_image {
                let relative = Path::new(preview).strip_prefix(&directory).map_err(|_| {
                    AppError::OperationDenied("Portada fuera de la carpeta del mod".into())
                })?;
                storage::checked_join(&directory, &relative.to_string_lossy())?;
            }
        }
    }
    restored.validate_and_update_orphans_with_lib(Some(&library));
    restored.save(&path)?;
    Ok(())
}

pub fn restore_profiles(base: &Path, name: &str) -> Result<Vec<GameProfile>, AppError> {
    let path = base.join("profiles.json");
    let mut profiles: Vec<GameProfile> = serde_json::from_slice(&backups::read(&path, name)?)?;
    let mut ids = std::collections::HashSet::new();
    for profile in &mut profiles {
        if storage::relative_path(&profile.id)?.components().count() != 1
            || !ids.insert(profile.id.clone())
        {
            return Err(AppError::OperationDenied(
                "Identificador de juego inválido o repetido".into(),
            ));
        }
        profile.library_path = base
            .join("library")
            .join(&profile.id)
            .to_string_lossy()
            .into_owned();
        for category in &profile.categories {
            if storage::relative_path(&category.id)?.components().count() != 1 {
                return Err(AppError::OperationDenied("Categoría inválida".into()));
            }
            if !category.target_dir.is_empty() {
                storage::relative_path(&category.target_dir)?;
            }
        }
        for target in &profile.safe_reset_targets {
            storage::relative_path(target)?;
        }
        profile.update_installed_status();
    }
    super::profiles::save_profiles(base, &profiles)?;
    Ok(profiles)
}
