use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::engine::adoption::{AdoptionEngine, UntrackedModGroup};
use crate::engine::backups::BackupEntry;
use crate::engine::catalog::{GameCatalog, ModComponent, ModItem};
use crate::engine::detector::{ModDetector, ModProposal};
use crate::engine::diagnostics::DiagnosticReport;
use crate::engine::extractor::Extractor;
use crate::engine::game_defs::RecipeSourceDocument;
use crate::engine::game_state::{GameStateManager, GameStateResponse};
use crate::engine::hash_cache::HashCache;
use crate::engine::installer::{ActivationPreview, InstallResult, ModInstaller};
use crate::engine::library_import::LibraryImportReport;
use crate::engine::migration::{MigrationReport, PythonMigration};
use crate::engine::mod_sets::ModSet;
use crate::engine::nexus::{
    extract_nexus_mod_id_from_filename, register_nxm_protocol, NexusAccountInfo, NexusAdultFilter,
    NexusAuthStore, NexusBrowseFilters, NexusBrowsePage, NexusBrowseQuery, NexusClient,
    NexusEnrichReport, NexusGameFacets, NexusModDetail, NexusModFile, NexusSort,
    NexusSortDirection,
};
use crate::engine::profiles::{load_profiles, save_profiles, GameCategory, GameEngineKind, GameProfile};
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
    #[serde(default)]
    pub nexus_domain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub timestamp: u64,
    pub game_id: Option<String>,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteRecipeSyncReport {
    pub synced: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

pub fn sanitize_ui_scale(scale: f32) -> f32 {
    if !scale.is_finite() {
        1.0
    } else {
        scale.clamp(0.85, 1.45)
    }
}

pub fn sanitize_cover_fit_mode(mode: &str) -> String {
    match mode.trim() {
        "cover" => "cover".to_string(),
        "contain" => "contain".to_string(),
        _ => "cover_top".to_string(),
    }
}

fn default_true() -> bool {
    true
}

fn default_cover_fit_mode() -> String {
    "cover_top".to_string()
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
    #[serde(default = "default_true")]
    pub nexus_group_by_mod_id: bool,
    #[serde(default = "default_true")]
    pub nexus_save_gallery: bool,
    #[serde(default = "default_true")]
    pub nexus_auto_clean_downloads: bool,
    #[serde(default)]
    pub blur_nsfw_covers: bool,
    #[serde(default = "default_cover_fit_mode")]
    pub cover_fit_mode: String,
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
            nexus_group_by_mod_id: true,
            nexus_save_gallery: true,
            nexus_auto_clean_downloads: true,
            blur_nsfw_covers: false,
            cover_fit_mode: default_cover_fit_mode(),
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

#[derive(Debug, Clone, Default)]
pub struct GameBundle {
    pub catalog: GameCatalog,
    pub game_state: Option<GameStateResponse>,
    pub untracked: Option<Vec<UntrackedModGroup>>,
    pub mod_sets: Vec<ModSet>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NexusUpdateReport {
    pub checked: usize,
    pub outdated: usize,
    pub up_to_date: usize,
    pub failed: usize,
}

pub struct AppCore {
    pub base_dir: PathBuf,
    pub profiles: Mutex<Vec<GameProfile>>,
    pub hash_cache: HashCache,
    pub watcher: Mutex<Option<ModWatcher>>,
    pub nexus_client: NexusClient,
    catalog_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    watcher_suppress_until: Mutex<Option<Instant>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NexusInstallNameMode {
    #[default]
    ModAndFile,
    FileOnly,
    ModOnly,
}

#[derive(Debug, Clone)]
pub struct NexusInstallOptions {
    pub name_mode: NexusInstallNameMode,
    pub group_by_mod_id: bool,
    pub preferred_cover_url: Option<String>,
    pub save_gallery_images: bool,
    pub auto_clean_download: bool,
    pub reuse_cached_download: bool,
}

impl Default for NexusInstallOptions {
    fn default() -> Self {
        Self {
            name_mode: NexusInstallNameMode::ModAndFile,
            group_by_mod_id: true,
            preferred_cover_url: None,
            save_gallery_images: true,
            auto_clean_download: true,
            reuse_cached_download: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NexusInstallOutcome {
    pub item: ModItem,
    pub added_to_package: bool,
    pub updated_existing: bool,
    pub cover_applied: bool,
    pub gallery_saved: usize,
    pub reused_cached_download: bool,
}

pub fn safe_nexus_archive_filename(mod_id: u64, file: &NexusModFile) -> String {
    let raw_name = if file.file_name.trim().is_empty() {
        format!("{}-{}.zip", mod_id, file.file_id)
    } else {
        file.file_name.clone()
    };
    Path::new(&raw_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("nexus_mod.zip")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn resolve_nexus_install_name(
    mod_title: &str,
    file_title: &str,
    total_files: usize,
    mode: NexusInstallNameMode,
) -> String {
    let m = mod_title.trim();
    let f = file_title.trim();
    match mode {
        NexusInstallNameMode::FileOnly => {
            if !f.is_empty() {
                f.to_string()
            } else {
                m.to_string()
            }
        }
        NexusInstallNameMode::ModOnly => {
            if !m.is_empty() {
                m.to_string()
            } else {
                f.to_string()
            }
        }
        NexusInstallNameMode::ModAndFile => {
            if total_files > 1 && !f.is_empty() && !m.is_empty() && !f.eq_ignore_ascii_case(m) {
                if f.to_lowercase().contains(&m.to_lowercase()) {
                    f.to_string()
                } else {
                    format!("{m} - {f}")
                }
            } else if !m.is_empty() {
                m.to_string()
            } else {
                f.to_string()
            }
        }
    }
}

fn is_ignorable_conflict_asset(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    let fname = low.rsplit('/').next().unwrap_or(&low);
    fname.starts_with("preview.")
        || fname.starts_with("preview_")
        || fname.starts_with("gallery_")
        || matches!(
            fname.rsplit('.').next().unwrap_or(""),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "txt" | "md" | "rtf"
        )
}

fn is_primary_nexus_component(comp: &ModComponent) -> bool {
    match comp.nexus_category.as_deref() {
        Some(cat) => {
            let trimmed = cat.trim();
            trimmed.eq_ignore_ascii_case("MAIN") || trimmed.eq_ignore_ascii_case("OLD_VERSION")
        }
        None => comp.nexus_file_id.is_some() || comp.id.starts_with("nx_"),
    }
}

fn is_split_part_name(name: &str) -> bool {
    static SPLIT_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = SPLIT_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)\b(?:part|parte|pt|disc|disk|vol|volume)\s*\.?\s*\d+\b|\b\d+\s+of\s+\d+\b",
        )
        .expect("valid split part regex")
    });
    re.is_match(name)
}

fn is_customizer_skin_component(comp: &ModComponent) -> bool {
    let has_dll = comp
        .files
        .iter()
        .any(|f| f.to_ascii_lowercase().ends_with(".dll"));
    if has_dll {
        return false;
    }
    let has_active = comp.files.iter().any(|f| {
        Path::new(f)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("active.txt"))
    });
    let has_png = comp
        .files
        .iter()
        .any(|f| f.to_ascii_lowercase().ends_with(".png"));
    has_active && has_png
}

fn is_dll_plugin_component(comp: &ModComponent) -> bool {
    comp.files
        .iter()
        .any(|f| f.to_ascii_lowercase().ends_with(".dll"))
}

pub fn components_conflict(a: &ModComponent, b: &ModComponent) -> bool {
    if !a.category.eq_ignore_ascii_case(&b.category) {
        return false;
    }
    if (is_customizer_skin_component(a) && is_dll_plugin_component(b))
        || (is_customizer_skin_component(b) && is_dll_plugin_component(a))
    {
        return false;
    }
    if is_primary_nexus_component(a)
        && is_primary_nexus_component(b)
        && !(is_split_part_name(&a.name) && is_split_part_name(&b.name))
    {
        return true;
    }
    let a_paths: std::collections::HashSet<String> = a
        .files
        .iter()
        .map(|f| {
            let norm = f.replace('\\', "/");
            a.deploy_relative_path(&norm).to_ascii_lowercase()
        })
        .filter(|p| !p.is_empty() && !is_ignorable_conflict_asset(p))
        .collect();
    if a_paths.is_empty() {
        return false;
    }
    b.files.iter().any(|f| {
        let norm = f.replace('\\', "/");
        let dep = b.deploy_relative_path(&norm).to_ascii_lowercase();
        !dep.is_empty() && !is_ignorable_conflict_asset(&dep) && a_paths.contains(&dep)
    })
}

fn ensure_non_conflicting_active_components(item: &mut ModItem) {
    if item.components.is_empty() {
        return;
    }
    let any_active = item.components.iter().any(|c| c.is_active);
    let mut kept: Vec<ModComponent> = Vec::new();
    if any_active {
        for comp in &mut item.components {
            if comp.is_active {
                if kept.iter().any(|k| components_conflict(k, comp)) {
                    comp.is_active = false;
                } else {
                    kept.push(comp.clone());
                }
            }
        }
    } else {
        let mut order: Vec<usize> = (0..item.components.len()).collect();
        order.sort_by_key(|&idx| {
            let is_main = item.components[idx]
                .nexus_category
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case("MAIN"));
            if is_main { 0 } else { 1 }
        });
        for idx in order {
            let candidate = item.components[idx].clone();
            if !kept.iter().any(|k| components_conflict(k, &candidate)) {
                item.components[idx].is_active = true;
                kept.push(candidate);
            }
        }
    }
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
            nexus_client: NexusClient::new(),
            catalog_locks: Mutex::new(HashMap::new()),
            watcher_suppress_until: Mutex::new(None),
        }
    }

    pub fn suppress_watcher_for(&self, duration: Duration) {
        if let Ok(mut guard) = self.watcher_suppress_until.lock() {
            let until = Instant::now() + duration;
            if guard.is_none_or(|prev| until > prev) {
                *guard = Some(until);
            }
        }
    }

    pub fn should_ignore_watcher_event(&self) -> bool {
        if let Ok(mut guard) = self.watcher_suppress_until.lock() {
            if let Some(until) = *guard {
                if Instant::now() <= until {
                    return true;
                }
                *guard = None;
            }
        }
        false
    }

    fn nexus_auth(&self) -> NexusAuthStore {
        NexusAuthStore::new(self.base_dir.clone())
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
        settings.cover_fit_mode = sanitize_cover_fit_mode(&settings.cover_fit_mode);
        settings
    }

    pub fn save_ui_settings_sync(&self, settings: &UiSettings) -> Result<(), AppError> {
        let mut normalized = settings.clone();
        normalized.ui_scale = sanitize_ui_scale(normalized.ui_scale);
        normalized.cover_fit_mode = sanitize_cover_fit_mode(&normalized.cover_fit_mode);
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
            core.hash_cache.flush();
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
            core.hash_cache.flush();
            Ok(GameStateManager::get_state(
                profile,
                &catalog,
                &core.hash_cache,
            ))
        })
    }

    pub fn load_game_bundle_sync(&self, game_id: &str) -> Result<GameBundle, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            catalog.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
            catalog.reconcile_active_state(profile, &core.hash_cache);
            let game_state = GameStateManager::get_state(profile, &catalog, &core.hash_cache);
            let untracked = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mod_sets = crate::engine::mod_sets::list(profile).unwrap_or_default();
            core.hash_cache.flush();
            Ok(GameBundle {
                catalog,
                game_state: Some(game_state),
                untracked: Some(untracked),
                mod_sets,
                warnings: Vec::new(),
            })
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

            let preserve_subfolders = !proposal.components.is_empty()
                || !proposal.variants.is_empty()
                || profile.engine == GameEngineKind::Unity;
            let extracted_files = if preserve_subfolders {
                Extractor::extract_archive_preserving_subfolders(
                    &archive_path,
                    &dest_mod_dir,
                    &proposal.file_mappings,
                )?
            } else {
                Extractor::extract_archive(&archive_path, &dest_mod_dir, &proposal.file_mappings)?
            };
            let file_names: Vec<String> = extracted_files
                .iter()
                .filter_map(|f| {
                    f.strip_prefix(&dest_mod_dir)
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                })
                .collect();

            let preview_images = GameCatalog::detect_preview_images(&dest_mod_dir);
            let preview_image = preview_images.first().cloned().or(old_preview);
            let mut components = proposal.components.clone();
            let mut variants = proposal.variants.clone();
            for comp in &mut components {
                if !was_active {
                    comp.is_active = false;
                }
                if comp.preview_image.is_none() {
                    comp.preview_image = GameCatalog::match_subpackage_preview(
                        &comp.id,
                        &comp.name,
                        &comp.files,
                        &preview_images,
                    );
                }
            }
            for var in &mut variants {
                if var.preview_image.is_none() {
                    var.preview_image = GameCatalog::match_subpackage_preview(
                        &var.id,
                        &var.name,
                        &var.files,
                        &preview_images,
                    );
                }
            }
            let inferred_nexus_id = extract_nexus_mod_id_from_filename(archive_filename);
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
                preview_images,
                components,
                variants,
                active_variant_id: active_variant,
                imported_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                preview_hidden: false,
                preview_revision: 0,
                nexus_mod_id: inferred_nexus_id,
                ..Default::default()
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
                core.suppress_watcher_for(Duration::from_millis(1500));
                ModInstaller::activate_mod_with_cache(
                    profile,
                    &catalog,
                    &proposal.primary_category,
                    &proposal.clean_name,
                    Some(&core.hash_cache),
                    false,
                )?;
            }
            core.hash_cache.flush();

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
            core.suppress_watcher_for(Duration::from_millis(1500));
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            if let Some(item) = catalog.get_mod_mut(category, mod_name) {
                ensure_non_conflicting_active_components(item);
            }
            let res = ModInstaller::activate_mod_with_cache(
                profile,
                &catalog,
                category,
                mod_name,
                Some(&core.hash_cache),
                false,
            )?;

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
                        if matches {
                            ensure_non_conflicting_active_components(item);
                        } else {
                            for c in &mut item.components {
                                c.is_active = false;
                            }
                        }
                    }
                } else if let Some(item) = cat_mods.get_mut(mod_name) {
                    item.is_active = true;
                    ensure_non_conflicting_active_components(item);
                }
            }
            catalog.save(&cat_path)?;
            core.hash_cache.flush();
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

    pub fn batch_activate_mods_sync<F>(
        &self,
        game_id: &str,
        items: &[(String, String)],
        mut on_progress: F,
    ) -> Result<(usize, GameBundle), AppError>
    where
        F: FnMut(usize, usize, &str),
    {
        self.run_game_blocking(game_id, move |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            core.suppress_watcher_for(Duration::from_millis(2000));
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let total = items.len();
            let mut count = 0usize;

            for (idx, (category, mod_name)) in items.iter().enumerate() {
                on_progress(idx + 1, total, mod_name);
                if let Some(item) = catalog.get_mod_mut(category, mod_name) {
                    ensure_non_conflicting_active_components(item);
                }
                ModInstaller::activate_mod_with_cache(
                    profile,
                    &catalog,
                    category,
                    mod_name,
                    Some(&core.hash_cache),
                    true,
                )?;

                let is_slot_based = profile
                    .categories
                    .iter()
                    .find(|c| c.id == *category)
                    .map(|c| c.slot_based)
                    .unwrap_or(true);
                if let Some(cat_mods) = catalog.categories.get_mut(category) {
                    if is_slot_based {
                        for item in cat_mods.values_mut() {
                            let matches = item.name == *mod_name;
                            item.is_active = matches;
                            if matches {
                                ensure_non_conflicting_active_components(item);
                            } else {
                                for c in &mut item.components {
                                    c.is_active = false;
                                }
                            }
                        }
                    } else if let Some(item) = cat_mods.get_mut(mod_name) {
                        item.is_active = true;
                        ensure_non_conflicting_active_components(item);
                    }
                }
                count += 1;
            }

            catalog.save(&cat_path)?;
            let game_state = GameStateManager::get_state(profile, &catalog, &core.hash_cache);
            let untracked = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mod_sets = crate::engine::mod_sets::list(profile).unwrap_or_default();
            core.hash_cache.flush();
            Ok((
                count,
                GameBundle {
                    catalog,
                    game_state: Some(game_state),
                    untracked: Some(untracked),
                    mod_sets,
                    warnings: Vec::new(),
                },
            ))
        })
    }

    pub fn batch_deactivate_mods_sync<F>(
        &self,
        game_id: &str,
        items: &[(String, String)],
        mut on_progress: F,
    ) -> Result<(usize, GameBundle), AppError>
    where
        F: FnMut(usize, usize, &str),
    {
        self.run_game_blocking(game_id, move |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            core.suppress_watcher_for(Duration::from_millis(2000));
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let total = items.len();
            let mut count = 0usize;

            for (idx, (category, mod_name)) in items.iter().enumerate() {
                on_progress(idx + 1, total, mod_name);
                ModInstaller::deactivate_mod_with_cache(
                    profile,
                    &catalog,
                    category,
                    mod_name,
                    Some(&core.hash_cache),
                    true,
                )?;
                if let Some(cat_mods) = catalog.categories.get_mut(category) {
                    if let Some(item) = cat_mods.get_mut(mod_name) {
                        item.is_active = false;
                        for c in &mut item.components {
                            c.is_active = false;
                        }
                    }
                }
                count += 1;
            }

            catalog.save(&cat_path)?;
            let game_state = GameStateManager::get_state(profile, &catalog, &core.hash_cache);
            let untracked = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mod_sets = crate::engine::mod_sets::list(profile).unwrap_or_default();
            core.hash_cache.flush();
            Ok((
                count,
                GameBundle {
                    catalog,
                    game_state: Some(game_state),
                    untracked: Some(untracked),
                    mod_sets,
                    warnings: Vec::new(),
                },
            ))
        })
    }

    pub fn batch_delete_mods_sync<F>(
        &self,
        game_id: &str,
        items: &[(String, String)],
        mut on_progress: F,
    ) -> Result<(usize, GameBundle), AppError>
    where
        F: FnMut(usize, usize, &str),
    {
        self.run_game_blocking(game_id, move |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            core.suppress_watcher_for(Duration::from_millis(2000));
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let library = profile.get_library_dir().canonicalize()?;
            let total = items.len();
            let mut count = 0usize;

            for (idx, (category, mod_name)) in items.iter().enumerate() {
                on_progress(idx + 1, total, mod_name);
                if let Some(item) = catalog.remove_mod(category, mod_name) {
                    let p = PathBuf::from(&item.path);
                    if ModInstaller::has_deployment(profile, category, mod_name)? || item.is_active {
                        let mut active_catalog = catalog.clone();
                        active_catalog.add_or_update(item.clone());
                        ModInstaller::deactivate_mod_with_cache(
                            profile,
                            &active_catalog,
                            category,
                            mod_name,
                            Some(&core.hash_cache),
                            true,
                        )?;
                    }
                    if p.exists() {
                        if !p.canonicalize()?.starts_with(&library) {
                            return Err(AppError::Custom(
                                "No se puede borrar un mod fuera de su biblioteca".into(),
                            ));
                        }
                        fs::remove_dir_all(&p)?;
                    }
                    count += 1;
                }
            }

            catalog.save(&cat_path)?;
            let game_state = GameStateManager::get_state(profile, &catalog, &core.hash_cache);
            let untracked = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mod_sets = crate::engine::mod_sets::list(profile).unwrap_or_default();
            core.hash_cache.flush();
            Ok((
                count,
                GameBundle {
                    catalog,
                    game_state: Some(game_state),
                    untracked: Some(untracked),
                    mod_sets,
                    warnings: Vec::new(),
                },
            ))
        })
    }

    pub fn batch_move_mod_category_sync(
        &self,
        game_id: &str,
        items: &[(String, String)],
        to_category: &str,
    ) -> Result<(Vec<(String, String, String)>, GameBundle), AppError> {
        self.run_game_blocking(game_id, move |core, profile| {
            if !profile.categories.iter().any(|c| c.id == to_category) {
                return Err(AppError::Custom(format!(
                    "Categoría de destino '{}' no válida para este juego",
                    to_category
                )));
            }
            let safe_cat = crate::engine::storage::relative_path(to_category)?;
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let mut moved = Vec::new();
            let mut checked_running = false;

            for (from_category, mod_name) in items {
                if from_category == to_category {
                    continue;
                }
                let safe_name = crate::engine::storage::relative_path(mod_name)?;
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
                    if !checked_running {
                        ModInstaller::ensure_game_not_running(profile)?;
                        checked_running = true;
                    }
                    core.suppress_watcher_for(Duration::from_millis(1500));
                    ModInstaller::deactivate_mod_with_cache(
                        profile,
                        &catalog,
                        from_category,
                        mod_name,
                        Some(&core.hash_cache),
                        true,
                    )?;
                }

                let Some(mut item) = catalog.remove_mod(from_category, mod_name) else {
                    continue;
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
                item.preview_images = item
                    .preview_images
                    .iter()
                    .map(|p| {
                        if let Ok(relative) = Path::new(p).strip_prefix(&old_dir) {
                            new_dir.join(relative).to_string_lossy().into_owned()
                        } else {
                            p.clone()
                        }
                    })
                    .collect();
                for c in &mut item.components {
                    c.is_active = false;
                    if let Some(ref p) = c.preview_image {
                        if let Ok(relative) = Path::new(p).strip_prefix(&old_dir) {
                            c.preview_image =
                                Some(new_dir.join(relative).to_string_lossy().into_owned());
                        }
                    }
                }
                item.category = to_category.to_string();
                item.path = new_dir.to_string_lossy().to_string();
                item.is_active = false;
                catalog.add_or_update(item);
                moved.push((to_category.to_string(), mod_name.clone(), from_category.clone()));
            }

            catalog.save(&cat_path)?;
            let game_state = GameStateManager::get_state(profile, &catalog, &core.hash_cache);
            let untracked = AdoptionEngine::scan_untracked_mods(profile, &catalog);
            let mod_sets = crate::engine::mod_sets::list(profile).unwrap_or_default();
            core.hash_cache.flush();
            Ok((
                moved,
                GameBundle {
                    catalog,
                    game_state: Some(game_state),
                    untracked: Some(untracked),
                    mod_sets,
                    warnings: Vec::new(),
                },
            ))
        })
    }

    pub fn preview_activation_batch_sync(
        &self,
        game_id: &str,
        items: &[(String, String)],
    ) -> Result<Vec<(String, String, ActivationPreview)>, AppError> {
        self.run_game_blocking(game_id, |core, profile| {
            ModInstaller::ensure_game_not_running(profile)?;
            let mut catalog = GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
            let mut out = Vec::with_capacity(items.len());
            for (cat, name) in items {
                if let Some(item) = catalog.get_mod_mut(cat, name) {
                    ensure_non_conflicting_active_components(item);
                }
                let preview = ModInstaller::preview_activation_with_cache(
                    profile,
                    &catalog,
                    cat,
                    name,
                    Some(&core.hash_cache),
                    true,
                )?;
                out.push((cat.clone(), name.clone(), preview));
            }
            core.hash_cache.flush();
            Ok(out)
        })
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
            core.suppress_watcher_for(Duration::from_millis(1500));
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;

            let res = ModInstaller::deactivate_mod_with_cache(
                profile,
                &catalog,
                category,
                mod_name,
                Some(&core.hash_cache),
                false,
            )?;

            if let Some(cat_mods) = catalog.categories.get_mut(category) {
                if let Some(item) = cat_mods.get_mut(mod_name) {
                    item.is_active = false;
                    for c in &mut item.components {
                        c.is_active = false;
                    }
                }
            }
            catalog.save(&cat_path)?;
            core.hash_cache.flush();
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
            let was_deployed = mod_item.is_active;

            let target_idx = mod_item
                .components
                .iter()
                .position(|c| c.id == component_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Componente '{}' no encontrado", component_id))
                })?;
            let enabling = !mod_item.components[target_idx].is_active;
            if enabling {
                let target_clone = mod_item.components[target_idx].clone();
                for (idx, other) in mod_item.components.iter_mut().enumerate() {
                    if idx != target_idx
                        && other.is_active
                        && components_conflict(&target_clone, other)
                    {
                        other.is_active = false;
                    }
                }
            }
            mod_item.components[target_idx].is_active = enabling;
            mod_item.is_active = mod_item.components.iter().any(|c| c.is_active);
            let cloned = mod_item.clone();
            core.suppress_watcher_for(Duration::from_millis(1500));
            if cloned.is_active {
                ModInstaller::activate_mod_with_cache(
                    profile,
                    &catalog,
                    category,
                    mod_name,
                    Some(&core.hash_cache),
                    false,
                )?;
            } else if was_deployed || ModInstaller::has_deployment(profile, category, mod_name)? {
                ModInstaller::deactivate_mod_with_cache(
                    profile,
                    &catalog,
                    category,
                    mod_name,
                    Some(&core.hash_cache),
                    false,
                )?;
            }
            catalog.save(&cat_path)?;
            core.hash_cache.flush();
            Ok(cloned)
        })
    }

    pub fn remove_mod_component_sync(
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
            let library_canon = profile.get_library_dir().canonicalize()?;

            let mod_item = catalog
                .get_mod_mut(category, mod_name)
                .ok_or_else(|| AppError::NotFound(format!("Mod '{}' no encontrado", mod_name)))?;

            if mod_item.components.len() < 2 {
                return Err(AppError::OperationDenied(
                    "Un paquete debe conservar al menos una parte; usa Eliminar mod para quitarlo completo.".into(),
                ));
            }
            let pos = mod_item
                .components
                .iter()
                .position(|c| c.id == component_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Componente '{}' no encontrado", component_id))
                })?;
            let sub_name = mod_item.components[pos].source_subdir.clone().ok_or_else(|| {
                AppError::OperationDenied(
                    "Solo se pueden quitar de forma individual las partes instaladas en subcarpeta aislada.".into(),
                )
            })?;

            let was_deployed = mod_item.is_active;
            let removed = mod_item.components.remove(pos);
            let mod_dir = PathBuf::from(&mod_item.path);
            let sub_dir = crate::engine::storage::checked_join(&mod_dir, &sub_name)?;
            if sub_dir.exists() {
                let mod_canon = mod_dir.canonicalize()?;
                let sub_canon = sub_dir.canonicalize()?;
                if !sub_canon.starts_with(&mod_canon) || !sub_canon.starts_with(&library_canon) {
                    return Err(AppError::OperationDenied(
                        "La subcarpeta del componente está fuera de la biblioteca.".into(),
                    ));
                }
                fs::remove_dir_all(&sub_canon)?;
            }

            let prefix = format!("{}/", sub_name.trim_matches(['/', '\\']));
            mod_item.files.retain(|f| {
                let norm = f.replace('\\', "/");
                !norm.starts_with(&prefix) && !removed.files.iter().any(|rf| rf == f)
            });
            mod_item.preview_images.retain(|img| {
                let norm = img.replace('\\', "/");
                !norm.contains(&format!("/{prefix}"))
            });
            if let Some(ref cp) = removed.preview_image {
                let p = Path::new(cp);
                if p.starts_with(&mod_dir) && !p.starts_with(&sub_dir) {
                    let _ = fs::remove_file(p);
                }
                mod_item.preview_images.retain(|img| img != cp);
            }
            if mod_item
                .preview_image
                .as_deref()
                .is_some_and(|p| !Path::new(p).is_file())
            {
                mod_item.preview_image = GameCatalog::detect_preview_image(&mod_dir);
            }
            mod_item.is_active = was_deployed && mod_item.components.iter().any(|c| c.is_active);
            let calc_size = GameCatalog::calculate_dir_size(&mod_dir);
            if calc_size > 0 {
                mod_item.size_bytes = calc_size;
            }
            let cloned = mod_item.clone();

            if was_deployed {
                core.suppress_watcher_for(Duration::from_millis(1500));
                if cloned.is_active {
                    ModInstaller::activate_mod_with_cache(
                        profile,
                        &catalog,
                        category,
                        mod_name,
                        Some(&core.hash_cache),
                        false,
                    )?;
                } else {
                    ModInstaller::deactivate_mod_with_cache(
                        profile,
                        &catalog,
                        category,
                        mod_name,
                        Some(&core.hash_cache),
                        false,
                    )?;
                }
            }
            catalog.save(&cat_path)?;
            core.hash_cache.flush();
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
                core.suppress_watcher_for(Duration::from_millis(1500));
                ModInstaller::activate_mod_with_cache(
                    profile,
                    &catalog,
                    category,
                    mod_name,
                    Some(&core.hash_cache),
                    false,
                )?;
            }
            catalog.save(&cat_path)?;
            core.hash_cache.flush();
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
            core.suppress_watcher_for(Duration::from_millis(2000));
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
            core.hash_cache.flush();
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
                    let Ok(clean_rel) = crate::engine::storage::relative_path(&proposal.clean_name) else {
                        continue;
                    };
                    if clean_rel.components().count() != 1
                        || !profile
                            .categories
                            .iter()
                            .any(|c| c.id == proposal.primary_category)
                    {
                        continue;
                    }
                    let Ok(dest_mod_dir) = crate::engine::storage::checked_join(
                        &profile.get_library_dir(),
                        &format!("{}/{}", proposal.primary_category, proposal.clean_name),
                    ) else {
                        continue;
                    };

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
                                ..Default::default()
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
                let library = profile.get_library_dir().canonicalize()?;
                if old_dir.exists() && !old_dir.canonicalize()?.starts_with(&library) {
                    return Err(AppError::Custom(
                        "No se puede renombrar un mod fuera de su biblioteca".into(),
                    ));
                }
                let parent_dir = old_dir
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| profile.get_library_dir().join(category));
                let new_dir = crate::engine::storage::checked_join(&parent_dir, new_name)?;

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
                item.preview_images = item
                    .preview_images
                    .iter()
                    .map(|p| {
                        if let Ok(relative) = Path::new(p).strip_prefix(&old_dir) {
                            new_dir.join(relative).to_string_lossy().into_owned()
                        } else {
                            p.clone()
                        }
                    })
                    .collect();
                for c in &mut item.components {
                    if let Some(ref p) = c.preview_image {
                        if let Ok(relative) = Path::new(p).strip_prefix(&old_dir) {
                            c.preview_image =
                                Some(new_dir.join(relative).to_string_lossy().into_owned());
                        }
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
        let mut dirs = Vec::new();
        if let Some(cat) = profile.categories.iter().find(|c| c.id == "ReShade") {
            let td = cat.target_dir.trim_matches('/');
            if !td.is_empty() {
                dirs.push(crate::engine::storage::resolve_dir_case_insensitive(
                    &game_dir,
                    td,
                ));
            }
        }
        let bin_dir = crate::engine::storage::resolve_dir_case_insensitive(&game_dir, "Binaries/Win32");
        dirs.push(bin_dir);
        dirs.push(game_dir.clone());

        let probes = [
            "dxgi.dll",
            "dxgi.dll.disabled",
            "dxgi.dll.bak",
            "d3d11.dll",
            "d3d9.dll",
            "ReShade.ini",
        ];
        for dir in &dirs {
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
        dirs.into_iter().next().unwrap_or(game_dir)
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
        if new_path.trim().is_empty() || !Path::new(&new_path).is_dir() {
            return Err(AppError::NotFound(
                "Selecciona una carpeta de juego existente".into(),
            ));
        }

        if profiles.iter().all(|p| p.id != game_id) {
            if let Some(def_p) = crate::engine::profiles::get_default_profiles(&self.base_dir)
                .into_iter()
                .find(|p| p.id == game_id)
            {
                crate::engine::profiles::unmark_profile_dismissed(&self.base_dir, game_id);
                profiles.push(def_p);
            }
        }

        if let Some(p) = profiles.iter_mut().find(|p| p.id == game_id) {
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
                        "--proto",
                        "=https",
                        "--proto-redir",
                        "=https",
                        "--max-redirs",
                        "3",
                        "--max-time",
                        "15",
                        "--max-filesize",
                        "20971520",
                        "--output",
                    ])
                    .arg(download.path())
                    .arg("--")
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
                        "--proto",
                        "=https",
                        "--proto-redir",
                        "=https",
                        "--max-redirs",
                        "3",
                        "--max-time",
                        "15",
                        "--max-filesize",
                        "20971520",
                        "--output",
                    ])
                    .arg(download.path())
                    .arg("--")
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
                        let path_val = trimmed
                            .trim_start_matches("CurrentPresetPath=")
                            .trim()
                            .trim_matches('"');
                        let name = path_val
                            .rsplit(['/', '\\'])
                            .next()
                            .unwrap_or(path_val)
                            .trim();
                        if !name.is_empty() {
                            active_preset = Some(name.to_string());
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
            let game_path_key = crate::engine::profiles::normalized_game_path_key(&game.path);
            game.matched_profile_id = profiles
                .iter()
                .find(|p| {
                    p.steam_app_id.map(u64::from) == Some(game.app_id)
                        || (game_path_key.is_some()
                            && Path::new(&p.game_path).is_dir()
                            && crate::engine::profiles::normalized_game_path_key(&p.game_path)
                                == game_path_key)
                })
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
        let payload_path_key = crate::engine::profiles::normalized_game_path_key(&payload.game_path);
        if let Some(pos) = guard.iter().position(|p| {
            (payload.steam_app_id.is_some() && p.steam_app_id == payload.steam_app_id)
                || (payload_path_key.is_some()
                    && Path::new(&p.game_path).is_dir()
                    && crate::engine::profiles::normalized_game_path_key(&p.game_path)
                        == payload_path_key)
        }) {
            let mut profiles = guard.clone();
            let mut changed = false;
            if (!Path::new(&profiles[pos].game_path).is_dir()
                || profiles[pos].game_path.trim().is_empty())
                && Path::new(&payload.game_path).is_dir()
            {
                profiles[pos].game_path = payload.game_path.clone();
                changed = true;
            }
            if profiles[pos].nexus_domain.is_none() {
                if let Some(domain) = payload
                    .nexus_domain
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    profiles[pos].nexus_domain = Some(domain.to_ascii_lowercase());
                    changed = true;
                }
            }
            profiles[pos].update_installed_status();
            let matched = profiles[pos].clone();
            if changed {
                save_profiles(&self.base_dir, &profiles)?;
                *guard = profiles;
                self.refresh_watcher_paths(&guard)?;
            }
            return Ok(matched);
        }

        if let Some(app_id) = payload.steam_app_id {
            if let Some(mut official) =
                crate::engine::game_defs::load_default_profiles(&self.base_dir)
                    .into_iter()
                    .find(|p| p.steam_app_id == Some(app_id))
            {
                crate::engine::profiles::unmark_profile_dismissed(&self.base_dir, &official.id);
                if !payload.game_path.trim().is_empty() {
                    official.game_path = payload.game_path.clone();
                }
                official.update_installed_status();
                let mut profiles = guard.clone();
                profiles.push(official.clone());
                save_profiles(&self.base_dir, &profiles)?;
                *guard = profiles;
                self.refresh_watcher_paths(&guard)?;
                return Ok(official);
            }
        }
        let (detected_engine, detected_mod_folder) =
            crate::engine::game_defs::detect_engine_from_game_dir(Path::new(&payload.game_path));
        let mod_folder = {
            let trimmed = payload.mod_folder.trim();
            if trimmed.is_empty() || (trimmed == "mods" && detected_mod_folder.is_some()) {
                detected_mod_folder.unwrap_or_else(|| "mods".to_string())
            } else {
                trimmed.to_string()
            }
        };
        crate::engine::storage::relative_path(&mod_folder)?;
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
        let primary_cat_id = if detected_engine == GameEngineKind::Unreal {
            "Paks"
        } else {
            "Mods"
        };
        let file_patterns = if detected_engine == GameEngineKind::Unreal {
            vec![
                "*.pak".to_string(),
                "*.ucas".to_string(),
                "*.utoc".to_string(),
                "*.sig".to_string(),
                "*.json".to_string(),
            ]
        } else {
            vec!["*.*".to_string()]
        };
        let mut safe_reset_targets = vec![
            format!("{mod_folder}/*"),
            format!("{mod_folder}/**"),
        ];
        if detected_engine != GameEngineKind::Unreal {
            safe_reset_targets.push(format!("{mod_folder}/*.*"));
        }

        let profile = GameProfile {
            id: id.clone(),
            name: payload.name.clone(),
            nexus_domain: payload
                .nexus_domain
                .map(|d| d.trim().to_ascii_lowercase())
                .filter(|d| !d.is_empty()),
            engine: detected_engine,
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
                id: primary_cat_id.to_string(),
                label: "Mods Generales".to_string(),
                target_dir: mod_folder,
                file_patterns,
                primary_file: "".to_string(),
                slot_based: false,
            }],
            safe_reset_targets,
            supports_reshade: detected_engine == GameEngineKind::Unreal,
            supports_vortex_bridge: false,
            is_installed: PathBuf::from(&payload.game_path).exists(),
            recipe: None,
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
            crate::engine::profiles::mark_profile_dismissed(&self.base_dir, game_id);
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
            let p = Path::new(source_image_path);
            let meta = fs::metadata(p)?;
            if meta.len() > crate::engine::images::MAX_IMAGE_BYTES {
                return Err(AppError::Custom("La imagen supera 20 MiB".into()));
            }
            let bytes = fs::read(p)?;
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

    pub fn add_mod_gallery_image_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        source_image_path: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let p = Path::new(source_image_path);
            let meta = fs::metadata(p)?;
            if meta.len() > crate::engine::images::MAX_IMAGE_BYTES {
                return Err(AppError::Custom("La imagen supera 20 MiB".into()));
            }
            let bytes = fs::read(p)?;
            crate::engine::images::add_gallery_image(profile, category, mod_name, &bytes)
        })
    }

    pub fn set_active_mod_preview_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        image_path: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            crate::engine::images::set_active_preview(profile, category, mod_name, image_path)
        })
    }

    pub fn set_component_preview_image_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        component_id: &str,
        source_image_path: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let mut raw = Vec::new();
            std::io::Read::read_to_end(
                &mut fs::File::open(Path::new(source_image_path))?,
                &mut raw,
            )?;
            crate::engine::images::store_component_preview(
                profile,
                category,
                mod_name,
                component_id,
                &raw,
            )
        })
    }

    pub fn paste_component_preview_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        component_id: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let bytes = crate::engine::images::clipboard()?;
            crate::engine::images::store_component_preview(
                profile,
                category,
                mod_name,
                component_id,
                &bytes,
            )
        })
    }

    pub fn set_variant_preview_image_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        variant_id: &str,
        source_image_path: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let mut raw = Vec::new();
            std::io::Read::read_to_end(
                &mut fs::File::open(Path::new(source_image_path))?,
                &mut raw,
            )?;
            crate::engine::images::store_variant_preview(
                profile,
                category,
                mod_name,
                variant_id,
                &raw,
            )
        })
    }

    pub fn paste_variant_preview_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        variant_id: &str,
    ) -> Result<ModItem, AppError> {
        self.run_game_blocking(game_id, |_, profile| {
            let bytes = crate::engine::images::clipboard()?;
            crate::engine::images::store_variant_preview(
                profile,
                category,
                mod_name,
                variant_id,
                &bytes,
            )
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

    pub fn open_recipes_folder_sync(&self) -> Result<String, AppError> {
        let dir = crate::engine::game_defs::recipes_dir(&self.base_dir);
        fs::create_dir_all(&dir)?;
        crate::engine::platform::open_folder(&dir)?;
        Ok(dir.to_string_lossy().to_string())
    }

    pub fn reload_recipes_sync(&self) -> Result<(usize, Vec<String>), AppError> {
        let diagnostics = crate::engine::game_defs::list_recipe_diagnostics(&self.base_dir);
        let updated = crate::engine::profiles::load_profiles(&self.base_dir);
        let count = updated.len();
        {
            let mut guard = self
                .profiles
                .lock()
                .map_err(|e| AppError::Custom(e.to_string()))?;
            *guard = updated;
            self.refresh_watcher_paths(&guard)?;
        }
        Ok((count, diagnostics))
    }

    pub fn get_recipe_source_sync(&self, game_id: &str) -> Result<RecipeSourceDocument, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego no encontrado: {game_id}")))?;
        crate::engine::game_defs::load_recipe_source(&self.base_dir, &profile)
            .map_err(AppError::Custom)
    }

    pub fn save_recipe_source_sync(
        &self,
        game_id: &str,
        content: &str,
        is_json: bool,
    ) -> Result<(String, usize, Vec<String>), AppError> {
        let parsed_id =
            crate::engine::game_defs::validate_recipe_content(content, is_json, &self.base_dir)
                .map_err(AppError::Custom)?;
        if parsed_id != game_id {
            return Err(AppError::Custom(format!(
                "El campo id ('{parsed_id}') debe coincidir con el juego activo ('{game_id}')."
            )));
        }

        let dir = crate::engine::game_defs::recipes_dir(&self.base_dir);
        fs::create_dir_all(&dir)?;
        let (ext, other_ext) = if is_json {
            ("json", "toml")
        } else {
            ("toml", "json")
        };
        let target = dir.join(format!("{game_id}.{ext}"));
        let opposite = dir.join(format!("{game_id}.{other_ext}"));
        crate::engine::storage::atomic_write(&target, content.as_bytes())?;
        if opposite.is_file() {
            let _ = fs::remove_file(&opposite);
        }

        let (count, diagnostics) = self.reload_recipes_sync()?;
        Ok((target.to_string_lossy().to_string(), count, diagnostics))
    }

    pub fn reset_recipe_override_sync(
        &self,
        game_id: &str,
    ) -> Result<(usize, Vec<String>), AppError> {
        if crate::engine::game_defs::embedded_game_def_source(game_id).is_none() {
            return Err(AppError::Custom(format!(
                "El juego '{game_id}' no tiene receta integrada para restaurar."
            )));
        }
        let rel = crate::engine::storage::relative_path(game_id)?;
        if rel.components().count() != 1 {
            return Err(AppError::Custom(format!(
                "ID de receta inválido '{game_id}'."
            )));
        }
        let dir = crate::engine::game_defs::recipes_dir(&self.base_dir);
        for ext in ["toml", "json"] {
            let candidate = dir.join(format!("{game_id}.{ext}"));
            if candidate.is_file() {
                fs::remove_file(&candidate)?;
            }
        }
        self.reload_recipes_sync()
    }

    pub fn find_missing_dependencies_sync(
        &self,
        game_id: &str,
        mod_name: &str,
        nexus_mod_id: Option<u64>,
        mod_files: &[String],
        nexus_requirements: &[crate::engine::nexus::NexusModRequirement],
    ) -> Vec<crate::engine::recipes::MissingDependency> {
        let Some(profile) = self.get_profile(game_id) else {
            return Vec::new();
        };
        let cat_path = self.get_catalog_path(&profile);
        let catalog = GameCatalog::load_or_create(&cat_path).unwrap_or_default();
        crate::engine::recipes::find_missing_dependencies(
            &profile,
            &catalog,
            mod_name,
            nexus_mod_id,
            mod_files,
            nexus_requirements,
        )
    }

    pub async fn sync_remote_recipes(
        &self,
        repo: Option<String>,
    ) -> Result<RemoteRecipeSyncReport, AppError> {
        #[derive(Deserialize)]
        struct GhContentEntry {
            name: String,
            #[serde(rename = "type")]
            kind: String,
            download_url: Option<String>,
        }

        let repo_slug = repo
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(crate::engine::game_defs::DEFAULT_RECIPES_REPO);
        if !repo_slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
            || repo_slug.split('/').count() != 2
        {
            return Err(AppError::Custom("Repositorio de recetas inválido".into()));
        }

        let client = reqwest::Client::builder()
            .user_agent(format!("ModControlerPro/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Custom(e.to_string()))?;

        let api_url = format!("https://api.github.com/repos/{repo_slug}/contents/recipes");
        let resp = client
            .get(&api_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("No se pudo consultar {repo_slug}: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Custom(format!(
                "GitHub devolvió {} al consultar {repo_slug}/recipes",
                resp.status()
            )));
        }

        let entries: Vec<GhContentEntry> = resp
            .json()
            .await
            .map_err(|e| AppError::Custom(format!("Respuesta inválida de GitHub: {e}")))?;

        let rec_dir = crate::engine::game_defs::recipes_dir(&self.base_dir);
        fs::create_dir_all(&rec_dir)?;

        let mut synced = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();

        for entry in entries {
            if entry.kind != "file" || entry.name.starts_with('_') {
                continue;
            }
            let lower = entry.name.to_ascii_lowercase();
            let is_json = lower.ends_with(".json");
            let is_toml = lower.ends_with(".toml");
            if !is_json && !is_toml {
                continue;
            }
            if crate::engine::storage::relative_path(&entry.name)
                .map(|p| p.components().count() != 1)
                .unwrap_or(true)
            {
                skipped += 1;
                continue;
            }
            let Some(dl_url) = entry.download_url.as_deref() else {
                skipped += 1;
                continue;
            };
            let parsed_url = match url::Url::parse(dl_url) {
                Ok(u)
                    if u.scheme() == "https"
                        && u.host_str() == Some("raw.githubusercontent.com") =>
                {
                    u
                }
                _ => {
                    errors.push(format!("{}: origen no permitido", entry.name));
                    continue;
                }
            };

            let body = match client.get(parsed_url).send().await {
                Ok(r) if r.status().is_success() => match r.text().await {
                    Ok(t) => t,
                    Err(e) => {
                        errors.push(format!("{}: {e}", entry.name));
                        continue;
                    }
                },
                Ok(r) => {
                    errors.push(format!("{}: HTTP {}", entry.name, r.status()));
                    continue;
                }
                Err(e) => {
                    errors.push(format!("{}: {e}", entry.name));
                    continue;
                }
            };

            if let Err(err) =
                crate::engine::game_defs::validate_recipe_content(&body, is_json, &self.base_dir)
            {
                errors.push(format!("{}: {err}", entry.name));
                continue;
            }

            let target = rec_dir.join(&entry.name);
            crate::engine::storage::atomic_write(&target, body.as_bytes())?;
            synced += 1;
        }

        let _ = self.reload_recipes_sync()?;
        Ok(RemoteRecipeSyncReport {
            synced,
            skipped,
            errors,
        })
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
            let mut catalog = GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
            if let Some(item) = catalog.get_mod_mut(category, mod_name) {
                ensure_non_conflicting_active_components(item);
            }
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
        if !["success", "info", "warning", "error"].contains(&level) || message.len() > 16000 {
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

    // --- Nexus Mods API & Auto-Enrichment ---

    pub fn nexus_get_account_sync(&self) -> Option<NexusAccountInfo> {
        self.nexus_auth().load_account()
    }

    pub fn nexus_logout_sync(&self) -> Result<(), AppError> {
        self.nexus_auth().clear()
    }

    pub async fn import_steam_game(
        &self,
        name: String,
        path: String,
        app_id: u64,
    ) -> Result<GameProfile, AppError> {
        let app_id_u32 = u32::try_from(app_id).ok();
        let is_official = app_id_u32.is_some_and(|aid| {
            crate::engine::game_defs::load_default_profiles(&self.base_dir)
                .iter()
                .any(|p| p.steam_app_id == Some(aid))
        });

        let already_exists = {
            let guard = self
                .profiles
                .lock()
                .map_err(|e| AppError::Custom(e.to_string()))?;
            let path_key = crate::engine::profiles::normalized_game_path_key(&path);
            guard.iter().any(|p| {
                (app_id_u32.is_some() && p.steam_app_id == app_id_u32)
                    || (path_key.is_some()
                        && Path::new(&p.game_path).is_dir()
                        && crate::engine::profiles::normalized_game_path_key(&p.game_path)
                            == path_key)
            })
        };

        let resolved_domain = if !is_official && !already_exists {
            let api_key = self.nexus_auth().load_api_key();
            self.nexus_client
                .resolve_game_domain(&name, api_key.as_deref())
                .await
                .ok()
                .flatten()
        } else {
            None
        };

        let profile = self.add_custom_game_sync(NewCustomGamePayload {
            name: crate::engine::nexus::clean_game_title_for_nexus(&name),
            game_path: path,
            exe_name: String::new(),
            mod_folder: String::new(),
            icon: Some("Gamepad2".to_string()),
            banner_color: None,
            steam_app_id: app_id_u32,
            nexus_domain: resolved_domain,
        })?;

        let _ = self.resolve_game_images_sync(&profile.id, true);
        Ok(profile)
    }

    pub async fn import_steam_games_batch(
        &self,
        games: Vec<(String, String, u64)>,
    ) -> Result<Vec<GameProfile>, AppError> {
        let mut imported = Vec::with_capacity(games.len());
        for (name, path, app_id) in games {
            if let Ok(prof) = self.import_steam_game(name, path, app_id).await {
                imported.push(prof);
            }
        }
        Ok(imported)
    }

    pub fn set_game_nexus_domain_sync(
        &self,
        game_id: &str,
        raw_domain: Option<String>,
    ) -> Result<GameProfile, AppError> {
        let normalized = match raw_domain {
            Some(raw) if !raw.trim().is_empty() => {
                let slug = crate::engine::nexus::sanitize_nexus_domain_input(&raw).ok_or_else(
                    || {
                        AppError::Custom(
                            "Dominio de Nexus inválido. Usa un slug (ej. darksouls2) o una URL de nexusmods.com."
                                .into(),
                        )
                    },
                )?;
                Some(slug)
            }
            _ => None,
        };

        let mut guard = self
            .profiles
            .lock()
            .map_err(|e| AppError::Custom(e.to_string()))?;
        let mut profiles = guard.clone();
        let pos = profiles
            .iter()
            .position(|p| p.id == game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        profiles[pos].nexus_domain = normalized;
        let updated = profiles[pos].clone();
        save_profiles(&self.base_dir, &profiles)?;
        *guard = profiles;
        Ok(updated)
    }

    pub async fn resolve_and_save_game_nexus_domain(
        &self,
        game_id: &str,
    ) -> Result<Option<GameProfile>, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let api_key = self.nexus_auth().load_api_key();
        let resolved = self
            .nexus_client
            .resolve_game_domain(&profile.name, api_key.as_deref())
            .await?;
        if let Some(domain) = resolved {
            let updated = self.set_game_nexus_domain_sync(game_id, Some(domain))?;
            Ok(Some(updated))
        } else {
            Ok(None)
        }
    }

    pub fn register_nxm_protocol_sync(&self) -> Result<String, AppError> {
        register_nxm_protocol()
    }

    pub async fn nexus_login_with_api_key(
        &self,
        api_key: String,
    ) -> Result<NexusAccountInfo, AppError> {
        let account = self.nexus_client.validate_api_key(&api_key).await?;
        self.nexus_auth().save(&api_key, &account)?;
        Ok(account)
    }

    fn resolve_nexus_domain_for_game(&self, game_id: &str) -> Result<String, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        profile
            .nexus_domain
            .clone()
            .or_else(|| crate::engine::vortex::nexus_game_slug(&profile.id).map(ToString::to_string))
            .ok_or_else(|| {
                AppError::Custom(format!(
                    "'{}' no tiene dominio de Nexus Mods configurado.",
                    profile.name
                ))
            })
    }

    pub async fn nexus_browse_mods(
        &self,
        game_id: &str,
        search: Option<String>,
        sort: NexusSort,
        sort_direction: NexusSortDirection,
        filters: NexusBrowseFilters,
        offset: u32,
        count: u32,
    ) -> Result<NexusBrowsePage, AppError> {
        let domain = self.resolve_nexus_domain_for_game(game_id)?;
        let api_key = self.nexus_auth().load_api_key();
        let query = NexusBrowseQuery {
            game_domain: domain,
            search,
            sort,
            sort_direction,
            filters,
            offset,
            count,
        };
        self.nexus_client
            .browse_mods(&query, api_key.as_deref())
            .await
    }

    pub async fn nexus_get_game_facets(&self, game_id: &str) -> Result<NexusGameFacets, AppError> {
        let domain = self.resolve_nexus_domain_for_game(game_id)?;
        let api_key = self.nexus_auth().load_api_key();
        self.nexus_client
            .fetch_game_facets(&domain, api_key.as_deref())
            .await
    }

    pub async fn nexus_get_mod_detail(
        &self,
        game_domain: &str,
        mod_id: u64,
    ) -> Result<NexusModDetail, AppError> {
        let api_key = self.nexus_auth().load_api_key();
        self.nexus_client
            .get_mod_detail(game_domain, mod_id, api_key.as_deref())
            .await
    }

    pub async fn nexus_cache_thumbnail(
        &self,
        url: &str,
        cache_key: &str,
    ) -> Result<PathBuf, AppError> {
        let cache_dir = self.base_dir.join("cache").join("nexus_thumbs");
        self.nexus_client
            .cache_remote_image(url, &cache_dir, cache_key)
            .await
    }

    pub fn nexus_cache_size_bytes_sync(&self) -> u64 {
        let mut total = 0u64;
        for sub in ["nexus_downloads", "nexus_thumbs"] {
            let dir = self.base_dir.join("cache").join(sub);
            if !dir.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    if let Ok(meta) = entry.metadata() {
                        if meta.is_file() {
                            total = total.saturating_add(meta.len());
                        }
                    }
                }
            }
        }
        total
    }

    pub fn clear_nexus_cache_sync(&self) -> Result<(usize, u64), AppError> {
        let mut removed = 0usize;
        let mut freed = 0u64;
        for sub in ["nexus_downloads", "nexus_thumbs"] {
            let dir = self.base_dir.join("cache").join(sub);
            if !dir.is_dir() {
                continue;
            }
            let dir_canon = dir.canonicalize()?;
            for entry in fs::read_dir(&dir)?.flatten() {
                let path = entry.path();
                if let Ok(canon) = path.canonicalize() {
                    if canon.starts_with(&dir_canon) && canon.is_file() {
                        let size = fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);
                        fs::remove_file(&canon)?;
                        removed += 1;
                        freed = freed.saturating_add(size);
                    }
                }
            }
        }
        Ok((removed, freed))
    }

    async fn fetch_nexus_image_with_cache(
        &self,
        url: &str,
        cache_keys: &[String],
    ) -> Option<Vec<u8>> {
        let cache_dir = self.base_dir.join("cache").join("nexus_thumbs");
        for key in cache_keys {
            let safe_key: String = key
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            for ext in ["jpg", "png", "webp"] {
                let cached = cache_dir.join(format!("{safe_key}.{ext}"));
                if cached.is_file() {
                    if let Ok(bytes) = fs::read(&cached) {
                        if crate::engine::images::decode_bytes(&bytes).is_ok() {
                            return Some(bytes);
                        }
                    }
                }
            }
        }
        self.nexus_client.fetch_image_bytes(url).await.ok()
    }

    pub fn install_nexus_archive_grouped_sync(
        &self,
        game_id: &str,
        detail: &NexusModDetail,
        file: &NexusModFile,
        archive_path: &Path,
    ) -> Result<(String, String, bool, bool), AppError> {
        let proposal = self.analyze_archive_sync(game_id, &archive_path.to_string_lossy())?;
        let sanitize_title = |raw: &str| -> String {
            raw.chars()
                .map(|c| {
                    if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let clean_mod_title = sanitize_title(detail.summary.name.trim());
        let clean_file_title = sanitize_title(file.name.trim());
        let comp_label = if !clean_file_title.is_empty() {
            clean_file_title.clone()
        } else if !file.file_name.trim().is_empty() {
            file.file_name.clone()
        } else {
            format!("Archivo #{}", file.file_id)
        };
        let subdir_name = format!("nx_{}", file.file_id);

        self.run_game_blocking(game_id, |core, profile| {
            let preserve_subfolders = !proposal.components.is_empty()
                || !proposal.variants.is_empty()
                || profile.engine == GameEngineKind::Unity;
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let library_dir = profile.get_library_dir();
            fs::create_dir_all(&library_dir)?;
            let library_canon = library_dir.canonicalize()?;

            let existing_loc = catalog.categories.iter().find_map(|(cat_name, mods)| {
                mods.iter().find_map(|(m_name, item)| {
                    (item.nexus_mod_id == Some(detail.summary.mod_id))
                        .then(|| (cat_name.clone(), m_name.clone()))
                })
            });

            if let Some((existing_cat, existing_name)) = existing_loc {
                let mut existing = catalog
                    .categories
                    .get(&existing_cat)
                    .and_then(|m| m.get(&existing_name))
                    .cloned()
                    .ok_or_else(|| AppError::NotFound(format!("Mod '{existing_name}' no encontrado")))?;

                if existing.components.is_empty() {
                    let legacy_files: Vec<String> = existing.library_files().cloned().collect();
                    let legacy_id = existing
                        .nexus_file_id
                        .map(|id| format!("nx_{id}"))
                        .unwrap_or_else(|| "nx_legacy".to_string());
                    let legacy_nx_cat = existing
                        .nexus_file_id
                        .and_then(|fid| detail.files.iter().find(|f| f.file_id == fid))
                        .map(|f| f.category.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| existing.nexus_mod_id.map(|_| "MAIN".to_string()));
                    existing.components.push(ModComponent {
                        id: legacy_id,
                        name: existing.name.clone(),
                        category: existing.category.clone(),
                        files: legacy_files,
                        is_active: existing.is_active,
                        preview_image: None,
                        source_subdir: None,
                        nexus_file_id: existing.nexus_file_id,
                        nexus_version: existing.nexus_version.clone(),
                        nexus_category: legacy_nx_cat,
                    });
                }

                let mut mod_dir = PathBuf::from(&existing.path);
                if !mod_dir.exists() {
                    mod_dir = crate::engine::storage::checked_join(
                        &library_dir,
                        &format!("{existing_cat}/{existing_name}"),
                    )?;
                    fs::create_dir_all(&mod_dir)?;
                    existing.path = mod_dir.to_string_lossy().to_string();
                }

                let was_deployed = existing.is_active;
                let existing_comp_idx = existing.components.iter().position(|c| {
                    c.nexus_file_id == Some(file.file_id) || c.id == subdir_name
                });
                let was_same_file = existing_comp_idx.is_some();
                let was_same_active = existing_comp_idx
                    .is_some_and(|idx| existing.components[idx].is_active);
                let old_comp_preview = existing_comp_idx
                    .and_then(|idx| existing.components[idx].preview_image.clone());

                let sub_dir = crate::engine::storage::checked_join(&mod_dir, &subdir_name)?;
                if sub_dir.exists() {
                    let mod_canon = mod_dir.canonicalize()?;
                    let sub_canon = sub_dir.canonicalize()?;
                    if !sub_canon.starts_with(&mod_canon) || !sub_canon.starts_with(&library_canon) {
                        return Err(AppError::OperationDenied(
                            "La subcarpeta del paquete está fuera de la biblioteca.".into(),
                        ));
                    }
                    fs::remove_dir_all(&sub_canon)?;
                }
                fs::create_dir_all(&sub_dir)?;

                let extracted_files = if preserve_subfolders {
                    Extractor::extract_archive_preserving_subfolders(
                        archive_path,
                        &sub_dir,
                        &proposal.file_mappings,
                    )?
                } else {
                    Extractor::extract_archive(archive_path, &sub_dir, &proposal.file_mappings)?
                };
                let rel_files: Vec<String> = extracted_files
                    .iter()
                    .filter_map(|f| {
                        f.strip_prefix(&mod_dir)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                    })
                    .collect();

                let sub_images = GameCatalog::detect_preview_images(&sub_dir);
                for img in &sub_images {
                    if !existing.preview_images.contains(img) {
                        existing.preview_images.push(img.clone());
                    }
                }
                let comp_preview = old_comp_preview
                    .filter(|p| Path::new(p).is_file())
                    .or_else(|| sub_images.first().cloned());

                let mut new_comp = ModComponent {
                    id: subdir_name.clone(),
                    name: comp_label,
                    category: proposal.primary_category.clone(),
                    files: rel_files,
                    is_active: false,
                    preview_image: comp_preview,
                    source_subdir: Some(subdir_name.clone()),
                    nexus_file_id: Some(file.file_id),
                    nexus_version: (!file.version.trim().is_empty())
                        .then(|| file.version.trim().to_string()),
                    nexus_category: (!file.category.trim().is_empty())
                        .then(|| file.category.trim().to_string()),
                };

                let comp_is_active = if was_same_file {
                    was_same_active && was_deployed
                } else {
                    false
                };
                new_comp.is_active = comp_is_active;

                if let Some(idx) = existing_comp_idx {
                    existing.components[idx] = new_comp;
                } else {
                    existing.components.push(new_comp);
                }

                if existing.components.len() == 1 && !proposal.variants.is_empty() {
                    let prev_active = existing.active_variant_id.clone();
                    existing.variants = proposal.variants.clone();
                    existing.active_variant_id = prev_active
                        .filter(|id| existing.variants.iter().any(|v| &v.id == id))
                        .or_else(|| existing.variants.first().map(|v| v.id.clone()));
                }

                let mut merged_files = Vec::new();
                for c in &existing.components {
                    for f in &c.files {
                        if !merged_files.contains(f) {
                            merged_files.push(f.clone());
                        }
                    }
                }
                existing.files = merged_files;
                existing.is_active = was_deployed && existing.components.iter().any(|c| c.is_active);
                existing.is_orphaned = !existing.has_library_files(&mod_dir);
                let calc_size = GameCatalog::calculate_dir_size(&mod_dir);
                if calc_size > 0 {
                    existing.size_bytes = calc_size;
                }
                existing.nexus_adult_content = detail.summary.adult_content;
                catalog.add_or_update(existing.clone());
                catalog.save(&cat_path)?;

                if existing.is_active && was_same_file && comp_is_active {
                    core.suppress_watcher_for(Duration::from_millis(1500));
                    ModInstaller::activate_mod_with_cache(
                        profile,
                        &catalog,
                        &existing_cat,
                        &existing_name,
                        Some(&core.hash_cache),
                        false,
                    )?;
                    core.hash_cache.flush();
                }

                return Ok((existing_cat, existing_name, !was_same_file, was_same_file));
            }

            let base_name = if !clean_mod_title.is_empty() {
                clean_mod_title.clone()
            } else {
                comp_label.clone()
            };
            let collides = |candidate: &str| -> bool {
                catalog
                    .categories
                    .get(&proposal.primary_category)
                    .and_then(|c| c.get(candidate))
                    .is_some_and(|existing| existing.nexus_mod_id != Some(detail.summary.mod_id))
            };
            let target_name = if !collides(&base_name) {
                base_name
            } else {
                format!("{base_name} (#{})", detail.summary.mod_id)
            };

            let rel_name = crate::engine::storage::relative_path(&target_name)?;
            if rel_name.components().count() != 1 {
                return Err(AppError::Custom("Nombre de paquete inválido".into()));
            }
            let dest_mod_dir = crate::engine::storage::checked_join(
                &library_dir,
                &format!("{}/{}", proposal.primary_category, target_name),
            )?;
            let sub_dir = crate::engine::storage::checked_join(&dest_mod_dir, &subdir_name)?;
            fs::create_dir_all(&sub_dir)?;

            let extracted_files = if preserve_subfolders {
                Extractor::extract_archive_preserving_subfolders(
                    archive_path,
                    &sub_dir,
                    &proposal.file_mappings,
                )?
            } else {
                Extractor::extract_archive(archive_path, &sub_dir, &proposal.file_mappings)?
            };
            let rel_files: Vec<String> = extracted_files
                .iter()
                .filter_map(|f| {
                    f.strip_prefix(&dest_mod_dir)
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                })
                .collect();

            let sub_images = GameCatalog::detect_preview_images(&sub_dir);
            let all_images = GameCatalog::detect_preview_images(&dest_mod_dir);
            let comp = ModComponent {
                id: subdir_name.clone(),
                name: comp_label,
                category: proposal.primary_category.clone(),
                files: rel_files.clone(),
                is_active: false,
                preview_image: sub_images.first().cloned(),
                source_subdir: Some(subdir_name),
                nexus_file_id: Some(file.file_id),
                nexus_version: (!file.version.trim().is_empty())
                    .then(|| file.version.trim().to_string()),
                nexus_category: (!file.category.trim().is_empty())
                    .then(|| file.category.trim().to_string()),
            };

            let size_bytes = {
                let s = GameCatalog::calculate_dir_size(&dest_mod_dir);
                if s > 0 {
                    s
                } else {
                    fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0)
                }
            };
            let mod_item = ModItem {
                name: target_name.clone(),
                category: proposal.primary_category.clone(),
                files: rel_files,
                source_archive: Some(archive_path.to_string_lossy().into_owned()),
                path: dest_mod_dir.to_string_lossy().into_owned(),
                is_active: false,
                is_orphaned: false,
                size_bytes,
                is_adopted: false,
                quarantine_path: None,
                preview_image: all_images.first().cloned(),
                preview_images: all_images,
                components: vec![comp],
                variants: proposal.variants.clone(),
                active_variant_id: proposal.variants.first().map(|v| v.id.clone()),
                imported_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                preview_hidden: false,
                preview_is_custom: false,
                preview_revision: 0,
                nexus_game_domain: Some(detail.summary.game_domain.clone()),
                nexus_mod_id: Some(detail.summary.mod_id),
                nexus_file_id: Some(file.file_id),
                nexus_version: (!file.version.trim().is_empty())
                    .then(|| file.version.trim().to_string()),
                nexus_latest_version: (!detail.summary.version.trim().is_empty())
                    .then(|| detail.summary.version.trim().to_string()),
                nexus_author: (!detail.summary.author.trim().is_empty())
                    .then(|| detail.summary.author.clone()),
                nexus_summary: (!detail.summary.summary.trim().is_empty())
                    .then(|| detail.summary.summary.clone()),
                nexus_adult_content: detail.summary.adult_content,
            };

            if !mod_item.has_library_files(&dest_mod_dir) {
                return Err(AppError::Custom(
                    "La importación no produjo todos los archivos del mod; el catálogo no se ha actualizado".into(),
                ));
            }
            catalog.add_or_update(mod_item);
            catalog.save(&cat_path)?;

            Ok((proposal.primary_category, target_name, false, false))
        })
    }

    fn apply_nexus_metadata_and_cover_sync(
        &self,
        game_id: &str,
        category: &str,
        mod_name: &str,
        detail: &NexusModDetail,
        file_id: Option<u64>,
        cover_bytes: Option<Vec<u8>>,
        force_cover: bool,
        gallery_images: Vec<(String, Vec<u8>)>,
    ) -> Result<(ModItem, bool, usize), AppError> {
        let mut cover_applied = false;
        let mut gallery_saved = 0usize;

        if let Some(ref bytes) = cover_bytes {
            let should_store = self.run_game_blocking(game_id, |core, profile| {
                let catalog = GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
                let item = catalog
                    .categories
                    .get(category)
                    .and_then(|c| c.get(mod_name))
                    .ok_or_else(|| AppError::NotFound(format!("Mod '{mod_name}' no encontrado")))?;
                let has_dedicated_preview = item.preview_image.as_deref().is_some_and(|p| {
                    let path = Path::new(p);
                    path.is_file()
                        && path.parent().is_some_and(|parent| parent == Path::new(&item.path))
                        && path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| {
                                let low = n.to_ascii_lowercase();
                                low.starts_with("preview.") || low.starts_with("gallery_")
                            })
                });
                Ok(!item.preview_hidden && (force_cover || (!item.preview_is_custom && !has_dedicated_preview)))
            })?;
            if should_store {
                let lock = self.catalog_lock(game_id)?;
                let _guard = lock.lock().map_err(|e| AppError::Custom(e.to_string()))?;
                let profile = self
                    .get_profile(game_id)
                    .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
                if crate::engine::images::store_with_origin(
                    &profile,
                    category,
                    mod_name,
                    bytes,
                    false,
                )
                .is_ok()
                {
                    cover_applied = true;
                }
            }
        }

        if !gallery_images.is_empty() {
            let lock = self.catalog_lock(game_id)?;
            let _guard = lock.lock().map_err(|e| AppError::Custom(e.to_string()))?;
            let profile = self
                .get_profile(game_id)
                .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
            let existing_imgs = GameCatalog::load_or_create(&self.get_catalog_path(&profile))?
                .categories
                .get(category)
                .and_then(|c| c.get(mod_name))
                .map(|m| m.preview_images.clone())
                .unwrap_or_default();
            for (stem, bytes) in gallery_images {
                let already_saved = existing_imgs.iter().any(|p| p.contains(&stem));
                if !already_saved
                    && crate::engine::images::add_named_gallery_image(
                        &profile,
                        category,
                        mod_name,
                        &stem,
                        &bytes,
                    )
                    .is_ok()
                {
                    gallery_saved += 1;
                }
            }
        }

        let updated = self.run_game_blocking(game_id, |core, profile| {
            let cat_path = core.get_catalog_path(profile);
            let mut catalog = GameCatalog::load_or_create(&cat_path)?;
            let item = catalog
                .get_mod_mut(category, mod_name)
                .ok_or_else(|| AppError::NotFound(format!("Mod '{mod_name}' no encontrado")))?;
            item.nexus_game_domain = Some(detail.summary.game_domain.clone());
            item.nexus_mod_id = Some(detail.summary.mod_id);
            item.nexus_adult_content = detail.summary.adult_content;
            if file_id.is_some() && item.components.len() <= 1 {
                item.nexus_file_id = file_id;
            }
            let installed_ver = file_id
                .and_then(|fid| detail.files.iter().find(|f| f.file_id == fid))
                .map(|f| f.version.trim())
                .filter(|v| !v.is_empty())
                .unwrap_or(detail.summary.version.trim());
            if !installed_ver.is_empty() && item.components.len() <= 1 {
                item.nexus_version = Some(installed_ver.to_string());
            }
            if !detail.summary.version.trim().is_empty() {
                item.nexus_latest_version = Some(detail.summary.version.trim().to_string());
            }
            if !detail.summary.author.trim().is_empty() {
                item.nexus_author = Some(detail.summary.author.clone());
            }
            if !detail.summary.summary.trim().is_empty() {
                item.nexus_summary = Some(detail.summary.summary.clone());
            }
            for comp in &mut item.components {
                if let Some(fid) = comp.nexus_file_id {
                    if let Some(nf) = detail.files.iter().find(|f| f.file_id == fid) {
                        if comp.nexus_category.is_none() && !nf.category.trim().is_empty() {
                            comp.nexus_category = Some(nf.category.trim().to_string());
                        }
                        if comp.nexus_version.is_none() && !nf.version.trim().is_empty() {
                            comp.nexus_version = Some(nf.version.trim().to_string());
                        }
                    }
                } else if comp.nexus_category.is_none() && comp.id.starts_with("nx_") {
                    comp.nexus_category = Some("MAIN".to_string());
                }
            }
            let updated = item.clone();
            catalog.save(&cat_path)?;
            Ok(updated)
        })?;

        Ok((updated, cover_applied, gallery_saved))
    }

    pub async fn nexus_install_mod_file(
        &self,
        game_id: &str,
        detail: &NexusModDetail,
        file: &NexusModFile,
        nxm_key: Option<String>,
        nxm_expires: Option<u64>,
    ) -> Result<ModItem, AppError> {
        self.nexus_install_mod_file_with_progress(
            game_id,
            detail,
            file,
            nxm_key,
            nxm_expires,
            |_, _, _| {},
        )
        .await
    }

    pub async fn nexus_install_mod_file_with_progress<F>(
        &self,
        game_id: &str,
        detail: &NexusModDetail,
        file: &NexusModFile,
        nxm_key: Option<String>,
        nxm_expires: Option<u64>,
        on_progress: F,
    ) -> Result<ModItem, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        self.nexus_install_mod_file_with_options(
            game_id,
            detail,
            file,
            nxm_key,
            nxm_expires,
            NexusInstallNameMode::ModAndFile,
            on_progress,
        )
        .await
    }

    pub async fn nexus_install_mod_file_with_options<F>(
        &self,
        game_id: &str,
        detail: &NexusModDetail,
        file: &NexusModFile,
        nxm_key: Option<String>,
        nxm_expires: Option<u64>,
        name_mode: NexusInstallNameMode,
        on_progress: F,
    ) -> Result<ModItem, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        let opts = NexusInstallOptions {
            name_mode,
            ..Default::default()
        };
        let outcome = self
            .nexus_install_mod_file_detailed(
                game_id,
                detail,
                file,
                nxm_key,
                nxm_expires,
                &opts,
                on_progress,
            )
            .await?;
        Ok(outcome.item)
    }

    pub fn nexus_download_archive_path(&self, mod_id: u64, file: &NexusModFile) -> PathBuf {
        self.base_dir
            .join("cache")
            .join("nexus_downloads")
            .join(safe_nexus_archive_filename(mod_id, file))
    }

    pub fn find_cached_nexus_download(&self, mod_id: u64, file: &NexusModFile) -> Option<PathBuf> {
        let path = self.nexus_download_archive_path(mod_id, file);
        let meta = fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() == 0 {
            return None;
        }
        if file.size_bytes == 0 || meta.len().abs_diff(file.size_bytes) <= 4096 {
            Some(path)
        } else {
            None
        }
    }

    pub async fn nexus_install_mod_file_detailed<F>(
        &self,
        game_id: &str,
        detail: &NexusModDetail,
        file: &NexusModFile,
        nxm_key: Option<String>,
        nxm_expires: Option<u64>,
        opts: &NexusInstallOptions,
        mut on_progress: F,
    ) -> Result<NexusInstallOutcome, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        let downloads_dir = self.base_dir.join("cache").join("nexus_downloads");
        let cached_path = opts
            .reuse_cached_download
            .then(|| self.find_cached_nexus_download(detail.summary.mod_id, file))
            .flatten();

        let (archive_path, reused_cached_download) = if let Some(existing_path) = cached_path {
            let size = fs::metadata(&existing_path)
                .map(|m| m.len())
                .unwrap_or(file.size_bytes);
            on_progress(size, Some(size), "Usando archivo ya descargado...");
            (existing_path, true)
        } else {
            let api_key = self.nexus_auth().load_api_key().ok_or_else(|| {
                AppError::OperationDenied(
                    "Conecta tu cuenta de Nexus Mods en Configuración -> Nexus Mods para descargar.".into(),
                )
            })?;

            on_progress(0, None, "Solicitando enlace CDN...");
            let links = self
                .nexus_client
                .get_download_links(
                    &detail.summary.game_domain,
                    detail.summary.mod_id,
                    file.file_id,
                    &api_key,
                    nxm_key.as_deref(),
                    nxm_expires,
                )
                .await?;

            let download_url = links
                .first()
                .map(|l| l.uri.as_str())
                .ok_or_else(|| AppError::Custom("No se encontró espejo CDN disponible".into()))?;

            let download_dest = self.nexus_download_archive_path(detail.summary.mod_id, file);
            let path = self
                .nexus_client
                .download_to_path_with_progress(download_url, &download_dest, |dl, tot| {
                    on_progress(dl, tot, "Descargando");
                })
                .await?;
            (path, false)
        };

        on_progress(file.size_bytes, Some(file.size_bytes), "Analizando e instalando...");
        let (target_category, target_name, added_to_package, updated_existing) =
            if opts.group_by_mod_id {
                self.install_nexus_archive_grouped_sync(game_id, detail, file, &archive_path)?
            } else {
                let mut proposal =
                    self.analyze_archive_sync(game_id, &archive_path.to_string_lossy())?;
                let sanitize_title = |raw: &str| -> String {
                    raw.chars()
                        .map(|c| {
                            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                                ' '
                            } else {
                                c
                            }
                        })
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                };

                let existing_for_file = self
                    .run_game_blocking(game_id, |core, profile| {
                        let catalog =
                            GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
                        for mods in catalog.categories.values() {
                            for item in mods.values() {
                                if item.nexus_mod_id == Some(detail.summary.mod_id)
                                    && item.nexus_file_id == Some(file.file_id)
                                {
                                    return Ok(Some((item.category.clone(), item.name.clone())));
                                }
                            }
                        }
                        Ok(None)
                    })
                    .ok()
                    .flatten();

                let mut was_updated = false;
                if let Some((existing_cat, existing_name)) = existing_for_file {
                    proposal.primary_category = existing_cat;
                    proposal.clean_name = existing_name;
                    was_updated = true;
                } else {
                    let clean_mod_title = sanitize_title(detail.summary.name.trim());
                    let clean_file_title = sanitize_title(file.name.trim());
                    let resolved = resolve_nexus_install_name(
                        &clean_mod_title,
                        &clean_file_title,
                        detail.files.len(),
                        opts.name_mode,
                    );
                    if !resolved.is_empty() {
                        proposal.clean_name = resolved;
                    }
                    let final_cat = proposal.primary_category.clone();
                    let base_name = proposal.clean_name.clone();
                    if let Ok(disambiguated) = self.run_game_blocking(game_id, |core, profile| {
                        let catalog =
                            GameCatalog::load_or_create(&core.get_catalog_path(profile))?;
                        let collides = |candidate: &str| -> bool {
                            catalog
                                .categories
                                .get(&final_cat)
                                .and_then(|c| c.get(candidate))
                                .is_some_and(|existing| {
                                    existing.nexus_mod_id != Some(detail.summary.mod_id)
                                        || existing.nexus_file_id != Some(file.file_id)
                                })
                        };
                        if !collides(&base_name) {
                            return Ok(base_name);
                        }
                        if !clean_file_title.is_empty()
                            && !base_name.eq_ignore_ascii_case(&clean_file_title)
                        {
                            let with_file = format!("{base_name} - {clean_file_title}");
                            if !collides(&with_file) {
                                return Ok(with_file);
                            }
                        }
                        Ok(format!("{base_name} (#{})", file.file_id))
                    }) {
                        proposal.clean_name = disambiguated;
                    }
                }

                let cat = proposal.primary_category.clone();
                let name = proposal.clean_name.clone();
                self.install_proposal_sync(game_id, proposal)?;
                (cat, name, false, was_updated)
            };

        let domain_key = detail.summary.game_domain.trim().to_ascii_lowercase();
        let mod_id = detail.summary.mod_id;
        let force_cover = opts.preferred_cover_url.is_some();

        let mut used_cover_url: Option<String> = None;
        let mut cover_bytes: Option<Vec<u8>> = None;
        if let Some(ref pref) = opts.preferred_cover_url {
            let mut hints = Vec::new();
            if let Some(idx) = detail.gallery_urls.iter().position(|u| u == pref) {
                hints.push(format!("{domain_key}_{mod_id}_gal_{idx}"));
            }
            hints.push(format!("{domain_key}_{mod_id}"));
            if let Some(b) = self.fetch_nexus_image_with_cache(pref, &hints).await {
                used_cover_url = Some(pref.clone());
                cover_bytes = Some(b);
            }
        }
        if cover_bytes.is_none() {
            if let Some(ref pic_url) = detail.summary.picture_url {
                let hints = [
                    format!("{domain_key}_{mod_id}_gal_0"),
                    format!("{domain_key}_{mod_id}"),
                ];
                if let Some(b) = self.fetch_nexus_image_with_cache(pic_url, &hints).await {
                    used_cover_url = Some(pic_url.clone());
                    cover_bytes = Some(b);
                }
            }
        }
        if cover_bytes.is_none() {
            if let Some(ref thumb_url) = detail.summary.thumbnail_url {
                let hints = [format!("{domain_key}_{mod_id}")];
                if let Some(b) = self.fetch_nexus_image_with_cache(thumb_url, &hints).await {
                    used_cover_url = Some(thumb_url.clone());
                    cover_bytes = Some(b);
                }
            }
        }

        let mut gallery_images = Vec::new();
        if opts.save_gallery_images && detail.gallery_urls.len() > 1 {
            for (idx, url) in detail.gallery_urls.iter().enumerate() {
                if gallery_images.len() >= 5 {
                    break;
                }
                if used_cover_url.as_deref() == Some(url.as_str()) {
                    continue;
                }
                if let Some(bytes) = self
                    .fetch_nexus_image_with_cache(url, &[format!("{domain_key}_{mod_id}_gal_{idx}")])
                    .await
                {
                    gallery_images.push((format!("gallery_nx_{idx}"), bytes));
                }
            }
        }

        let (item, cover_applied, gallery_saved) = self.apply_nexus_metadata_and_cover_sync(
            game_id,
            &target_category,
            &target_name,
            detail,
            Some(file.file_id),
            cover_bytes,
            force_cover,
            gallery_images,
        )?;

        if opts.auto_clean_download && archive_path.starts_with(&downloads_dir) && archive_path.is_file() {
            let _ = fs::remove_file(&archive_path);
        }

        Ok(NexusInstallOutcome {
            item,
            added_to_package,
            updated_existing,
            cover_applied,
            gallery_saved,
            reused_cached_download,
        })
    }

    pub async fn nexus_install_from_nxm(
        &self,
        game_id: &str,
        link: &NxmLink,
    ) -> Result<ModItem, AppError> {
        self.nexus_install_from_nxm_with_progress(game_id, link, |_, _, _| {})
            .await
    }

    pub async fn nexus_install_from_nxm_with_progress<F>(
        &self,
        game_id: &str,
        link: &NxmLink,
        on_progress: F,
    ) -> Result<ModItem, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        self.nexus_install_from_nxm_with_options(
            game_id,
            link,
            NexusInstallNameMode::ModAndFile,
            on_progress,
        )
        .await
    }

    pub async fn nexus_install_from_nxm_with_options<F>(
        &self,
        game_id: &str,
        link: &NxmLink,
        name_mode: NexusInstallNameMode,
        on_progress: F,
    ) -> Result<ModItem, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        let opts = NexusInstallOptions {
            name_mode,
            ..Default::default()
        };
        let outcome = self
            .nexus_install_from_nxm_detailed(game_id, link, &opts, on_progress)
            .await?;
        Ok(outcome.item)
    }

    pub async fn nexus_install_from_nxm_detailed<F>(
        &self,
        game_id: &str,
        link: &NxmLink,
        opts: &NexusInstallOptions,
        mut on_progress: F,
    ) -> Result<NexusInstallOutcome, AppError>
    where
        F: FnMut(u64, Option<u64>, &str),
    {
        on_progress(0, None, "Consultando ficha en Nexus Mods...");
        let detail = self
            .nexus_get_mod_detail(&link.game_domain, link.mod_id)
            .await?;
        let chosen_file = if let Some(fid) = link.file_id {
            detail
                .files
                .iter()
                .find(|f| f.file_id == fid)
                .cloned()
                .unwrap_or_else(|| NexusModFile {
                    file_id: fid,
                    name: detail.summary.name.clone(),
                    version: detail.summary.version.clone(),
                    category: "MAIN".to_string(),
                    size_bytes: 0,
                    file_name: format!("{}-{}.zip", link.mod_id, fid),
                    is_primary: true,
                    description: String::new(),
                    ..Default::default()
                })
        } else {
            detail
                .files
                .first()
                .cloned()
                .ok_or_else(|| AppError::NotFound("El mod no tiene archivos descargables".into()))?
        };

        self.nexus_install_mod_file_detailed(
            game_id,
            &detail,
            &chosen_file,
            link.key.clone(),
            link.expires,
            opts,
            on_progress,
        )
        .await
    }

    pub async fn nexus_check_updates(&self, game_id: &str) -> Result<NexusUpdateReport, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let domain = profile
            .nexus_domain
            .clone()
            .or_else(|| crate::engine::vortex::nexus_game_slug(&profile.id).map(ToString::to_string))
            .ok_or_else(|| {
                AppError::Custom(format!(
                    "'{}' no tiene dominio de Nexus Mods configurado.",
                    profile.name
                ))
            })?;
        let api_key = self.nexus_auth().load_api_key();
        let catalog = self.get_catalog_sync(game_id)?;
        let mod_ids: Vec<u64> = catalog
            .categories
            .values()
            .flat_map(|m| m.values())
            .filter_map(|item| item.nexus_mod_id)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();

        if mod_ids.is_empty() {
            return Ok(NexusUpdateReport::default());
        }

        let summaries = self
            .nexus_client
            .fetch_mods_by_ids(&domain, &mod_ids, api_key.as_deref())
            .await?;
        let by_id: HashMap<u64, crate::engine::nexus::NexusModSummary> =
            summaries.into_iter().map(|s| (s.mod_id, s)).collect();

        self.run_game_blocking(game_id, |core, prof| {
            let cat_path = core.get_catalog_path(prof);
            let mut cat = GameCatalog::load_or_create(&cat_path)?;
            let mut report = NexusUpdateReport::default();
            for mods in cat.categories.values_mut() {
                for item in mods.values_mut() {
                    let Some(mid) = item.nexus_mod_id else {
                        continue;
                    };
                    if let Some(summary) = by_id.get(&mid) {
                        report.checked += 1;
                        let remote_ver = summary.version.trim();
                        if !remote_ver.is_empty() {
                            item.nexus_latest_version = Some(remote_ver.to_string());
                        }
                        if item.nexus_version.is_none() && !remote_ver.is_empty() {
                            item.nexus_version = Some(remote_ver.to_string());
                        }
                        if crate::engine::nexus::is_version_newer(
                            item.nexus_version.as_deref(),
                            remote_ver,
                        ) {
                            report.outdated += 1;
                        } else {
                            report.up_to_date += 1;
                        }
                    } else {
                        report.failed += 1;
                    }
                }
            }
            cat.save(&cat_path)?;
            Ok(report)
        })
    }

    pub async fn nexus_enrich_library(&self, game_id: &str) -> Result<NexusEnrichReport, AppError> {
        let profile = self
            .get_profile(game_id)
            .ok_or_else(|| AppError::NotFound(format!("Juego '{}' no encontrado", game_id)))?;
        let domain = profile
            .nexus_domain
            .clone()
            .or_else(|| crate::engine::vortex::nexus_game_slug(&profile.id).map(ToString::to_string))
            .ok_or_else(|| {
                AppError::Custom(format!(
                    "'{}' no tiene dominio de Nexus Mods configurado.",
                    profile.name
                ))
            })?;
        let api_key = self.nexus_auth().load_api_key();
        let catalog = self.get_catalog_sync(game_id)?;
        let mut report = NexusEnrichReport::default();

        let candidates: Vec<ModItem> = catalog
            .categories
            .values()
            .flat_map(|m| m.values())
            .filter(|item| {
                !item.is_orphaned
                    && (!item.preview_hidden && item.preview_image.is_none()
                        || item.nexus_mod_id.is_none())
            })
            .cloned()
            .collect();

        for item in candidates {
            let inferred_mod_id = item.nexus_mod_id.or_else(|| {
                item.source_archive
                    .as_deref()
                    .and_then(extract_nexus_mod_id_from_filename)
            });

            let detail_res = if let Some(mod_id) = inferred_mod_id {
                self.nexus_client
                    .get_mod_detail(&domain, mod_id, api_key.as_deref())
                    .await
            } else {
                let clean_q = item
                    .name
                    .split('(')
                    .next()
                    .unwrap_or(&item.name)
                    .trim()
                    .to_string();
                if clean_q.len() < 3 {
                    report.skipped += 1;
                    continue;
                }
                match self
                    .nexus_client
                    .browse_mods(
                        &NexusBrowseQuery {
                            game_domain: domain.clone(),
                            search: Some(clean_q.clone()),
                            sort: NexusSort::Endorsements,
                            sort_direction: NexusSortDirection::Desc,
                            filters: NexusBrowseFilters {
                                adult: NexusAdultFilter::IncludeAll,
                                ..Default::default()
                            },
                            offset: 0,
                            count: 3,
                        },
                        api_key.as_deref(),
                    )
                    .await
                {
                    Ok(page) if page.items.len() == 1
                        || page.items.first().is_some_and(|m| {
                            m.name.eq_ignore_ascii_case(&item.name)
                                || m.name.eq_ignore_ascii_case(&clean_q)
                        }) =>
                    {
                        let matched_id = page.items[0].mod_id;
                        self.nexus_client
                            .get_mod_detail(&domain, matched_id, api_key.as_deref())
                            .await
                    }
                    Ok(_) => {
                        report.skipped += 1;
                        continue;
                    }
                    Err(e) => Err(e),
                }
            };

            match detail_res {
                Ok(detail) => {
                    let domain_key = detail.summary.game_domain.trim().to_ascii_lowercase();
                    let mid = detail.summary.mod_id;
                    let cover_bytes = if item.preview_image.is_none()
                        && !item.preview_hidden
                        && !item.preview_is_custom
                    {
                        let mut b = None;
                        if let Some(ref pic_url) = detail.summary.picture_url {
                            b = self
                                .fetch_nexus_image_with_cache(
                                    pic_url,
                                    &[format!("{domain_key}_{mid}_gal_0"), format!("{domain_key}_{mid}")],
                                )
                                .await;
                        }
                        if b.is_none() {
                            if let Some(ref thumb_url) = detail.summary.thumbnail_url {
                                b = self
                                    .fetch_nexus_image_with_cache(
                                        thumb_url,
                                        &[format!("{domain_key}_{mid}")],
                                    )
                                    .await;
                            }
                        }
                        b
                    } else {
                        None
                    };
                    if let Err(e) = self.apply_nexus_metadata_and_cover_sync(
                        game_id,
                        &item.category,
                        &item.name,
                        &detail,
                        item.nexus_file_id,
                        cover_bytes,
                        false,
                        Vec::new(),
                    ) {
                        report.failed += 1;
                        report.details.push(format!("{}: {e}", item.name));
                    } else {
                        report.updated += 1;
                        report.details.push(format!(
                            "{} -> Nexus #{}",
                            item.name, detail.summary.mod_id
                        ));
                    }
                }
                Err(e) => {
                    report.failed += 1;
                    report.details.push(format!("{}: {e}", item.name));
                }
            }
        }

        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_activity_accepts_warning_and_filters_by_game() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("ActivityTestGame");
        fs::create_dir_all(&game_dir).unwrap();
        let core = AppCore::new(dir.path().to_path_buf());
        let profile = core
            .add_custom_game_sync(NewCustomGamePayload {
                name: "Activity Test Game".to_string(),
                game_path: game_dir.to_string_lossy().to_string(),
                exe_name: String::new(),
                mod_folder: "mods".to_string(),
                icon: None,
                banner_color: None,
                steam_app_id: None,
                nexus_domain: None,
            })
            .unwrap();
        core.record_activity_sync(
            Some(profile.id.clone()),
            "warning",
            "Aviso de prueba".into(),
        )
        .expect("warning level should be accepted");
        let entries = core.get_activity_sync(&profile.id).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "warning");
        assert_eq!(entries[0].message, "Aviso de prueba");
    }

    #[test]
    fn add_custom_game_reuses_existing_profile_for_same_steam_app_id_or_path() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("SyntheticUnrealGame");
        fs::create_dir_all(game_dir.join("Game/Content/Paks")).unwrap();

        let core = AppCore::new(dir.path().to_path_buf());
        let initial_count = core.get_games_sync().unwrap().len();

        let created = core
            .add_custom_game_sync(NewCustomGamePayload {
                name: "Synthetic Game".to_string(),
                game_path: game_dir.to_string_lossy().to_string(),
                exe_name: String::new(),
                mod_folder: String::new(),
                icon: None,
                banner_color: None,
                steam_app_id: Some(9_999_991),
                nexus_domain: None,
            })
            .unwrap();
        assert_eq!(created.engine, GameEngineKind::Unreal);
        assert_eq!(core.get_games_sync().unwrap().len(), initial_count + 1);

        let reused_by_appid = core
            .add_custom_game_sync(NewCustomGamePayload {
                name: "Synthetic Game™".to_string(),
                game_path: game_dir.to_string_lossy().to_string(),
                exe_name: String::new(),
                mod_folder: String::new(),
                icon: None,
                banner_color: None,
                steam_app_id: Some(9_999_991),
                nexus_domain: Some("syntheticgame".to_string()),
            })
            .unwrap();

        assert_eq!(reused_by_appid.id, created.id);
        assert_eq!(reused_by_appid.nexus_domain.as_deref(), Some("syntheticgame"));
        assert_eq!(core.get_games_sync().unwrap().len(), initial_count + 1);

        let reused_by_path = core
            .add_custom_game_sync(NewCustomGamePayload {
                name: "Another Alias".to_string(),
                game_path: game_dir.to_string_lossy().to_string(),
                exe_name: String::new(),
                mod_folder: String::new(),
                icon: None,
                banner_color: None,
                steam_app_id: None,
                nexus_domain: None,
            })
            .unwrap();

        assert_eq!(reused_by_path.id, created.id);
        assert_eq!(core.get_games_sync().unwrap().len(), initial_count + 1);
    }

    #[test]
    fn restoring_dismissed_official_game_uses_official_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("AliceMadnessReturns");
        fs::create_dir_all(&game_dir).unwrap();

        let core = AppCore::new(dir.path().to_path_buf());
        core.save_game_path_sync(
            "alice_madness_returns",
            game_dir.to_string_lossy().to_string(),
        )
        .unwrap();
        assert!(core.remove_game_profile_sync("alice_madness_returns").unwrap());
        assert!(!core
            .get_games_sync()
            .unwrap()
            .iter()
            .any(|p| p.id == "alice_madness_returns"));

        let restored = core
            .add_custom_game_sync(NewCustomGamePayload {
                name: "Alice: Madness Returns".to_string(),
                game_path: game_dir.to_string_lossy().to_string(),
                exe_name: String::new(),
                mod_folder: String::new(),
                icon: None,
                banner_color: None,
                steam_app_id: Some(19680),
                nexus_domain: None,
            })
            .unwrap();

        assert_eq!(restored.id, "alice_madness_returns");
        assert_eq!(restored.nexus_domain.as_deref(), Some("alicemadnessreturns"));
        assert_eq!(restored.game_path, game_dir.to_string_lossy());
    }

    #[test]
    fn reshade_status_detects_unreal_win64_dir_and_batch_ops_work() {
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let win64 = game_dir.path().join("SB/Binaries/Win64");
        fs::create_dir_all(&win64).unwrap();
        fs::write(win64.join("dxgi.dll"), b"reshade-dll").unwrap();
        fs::write(win64.join("ReShade.ini"), b"[GENERAL]\nCurrentPresetPath=.\\MyPreset.ini\n")
            .unwrap();

        let core = AppCore::new(data_dir.path().to_path_buf());
        core.save_game_path_sync("stellar_blade", game_dir.path().to_string_lossy().to_string())
            .unwrap();

        let status = core.get_reshade_status_sync("stellar_blade").unwrap();
        assert!(status.has_reshade);
        assert!(!status.is_disabled);
        assert_eq!(status.active_preset.as_deref(), Some("MyPreset.ini"));

        // Create two synthetic mods and test batch activate/deactivate/delete
        let profile = core.get_profile("stellar_blade").unwrap();
        let mut catalog = GameCatalog::default();
        for name in ["ModA", "ModB"] {
            let mod_dir = profile.get_library_dir().join("Paks").join(name);
            fs::create_dir_all(&mod_dir).unwrap();
            let pak = format!("{name}_P.pak");
            fs::write(mod_dir.join(&pak), format!("data-{name}")).unwrap();
            catalog.add_or_update(ModItem {
                name: name.to_string(),
                category: "Paks".to_string(),
                files: vec![pak],
                path: mod_dir.to_string_lossy().to_string(),
                ..Default::default()
            });
        }
        catalog.save(&core.get_catalog_path(&profile)).unwrap();

        let items = vec![
            ("Paks".to_string(), "ModA".to_string()),
            ("Paks".to_string(), "ModB".to_string()),
        ];
        let (act_count, bundle_after_act) = core
            .batch_activate_mods_sync("stellar_blade", &items, |_, _, _| {})
            .unwrap();
        assert_eq!(act_count, 2);
        assert!(bundle_after_act
            .catalog
            .categories
            .get("Paks")
            .unwrap()
            .values()
            .all(|m| m.is_active));

        let (deact_count, bundle_after_deact) = core
            .batch_deactivate_mods_sync("stellar_blade", &items, |_, _, _| {})
            .unwrap();
        assert_eq!(deact_count, 2);
        assert!(bundle_after_deact
            .catalog
            .categories
            .get("Paks")
            .unwrap()
            .values()
            .all(|m| !m.is_active));

        let (del_count, bundle_after_del) = core
            .batch_delete_mods_sync("stellar_blade", &items, |_, _, _| {})
            .unwrap();
        assert_eq!(del_count, 2);
        assert!(bundle_after_del
            .catalog
            .categories
            .get("Paks")
            .map(|m| m.is_empty())
            .unwrap_or(true));
    }

    #[test]
    fn nexus_install_name_mode_and_multi_main_disambiguation_work() {
        assert_eq!(
            resolve_nexus_install_name(
                "Scarlet Hat Removal",
                "Moonlit Beauty",
                2,
                NexusInstallNameMode::ModAndFile,
            ),
            "Scarlet Hat Removal - Moonlit Beauty"
        );
        assert_eq!(
            resolve_nexus_install_name(
                "Scarlet Hat Removal",
                "Boss Scarlet",
                2,
                NexusInstallNameMode::FileOnly,
            ),
            "Boss Scarlet"
        );
        assert_eq!(
            resolve_nexus_install_name(
                "Scarlet Hat Removal",
                "Boss Scarlet",
                2,
                NexusInstallNameMode::ModOnly,
            ),
            "Scarlet Hat Removal"
        );
        assert_eq!(
            resolve_nexus_install_name(
                "Scarlet Hat Removal",
                "Scarlet Hat Removal - Boss Scarlet",
                2,
                NexusInstallNameMode::ModAndFile,
            ),
            "Scarlet Hat Removal - Boss Scarlet"
        );
    }

    #[test]
    fn nexus_package_grouping_toggles_conflicts_removes_part_and_preserves_custom_cover() {
        use crate::engine::nexus::{NexusModDetail, NexusModFile, NexusModSummary};
        use std::io::Write as _;

        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(game_dir.path().join("SB/Content/Paks/~mods")).unwrap();

        let core = AppCore::new(data_dir.path().to_path_buf());
        core.save_game_path_sync("stellar_blade", game_dir.path().to_string_lossy().into_owned())
            .unwrap();

        let make_zip = |path: &Path, entries: &[(&str, &[u8])]| {
            let f = fs::File::create(path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, content) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(content).unwrap();
            }
            zw.finish().unwrap();
        };

        let archives_dir = tempfile::tempdir().unwrap();
        let zip1 = archives_dir.path().join("main.zip");
        let zip2 = archives_dir.path().join("nomoles.zip");
        let zip3 = archives_dir.path().join("pale.zip");
        make_zip(&zip1, &[("Makeup_P.pak", b"main-pak")]);
        make_zip(&zip2, &[("Makeup_P.pak", b"nomoles-pak")]);
        make_zip(&zip3, &[("PaleAddon_P.pak", b"pale-pak")]);

        let detail = NexusModDetail {
            summary: NexusModSummary {
                mod_id: 777,
                game_id: 7804,
                game_domain: "stellarblade".into(),
                name: "Scarlet - Just Another Makeup".into(),
                version: "1.2".into(),
                author: "Author".into(),
                summary: "Makeup variants".into(),
                adult_content: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let f1 = NexusModFile {
            file_id: 1001,
            name: "Just Another Makeup".into(),
            version: "1.2".into(),
            category: "MAIN".into(),
            file_name: "main.zip".into(),
            ..Default::default()
        };
        let f2 = NexusModFile {
            file_id: 1002,
            name: "Just Another Makeup No Moles".into(),
            version: "1.2".into(),
            category: "MAIN".into(),
            file_name: "nomoles.zip".into(),
            ..Default::default()
        };
        let f3 = NexusModFile {
            file_id: 1003,
            name: "Scarlet Pale Addon".into(),
            version: "1.0".into(),
            category: "OPTIONAL".into(),
            file_name: "pale.zip".into(),
            ..Default::default()
        };

        let (cat, mod_name, added1, _) = core
            .install_nexus_archive_grouped_sync("stellar_blade", &detail, &f1, &zip1)
            .unwrap();
        assert!(!added1);
        let (_, _, added2, _) = core
            .install_nexus_archive_grouped_sync("stellar_blade", &detail, &f2, &zip2)
            .unwrap();
        assert!(added2);
        let (_, _, added3, _) = core
            .install_nexus_archive_grouped_sync("stellar_blade", &detail, &f3, &zip3)
            .unwrap();
        assert!(added3);

        // Package holds 3 components under the same mod card
        let catalog = core.get_catalog_sync("stellar_blade").unwrap();
        let pkg = catalog.categories.get(&cat).unwrap().get(&mod_name).unwrap();
        assert_eq!(pkg.components.len(), 3);
        assert!(pkg.nexus_adult_content);

        // Activating package enables non-conflicting parts (f1 + f3), skipping conflicting f2
        core.activate_mod_sync("stellar_blade", &cat, &mod_name).unwrap();
        let deployed_main = game_dir.path().join("SB/Content/Paks/~mods/Makeup_P.pak");
        assert_eq!(fs::read(&deployed_main).unwrap(), b"main-pak");
        assert!(game_dir
            .path()
            .join("SB/Content/Paks/~mods/PaleAddon_P.pak")
            .is_file());

        // Toggling f2 switches off conflicting f1 automatically and deploys f2 while keeping f3
        let toggled = core
            .toggle_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_1002")
            .unwrap();
        assert!(!toggled.components.iter().find(|c| c.id == "nx_1001").unwrap().is_active);
        assert!(toggled.components.iter().find(|c| c.id == "nx_1002").unwrap().is_active);
        assert!(toggled.components.iter().find(|c| c.id == "nx_1003").unwrap().is_active);
        assert_eq!(fs::read(&deployed_main).unwrap(), b"nomoles-pak");

        // Custom cover is never overwritten by Nexus metadata/cover sync
        let custom_img_path = archives_dir.path().join("user_cover.png");
        let custom_img: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]));
        custom_img.save(&custom_img_path).unwrap();
        let with_custom = core
            .set_mod_preview_image_sync(
                "stellar_blade",
                &cat,
                &mod_name,
                custom_img_path.to_str().unwrap(),
            )
            .unwrap();
        assert!(with_custom.preview_is_custom);

        let nexus_img: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(16, 16, image::Rgba([0, 0, 255, 255]));
        let mut nexus_buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(nexus_img)
            .write_to(&mut nexus_buf, image::ImageFormat::Png)
            .unwrap();
        let (after_meta, cover_applied, _) = core
            .apply_nexus_metadata_and_cover_sync(
                "stellar_blade",
                &cat,
                &mod_name,
                &detail,
                Some(1001),
                Some(nexus_buf.into_inner()),
                false,
                Vec::new(),
            )
            .unwrap();
        assert!(!cover_applied);
        assert!(after_meta.preview_is_custom);

        // Removing part nx_1001 removes its folder and preserves remaining parts
        let after_del = core
            .remove_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_1001")
            .unwrap();
        assert_eq!(after_del.components.len(), 2);
        assert!(!Path::new(&after_del.path).join("nx_1001").exists());
    }

    #[test]
    fn nexus_cache_cleanup_and_ui_settings_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let core = AppCore::new(dir.path().to_path_buf());

        let dl_dir = dir.path().join("cache").join("nexus_downloads");
        let th_dir = dir.path().join("cache").join("nexus_thumbs");
        let games_dir = dir.path().join("cache").join("games");
        fs::create_dir_all(&dl_dir).unwrap();
        fs::create_dir_all(&th_dir).unwrap();
        fs::create_dir_all(&games_dir).unwrap();
        fs::write(dl_dir.join("mod.zip"), vec![1u8; 1024]).unwrap();
        fs::write(th_dir.join("thumb.jpg"), vec![2u8; 512]).unwrap();
        fs::write(games_dir.join("keep.png"), vec![3u8; 256]).unwrap();

        assert_eq!(core.nexus_cache_size_bytes_sync(), 1536);
        let (removed, freed) = core.clear_nexus_cache_sync().unwrap();
        assert_eq!(removed, 2);
        assert_eq!(freed, 1536);
        assert_eq!(core.nexus_cache_size_bytes_sync(), 0);
        assert!(games_dir.join("keep.png").is_file(), "game covers cache must stay intact");

        let custom = UiSettings {
            nexus_group_by_mod_id: false,
            nexus_save_gallery: false,
            nexus_auto_clean_downloads: false,
            blur_nsfw_covers: true,
            cover_fit_mode: "contain".into(),
            ..Default::default()
        };
        core.save_ui_settings_sync(&custom).unwrap();
        let loaded = core.load_ui_settings_sync();
        assert!(!loaded.nexus_group_by_mod_id);
        assert!(!loaded.nexus_save_gallery);
        assert!(!loaded.nexus_auto_clean_downloads);
        assert!(loaded.blur_nsfw_covers);
        assert_eq!(loaded.cover_fit_mode, "contain");
    }

    #[test]
    fn nexus_install_reuses_cached_download_without_api_key_or_cdn() {
        use crate::engine::nexus::{NexusModDetail, NexusModFile, NexusModSummary};
        use std::io::Write as _;

        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("StellarBlade");
        fs::create_dir_all(game_dir.join("SB/Content/Paks/~mods")).unwrap();
        let core = AppCore::new(dir.path().to_path_buf());
        core.save_game_path_sync("stellar_blade", game_dir.to_string_lossy().into_owned())
            .unwrap();

        let file = NexusModFile {
            file_id: 3586,
            name: "(TFD) Viessa Hot Springs - Eve".into(),
            version: "2.0.1".into(),
            category: "MAIN".into(),
            size_bytes: 0,
            file_name: "ViessaHotSprings-286-2-0-1.zip".into(),
            is_primary: true,
            ..Default::default()
        };
        let detail = NexusModDetail {
            summary: NexusModSummary {
                mod_id: 286,
                game_domain: "stellarblade".into(),
                name: "Eve x Viessa Hot Springs".into(),
                version: "2.0.1".into(),
                author: "SrPoolStrange".into(),
                ..Default::default()
            },
            files: vec![file.clone()],
            ..Default::default()
        };

        let cached_path = core.nexus_download_archive_path(286, &file);
        fs::create_dir_all(cached_path.parent().unwrap()).unwrap();
        {
            let f = fs::File::create(&cached_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let zopts = zip::write::SimpleFileOptions::default();
            zw.add_directory("Viessa/", zopts).unwrap();
            zw.start_file("Viessa/Viessa_P.pak", zopts).unwrap();
            zw.write_all(b"pak-payload").unwrap();
            zw.finish().unwrap();
        }
        assert!(core.find_cached_nexus_download(286, &file).is_some());

        let rt = tokio::runtime::Runtime::new().unwrap();
        let opts = NexusInstallOptions {
            auto_clean_download: false,
            reuse_cached_download: true,
            ..Default::default()
        };
        let outcome = rt
            .block_on(core.nexus_install_mod_file_detailed(
                "stellar_blade",
                &detail,
                &file,
                None,
                None,
                &opts,
                |_, _, _| {},
            ))
            .unwrap();

        assert!(outcome.reused_cached_download);
        assert_eq!(outcome.item.nexus_mod_id, Some(286));
        assert_eq!(outcome.item.components.len(), 1);
        assert!(!outcome.item.is_active);
        assert!(!outcome.item.components[0].is_active);
        assert!(cached_path.is_file());
    }

    #[test]
    fn nexus_package_starts_inactive_switches_different_filename_mains_and_deactivates_cleanly() {
        use crate::engine::nexus::{NexusModDetail, NexusModFile, NexusModSummary};
        use std::io::Write as _;

        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mods_dir = game_dir.path().join("SB/Content/Paks/~mods");
        fs::create_dir_all(&mods_dir).unwrap();

        let core = AppCore::new(data_dir.path().to_path_buf());
        core.save_game_path_sync("stellar_blade", game_dir.path().to_string_lossy().into_owned())
            .unwrap();

        let make_zip = |path: &Path, entries: &[(&str, &[u8])]| {
            let f = fs::File::create(path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, content) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(content).unwrap();
            }
            zw.finish().unwrap();
        };

        let archives_dir = tempfile::tempdir().unwrap();
        let zip_cns = archives_dir.path().join("cns.zip");
        let zip_std = archives_dir.path().join("standard.zip");
        make_zip(&zip_cns, &[("SrPoolStrangeCNS_ViessaHotSprings_995.pak", b"cns")]);
        make_zip(&zip_std, &[("SrPoolStrange_ViessaHotSprings_P.pak", b"std")]);

        let detail = NexusModDetail {
            summary: NexusModSummary {
                mod_id: 286,
                game_id: 7804,
                game_domain: "stellarblade".into(),
                name: "Eve x Viessa Hot Springs (CNS Compatible)".into(),
                version: "2.1".into(),
                author: "SrPoolStrange".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let f_cns = NexusModFile {
            file_id: 3585,
            name: "(TFD) Viessa Hot Springs (CNS) - Eve".into(),
            version: "2.1".into(),
            category: "MAIN".into(),
            file_name: "cns.zip".into(),
            ..Default::default()
        };
        let f_std = NexusModFile {
            file_id: 3586,
            name: "(TFD) Viessa Hot Springs - Eve".into(),
            version: "2.0.1".into(),
            category: "MAIN".into(),
            file_name: "standard.zip".into(),
            ..Default::default()
        };

        let (cat, mod_name, _, _) = core
            .install_nexus_archive_grouped_sync("stellar_blade", &detail, &f_cns, &zip_cns)
            .unwrap();
        core.install_nexus_archive_grouped_sync("stellar_blade", &detail, &f_std, &zip_std)
            .unwrap();

        let cat_snapshot = core.get_catalog_sync("stellar_blade").unwrap();
        let pkg = cat_snapshot.categories.get(&cat).unwrap().get(&mod_name).unwrap();
        assert!(!pkg.is_active);
        assert!(pkg.components.iter().all(|c| !c.is_active));

        // Preview activation works on an inactive grouped package without mutating catalog on disk
        let preview = core
            .preview_activation_sync("stellar_blade", &cat, &mod_name)
            .unwrap();
        assert!(!preview.blocked);
        assert_eq!(preview.files.len(), 1);
        assert!(preview.files[0]
            .path
            .ends_with("SrPoolStrangeCNS_ViessaHotSprings_995.pak"));
        let batch_preview = core
            .preview_activation_batch_sync("stellar_blade", &[(cat.clone(), mod_name.clone())])
            .unwrap();
        assert_eq!(batch_preview.len(), 1);
        assert_eq!(batch_preview[0].2.files.len(), 1);
        let reloaded_after_preview = core.get_catalog_sync("stellar_blade").unwrap();
        let pkg_after_preview = reloaded_after_preview
            .categories
            .get(&cat)
            .unwrap()
            .get(&mod_name)
            .unwrap();
        assert!(!pkg_after_preview.is_active);
        assert!(pkg_after_preview.components.iter().all(|c| !c.is_active));

        // Toggle second MAIN ON -> mod activates and deploys only f_std
        let after_on = core
            .toggle_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_3586")
            .unwrap();
        assert!(after_on.is_active);
        assert!(!after_on.components.iter().find(|c| c.id == "nx_3585").unwrap().is_active);
        assert!(after_on.components.iter().find(|c| c.id == "nx_3586").unwrap().is_active);
        assert!(mods_dir.join("SrPoolStrange_ViessaHotSprings_P.pak").is_file());
        assert!(!mods_dir.join("SrPoolStrangeCNS_ViessaHotSprings_995.pak").exists());

        // Toggle first MAIN ON -> automatically disables second MAIN even with different filenames
        let after_switch = core
            .toggle_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_3585")
            .unwrap();
        assert!(after_switch.is_active);
        assert!(after_switch.components.iter().find(|c| c.id == "nx_3585").unwrap().is_active);
        assert!(!after_switch.components.iter().find(|c| c.id == "nx_3586").unwrap().is_active);
        assert!(mods_dir.join("SrPoolStrangeCNS_ViessaHotSprings_995.pak").is_file());
        assert!(!mods_dir.join("SrPoolStrange_ViessaHotSprings_P.pak").exists());

        // Turn last active part OFF -> deactivates cleanly with no error
        let after_off = core
            .toggle_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_3585")
            .unwrap();
        assert!(!after_off.is_active);
        assert!(after_off.components.iter().all(|c| !c.is_active));
        assert!(!mods_dir.join("SrPoolStrangeCNS_ViessaHotSprings_995.pak").exists());

        // Stale state guard: turning OFF a component that was marked active on an inactive mod succeeds
        let profile = core.get_profile("stellar_blade").unwrap();
        let cat_path = core.get_catalog_path(&profile);
        let mut stale_cat = GameCatalog::load_or_create(&cat_path).unwrap();
        stale_cat.get_mod_mut(&cat, &mod_name).unwrap().components[1].is_active = true;
        stale_cat.save(&cat_path).unwrap();
        let healed = core
            .toggle_mod_component_sync("stellar_blade", &cat, &mod_name, "nx_3586")
            .unwrap();
        assert!(!healed.is_active);
        assert!(healed.components.iter().all(|c| !c.is_active));

        // Split parts (Part 1 + Part 2) stay non-conflicting
        let part1 = ModComponent {
            id: "nx_1".into(),
            name: "Outfit Mod Part 1".into(),
            category: "Paks".into(),
            files: vec!["nx_1/part1_P.pak".into()],
            is_active: false,
            preview_image: None,
            source_subdir: Some("nx_1".into()),
            nexus_file_id: Some(1),
            nexus_version: None,
            nexus_category: Some("MAIN".into()),
        };
        let part2 = ModComponent {
            id: "nx_2".into(),
            name: "Outfit Mod Part 2".into(),
            category: "Paks".into(),
            files: vec!["nx_2/part2_P.pak".into()],
            is_active: false,
            preview_image: None,
            source_subdir: Some("nx_2".into()),
            nexus_file_id: Some(2),
            nexus_version: None,
            nexus_category: Some("MAIN".into()),
        };
        assert!(!components_conflict(&part1, &part2));

        // Companion skin + DLL plugin (e.g. CuteHornet + CustomizerT2D) stay non-conflicting
        // even when both are tagged MAIN and share legacy category "Mods".
        let skin_comp = ModComponent {
            id: "nx_3102".into(),
            name: "CuteHornet".into(),
            category: "Mods".into(),
            files: vec![
                "nx_3102/active.txt".into(),
                "nx_3102/CuteHornet/atlas0.png".into(),
            ],
            is_active: false,
            preview_image: None,
            source_subdir: Some("nx_3102".into()),
            nexus_file_id: Some(3102),
            nexus_version: Some("11".into()),
            nexus_category: Some("MAIN".into()),
        };
        let dll_comp = ModComponent {
            id: "nx_3078".into(),
            name: "CustomizerT2D".into(),
            category: "Mods".into(),
            files: vec!["nx_3078/CustomizerT2D.dll".into()],
            is_active: false,
            preview_image: None,
            source_subdir: Some("nx_3078".into()),
            nexus_file_id: Some(3078),
            nexus_version: Some("10".into()),
            nexus_category: Some("MAIN".into()),
        };
        assert!(!components_conflict(&skin_comp, &dll_comp));
        assert!(!components_conflict(&dll_comp, &skin_comp));
    }

    #[test]
    fn nexus_cover_replaces_internal_spritesheet_preview_but_respects_dedicated_or_custom() {
        use crate::engine::nexus::{NexusModDetail, NexusModSummary};

        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("Silksong");
        fs::create_dir_all(game_dir.join("Mods")).unwrap();
        let core = AppCore::new(dir.path().to_path_buf());
        core.save_game_path_sync("silksong", game_dir.to_string_lossy().into_owned())
            .unwrap();

        let profile = core.get_profile("silksong").unwrap();
        let mod_dir = profile.get_library_dir().join("Mods").join("Cute Hornet");
        let internal_dir = mod_dir.join("nx_3102");
        fs::create_dir_all(&internal_dir).unwrap();
        let internal_png = internal_dir.join("atlas0.png");

        let mut png_bytes = std::io::Cursor::new(Vec::new());
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            4,
            4,
            image::Rgba([220, 40, 80, 255]),
        ));
        img.write_to(&mut png_bytes, image::ImageFormat::Png).unwrap();
        let png_data = png_bytes.into_inner();
        fs::write(&internal_png, &png_data).unwrap();

        let cat_path = core.get_catalog_path(&profile);
        let mut cat = GameCatalog::load_or_create(&cat_path).unwrap();
        cat.add_or_update(ModItem {
            name: "Cute Hornet".into(),
            category: "Mods".into(),
            files: vec!["nx_3102/atlas0.png".into()],
            path: mod_dir.to_string_lossy().into_owned(),
            preview_image: Some(internal_png.to_string_lossy().into_owned()),
            preview_images: vec![internal_png.to_string_lossy().into_owned()],
            preview_is_custom: false,
            ..Default::default()
        });
        cat.save(&cat_path).unwrap();

        let detail = NexusModDetail {
            summary: NexusModSummary {
                mod_id: 203,
                game_domain: "hollowknightsilksong".into(),
                name: "Cute Hornet".into(),
                version: "1.0.0".into(),
                ..Default::default()
            },
            ..Default::default()
        };

        // 1. Internal spritesheet preview must be replaced by Nexus cover even with force_cover=false
        let (updated, cover_applied, _) = core
            .apply_nexus_metadata_and_cover_sync(
                "silksong",
                "Mods",
                "Cute Hornet",
                &detail,
                None,
                Some(png_data.clone()),
                false,
                Vec::new(),
            )
            .unwrap();
        assert!(cover_applied);
        let preview_path = PathBuf::from(updated.preview_image.as_deref().unwrap());
        assert_eq!(preview_path.parent(), Some(mod_dir.as_path()));
        assert!(preview_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("preview.")));

        // 2. Once dedicated preview.<ext> exists in mod root, force_cover=false must keep it
        let (_, cover_applied_again, _) = core
            .apply_nexus_metadata_and_cover_sync(
                "silksong",
                "Mods",
                "Cute Hornet",
                &detail,
                None,
                Some(png_data.clone()),
                false,
                Vec::new(),
            )
            .unwrap();
        assert!(!cover_applied_again);

        // 3. If preview_is_custom is true (even for an internal path), force_cover=false must respect it
        let mut cat2 = GameCatalog::load_or_create(&cat_path).unwrap();
        let item = cat2.get_mod_mut("Mods", "Cute Hornet").unwrap();
        item.preview_image = Some(internal_png.to_string_lossy().into_owned());
        item.preview_is_custom = true;
        cat2.save(&cat_path).unwrap();

        let (_, cover_applied_custom, _) = core
            .apply_nexus_metadata_and_cover_sync(
                "silksong",
                "Mods",
                "Cute Hornet",
                &detail,
                None,
                Some(png_data),
                false,
                Vec::new(),
            )
            .unwrap();
        assert!(!cover_applied_custom);
    }

    #[test]
    fn recipe_source_load_save_validation_and_reset_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("SilksongTest");
        fs::create_dir_all(&game_dir).unwrap();

        let core = AppCore::new(dir.path().to_path_buf());
        core.save_game_path_sync("silksong", game_dir.to_string_lossy().into_owned())
            .unwrap();

        let doc = core.get_recipe_source_sync("silksong").unwrap();
        assert_eq!(doc.source_kind, "embedded");
        assert!(doc.has_embedded_default);
        assert!(!doc.is_json);

        // Invalid TOML must fail cleanly
        assert!(core
            .save_recipe_source_sync("silksong", "id = [broken", false)
            .is_err());

        // Mismatched id must fail cleanly
        let wrong_id = doc.content.replacen("id = \"silksong\"", "id = \"other_game\"", 1);
        assert!(core
            .save_recipe_source_sync("silksong", &wrong_id, false)
            .is_err());

        // Valid save writes override to recipes/silksong.toml and reloads active profile
        let customized = doc.content.replacen(
            "name = \"Hollow Knight: Silksong\"",
            "name = \"Silksong Editado\"",
            1,
        );
        let (saved_path, count, diags) = core
            .save_recipe_source_sync("silksong", &customized, false)
            .unwrap();
        assert!(saved_path.ends_with("silksong.toml"));
        assert!(count >= 1);
        assert!(diags.is_empty());

        let reloaded_doc = core.get_recipe_source_sync("silksong").unwrap();
        assert_eq!(reloaded_doc.source_kind, "user");
        assert!(reloaded_doc.content.contains("Silksong Editado"));

        // Reset restores embedded default
        let (_count2, diags2) = core.reset_recipe_override_sync("silksong").unwrap();
        assert!(diags2.is_empty());
        let reset_doc = core.get_recipe_source_sync("silksong").unwrap();
        assert_eq!(reset_doc.source_kind, "embedded");
        assert!(reset_doc
            .content
            .contains("name = \"Hollow Knight: Silksong\""));
    }
}
