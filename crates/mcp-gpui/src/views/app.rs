use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::adoption::UntrackedModGroup;
use mcp_core::engine::backups::BackupEntry;
use mcp_core::engine::catalog::{GameCatalog, ModItem};
use mcp_core::engine::diagnostics::DiagnosticReport;
use mcp_core::engine::game_state::GameStateResponse;
use mcp_core::engine::mod_sets::{ModReference, ModSet};
use mcp_core::engine::profiles::GameProfile;
use mcp_core::engine::repair::GameRepairSummary;
use mcp_core::engine::steam_detector::ProtonPrefixInfo;
use mcp_core::engine::vortex::{parse_nxm_url, NxmLink, VortexDownloadItem};
use mcp_core::engine::watcher::{WatcherEvent, WatcherStatus};
use mcp_core::{ActivityEntry, AppCore, GameImagesInfo, ReshadeBlackScreenStatus, UiSettings};

use crate::state::images::{
    decode_blurred_image_blocking, decode_local_image_blocking, is_thumbnail_image_usable,
    GpuImageCache, ImageCacheKey, ImageEntry,
};
use crate::state::library::{
    filter_library, filter_library_stable, load_game_bundle_parts, mod_key, plural,
    CatalogLoadStatus, GameRequestTracker, LibraryFilter, LibrarySort, LoadedGameBundle,
    ViewMode,
};
use crate::theme::{apply_theme_with_scale, Palette};
use crate::views::overlays::{ActivationQueueItem, GameSelectorState, ImportReviewState};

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

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub level: String,
    pub message: String,
    pub undo: Option<UndoAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Library,
    Vortex,
    Reshade,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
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

    pub command_palette_open: bool,
    pub command_selected_idx: usize,

    pub selected_mod_keys: HashSet<String>,
    pub mod_sets: Vec<ModSet>,
    pub inspected_mod: Option<(String, String)>,
    pub image_cache: GpuImageCache,
    pub request_tracker: GameRequestTracker,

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

        let watcher_status = core.get_watcher_status_sync().unwrap_or_default();
        let mut request_tracker = GameRequestTracker::default();
        if let Some(ref gid) = active_game_id {
            request_tracker.select_game(gid);
        }

        let ui_scale = mcp_core::services::sanitize_ui_scale(settings.ui_scale);
        let reduce_motion = settings.reduce_motion;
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
            command_palette_open: false,
            command_selected_idx: 0,
            selected_mod_keys: HashSet::new(),
            mod_sets: Vec::new(),
            inspected_mod: None,
            image_cache: GpuImageCache::default(),
            request_tracker,
            active_overlay: None,
            import_review: None,
            activation_queue: Vec::new(),
            activation_busy: false,
            repair_summary: None,
            game_selector_state: GameSelectorState {
                show_add_custom: false,
                steam_scanning: false,
                steam_games: Vec::new(),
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
        app.resolve_all_game_images(window, cx);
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

        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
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
                let pending_nxm = if nxm_pending_path.is_file() {
                    let content = std::fs::read_to_string(&nxm_pending_path).ok();
                    let _ = std::fs::remove_file(&nxm_pending_path);
                    content
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                } else {
                    None
                };

                if latest_status.is_none() && !game_changed && pending_nxm.is_none() {
                    continue;
                }
                let updated = this.update_in(cx, |app, window, cx| {
                    if let Some(st) = latest_status {
                        app.watcher_status = st;
                    }
                    if game_changed {
                        app.refresh_active_game(window, cx);
                    } else if pending_nxm.is_none() {
                        cx.notify();
                    }
                    if let Some(url) = pending_nxm {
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
        let full_key = mod_key(&item.category, &item.name);
        self.game_state
            .as_ref()
            .is_some_and(|st| st.active_mods.iter().any(|k| k == &item.name || k == &full_key))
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
        };
        let _ = self.core.save_ui_settings_sync(&settings);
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
        cx: &mut Context<Self>,
    ) {
        if let Some(ref icon) = info.icon_path {
            self.ensure_image_loaded(icon, rev, cx);
        }
        if let Some(ref capsule) = info.capsule_path {
            self.ensure_image_loaded(capsule, rev, cx);
        }
        if let Some(ref cover) = info.cover_path {
            self.ensure_image_loaded(cover, rev, cx);
            self.ensure_blurred_image_loaded(cover, rev, cx);
        }
    }

    pub fn resolve_all_game_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let game_ids: Vec<(String, bool)> = self
            .games
            .iter()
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
                    app.preload_game_images_info(&info, rev, cx);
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
            let info = cx
                .background_executor()
                .spawn(async move { core.resolve_game_images_sync(&game_id, allow_dl) })
                .await;
            if let Ok(info) = info {
                let _ = this.update(cx, |app, cx| {
                    if let Some(active) = app.active_game_id.clone() {
                        let rev = *app.game_image_revisions.get(&active).unwrap_or(&0);
                        app.preload_game_images_info(&info, rev, cx);
                        app.game_images.insert(active, info);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn refresh_active_proton_prefix(&mut self, game_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let info = cx
                .background_executor()
                .spawn(async move { core.get_proton_prefix_sync(&game_id).ok().flatten() })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.active_proton_prefix = info;
                cx.notify();
            });
        })
        .detach();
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
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, cx);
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
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, cx);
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
                    let next_rev = app
                        .game_image_revisions
                        .get(&gid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(1);
                    app.game_image_revisions.insert(gid.clone(), next_rev);
                    app.preload_game_images_info(&info, next_rev, cx);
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
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        self.toasts.push(ToastItem {
            id,
            level: level.to_string(),
            message: message.into(),
            undo,
        });
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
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

    pub fn execute_toast_undo(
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
        let Some(undo) = toast.undo else {
            return;
        };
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
            NavTab::Vortex => self.load_vortex_downloads(window, cx),
            NavTab::Reshade => self.load_reshade_status(window, cx),
            NavTab::Settings => self.refresh_settings_subtab_data(window, cx),
            NavTab::Library => {}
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
        self.reset_pinned_library_view();
        self.persist_ui_settings();
        self.refresh_active_game(window, cx);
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
        self.ensure_image_loaded_variant(path, revision, false, cx);
    }

    pub fn ensure_blurred_image_loaded(
        &mut self,
        path: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        self.ensure_image_loaded_variant(path, revision, true, cx);
    }

    fn ensure_image_loaded_variant(
        &mut self,
        path: &str,
        revision: u64,
        blurred: bool,
        cx: &mut Context<Self>,
    ) {
        let key = ImageCacheKey {
            path: path.to_string(),
            revision,
            blurred,
        };
        if self.image_cache.entries.contains_key(&key) || self.image_cache.in_flight.contains(&key) {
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
                        app.image_cache
                            .entries
                            .insert(key, ImageEntry::Ready(render_img));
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

    pub fn open_game_selector(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.active_overlay = Some(ActiveOverlay::GameSelector);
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
                if let (Some(game_id), Some((cat, mod_name))) =
                    (self.active_game_id.clone(), self.inspected_mod.clone())
                {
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
                "Inspecciona un mod o abre Configuración General para aplicar la imagen arrastrada.",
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
        let Some(link) = parse_nxm_url(raw_url) else {
            self.notify_user("warning", "Enlace nxm:// no reconocido.", window, cx);
            return;
        };
        if let Some(ref matched_id) = link.matched_game_id {
            if self.games.iter().any(|g| &g.id == matched_id)
                && self.active_game_id.as_deref() != Some(matched_id.as_str())
            {
                self.select_game(matched_id.clone(), window, cx);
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
        let game = self.active_game();
        mcp_core::engine::vortex::nexus_mods_url(
            game.map(|g| g.id.as_str()),
            game.map(|g| g.name.as_str()),
            search_query,
        )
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
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.delete_mod_sync(&game_id, &category, &mod_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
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
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.paste_mod_preview_sync(&game_id, &category, &mod_name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(_) => {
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
                        app.notify_user("info", "Portada eliminada.", window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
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
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut queue = Vec::with_capacity(selected.len());
                    for (cat, name) in selected {
                        let preview = core.preview_activation_sync(&game_id, &cat, &name)?;
                        queue.push(ActivationQueueItem {
                            category: cat,
                            mod_name: name,
                            preview,
                        });
                    }
                    Ok::<_, mcp_core::error::AppError>(queue)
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
        let core = self.core.clone();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut count = 0usize;
                    for (cat, name) in items {
                        core.activate_mod_sync(&game_id, &cat, &name)?;
                        count += 1;
                    }
                    Ok::<_, mcp_core::error::AppError>(count)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.activation_busy = false;
                app.active_overlay = None;
                app.activation_queue.clear();
                app.selected_mod_keys.clear();
                match res {
                    Ok(n) => {
                        app.notify_user(
                            "success",
                            format!("{} {}.", plural(n, "mod", "mods"), if n == 1 { "activado" } else { "activados" }),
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
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut count = 0usize;
                    for (cat, name) in selected {
                        core.deactivate_mod_sync(&game_id, &cat, &name)?;
                        count += 1;
                    }
                    Ok::<_, mcp_core::error::AppError>(count)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.selected_mod_keys.clear();
                match res {
                    Ok(n) => {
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
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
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
        cx.notify();
        let core = self.core.clone();
        let gid_clone = game_id.clone();
        let target_cat = to_category.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut reverted = Vec::new();
                    for (from_cat, name) in selected {
                        if core.move_mod_category_sync(&game_id, &from_cat, &name, &to_category)? {
                            reverted.push((to_category.clone(), name, from_cat));
                        }
                    }
                    Ok::<_, mcp_core::error::AppError>(reverted)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.selected_mod_keys.clear();
                match res {
                    Ok(moves) => {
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
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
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
        self.active_operation = Some("Eliminando mods...".into());
        cx.notify();
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut count = 0usize;
                    for (cat, name) in items {
                        if core.delete_mod_sync(&game_id, &cat, &name)? {
                            count += 1;
                        }
                    }
                    Ok::<_, mcp_core::error::AppError>(count)
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.selected_mod_keys.clear();
                app.inspected_mod = None;
                match res {
                    Ok(n) => {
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
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn apply_mod_set(&mut self, set: &ModSet, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let mods = set.mods.clone();
        let set_name = set.name.clone();
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    for m in &mods {
                        core.activate_mod_sync(&game_id, &m.category, &m.name)?;
                    }
                    Ok::<_, mcp_core::error::AppError>(mods.len())
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(n) => {
                        app.notify_user(
                            "success",
                            format!("Set '{}' aplicado ({n} mods).", set_name),
                            window,
                            cx,
                        );
                        app.manual_refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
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
        let core = self.core.clone();
        self.vortex_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.scan_vortex_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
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
        cx.notify();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl_or_cmd = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
        let text_focused = self.any_text_input_focused(window, cx);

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
                if let Some((cat, name)) = self.inspected_mod.clone() {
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
        Some(
            div()
                .id("toast-stack")
                .absolute()
                .bottom(px(36.0))
                .right(px(16.0))
                .w(px((360.0 * self.ui_scale).min(420.0)))
                .flex()
                .flex_col()
                .gap_2()
                .children(self.toasts.iter().map(|toast| {
                    let (accent, icon) = match toast.level.as_str() {
                        "error" => (self.palette.danger, IconName::CircleX),
                        "warning" => (self.palette.warning, IconName::TriangleAlert),
                        "success" => (self.palette.emerald, IconName::CircleCheck),
                        _ => (self.palette.accent, IconName::Info),
                    };
                    let toast_id = toast.id;
                    let has_undo = toast.undo.is_some();
                    div()
                        .id(("toast-item", toast_id))
                        .px_3()
                        .py_2()
                        .rounded(px(8.0))
                        .bg(self.palette.bg_secondary)
                        .border_1()
                        .border_color(accent.opacity(0.65))
                        .shadow_lg()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            gpui_kit::component::Icon::new(icon)
                                .size(px(15.0))
                                .text_color(accent)
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme.colors.foreground)
                                .child(toast.message.clone()),
                        )
                        .when(has_undo, |this| {
                            this.child(
                                Button::new(("toast-undo", toast_id))
                                    .xsmall()
                                    .ghost()
                                    .label("Deshacer")
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.execute_toast_undo(toast_id, window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new(("toast-close", toast_id))
                                .xsmall()
                                .ghost()
                                .icon(IconName::X)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.dismiss_toast(toast_id, cx);
                                })),
                        )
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

        div()
            .id("mcp-root")
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.command_palette_open {
                    let key = ev.keystroke.key.as_str();
                    let ctrl_or_cmd = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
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
                }
            }))
            .on_key_down(cx.listener(|this, ev, window, cx| {
                this.handle_key_down(ev, window, cx);
            }))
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
                        NavTab::Vortex => self.render_vortex(window, cx).into_any_element(),
                        NavTab::Reshade => self.render_reshade(window, cx).into_any_element(),
                        NavTab::Settings => self.render_settings(window, cx).into_any_element(),
                    })
                    .when(inspect_open, |this| {
                        this.child(self.render_inspector(window, cx))
                    }),
            )
            .child(
                StatusBar::new()
                    .left(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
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
                                "Monitor FS: activo"
                            } else {
                                "Monitor FS: inactivo"
                            }),
                    )
                    .right(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Ctrl+K Comandos · / Buscar · Espacio Activar · Esc Cerrar"),
                    ),
            )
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

fn load_game_bundle_blocking(
    core: &AppCore,
    game_id: &str,
) -> (Result<LoadedGameBundle, String>, Vec<ModSet>) {
    let cat_res = core.get_catalog_sync(game_id).map_err(|e| e.to_string());
    let state_res = core.get_game_state_sync(game_id).map_err(|e| e.to_string());
    let untracked_res = core
        .scan_untracked_mods_sync(game_id)
        .map_err(|e| e.to_string());
    let bundle = load_game_bundle_parts(cat_res, state_res, untracked_res);
    let sets = core.list_mod_sets_sync(game_id).unwrap_or_default();
    (bundle, sets)
}

pub fn periodic_tick_duration() -> Duration {
    Duration::from_millis(250)
}
