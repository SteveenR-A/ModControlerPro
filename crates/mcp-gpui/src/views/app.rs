use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{EditorState, InputEvent, InputState};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::adoption::UntrackedModGroup;
use mcp_core::engine::backups::BackupEntry;
use mcp_core::engine::catalog::{GameCatalog, ModItem};
use mcp_core::engine::diagnostics::DiagnosticReport;
use mcp_core::engine::game_state::GameStateResponse;
use mcp_core::engine::mod_sets::{ModReference, ModSet};
use mcp_core::engine::nexus::{
    NexusAccountInfo, NexusBrowseFilters, NexusGameFacets, NexusModDetail, NexusModSummary,
    NexusSort, NexusSortDirection,
};
use mcp_core::engine::profiles::GameProfile;
use mcp_core::engine::repair::GameRepairSummary;
use mcp_core::engine::steam_detector::ProtonPrefixInfo;
use mcp_core::engine::vortex::{
    match_nxm_game_profile, nexus_mods_url_for_profile, parse_nxm_url, NxmLink, VortexDownloadItem,
};
use mcp_core::engine::watcher::{WatcherEvent, WatcherStatus};
use mcp_core::{ActivityEntry, AppCore, GameImagesInfo, ReshadeBlackScreenStatus, UiSettings};

use crate::state::images::{
    decode_blurred_image_blocking, decode_local_image_blocking, is_thumbnail_image_usable,
    GpuImageCache, ImageCacheBucket, ImageCacheKey, ImageEntry,
};
use crate::state::library::{
    filter_library, filter_library_stable, load_game_bundle_parts, mod_key, plural,
    CatalogLoadStatus, GameRequestTracker, LibraryFilter, LibrarySort, LoadedGameBundle,
    ViewMode,
};
use crate::theme::{apply_theme_with_scale, Palette};
use crate::views::downloads::DownloadTask;
use crate::views::overlays::{
    ActivationQueueItem, GameSelectorState, GameSelectorTab, ImportReviewState,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoAction {
    ToggleMod {
        game_id: String,
        category: String,
        mod_name: String,
        currently_active: bool,
    },
    MoveCategory {
        game_id: String,
        moves: Vec<(String, String, String)>, // (to_category, mod_name, original_category)
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    Undo(UndoAction),
    OpenUrl {
        label: String,
        url: String,
    },
    OpenNexusMod {
        label: String,
        domain: String,
        mod_id: u64,
    },
    SwitchTab {
        label: String,
        tab: NavTab,
    },
    CopyText {
        label: String,
        text: String,
    },
}

impl ToastAction {
    pub fn label(&self) -> &str {
        match self {
            Self::Undo(_) => "Deshacer",
            Self::OpenUrl { label, .. }
            | Self::OpenNexusMod { label, .. }
            | Self::SwitchTab { label, .. }
            | Self::CopyText { label, .. } => label.as_str(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub level: String,
    pub title: Option<String>,
    pub message: String,
    pub count: usize,
    pub action: Option<ToastAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Library,
    Nexus,
    Downloads,
    Vortex,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NexusDetailTab {
    #[default]
    Description,
    Files,
    Images,
    Logs,
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Recipes,
    Nexus,
    Themes,
    Diagnostics,
    Backups,
    Activity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    ConfirmReset,
    ConfirmDelete,
    GameSelector,
    Import,
    ActivationReview,
    UntrackedAdoption,
    RepairSummary,
    NxmPrompt,
}

pub struct ModControlerApp {
    pub core: Arc<AppCore>,
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub palette: Palette,
    pub theme_id: String,
    pub ui_scale: f32,

    pub games: Vec<GameProfile>,
    pub active_game_id: Option<String>,
    pub game_images: HashMap<String, GameImagesInfo>,
    pub game_image_revisions: HashMap<String, u64>,
    pub attempted_game_downloads: HashSet<String>,
    pub active_proton_prefix: Option<ProtonPrefixInfo>,
    pub pending_nxm: Option<(NxmLink, Vec<PathBuf>)>,
    pub catalog: Option<GameCatalog>,
    pub catalog_status: CatalogLoadStatus,
    pub catalog_error: Option<String>,
    pub game_state: Option<GameStateResponse>,
    pub untracked_groups: Vec<UntrackedModGroup>,
    pub warnings: Vec<String>,
    pub watcher_status: WatcherStatus,

    pub current_tab: NavTab,
    pub settings_subtab: SettingsTab,
    pub selected_category: String,
    pub library_filter: LibraryFilter,
    pub library_sort: LibrarySort,
    pub view_mode: ViewMode,
    pub sidebar_collapsed: bool,
    pub reduce_motion: bool,
    pub hide_empty_categories: bool,
    pub active_operation: Option<String>,
    pub hovered_mod_key: Option<String>,
    pub focused_mod_key: Option<String>,
    pub last_grid_cols: usize,
    pub pinned_mod_order: Vec<String>,
    pub session_kept_visible_keys: HashSet<String>,

    pub search_input: Entity<InputState>,
    pub set_name_input: Entity<InputState>,
    pub rename_input: Entity<InputState>,
    pub command_query: Entity<InputState>,
    pub import_name_input: Entity<InputState>,
    pub custom_name_input: Entity<InputState>,
    pub custom_path_input: Entity<InputState>,
    pub custom_exe_input: Entity<InputState>,
    pub custom_mod_folder_input: Entity<InputState>,
    pub steam_search_input: Entity<InputState>,
    pub nexus_search_input: Entity<InputState>,
    pub nexus_filter_author_input: Entity<InputState>,
    pub nexus_filter_uploader_input: Entity<InputState>,
    pub nexus_filter_description_input: Entity<InputState>,
    pub nexus_filter_mod_id_input: Entity<InputState>,
    pub nexus_filter_min_downloads_input: Entity<InputState>,
    pub nexus_filter_max_downloads_input: Entity<InputState>,
    pub nexus_filter_min_endorsements_input: Entity<InputState>,
    pub nexus_filter_max_endorsements_input: Entity<InputState>,
    pub nexus_filter_min_size_mb_input: Entity<InputState>,
    pub nexus_filter_max_size_mb_input: Entity<InputState>,
    pub nexus_domain_input: Entity<InputState>,
    pub nexus_api_key_input: Entity<InputState>,
    pub recipe_editor: Entity<EditorState>,
    pub recipe_editor_game_id: Option<String>,
    pub recipe_editor_path: Option<String>,
    pub recipe_editor_is_json: bool,
    pub recipe_editor_source_kind: String,
    pub recipe_editor_has_embedded: bool,
    pub recipe_editor_error: Option<String>,
    pub recipe_editor_saving: bool,

    pub nexus_account: Option<NexusAccountInfo>,
    pub nexus_domain_resolving: bool,
    pub nexus_sort: NexusSort,
    pub nexus_sort_direction: NexusSortDirection,
    pub nexus_filters: NexusBrowseFilters,
    pub nexus_filters_open: bool,
    pub nexus_facets: Option<NexusGameFacets>,
    pub nexus_facets_domain: Option<String>,
    pub nexus_facets_loading: bool,
    pub nexus_results: Vec<NexusModSummary>,
    pub nexus_total_count: u64,
    pub nexus_offset: u32,
    pub nexus_loading: bool,
    pub nexus_error: Option<String>,
    pub nexus_selected_mod_id: Option<u64>,
    pub nexus_selected_detail: Option<NexusModDetail>,
    pub nexus_detail_loading: bool,
    pub nexus_detail_error: Option<String>,
    pub nexus_full_view: bool,
    pub nexus_detail_tab: NexusDetailTab,
    pub nexus_gallery_index: usize,
    pub nexus_gallery_paths: HashMap<String, String>,
    pub nexus_thumb_paths: HashMap<(String, u64), String>,
    pub nexus_browse_seq: u64,
    pub nexus_installing_file_id: Option<u64>,
    pub nexus_install_name_mode: mcp_core::services::NexusInstallNameMode,
    pub nexus_group_by_mod_id: bool,
    pub nexus_save_gallery: bool,
    pub nexus_auto_clean_downloads: bool,
    pub blur_nsfw_covers: bool,
    pub cover_fit_mode: String,
    pub revealed_nsfw_keys: HashSet<String>,
    pub nexus_cache_bytes: u64,
    pub nexus_checking_updates: bool,

    pub downloads: Vec<DownloadTask>,
    pub download_progress: Arc<std::sync::Mutex<HashMap<u64, (u64, Option<u64>, String)>>>,
    pub op_progress: Arc<std::sync::Mutex<Option<String>>>,
    pub next_download_id: u64,
    pub selected_untracked_ids: HashSet<String>,

    pub command_palette_open: bool,
    pub command_selected_idx: usize,

    pub selected_mod_keys: HashSet<String>,
    pub mod_sets: Vec<ModSet>,
    pub inspected_mod: Option<(String, String)>,
    pub image_cache: GpuImageCache,
    pub request_tracker: GameRequestTracker,
    pub grid_scroll_handle: UniformListScrollHandle,
    pub list_scroll_handle: UniformListScrollHandle,
    pub nexus_scroll_epoch: u64,

    pub active_overlay: Option<ActiveOverlay>,
    pub import_review: Option<ImportReviewState>,
    pub activation_queue: Vec<ActivationQueueItem>,
    pub activation_busy: bool,
    pub repair_summary: Option<GameRepairSummary>,
    pub game_selector_state: GameSelectorState,

    pub vortex_items: Vec<VortexDownloadItem>,
    pub vortex_loading: bool,
    pub reshade_status: Option<ReshadeBlackScreenStatus>,
    pub reshade_loading: bool,
    pub diagnostic_report: Option<DiagnosticReport>,
    pub backups_catalog: Vec<BackupEntry>,
    pub backups_profiles: Vec<BackupEntry>,
    pub activity_entries: Vec<ActivityEntry>,

    pub toasts: Vec<ToastItem>,
    pub next_toast_id: u64,
    pub pending_delete: Vec<(String, String)>,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl ModControlerApp {
    pub fn new(
        core: Arc<AppCore>,
        runtime: Arc<tokio::runtime::Runtime>,
        palette: Palette,
        settings: UiSettings,
        initial_nxm: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let games = core.get_games_sync().unwrap_or_default();
        let active_game_id = settings
            .active_game_id
            .filter(|id| games.iter().any(|g| &g.id == id))
            .or_else(|| {
                games
                    .iter()
                    .find(|g| g.is_installed)
                    .or_else(|| games.first())
                    .map(|g| g.id.clone())
            });

        let view_mode = if settings.view_mode == "list" {
            ViewMode::List
        } else {
            ViewMode::Grid
        };

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar mods por nombre o archivo..."));
        let set_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Nombre del Mod Set..."));
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Nuevo nombre del mod"));
        let command_query = cx.new(|cx| InputState::new(window, cx).placeholder("Escribe un comando, juego o tema..."));
        let import_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Nombre del mod en biblioteca"));
        let custom_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Nombre del juego (ej. Elden Ring)"));
        let custom_path_input = cx.new(|cx| InputState::new(window, cx).placeholder("Ruta de instalación del juego"));
        let custom_exe_input = cx.new(|cx| InputState::new(window, cx).placeholder("Ejecutable (opcional, ej. eldenring.exe)"));
        let custom_mod_folder_input = cx.new(|cx| InputState::new(window, cx).placeholder("Carpeta destino de mods (ej. mods)"));
        let steam_search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filtrar juegos de Steam por nombre o ruta..."));
        let nexus_search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar en Nexus Mods por nombre..."));
        let nexus_filter_author_input = cx.new(|cx| InputState::new(window, cx).placeholder("Autor..."));
        let nexus_filter_uploader_input = cx.new(|cx| InputState::new(window, cx).placeholder("Uploader..."));
        let nexus_filter_description_input = cx.new(|cx| InputState::new(window, cx).placeholder("Texto en descripción..."));
        let nexus_filter_mod_id_input = cx.new(|cx| InputState::new(window, cx).placeholder("Mod ID..."));
        let nexus_filter_min_downloads_input = cx.new(|cx| InputState::new(window, cx).placeholder("Mín. descargas"));
        let nexus_filter_max_downloads_input = cx.new(|cx| InputState::new(window, cx).placeholder("Máx. descargas"));
        let nexus_filter_min_endorsements_input = cx.new(|cx| InputState::new(window, cx).placeholder("Mín. endorsements"));
        let nexus_filter_max_endorsements_input = cx.new(|cx| InputState::new(window, cx).placeholder("Máx. endorsements"));
        let nexus_filter_min_size_mb_input = cx.new(|cx| InputState::new(window, cx).placeholder("Mín. MB"));
        let nexus_filter_max_size_mb_input = cx.new(|cx| InputState::new(window, cx).placeholder("Máx. MB"));
        let nexus_domain_input = cx.new(|cx| InputState::new(window, cx).placeholder("Ej: darksouls2 o URL de nexusmods.com"));
        let nexus_api_key_input = cx.new(|cx| InputState::new(window, cx).placeholder("Pega aquí tu Personal API Key (sección inferior en Nexus → API Keys)...").masked(true));
        let recipe_editor = cx.new(|cx| EditorState::new(window, cx).language("toml"));
        let nexus_account = core.nexus_get_account_sync();

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&search_input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        subscriptions.push(cx.subscribe(&command_query, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.command_selected_idx = 0;
                cx.notify();
            }
        }));
        subscriptions.push(cx.subscribe(&steam_search_input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));

        let watcher_status = core.get_watcher_status_sync().unwrap_or_default();
        let mut request_tracker = GameRequestTracker::default();
        if let Some(ref gid) = active_game_id {
            request_tracker.select_game(gid);
        }

        let ui_scale = mcp_core::services::sanitize_ui_scale(settings.ui_scale);
        let reduce_motion = settings.reduce_motion;
        let nexus_cache_bytes = 0u64;
        let cover_fit_mode = mcp_core::services::sanitize_cover_fit_mode(&settings.cover_fit_mode);
        cx.set_reduce_motion(reduce_motion);
        let mut app = Self {
            core: core.clone(),
            runtime,
            palette,
            theme_id: settings.theme_id,
            ui_scale,
            games,
            active_game_id: active_game_id.clone(),
            game_images: HashMap::new(),
            game_image_revisions: HashMap::new(),
            attempted_game_downloads: HashSet::new(),
            active_proton_prefix: None,
            pending_nxm: None,
            catalog: None,
            catalog_status: CatalogLoadStatus::Idle,
            catalog_error: None,
            game_state: None,
            untracked_groups: Vec::new(),
            warnings: Vec::new(),
            watcher_status,
            current_tab: NavTab::Library,
            settings_subtab: SettingsTab::General,
            selected_category: "ALL".to_string(),
            library_filter: LibraryFilter::All,
            library_sort: LibrarySort::Name,
            view_mode,
            sidebar_collapsed: settings.sidebar_collapsed,
            reduce_motion,
            hide_empty_categories: settings.hide_empty_categories,
            active_operation: None,
            hovered_mod_key: None,
            focused_mod_key: None,
            last_grid_cols: 3,
            pinned_mod_order: Vec::new(),
            session_kept_visible_keys: HashSet::new(),
            search_input,
            set_name_input,
            rename_input,
            command_query,
            import_name_input,
            custom_name_input,
            custom_path_input,
            custom_exe_input,
            custom_mod_folder_input,
            steam_search_input,
            nexus_search_input,
            nexus_filter_author_input,
            nexus_filter_uploader_input,
            nexus_filter_description_input,
            nexus_filter_mod_id_input,
            nexus_filter_min_downloads_input,
            nexus_filter_max_downloads_input,
            nexus_filter_min_endorsements_input,
            nexus_filter_max_endorsements_input,
            nexus_filter_min_size_mb_input,
            nexus_filter_max_size_mb_input,
            nexus_domain_input,
            nexus_api_key_input,
            recipe_editor,
            recipe_editor_game_id: None,
            recipe_editor_path: None,
            recipe_editor_is_json: false,
            recipe_editor_source_kind: String::new(),
            recipe_editor_has_embedded: false,
            recipe_editor_error: None,
            recipe_editor_saving: false,
            nexus_account,
            nexus_domain_resolving: false,
            nexus_sort: NexusSort::Endorsements,
            nexus_sort_direction: NexusSortDirection::Desc,
            nexus_filters: NexusBrowseFilters::default(),
            nexus_filters_open: false,
            nexus_facets: None,
            nexus_facets_domain: None,
            nexus_facets_loading: false,
            nexus_results: Vec::new(),
            nexus_total_count: 0,
            nexus_offset: 0,
            nexus_loading: false,
            nexus_error: None,
            nexus_selected_mod_id: None,
            nexus_selected_detail: None,
            nexus_detail_loading: false,
            nexus_detail_error: None,
            nexus_full_view: false,
            nexus_detail_tab: NexusDetailTab::Description,
            nexus_gallery_index: 0,
            nexus_gallery_paths: HashMap::new(),
            nexus_thumb_paths: HashMap::new(),
            nexus_browse_seq: 0,
            nexus_installing_file_id: None,
            nexus_install_name_mode: mcp_core::services::NexusInstallNameMode::ModAndFile,
            nexus_group_by_mod_id: settings.nexus_group_by_mod_id,
            nexus_save_gallery: settings.nexus_save_gallery,
            nexus_auto_clean_downloads: settings.nexus_auto_clean_downloads,
            blur_nsfw_covers: settings.blur_nsfw_covers,
            cover_fit_mode,
            revealed_nsfw_keys: HashSet::new(),
            nexus_cache_bytes,
            nexus_checking_updates: false,
            downloads: Vec::new(),
            download_progress: Arc::new(std::sync::Mutex::new(HashMap::new())),
            op_progress: Arc::new(std::sync::Mutex::new(None)),
            next_download_id: 1,
            selected_untracked_ids: HashSet::new(),
            command_palette_open: false,
            command_selected_idx: 0,
            selected_mod_keys: HashSet::new(),
            mod_sets: Vec::new(),
            inspected_mod: None,
            image_cache: GpuImageCache::default(),
            request_tracker,
            grid_scroll_handle: UniformListScrollHandle::new(),
            list_scroll_handle: UniformListScrollHandle::new(),
            nexus_scroll_epoch: 0,
            active_overlay: None,
            import_review: None,
            activation_queue: Vec::new(),
            activation_busy: false,
            repair_summary: None,
            game_selector_state: GameSelectorState {
                active_tab: GameSelectorTab::MyGames,
                steam_scanning: false,
                steam_importing: false,
                steam_games: Vec::new(),
                last_import_notice: None,
            },
            vortex_items: Vec::new(),
            vortex_loading: false,
            reshade_status: None,
            reshade_loading: false,
            diagnostic_report: None,
            backups_catalog: Vec::new(),
            backups_profiles: Vec::new(),
            activity_entries: Vec::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            pending_delete: Vec::new(),
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
        };

        app.start_watcher_listener(window, cx);
        if active_game_id.is_some() {
            app.refresh_active_game(window, cx);
        }
        if let Some(nxm_url) = initial_nxm {
            app.handle_nxm_link(&nxm_url, window, cx);
        }
        app
    }

    fn start_watcher_listener(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<WatcherEvent>();
        let callback = Arc::new(move |evt: WatcherEvent| {
            let _ = tx.send(evt);
        });
        let watcher_started = self.core.start_watcher(callback).is_ok();
        let nxm_pending_path = self.core.base_dir().join("nxm_pending");
        let dl_progress_ref = self.download_progress.clone();
        let op_progress_ref = self.op_progress.clone();

        cx.spawn_in(window, async move |this, cx| {
            let mut idle_ticks: u8 = 0;
            loop {
                let poll_interval = if idle_ticks >= 5 {
                    Duration::from_millis(600)
                } else {
                    Duration::from_millis(200)
                };
                cx.background_executor().timer(poll_interval).await;
                if this.upgrade().is_none() {
                    break;
                }
                let mut latest_status = None;
                let mut game_changed = false;
                if watcher_started {
                    while let Ok(evt) = rx.try_recv() {
                        match evt {
                            WatcherEvent::Status(st) => latest_status = Some(st),
                            WatcherEvent::GameStateChanged => game_changed = true,
                        }
                    }
                }
                let pending_dl: HashMap<u64, (u64, Option<u64>, String)> = dl_progress_ref
                    .lock()
                    .map(|mut m| {
                        let out = m.clone();
                        m.clear();
                        out
                    })
                    .unwrap_or_default();
                let pending_op: Option<String> = op_progress_ref
                    .lock()
                    .ok()
                    .and_then(|mut o| o.take());
                let pending_nxms: Vec<String> = if nxm_pending_path.is_file() {
                    let nxm_path = nxm_pending_path.clone();
                    cx.background_executor()
                        .spawn(async move {
                            let content = std::fs::read_to_string(&nxm_path).ok();
                            let _ = std::fs::remove_file(&nxm_path);
                            content
                                .map(|s| {
                                    s.lines()
                                        .map(str::trim)
                                        .filter(|l| !l.is_empty())
                                        .map(ToString::to_string)
                                        .collect()
                                })
                                .unwrap_or_default()
                        })
                        .await
                } else {
                    Vec::new()
                };

                if latest_status.is_none()
                    && !game_changed
                    && pending_nxms.is_empty()
                    && pending_dl.is_empty()
                    && pending_op.is_none()
                {
                    idle_ticks = idle_ticks.saturating_add(1);
                    continue;
                }
                idle_ticks = 0;
                let updated = this.update_in(cx, |app, window, cx| {
                    let mut should_notify = false;
                    if let Some(st) = latest_status {
                        app.watcher_status = st;
                        should_notify = true;
                    }
                    if let Some(op_text) = pending_op {
                        if app.active_operation.is_some() {
                            app.active_operation = Some(op_text);
                            should_notify = true;
                        }
                    }
                    if !pending_dl.is_empty() {
                        for (tid, (bytes, total, stage)) in pending_dl {
                            if let Some(task) = app.downloads.iter_mut().find(|d| d.id == tid) {
                                task.bytes_downloaded = bytes;
                                if total.is_some() {
                                    task.total_bytes = total;
                                }
                                task.stage_label = stage;
                                if task.stage_label.contains("Instalando")
                                    || task.stage_label.contains("Analizando")
                                {
                                    task.status = crate::views::downloads::DownloadStatus::Installing;
                                } else {
                                    task.status = crate::views::downloads::DownloadStatus::Downloading;
                                }
                            }
                        }
                        should_notify = true;
                    }
                    if game_changed && !app.core.should_ignore_watcher_event() {
                        app.refresh_active_game(window, cx);
                    } else if should_notify && pending_nxms.is_empty() {
                        cx.notify();
                    }
                    for url in pending_nxms {
                        app.handle_nxm_link(&url, window, cx);
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn active_game(&self) -> Option<&GameProfile> {
        let id = self.active_game_id.as_deref()?;
        self.games.iter().find(|g| g.id == id)
    }

    pub fn total_mods_count(&self) -> usize {
        self.catalog
            .as_ref()
            .map(|c| c.categories.values().map(HashMap::len).sum())
            .unwrap_or(0)
    }

    pub fn all_mods(&self) -> Vec<ModItem> {
        let Some(ref catalog) = self.catalog else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for mods in catalog.categories.values() {
            for item in mods.values() {
                out.push(item.clone());
            }
        }
        out
    }

    pub fn is_mod_active(&self, item: &ModItem) -> bool {
        if item.is_active {
            return true;
        }
        let full_key = mod_key(&item.category, &item.name);
        self.game_state.as_ref().is_some_and(|st| {
            st.active_slots
                .get(&item.category)
                .is_some_and(|slot_mod| slot_mod == &item.name)
                || st.active_mods.iter().any(|k| k == &full_key)
        })
    }

    pub fn category_counts(&self) -> HashMap<String, usize> {
        let mut counts = HashMap::new();
        if let Some(ref catalog) = self.catalog {
            for (cat, mods) in &catalog.categories {
                counts.insert(cat.clone(), mods.len());
            }
        }
        counts
    }

    pub fn persist_ui_settings(&self) {
        let settings = UiSettings {
            theme_id: self.theme_id.clone(),
            active_game_id: self.active_game_id.clone(),
            view_mode: match self.view_mode {
                ViewMode::Grid => "grid".to_string(),
                ViewMode::List => "list".to_string(),
            },
            sidebar_collapsed: self.sidebar_collapsed,
            ui_scale: self.ui_scale,
            reduce_motion: self.reduce_motion,
            hide_empty_categories: self.hide_empty_categories,
            nexus_group_by_mod_id: self.nexus_group_by_mod_id,
            nexus_save_gallery: self.nexus_save_gallery,
            nexus_auto_clean_downloads: self.nexus_auto_clean_downloads,
            blur_nsfw_covers: self.blur_nsfw_covers,
            cover_fit_mode: self.cover_fit_mode.clone(),
        };
        let _ = self.core.save_ui_settings_sync(&settings);
    }

    pub fn set_nexus_group_by_mod_id(&mut self, value: bool, cx: &mut Context<Self>) {
        self.nexus_group_by_mod_id = value;
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn set_nexus_save_gallery(&mut self, value: bool, cx: &mut Context<Self>) {
        self.nexus_save_gallery = value;
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn set_nexus_auto_clean_downloads(&mut self, value: bool, cx: &mut Context<Self>) {
        self.nexus_auto_clean_downloads = value;
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn set_blur_nsfw_covers(&mut self, value: bool, cx: &mut Context<Self>) {
        self.blur_nsfw_covers = value;
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn set_cover_fit_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.cover_fit_mode = mcp_core::services::sanitize_cover_fit_mode(mode);
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn refresh_nexus_cache_size(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { core.nexus_cache_size_bytes_sync() })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.nexus_cache_bytes != bytes {
                    app.nexus_cache_bytes = bytes;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn clear_nexus_cache(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.clear_nexus_cache_sync() })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok((files, bytes)) => {
                        app.nexus_thumb_paths.clear();
                        app.nexus_gallery_paths.clear();
                        app.nexus_cache_bytes = 0;
                        app.refresh_nexus_cache_size(cx);
                        let mb = bytes as f64 / (1024.0 * 1024.0);
                        app.notify_user(
                            "success",
                            format!("Caché de Nexus limpiada: {files} archivo(s), {mb:.1} MB liberados."),
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn render_cover_img(
        render_img: Arc<RenderImage>,
        container_w: f32,
        container_h: f32,
        fit_mode: &str,
    ) -> AnyElement {
        match fit_mode {
            "contain" => img(render_img)
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            "cover" => img(render_img)
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            _ => {
                let sz = render_img.size(0);
                let img_w = sz.width.0 as f32;
                let img_h = sz.height.0 as f32;
                if img_w > 0.0 && img_h > 0.0 && container_w > 0.0 && container_h > 0.0 {
                    let img_ratio = img_h / img_w;
                    let box_ratio = container_h / container_w;
                    if img_ratio > box_ratio * 1.05 {
                        let scaled_h = container_w * img_ratio;
                        return div()
                            .w_full()
                            .h_full()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .items_stretch()
                            .justify_start()
                            .child(
                                img(render_img)
                                    .w_full()
                                    .h(px(scaled_h))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Cover),
                            )
                            .into_any_element();
                    }
                }
                img(render_img)
                    .w_full()
                    .h_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element()
            }
        }
    }

    pub fn set_reduce_motion(&mut self, value: bool, cx: &mut Context<Self>) {
        self.reduce_motion = value;
        cx.set_reduce_motion(value);
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn toggle_hide_empty_categories(&mut self, cx: &mut Context<Self>) {
        self.hide_empty_categories = !self.hide_empty_categories;
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn change_theme(&mut self, theme_id: &str, cx: &mut Context<Self>) {
        self.theme_id = theme_id.to_string();
        self.palette = apply_theme_with_scale(theme_id, self.ui_scale, cx);
        self.persist_ui_settings();
        cx.notify();
    }

    pub fn change_ui_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        self.ui_scale = mcp_core::services::sanitize_ui_scale(scale);
        self.palette = apply_theme_with_scale(&self.theme_id, self.ui_scale, cx);
        self.persist_ui_settings();
        cx.notify();
    }

    fn preload_game_images_info(
        &mut self,
        info: &GameImagesInfo,
        rev: u64,
        include_blur: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref icon) = info.icon_path {
            self.ensure_pinned_image_loaded(icon, rev, cx);
        } else if let Some(ref capsule) = info.capsule_path {
            self.ensure_pinned_image_loaded(capsule, rev, cx);
        }
        if include_blur {
            if let Some(ref cover) = info.cover_path {
                self.ensure_pinned_image_loaded(cover, rev, cx);
                self.ensure_pinned_blurred_image_loaded(cover, rev, cx);
            }
        } else if info.icon_path.is_none() && info.capsule_path.is_none() {
            if let Some(ref cover) = info.cover_path {
                self.ensure_pinned_image_loaded(cover, rev, cx);
            }
        }
    }

    pub fn resolve_all_game_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let game_ids: Vec<(String, bool)> = self
            .games
            .iter()
            .filter(|g| !self.game_images.contains_key(&g.id))
            .map(|g| {
                let is_active = self.active_game_id.as_deref() == Some(&g.id);
                let allow_dl = is_active && self.attempted_game_downloads.insert(g.id.clone());
                (g.id.clone(), allow_dl)
            })
            .collect();
        if game_ids.is_empty() {
            return;
        }
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let resolved = cx
                .background_executor()
                .spawn(async move {
                    let mut map = HashMap::new();
                    for (gid, allow_dl) in game_ids {
                        if let Ok(info) = core.resolve_game_images_sync(&gid, allow_dl) {
                            map.insert(gid, info);
                        }
                    }
                    map
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                for (gid, info) in resolved {
                    let rev = *app.game_image_revisions.get(&gid).unwrap_or(&0);
                    let is_active = app.active_game_id.as_deref() == Some(gid.as_str());
                    app.preload_game_images_info(&info, rev, is_active, cx);
                    app.game_images.insert(gid, info);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_game_images(
        &mut self,
        game_id: String,
        allow_download: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let allow_dl = allow_download && self.attempted_game_downloads.insert(game_id.clone());
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.resolve_game_images_sync(&game_id, allow_dl)
                        .map(|info| (game_id, info))
                })
                .await;
            if let Ok((gid, info)) = res {
                let _ = this.update(cx, |app, cx| {
                    let rev = *app.game_image_revisions.get(&gid).unwrap_or(&0);
                    let is_active = app.active_game_id.as_deref() == Some(gid.as_str());
                    app.preload_game_images_info(&info, rev, is_active, cx);
                    app.game_images.insert(gid, info);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn refresh_active_proton_prefix(&mut self, game_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (gid, info) = cx
                .background_executor()
                .spawn(async move {
                    let info = core.get_proton_prefix_sync(&game_id).ok().flatten();
                    (game_id, info)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.active_game_id.as_deref() != Some(gid.as_str()) {
                    return;
                }
                app.active_proton_prefix = info;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reset_library_scroll(&self) {
        self.grid_scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
        self.list_scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn invalidate_image_cache_path(&mut self, path: &str, cx: &mut Context<Self>) {
        for img in self.image_cache.invalidate_path(path) {
            cx.drop_image(img, None);
        }
    }

    fn invalidate_game_images_cache(&mut self, game_id: &str, cx: &mut Context<Self>) {
        if let Some(prev) = self.game_images.get(game_id).cloned() {
            for p in [prev.icon_path, prev.capsule_path, prev.cover_path]
                .into_iter()
                .flatten()
            {
                self.invalidate_image_cache_path(&p, cx);
            }
        }
    }

    pub fn pick_and_set_game_cover(
        &mut self,
        game_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_image_file_sync(None) })
                .await;
            let Some(path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move { core.set_game_cover_sync(&game_id, &path).map(|info| (game_id, info)) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok((gid, info)) => {
                    app.invalidate_game_images_cache(&gid, cx);
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, app.active_game_id.as_deref() == Some(gid.as_str()), cx);
                    app.game_images.insert(gid, info);
                    app.notify_user("success", "Portada personalizada guardada.", window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn set_game_cover_from_path(
        &mut self,
        game_id: String,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.set_game_cover_sync(&game_id, &path).map(|info| (game_id, info)) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok((gid, info)) => {
                    app.invalidate_game_images_cache(&gid, cx);
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, app.active_game_id.as_deref() == Some(gid.as_str()), cx);
                    app.game_images.insert(gid, info);
                    app.notify_user("success", "Portada personalizada aplicada al juego.", window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn remove_game_cover(
        &mut self,
        game_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.remove_game_cover_sync(&game_id).map(|info| (game_id, info)) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok((gid, info)) => {
                    app.invalidate_game_images_cache(&gid, cx);
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, app.active_game_id.as_deref() == Some(gid.as_str()), cx);
                    app.game_images.insert(gid, info);
                    app.notify_user("info", "Portada personalizada eliminada.", window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// Renderiza miniatura real (>= 64px) de Steam/personalizada o monograma limpio usando `banner_color`.
    pub fn render_game_thumbnail(
        &self,
        profile: &GameProfile,
        size_px: f32,
        prefer_cover: bool,
        radius_px: f32,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let rev = *self.game_image_revisions.get(&profile.id).unwrap_or(&0);
        let candidates: Vec<&str> = self
            .game_images
            .get(&profile.id)
            .map(|info| {
                let mut list = Vec::new();
                if prefer_cover {
                    if let Some(p) = info.cover_path.as_deref() {
                        list.push(p);
                    }
                    if let Some(p) = info.capsule_path.as_deref() {
                        list.push(p);
                    }
                    if let Some(p) = info.icon_path.as_deref() {
                        list.push(p);
                    }
                } else {
                    if let Some(p) = info.icon_path.as_deref() {
                        list.push(p);
                    }
                    if let Some(p) = info.capsule_path.as_deref() {
                        list.push(p);
                    }
                    if let Some(p) = info.cover_path.as_deref() {
                        list.push(p);
                    }
                }
                list
            })
            .unwrap_or_default();

        let ready = candidates.into_iter().find_map(|p| {
            if let Some(ImageEntry::Ready(render_img)) = self.image_cache.get(p, rev) {
                if is_thumbnail_image_usable(render_img) {
                    return Some(render_img.clone());
                }
            }
            None
        });

        let base = div()
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .border_1()
            .border_color(theme.colors.border)
            .bg(theme.colors.background)
            .flex()
            .items_center()
            .justify_center();

        if let Some(render_img) = ready {
            return base
                .child(img(render_img).size_full().object_fit(ObjectFit::Cover))
                .into_any_element();
        }

        let monogram = game_monogram(&profile.name);
        let tint = parse_hex_color(&profile.banner_color).unwrap_or(self.palette.accent);
        base.bg(tint.opacity(0.22))
            .border_color(tint.opacity(0.55))
            .text_size(px((size_px * 0.42).clamp(10.0, 22.0)))
            .font_weight(FontWeight::BOLD)
            .text_color(theme.colors.foreground)
            .child(monogram)
            .into_any_element()
    }

    pub fn notify_user(
        &mut self,
        level: &str,
        message: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_toast(level, message, None, window, cx);
    }

    pub fn push_toast(
        &mut self,
        level: &str,
        message: impl Into<String>,
        undo: Option<UndoAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_toast_rich(level, None, message, undo.map(ToastAction::Undo), window, cx);
    }

    pub fn push_toast_rich(
        &mut self,
        level: &str,
        title: Option<String>,
        message: impl Into<String>,
        action: Option<ToastAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let msg = message.into();
        let level_owned = level.to_string();
        if let Some(last) = self.toasts.last_mut() {
            if last.level == level_owned
                && last.title == title
                && last.message == msg
                && last.action == action
            {
                last.count = last.count.saturating_add(1);
                cx.notify();
                return;
            }
        }
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        let has_action = action.is_some();
        self.toasts.push(ToastItem {
            id,
            level: level_owned.clone(),
            title: title.clone(),
            message: msg.clone(),
            count: 1,
            action,
        });
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
        let core = self.core.clone();
        let active_game_id = self.active_game_id.clone();
        let activity_msg = match title {
            Some(ref t) if !t.trim().is_empty() => format!("{t}: {msg}"),
            _ => msg,
        };
        cx.spawn_in(window, async move |this, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move {
                    let _ = core.record_activity_sync(
                        active_game_id.clone(),
                        &level_owned,
                        activity_msg,
                    );
                    active_game_id
                        .and_then(|gid| core.get_activity_sync(&gid).ok().map(|e| (gid, e)))
                })
                .await;
            if let Some((gid, entries)) = entries {
                let _ = this.update(cx, |app, cx| {
                    if app.active_game_id.as_deref() == Some(gid.as_str())
                        && app.current_tab == NavTab::Settings
                        && app.settings_subtab == SettingsTab::Activity
                    {
                        app.activity_entries = entries;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        let timeout_secs = match level {
            "error" => 11,
            "warning" => 8,
            _ => 5,
        };
        let timeout_secs = if has_action {
            timeout_secs.max(9)
        } else {
            timeout_secs
        };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(timeout_secs))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.dismiss_toast(id, cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.id != id);
        if self.toasts.len() != before {
            cx.notify();
        }
    }

    pub fn dismiss_all_toasts(&mut self, cx: &mut Context<Self>) {
        if !self.toasts.is_empty() {
            self.toasts.clear();
            cx.notify();
        }
    }

    pub fn execute_toast_action(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.toasts.iter().position(|t| t.id == id) else {
            return;
        };
        let toast = self.toasts.remove(pos);
        cx.notify();
        let Some(action) = toast.action else {
            return;
        };
        match action {
            ToastAction::Undo(undo) => self.run_undo_action(undo, window, cx),
            ToastAction::OpenUrl { url, .. } => {
                if let Err(e) = mcp_core::engine::platform::open_url(&url) {
                    self.notify_user("error", e.to_string(), window, cx);
                }
            }
            ToastAction::OpenNexusMod { domain, mod_id, .. } => {
                self.select_tab(NavTab::Nexus, window, cx);
                self.nexus_load_mod_detail(domain, mod_id, window, cx);
            }
            ToastAction::SwitchTab { tab, .. } => {
                self.select_tab(tab, window, cx);
            }
            ToastAction::CopyText { text, .. } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.notify_user("info", "Copiado al portapapeles.", window, cx);
            }
        }
    }

    fn run_undo_action(
        &mut self,
        undo: UndoAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        match undo {
            UndoAction::ToggleMod {
                game_id,
                category,
                mod_name,
                currently_active,
            } => {
                self.capture_pinned_order_if_needed();
                if currently_active && self.library_filter == LibraryFilter::Active {
                    self.session_kept_visible_keys
                        .insert(mod_key(&category, &mod_name));
                }
                let token = self.request_tracker.begin_request(&game_id);
                self.active_operation = Some("Deshaciendo cambio...".into());
                cx.notify();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let toggle_res = if currently_active {
                                core.deactivate_mod_sync(&game_id, &category, &mod_name)
                            } else {
                                core.activate_mod_sync(&game_id, &category, &mod_name)
                            };
                            toggle_res.map(|r| {
                                let (bundle_res, mod_sets) =
                                    load_game_bundle_blocking(&core, &game_id);
                                (r, bundle_res, mod_sets)
                            })
                        })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        app.active_operation = None;
                        match res {
                            Ok((r, bundle_res, mod_sets)) => {
                                if app.request_tracker.is_current(&token) {
                                    match bundle_res {
                                        Ok(bundle) => {
                                            app.apply_loaded_bundle(bundle, mod_sets, false);
                                        }
                                        Err(_) => {
                                            app.refresh_active_game(window, cx);
                                        }
                                    }
                                }
                                app.notify_user(
                                    "info",
                                    format!("Deshecho: {}", r.message),
                                    window,
                                    cx,
                                );
                            }
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                    });
                })
                .detach();
            }
            UndoAction::MoveCategory { game_id, moves } => {
                self.active_operation = Some("Restaurando categorías...".into());
                cx.notify();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            for (from_cat, mod_name, orig_cat) in moves {
                                core.move_mod_category_sync(&game_id, &from_cat, &mod_name, &orig_cat)?;
                            }
                            Ok::<_, mcp_core::error::AppError>(())
                        })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        app.active_operation = None;
                        match res {
                            Ok(()) => {
                                app.notify_user("info", "Movimiento revertido.", window, cx);
                                app.refresh_active_game(window, cx);
                            }
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                    });
                })
                .detach();
            }
        }
    }

    pub fn select_tab(&mut self, tab: NavTab, window: &mut Window, cx: &mut Context<Self>) {
        self.current_tab = tab;
        match tab {
            NavTab::Nexus => {
                if self.nexus_results.is_empty() && !self.nexus_loading {
                    self.nexus_browse_game(true, window, cx);
                } else {
                    self.ensure_visible_nexus_thumbnails_loaded(cx);
                }
            }
            NavTab::Vortex => self.load_vortex_downloads(window, cx),
            NavTab::Settings => self.refresh_settings_subtab_data(window, cx),
            NavTab::Library | NavTab::Downloads => {}
        }
        cx.notify();
    }

    pub fn reload_games_and_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(games) = self.core.get_games_sync() {
            self.games = games;
            if self
                .active_game_id
                .as_ref()
                .is_none_or(|id| !self.games.iter().any(|g| &g.id == id))
            {
                self.active_game_id = self.games.first().map(|g| g.id.clone());
            }
        }
        self.refresh_active_game(window, cx);
    }

    pub fn reset_pinned_library_view(&mut self) {
        self.pinned_mod_order.clear();
        self.session_kept_visible_keys.clear();
    }

    pub fn capture_pinned_order_if_needed(&mut self) {
        if self.pinned_mod_order.is_empty() && self.catalog.is_some() {
            let all = self.all_mods();
            self.pinned_mod_order = filter_library(
                &all,
                "ALL",
                "",
                LibraryFilter::All,
                self.library_sort,
                self.game_state.as_ref(),
            )
            .into_iter()
            .map(|m| mod_key(&m.category, &m.name))
            .collect();
        }
    }

    fn apply_loaded_bundle(
        &mut self,
        bundle: LoadedGameBundle,
        mod_sets: Vec<ModSet>,
        reset_order: bool,
    ) {
        self.catalog = Some(bundle.catalog);
        self.catalog_status = CatalogLoadStatus::Ready;
        self.catalog_error = None;
        self.game_state = bundle.game_state;
        self.untracked_groups = bundle.untracked.unwrap_or_default();
        self.selected_untracked_ids = self
            .untracked_groups
            .iter()
            .map(|g| g.group_id.clone())
            .collect();
        self.mod_sets = mod_sets;
        self.warnings = bundle.warnings;
        if reset_order {
            self.reset_pinned_library_view();
        }
        self.capture_pinned_order_if_needed();
    }

    pub fn select_game(&mut self, game_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.active_game_id = Some(game_id.clone());
        self.request_tracker.select_game(&game_id);
        self.selected_category = "ALL".to_string();
        self.library_filter = LibraryFilter::All;
        self.search_input.update(cx, |s, cx| {
            if !s.value().is_empty() {
                s.set_value("", window, cx);
            }
        });
        self.selected_mod_keys.clear();
        self.inspected_mod = None;
        self.catalog = None;
        self.game_state = None;
        self.untracked_groups.clear();
        self.warnings.clear();
        self.vortex_items.clear();
        self.reshade_status = None;
        self.active_proton_prefix = None;
        self.diagnostic_report = None;
        self.nexus_browse_seq = self.nexus_browse_seq.wrapping_add(1);
        self.nexus_loading = false;
        self.nexus_results.clear();
        self.nexus_total_count = 0;
        self.nexus_offset = 0;
        self.nexus_error = None;
        self.nexus_selected_mod_id = None;
        self.nexus_selected_detail = None;
        self.nexus_detail_error = None;
        self.nexus_full_view = false;
        self.nexus_detail_tab = NexusDetailTab::Description;
        self.nexus_gallery_index = 0;
        self.nexus_search_input.update(cx, |s, cx| {
            if !s.value().is_empty() {
                s.set_value("", window, cx);
            }
        });
        self.clear_nexus_filter_inputs(window, cx);
        self.nexus_filters.clear();
        self.nexus_facets = None;
        self.nexus_facets_domain = None;
        self.nexus_facets_loading = false;
        self.selected_untracked_ids.clear();
        self.reset_pinned_library_view();
        self.reset_library_scroll();
        self.persist_ui_settings();
        self.refresh_active_game(window, cx);
        if self.current_tab == NavTab::Nexus {
            self.nexus_browse_game(true, window, cx);
        } else if self.current_tab == NavTab::Settings {
            self.refresh_settings_subtab_data(window, cx);
        }
    }

    pub fn refresh_active_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_active_game_internal(false, window, cx);
    }

    pub fn manual_refresh_active_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_active_game_internal(true, window, cx);
    }

    fn refresh_active_game_internal(
        &mut self,
        reset_order: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            self.catalog = None;
            self.reset_pinned_library_view();
            self.catalog_status = CatalogLoadStatus::Idle;
            cx.notify();
            return;
        };

        self.request_tracker.select_game(&game_id);
        let token = self.request_tracker.begin_request(&game_id);
        let is_initial_load = self.catalog.is_none();
        let core = self.core.clone();

        if is_initial_load {
            self.catalog_status = CatalogLoadStatus::Loading;
            self.catalog_error = None;
            self.reset_pinned_library_view();
            self.refresh_game_images(game_id.clone(), true, window, cx);
            self.refresh_active_proton_prefix(game_id.clone(), window, cx);
            cx.notify();
        } else {
            if !self.game_images.contains_key(&game_id) {
                self.refresh_game_images(game_id.clone(), true, window, cx);
            }
            if reset_order {
                self.catalog_error = None;
            }
        }

        cx.spawn_in(window, async move |this, cx| {
            let (bundle_res, mod_sets) = cx
                .background_executor()
                .spawn(async move { load_game_bundle_blocking(&core, &game_id) })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                if !app.request_tracker.is_current(&token) {
                    return;
                }
                match bundle_res {
                    Ok(bundle) => {
                        app.apply_loaded_bundle(bundle, mod_sets, reset_order);
                    }
                    Err(e) => {
                        if app.catalog.is_none() {
                            app.catalog_status = CatalogLoadStatus::Error;
                            app.catalog_error = Some(e);
                        } else {
                            app.push_toast(
                                "warning",
                                format!("No se pudo actualizar en segundo plano: {e}"),
                                None,
                                window,
                                cx,
                            );
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn ensure_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, false, ImageCacheBucket::Library, cx);
    }

    pub fn ensure_blurred_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, true, ImageCacheBucket::Library, cx);
    }

    pub fn ensure_nexus_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, false, ImageCacheBucket::Nexus, cx);
    }

    pub fn ensure_pinned_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, false, ImageCacheBucket::Game, cx);
    }

    pub fn ensure_pinned_blurred_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, true, ImageCacheBucket::Game, cx);
    }

    fn ensure_image_loaded_variant(
        &mut self,
        path: &str,
        revision: u64,
        blurred: bool,
        bucket: ImageCacheBucket,
        cx: &mut Context<Self>,
    ) {
        let key = ImageCacheKey {
            path: path.to_string(),
            revision,
            blurred,
        };
        self.image_cache.set_bucket(key.clone(), bucket);
        match self.image_cache.entries.get(&key) {
            Some(ImageEntry::Ready(_)) | Some(ImageEntry::Loading) => {
                self.image_cache.touch(&key);
                return;
            }
            Some(ImageEntry::Failed(_)) => {
                self.image_cache.entries.remove(&key);
            }
            None => {}
        }
        if self.image_cache.in_flight.contains(&key) {
            return;
        }
        self.image_cache.in_flight.insert(key.clone());
        self.image_cache
            .entries
            .insert(key.clone(), ImageEntry::Loading);
        let path_owned = path.to_string();
        cx.spawn(async move |this, cx| {
            let path_for_decode = path_owned.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    if blurred {
                        decode_blurred_image_blocking(Path::new(&path_for_decode), 18.0)
                    } else {
                        decode_local_image_blocking(Path::new(&path_for_decode))
                    }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.image_cache.in_flight.remove(&key);
                match decoded {
                    Ok(render_img) => {
                        let evicted = app.image_cache.insert_ready(key, render_img);
                        for img in evicted {
                            cx.drop_image(img, None);
                        }
                    }
                    Err(err) => {
                        app.image_cache
                            .entries
                            .insert(key, ImageEntry::Failed(err));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_game_selector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.game_selector_state.active_tab = GameSelectorTab::MyGames;
        self.game_selector_state.last_import_notice = None;
        self.active_overlay = Some(ActiveOverlay::GameSelector);
        self.resolve_all_game_images(window, cx);
        if self.game_selector_state.steam_games.is_empty()
            && !self.game_selector_state.steam_scanning
        {
            self.scan_steam_games_internal(None, false, window, cx);
        }
        cx.notify();
    }

    pub fn open_untracked_adoption(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.scan_untracked_mods_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(groups) => {
                        app.untracked_groups = groups;
                        if app.untracked_groups.is_empty() {
                            app.notify_user(
                                "info",
                                "No se encontraron mods externos sin catalogar.",
                                window,
                                cx,
                            );
                        } else {
                            app.active_overlay = Some(ActiveOverlay::UntrackedAdoption);
                        }
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn analyze_archive_paths(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let Some(game_id) = self.active_game_id.clone() else {
            self.notify_user("warning", "Selecciona primero un juego activo.", window, cx);
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let proposals = cx
                .background_executor()
                .spawn(async move {
                    let mut out = Vec::new();
                    for p in paths {
                        out.push(core.analyze_archive_sync(&game_id, &p)?);
                    }
                    Ok::<_, mcp_core::error::AppError>(out)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match proposals {
                    Ok(props) if !props.is_empty() => {
                        let first = &props[0];
                        let cat = first.primary_category.clone();
                        let name = first.clean_name.clone();
                        app.import_review = Some(ImportReviewState {
                            proposals: props,
                            current_idx: 0,
                            selected_category: cat,
                            busy: false,
                        });
                        app.import_name_input
                            .update(cx, |s, cx| s.set_value(&name, window, cx));
                        app.active_overlay = Some(ActiveOverlay::Import);
                    }
                    Ok(_) => {}
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_and_analyze_archives(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_game_id.is_none() {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let paths = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_archive_files_sync(None) })
                .await;
            if paths.is_empty() {
                return;
            }
            let _ = this.update_in(cx, |app, window, cx| {
                app.analyze_archive_paths(paths, window, cx);
            });
        })
        .detach();
    }

    pub fn handle_external_drop(
        &mut self,
        dropped_paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if dropped_paths.is_empty() {
            return;
        }
        let mut archives = Vec::new();
        let mut images = Vec::new();
        for path in dropped_paths {
            let Some(ext) = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
            else {
                continue;
            };
            match ext.as_str() {
                "zip" | "7z" | "rar" => archives.push(path.to_string_lossy().into_owned()),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => {
                    images.push(path.to_string_lossy().into_owned())
                }
                _ => {}
            }
        }

        if !archives.is_empty() {
            self.analyze_archive_paths(archives, window, cx);
            return;
        }

        if let Some(first_image) = images.into_iter().next() {
            if self.current_tab == NavTab::Library {
                let target_mod = self.resolve_cover_target_mod(cx);
                if let (Some(game_id), Some((cat, mod_name))) =
                    (self.active_game_id.clone(), target_mod)
                {
                    let old_preview = self
                        .catalog
                        .as_ref()
                        .and_then(|c| c.categories.get(&cat)?.get(&mod_name))
                        .and_then(|m| m.preview_image.clone());
                    let core = self.core.clone();
                    cx.spawn_in(window, async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                core.set_mod_preview_image_sync(&game_id, &cat, &mod_name, &first_image)
                            })
                            .await;
                        let _ = this.update_in(cx, |app, window, cx| match res {
                            Ok(_) => {
                                if let Some(prev) = old_preview {
                                    app.invalidate_image_cache_path(&prev, cx);
                                }
                                app.notify_user(
                                    "success",
                                    "Portada del mod actualizada al arrastrar.",
                                    window,
                                    cx,
                                );
                                app.refresh_active_game(window, cx);
                            }
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        });
                    })
                    .detach();
                    return;
                }
            } else if self.current_tab == NavTab::Settings {
                if let Some(game_id) = self.active_game_id.clone() {
                    self.set_game_cover_from_path(game_id, first_image, window, cx);
                    return;
                }
            }
            self.notify_user(
                "info",
                "Selecciona o pasa el ratón sobre un mod, o abre Configuración General para aplicar la imagen arrastrada.",
                window,
                cx,
            );
            return;
        }

        self.notify_user(
            "warning",
            "Arrastra archivos .zip / .7z / .rar o imágenes compatibles (.png, .jpg, .webp).",
            window,
            cx,
        );
    }

    pub fn handle_nxm_link(&mut self, raw_url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut link) = parse_nxm_url(raw_url) else {
            self.notify_user("warning", "Enlace nxm:// no reconocido.", window, cx);
            return;
        };
        if let Some(matched_prof) = match_nxm_game_profile(&link.game_domain, &self.games) {
            let matched_id = matched_prof.id.clone();
            link.matched_game_id = Some(matched_id.clone());
            if self.active_game_id.as_deref() != Some(matched_id.as_str()) {
                self.select_game(matched_id, window, cx);
            }
        }
        let target_gid = link
            .matched_game_id
            .clone()
            .or_else(|| self.active_game_id.clone());
        if self.nexus_account.is_some() && link.key.is_some() {
            if let Some(gid) = target_gid {
                self.nexus_install_nxm_direct(gid, link, window, cx);
                return;
            }
        }
        self.pending_nxm = Some((link.clone(), Vec::new()));
        self.active_overlay = Some(ActiveOverlay::NxmPrompt);
        cx.notify();

        let core = self.core.clone();
        let link_for_bg = link.clone();
        cx.spawn_in(window, async move |this, cx| {
            let candidates = cx
                .background_executor()
                .spawn(async move { core.find_recent_nxm_downloads_sync(&link_for_bg) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.pending_nxm = Some((link, candidates));
                cx.notify();
            });
        })
        .detach();
    }

    pub fn active_nexus_mods_url(&self, search_query: Option<&str>) -> String {
        nexus_mods_url_for_profile(self.active_game(), search_query)
    }

    pub fn open_nexus_mods(
        &mut self,
        search_query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = self.active_nexus_mods_url(search_query.as_deref());
        if let Err(e) = mcp_core::engine::platform::open_url(&url) {
            self.notify_user(
                "error",
                format!("No se pudo abrir Nexus Mods: {e}"),
                window,
                cx,
            );
        }
    }

    pub fn open_active_game_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.active_game().cloned() else {
            return;
        };
        let path = game.game_path.trim();
        if path.is_empty() || !Path::new(path).is_dir() {
            self.notify_user(
                "warning",
                "La carpeta del juego no está configurada o no existe.",
                window,
                cx,
            );
            return;
        }
        if let Err(e) = mcp_core::engine::platform::open_folder(Path::new(path)) {
            self.notify_user("error", e.to_string(), window, cx);
        }
    }

    pub fn launch_active_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.launch_game_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(msg) => app.notify_user("success", msg, window, cx),
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn execute_safe_vanilla_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        self.active_overlay = None;
        self.active_operation = Some("Restaurando vainilla...".into());
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.safe_vanilla_reset_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok(r) => {
                        app.notify_user("success", r.message, window, cx);
                        app.manual_refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn repair_all_orphans(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.repair_orphaned_mods_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(summary) => {
                        app.repair_summary = Some(summary);
                        app.active_overlay = Some(ActiveOverlay::RepairSummary);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn repair_single_mod(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.repair_single_mod_sync(&game_id, &category, &mod_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(r) => {
                        let lvl = if r.success { "success" } else { "warning" };
                        app.notify_user(lvl, r.message, window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn toggle_mod_active(
        &mut self,
        category: String,
        mod_name: String,
        currently_active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        self.capture_pinned_order_if_needed();
        if currently_active && self.library_filter == LibraryFilter::Active {
            self.session_kept_visible_keys
                .insert(mod_key(&category, &mod_name));
        }
        let token = self.request_tracker.begin_request(&game_id);
        let op_label = if currently_active {
            format!("Desactivando {mod_name}...")
        } else {
            format!("Activando {mod_name}...")
        };
        self.active_operation = Some(op_label);
        cx.notify();
        let core = self.core.clone();
        let gid_clone = game_id.clone();
        let cat_clone = category.clone();
        let name_clone = mod_name.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let toggle_res = if currently_active {
                        core.deactivate_mod_sync(&game_id, &category, &mod_name)
                    } else {
                        core.activate_mod_sync(&game_id, &category, &mod_name)
                    };
                    toggle_res.map(|r| {
                        let (bundle_res, mod_sets) = load_game_bundle_blocking(&core, &game_id);
                        (r, bundle_res, mod_sets)
                    })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok((r, bundle_res, mod_sets)) => {
                        if app.request_tracker.is_current(&token) {
                            match bundle_res {
                                Ok(bundle) => {
                                    app.apply_loaded_bundle(bundle, mod_sets, false);
                                }
                                Err(_) => {
                                    app.refresh_active_game(window, cx);
                                }
                            }
                        }
                        let undo = Some(UndoAction::ToggleMod {
                            game_id: gid_clone,
                            category: cat_clone,
                            mod_name: name_clone,
                            currently_active: !currently_active,
                        });
                        app.push_toast("success", r.message, undo, window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn toggle_mod_component(
        &mut self,
        category: String,
        mod_name: String,
        component_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.toggle_mod_component_sync(&game_id, &category, &mod_name, &component_id)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn set_mod_variant(
        &mut self,
        category: String,
        mod_name: String,
        variant_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.set_mod_variant_sync(&game_id, &category, &mod_name, &variant_id)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn rename_mod(
        &mut self,
        category: String,
        old_name: String,
        new_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        let insp_cat = category.clone();
        let insp_new = new_name.clone();
        let old_key = mod_key(&category, &old_name);
        let new_key = mod_key(&category, &new_name);
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.rename_mod_sync(&game_id, &category, &old_name, &new_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        app.inspected_mod = Some((insp_cat, insp_new));
                        for k in &mut app.pinned_mod_order {
                            if *k == old_key {
                                *k = new_key.clone();
                            }
                        }
                        if app.session_kept_visible_keys.remove(&old_key) {
                            app.session_kept_visible_keys.insert(new_key);
                        }
                        app.notify_user("success", "Mod renombrado correctamente.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn delete_mod(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let old_preview = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get(&category)?.get(&mod_name))
            .and_then(|m| m.preview_image.clone());
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.delete_mod_sync(&game_id, &category, &mod_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        if let Some(prev) = old_preview {
                            app.invalidate_image_cache_path(&prev, cx);
                        }
                        app.inspected_mod = None;
                        app.notify_user("info", "Mod eliminado del catálogo.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn paste_cover_for_mod(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let old_preview = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get(&category)?.get(&mod_name))
            .and_then(|m| m.preview_image.clone());
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.paste_mod_preview_sync(&game_id, &category, &mod_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        if let Some(prev) = old_preview {
                            app.invalidate_image_cache_path(&prev, cx);
                        }
                        app.notify_user("success", "Portada pegada desde el portapapeles.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("warning", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn pick_and_set_preview(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let old_preview = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get(&category)?.get(&mod_name))
            .and_then(|m| m.preview_image.clone());
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_image_file_sync(None) })
                .await;
            let Some(img_path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.set_mod_preview_image_sync(&game_id, &category, &mod_name, &img_path)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        if let Some(prev) = old_preview {
                            app.invalidate_image_cache_path(&prev, cx);
                        }
                        app.notify_user("success", "Portada actualizada.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn remove_cover_for_mod(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let old_preview = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get(&category)?.get(&mod_name))
            .and_then(|m| m.preview_image.clone());
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.remove_mod_preview_image_sync(&game_id, &category, &mod_name)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
                        if let Some(prev) = old_preview {
                            app.invalidate_image_cache_path(&prev, cx);
                        }
                        app.notify_user("info", "Portada eliminada.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn pick_and_add_gallery_image(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_image_file_sync(None) })
                .await;
            let Some(img_path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.add_mod_gallery_image_sync(&game_id, &category, &mod_name, &img_path)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("success", "Captura añadida a la galería del mod.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn set_active_mod_preview(
        &mut self,
        category: String,
        mod_name: String,
        image_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.set_active_mod_preview_sync(&game_id, &category, &mod_name, &image_path)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn pick_and_set_component_preview(
        &mut self,
        category: String,
        mod_name: String,
        component_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_image_file_sync(None) })
                .await;
            let Some(img_path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.set_component_preview_image_sync(
                        &game_id,
                        &category,
                        &mod_name,
                        &component_id,
                        &img_path,
                    )
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("success", "Portada de paquete actualizada.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn paste_component_preview(
        &mut self,
        category: String,
        mod_name: String,
        component_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.paste_component_preview_sync(&game_id, &category, &mod_name, &component_id)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("success", "Portada de parte pegada desde portapapeles.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn pick_and_set_variant_preview(
        &mut self,
        category: String,
        mod_name: String,
        variant_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_image_file_sync(None) })
                .await;
            let Some(img_path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.set_variant_preview_image_sync(
                        &game_id,
                        &category,
                        &mod_name,
                        &variant_id,
                        &img_path,
                    )
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("success", "Portada de variante actualizada.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn paste_variant_preview(
        &mut self,
        category: String,
        mod_name: String,
        variant_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.paste_variant_preview_sync(&game_id, &category, &mod_name, &variant_id)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("success", "Portada de variante pegada.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn remove_mod_component(
        &mut self,
        category: String,
        mod_name: String,
        component_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.remove_mod_component_sync(&game_id, &category, &mod_name, &component_id)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(_) => {
                    app.notify_user("info", "Parte eliminada del paquete.", window, cx);
                    app.refresh_active_game(window, cx);
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn nexus_check_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        if self.nexus_checking_updates {
            return;
        }
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.nexus_checking_updates = true;
        self.active_operation = Some("Comprobando actualizaciones en Nexus...".into());
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.nexus_check_updates(&game_id).await })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.nexus_checking_updates = false;
                app.active_operation = None;
                match res {
                    Ok(rep) => {
                        let lvl = if rep.outdated > 0 { "warning" } else { "info" };
                        app.notify_user(
                            lvl,
                            format!(
                                "Actualizaciones Nexus: {} comprobados, {} con nueva versión, {} al día.",
                                rep.checked, rep.outdated, rep.up_to_date
                            ),
                            window,
                            cx,
                        );
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_activation_preview_single(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let preview = core.preview_activation_sync(&game_id, &category, &mod_name)?;
                    Ok::<_, mcp_core::error::AppError>(vec![ActivationQueueItem {
                        category,
                        mod_name,
                        preview,
                    }])
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(queue) => {
                        app.activation_queue = queue;
                        app.active_overlay = Some(ActiveOverlay::ActivationReview);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_activation_review_for_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let selected: Vec<(String, String)> = self
            .all_mods()
            .into_iter()
            .filter(|m| {
                self.selected_mod_keys
                    .contains(&mod_key(&m.category, &m.name))
                    && !self.is_mod_active(m)
            })
            .map(|m| (m.category, m.name))
            .collect();
        if selected.is_empty() {
            return;
        }
        let core = self.core.clone();
        self.active_operation = Some(format!("Analizando {} mods...", selected.len()));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let previews = core.preview_activation_batch_sync(&game_id, &selected)?;
                    let queue = previews
                        .into_iter()
                        .map(|(cat, name, preview)| ActivationQueueItem {
                            category: cat,
                            mod_name: name,
                            preview,
                        })
                        .collect::<Vec<_>>();
                    Ok::<_, mcp_core::error::AppError>(queue)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok(queue) => {
                        app.activation_queue = queue;
                        app.active_overlay = Some(ActiveOverlay::ActivationReview);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn execute_activation_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let items: Vec<(String, String)> = self
            .activation_queue
            .iter()
            .map(|q| (q.category.clone(), q.mod_name.clone()))
            .collect();
        if items.is_empty() {
            return;
        }
        self.activation_busy = true;
        self.active_operation = Some(format!("Activando {} mods...", items.len()));
        let op_prog = self.op_progress.clone();
        let token = self.request_tracker.begin_request(&game_id);
        let core = self.core.clone();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.batch_activate_mods_sync(&game_id, &items, |idx, total, name| {
                        if let Ok(mut g) = op_prog.lock() {
                            *g = Some(format!("Activando {idx}/{total}: {name}"));
                        }
                    })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.activation_busy = false;
                app.active_operation = None;
                app.active_overlay = None;
                app.activation_queue.clear();
                app.selected_mod_keys.clear();
                match res {
                    Ok((n, core_bundle)) => {
                        if app.request_tracker.is_current(&token) {
                            let (bundle, mod_sets) = core_bundle_to_loaded(core_bundle);
                            app.apply_loaded_bundle(bundle, mod_sets, false);
                        }
                        app.notify_user(
                            "success",
                            format!("{} {}.", plural(n, "mod", "mods"), if n == 1 { "activado" } else { "activados" }),
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn deactivate_selected_mods(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let selected: Vec<(String, String)> = self
            .all_mods()
            .into_iter()
            .filter(|m| {
                self.selected_mod_keys
                    .contains(&mod_key(&m.category, &m.name))
                    && self.is_mod_active(m)
            })
            .map(|m| (m.category, m.name))
            .collect();
        if selected.is_empty() {
            return;
        }
        self.active_operation = Some(format!("Desactivando {} mods...", selected.len()));
        let op_prog = self.op_progress.clone();
        let token = self.request_tracker.begin_request(&game_id);
        let core = self.core.clone();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.batch_deactivate_mods_sync(&game_id, &selected, |idx, total, name| {
                        if let Ok(mut g) = op_prog.lock() {
                            *g = Some(format!("Desactivando {idx}/{total}: {name}"));
                        }
                    })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.selected_mod_keys.clear();
                match res {
                    Ok((n, core_bundle)) => {
                        if app.request_tracker.is_current(&token) {
                            let (bundle, mod_sets) = core_bundle_to_loaded(core_bundle);
                            app.apply_loaded_bundle(bundle, mod_sets, false);
                        }
                        app.notify_user(
                            "info",
                            format!(
                                "{} {}.",
                                plural(n, "mod", "mods"),
                                if n == 1 { "desactivado" } else { "desactivados" }
                            ),
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn move_selected_mods_to_category(
        &mut self,
        to_category: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let selected: Vec<(String, String)> = self
            .all_mods()
            .into_iter()
            .filter(|m| {
                self.selected_mod_keys
                    .contains(&mod_key(&m.category, &m.name))
                    && m.category != to_category
            })
            .map(|m| (m.category, m.name))
            .collect();
        if selected.is_empty() {
            return;
        }
        self.active_operation = Some(format!("Moviendo a {to_category}..."));
        let token = self.request_tracker.begin_request(&game_id);
        cx.notify();
        let core = self.core.clone();
        let gid_clone = game_id.clone();
        let target_cat = to_category.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.batch_move_mod_category_sync(&game_id, &selected, &to_category)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.selected_mod_keys.clear();
                match res {
                    Ok((moves, core_bundle)) => {
                        if app.request_tracker.is_current(&token) {
                            let (bundle, mod_sets) = core_bundle_to_loaded(core_bundle);
                            app.apply_loaded_bundle(bundle, mod_sets, false);
                        }
                        let count = moves.len();
                        let undo = (!moves.is_empty()).then_some(UndoAction::MoveCategory {
                            game_id: gid_clone,
                            moves,
                        });
                        app.push_toast(
                            "success",
                            format!(
                                "{} {} a {}.",
                                plural(count, "mod", "mods"),
                                if count == 1 { "movido" } else { "movidos" },
                                target_cat
                            ),
                            undo,
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn request_delete_mods(&mut self, items: Vec<(String, String)>, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        self.pending_delete = items;
        self.active_overlay = Some(ActiveOverlay::ConfirmDelete);
        cx.notify();
    }

    pub fn request_delete_selected_mods(&mut self, cx: &mut Context<Self>) {
        let items: Vec<(String, String)> = self
            .all_mods()
            .into_iter()
            .filter(|m| {
                self.selected_mod_keys
                    .contains(&mod_key(&m.category, &m.name))
            })
            .map(|m| (m.category, m.name))
            .collect();
        self.request_delete_mods(items, cx);
    }

    pub fn confirm_delete_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let items = std::mem::take(&mut self.pending_delete);
        self.active_overlay = None;
        if items.is_empty() {
            cx.notify();
            return;
        }
        self.active_operation = Some(format!("Eliminando {} mods...", items.len()));
        let op_prog = self.op_progress.clone();
        let token = self.request_tracker.begin_request(&game_id);
        cx.notify();
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    core.batch_delete_mods_sync(&game_id, &items, |idx, total, name| {
                        if let Ok(mut g) = op_prog.lock() {
                            *g = Some(format!("Eliminando {idx}/{total}: {name}"));
                        }
                    })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.selected_mod_keys.clear();
                app.inspected_mod = None;
                match res {
                    Ok((n, core_bundle)) => {
                        if app.request_tracker.is_current(&token) {
                            let (bundle, mod_sets) = core_bundle_to_loaded(core_bundle);
                            app.apply_loaded_bundle(bundle, mod_sets, false);
                        }
                        app.notify_user(
                            "info",
                            format!(
                                "{} {} del catálogo.",
                                plural(n, "mod", "mods"),
                                if n == 1 { "eliminado" } else { "eliminados" }
                            ),
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_mod_set(&mut self, set: &ModSet, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let mods: Vec<(String, String)> = set
            .mods
            .iter()
            .map(|m| (m.category.clone(), m.name.clone()))
            .collect();
        let set_name = set.name.clone();
        self.active_operation = Some(format!("Aplicando set '{set_name}'..."));
        let token = self.request_tracker.begin_request(&game_id);
        let core = self.core.clone();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.batch_activate_mods_sync(&game_id, &mods, |_, _, _| {}) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok((n, core_bundle)) => {
                        if app.request_tracker.is_current(&token) {
                            let (bundle, mod_sets) = core_bundle_to_loaded(core_bundle);
                            app.apply_loaded_bundle(bundle, mod_sets, true);
                        }
                        app.notify_user(
                            "success",
                            format!("Set '{}' aplicado ({n} mods).", set_name),
                            window,
                            cx,
                        );
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_current_mod_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let name = self.set_name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.notify_user("warning", "Escribe un nombre para el Mod Set.", window, cx);
            return;
        }
        let mods: Vec<ModReference> = self
            .all_mods()
            .into_iter()
            .filter(|m| self.is_mod_active(m))
            .map(|m| ModReference {
                category: m.category,
                name: m.name,
            })
            .collect();
        let set = ModSet {
            name: name.clone(),
            mods,
        };
        let core = self.core.clone();
        let input = self.set_name_input.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.save_mod_set_sync(&game_id, set) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(()) => {
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        app.notify_user("success", format!("Mod Set '{}' guardado.", name), window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn delete_mod_set(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.delete_mod_set_sync(&game_id, &name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(()) => {
                        app.notify_user("info", "Mod Set eliminado.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn load_vortex_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let req_game_id = game_id.clone();
        let core = self.core.clone();
        self.vortex_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.scan_vortex_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                    return;
                }
                app.vortex_loading = false;
                match res {
                    Ok(items) => app.vortex_items = items,
                    Err(e) => app.notify_user("warning", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_vortex_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let default_dir = self.active_game().and_then(|g| g.vortex_downloads.clone());
        let core = self.core.clone();

        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_folder_sync(default_dir) })
                .await;
            let Some(path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move { core.save_vortex_path_sync(&game_id, Some(path)) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(()) => {
                        app.notify_user("success", "Carpeta de Vortex actualizada.", window, cx);
                        app.reload_games_and_refresh(window, cx);
                        app.load_vortex_downloads(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn batch_import_vortex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        self.vortex_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.batch_import_vortex_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.vortex_loading = false;
                match res {
                    Ok(r) => {
                        app.notify_user("success", r.message, window, cx);
                        app.refresh_active_game(window, cx);
                        app.load_vortex_downloads(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn any_text_input_focused(&self, window: &Window, cx: &App) -> bool {
        self.search_input.focus_handle(cx).is_focused(window)
            || self.set_name_input.focus_handle(cx).is_focused(window)
            || self.rename_input.focus_handle(cx).is_focused(window)
            || self.command_query.focus_handle(cx).is_focused(window)
            || self.import_name_input.focus_handle(cx).is_focused(window)
            || self.custom_name_input.focus_handle(cx).is_focused(window)
            || self.custom_path_input.focus_handle(cx).is_focused(window)
            || self.custom_exe_input.focus_handle(cx).is_focused(window)
            || self.custom_mod_folder_input.focus_handle(cx).is_focused(window)
            || self.steam_search_input.focus_handle(cx).is_focused(window)
            || self.nexus_search_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_author_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_uploader_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_description_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_mod_id_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_min_downloads_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_max_downloads_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_min_endorsements_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_max_endorsements_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_min_size_mb_input.focus_handle(cx).is_focused(window)
            || self.nexus_filter_max_size_mb_input.focus_handle(cx).is_focused(window)
            || self.nexus_api_key_input.focus_handle(cx).is_focused(window)
    }

    pub fn visible_filtered_mods_snapshot(&self, cx: &App) -> Vec<(String, String, bool)> {
        let all = self.all_mods();
        let query = self.search_input.read(cx).value().to_string();
        filter_library_stable(
            &all,
            &self.selected_category,
            &query,
            self.library_filter,
            self.library_sort,
            self.game_state.as_ref(),
            &self.pinned_mod_order,
            &self.session_kept_visible_keys,
        )
        .into_iter()
        .map(|m| {
            let active = self.is_mod_active(m);
            (m.category.clone(), m.name.clone(), active)
        })
        .collect()
    }

    fn resolve_mod_by_key(&self, key: Option<&str>, cx: &App) -> Option<(String, String)> {
        let key = key?;
        self.visible_filtered_mods_snapshot(cx)
            .into_iter()
            .find(|(c, n, _)| mod_key(c, n) == key)
            .map(|(c, n, _)| (c, n))
    }

    fn resolve_cover_target_mod(&self, cx: &App) -> Option<(String, String)> {
        self.inspected_mod
            .clone()
            .or_else(|| self.resolve_mod_by_key(self.focused_mod_key.as_deref(), cx))
            .or_else(|| self.resolve_mod_by_key(self.hovered_mod_key.as_deref(), cx))
    }

    fn move_focused_mod(&mut self, delta: isize, cx: &mut Context<Self>) {
        let items = self.visible_filtered_mods_snapshot(cx);
        if items.is_empty() {
            return;
        }
        let current_idx = self
            .focused_mod_key
            .as_ref()
            .and_then(|fk| items.iter().position(|(c, n, _)| &mod_key(c, n) == fk));
        let next_idx = match current_idx {
            Some(idx) => {
                let target = (idx as isize + delta).clamp(0, (items.len() - 1) as isize);
                target as usize
            }
            None => 0,
        };
        let (cat, name, _) = &items[next_idx];
        self.focused_mod_key = Some(mod_key(cat, name));
        let strategy = if delta > 0 {
            ScrollStrategy::Bottom
        } else {
            ScrollStrategy::Top
        };
        match self.view_mode {
            ViewMode::Grid => {
                let cols = self.last_grid_cols.max(1);
                self.grid_scroll_handle.scroll_to_item(next_idx / cols, strategy);
            }
            ViewMode::List => {
                self.list_scroll_handle.scroll_to_item(next_idx, strategy);
            }
        }
        cx.notify();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl_or_cmd = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
        let text_focused = self.any_text_input_focused(window, cx);

        if ctrl_or_cmd && key.eq_ignore_ascii_case("q") {
            cx.stop_propagation();
            cx.quit();
            return;
        }

        if ctrl_or_cmd && key.eq_ignore_ascii_case("k") {
            if self.command_palette_open {
                self.close_command_palette(cx);
            } else {
                self.open_command_palette(window, cx);
            }
            cx.stop_propagation();
            return;
        }

        if ctrl_or_cmd && key.eq_ignore_ascii_case("v") {
            if !text_focused {
                if let Some((cat, name)) = self.resolve_cover_target_mod(cx) {
                    self.paste_cover_for_mod(cat, name, window, cx);
                    cx.stop_propagation();
                }
            }
            return;
        }

        if (ctrl_or_cmd && key.eq_ignore_ascii_case("r")) || key == "f5" {
            self.manual_refresh_active_game(window, cx);
            cx.stop_propagation();
            return;
        }

        if key == "escape" {
            if self.command_palette_open {
                self.close_command_palette(cx);
            } else if self.active_overlay.is_some() {
                self.active_overlay = None;
                self.pending_delete.clear();
                cx.notify();
            } else if !self.selected_mod_keys.is_empty() {
                self.selected_mod_keys.clear();
                cx.notify();
            } else if self.inspected_mod.is_some() {
                self.inspected_mod = None;
                cx.notify();
            } else if text_focused {
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }

        if self.command_palette_open || self.active_overlay.is_some() || text_focused {
            return;
        }

        if self.current_tab == NavTab::Library {
            if key == "/" {
                let fh = self.search_input.focus_handle(cx);
                window.focus(&fh, cx);
                cx.stop_propagation();
                return;
            }
            if ctrl_or_cmd && key.eq_ignore_ascii_case("a") {
                let items = self.visible_filtered_mods_snapshot(cx);
                for (cat, name, _) in items {
                    self.selected_mod_keys.insert(mod_key(&cat, &name));
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            let cols = match self.view_mode {
                ViewMode::Grid => self.last_grid_cols.max(1) as isize,
                ViewMode::List => 1,
            };
            match key {
                "left" => {
                    self.move_focused_mod(-1, cx);
                    cx.stop_propagation();
                }
                "right" => {
                    self.move_focused_mod(1, cx);
                    cx.stop_propagation();
                }
                "up" => {
                    self.move_focused_mod(-cols, cx);
                    cx.stop_propagation();
                }
                "down" => {
                    self.move_focused_mod(cols, cx);
                    cx.stop_propagation();
                }
                "space" => {
                    if let Some(ref fk) = self.focused_mod_key {
                        let items = self.visible_filtered_mods_snapshot(cx);
                        if let Some((cat, name, active)) =
                            items.into_iter().find(|(c, n, _)| &mod_key(c, n) == fk)
                        {
                            self.toggle_mod_active(cat, name, active, window, cx);
                            cx.stop_propagation();
                        }
                    }
                }
                "enter" => {
                    if let Some(ref fk) = self.focused_mod_key {
                        let items = self.visible_filtered_mods_snapshot(cx);
                        if let Some((cat, name, _)) =
                            items.into_iter().find(|(c, n, _)| &mod_key(c, n) == fk)
                        {
                            self.inspect_mod(cat, name, window, cx);
                            cx.stop_propagation();
                        }
                    }
                }
                "delete" => {
                    if !self.selected_mod_keys.is_empty() {
                        self.request_delete_selected_mods(cx);
                        cx.stop_propagation();
                    } else if let Some(ref fk) = self.focused_mod_key {
                        let items = self.visible_filtered_mods_snapshot(cx);
                        if let Some((cat, name, _)) =
                            items.into_iter().find(|(c, n, _)| &mod_key(c, n) == fk)
                        {
                            self.request_delete_mods(vec![(cat, name)], cx);
                            cx.stop_propagation();
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn render_toasts_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.toasts.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let show_clear_all = self.toasts.len() >= 2;
        Some(
            div()
                .id("toast-stack")
                .absolute()
                .bottom(px(36.0))
                .right(px(16.0))
                .w(px((390.0 * self.ui_scale).min(450.0)))
                .flex()
                .flex_col()
                .gap_2()
                .when(show_clear_all, |this| {
                    this.child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                Button::new("toast-clear-all")
                                    .xsmall()
                                    .outline()
                                    .label("Limpiar todo")
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.dismiss_all_toasts(cx);
                                    })),
                            ),
                    )
                })
                .children(self.toasts.iter().map(|toast| {
                    let (accent, icon, default_title) = match toast.level.as_str() {
                        "error" => (self.palette.danger, IconName::CircleX, "Error"),
                        "warning" => (self.palette.warning, IconName::TriangleAlert, "Aviso"),
                        "success" => (self.palette.emerald, IconName::CircleCheck, "Éxito"),
                        _ => (self.palette.accent, IconName::Info, "Información"),
                    };
                    let title = toast
                        .title
                        .as_deref()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or(default_title)
                        .to_string();
                    let toast_id = toast.id;
                    let count = toast.count;
                    let action_label = toast.action.as_ref().map(|a| a.label().to_string());
                    div()
                        .id(("toast-item", toast_id))
                        .rounded(px(9.0))
                        .bg(self.palette.bg_secondary)
                        .border_1()
                        .border_color(accent.opacity(0.55))
                        .shadow_lg()
                        .overflow_hidden()
                        .flex()
                        .items_stretch()
                        .child(div().w(px(4.0)).flex_shrink_0().bg(accent))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_3()
                                .py_2p5()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .w(px(20.0))
                                                        .h(px(20.0))
                                                        .rounded(px(6.0))
                                                        .bg(accent.opacity(0.16))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .flex_shrink_0()
                                                        .child(
                                                            gpui_kit::component::Icon::new(icon)
                                                                .size(px(13.0))
                                                                .text_color(accent),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_bold()
                                                        .text_color(theme.colors.foreground)
                                                        .child(title),
                                                )
                                                .when(count > 1, |d| {
                                                    d.child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(999.0))
                                                            .bg(accent.opacity(0.2))
                                                            .text_xs()
                                                            .font_bold()
                                                            .text_color(accent)
                                                            .child(format!("x{count}")),
                                                    )
                                                }),
                                        )
                                        .child(
                                            Button::new(("toast-close", toast_id))
                                                .xsmall()
                                                .ghost()
                                                .icon(IconName::X)
                                                .on_click(cx.listener(move |app, _, _, cx| {
                                                    app.dismiss_toast(toast_id, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(toast.message.clone()),
                                )
                                .when_some(action_label, |this, label| {
                                    this.child(
                                        div()
                                            .flex()
                                            .justify_end()
                                            .pt_0p5()
                                            .child(
                                                Button::new(("toast-action", toast_id))
                                                    .xsmall()
                                                    .outline()
                                                    .label(label)
                                                    .on_click(cx.listener(
                                                        move |app, _, window, cx| {
                                                            app.execute_toast_action(
                                                                toast_id, window, cx,
                                                            );
                                                        },
                                                    )),
                                            ),
                                    )
                                }),
                        )
                        .into_any_element()
                }))
                .into_any_element(),
        )
    }
}

impl Render for ModControlerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let watcher_watching = self.watcher_status.active_paths > 0;
        let inspect_open = self.inspected_mod.is_some() && self.current_tab == NavTab::Library;
        let palette_open = self.command_palette_open;
        let overlay = self.render_active_overlay(window, cx);
        let toasts = self.render_toasts_overlay(cx);
        let drop_accent = self.palette.accent;
        let drop_bg = self.palette.accent.opacity(0.06);

        div()
            .id("mcp-root")
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.command_palette_open {
                    let key = ev.keystroke.key.as_str();
                    let ctrl_or_cmd = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
                    if ctrl_or_cmd && key.eq_ignore_ascii_case("q") {
                        cx.stop_propagation();
                        cx.quit();
                        return;
                    }
                    if ctrl_or_cmd && key.eq_ignore_ascii_case("k") {
                        this.close_command_palette(cx);
                        cx.stop_propagation();
                        return;
                    }
                    match key {
                        "up" => {
                            this.move_palette_selection(-1, cx);
                            cx.stop_propagation();
                        }
                        "down" => {
                            this.move_palette_selection(1, cx);
                            cx.stop_propagation();
                        }
                        "enter" => {
                            this.execute_selected_palette_command(window, cx);
                            cx.stop_propagation();
                        }
                        "escape" => {
                            this.close_command_palette(cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                } else if ev.keystroke.key.as_str() == "enter"
                    && this.current_tab == NavTab::Nexus
                    && this.any_nexus_filter_input_focused(window, cx)
                {
                    this.nexus_browse_game(true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, ev, window, cx| {
                this.handle_key_down(ev, window, cx);
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(drop_accent).bg(drop_bg)
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_external_drop(paths.paths(), window, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .child(self.render_titlebar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.render_sidebar(window, cx))
                    .child(match self.current_tab {
                        NavTab::Library => self.render_library(window, cx).into_any_element(),
                        NavTab::Nexus => self.render_nexus(window, cx).into_any_element(),
                        NavTab::Downloads => self.render_downloads(window, cx).into_any_element(),
                        NavTab::Vortex => self.render_vortex(window, cx).into_any_element(),
                        NavTab::Settings => self.render_settings(window, cx).into_any_element(),
                    })
                    .when(inspect_open, |this| {
                        this.child(self.render_inspector(window, cx))
                    }),
            )
            .child({
                let nexus_label = match &self.nexus_account {
                    Some(acc) => format!(
                        "Nexus: @{} ({})",
                        acc.name,
                        if acc.is_premium { "Premium" } else { "Free" }
                    ),
                    None => "Nexus: Sin conectar".to_string(),
                };
                let nexus_connected = self.nexus_account.is_some();
                let engine_badge = self.active_game().map(|g| format!("{:?}", g.engine));
                let mono_font = theme.mono_font_family.clone();

                StatusBar::new()
                    .left(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .text_xs()
                            .font_family(mono_font)
                            .text_color(theme.colors.muted_foreground)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .w(px(7.0))
                                            .h(px(7.0))
                                            .rounded_full()
                                            .bg(if watcher_watching {
                                                self.palette.emerald
                                            } else {
                                                self.palette.danger
                                            }),
                                    )
                                    .child(if watcher_watching {
                                        "FS: activo"
                                    } else {
                                        "FS: inactivo"
                                    }),
                            )
                            .child(
                                div()
                                    .id("statusbar-nexus-btn")
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .hover(|s| s.text_color(theme.colors.foreground))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.settings_subtab = SettingsTab::Nexus;
                                        this.select_tab(NavTab::Settings, window, cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(7.0))
                                            .h(px(7.0))
                                            .rounded_full()
                                            .bg(if nexus_connected {
                                                self.palette.emerald
                                            } else {
                                                theme.colors.muted_foreground.opacity(0.45)
                                            }),
                                    )
                                    .child(nexus_label),
                            )
                            .when_some(engine_badge, |d, eng| {
                                d.child(
                                    div()
                                        .px_1p5()
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .bg(theme.colors.secondary)
                                        .child(eng),
                                )
                            }),
                    )
                    .right(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Ctrl+K Comandos · / Buscar · Espacio Activar · Esc Cerrar"),
                    )
            })
            .when_some(toasts, |this, stack| this.child(stack))
            .when_some(overlay, |this, modal| this.child(modal))
            .when(palette_open, |this| {
                this.child(self.render_command_palette(window, cx))
            })
    }
}

pub fn game_monogram(name: &str) -> String {
    let normalized: String = name.chars().filter(|c| *c != '\'' && *c != '’').collect();
    let letters: Vec<char> = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.chars().next())
        .take(2)
        .collect();
    if !letters.is_empty() {
        return letters.into_iter().collect::<String>().to_uppercase();
    }
    let fallback: String = name.chars().take(2).collect();
    if fallback.is_empty() {
        "MC".to_string()
    } else {
        fallback.to_uppercase()
    }
}

fn parse_hex_color(hex: &str) -> Option<Hsla> {
    let cleaned = hex.trim().trim_start_matches('#');
    if cleaned.len() != 6 {
        return None;
    }
    let val = u32::from_str_radix(cleaned, 16).ok()?;
    Some(rgb(val).into())
}

pub fn run_app(
    core: Arc<AppCore>,
    runtime: Arc<tokio::runtime::Runtime>,
    initial_nxm: Option<String>,
) {
    let settings = core.load_ui_settings_sync();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let palette = apply_theme_with_scale(&settings.theme_id, settings.ui_scale, cx);
            let options = WindowOptions {
                app_id: Some("mod-controler-pro".to_string()),
                window_min_size: Some(size(px(520.0), px(360.0))),
                ..gpui_kit::component::TitleBar::window_options()
            };
            let core_ref = Arc::clone(&core);
            let rt_ref = Arc::clone(&runtime);
            let settings_ref = settings.clone();
            let nxm_ref = initial_nxm.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    ModControlerApp::new(
                        core_ref,
                        rt_ref,
                        palette,
                        settings_ref,
                        nxm_ref,
                        window,
                        cx,
                    )
                })
            })
            .expect("No se pudo abrir la ventana GPUI");
        });
}

fn core_bundle_to_loaded(b: mcp_core::services::GameBundle) -> (LoadedGameBundle, Vec<ModSet>) {
    (
        LoadedGameBundle {
            catalog: b.catalog,
            game_state: b.game_state,
            untracked: b.untracked,
            warnings: b.warnings,
        },
        b.mod_sets,
    )
}

fn load_game_bundle_blocking(
    core: &AppCore,
    game_id: &str,
) -> (Result<LoadedGameBundle, String>, Vec<ModSet>) {
    match core.load_game_bundle_sync(game_id) {
        Ok(b) => {
            let (loaded, sets) = core_bundle_to_loaded(b);
            (Ok(loaded), sets)
        }
        Err(e) => {
            let cat_res = core.get_catalog_sync(game_id).map_err(|err| err.to_string());
            let state_res = core.get_game_state_sync(game_id).map_err(|err| err.to_string());
            let untracked_res = core
                .scan_untracked_mods_sync(game_id)
                .map_err(|err| err.to_string());
            let mut bundle = load_game_bundle_parts(cat_res, state_res, untracked_res);
            if let Ok(ref mut ok) = bundle {
                ok.warnings.push(e.to_string());
            }
            let sets = core.list_mod_sets_sync(game_id).unwrap_or_default();
            (bundle, sets)
        }
    }
}

pub fn periodic_tick_duration() -> Duration {
    Duration::from_millis(250)
}
