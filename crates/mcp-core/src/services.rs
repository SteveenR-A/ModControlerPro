use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::engine::adoption::{AdoptionEngine, UntrackedModGroup};
use crate::engine::backups::BackupEntry;
use crate::engine::catalog::{GameCatalog, ModItem};
use crate::engine::detector::{ModDetector, ModProposal};
use crate::engine::diagnostics::DiagnosticReport;
use crate::engine::extractor::Extractor;
use crate::engine::game_state::{GameStateManager, GameStateResponse};
use crate::engine::hash_cache::HashCache;
use crate::engine::installer::{ActivationPreview, InstallResult, ModInstaller};
use crate::engine::library_import::LibraryImportReport;
use crate::engine::migration::{MigrationReport, PythonMigration};
use crate::engine::mod_sets::ModSet;
use crate::engine::profiles::{load_profiles, save_profiles, GameCategory, GameProfile};
use crate::engine::repair::{GameRepairSummary, ModRepairEngine, ModRepairResult};
use crate::engine::steam_detector::{ProtonPrefixInfo, SteamDetector, SteamGameDetected};
use crate::engine::vortex::{NxmLink, VortexBridge, VortexDownloadItem};
use crate::engine::watcher::{ModWatcher, WatcherEvent, WatcherStatus};
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReshadeBlackScreenStatus {
    pub is_disabled: bool,
    pub has_reshade: bool,
    pub active_preset: Option<String>,
    pub status_text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewCustomGamePayload {
    pub name: String,
    pub game_path: String,
    pub exe_name: String,
    pub mod_folder: String,
    pub icon: Option<String>,
    pub banner_color: Option<String>,
    pub steam_app_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub timestamp: u64,
    pub game_id: Option<String>,
    pub level: String,
    pub message: String,
}

pub fn sanitize_ui_scale(scale: f32) -> f32 {
    if !scale.is_finite() {
        1.0
    } else {
        scale.clamp(0.85, 1.45)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub theme_id: String,
    pub active_game_id: Option<String>,
    pub view_mode: String,
    pub sidebar_collapsed: bool,
    pub ui_scale: f32,
    pub reduce_motion: bool,
    pub hide_empty_categories: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme_id: "yorha".to_string(),
            active_game_id: None,
            view_mode: "grid".to_string(),
            sidebar_collapsed: false,
            ui_scale: 1.0,
            reduce_motion: false,
            hide_empty_categories: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameImagesInfo {
    pub icon_path: Option<String>,
    pub capsule_path: Option<String>,
    pub cover_path: Option<String>,
    pub has_custom_cover: bool,
}

pub struct AppCore {
    pub base_dir: PathBuf,
    pub profiles: Mutex<Vec<GameProfile>>,
    pub hash_cache: HashCache,
    pub watcher: Mutex<Option<ModWatcher>>,
    catalog_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl AppCore {
    pub fn initialize_default() -> Result<Arc<Self>, AppError> {
        let base_dir = crate::engine::platform::app_data_dir()?;
        fs::create_dir_all(base_dir.join("library"))?;
        fs::create_dir_all(base_dir.join("cache"))?;
        Ok(Arc::new(Self::new(base_dir)))
    }

    pub fn new(base_dir: PathBuf) -> Self {
        let hash_cache_path = base_dir.join("cache").join("hash_cache.json");
        let hash_cache = HashCache::new(hash_cache_path);
        let profiles = load_profiles(&base_dir);
        Self {
            base_dir,
            profiles: Mutex::new(profiles),
            hash_cache,
            watcher: Mutex::new(None),
            catalog_locks: Mutex::new(HashMap::new()),
        }
    }

    pub fn start_watcher(&self, on_event: Arc<dyn Fn(WatcherEvent) + Send + Sync>) -> Result<(), AppError> {
        let profiles = self
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let watcher = ModWatcher::spawn_watcher(ModWatcher::paths(&profiles), on_event);
        *self
            .watcher
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))? = Some(watcher);
        Ok(())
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

    fn refresh_watcher_paths(&self, profiles: &[GameProfile]) -> Result<(), AppError> {
        if let Some(watcher) = self
            .watcher
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?
            .as_ref()
        {
            watcher.update_paths(profiles);
        }
        Ok(())
    }

    fn run_game_blocking<T, F>(&self, game_id: &str, action: F) -> Result<T, AppError>
    where
        F: FnOnce(&Self, &GameProfile) -> Result<T, AppError>,
    {
        let lock = self.catalog_lock(game_id)?;
        let _guard = lock.lock().map_err(|e| AppError::Custom(e.to_string()))?;
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        action(self, &profile)
    }

    async fn spawn<T, F>(self: &Arc<Self>, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Self>) -> Result<T, AppError> + Send + 'static,
    {
        let core = Arc::clone(self);
        tokio::task::spawn_blocking(move || f(core))
            .await
            .map_err(|e| AppError::Custom(e.to_string()))?
    }

    // --- UI settings ---

    pub fn load_ui_settings_sync(&self) -> UiSettings {
        let path = self.base_dir.join("ui_settings.json");
        let mut settings: UiSettings = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => UiSettings::default(),
        };
        settings.ui_scale = sanitize_ui_scale(settings.ui_scale);
        settings
    }

    pub fn save_ui_settings_sync(&self, settings: &UiSettings) -> Result<(), AppError> {
        let mut normalized = settings.clone();
        normalized.ui_scale = sanitize_ui_scale(normalized.ui_scale);
        let path = self.base_dir.join("ui_settings.json");
        let bytes = serde_json::to_vec_pretty(&normalized)?;
        crate::engine::storage::atomic_write(&path, &bytes)?;
        Ok(())
    }

    // --- Core Operations (sync + async) ---

    pub fn get_games_sync(&self) -> Result<Vec<GameProfile>, AppError> {
        let mut guard = self
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        for p in guard.iter_mut() {
            p.update_installed_status();
        }
        self.refresh_watcher_paths(&guard)?;
        Ok(guard.clone())
    }

    pub async fn get_games(self: &Arc<Self>) -> Result<Vec<GameProfile>, AppError> {
        self.spawn(|core| core.get_games_sync()).await
    }

    pub fn get_catalog_sync(&self, game_id: &str) -> Result<GameCatalog, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            catalog.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
            catalog.reconcile_active_state(profile, &core.hash_cache);
            Ok(catalog)
        })
    }

    pub async fn get_catalog(self: &Arc<Self>, game_id: String) -> Result<GameCatalog, AppError> {
        self.spawn(move |core| core.get_catalog_sync(&game_id)).await
    }

    pub fn get_game_state_sync(&self, game_id: &str) -> Result<GameStateResponse, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            catalog.reconcile_active_state(profile, &core.hash_cache);
            Ok(GameStateManager::get_state(
                profile,
                &catalog,
                &core.hash_cache,
            ))
        })
    }

    pub async fn get_game_state(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<GameStateResponse, AppError> {
        self.spawn(move |core| core.get_game_state_sync(&game_id))
            .await
    }

    pub fn analyze_archive_sync(
        &self,
        game_id: &str,
        archive_path: &str,
    ) -> Result<ModProposal, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let p = PathBuf::from(archive_path);
        if !p.exists() {
            return Err(AppError::NotFound(format!(
                "Archivo no encontrado: {}",
                archive_path
            )));
        }
        let entries = Extractor::list_archive_entries(&p)?;
        Ok(ModDetector::analyze_entries(&entries, &profile, archive_path))
    }

    pub async fn analyze_archive(
        self: &Arc<Self>,
        game_id: String,
        archive_path: String,
    ) -> Result<ModProposal, AppError> {
        self.spawn(move |core| core.analyze_archive_sync(&game_id, &archive_path))
            .await
    }

    pub fn install_proposal_sync(
        &self,
        game_id: &str,
        proposal: ModProposal,
    ) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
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
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            catalog.reconcile_active_state(profile, &core.hash_cache);
            let archive_path = PathBuf::from(&proposal.archive_path);
            let archive_filename = archive_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");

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
                    ModInstaller::activate_mod(profile, &catalog, &old_cat, &old_name)?;
                    if old_cat != proposal.primary_category || old_name != proposal.clean_name {
                        ModInstaller::deactivate_mod(profile, &catalog, &old_cat, &old_name)?;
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
                imported_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                preview_hidden: false,
                preview_revision: 0,
            };

            if !mod_item.has_library_files(&dest_mod_dir) {
                return Err(AppError::Custom(
                    "La importación no produjo todos los archivos del mod; el catálogo no se ha actualizado".into(),
                ));
            }
            let preview_warning = mod_item
                .preview_image
                .as_ref()
                .and_then(|path| crate::engine::images::read(Path::new(path)).err());
            catalog.add_or_update(mod_item);
            catalog.save(&cat_path)?;

            if was_active {
                ModInstaller::activate_mod(
                    profile,
                    &catalog,
                    &proposal.primary_category,
                    &proposal.clean_name,
                )?;
            }

            let mut msg = if is_update {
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

            if let Some(error) = preview_warning {
                msg.push_str(&format!(
                    " Advertencia de portada: {error}. Puedes cambiarla desde la tarjeta."
                ));
            }

            Ok(InstallResult {
                success: true,
                message: msg,
                files_affected: proposal.file_mappings.len(),
                is_vortex_link_overwritten: false,
            })
        })
    }

    pub async fn install_proposal(
        self: &Arc<Self>,
        game_id: String,
        proposal: ModProposal,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.install_proposal_sync(&game_id, proposal))
            .await
    }

    pub fn activate_mod_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            if let Some(item) = catalog.get_mod_mut(category, mod_name) {
                for component in &mut item.components {
                    component.is_active = true;
                }
            }
            let res = ModInstaller::activate_mod(profile, &catalog, category, mod_name)?;

            let is_slot_based = profile
                .categories
                .iter()
                .find(|c| c.id == category)
                .map(|c| c.slot_based)
                .unwrap_or(true);

            if let Some(cat_mods) = catalog.categories.get_mut(category) {
                if is_slot_based {
                    for item in cat_mods.values_mut() {
                        let matches = item.name == mod_name;
                        item.is_active = matches;
                        for c in &mut item.components {
                            c.is_active = matches;
                        }
                    }
                } else if let Some(item) = cat_mods.get_mut(mod_name) {
                    item.is_active = true;
                    for c in &mut item.components {
                        c.is_active = true;
                    }
                }
            }
            catalog.save(&cat_path)?;
            Ok(res)
        })
    }

    pub async fn activate_mod(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.activate_mod_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn deactivate_category_sync(
        &self,
        game_id: &str,
        category: &str,
    ) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let res = ModInstaller::deactivate_category(profile, category)?;

            if let Some(cat_mods) = catalog.categories.get_mut(category) {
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
    }

    pub async fn deactivate_category(
        self: &Arc<Self>,
        game_id: String,
        category: String,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.deactivate_category_sync(&game_id, &category))
            .await
    }

    pub fn deactivate_mod_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let res = ModInstaller::deactivate_mod(profile, &catalog, category, mod_name)?;

            if let Some(cat_mods) = catalog.categories.get_mut(category) {
                if let Some(item) = cat_mods.get_mut(mod_name) {
                    item.is_active = false;
                    for c in &mut item.components {
                        c.is_active = false;
                    }
                }
            }
            catalog.save(&cat_path)?;
            Ok(res)
        })
    }

    pub async fn deactivate_mod(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.deactivate_mod_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn toggle_mod_component_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        component_id: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let mod_item = catalog
                .get_mod_mut(category, mod_name)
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
                ModInstaller::activate_mod(profile, &catalog, category, mod_name)?;
            } else {
                ModInstaller::deactivate_mod(profile, &catalog, category, mod_name)?;
            }
            catalog.save(&cat_path)?;
            Ok(cloned)
        })
    }

    pub async fn toggle_mod_component(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
        component_id: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| {
            core.toggle_mod_component_sync(&game_id, &category, &mod_name, &component_id)
        })
        .await
    }

    pub fn set_mod_variant_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        variant_id: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let mod_item = catalog
                .get_mod_mut(category, mod_name)
                .ok_or_else(|| AppError::NotFound(format!("Mod '{}' no encontrado", mod_name)))?;

            if !mod_item.variants.iter().any(|v| v.id == variant_id) {
                return Err(AppError::NotFound(format!(
                    "Variante '{}' no encontrada",
                    variant_id
                )));
            }
            mod_item.active_variant_id = Some(variant_id.to_string());
            let cloned = mod_item.clone();
            if cloned.is_active {
                ModInstaller::activate_mod(profile, &catalog, category, mod_name)?;
            }
            catalog.save(&cat_path)?;
            Ok(cloned)
        })
    }

    pub async fn set_mod_variant(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
        variant_id: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| {
            core.set_mod_variant_sync(&game_id, &category, &mod_name, &variant_id)
        })
        .await
    }

    pub fn safe_vanilla_reset_sync(&self, game_id: &str) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let res = ModInstaller::safe_vanilla_reset(profile)?;

            for cat_mods in catalog.categories.values_mut() {
                for item in cat_mods.values_mut() {
                    item.is_active = false;
                    for c in &mut item.components {
                        c.is_active = false;
                    }
                }
            }

            catalog.reconcile_active_state(profile, &core.hash_cache);
            catalog.save(&cat_path)?;
            Ok(res)
        })
    }

    pub async fn safe_vanilla_reset(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.safe_vanilla_reset_sync(&game_id))
            .await
    }

    pub fn scan_vortex_sync(&self, game_id: &str) -> Result<Vec<VortexDownloadItem>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let vortex_dir = match &profile.vortex_downloads {
                Some(d) => PathBuf::from(d),
                None => return Ok(Vec::new()),
            };
            let cat_path = core.get_catalog_path(profile);
            let catalog = GameCatalog::load_or_create(&cat_path)?;
            Ok(VortexBridge::scan_downloads(&vortex_dir, &catalog))
        })
    }

    pub async fn scan_vortex(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<Vec<VortexDownloadItem>, AppError> {
        self.spawn(move |core| core.scan_vortex_sync(&game_id))
            .await
    }

    pub fn batch_import_vortex_sync(&self, game_id: &str) -> Result<InstallResult, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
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

            let cat_path = core.get_catalog_path(profile);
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
                    let proposal = ModDetector::analyze_entries(&entries, profile, &item.path);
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
                                imported_at: std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_secs(),
                                preview_hidden: false,
                                preview_revision: 0,
                                variants: proposal.variants.clone(),
                            };

                            catalog.add_or_update(mod_item);
                            imported_count += 1;
                        }
                    }
                }
            }

            catalog.reconcile_active_state(profile, &core.hash_cache);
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
    }

    pub async fn batch_import_vortex(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<InstallResult, AppError> {
        self.spawn(move |core| core.batch_import_vortex_sync(&game_id))
            .await
    }

    pub fn migrate_python_sync(&self, game_id: &str) -> Result<MigrationReport, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let python_dir = PythonMigration::default_python_dir();
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let report = PythonMigration::migrate_into_catalog(&python_dir, &mut catalog)?;
            catalog.save(&cat_path)?;
            Ok(report)
        })
    }

    pub async fn migrate_python(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<MigrationReport, AppError> {
        self.spawn(move |core| core.migrate_python_sync(&game_id))
            .await
    }

    pub fn launch_game_sync(&self, game_id: &str) -> Result<String, AppError> {
        let profile = self
            .get_profile(game_id)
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

        if let Some(app_id) = profile.steam_app_id {
            crate::engine::platform::launch_steam(app_id)
                .map_err(|e| AppError::Custom(format!("Error iniciando vía Steam: {}", e)))?;
            return Ok(format!(
                "Iniciando {} vía Steam (AppID: {})...",
                profile.name, app_id
            ));
        }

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
    }

    pub async fn launch_game(self: &Arc<Self>, game_id: String) -> Result<String, AppError> {
        self.spawn(move |core| core.launch_game_sync(&game_id))
            .await
    }

    pub fn delete_mod_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<bool, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            if let Some(item) = catalog.remove_mod(category, mod_name) {
                let p = PathBuf::from(&item.path);
                if ModInstaller::has_deployment(profile, category, mod_name)? || item.is_active {
                    let mut active_catalog = catalog.clone();
                    active_catalog.add_or_update(item.clone());
                    ModInstaller::deactivate_mod(profile, &active_catalog, category, mod_name)?;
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
    }

    pub async fn delete_mod(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<bool, AppError> {
        self.spawn(move |core| core.delete_mod_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn rename_mod_sync(
        &self,
        game_id: &str,
        category: &str,
        old_name: &str,
        new_name: &str,
    ) -> Result<bool, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let name = crate::engine::storage::relative_path(new_name)?;
            if name.components().count() != 1 {
                return Err(AppError::Custom(
                    "El nombre no puede contener carpetas".into(),
                ));
            }
            if old_name != new_name
                && catalog
                    .categories
                    .get(category)
                    .is_some_and(|mods| mods.contains_key(new_name))
            {
                return Err(AppError::Custom("Ya existe un mod con ese nombre".into()));
            }
            if let Some(mut item) = catalog.remove_mod(category, old_name) {
                let old_dir = PathBuf::from(&item.path);
                let new_dir = old_dir.parent().unwrap_or(Path::new("")).join(new_name);

                if old_dir.exists() && old_dir != new_dir {
                    if new_dir.exists() {
                        return Err(AppError::Custom("La carpeta de destino ya existe".into()));
                    }
                    fs::rename(&old_dir, &new_dir)?;
                }

                if let Err(error) =
                    ModInstaller::rename_deployment(profile, category, old_name, new_name)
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
                item.name = new_name.to_string();
                item.path = new_dir.to_string_lossy().to_string();
                catalog.add_or_update(item);
                catalog.save(&cat_path)?;
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    pub async fn rename_mod(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        old_name: String,
        new_name: String,
    ) -> Result<bool, AppError> {
        self.spawn(move |core| core.rename_mod_sync(&game_id, &category, &old_name, &new_name))
            .await
    }

    pub fn move_mod_category_sync(
        &self,
        game_id: &str,
        from_category: &str,
        mod_name: &str,
        to_category: &str,
    ) -> Result<bool, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            if from_category == to_category {
                return Ok(true);
            }
            if !profile.categories.iter().any(|c| c.id == to_category) {
                return Err(AppError::Custom(format!(
                    "Categoría de destino '{}' no válida para este juego",
                    to_category
                )));
            }
            let safe_cat = crate::engine::storage::relative_path(to_category)?;
            let safe_name = crate::engine::storage::relative_path(mod_name)?;

            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            if catalog
                .categories
                .get(to_category)
                .is_some_and(|mods| mods.contains_key(mod_name))
            {
                return Err(AppError::Custom(format!(
                    "Ya existe '{}' en la categoría {}",
                    mod_name, to_category
                )));
            }

            let was_active = catalog
                .categories
                .get(from_category)
                .and_then(|mods| mods.get(mod_name))
                .is_some_and(|m| m.is_active || m.components.iter().any(|c| c.is_active));

            if was_active {
                ModInstaller::ensure_game_not_running(profile)?;
                ModInstaller::deactivate_mod(profile, &catalog, from_category, mod_name)?;
            }

            let Some(mut item) = catalog.remove_mod(from_category, mod_name) else {
                return Ok(false);
            };

            let old_dir = PathBuf::from(&item.path);
            let target_parent = profile.get_library_dir().join(&safe_cat);
            fs::create_dir_all(&target_parent)?;
            let new_dir = target_parent.join(&safe_name);

            if old_dir.exists() && old_dir != new_dir {
                if new_dir.exists() {
                    return Err(AppError::Custom("La carpeta de destino ya existe".into()));
                }
                fs::rename(&old_dir, &new_dir)?;
            }

            if let Some(preview) = &item.preview_image {
                if let Ok(relative) = Path::new(preview).strip_prefix(&old_dir) {
                    item.preview_image =
                        Some(new_dir.join(relative).to_string_lossy().into_owned());
                }
            }
            item.category = to_category.to_string();
            item.path = new_dir.to_string_lossy().to_string();
            item.is_active = false;
            for c in &mut item.components {
                c.is_active = false;
            }
            catalog.add_or_update(item);
            catalog.save(&cat_path)?;
            Ok(true)
        })
    }

    pub async fn move_mod_category(
        self: &Arc<Self>,
        game_id: String,
        from_category: String,
        mod_name: String,
        to_category: String,
    ) -> Result<bool, AppError> {
        self.spawn(move |core| {
            core.move_mod_category_sync(&game_id, &from_category, &mod_name, &to_category)
        })
        .await
    }

    fn resolve_reshade_dir(profile: &GameProfile) -> PathBuf {
        let game_dir = profile.get_active_game_dir();
        let bin_dir = crate::engine::storage::resolve_dir_case_insensitive(&game_dir, "Binaries/Win32");
        let probes = [
            "dxgi.dll",
            "dxgi.dll.disabled",
            "dxgi.dll.bak",
            "d3d11.dll",
            "d3d9.dll",
            "ReShade.ini",
        ];
        for dir in [&bin_dir, &game_dir] {
            if dir.is_dir()
                && probes.iter().any(|name| {
                    crate::engine::storage::checked_join_case_insensitive(dir, name)
                        .map(|(p, _)| p.exists())
                        .unwrap_or(false)
                })
            {
                return dir.clone();
            }
        }
        game_dir
    }

    fn resolve_reshade_file(dir: &Path, name: &str) -> PathBuf {
        crate::engine::storage::checked_join_case_insensitive(dir, name)
            .map(|(p, _)| p)
            .unwrap_or_else(|_| dir.join(name))
    }

    pub fn toggle_reshade_proxy_sync(&self, game_id: &str) -> Result<String, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let reshade_dir = Self::resolve_reshade_dir(profile);
            let dxgi = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll");
            let d3d11 = Self::resolve_reshade_file(&reshade_dir, "d3d11.dll");

            if dxgi.exists() {
                ModInstaller::relocate_proxy(profile, &dxgi, &d3d11)?;
                Ok("DLL de ReShade alternada a d3d11.dll (DirectX 11 proxy)".to_string())
            } else if d3d11.exists() {
                ModInstaller::relocate_proxy(profile, &d3d11, &dxgi)?;
                Ok("DLL de ReShade alternada a dxgi.dll (DXGI proxy)".to_string())
            } else {
                Err(AppError::NotFound(
                    "No se encontró dxgi.dll ni d3d11.dll en la raíz del juego.".to_string(),
                ))
            }
        })
    }

    pub async fn toggle_reshade_proxy(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<String, AppError> {
        self.spawn(move |core| core.toggle_reshade_proxy_sync(&game_id))
            .await
    }

    pub fn save_game_path_sync(&self, game_id: &str, new_path: String) -> Result<bool, AppError> {
        let catalog_lock = self.catalog_lock(game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut guard = self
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

            if let Some(app_id) = p.steam_app_id {
                if let Some(cover) =
                    crate::engine::images::cache_steam_cover(&p.get_library_dir(), app_id as u64)?
                {
                    p.banner_image = Some(cover.to_string_lossy().into_owned());
                } else {
                    p.banner_image = Some(format!(
                        "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg"
                    ));
                }
            }

            save_profiles(&self.base_dir, &profiles)?;
            *guard = profiles;
            self.refresh_watcher_paths(&guard)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn save_game_path(
        self: &Arc<Self>,
        game_id: String,
        new_path: String,
    ) -> Result<bool, AppError> {
        self.spawn(move |core| core.save_game_path_sync(&game_id, new_path))
            .await
    }

    pub fn export_game_image_sync(&self, game_id: &str) -> Result<Option<String>, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let lib_cover = profile.get_library_dir().join("cover.png");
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

        if let Some(dest_path) = dialog.save_file() {
            if let Some(bytes) = source_bytes {
                crate::engine::storage::atomic_write(
                    &dest_path,
                    &crate::engine::images::jpeg(&bytes)?,
                )?;
                return Ok(Some(dest_path.to_string_lossy().to_string()));
            } else if let Some(app_id) = profile.steam_app_id {
                let url = format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                    app_id
                );
                let download = tempfile::NamedTempFile::new()?;
                let result = std::process::Command::new("curl")
                    .args([
                        "--fail",
                        "--location",
                        "--max-time",
                        "15",
                        "--max-filesize",
                        "20971520",
                        "--output",
                    ])
                    .arg(download.path())
                    .arg(&url)
                    .output()
                    .map_err(|e| {
                        AppError::Custom(format!("No se pudo descargar la portada con curl: {e}"))
                    })?;
                if result.status.success() {
                    let bytes = crate::engine::images::read(download.path())?;
                    crate::engine::storage::atomic_write(
                        &dest_path,
                        &crate::engine::images::jpeg(&bytes)?,
                    )?;
                    return Ok(Some(dest_path.to_string_lossy().to_string()));
                }
            }
            return Err(AppError::NotFound(
                "No se encontró una imagen disponible para exportar.".to_string(),
            ));
        }

        Ok(None)
    }

    pub async fn export_game_image(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<Option<String>, AppError> {
        self.spawn(move |core| core.export_game_image_sync(&game_id))
            .await
    }

    pub fn export_steam_game_image_sync(
        app_id: u64,
        game_name: &str,
    ) -> Result<Option<String>, AppError> {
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

        if let Some(dest_path) = dialog.save_file() {
            if let Some(bytes) = source_bytes {
                crate::engine::storage::atomic_write(
                    &dest_path,
                    &crate::engine::images::jpeg(&bytes)?,
                )?;
                return Ok(Some(dest_path.to_string_lossy().to_string()));
            } else {
                let url = format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                    app_id
                );
                let download = tempfile::NamedTempFile::new()?;
                let result = std::process::Command::new("curl")
                    .args([
                        "--fail",
                        "--location",
                        "--max-time",
                        "15",
                        "--max-filesize",
                        "20971520",
                        "--output",
                    ])
                    .arg(download.path())
                    .arg(&url)
                    .output()
                    .map_err(|e| {
                        AppError::Custom(format!("No se pudo descargar la portada con curl: {e}"))
                    })?;
                if result.status.success() {
                    let bytes = crate::engine::images::read(download.path())?;
                    crate::engine::storage::atomic_write(
                        &dest_path,
                        &crate::engine::images::jpeg(&bytes)?,
                    )?;
                    return Ok(Some(dest_path.to_string_lossy().to_string()));
                }
            }
            return Err(AppError::NotFound(
                "No se pudo obtener la imagen de Steam.".to_string(),
            ));
        }

        Ok(None)
    }

    pub async fn export_steam_game_image(
        app_id: u64,
        game_name: String,
    ) -> Result<Option<String>, AppError> {
        tokio::task::spawn_blocking(move || Self::export_steam_game_image_sync(app_id, &game_name))
            .await
            .map_err(|e| AppError::Custom(e.to_string()))?
    }

    pub fn get_reshade_status_sync(
        &self,
        game_id: &str,
    ) -> Result<ReshadeBlackScreenStatus, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;

        let reshade_dir = Self::resolve_reshade_dir(&profile);

        let dxgi = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll");
        let dxgi_disabled = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll.disabled");
        let dxgi_bak = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll.bak");
        let d3d11 = Self::resolve_reshade_file(&reshade_dir, "d3d11.dll");
        let d3d9 = Self::resolve_reshade_file(&reshade_dir, "d3d9.dll");

        let is_disabled = dxgi_disabled.exists() || dxgi_bak.exists();
        let has_reshade = dxgi.exists() || is_disabled || d3d11.exists() || d3d9.exists();

        let mut active_preset = None;
        let reshade_ini = Self::resolve_reshade_file(&reshade_dir, "ReShade.ini");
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
    }

    pub async fn get_reshade_status(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<ReshadeBlackScreenStatus, AppError> {
        self.spawn(move |core| core.get_reshade_status_sync(&game_id))
            .await
    }

    pub fn toggle_reshade_black_screen_sync(
        &self,
        game_id: &str,
    ) -> Result<ReshadeBlackScreenStatus, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let reshade_dir = Self::resolve_reshade_dir(profile);

            let dxgi = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll");
            let dxgi_disabled = Self::resolve_reshade_file(&reshade_dir, "dxgi.dll.disabled");

            if dxgi.exists() {
                ModInstaller::relocate_proxy(profile, &dxgi, &dxgi_disabled)?;
            } else if dxgi_disabled.exists() {
                ModInstaller::relocate_proxy(profile, &dxgi_disabled, &dxgi)?;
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
    }

    pub async fn toggle_reshade_black_screen(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<ReshadeBlackScreenStatus, AppError> {
        self.spawn(move |core| core.toggle_reshade_black_screen_sync(&game_id))
            .await
    }

    pub fn detect_steam_games_sync(
        &self,
        steam_path: Option<String>,
    ) -> Result<Vec<SteamGameDetected>, AppError> {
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
        let profiles = self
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
    }

    pub async fn detect_steam_games(
        self: &Arc<Self>,
        steam_path: Option<String>,
    ) -> Result<Vec<SteamGameDetected>, AppError> {
        self.spawn(move |core| core.detect_steam_games_sync(steam_path))
            .await
    }

    pub fn add_custom_game_sync(
        &self,
        payload: NewCustomGamePayload,
    ) -> Result<GameProfile, AppError> {
        let mut guard = self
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
            library_path: self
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
        save_profiles(&self.base_dir, &profiles)?;
        *guard = profiles;
        self.refresh_watcher_paths(&guard)?;
        Ok(profile)
    }

    pub async fn add_custom_game(
        self: &Arc<Self>,
        payload: NewCustomGamePayload,
    ) -> Result<GameProfile, AppError> {
        self.spawn(move |core| core.add_custom_game_sync(payload))
            .await
    }

    pub fn remove_game_profile_sync(&self, game_id: &str) -> Result<bool, AppError> {
        let catalog_lock = self.catalog_lock(game_id)?;
        let _catalog_guard = catalog_lock
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut guard = self
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        if let Some(pos) = profiles.iter().position(|p| p.id == game_id) {
            profiles.remove(pos);
            save_profiles(&self.base_dir, &profiles)?;
            *guard = profiles;
            self.refresh_watcher_paths(&guard)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn remove_game_profile(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<bool, AppError> {
        self.spawn(move |core| core.remove_game_profile_sync(&game_id))
            .await
    }

    pub fn scan_untracked_mods_sync(
        &self,
        game_id: &str,
    ) -> Result<Vec<UntrackedModGroup>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let catalog = GameCatalog::load_or_create(&cat_path)?;
            Ok(AdoptionEngine::scan_untracked_mods(profile, &catalog))
        })
    }

    pub async fn scan_untracked_mods(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<Vec<UntrackedModGroup>, AppError> {
        self.spawn(move |core| core.scan_untracked_mods_sync(&game_id))
            .await
    }

    pub fn adopt_untracked_mods_sync(
        &self,
        game_id: &str,
        group_ids: &[String],
    ) -> Result<Vec<ModItem>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let unmanaged = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mut adopted_items = Vec::new();

            for group in unmanaged {
                if group_ids.is_empty() || group_ids.contains(&group.group_id) {
                    match AdoptionEngine::adopt_group(profile, &group, None, &mut catalog) {
                        Ok(item) => adopted_items.push(item),
                        Err(e) => eprintln!("Error adoptando mod {}: {}", group.group_id, e),
                    }
                }
            }
            Ok(adopted_items)
        })
    }

    pub async fn adopt_untracked_mods(
        self: &Arc<Self>,
        game_id: String,
        group_ids: Vec<String>,
    ) -> Result<Vec<ModItem>, AppError> {
        self.spawn(move |core| core.adopt_untracked_mods_sync(&game_id, &group_ids))
            .await
    }

    pub fn pick_folder_sync(default_path: Option<String>) -> Option<String> {
        let mut dialog = rfd::FileDialog::new().set_title("Seleccionar carpeta");
        if let Some(ref p) = default_path {
            if Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        dialog
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    }

    pub fn pick_archive_file_sync(default_path: Option<String>) -> Option<String> {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Archivo Mod (.zip, .7z, .rar)")
            .add_filter("Archivos de Mod", &["zip", "7z", "rar"]);
        if let Some(ref p) = default_path {
            if Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        dialog.pick_file().map(|p| p.to_string_lossy().to_string())
    }

    pub fn pick_archive_files_sync(default_path: Option<String>) -> Vec<String> {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Archivos de Mods (.zip, .7z, .rar)")
            .add_filter("Archivos de Mod", &["zip", "7z", "rar"]);
        if let Some(ref p) = default_path {
            if Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        dialog
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect()
    }

    pub fn pick_image_file_sync(default_path: Option<String>) -> Option<String> {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Seleccionar Imagen de Portada o Captura")
            .add_filter("Imágenes", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]);
        if let Some(ref p) = default_path {
            if Path::new(p).exists() {
                dialog = dialog.set_directory(p);
            }
        }
        dialog.pick_file().map(|p| p.to_string_lossy().to_string())
    }

    pub fn set_mod_preview_image_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        source_image_path: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let bytes = crate::engine::images::read(Path::new(source_image_path))?;
            crate::engine::images::store(profile, category, mod_name, &bytes)
        })
    }

    pub async fn set_mod_preview_image(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
        source_image_path: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| {
            core.set_mod_preview_image_sync(&game_id, &category, &mod_name, &source_image_path)
        })
        .await
    }

    pub fn paste_mod_preview_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let bytes = crate::engine::images::clipboard()?;
            crate::engine::images::store(profile, category, mod_name, &bytes)
        })
    }

    pub async fn paste_mod_preview(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| core.paste_mod_preview_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn remove_mod_preview_image_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            crate::engine::images::remove(profile, category, mod_name)
        })
    }

    pub async fn remove_mod_preview_image(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| core.remove_mod_preview_image_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn save_mod_preview_base64_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        image_base64: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let bytes = crate::engine::images::from_base64(image_base64)?;
            crate::engine::images::store(profile, category, mod_name, &bytes)
        })
    }

    pub async fn save_mod_preview_base64(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
        image_base64: String,
    ) -> Result<ModItem, AppError> {
        self.spawn(move |core| {
            core.save_mod_preview_base64_sync(&game_id, &category, &mod_name, &image_base64)
        })
        .await
    }

    pub fn open_app_data_dir_sync(&self) -> Result<String, AppError> {
        fs::create_dir_all(&self.base_dir)?;
        crate::engine::platform::open_folder(&self.base_dir)?;
        Ok(self.base_dir.to_string_lossy().to_string())
    }

    pub async fn open_app_data_dir(self: &Arc<Self>) -> Result<String, AppError> {
        self.spawn(|core| core.open_app_data_dir_sync()).await
    }

    pub fn repair_orphaned_mods_sync(&self, game_id: &str) -> Result<GameRepairSummary, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            ModRepairEngine::repair_game(profile, &mut catalog, &cat_path)
        })
    }

    pub async fn repair_orphaned_mods(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<GameRepairSummary, AppError> {
        self.spawn(move |core| core.repair_orphaned_mods_sync(&game_id))
            .await
    }

    pub fn repair_single_mod_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<ModRepairResult, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            ModRepairEngine::repair_single_mod(profile, &mut catalog, &cat_path, category, mod_name)
        })
    }

    pub async fn repair_single_mod(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<ModRepairResult, AppError> {
        self.spawn(move |core| core.repair_single_mod_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn import_windows_library_sync(
        &self,
        game_id: &str,
        source_dir: &str,
    ) -> Result<LibraryImportReport, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            crate::engine::library_import::import_library(Path::new(source_dir), profile)
        })
    }

    pub async fn import_windows_library(
        self: &Arc<Self>,
        game_id: String,
        source_dir: String,
    ) -> Result<LibraryImportReport, AppError> {
        self.spawn(move |core| core.import_windows_library_sync(&game_id, &source_dir))
            .await
    }

    pub fn save_vortex_path_sync(
        &self,
        game_id: &str,
        new_path: Option<String>,
    ) -> Result<(), AppError> {
        if let Some(path) = &new_path {
            if path.trim().is_empty() || !Path::new(path).is_dir() {
                return Err(AppError::NotFound(
                    "Selecciona una carpeta de descargas existente".into(),
                ));
            }
        }
        let mut guard = self
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        let profile = profiles
            .iter_mut()
            .find(|p| p.id == game_id)
            .ok_or_else(|| AppError::NotFound(game_id.to_string()))?;
        profile.vortex_downloads = new_path;
        save_profiles(&self.base_dir, &profiles)?;
        *guard = profiles;
        Ok(())
    }

    pub async fn save_vortex_path(
        self: &Arc<Self>,
        game_id: String,
        new_path: Option<String>,
    ) -> Result<(), AppError> {
        self.spawn(move |core| core.save_vortex_path_sync(&game_id, new_path))
            .await
    }

    pub fn diagnose_game_sync(&self, game_id: &str) -> Result<DiagnosticReport, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            Ok(crate::engine::diagnostics::diagnose(profile))
        })
    }

    pub async fn diagnose_game(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<DiagnosticReport, AppError> {
        self.spawn(move |core| core.diagnose_game_sync(&game_id))
            .await
    }

    pub fn preview_activation_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
    ) -> Result<ActivationPreview, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let catalog = GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
            ModInstaller::preview_activation(profile, &catalog, category, mod_name)
        })
    }

    pub async fn preview_activation(
        self: &Arc<Self>,
        game_id: String,
        category: String,
        mod_name: String,
    ) -> Result<ActivationPreview, AppError> {
        self.spawn(move |core| core.preview_activation_sync(&game_id, &category, &mod_name))
            .await
    }

    pub fn list_mod_sets_sync(&self, game_id: &str) -> Result<Vec<ModSet>, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            crate::engine::mod_sets::list(profile)
        })
    }

    pub async fn list_mod_sets(self: &Arc<Self>, game_id: String) -> Result<Vec<ModSet>, AppError> {
        self.spawn(move |core| core.list_mod_sets_sync(&game_id))
            .await
    }

    pub fn save_mod_set_sync(&self, game_id: &str, set: ModSet) -> Result<(), AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let catalog = GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
            crate::engine::mod_sets::save(profile, &catalog, set)
        })
    }

    pub async fn save_mod_set(
        self: &Arc<Self>,
        game_id: String,
        set: ModSet,
    ) -> Result<(), AppError> {
        self.spawn(move |core| core.save_mod_set_sync(&game_id, set))
            .await
    }

    pub fn delete_mod_set_sync(&self, game_id: &str, name: &str) -> Result<(), AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            crate::engine::mod_sets::delete(profile, name)
        })
    }

    pub async fn delete_mod_set(
        self: &Arc<Self>,
        game_id: String,
        name: String,
    ) -> Result<(), AppError> {
        self.spawn(move |core| core.delete_mod_set_sync(&game_id, &name))
            .await
    }

    pub fn get_watcher_status_sync(&self) -> Result<WatcherStatus, AppError> {
        self.watcher
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?
            .as_ref()
            .map(|w| w.status())
            .ok_or_else(|| AppError::Custom("Vigilancia de carpetas no disponible".into()))
    }

    fn backup_path(&self, profile: &GameProfile, target: &str) -> Result<PathBuf, AppError> {
        match target {
            "catalog" => Ok(self.get_catalog_path(profile)),
            "profiles" => Ok(self.base_dir.join("profiles.json")),
            _ => Err(AppError::OperationDenied("Tipo de copia inválido".into())),
        }
    }

    pub fn list_backups_sync(
        &self,
        game_id: &str,
        target: &str,
    ) -> Result<Vec<BackupEntry>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            Ok(crate::engine::backups::list(&core.backup_path(
                profile,
                target,
            )?)?)
        })
    }

    pub async fn list_backups(
        self: &Arc<Self>,
        game_id: String,
        target: String,
    ) -> Result<Vec<BackupEntry>, AppError> {
        self.spawn(move |core| core.list_backups_sync(&game_id, &target))
            .await
    }

    pub fn restore_backup_sync(
        &self,
        game_id: &str,
        target: &str,
        name: &str,
    ) -> Result<(), AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            core.backup_path(profile, target)?;
            if target == "catalog" {
                crate::engine::recovery::restore_catalog(profile, name)?;
            } else {
                let mut guard = core
                    .profiles
                    .lock()
                    .map_err(|e| AppError::Custom(e.to_string()))?;
                let profiles = crate::engine::recovery::restore_profiles(&core.base_dir, name)?;
                *guard = profiles;
                core.refresh_watcher_paths(&guard)?;
            }
            Ok(())
        })
    }

    pub async fn restore_backup(
        self: &Arc<Self>,
        game_id: String,
        target: String,
        name: String,
    ) -> Result<(), AppError> {
        self.spawn(move |core| core.restore_backup_sync(&game_id, &target, &name))
            .await
    }

    fn read_activity(&self) -> Result<Vec<ActivityEntry>, AppError> {
        match fs::read(self.base_dir.join("activity.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn record_activity_sync(
        &self,
        game_id: Option<String>,
        level: &str,
        message: String,
    ) -> Result<(), AppError> {
        let lock = self.catalog_lock("__activity")?;
        let _guard = lock.lock().map_err(|e| AppError::Custom(e.to_string()))?;
        if !["success", "info", "error"].contains(&level) || message.len() > 16000 {
            return Err(AppError::Custom("Entrada de historial inválida".into()));
        }
        let mut entries = self.read_activity()?;
        entries.push(ActivityEntry {
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            game_id,
            level: level.to_string(),
            message,
        });
        if entries.len() > 200 {
            entries.drain(..entries.len() - 200);
        }
        crate::engine::storage::atomic_write(
            &self.base_dir.join("activity.json"),
            &serde_json::to_vec(&entries)?,
        )?;
        Ok(())
    }

    pub async fn record_activity(
        self: &Arc<Self>,
        game_id: Option<String>,
        level: String,
        message: String,
    ) -> Result<(), AppError> {
        self.spawn(move |core| core.record_activity_sync(game_id, &level, message))
            .await
    }

    pub fn get_activity_sync(&self, game_id: &str) -> Result<Vec<ActivityEntry>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            Ok(core
                .read_activity()?
                .into_iter()
                .rev()
                .filter(|e| e.game_id.as_deref() == Some(&profile.id))
                .collect())
        })
    }

    pub async fn get_activity(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<Vec<ActivityEntry>, AppError> {
        self.spawn(move |core| core.get_activity_sync(&game_id))
            .await
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Resuelve y cachea el icono y la portada de un juego (`cache/games/<game_id>`).
    pub fn resolve_game_images_sync(
        &self,
        game_id: &str,
        allow_download: bool,
    ) -> Result<GameImagesInfo, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let cached = if let Some(app_id) = profile.steam_app_id {
            crate::engine::images::cache_game_images_from_steam(
                &self.base_dir,
                &profile.id,
                app_id.into(),
                allow_download,
            )
        } else {
            crate::engine::images::cached_game_images(&self.base_dir, &profile.id)
        };
        Ok(GameImagesInfo {
            icon_path: cached.icon.map(|p| p.to_string_lossy().into_owned()),
            capsule_path: cached.capsule.map(|p| p.to_string_lossy().into_owned()),
            cover_path: cached.cover.map(|p| p.to_string_lossy().into_owned()),
            has_custom_cover: cached.has_custom_cover,
        })
    }

    pub async fn resolve_game_images(
        self: &Arc<Self>,
        game_id: String,
        allow_download: bool,
    ) -> Result<GameImagesInfo, AppError> {
        self.spawn(move |core| core.resolve_game_images_sync(&game_id, allow_download))
            .await
    }

    pub fn set_game_cover_sync(
        &self,
        game_id: &str,
        source_image_path: &str,
    ) -> Result<GameImagesInfo, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        crate::engine::images::store_game_cover(
            &self.base_dir,
            &profile.id,
            Path::new(source_image_path),
        )?;
        self.resolve_game_images_sync(game_id, false)
    }

    pub async fn set_game_cover(
        self: &Arc<Self>,
        game_id: String,
        source_image_path: String,
    ) -> Result<GameImagesInfo, AppError> {
        self.spawn(move |core| core.set_game_cover_sync(&game_id, &source_image_path))
            .await
    }

    pub fn remove_game_cover_sync(&self, game_id: &str) -> Result<GameImagesInfo, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let clear_steam = profile.steam_app_id.is_none();
        crate::engine::images::remove_game_cover(&self.base_dir, &profile.id, clear_steam)?;
        self.resolve_game_images_sync(game_id, false)
    }

    pub async fn remove_game_cover(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<GameImagesInfo, AppError> {
        self.spawn(move |core| core.remove_game_cover_sync(&game_id))
            .await
    }

    pub fn get_proton_prefix_sync(
        &self,
        game_id: &str,
    ) -> Result<Option<ProtonPrefixInfo>, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        Ok(SteamDetector::find_proton_prefix(&profile))
    }

    pub async fn get_proton_prefix(
        self: &Arc<Self>,
        game_id: String,
    ) -> Result<Option<ProtonPrefixInfo>, AppError> {
        self.spawn(move |core| core.get_proton_prefix_sync(&game_id))
            .await
    }

    /// Busca archivos comprimidos recién descargados que coincidan con el ID de Nexus Mods.
    pub fn find_recent_nxm_downloads_sync(&self, link: &NxmLink) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(xdg_dl) = std::env::var("XDG_DOWNLOAD_DIR") {
            let p = PathBuf::from(xdg_dl);
            if p.is_dir() {
                dirs.push(p);
            }
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for sub in ["Downloads", "Descargas"] {
                let p = home.join(sub);
                if p.is_dir() && !dirs.contains(&p) {
                    dirs.push(p);
                }
            }
        }
        let needle_dash = format!("-{}-", link.mod_id);
        let needle_plain = link.mod_id.to_string();
        let mut matches: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        for dir in dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if !matches!(ext.as_str(), "zip" | "7z" | "rar") {
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                if name.contains(&needle_dash) || name.contains(&needle_plain) {
                    let modified = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    matches.push((modified, path));
                }
            }
        }
        matches.sort_by(|a, b| b.0.cmp(&a.0));
        matches.into_iter().map(|(_, p)| p).collect()
    }
}
