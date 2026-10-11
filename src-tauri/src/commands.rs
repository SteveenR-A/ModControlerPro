use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tauri::State;

use crate::engine::adoption::{AdoptionEngine, UntrackedModGroup};
use crate::engine::catalog::{GameCatalog, ModItem};
use crate::engine::detector::{ModDetector, ModProposal};
use crate::engine::extractor::Extractor;
use crate::engine::game_state::{GameStateManager, GameStateResponse};
use crate::engine::hash_cache::HashCache;
use crate::engine::installer::{InstallResult, ModInstaller};
use crate::engine::migration::{MigrationReport, PythonMigration};
use crate::engine::profiles::{load_profiles, save_profiles, GameCategory, GameProfile};
use crate::engine::repair::{GameRepairSummary, ModRepairEngine, ModRepairResult};
use crate::engine::steam_detector::{SteamDetector, SteamGameDetected};
use crate::engine::vortex::{VortexBridge, VortexDownloadItem};
use crate::error::AppError;
use serde::{Deserialize, Serialize};

pub struct AppState {
    pub base_dir: PathBuf,
    pub profiles: Mutex<Vec<GameProfile>>,
    pub hash_cache: HashCache,
    pub watcher: Mutex<Option<crate::engine::watcher::ModWatcher>>,
    catalog_locks: Mutex<std::collections::HashMap<String, Arc<Mutex<()>>>>,
}

impl AppState {
    pub fn new(base_dir: PathBuf) -> Self {
        let hash_cache_path = base_dir.join("cache").join("hash_cache.json");
        let hash_cache = HashCache::new(hash_cache_path);
        let profiles = load_profiles(&base_dir);
        Self {
            base_dir,
            profiles: Mutex::new(profiles),
            hash_cache,
            watcher: Mutex::new(None),
            catalog_locks: Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn catalog_lock(&self, game_id: &str) -> Result<Arc<Mutex<()>>, AppError> {
        let mut locks = self
            .catalog_locks
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        Ok(locks.entry(game_id.into()).or_default().clone())
    }

    pub fn get_profile(&self, game_id: &str) -> Option<GameProfile> {
        let guard = self.profiles.lock().ok()?;
        guard.iter().find(|p| p.id == game_id).cloned()
    }

    pub fn get_catalog_path(&self, profile: &GameProfile) -> PathBuf {
        profile.get_library_dir().join("catalog.json")
    }
}

#[tauri::command]
pub async fn get_games(state: State<'_, Arc<AppState>>) -> Result<Vec<GameProfile>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        for p in guard.iter_mut() {
            p.update_installed_status();
        }
        if let Some(watcher) = state
            .watcher
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?
            .as_ref()
        {
            watcher.update_paths(&guard);
        }
        Ok(guard.clone())
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn get_catalog(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameCatalog, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;
        catalog.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
        catalog.reconcile_active_state(&profile, &state.hash_cache);
        Ok(catalog)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn get_game_state(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameStateResponse, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;
        catalog.reconcile_active_state(&profile, &state.hash_cache);
        Ok(GameStateManager::get_state(
            &profile,
            &catalog,
            &state.hash_cache,
        ))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn analyze_archive(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    archive_path: String,
) -> Result<ModProposal, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let p = PathBuf::from(&archive_path);
        if !p.exists() {
            return Err(AppError::NotFound(format!(
                "Archivo no encontrado: {}",
                archive_path
            )));
        }
        let entries = Extractor::list_archive_entries(&p)?;
        let proposal = ModDetector::analyze_entries(&entries, &profile, &archive_path);
        Ok(proposal)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn install_proposal(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    proposal: ModProposal,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let name = crate::engine::storage::relative_path(&proposal.clean_name)?;
        if name.components().count() != 1
            || !profile
                .categories
                .iter()
                .any(|c| c.id == proposal.primary_category)
        {
            return Err(AppError::Custom(
                "Nombre o categoría de mod inválidos".into(),
            ));
        }
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        catalog.reconcile_active_state(&profile, &state.hash_cache);
        let archive_path = PathBuf::from(&proposal.archive_path);
        let archive_filename = archive_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");

        // 1. Buscar si ya existe este mod en el catálogo para actualizarlo en lugar de crear una nueva tarjeta
        let mut existing_found: Option<(String, String, ModItem)> = None;
        for (cat_name, mods) in &catalog.categories {
            for (m_name, item) in mods {
                let matches_name = m_name.eq_ignore_ascii_case(&proposal.clean_name);
                let matches_source = if let Some(ref src) = item.source_archive {
                    src == &proposal.archive_path
                        || (!archive_filename.is_empty()
                            && Path::new(src).file_name().and_then(|s| s.to_str())
                                == Some(archive_filename))
                } else {
                    false
                };

                if matches_name || matches_source {
                    existing_found = Some((cat_name.clone(), m_name.clone(), item.clone()));
                    break;
                }
            }
            if existing_found.is_some() {
                break;
            }
        }

        let is_update = existing_found.is_some();
        let mut was_active = false;
        let mut old_preview = None;
        let mut active_variant = proposal.variants.first().map(|v| v.id.clone());

        let dest_mod_dir = if let Some((old_cat, old_name, old_item)) = existing_found {
            was_active = old_item.is_active;
            old_preview = old_item.preview_image.clone();
            if was_active && Path::new(&old_item.path).exists() {
                ModInstaller::activate_mod(&profile, &catalog, &old_cat, &old_name)?;
                if old_cat != proposal.primary_category || old_name != proposal.clean_name {
                    ModInstaller::deactivate_mod(&profile, &catalog, &old_cat, &old_name)?;
                }
            }
            if let Some(old_variant) = old_item
                .active_variant_id
                .as_ref()
                .and_then(|id| old_item.variants.iter().find(|v| &v.id == id))
            {
                active_variant = proposal
                    .variants
                    .iter()
                    .find(|v| v.name == old_variant.name)
                    .map(|v| v.id.clone())
                    .or(active_variant);
            }

            // Si cambió de categoría o de nombre, remover la entrada vieja para evitar tarjetas duplicadas
            if old_cat != proposal.primary_category || old_name != proposal.clean_name {
                if let Some(old_cat_mods) = catalog.categories.get_mut(&old_cat) {
                    old_cat_mods.remove(&old_name);
                }
            }

            let existing_dir = PathBuf::from(&old_item.path);
            if existing_dir.exists() {
                existing_dir
            } else {
                profile
                    .get_library_dir()
                    .join(&proposal.primary_category)
                    .join(&proposal.clean_name)
            }
        } else {
            profile
                .get_library_dir()
                .join(&proposal.primary_category)
                .join(&proposal.clean_name)
        };

        fs::create_dir_all(&dest_mod_dir)?;

        let extracted_files =
            Extractor::extract_archive(&archive_path, &dest_mod_dir, &proposal.file_mappings)?;
        let file_names: Vec<String> = extracted_files
            .iter()
            .filter_map(|f| {
                f.strip_prefix(&dest_mod_dir)
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
            })
            .collect();

        let preview_image = GameCatalog::detect_preview_image(&dest_mod_dir).or(old_preview);
        let mod_item = ModItem {
            name: proposal.clean_name.clone(),
            category: proposal.primary_category.clone(),
            files: file_names,
            source_archive: Some(proposal.archive_path.clone()),
            path: dest_mod_dir.to_string_lossy().to_string(),
            is_active: was_active,
            is_orphaned: false,
            size_bytes: fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0),
            is_adopted: false,
            quarantine_path: None,
            preview_image,
            components: proposal.components.clone(),
            variants: proposal.variants.clone(),
            active_variant_id: active_variant,
        };

        catalog.add_or_update(mod_item);
        catalog.save(&cat_path)?;

        // Si el mod ya estaba activo en el juego, volver a desplegar los archivos actualizados
        if was_active {
            ModInstaller::activate_mod(
                &profile,
                &catalog,
                &proposal.primary_category,
                &proposal.clean_name,
            )?;
        }

        let msg = if is_update {
            format!(
                "Mod '{}' actualizado exitosamente (archivos renovados en la misma tarjeta).",
                proposal.clean_name
            )
        } else {
            format!(
                "Mod '{}' importado exitosamente a [{}]",
                proposal.clean_name, proposal.primary_category
            )
        };

        Ok(InstallResult {
            success: true,
            message: msg,
            files_affected: proposal.file_mappings.len(),
            is_vortex_link_overwritten: false,
        })
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn activate_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        if let Some(item) = catalog.get_mod_mut(&category, &mod_name) {
            for component in &mut item.components {
                component.is_active = true;
            }
        }
        let res = ModInstaller::activate_mod(&profile, &catalog, &category, &mod_name)?;

        // Actualizar el estado de activación en el catálogo para consistencia inmediata
        let is_slot_based = profile
            .categories
            .iter()
            .find(|c| c.id == category)
            .map(|c| c.slot_based)
            .unwrap_or(true);

        if let Some(cat_mods) = catalog.categories.get_mut(&category) {
            if is_slot_based {
                // En categorías de slot único (ej: 2B, A2, 9S, ReShade), desactivar todos los demás mods para evitar conflictos
                for item in cat_mods.values_mut() {
                    let matches = item.name == mod_name;
                    item.is_active = matches;
                    for c in &mut item.components {
                        c.is_active = matches;
                    }
                }
            } else if let Some(item) = cat_mods.get_mut(&mod_name) {
                item.is_active = true;
                for c in &mut item.components {
                    c.is_active = true;
                }
            }
        }
        catalog.save(&cat_path)?;

        Ok(res)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn deactivate_category(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let res = ModInstaller::deactivate_category(&profile, &category)?;

        if let Some(cat_mods) = catalog.categories.get_mut(&category) {
            for item in cat_mods.values_mut() {
                item.is_active = false;
                for c in &mut item.components {
                    c.is_active = false;
                }
            }
        }
        catalog.save(&cat_path)?;

        Ok(res)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn deactivate_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let res = ModInstaller::deactivate_mod(&profile, &catalog, &category, &mod_name)?;

        if let Some(cat_mods) = catalog.categories.get_mut(&category) {
            if let Some(item) = cat_mods.get_mut(&mod_name) {
                item.is_active = false;
                for c in &mut item.components {
                    c.is_active = false;
                }
            }
        }
        catalog.save(&cat_path)?;

        Ok(res)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn toggle_mod_component(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    component_id: String,
) -> Result<ModItem, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        ModInstaller::ensure_game_not_running(&profile)?;
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let mod_item = catalog
            .get_mod_mut(&category, &mod_name)
            .ok_or_else(|| AppError::NotFound(format!("Mod '{}' no encontrado", mod_name)))?;

        let comp = mod_item
            .components
            .iter_mut()
            .find(|c| c.id == component_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Componente '{}' no encontrado", component_id))
            })?;
        comp.is_active = !comp.is_active;
        mod_item.is_active = mod_item.components.iter().any(|c| c.is_active);
        let cloned = mod_item.clone();
        if cloned.is_active {
            ModInstaller::activate_mod(&profile, &catalog, &category, &mod_name)?;
        } else {
            ModInstaller::deactivate_mod(&profile, &catalog, &category, &mod_name)?;
        }
        catalog.save(&cat_path)?;

        Ok(cloned)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn set_mod_variant(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    variant_id: String,
) -> Result<ModItem, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        ModInstaller::ensure_game_not_running(&profile)?;
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let mod_item = catalog
            .get_mod_mut(&category, &mod_name)
            .ok_or_else(|| AppError::NotFound(format!("Mod '{}' no encontrado", mod_name)))?;

        if !mod_item.variants.iter().any(|v| v.id == variant_id) {
            return Err(AppError::NotFound(format!(
                "Variante '{}' no encontrada",
                variant_id
            )));
        }
        mod_item.active_variant_id = Some(variant_id);
        let cloned = mod_item.clone();
        if cloned.is_active {
            ModInstaller::activate_mod(&profile, &catalog, &category, &mod_name)?;
        }
        catalog.save(&cat_path)?;

        Ok(cloned)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn safe_vanilla_reset(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let res = ModInstaller::safe_vanilla_reset(&profile)?;

        for cat_mods in catalog.categories.values_mut() {
            for item in cat_mods.values_mut() {
                item.is_active = false;
                for c in &mut item.components {
                    c.is_active = false;
                }
            }
        }

        catalog.reconcile_active_state(&profile, &state.hash_cache);
        catalog.save(&cat_path)?;

        Ok(res)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn scan_vortex(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<VortexDownloadItem>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let vortex_dir = match &profile.vortex_downloads {
            Some(d) => PathBuf::from(d),
            None => return Ok(Vec::new()),
        };

        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let cat_path = state.get_catalog_path(&profile);
        let catalog = GameCatalog::load_or_create(&cat_path)?;

        Ok(VortexBridge::scan_downloads(&vortex_dir, &catalog))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn batch_import_vortex(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<InstallResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let vortex_dir = match &profile.vortex_downloads {
            Some(d) => PathBuf::from(d),
            None => {
                return Ok(InstallResult {
                    success: false,
                    message: "No hay carpeta de descargas de Vortex configurada para este juego."
                        .to_string(),
                    files_affected: 0,
                    is_vortex_link_overwritten: false,
                })
            }
        };

        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;
        let scanned = VortexBridge::scan_downloads(&vortex_dir, &catalog);

        let mut imported_count = 0;

        for item in scanned {
            if item.is_imported || item.is_system_mod {
                continue;
            }

            let p = PathBuf::from(&item.path);
            if !p.exists() {
                continue;
            }

            if let Ok(entries) = Extractor::list_archive_entries(&p) {
                let proposal = ModDetector::analyze_entries(&entries, &profile, &item.path);
                let dest_mod_dir = profile
                    .get_library_dir()
                    .join(&proposal.primary_category)
                    .join(&proposal.clean_name);

                if fs::create_dir_all(&dest_mod_dir).is_ok() {
                    if let Ok(extracted_files) =
                        Extractor::extract_archive(&p, &dest_mod_dir, &proposal.file_mappings)
                    {
                        let file_names: Vec<String> = extracted_files
                            .iter()
                            .filter_map(|f| {
                                f.strip_prefix(&dest_mod_dir)
                                    .ok()
                                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                            })
                            .collect();

                        let preview_image = GameCatalog::detect_preview_image(&dest_mod_dir);
                        let mod_item = ModItem {
                            name: proposal.clean_name.clone(),
                            category: proposal.primary_category.clone(),
                            files: file_names,
                            source_archive: Some(proposal.archive_path.clone()),
                            path: dest_mod_dir.to_string_lossy().to_string(),
                            is_active: false,
                            is_orphaned: false,
                            size_bytes: fs::metadata(&p).map(|m| m.len()).unwrap_or(0),
                            is_adopted: false,
                            quarantine_path: None,
                            preview_image,
                            components: proposal.components.clone(),
                            active_variant_id: proposal.variants.first().map(|v| v.id.clone()),
                            variants: proposal.variants.clone(),
                            ..Default::default()
                        };

                        catalog.add_or_update(mod_item);
                        imported_count += 1;
                    }
                }
            }
        }

        catalog.reconcile_active_state(&profile, &state.hash_cache);
        catalog.save(&cat_path)?;

        let message = if imported_count > 0 {
            format!(
                "¡Se importaron con éxito {} mod(s) estéticos desde Vortex!",
                imported_count
            )
        } else {
            "Todos los mods estéticos de Vortex ya se encuentran importados.".to_string()
        };

        Ok(InstallResult {
            success: true,
            message,
            files_affected: imported_count,
            is_vortex_link_overwritten: false,
        })
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn migrate_python(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<MigrationReport, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let python_dir = PythonMigration::default_python_dir();
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let report = PythonMigration::migrate_into_catalog(&python_dir, &mut catalog)?;
        catalog.save(&cat_path)?;
        Ok(report)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn launch_game(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<String, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let game_dir = profile.get_active_game_dir();

        #[cfg(target_os = "linux")]
        if let Some(app_id) = profile.steam_app_id {
            crate::engine::platform::launch_steam(app_id)?;
            return Ok(format!(
                "Iniciando {} vía Steam (Proton si está configurado)",
                profile.name
            ));
        }

        // 1. Direct executable if configured
        if let Some(exe_path) = &profile.direct_executable {
            let p = if Path::new(exe_path).is_absolute() {
                PathBuf::from(exe_path)
            } else {
                game_dir.join(exe_path)
            };
            if p.exists() {
                let cwd = p.parent().unwrap_or(&game_dir);
                Command::new(&p).current_dir(cwd).spawn().map_err(|e| {
                    AppError::Custom(format!("Error iniciando {}: {}", p.display(), e))
                })?;
                return Ok(format!("Juego lanzado desde: {}", p.display()));
            }
        }

        // 2. Steam App ID
        if let Some(app_id) = profile.steam_app_id {
            crate::engine::platform::launch_steam(app_id)
                .map_err(|e| AppError::Custom(format!("Error iniciando vía Steam: {}", e)))?;
            return Ok(format!(
                "Iniciando {} vía Steam (AppID: {})...",
                profile.name, app_id
            ));
        }

        // 3. Fallback to game_path executable
        for proc_name in &profile.process_names {
            let candidates = [
                game_dir.join(proc_name),
                game_dir.join("Binaries").join("Win32").join(proc_name),
                game_dir.join("bin").join(proc_name),
            ];
            for candidate in &candidates {
                if candidate.exists() {
                    let cwd = candidate.parent().unwrap_or(&game_dir);
                    Command::new(candidate)
                        .current_dir(cwd)
                        .spawn()
                        .map_err(|e| {
                            AppError::Custom(format!(
                                "Error iniciando {}: {}",
                                candidate.display(),
                                e
                            ))
                        })?;
                    return Ok(format!("Juego lanzado: {}", candidate.display()));
                }
            }
        }

        Err(AppError::NotFound(
            "No se pudo determinar el ejecutable del juego ni el Steam AppID.".to_string(),
        ))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn delete_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<bool, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        if let Some(item) = catalog.remove_mod(&category, &mod_name) {
            let p = PathBuf::from(&item.path);
            if ModInstaller::has_deployment(&profile, &category, &mod_name)? || item.is_active {
                let mut active_catalog = catalog.clone();
                active_catalog.add_or_update(item.clone());
                ModInstaller::deactivate_mod(&profile, &active_catalog, &category, &mod_name)?;
            }
            if p.exists() {
                let library = profile.get_library_dir().canonicalize()?;
                if !p.canonicalize()?.starts_with(&library) {
                    return Err(AppError::Custom(
                        "No se puede borrar un mod fuera de su biblioteca".into(),
                    ));
                }
                fs::remove_dir_all(&p)?;
            }
            catalog.save(&cat_path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn rename_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    old_name: String,
    new_name: String,
) -> Result<bool, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let name = crate::engine::storage::relative_path(&new_name)?;
        if name.components().count() != 1 {
            return Err(AppError::Custom(
                "El nombre no puede contener carpetas".into(),
            ));
        }
        if old_name != new_name
            && catalog
                .categories
                .get(&category)
                .is_some_and(|mods| mods.contains_key(&new_name))
        {
            return Err(AppError::Custom("Ya existe un mod con ese nombre".into()));
        }
        if let Some(mut item) = catalog.remove_mod(&category, &old_name) {
            let old_dir = PathBuf::from(&item.path);
            let new_dir = old_dir.parent().unwrap_or(Path::new("")).join(&new_name);

            if old_dir.exists() && old_dir != new_dir {
                if new_dir.exists() {
                    return Err(AppError::Custom("La carpeta de destino ya existe".into()));
                }
                fs::rename(&old_dir, &new_dir)?;
            }

            if let Err(error) =
                ModInstaller::rename_deployment(&profile, &category, &old_name, &new_name)
            {
                if new_dir.exists() && old_dir != new_dir {
                    fs::rename(&new_dir, &old_dir)?;
                }
                return Err(error);
            }
            if let Some(preview) = &item.preview_image {
                if let Ok(relative) = Path::new(preview).strip_prefix(&old_dir) {
                    item.preview_image =
                        Some(new_dir.join(relative).to_string_lossy().into_owned());
                }
            }
            item.name = new_name.clone();
            item.path = new_dir.to_string_lossy().to_string();
            catalog.add_or_update(item);
            catalog.save(&cat_path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn toggle_reshade_proxy(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<String, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let game_dir = profile.get_active_game_dir();
        let dxgi = game_dir.join("dxgi.dll");
        let d3d11 = game_dir.join("d3d11.dll");

        if dxgi.exists() {
            ModInstaller::relocate_proxy(&profile, &dxgi, &d3d11)?;
            Ok("DLL de ReShade alternada a d3d11.dll (DirectX 11 proxy)".to_string())
        } else if d3d11.exists() {
            ModInstaller::relocate_proxy(&profile, &d3d11, &dxgi)?;
            Ok("DLL de ReShade alternada a dxgi.dll (DXGI proxy)".to_string())
        } else {
            Err(AppError::NotFound(
                "No se encontró dxgi.dll ni d3d11.dll en la raíz del juego.".to_string(),
            ))
        }
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn save_game_path(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    new_path: String,
) -> Result<bool, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut guard = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        if let Some(p) = profiles.iter_mut().find(|p| p.id == game_id) {
            if new_path.trim().is_empty() || !Path::new(&new_path).is_dir() {
                return Err(AppError::NotFound(
                    "Selecciona una carpeta de juego existente".into(),
                ));
            }
            p.game_path = new_path;
            p.update_installed_status();

            // Extraer automáticamente la imagen de Steam si tiene steam_app_id
            if let Some(app_id) = p.steam_app_id {
                let lib_dir = p.get_library_dir();
                let _ = fs::create_dir_all(&lib_dir);
                let target_cover = lib_dir.join("cover.jpg");

                if let Some(steam_root) = SteamDetector::get_steam_install_path() {
                    if let Some(local_img) =
                        SteamDetector::get_local_steam_image(&steam_root, app_id as u64)
                    {
                        let _ = fs::copy(&local_img, &target_cover);
                        p.banner_image = Some(target_cover.to_string_lossy().to_string());
                    }
                }

                if p.banner_image.is_none() {
                    p.banner_image = Some(format!(
                        "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                        app_id
                    ));
                }
            }

            save_profiles(&state.base_dir, &profiles)?;
            *guard = profiles;
            if let Some(watcher) = state
                .watcher
                .lock()
                .map_err(|e| AppError::Custom(e.to_string()))?
                .as_ref()
            {
                watcher.update_paths(&guard);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn export_game_image(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Option<String>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let lib_cover = profile.get_library_dir().join("cover.jpg");
        let source_bytes = if lib_cover.exists() {
            fs::read(&lib_cover).ok()
        } else if let Some(app_id) = profile.steam_app_id {
            if let Some(steam_root) = SteamDetector::get_steam_install_path() {
                if let Some(local_img) =
                    SteamDetector::get_local_steam_image(&steam_root, app_id as u64)
                {
                    fs::read(&local_img).ok()
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let sanitized_name = profile
            .name
            .replace(|c: char| !c.is_alphanumeric() && c != '_' && c != '-', "_");
        let default_filename = format!("{}_cover.jpg", sanitized_name);

        let dialog = rfd::FileDialog::new()
            .set_title("Exportar Imagen de Portada del Juego")
            .set_file_name(&default_filename)
            .add_filter("Imagen JPEG", &["jpg", "jpeg"]);

        let save_target = dialog.save_file();
        if let Some(dest_path) = save_target {
            if let Some(bytes) = source_bytes {
                fs::write(&dest_path, bytes)?;
                return Ok(Some(dest_path.to_string_lossy().to_string()));
            } else if let Some(app_id) = profile.steam_app_id {
                let url = format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                    app_id
                );
                let _ = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "Invoke-WebRequest -Uri '{}' -OutFile '{}'",
                            url,
                            dest_path.display()
                        ),
                    ])
                    .output();
                if dest_path.exists() {
                    return Ok(Some(dest_path.to_string_lossy().to_string()));
                }
            }
            return Err(AppError::NotFound(
                "No se encontró una imagen disponible para exportar.".to_string(),
            ));
        }

        Ok(None)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn export_steam_game_image(
    app_id: u64,
    game_name: String,
) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || {
        let steam_root = SteamDetector::get_steam_install_path();
        let source_bytes = if let Some(ref root) = steam_root {
            SteamDetector::get_local_steam_image(root, app_id).and_then(|p| fs::read(p).ok())
        } else {
            None
        };

        let sanitized_name =
            game_name.replace(|c: char| !c.is_alphanumeric() && c != '_' && c != '-', "_");
        let default_filename = format!("{}_header.jpg", sanitized_name);

        let dialog = rfd::FileDialog::new()
            .set_title("Exportar Portada Oficial de Steam")
            .set_file_name(&default_filename)
            .add_filter("Imagen JPEG", &["jpg", "jpeg"]);

        let save_target = dialog.save_file();
        if let Some(dest_path) = save_target {
            if let Some(bytes) = source_bytes {
                fs::write(&dest_path, bytes)?;
                return Ok(Some(dest_path.to_string_lossy().to_string()));
            } else {
                let url = format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                    app_id
                );
                let _ = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "Invoke-WebRequest -Uri '{}' -OutFile '{}'",
                            url,
                            dest_path.display()
                        ),
                    ])
                    .output();
                if dest_path.exists() {
                    return Ok(Some(dest_path.to_string_lossy().to_string()));
                }
            }
            return Err(AppError::NotFound(
                "No se pudo obtener la imagen de Steam.".to_string(),
            ));
        }

        Ok(None)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReshadeBlackScreenStatus {
    pub is_disabled: bool,
    pub has_reshade: bool,
    pub active_preset: Option<String>,
    pub status_text: String,
}

#[derive(Debug, Deserialize)]
pub struct NewCustomGamePayload {
    pub name: String,
    pub game_path: String,
    pub exe_name: String,
    pub mod_folder: String,
    pub icon: Option<String>,
    pub banner_color: Option<String>,
    pub steam_app_id: Option<u32>,
}

#[tauri::command]
pub async fn get_reshade_status(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<ReshadeBlackScreenStatus, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let game_dir = profile.get_active_game_dir();
        let candidate_dirs = [game_dir.join("Binaries").join("Win32"), game_dir.clone()];
        let reshade_dir = candidate_dirs
            .iter()
            .find(|d| {
                d.join("dxgi.dll").exists()
                    || d.join("dxgi.dll.disabled").exists()
                    || d.join("dxgi.dll.bak").exists()
                    || d.join("d3d11.dll").exists()
                    || d.join("d3d9.dll").exists()
                    || d.join("ReShade.ini").exists()
            })
            .cloned()
            .unwrap_or_else(|| game_dir.clone());

        let dxgi = reshade_dir.join("dxgi.dll");
        let dxgi_disabled = reshade_dir.join("dxgi.dll.disabled");
        let dxgi_bak = reshade_dir.join("dxgi.dll.bak");
        let d3d11 = reshade_dir.join("d3d11.dll");
        let d3d9 = reshade_dir.join("d3d9.dll");

        let is_disabled = dxgi_disabled.exists() || dxgi_bak.exists();
        let has_reshade = dxgi.exists() || is_disabled || d3d11.exists() || d3d9.exists();

        let mut active_preset = None;
        let reshade_ini = reshade_dir.join("ReShade.ini");
        if reshade_ini.exists() {
            if let Ok(content) = fs::read_to_string(&reshade_ini) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("CurrentPresetPath=") {
                        let path_val = trimmed.trim_start_matches("CurrentPresetPath=").trim();
                        if let Some(name) = Path::new(path_val).file_name() {
                            active_preset = Some(name.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }

        let status_text = if is_disabled {
            "Modo Seguro: DLL Deshabilitada (Cero Pantalla Negra)".to_string()
        } else if dxgi.exists() {
            "Inyección Normal (dxgi.dll activa)".to_string()
        } else {
            "ReShade no detectado en el directorio del juego".to_string()
        };

        Ok(ReshadeBlackScreenStatus {
            is_disabled,
            has_reshade,
            active_preset,
            status_text,
        })
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn toggle_reshade_black_screen(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<ReshadeBlackScreenStatus, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let game_dir = profile.get_active_game_dir();
        let candidate_dirs = [game_dir.join("Binaries").join("Win32"), game_dir.clone()];
        let reshade_dir = candidate_dirs
            .iter()
            .find(|d| {
                d.join("dxgi.dll").exists()
                    || d.join("dxgi.dll.disabled").exists()
                    || d.join("ReShade.ini").exists()
            })
            .cloned()
            .unwrap_or_else(|| game_dir.clone());

        let dxgi = reshade_dir.join("dxgi.dll");
        let dxgi_disabled = reshade_dir.join("dxgi.dll.disabled");

        if dxgi.exists() {
            ModInstaller::relocate_proxy(&profile, &dxgi, &dxgi_disabled)?;
        } else if dxgi_disabled.exists() {
            ModInstaller::relocate_proxy(&profile, &dxgi_disabled, &dxgi)?;
        }

        let is_disabled = dxgi_disabled.exists();
        let has_reshade = dxgi.exists() || is_disabled;
        let status_text = if is_disabled {
            "Protección Activa (dxgi.dll deshabilitada — Cero Pantalla Negra)".to_string()
        } else {
            "Inyección Normal (dxgi.dll activa)".to_string()
        };

        Ok(ReshadeBlackScreenStatus {
            is_disabled,
            has_reshade,
            active_preset: None,
            status_text,
        })
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn detect_steam_games(
    state: State<'_, Arc<AppState>>,
    steam_path: Option<String>,
) -> Result<Vec<SteamGameDetected>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut games = if let Some(path) = steam_path {
            let mut root = PathBuf::from(path);
            if root.file_name().and_then(|n| n.to_str()) == Some("steamapps") {
                root.pop();
            }
            if !root.join("steamapps").is_dir() {
                return Err(AppError::NotFound(
                    "Selecciona Steam o SteamLibrary (debe contener steamapps)".into(),
                ));
            }
            SteamDetector::scan_roots(&[root])
        } else {
            SteamDetector::scan_steam_games()
        };
        let profiles = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        for game in &mut games {
            game.matched_profile_id = profiles
                .iter()
                .find(|p| p.steam_app_id.map(u64::from) == Some(game.app_id))
                .map(|p| p.id.clone());
        }
        Ok(games)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn add_custom_game(
    state: State<'_, Arc<AppState>>,
    payload: NewCustomGamePayload,
) -> Result<GameProfile, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        crate::engine::storage::relative_path(&payload.mod_folder)?;
        let slug: String = payload
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let id = format!(
            "{}_{}",
            slug,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| AppError::Custom(e.to_string()))?
                .as_nanos()
        );
        let banner_image = payload.steam_app_id.map(|app_id| {
            format!(
                "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                app_id
            )
        });
        let mod_folder = payload.mod_folder.clone();

        let profile = GameProfile {
            id: id.clone(),
            name: payload.name.clone(),
            icon: payload.icon.unwrap_or_else(|| "Gamepad2".to_string()),
            banner_color: payload
                .banner_color
                .unwrap_or_else(|| "#3498db".to_string()),
            banner_image,
            steam_app_id: payload.steam_app_id,
            process_names: if payload.exe_name.is_empty() {
                vec![]
            } else {
                vec![payload.exe_name]
            },
            game_path: payload.game_path.clone(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: state
                .base_dir
                .join("library")
                .join(&id)
                .to_string_lossy()
                .to_string(),
            categories: vec![GameCategory {
                id: "Mods".to_string(),
                label: "Mods Generales".to_string(),
                target_dir: mod_folder.clone(),
                file_patterns: vec!["*.*".to_string()],
                primary_file: "".to_string(),
                slot_based: false,
            }],
            safe_reset_targets: vec![format!("{}/*.*", mod_folder)],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: PathBuf::from(&payload.game_path).exists(),
        };

        let mut profiles = guard.clone();
        profiles.push(profile.clone());
        save_profiles(&state.base_dir, &profiles)?;
        *guard = profiles;
        if let Some(watcher) = state
            .watcher
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?
            .as_ref()
        {
            watcher.update_paths(&guard);
        }

        Ok(profile)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn remove_game_profile(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<bool, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut guard = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        if let Some(pos) = profiles.iter().position(|p| p.id == game_id) {
            profiles.remove(pos);
            save_profiles(&state.base_dir, &profiles)?;
            *guard = profiles;
            if let Some(watcher) = state
                .watcher
                .lock()
                .map_err(|e| AppError::Custom(e.to_string()))?
                .as_ref()
            {
                watcher.update_paths(&guard);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn scan_untracked_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<UntrackedModGroup>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let catalog = GameCatalog::load_or_create(&cat_path)?;

        Ok(AdoptionEngine::scan_untracked_mods(&profile, &catalog))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn adopt_untracked_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    group_ids: Vec<String>,
) -> Result<Vec<ModItem>, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let unmanaged = AdoptionEngine::scan_untracked_mods(&profile, &catalog);
        let mut adopted_items = Vec::new();

        for group in unmanaged {
            if group_ids.is_empty() || group_ids.contains(&group.group_id) {
                match AdoptionEngine::adopt_group(&profile, &group, None, &mut catalog) {
                    Ok(item) => adopted_items.push(item),
                    Err(e) => eprintln!("Error adoptando mod {}: {}", group.group_id, e),
                }
            }
        }

        Ok(adopted_items)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_folder(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || {
        let mut dialog =
            rfd::FileDialog::new().set_title("Seleccionar Carpeta del Juego en Windows");
        if let Some(ref p) = default_path {
            if std::path::Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        let folder = dialog.pick_folder();
        Ok(folder.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_archive_file(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Archivo Mod (.zip, .7z, .rar)")
            .add_filter("Archivos de Mod", &["zip", "7z", "rar"]);
        if let Some(ref p) = default_path {
            if std::path::Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        let file = dialog.pick_file();
        Ok(file.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_archive_files(default_path: Option<String>) -> Result<Vec<String>, AppError> {
    tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Archivos de Mods (.zip, .7z, .rar)")
            .add_filter("Archivos de Mod", &["zip", "7z", "rar"]);
        if let Some(ref p) = default_path {
            if std::path::Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        let files = dialog.pick_files();
        Ok(files
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect())
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_image_file(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Imagen de Portada o Captura")
            .add_filter("Imágenes", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]);
        if let Some(ref p) = default_path {
            if std::path::Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        let file = dialog.pick_file();
        Ok(file.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn set_mod_preview_image(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    source_image_path: String,
) -> Result<ModItem, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let src = PathBuf::from(&source_image_path);
        if !src.exists() {
            return Err(AppError::NotFound(
                "El archivo de imagen de origen no existe".to_string(),
            ));
        }

        let ext = src
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_lowercase();

        let mod_item = catalog.get_mod_mut(&category, &mod_name).ok_or_else(|| {
            AppError::NotFound(format!("Mod '{}' no encontrado en el catálogo", mod_name))
        })?;

        let mod_dir = PathBuf::from(&mod_item.path);
        if !mod_dir.exists() {
            fs::create_dir_all(&mod_dir)?;
        }

        let target_preview = mod_dir.join(format!("preview.{}", ext));
        crate::engine::storage::atomic_copy(&src, &target_preview)?;

        let target_preview_str = target_preview.to_string_lossy().to_string();
        mod_item.preview_image = Some(target_preview_str);

        let cloned_item = mod_item.clone();
        catalog.save(&cat_path)?;

        Ok(cloned_item)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn remove_mod_preview_image(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ModItem, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let mod_item = catalog.get_mod_mut(&category, &mod_name).ok_or_else(|| {
            AppError::NotFound(format!("Mod '{}' no encontrado en el catálogo", mod_name))
        })?;

        if let Some(ref img_path) = mod_item.preview_image {
            let p = PathBuf::from(img_path);
            let mod_dir = Path::new(&mod_item.path);
            let relative = p
                .strip_prefix(mod_dir)
                .map_err(|_| {
                    AppError::OperationDenied(
                        "La portada debe estar dentro de la carpeta del mod".into(),
                    )
                })?
                .to_string_lossy()
                .replace('\\', "/");
            crate::engine::storage::checked_join(mod_dir, &relative)?;
            if p.exists() {
                fs::remove_file(&p)?;
            }
            // Packaged images may also be listed among the archive's extracted files.
            // Removing a cover must not make an otherwise complete mod orphaned.
            mod_item
                .files
                .retain(|file| file.replace('\\', "/") != relative);
        }

        mod_item.preview_image = None;
        let cloned_item = mod_item.clone();
        catalog.save(&cat_path)?;

        Ok(cloned_item)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn get_mod_image_data_url(file_path: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || {
        let path = PathBuf::from(&file_path);
        if !path.exists() || !path.is_file() {
            return Err(AppError::NotFound("Imagen no encontrada".to_string()));
        }
        let bytes = fs::read(&path)?;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_lowercase();
        let mime = match ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => "image/png",
        };

        const BASE64_CHARS: &[u8] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut base64 = String::with_capacity((bytes.len() + 2) / 3 * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0];
            let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };

            base64.push(BASE64_CHARS[(b0 >> 2) as usize] as char);
            base64.push(BASE64_CHARS[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);

            if chunk.len() > 1 {
                base64.push(BASE64_CHARS[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
            } else {
                base64.push('=');
            }

            if chunk.len() > 2 {
                base64.push(BASE64_CHARS[(b2 & 0x3f) as usize] as char);
            } else {
                base64.push('=');
            }
        }
        Ok(format!("data:{};base64,{}", mime, base64))
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

fn decode_base64_data(input: &str) -> Result<Vec<u8>, AppError> {
    let raw = if let Some(idx) = input.find(";base64,") {
        &input[idx + 8..]
    } else {
        input.trim()
    };

    let table = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };

    let bytes: Vec<u8> = raw
        .bytes()
        .filter(|&b| b != b'=' && b != b'\r' && b != b'\n' && b != b' ')
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);

    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let b0 = table(chunk[0]).ok_or_else(|| AppError::Custom("Base64 inválido".to_string()))?;
        let b1 = table(chunk[1]).ok_or_else(|| AppError::Custom("Base64 inválido".to_string()))?;
        out.push((b0 << 2) | (b1 >> 4));

        if chunk.len() > 2 {
            let b2 =
                table(chunk[2]).ok_or_else(|| AppError::Custom("Base64 inválido".to_string()))?;
            out.push(((b1 & 0x0f) << 4) | (b2 >> 2));

            if chunk.len() > 3 {
                let b3 = table(chunk[3])
                    .ok_or_else(|| AppError::Custom("Base64 inválido".to_string()))?;
                out.push(((b2 & 0x03) << 6) | b3);
            }
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn save_mod_preview_base64(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    image_base64: String,
) -> Result<ModItem, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let decoded_bytes = decode_base64_data(&image_base64)?;
        if decoded_bytes.is_empty() {
            return Err(AppError::Custom(
                "Los datos de la imagen están vacíos".to_string(),
            ));
        }

        let mod_item = catalog.get_mod_mut(&category, &mod_name).ok_or_else(|| {
            AppError::NotFound(format!("Mod '{}' no encontrado en el catálogo", mod_name))
        })?;

        let mod_dir = PathBuf::from(&mod_item.path);
        if !mod_dir.exists() {
            fs::create_dir_all(&mod_dir)?;
        }

        let target_preview = mod_dir.join("preview.png");
        crate::engine::storage::atomic_write(&target_preview, &decoded_bytes)?;

        let target_preview_str = target_preview.to_string_lossy().to_string();
        mod_item.preview_image = Some(target_preview_str);

        let cloned_item = mod_item.clone();
        catalog.save(&cat_path)?;

        Ok(cloned_item)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn open_app_data_dir(state: State<'_, Arc<AppState>>) -> Result<String, AppError> {
    let dir = state.base_dir.clone();
    tokio::task::spawn_blocking(move || {
        fs::create_dir_all(&dir)?;
        crate::engine::platform::open_folder(&dir)?;
        Ok(dir.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn get_app_data_dir_path(state: State<'_, Arc<AppState>>) -> Result<String, AppError> {
    Ok(state.base_dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn repair_orphaned_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameRepairSummary, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let summary = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path)?;
        Ok(summary)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn repair_single_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ModRepairResult, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let catalog_lock = state.catalog_lock(&game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cat_path = state.get_catalog_path(&profile);
        let mut catalog = GameCatalog::load_or_create(&cat_path)?;

        let result = ModRepairEngine::repair_single_mod(
            &profile,
            &mut catalog,
            &cat_path,
            &category,
            &mod_name,
        )?;
        Ok(result)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn import_windows_library(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    source_dir: String,
) -> Result<crate::engine::library_import::LibraryImportReport, AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let lock = state.catalog_lock(&game_id)?;
        let _guard = lock.lock().map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = state
            .get_profile(&game_id)
            .ok_or_else(|| AppError::NotFound(game_id))?;
        crate::engine::library_import::import_library(Path::new(&source_dir), &profile)
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn save_vortex_path(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    new_path: Option<String>,
) -> Result<(), AppError> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        if let Some(path) = &new_path {
            if path.trim().is_empty() || !Path::new(path).is_dir() {
                return Err(AppError::NotFound(
                    "Selecciona una carpeta de descargas existente".into(),
                ));
            }
        }
        let mut guard = state
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        let profile = profiles
            .iter_mut()
            .find(|p| p.id == game_id)
            .ok_or_else(|| AppError::NotFound(game_id))?;
        profile.vortex_downloads = new_path;
        save_profiles(&state.base_dir, &profiles)?;
        *guard = profiles;
        Ok(())
    })
    .await
    .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub fn get_platform() -> &'static str {
    std::env::consts::OS
}

#[tauri::command]
pub fn get_graphics_mode() -> &'static str {
    if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").as_deref() == Ok("1")
        || std::env::var("WEBKIT_DISABLE_COMPOSITING_MODE").as_deref() == Ok("1")
    {
        "compatible"
    } else {
        "accelerated"
    }
}
