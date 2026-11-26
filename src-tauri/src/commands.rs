use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mcp_core::engine::adoption::UntrackedModGroup;
use mcp_core::engine::backups::BackupEntry;
use mcp_core::engine::catalog::{GameCatalog, ModItem};
use mcp_core::engine::detector::ModProposal;
use mcp_core::engine::diagnostics::DiagnosticReport;
use mcp_core::engine::game_state::GameStateResponse;
use mcp_core::engine::installer::{ActivationPreview, InstallResult};
use mcp_core::engine::library_import::LibraryImportReport;
use mcp_core::engine::migration::MigrationReport;
use mcp_core::engine::mod_sets::ModSet;
use mcp_core::engine::profiles::GameProfile;
use mcp_core::engine::repair::{GameRepairSummary, ModRepairResult};
use mcp_core::engine::steam_detector::SteamGameDetected;
use mcp_core::engine::vortex::VortexDownloadItem;
use mcp_core::engine::watcher::WatcherStatus;
use mcp_core::error::AppError;
pub use mcp_core::{ActivityEntry, AppCore, NewCustomGamePayload, ReshadeBlackScreenStatus};
use tauri::State;

pub struct AppState {
    pub core: Arc<AppCore>,
}

impl AppState {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            core: Arc::new(AppCore::new(base_dir)),
        }
    }

    pub fn catalog_lock(&self, game_id: &str) -> Result<Arc<Mutex<()>>, AppError> {
        self.core.catalog_lock(game_id)
    }
}

#[tauri::command]
pub async fn get_games(state: State<'_, Arc<AppState>>) -> Result<Vec<GameProfile>, AppError> {
    state.core.get_games().await
}

#[tauri::command]
pub async fn get_catalog(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameCatalog, AppError> {
    state.core.get_catalog(game_id).await
}

#[tauri::command]
pub async fn get_game_state(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameStateResponse, AppError> {
    state.core.get_game_state(game_id).await
}

#[tauri::command]
pub async fn analyze_archive(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    archive_path: String,
) -> Result<ModProposal, AppError> {
    state.core.analyze_archive(game_id, archive_path).await
}

#[tauri::command]
pub async fn install_proposal(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    proposal: ModProposal,
) -> Result<InstallResult, AppError> {
    state.core.install_proposal(game_id, proposal).await
}

#[tauri::command]
pub async fn activate_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<InstallResult, AppError> {
    state.core.activate_mod(game_id, category, mod_name).await
}

#[tauri::command]
pub async fn deactivate_category(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
) -> Result<InstallResult, AppError> {
    state.core.deactivate_category(game_id, category).await
}

#[tauri::command]
pub async fn deactivate_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<InstallResult, AppError> {
    state.core.deactivate_mod(game_id, category, mod_name).await
}

#[tauri::command]
pub async fn toggle_mod_component(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    component_id: String,
) -> Result<ModItem, AppError> {
    state
        .core
        .toggle_mod_component(game_id, category, mod_name, component_id)
        .await
}

#[tauri::command]
pub async fn set_mod_variant(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    variant_id: String,
) -> Result<ModItem, AppError> {
    state
        .core
        .set_mod_variant(game_id, category, mod_name, variant_id)
        .await
}

#[tauri::command]
pub async fn safe_vanilla_reset(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<InstallResult, AppError> {
    state.core.safe_vanilla_reset(game_id).await
}

#[tauri::command]
pub async fn scan_vortex(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<VortexDownloadItem>, AppError> {
    state.core.scan_vortex(game_id).await
}

#[tauri::command]
pub async fn batch_import_vortex(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<InstallResult, AppError> {
    state.core.batch_import_vortex(game_id).await
}

#[tauri::command]
pub async fn migrate_python(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<MigrationReport, AppError> {
    state.core.migrate_python(game_id).await
}

#[tauri::command]
pub async fn launch_game(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<String, AppError> {
    state.core.launch_game(game_id).await
}

#[tauri::command]
pub async fn delete_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<bool, AppError> {
    state.core.delete_mod(game_id, category, mod_name).await
}

#[tauri::command]
pub async fn rename_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    old_name: String,
    new_name: String,
) -> Result<bool, AppError> {
    state
        .core
        .rename_mod(game_id, category, old_name, new_name)
        .await
}

#[tauri::command]
pub async fn toggle_reshade_proxy(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<String, AppError> {
    state.core.toggle_reshade_proxy(game_id).await
}

#[tauri::command]
pub async fn save_game_path(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    new_path: String,
) -> Result<bool, AppError> {
    state.core.save_game_path(game_id, new_path).await
}

#[tauri::command]
pub async fn export_game_image(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Option<String>, AppError> {
    state.core.export_game_image(game_id).await
}

#[tauri::command]
pub async fn export_steam_game_image(
    app_id: u64,
    game_name: String,
) -> Result<Option<String>, AppError> {
    AppCore::export_steam_game_image(app_id, game_name).await
}

#[tauri::command]
pub async fn get_reshade_status(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<ReshadeBlackScreenStatus, AppError> {
    state.core.get_reshade_status(game_id).await
}

#[tauri::command]
pub async fn toggle_reshade_black_screen(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<ReshadeBlackScreenStatus, AppError> {
    state.core.toggle_reshade_black_screen(game_id).await
}

#[tauri::command]
pub async fn detect_steam_games(
    state: State<'_, Arc<AppState>>,
    steam_path: Option<String>,
) -> Result<Vec<SteamGameDetected>, AppError> {
    state.core.detect_steam_games(steam_path).await
}

#[tauri::command]
pub async fn add_custom_game(
    state: State<'_, Arc<AppState>>,
    payload: NewCustomGamePayload,
) -> Result<GameProfile, AppError> {
    state.core.add_custom_game(payload).await
}

#[tauri::command]
pub async fn remove_game_profile(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<bool, AppError> {
    state.core.remove_game_profile(game_id).await
}

#[tauri::command]
pub async fn scan_untracked_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<UntrackedModGroup>, AppError> {
    state.core.scan_untracked_mods(game_id).await
}

#[tauri::command]
pub async fn adopt_untracked_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    group_ids: Vec<String>,
) -> Result<Vec<ModItem>, AppError> {
    state.core.adopt_untracked_mods(game_id, group_ids).await
}

#[tauri::command]
pub async fn pick_folder(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || Ok(AppCore::pick_folder_sync(default_path)))
        .await
        .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_archive_file(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || Ok(AppCore::pick_archive_file_sync(default_path)))
        .await
        .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_archive_files(default_path: Option<String>) -> Result<Vec<String>, AppError> {
    tokio::task::spawn_blocking(move || Ok(AppCore::pick_archive_files_sync(default_path)))
        .await
        .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn pick_image_file(default_path: Option<String>) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || Ok(AppCore::pick_image_file_sync(default_path)))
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
    state
        .core
        .set_mod_preview_image(game_id, category, mod_name, source_image_path)
        .await
}

#[tauri::command]
pub async fn paste_mod_preview(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ModItem, AppError> {
    state
        .core
        .paste_mod_preview(game_id, category, mod_name)
        .await
}

#[tauri::command]
pub async fn remove_mod_preview_image(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ModItem, AppError> {
    state
        .core
        .remove_mod_preview_image(game_id, category, mod_name)
        .await
}

#[tauri::command]
pub async fn get_mod_image_data_url(file_path: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || crate::engine::images::data_url(Path::new(&file_path)))
        .await
        .map_err(|e| AppError::Custom(e.to_string()))?
}

#[tauri::command]
pub async fn save_mod_preview_base64(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
    image_base64: String,
) -> Result<ModItem, AppError> {
    state
        .core
        .save_mod_preview_base64(game_id, category, mod_name, image_base64)
        .await
}

#[tauri::command]
pub async fn open_app_data_dir(state: State<'_, Arc<AppState>>) -> Result<String, AppError> {
    state.core.open_app_data_dir().await
}

#[tauri::command]
pub async fn get_app_data_dir_path(state: State<'_, Arc<AppState>>) -> Result<String, AppError> {
    Ok(state.core.base_dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn repair_orphaned_mods(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<GameRepairSummary, AppError> {
    state.core.repair_orphaned_mods(game_id).await
}

#[tauri::command]
pub async fn repair_single_mod(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ModRepairResult, AppError> {
    state
        .core
        .repair_single_mod(game_id, category, mod_name)
        .await
}

#[tauri::command]
pub async fn import_windows_library(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    source_dir: String,
) -> Result<LibraryImportReport, AppError> {
    state
        .core
        .import_windows_library(game_id, source_dir)
        .await
}

#[tauri::command]
pub async fn save_vortex_path(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    new_path: Option<String>,
) -> Result<(), AppError> {
    state.core.save_vortex_path(game_id, new_path).await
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

#[tauri::command]
pub async fn diagnose_game(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<DiagnosticReport, AppError> {
    state.core.diagnose_game(game_id).await
}

#[tauri::command]
pub async fn preview_activation(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    category: String,
    mod_name: String,
) -> Result<ActivationPreview, AppError> {
    state
        .core
        .preview_activation(game_id, category, mod_name)
        .await
}

#[tauri::command]
pub async fn list_mod_sets(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<ModSet>, AppError> {
    state.core.list_mod_sets(game_id).await
}

#[tauri::command]
pub async fn save_mod_set(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    set: ModSet,
) -> Result<(), AppError> {
    state.core.save_mod_set(game_id, set).await
}

#[tauri::command]
pub async fn delete_mod_set(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    name: String,
) -> Result<(), AppError> {
    state.core.delete_mod_set(game_id, name).await
}

#[tauri::command]
pub async fn get_watcher_status(
    state: State<'_, Arc<AppState>>,
) -> Result<WatcherStatus, AppError> {
    state.core.get_watcher_status_sync()
}

#[tauri::command]
pub async fn list_backups(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    target: String,
) -> Result<Vec<BackupEntry>, AppError> {
    state.core.list_backups(game_id, target).await
}

#[tauri::command]
pub async fn restore_backup(
    state: State<'_, Arc<AppState>>,
    game_id: String,
    target: String,
    name: String,
) -> Result<(), AppError> {
    state.core.restore_backup(game_id, target, name).await
}

#[tauri::command]
pub async fn record_activity(
    state: State<'_, Arc<AppState>>,
    game_id: Option<String>,
    level: String,
    message: String,
) -> Result<(), AppError> {
    state.core.record_activity(game_id, level, message).await
}

#[tauri::command]
pub async fn get_activity(
    state: State<'_, Arc<AppState>>,
    game_id: String,
) -> Result<Vec<ActivityEntry>, AppError> {
    state.core.get_activity(game_id).await
}
