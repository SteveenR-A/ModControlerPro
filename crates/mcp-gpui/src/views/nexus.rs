use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::catalog::{ModComponent, ModItem};
use mcp_core::engine::nexus::{
    format_nexus_iso_date, format_nexus_version, format_unix_date, is_nxm_protocol_registered,
    is_version_newer, NexusAdultFilter, NexusBrowseFilters, NexusModDetail, NexusModFile,
    NexusModSummary, NexusSort, NexusSortDirection, NexusTimeRange,
};
use mcp_core::engine::profiles::GameProfile;
use mcp_core::engine::vortex::{nexus_mods_url_for_profile, NxmLink};
use mcp_core::services::{NexusInstallNameMode, NexusInstallOptions, NexusInstallOutcome};

use crate::state::images::ImageEntry;
use crate::views::app::{ModControlerApp, NavTab, NexusDetailTab, SettingsTab, ToastAction};
use crate::views::downloads::{DownloadRetrySource, DownloadStatus, DownloadTask};

fn nexus_thumb_key(domain: &str, mod_id: u64) -> (String, u64) {
    (domain.trim().to_ascii_lowercase(), mod_id)
}

fn nexus_name_mode_label(mode: NexusInstallNameMode) -> &'static str {
    match mode {
        NexusInstallNameMode::ModAndFile => "Nombre: Mod + Archivo",
        NexusInstallNameMode::FileOnly => "Nombre: Solo archivo",
        NexusInstallNameMode::ModOnly => "Nombre: Solo mod",
    }
}

fn next_nexus_name_mode(mode: NexusInstallNameMode) -> NexusInstallNameMode {
    match mode {
        NexusInstallNameMode::ModAndFile => NexusInstallNameMode::FileOnly,
        NexusInstallNameMode::FileOnly => NexusInstallNameMode::ModOnly,
        NexusInstallNameMode::ModOnly => NexusInstallNameMode::ModAndFile,
    }
}

fn nexus_group_mode_label(grouped: bool) -> &'static str {
    if grouped {
        "Modo: Paquete"
    } else {
        "Modo: Tarjeta separada"
    }
}

fn find_installed_nexus_file<'a>(
    mods: &'a [ModItem],
    file_id: u64,
) -> Option<(&'a ModItem, Option<&'a ModComponent>)> {
    for m in mods {
        if let Some(comp) = m.components.iter().find(|c| c.nexus_file_id == Some(file_id)) {
            return Some((m, Some(comp)));
        }
        if m.nexus_file_id == Some(file_id) {
            return Some((m, None));
        }
    }
    None
}

fn format_nexus_outcome_msg(outcome: &NexusInstallOutcome, file_label: &str) -> String {
    let item = &outcome.item;
    let mut msg = if outcome.added_to_package {
        format!(
            "Añadido '{}' al paquete '{}' en [{}].",
            file_label, item.name, item.category
        )
    } else if outcome.updated_existing {
        format!("'{}' actualizado en [{}].", item.name, item.category)
    } else if outcome.cover_applied && outcome.gallery_saved > 0 {
        format!(
            "'{}' instalado en [{}] con portada (+{} capturas).",
            item.name, item.category, outcome.gallery_saved
        )
    } else if outcome.cover_applied {
        format!("'{}' instalado en [{}] con portada.", item.name, item.category)
    } else {
        format!("'{}' instalado en [{}] (sin portada).", item.name, item.category)
    };
    if outcome.reused_cached_download {
        msg.push_str(" (archivo local reutilizado)");
    }
    msg
}

fn format_nexus_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn format_compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

fn parse_optional_u64_input(raw: &str) -> Option<u64> {
    let digits: String = raw.trim().chars().filter(|c| *c != ',' && *c != '_').collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok()
    }
}

fn parse_optional_mb_to_kb(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    let mb = cleaned.parse::<f64>().ok()?;
    if !mb.is_finite() || mb < 0.0 {
        return None;
    }
    Some((mb * 1024.0).round() as u64)
}

fn format_kb_as_mb(kb: u64) -> String {
    let mb = kb as f64 / 1024.0;
    if (mb.fract()).abs() < 0.05 {
        format!("{:.0} MB", mb)
    } else {
        format!("{:.1} MB", mb)
    }
}

fn format_range_chip(label: &str, min_v: Option<String>, max_v: Option<String>) -> Option<String> {
    match (min_v, max_v) {
        (Some(a), Some(b)) => Some(format!("{label}: {a}–{b}")),
        (Some(a), None) => Some(format!("{label} ≥ {a}")),
        (None, Some(b)) => Some(format!("{label} ≤ {b}")),
        (None, None) => None,
    }
}

fn tri_state_bool_label(prefix: &str, val: Option<bool>) -> String {
    match val {
        None => format!("{prefix}: Todos"),
        Some(true) => format!("{prefix}: Sí"),
        Some(false) => format!("{prefix}: No"),
    }
}

fn build_tri_state_bool_menu(
    mut menu: gpui_kit::component::menu::PopupMenu,
    current: Option<bool>,
    app_entity: Entity<ModControlerApp>,
    setter: fn(&mut NexusBrowseFilters, Option<bool>),
) -> gpui_kit::component::menu::PopupMenu {
    for (opt, label) in [
        (None, "Todos"),
        (Some(true), "Sí"),
        (Some(false), "No"),
    ] {
        let e = app_entity.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .checked(current == opt)
                .on_click(move |_, window, cx| {
                    e.update(cx, |app, cx| {
                        setter(&mut app.nexus_filters, opt);
                        app.nexus_browse_game(true, window, cx);
                    });
                }),
        );
    }
    menu
}

fn build_time_range_menu(
    mut menu: gpui_kit::component::menu::PopupMenu,
    current: NexusTimeRange,
    app_entity: Entity<ModControlerApp>,
    setter: fn(&mut NexusBrowseFilters, NexusTimeRange),
) -> gpui_kit::component::menu::PopupMenu {
    for opt in NexusTimeRange::all().iter().copied() {
        let e = app_entity.clone();
        menu = menu.item(
            PopupMenuItem::new(opt.label())
                .checked(current == opt)
                .on_click(move |_, window, cx| {
                    e.update(cx, |app, cx| {
                        setter(&mut app.nexus_filters, opt);
                        app.nexus_browse_game(true, window, cx);
                    });
                }),
        );
    }
    menu
}

impl ModControlerApp {
    pub fn reset_nexus_scroll(&mut self) {
        self.nexus_scroll_epoch = self.nexus_scroll_epoch.wrapping_add(1);
    }

    pub fn any_nexus_filter_input_focused(&self, window: &Window, cx: &App) -> bool {
        self.nexus_search_input.focus_handle(cx).is_focused(window)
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
    }

    pub fn clear_nexus_filter_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [
            &self.nexus_filter_author_input,
            &self.nexus_filter_uploader_input,
            &self.nexus_filter_description_input,
            &self.nexus_filter_mod_id_input,
            &self.nexus_filter_min_downloads_input,
            &self.nexus_filter_max_downloads_input,
            &self.nexus_filter_min_endorsements_input,
            &self.nexus_filter_max_endorsements_input,
            &self.nexus_filter_min_size_mb_input,
            &self.nexus_filter_max_size_mb_input,
        ] {
            let input = input.clone();
            input.update(cx, |s, cx| {
                if !s.value().is_empty() {
                    s.set_value("", window, cx);
                }
            });
        }
    }

    pub fn sync_nexus_filter_inputs_into_state(&mut self, cx: &App) {
        let non_empty = |v: &str| {
            let t = v.trim();
            (!t.is_empty()).then(|| t.to_string())
        };
        self.nexus_filters.author = non_empty(&self.nexus_filter_author_input.read(cx).value());
        self.nexus_filters.uploader = non_empty(&self.nexus_filter_uploader_input.read(cx).value());
        self.nexus_filters.description =
            non_empty(&self.nexus_filter_description_input.read(cx).value());
        self.nexus_filters.mod_id =
            parse_optional_u64_input(&self.nexus_filter_mod_id_input.read(cx).value());
        self.nexus_filters.min_downloads =
            parse_optional_u64_input(&self.nexus_filter_min_downloads_input.read(cx).value());
        self.nexus_filters.max_downloads =
            parse_optional_u64_input(&self.nexus_filter_max_downloads_input.read(cx).value());
        self.nexus_filters.min_endorsements =
            parse_optional_u64_input(&self.nexus_filter_min_endorsements_input.read(cx).value());
        self.nexus_filters.max_endorsements =
            parse_optional_u64_input(&self.nexus_filter_max_endorsements_input.read(cx).value());
        self.nexus_filters.min_file_size_kb =
            parse_optional_mb_to_kb(&self.nexus_filter_min_size_mb_input.read(cx).value());
        self.nexus_filters.max_file_size_kb =
            parse_optional_mb_to_kb(&self.nexus_filter_max_size_mb_input.read(cx).value());
    }

    pub fn nexus_reset_all_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_nexus_filter_inputs(window, cx);
        self.nexus_filters.clear();
        self.nexus_browse_game(true, window, cx);
    }

    pub fn nexus_load_game_facets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.active_game().cloned() else {
            return;
        };
        let Some(domain) = game
            .nexus_domain
            .clone()
            .or_else(|| mcp_core::engine::vortex::nexus_game_slug(&game.id).map(ToString::to_string))
        else {
            return;
        };
        if self.nexus_facets_loading
            && self.nexus_facets_domain.as_deref() == Some(domain.as_str())
        {
            return;
        }
        self.nexus_facets_loading = true;
        self.nexus_facets_domain = Some(domain.clone());
        let core = self.core.clone();
        let rt = self.runtime.clone();
        let game_id = game.id.clone();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.nexus_get_game_facets(&game_id).await })
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.active_game_id.as_deref() != Some(game.id.as_str()) {
                    return;
                }
                app.nexus_facets_loading = false;
                if let Ok(facets) = res {
                    app.nexus_facets = Some(facets);
                    app.nexus_facets_domain = Some(domain);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_nexus_explorer_with_query(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(q) = query {
            let input = self.nexus_search_input.clone();
            input.update(cx, |s, cx| s.set_value(&q, window, cx));
        }
        self.current_tab = NavTab::Nexus;
        self.nexus_browse_game(true, window, cx);
    }

    pub fn nexus_auto_resolve_domain(
        &mut self,
        game_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.nexus_domain_resolving {
            return;
        }
        self.nexus_domain_resolving = true;
        cx.notify();
        let core = self.core.clone();
        let rt = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        core.resolve_and_save_game_nexus_domain(&game_id).await
                    })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.nexus_domain_resolving = false;
                match res {
                    Ok(Some(prof)) => {
                        let dom = prof.nexus_domain.as_deref().unwrap_or_default();
                        app.notify_user(
                            "success",
                            format!("Dominio Nexus detectado para '{}': {dom}", prof.name),
                            window,
                            cx,
                        );
                        app.reload_games_and_refresh(window, cx);
                        app.nexus_browse_game(true, window, cx);
                    }
                    Ok(None) => {
                        app.notify_user(
                            "warning",
                            "No se pudo detectar automáticamente. Busca el juego en nexusmods.com y pega el dominio o URL.",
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

    pub fn nexus_save_manual_domain(
        &mut self,
        game_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.nexus_domain_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.notify_user(
                "warning",
                "Escribe o pega el dominio (ej. darksouls2) o la URL de nexusmods.com.",
                window,
                cx,
            );
            return;
        }
        match self.core.set_game_nexus_domain_sync(&game_id, Some(raw)) {
            Ok(prof) => {
                let dom = prof.nexus_domain.as_deref().unwrap_or_default().to_string();
                let input = self.nexus_domain_input.clone();
                input.update(cx, |s, cx| s.set_value("", window, cx));
                self.notify_user(
                    "success",
                    format!("Dominio Nexus guardado para '{}': {dom}", prof.name),
                    window,
                    cx,
                );
                self.reload_games_and_refresh(window, cx);
                self.nexus_browse_game(true, window, cx);
            }
            Err(e) => self.notify_user("error", e.to_string(), window, cx),
        }
    }

    #[inline(never)]
    fn render_nexus_missing_domain(
        &self,
        game: &GameProfile,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let web_url = nexus_mods_url_for_profile(Some(game), None);
        let game_id_auto = game.id.clone();
        let game_id_save = game.id.clone();
        let resolving = self.nexus_domain_resolving;
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_8()
            .child(
                Icon::new(IconName::Globe)
                    .size_8()
                    .text_color(theme.colors.muted_foreground),
            )
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .child(format!("'{}' no tiene dominio Nexus configurado", game.name)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.colors.muted_foreground)
                    .child("Puedes detectarlo automáticamente o pegar el dominio/URL de Nexus Mods para este juego."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("nexus-auto-detect-domain")
                            .small()
                            .primary()
                            .disabled(resolving)
                            .icon(IconName::Search)
                            .label(if resolving {
                                "Buscando..."
                            } else {
                                "Detectar automáticamente en Nexus"
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.nexus_auto_resolve_domain(game_id_auto.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new("nexus-missing-domain-web")
                            .small()
                            .outline()
                            .icon(IconName::ExternalLink)
                            .label("Buscar en nexusmods.com")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let _ = mcp_core::engine::platform::open_url(&web_url);
                                let _ = (this, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .w(px(460.0))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.nexus_domain_input).small()),
                    )
                    .child(
                        Button::new("nexus-save-manual-domain")
                            .small()
                            .outline()
                            .label("Guardar dominio")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.nexus_save_manual_domain(game_id_save.clone(), window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    pub fn nexus_browse_game(
        &mut self,
        reset_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game) = self.active_game().cloned() else {
            return;
        };
        let domain_opt = game
            .nexus_domain
            .clone()
            .or_else(|| mcp_core::engine::vortex::nexus_game_slug(&game.id).map(ToString::to_string));
        if let Some(ref dom) = domain_opt {
            if self.nexus_facets_domain.as_deref() != Some(dom.as_str())
                || (self.nexus_facets.is_none() && !self.nexus_facets_loading)
            {
                self.nexus_load_game_facets(window, cx);
            }
        }
        if reset_page {
            self.nexus_offset = 0;
        }
        self.sync_nexus_filter_inputs_into_state(cx);
        let search_raw = self.nexus_search_input.read(cx).value().trim().to_string();
        let search = if search_raw.is_empty() {
            None
        } else {
            Some(search_raw)
        };
        let sort = self.nexus_sort;
        let sort_direction = self.nexus_sort_direction;
        let filters = self.nexus_filters.clone();
        let offset = self.nexus_offset;
        let count = 24;
        let game_id = game.id.clone();

        self.nexus_browse_seq = self.nexus_browse_seq.wrapping_add(1);
        self.reset_nexus_scroll();
        let req_seq = self.nexus_browse_seq;
        self.nexus_loading = true;
        self.nexus_error = None;
        cx.notify();

        let core = self.core.clone();
        let rt = self.runtime.clone();
        let req_game_id = game_id.clone();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        core.nexus_browse_mods(
                            &game_id,
                            search,
                            sort,
                            sort_direction,
                            filters,
                            offset,
                            count,
                        )
                        .await
                    })
                })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                if app.active_game_id.as_deref() != Some(req_game_id.as_str())
                    || app.nexus_browse_seq != req_seq
                {
                    return;
                }
                app.nexus_loading = false;
                match res {
                    Ok(page) => {
                        app.nexus_total_count = page.total_count;
                        app.nexus_results = page.items.clone();
                        app.nexus_error = None;
                        app.reset_nexus_scroll();
                        app.prefetch_nexus_thumbnails(&page.items, window, cx);
                    }
                    Err(e) => {
                        app.nexus_error = Some(e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn ensure_visible_nexus_thumbnails_loaded(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<String> = self
            .nexus_results
            .iter()
            .filter_map(|item| {
                let key = nexus_thumb_key(&item.game_domain, item.mod_id);
                self.nexus_thumb_paths
                    .get(&key)
                    .filter(|p| std::path::Path::new(p).is_file())
                    .cloned()
            })
            .collect();
        for path in paths {
            self.ensure_nexus_image_loaded(&path, 0, cx);
        }
    }

    fn prefetch_nexus_thumbnails(
        &mut self,
        items: &[NexusModSummary],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut to_fetch = Vec::new();
        for item in items {
            let key = nexus_thumb_key(&item.game_domain, item.mod_id);
            if let Some(existing_path) = self.nexus_thumb_paths.get(&key).cloned() {
                if std::path::Path::new(&existing_path).is_file() {
                    self.ensure_nexus_image_loaded(&existing_path, 0, cx);
                    continue;
                }
                self.nexus_thumb_paths.remove(&key);
            }
            let Some(url) = item
                .thumbnail_url
                .as_ref()
                .or(item.picture_url.as_ref())
                .cloned()
            else {
                continue;
            };
            let cache_key = format!("{}_{}", key.0, item.mod_id);
            to_fetch.push((key, url, cache_key));
        }
        if to_fetch.is_empty() {
            return;
        }

        let core = self.core.clone();
        let rt = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            cx.background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
                        let mut handles = Vec::with_capacity(to_fetch.len());
                        for (thumb_key, url, cache_key) in to_fetch {
                            let c = core.clone();
                            let permit = sem.clone();
                            let tx = tx.clone();
                            handles.push(tokio::spawn(async move {
                                let _guard = permit.acquire_owned().await.ok()?;
                                if let Ok(local_path) =
                                    c.nexus_cache_thumbnail(&url, &cache_key).await
                                {
                                    let _ = tx.send((
                                        thumb_key,
                                        local_path.to_string_lossy().into_owned(),
                                    ));
                                }
                                Some(())
                            }));
                        }
                        for h in handles {
                            let _ = h.await;
                        }
                    });
                })
                .detach();

            while let Some((thumb_key, path_str)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.ensure_nexus_image_loaded(&path_str, 0, cx);
                    app.nexus_thumb_paths.insert(thumb_key, path_str);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn nexus_load_mod_detail(
        &mut self,
        game_domain: String,
        mod_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.nexus_selected_mod_id = Some(mod_id);
        self.nexus_detail_loading = true;
        self.nexus_detail_error = None;
        self.nexus_selected_detail = None;
        self.nexus_gallery_index = 0;
        self.nexus_detail_tab = NexusDetailTab::Description;
        cx.notify();

        let core = self.core.clone();
        let rt = self.runtime.clone();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.nexus_get_mod_detail(&game_domain, mod_id).await })
                })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                if app.nexus_selected_mod_id != Some(mod_id) {
                    return;
                }
                app.nexus_detail_loading = false;
                match res {
                    Ok(detail) => {
                        app.nexus_detail_error = None;
                        let gallery_to_fetch: Vec<(String, String)> = detail
                            .gallery_urls
                            .iter()
                            .enumerate()
                            .filter(|(_, u)| !app.nexus_gallery_paths.contains_key(*u))
                            .take(16)
                            .map(|(i, u)| {
                                (
                                    u.clone(),
                                    format!(
                                        "{}_{}_gal_{}",
                                        detail.summary.game_domain, detail.summary.mod_id, i
                                    ),
                                )
                            })
                            .collect();
                        if !gallery_to_fetch.is_empty() {
                            let c = app.core.clone();
                            let r = app.runtime.clone();
                            cx.spawn_in(window, async move |this2, cx2| {
                                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                                cx2.background_executor()
                                    .spawn(async move {
                                        r.block_on(async move {
                                            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
                                            let mut handles = Vec::with_capacity(gallery_to_fetch.len());
                                            for (url, ckey) in gallery_to_fetch {
                                                let c_inner = c.clone();
                                                let permit = sem.clone();
                                                let tx_inner = tx.clone();
                                                handles.push(tokio::spawn(async move {
                                                    let _g = permit.acquire_owned().await.ok()?;
                                                    if let Ok(path) =
                                                        c_inner.nexus_cache_thumbnail(&url, &ckey).await
                                                    {
                                                        let _ = tx_inner.send((
                                                            url,
                                                            path.to_string_lossy().into_owned(),
                                                        ));
                                                    }
                                                    Some(())
                                                }));
                                            }
                                            for h in handles {
                                                let _ = h.await;
                                            }
                                        });
                                    })
                                    .detach();
                                while let Some((u, p)) = rx.recv().await {
                                    let _ = this2.update(cx2, |a, cx| {
                                        a.ensure_nexus_image_loaded(&p, 1, cx);
                                        a.nexus_gallery_paths.insert(u, p);
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        }
                        app.nexus_selected_detail = Some(detail);
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        app.nexus_detail_error = Some(msg.clone());
                        app.notify_user("error", msg, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn check_and_redirect_missing_dependencies(
        &mut self,
        mod_name: &str,
        nexus_mod_id: Option<u64>,
        file_names: &[String],
        nexus_requirements: &[mcp_core::engine::nexus::NexusModRequirement],
        _open_in_browser: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let missing = self.core.find_missing_dependencies_sync(
            &game_id,
            mod_name,
            nexus_mod_id,
            file_names,
            nexus_requirements,
        );
        if missing.is_empty() {
            return;
        }
        let names = missing
            .iter()
            .map(|d| d.name.clone())
            .collect::<Vec<_>>()
            .join(", ");
        let primary_action = missing.iter().find_map(|d| {
            if let (Some(domain), Some(id)) = (d.nexus_domain.clone(), d.nexus_mod_id) {
                Some(ToastAction::OpenNexusMod {
                    label: format!("Ir a {}", d.name),
                    domain,
                    mod_id: id,
                })
            } else {
                d.url.clone().map(|url| ToastAction::OpenUrl {
                    label: format!("Abrir {}", d.name),
                    url,
                })
            }
        });

        self.push_toast_rich(
            "warning",
            Some(format!("Requisitos faltantes ({})", missing.len())),
            format!("'{mod_name}' requiere: {names}."),
            primary_action,
            window,
            cx,
        );
    }

    pub fn nexus_install_file(
        &mut self,
        detail: NexusModDetail,
        file: NexusModFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.nexus_install_file_with_cache(detail, file, true, window, cx);
    }

    pub fn nexus_install_file_with_cache(
        &mut self,
        detail: NexusModDetail,
        file: NexusModFile,
        reuse_cached_download: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        self.check_and_redirect_missing_dependencies(
            &detail.summary.name,
            Some(detail.summary.mod_id),
            &[file.file_name.clone(), file.name.clone()],
            &detail.requirements,
            false,
            window,
            cx,
        );
        let core = self.core.clone();
        let rt = self.runtime.clone();
        let mod_name = detail.summary.name.clone();
        let file_label = file.name.clone();
        let task_id = self.next_download_id;
        self.next_download_id += 1;
        let file_id = file.file_id;
        let dl_progress = self.download_progress.clone();
        let preferred_cover_url = (self.nexus_gallery_index > 0)
            .then(|| detail.gallery_urls.get(self.nexus_gallery_index).cloned())
            .flatten();
        let has_cached = reuse_cached_download
            && self
                .core
                .find_cached_nexus_download(detail.summary.mod_id, &file)
                .is_some();
        let install_opts = NexusInstallOptions {
            name_mode: self.nexus_install_name_mode,
            group_by_mod_id: self.nexus_group_by_mod_id,
            preferred_cover_url,
            save_gallery_images: self.nexus_save_gallery,
            auto_clean_download: self.nexus_auto_clean_downloads,
            reuse_cached_download,
        };
        let total_hint = (file.size_bytes > 0).then_some(file.size_bytes);

        self.downloads.insert(
            0,
            DownloadTask {
                id: task_id,
                mod_name: mod_name.clone(),
                file_name: file.file_name.clone(),
                bytes_downloaded: if has_cached { total_hint.unwrap_or(0) } else { 0 },
                total_bytes: total_hint,
                stage_label: if has_cached {
                    "Usando archivo local...".to_string()
                } else {
                    "En cola...".to_string()
                },
                status: DownloadStatus::Queued,
                error: None,
                retry_source: Some(DownloadRetrySource::NexusFile {
                    game_id: game_id.clone(),
                    detail: detail.clone(),
                    file: file.clone(),
                }),
            },
        );
        self.nexus_installing_file_id = Some(file_id);
        self.active_operation = Some(if has_cached {
            format!("Instalando {} desde caché local...", mod_name)
        } else {
            format!("Descargando {}...", mod_name)
        });
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let dl_ref = dl_progress.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        core.nexus_install_mod_file_detailed(
                            &game_id,
                            &detail,
                            &file,
                            None,
                            None,
                            &install_opts,
                            |dl, total, stage| {
                                if let Ok(mut map) = dl_ref.lock() {
                                    map.insert(task_id, (dl, total.or(total_hint), stage.to_string()));
                                }
                            },
                        )
                        .await
                    })
                })
                .await;

            if let Ok(mut map) = dl_progress.lock() {
                map.remove(&task_id);
            }

            let _ = this.update_in(cx, |app, window, cx| {
                if app.nexus_installing_file_id == Some(file_id) {
                    app.nexus_installing_file_id = None;
                }
                app.active_operation = None;
                app.nexus_cache_bytes = app.core.nexus_cache_size_bytes_sync();
                match res {
                    Ok(outcome) => {
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.status = DownloadStatus::Completed;
                            task.stage_label = if outcome.added_to_package {
                                format!("Añadido a paquete [{}]", outcome.item.category)
                            } else {
                                format!("Instalado en [{}]", outcome.item.category)
                            };
                            if let Some(t) = task.total_bytes {
                                task.bytes_downloaded = t;
                            }
                        }
                        app.notify_user(
                            "success",
                            format_nexus_outcome_msg(&outcome, &file_label),
                            window,
                            cx,
                        );
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.status = DownloadStatus::Failed;
                            task.stage_label = "Error en descarga/instalación".to_string();
                            task.error = Some(msg.clone());
                        }
                        app.notify_user("error", msg, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn nexus_install_nxm_direct(
        &mut self,
        game_id: String,
        link: NxmLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        let rt = self.runtime.clone();
        let task_id = self.next_download_id;
        self.next_download_id += 1;
        let dl_progress = self.download_progress.clone();
        let install_opts = NexusInstallOptions {
            name_mode: self.nexus_install_name_mode,
            group_by_mod_id: self.nexus_group_by_mod_id,
            preferred_cover_url: None,
            save_gallery_images: self.nexus_save_gallery,
            auto_clean_download: self.nexus_auto_clean_downloads,
            reuse_cached_download: true,
        };

        let nxm_file_label = link
            .file_id
            .map(|id| format!("archivo #{id}"))
            .unwrap_or_else(|| "archivo nxm://".to_string());

        self.downloads.insert(
            0,
            DownloadTask {
                id: task_id,
                mod_name: format!("Mod Nexus #{}", link.mod_id),
                file_name: nxm_file_label.clone(),
                bytes_downloaded: 0,
                total_bytes: None,
                stage_label: "Consultando enlace nxm://...".to_string(),
                status: DownloadStatus::Queued,
                error: None,
                retry_source: Some(DownloadRetrySource::NxmLink {
                    game_id: game_id.clone(),
                    link: link.clone(),
                }),
            },
        );
        self.active_overlay = None;
        self.active_operation = Some(format!("Descargando mod #{} desde nxm://...", link.mod_id));
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let dl_ref = dl_progress.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        core.nexus_install_from_nxm_detailed(
                            &game_id,
                            &link,
                            &install_opts,
                            |dl, total, stage| {
                                if let Ok(mut map) = dl_ref.lock() {
                                    map.insert(task_id, (dl, total, stage.to_string()));
                                }
                            },
                        )
                        .await
                    })
                })
                .await;

            if let Ok(mut map) = dl_progress.lock() {
                map.remove(&task_id);
            }

            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                app.nexus_cache_bytes = app.core.nexus_cache_size_bytes_sync();
                match res {
                    Ok(outcome) => {
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.mod_name = outcome.item.name.clone();
                            task.status = DownloadStatus::Completed;
                            task.stage_label = if outcome.added_to_package {
                                format!("Añadido a paquete [{}]", outcome.item.category)
                            } else {
                                format!("Instalado en [{}]", outcome.item.category)
                            };
                            if let Some(t) = task.total_bytes {
                                task.bytes_downloaded = t;
                            }
                        }
                        app.notify_user(
                            "success",
                            format_nexus_outcome_msg(&outcome, &nxm_file_label),
                            window,
                            cx,
                        );
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.status = DownloadStatus::Failed;
                            task.stage_label = "Error en enlace nxm://".to_string();
                            task.error = Some(msg.clone());
                        }
                        app.notify_user("error", msg, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn nexus_open_free_download(
        &mut self,
        mod_name: String,
        file_name: String,
        nmm_url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !is_nxm_protocol_registered() {
            let _ = self.core.register_nxm_protocol_sync();
        }
        let detail_ctx = self
            .nexus_selected_detail
            .as_ref()
            .filter(|d| d.summary.name == mod_name)
            .map(|d| (Some(d.summary.mod_id), d.requirements.clone()));
        let (mod_id_opt, reqs) = detail_ctx.unwrap_or((None, Vec::new()));
        self.check_and_redirect_missing_dependencies(
            &mod_name,
            mod_id_opt,
            &[file_name.clone()],
            &reqs,
            true,
            window,
            cx,
        );
        match mcp_core::engine::platform::open_url(&nmm_url) {
            Ok(()) => {
                self.push_toast_rich(
                    "info",
                    Some("Descarga Nexus Free".into()),
                    format!(
                        "Haz clic en 'Slow Download' en tu navegador para '{mod_name}' ({file_name}); la descarga iniciará automáticamente aquí."
                    ),
                    None,
                    window,
                    cx,
                );
            }
            Err(e) => self.notify_user("error", e.to_string(), window, cx),
        }
    }

    pub fn nexus_enrich_active_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.active_operation = Some("Buscando portadas en Nexus Mods...".into());
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.nexus_enrich_library(&game_id).await })
                })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok(report) => {
                        let level = if report.updated > 0 { "success" } else { "info" };
                        app.notify_user(
                            level,
                            format!(
                                "Enriquecimiento Nexus: {} actualizados, {} omitidos, {} con error.",
                                report.updated, report.skipped, report.failed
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

    pub fn nexus_connect_api_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api_key = self.nexus_api_key_input.read(cx).value().trim().to_string();
        if api_key.is_empty() {
            self.notify_user(
                "warning",
                "Pega tu API Key personal de Nexus Mods antes de conectar.",
                window,
                cx,
            );
            return;
        }
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.active_operation = Some("Validando cuenta Nexus Mods...".into());
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.nexus_login_with_api_key(api_key).await })
                })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok(account) => {
                        let tier = if account.is_premium {
                            "Premium"
                        } else {
                            "Free"
                        };
                        app.nexus_account = Some(account.clone());
                        let input = app.nexus_api_key_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        app.notify_user(
                            "success",
                            format!("Conectado a Nexus Mods como @{} ({tier}).", account.name),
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

    pub fn nexus_disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.core.nexus_logout_sync() {
            Ok(()) => {
                self.nexus_account = None;
                self.notify_user("info", "Sesión de Nexus Mods cerrada.", window, cx);
            }
            Err(e) => self.notify_user("error", e.to_string(), window, cx),
        }
    }

    pub fn register_nxm_handler(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.core.register_nxm_protocol_sync() {
            Ok(msg) => self.notify_user("success", msg, window, cx),
            Err(e) => self.notify_user("error", e.to_string(), window, cx),
        }
    }

    #[inline(never)]
    pub fn render_nexus(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let active_game = self.active_game().cloned();

        let Some(game) = active_game else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_8()
                .child("Selecciona un juego para explorar sus mods en Nexus Mods.")
                .into_any_element();
        };

        let nexus_domain = game
            .nexus_domain
            .clone()
            .or_else(|| mcp_core::engine::vortex::nexus_game_slug(&game.id).map(ToString::to_string));

        if self.nexus_full_view && self.nexus_selected_mod_id.is_some() {
            return self
                .render_nexus_full_detail(&game, nexus_domain.as_deref(), cx)
                .into_any_element();
        }

        let active_filter_count = self.nexus_filters.active_count();
        let filters_open = self.nexus_filters_open;
        let inspect_open = self.nexus_selected_mod_id.is_some();
        let viewport_w = f32::from(window.viewport_size().width);
        let sidebar_w = if self.sidebar_collapsed {
            64.0
        } else {
            (248.0 * self.ui_scale).min(300.0)
        };
        let inspector_w = if inspect_open {
            (360.0 * self.ui_scale).min(430.0)
        } else {
            0.0
        };
        let avail_w = (viewport_w - sidebar_w - inspector_w - 40.0).max(260.0);
        let cols = ((avail_w + 14.0) / (235.0 * self.ui_scale + 14.0))
            .floor()
            .clamp(1.0, 5.0) as usize;

        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_row()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.render_nexus_toolbar(&game, cx))
                    .when(active_filter_count > 0, |col| {
                        col.child(self.render_nexus_active_filter_chips(cx))
                    })
                    .when(filters_open, |col| {
                        col.child(self.render_nexus_filter_panel(cx))
                    })
                    .child(if nexus_domain.is_none() {
                        self.render_nexus_missing_domain(&game, cx)
                    } else if self.nexus_loading && self.nexus_results.is_empty() {
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(Spinner::new().color(self.palette.accent))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!("Consultando Nexus Mods para {}...", game.name)),
                            )
                            .into_any_element()
                    } else if let Some(ref err) = self.nexus_error {
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .p_8()
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size_8()
                                    .text_color(self.palette.warning),
                            )
                            .child(div().text_sm().font_semibold().child("Error consultando Nexus Mods"))
                            .child(
                                div()
                                    .text_xs()
                                    .max_w(px(460.0))
                                    .text_color(theme.colors.muted_foreground)
                                    .child(err.clone()),
                            )
                            .child(
                                Button::new("nexus-retry-btn")
                                    .small()
                                    .primary()
                                    .icon(IconName::RefreshCw)
                                    .label("Reintentar")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.nexus_browse_game(false, window, cx);
                                    })),
                            )
                            .into_any_element()
                    } else if self.nexus_results.is_empty() {
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .p_8()
                            .child(
                                Icon::new(IconName::SearchX)
                                    .size_7()
                                    .text_color(theme.colors.muted_foreground),
                            )
                            .child(div().text_base().font_semibold().child("Sin resultados en Nexus Mods"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Prueba otro término de búsqueda o cambia los filtros."),
                            )
                            .when(active_filter_count > 0, |col| {
                                col.child(
                                    Button::new("nexus-empty-reset-filters")
                                        .small()
                                        .outline()
                                        .icon(IconName::RotateCcw)
                                        .label("Restablecer filtros")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.nexus_reset_all_filters(window, cx);
                                        })),
                                )
                            })
                            .into_any_element()
                    } else {
                        self.render_nexus_results_grid(nexus_domain.as_deref(), cols, cx)
                    }),
            )
            .when(inspect_open, |root| {
                root.child(self.render_nexus_inspector(cx))
            })
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_toolbar(&self, game: &GameProfile, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let app_entity = cx.entity().clone();
        let current_sort = self.nexus_sort;
        let current_sort_dir = self.nexus_sort_direction;
        let active_filter_count = self.nexus_filters.active_count();
        let adult_filter = self.nexus_filters.adult;
        let selected_category = self.nexus_filters.category.clone();
        let facets_snapshot = self.nexus_facets.clone();
        let facets_loading = self.nexus_facets_loading;
        let filters_open = self.nexus_filters_open;
        let account = self.nexus_account.clone();
        let account_label = match &account {
            Some(acc) => format!(
                "@{} · {}",
                acc.name,
                if acc.is_premium { "Premium" } else { "Free" }
            ),
            None => "Conectar Nexus".to_string(),
        };
        let web_fallback_url = nexus_mods_url_for_profile(Some(game), None);

        div()
            .px_4()
            .py_2p5()
            .border_b_1()
            .border_color(theme.colors.border)
            .bg(self.palette.bg_secondary)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w(px(220.0))
                    .max_w(px(460.0))
                    .child(
                        div().flex_1().child(
                            Input::new(&self.nexus_search_input)
                                .prefix(
                                    Icon::new(IconName::Search)
                                        .size(px(14.0))
                                        .text_color(theme.colors.muted_foreground),
                                )
                                .cleanable(true),
                        ),
                    )
                    .child(
                        Button::new("nexus-search-btn")
                            .small()
                            .primary()
                            .icon(IconName::Search)
                            .label("Buscar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nexus_browse_game(true, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("nexus-sort-btn")
                            .small()
                            .outline()
                            .icon(IconName::SlidersHorizontal)
                            .label(current_sort.label())
                            .dropdown_caret(true)
                            .dropdown_menu_with_anchor(Anchor::TopRight, {
                                let sort_entity = app_entity.clone();
                                move |mut menu, _, _| {
                                    for &sort_opt in NexusSort::all() {
                                        let e = sort_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new(sort_opt.label())
                                                .checked(current_sort == sort_opt)
                                                .on_click(move |_, window, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.nexus_sort = sort_opt;
                                                        app.nexus_browse_game(true, window, cx);
                                                    });
                                                }),
                                        );
                                    }
                                    menu
                                }
                            }),
                    )
                    .when(current_sort.supports_direction(), |row| {
                        row.child(
                            Button::new("nexus-sort-dir-btn")
                                .small()
                                .outline()
                                .label(if current_sort_dir == NexusSortDirection::Desc {
                                    "↓"
                                } else {
                                    "↑"
                                })
                                .tooltip(format!(
                                    "Orden: {} (clic para invertir)",
                                    current_sort_dir.label()
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.nexus_sort_direction = this.nexus_sort_direction.toggle();
                                    this.nexus_browse_game(true, window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("nexus-category-quick-btn")
                            .small()
                            .when(selected_category.is_some(), |b| b.primary())
                            .when(selected_category.is_none(), |b| b.outline())
                            .icon(IconName::Layers)
                            .label(
                                selected_category
                                    .clone()
                                    .unwrap_or_else(|| "Categoría".to_string()),
                            )
                            .dropdown_caret(true)
                            .dropdown_menu_with_anchor(Anchor::TopRight, {
                                let cat_entity = app_entity.clone();
                                let facets_cat = facets_snapshot.clone();
                                let sel_cat = selected_category.clone();
                                move |mut menu, _, _| {
                                    let e_all = cat_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Todas las categorías")
                                            .checked(sel_cat.is_none())
                                            .on_click(move |_, window, cx| {
                                                e_all.update(cx, |app, cx| {
                                                    app.nexus_filters.category = None;
                                                    app.nexus_browse_game(true, window, cx);
                                                });
                                            }),
                                    );
                                    if let Some(ref f) = facets_cat {
                                        for item in &f.categories {
                                            let e = cat_entity.clone();
                                            let cat_name = item.name.clone();
                                            let is_sel =
                                                sel_cat.as_deref() == Some(cat_name.as_str());
                                            menu = menu.item(
                                                PopupMenuItem::new(format!(
                                                    "{} ({})",
                                                    item.name, item.count
                                                ))
                                                .checked(is_sel)
                                                .on_click(move |_, window, cx| {
                                                    let cname = cat_name.clone();
                                                    e.update(cx, |app, cx| {
                                                        app.nexus_filters.category = Some(cname);
                                                        app.nexus_browse_game(true, window, cx);
                                                    });
                                                }),
                                            );
                                        }
                                    } else if facets_loading {
                                        menu = menu.item(
                                            PopupMenuItem::new("Cargando categorías...")
                                                .disabled(true),
                                        );
                                    }
                                    menu
                                }
                            }),
                    )
                    .child(
                        Button::new("nexus-adult-toggle")
                            .small()
                            .when(adult_filter != NexusAdultFilter::Exclude, |b| b.primary())
                            .when(adult_filter == NexusAdultFilter::Exclude, |b| b.outline())
                            .icon(match adult_filter {
                                NexusAdultFilter::Exclude => IconName::EyeOff,
                                NexusAdultFilter::IncludeAll | NexusAdultFilter::OnlyAdult => {
                                    IconName::Eye
                                }
                            })
                            .label(adult_filter.label())
                            .tooltip("Cambiar filtro +18 (Sin +18 / Con +18 / Solo +18)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nexus_filters.adult = this.nexus_filters.adult.next();
                                this.nexus_browse_game(true, window, cx);
                            })),
                    )
                    .child(
                        Button::new("nexus-filters-toggle-btn")
                            .small()
                            .when(filters_open || active_filter_count > 0, |b| b.primary())
                            .when(!filters_open && active_filter_count == 0, |b| b.outline())
                            .icon(IconName::ListFilter)
                            .label(if active_filter_count > 0 {
                                format!("Filtros ({active_filter_count})")
                            } else {
                                "Filtros".to_string()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nexus_filters_open = !this.nexus_filters_open;
                                if this.nexus_filters_open
                                    && this.nexus_facets.is_none()
                                    && !this.nexus_facets_loading
                                {
                                    this.nexus_load_game_facets(window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("nexus-account-pill")
                            .small()
                            .outline()
                            .icon(if account.is_some() {
                                IconName::UserCheck
                            } else {
                                IconName::KeyRound
                            })
                            .label(account_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.settings_subtab = SettingsTab::Nexus;
                                this.select_tab(NavTab::Settings, window, cx);
                            })),
                    )
                    .child(
                        Button::new("nexus-web-fallback")
                            .small()
                            .ghost()
                            .icon(IconName::ExternalLink)
                            .tooltip("Abrir página en navegador externo")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Err(e) =
                                    mcp_core::engine::platform::open_url(&web_fallback_url)
                                {
                                    this.notify_user("error", e.to_string(), window, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_results_grid(
        &self,
        nexus_domain: Option<&str>,
        cols: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let app_entity = cx.entity().clone();

        let mut installed_by_nexus_id: HashMap<u64, mcp_core::engine::catalog::ModItem> =
            HashMap::new();
        let mut installed_by_name: HashMap<String, mcp_core::engine::catalog::ModItem> =
            HashMap::new();
        for m in self.all_mods() {
            if let Some(nid) = m.nexus_mod_id {
                installed_by_nexus_id.entry(nid).or_insert_with(|| m.clone());
            }
            installed_by_name
                .entry(m.name.trim().to_ascii_lowercase())
                .or_insert(m);
        }

        let items: Vec<NexusModSummary> = self
            .nexus_results
            .iter()
            .filter(|item| {
                nexus_domain.is_none_or(|dom| {
                    item.game_domain.trim().is_empty() || item.game_domain.eq_ignore_ascii_case(dom)
                })
            })
            .cloned()
            .collect();
        let selected_id = self.nexus_selected_mod_id;
        let total = self.nexus_total_count;
        let offset = self.nexus_offset;
        let page_num = (offset / 24) + 1;
        let total_pages = ((total.max(1) - 1) / 24) + 1;
        let rows: Vec<Vec<NexusModSummary>> = items.chunks(cols).map(|c| c.to_vec()).collect();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .id(SharedString::from(format!(
                        "nexus-results-{}",
                        self.nexus_scroll_epoch
                    )))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(rows.into_iter().enumerate().map(|(r_idx, chunk)| {
                        let fillers = cols.saturating_sub(chunk.len());
                        div()
                            .id(SharedString::from(format!("nx-row-{r_idx}")))
                            .w_full()
                            .flex()
                            .gap_3()
                            .children(chunk.into_iter().map(|item| {
                                let is_sel = selected_id == Some(item.mod_id);
                                let installed_mod = installed_by_nexus_id
                                    .get(&item.mod_id)
                                    .or_else(|| {
                                        installed_by_name
                                            .get(&item.name.trim().to_ascii_lowercase())
                                    });
                                let status_badge: Option<(&'static str, Hsla, Hsla)> =
                                    match installed_mod {
                                        Some(local) if local.nexus_mod_id.is_some() => {
                                            if is_version_newer(
                                                local.nexus_version.as_deref(),
                                                &item.version,
                                            ) {
                                                Some((
                                                    "Actualización",
                                                    self.palette.warning,
                                                    rgb(0x0f1015).into(),
                                                ))
                                            } else {
                                                Some((
                                                    "Actualizado",
                                                    self.palette.emerald,
                                                    rgb(0x0f1015).into(),
                                                ))
                                            }
                                        }
                                        Some(_) => Some((
                                            "Local",
                                            self.palette.accent,
                                            self.palette.accent_fg,
                                        )),
                                        None => None,
                                    };
                                let thumb_key = nexus_thumb_key(&item.game_domain, item.mod_id);
                                let thumb_elem: AnyElement = if let Some(path) =
                                    self.nexus_thumb_paths.get(&thumb_key)
                                {
                                    match self.image_cache.get(path, 0) {
                                        Some(ImageEntry::Ready(img_ref)) => img(img_ref.clone())
                                            .w_full()
                                            .h_full()
                                            .object_fit(ObjectFit::Cover)
                                            .into_any_element(),
                                        _ => div()
                                            .size_full()
                                            .bg(self.palette.bg_secondary)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Image)
                                                    .size_5()
                                                    .text_color(theme.colors.muted_foreground),
                                            )
                                            .into_any_element(),
                                    }
                                } else {
                                    div()
                                        .size_full()
                                        .bg(self.palette.bg_secondary)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::Package)
                                                .size_5()
                                                .text_color(theme.colors.muted_foreground),
                                        )
                                        .into_any_element()
                                };

                                let mod_id = item.mod_id;
                                let domain = item.game_domain.clone();
                                let cm_mod_name = item.name.clone();
                                let cm_domain = item.game_domain.clone();
                                let cm_web_url = format!(
                                    "https://www.nexusmods.com/{}/mods/{}",
                                    item.game_domain, item.mod_id
                                );
                                let cm_entity = app_entity.clone();
                                div()
                                    .id(SharedString::from(format!("nx-card-{mod_id}")))
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .h(px(252.0))
                                    .rounded(px(6.0))
                                    .overflow_hidden()
                                    .bg(self.palette.bg_card)
                                    .border_1()
                                    .border_color(if is_sel {
                                        self.palette.accent
                                    } else {
                                        theme.colors.border
                                    })
                                    .hover(|s| s.bg(self.palette.bg_card_hover))
                                    .cursor_pointer()
                                    .flex()
                                    .flex_col()
                                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                                        if ev.click_count() >= 2 {
                                            this.nexus_full_view = true;
                                            if this.nexus_selected_mod_id == Some(mod_id)
                                                && this.nexus_selected_detail.is_some()
                                            {
                                                cx.notify();
                                                return;
                                            }
                                        }
                                        this.nexus_load_mod_detail(
                                            domain.clone(),
                                            mod_id,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .context_menu(move |mut menu, _, _| {
                                        let e_copy = cm_entity.clone();
                                        let name_copy = cm_mod_name.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Copiar nombre del mod")
                                                .icon(Icon::new(IconName::Copy))
                                                .on_click(move |_, window, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            name_copy.clone(),
                                                        ),
                                                    );
                                                    e_copy.update(cx, |app, cx| {
                                                        app.notify_user(
                                                            "success",
                                                            format!("Nombre copiado: {name_copy}"),
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        );
                                        let e_full = cm_entity.clone();
                                        let dom_full = cm_domain.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Ver ficha completa")
                                                .icon(Icon::new(IconName::Eye))
                                                .on_click(move |_, window, cx| {
                                                    e_full.update(cx, |app, cx| {
                                                        app.nexus_full_view = true;
                                                        app.nexus_load_mod_detail(
                                                            dom_full.clone(),
                                                            mod_id,
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        );
                                        let url_open = cm_web_url.clone();
                                        menu.item(
                                            PopupMenuItem::new("Abrir en Nexus Mods")
                                                .icon(Icon::new(IconName::ExternalLink))
                                                .on_click(move |_, _, _| {
                                                    let _ = mcp_core::engine::platform::open_url(
                                                        &url_open,
                                                    );
                                                }),
                                        )
                                    })
                                    .child(
                                        div()
                                            .relative()
                                            .w_full()
                                            .h(px(136.0))
                                            .flex_shrink_0()
                                            .overflow_hidden()
                                            .bg(self.palette.bg_secondary)
                                            .border_b_1()
                                            .border_color(theme.colors.border)
                                            .child(thumb_elem)
                                            .when_some(status_badge, |d, (label, bg, fg)| {
                                                d.child(
                                                    div()
                                                        .absolute()
                                                        .top_2()
                                                        .right_2()
                                                        .px_1p5()
                                                        .py(px(1.5))
                                                        .rounded(px(4.0))
                                                        .bg(bg)
                                                        .text_xs()
                                                        .font_semibold()
                                                        .text_color(fg)
                                                        .child(label),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_hidden()
                                            .bg(self.palette.bg_card)
                                            .p_2p5()
                                            .flex()
                                            .flex_col()
                                            .justify_between()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .line_clamp(2)
                                                            .text_color(theme.colors.foreground)
                                                            .child(item.name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(
                                                                theme.colors.muted_foreground,
                                                            )
                                                            .truncate()
                                                            .child(format!("por {}", item.author)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .font_family(mono_font.clone())
                                                    .text_xs()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child(format!(
                                                        "★ {} · ↓ {}",
                                                        format_compact_count(item.endorsements),
                                                        format_compact_count(item.downloads)
                                                    ))
                                                    .when(!item.version.is_empty(), |d| {
                                                        d.child(format_nexus_version(&item.version))
                                                    }),
                                            ),
                                    )
                            }))
                            .children((0..fillers).map(|f_idx| {
                                div()
                                    .id(SharedString::from(format!("nx-fill-{r_idx}-{f_idx}")))
                                    .flex_1()
                                    .min_w(px(200.0))
                            }))
                    })),
            )
            // Pagination bar
            .child(
                div()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_secondary)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono_font.clone())
                            .text_color(theme.colors.muted_foreground)
                            .child(format!("{total} mods · Página {page_num} / {total_pages}")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("nx-prev-page")
                                    .xsmall()
                                    .outline()
                                    .disabled(offset == 0 || self.nexus_loading)
                                    .icon(IconName::ChevronLeft)
                                    .label("Anterior")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.nexus_offset = this.nexus_offset.saturating_sub(24);
                                        this.nexus_browse_game(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("nx-next-page")
                                    .xsmall()
                                    .outline()
                                    .disabled((offset as u64 + 24) >= total || self.nexus_loading)
                                    .icon(IconName::ChevronRight)
                                    .label("Siguiente")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.nexus_offset = this.nexus_offset.saturating_add(24);
                                        this.nexus_browse_game(false, window, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_active_filter_chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let f = &self.nexus_filters;
        let mut chips: Vec<AnyElement> = Vec::new();
        let mut chip_idx: usize = 0;

        let mut push_chip = |label: String,
                             on_remove: Box<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
            let id = SharedString::from(format!("nx-chip-{chip_idx}"));
            chip_idx += 1;
            chips.push(
                Button::new(id)
                    .xsmall()
                    .outline()
                    .icon(IconName::X)
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_remove(this, window, cx);
                        this.nexus_browse_game(true, window, cx);
                    }))
                    .into_any_element(),
            );
        };

        if let Some(ref cat) = f.category {
            push_chip(
                format!("Categoría: {cat}"),
                Box::new(|this, _, _| this.nexus_filters.category = None),
            );
        }
        if let Some(ref lang) = f.language {
            push_chip(
                format!("Idioma: {lang}"),
                Box::new(|this, _, _| this.nexus_filters.language = None),
            );
        }
        for tag in &f.include_tags {
            let t = tag.clone();
            push_chip(
                format!("+Tag: {tag}"),
                Box::new(move |this, _, _| {
                    this.nexus_filters.include_tags.retain(|x| x != &t);
                }),
            );
        }
        for tag in &f.exclude_tags {
            let t = tag.clone();
            push_chip(
                format!("-Tag: {tag}"),
                Box::new(move |this, _, _| {
                    this.nexus_filters.exclude_tags.retain(|x| x != &t);
                }),
            );
        }
        if let Some(ref author) = f.author {
            push_chip(
                format!("Autor: {author}"),
                Box::new(|this, window, cx| {
                    this.nexus_filters.author = None;
                    let input = this.nexus_filter_author_input.clone();
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if let Some(ref uploader) = f.uploader {
            push_chip(
                format!("Uploader: {uploader}"),
                Box::new(|this, window, cx| {
                    this.nexus_filters.uploader = None;
                    let input = this.nexus_filter_uploader_input.clone();
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if let Some(ref desc) = f.description {
            push_chip(
                format!("Desc: {desc}"),
                Box::new(|this, window, cx| {
                    this.nexus_filters.description = None;
                    let input = this.nexus_filter_description_input.clone();
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if let Some(mod_id) = f.mod_id {
            push_chip(
                format!("Mod ID: {mod_id}"),
                Box::new(|this, window, cx| {
                    this.nexus_filters.mod_id = None;
                    let input = this.nexus_filter_mod_id_input.clone();
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if f.adult != NexusAdultFilter::Exclude {
            push_chip(
                f.adult.label().to_string(),
                Box::new(|this, _, _| this.nexus_filters.adult = NexusAdultFilter::Exclude),
            );
        }
        if let Some(label) = format_range_chip(
            "Descargas",
            f.min_downloads.map(format_compact_count),
            f.max_downloads.map(format_compact_count),
        ) {
            push_chip(
                label,
                Box::new(|this, window, cx| {
                    this.nexus_filters.min_downloads = None;
                    this.nexus_filters.max_downloads = None;
                    let min_i = this.nexus_filter_min_downloads_input.clone();
                    let max_i = this.nexus_filter_max_downloads_input.clone();
                    min_i.update(cx, |s, cx| s.set_value("", window, cx));
                    max_i.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if let Some(label) = format_range_chip(
            "Endorsements",
            f.min_endorsements.map(format_compact_count),
            f.max_endorsements.map(format_compact_count),
        ) {
            push_chip(
                label,
                Box::new(|this, window, cx| {
                    this.nexus_filters.min_endorsements = None;
                    this.nexus_filters.max_endorsements = None;
                    let min_i = this.nexus_filter_min_endorsements_input.clone();
                    let max_i = this.nexus_filter_max_endorsements_input.clone();
                    min_i.update(cx, |s, cx| s.set_value("", window, cx));
                    max_i.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if let Some(label) = format_range_chip(
            "Tamaño",
            f.min_file_size_kb.map(format_kb_as_mb),
            f.max_file_size_kb.map(format_kb_as_mb),
        ) {
            push_chip(
                label,
                Box::new(|this, window, cx| {
                    this.nexus_filters.min_file_size_kb = None;
                    this.nexus_filters.max_file_size_kb = None;
                    let min_i = this.nexus_filter_min_size_mb_input.clone();
                    let max_i = this.nexus_filter_max_size_mb_input.clone();
                    min_i.update(cx, |s, cx| s.set_value("", window, cx));
                    max_i.update(cx, |s, cx| s.set_value("", window, cx));
                }),
            );
        }
        if f.created_within != NexusTimeRange::Any {
            push_chip(
                format!("Creado: {}", f.created_within.label()),
                Box::new(|this, _, _| this.nexus_filters.created_within = NexusTimeRange::Any),
            );
        }
        if f.updated_within != NexusTimeRange::Any {
            push_chip(
                format!("Actualizado: {}", f.updated_within.label()),
                Box::new(|this, _, _| this.nexus_filters.updated_within = NexusTimeRange::Any),
            );
        }
        if let Some(v) = f.has_updated {
            push_chip(
                tri_state_bool_label("Actualizado", Some(v)),
                Box::new(|this, _, _| this.nexus_filters.has_updated = None),
            );
        }
        if let Some(v) = f.supports_vortex {
            push_chip(
                tri_state_bool_label("Vortex", Some(v)),
                Box::new(|this, _, _| this.nexus_filters.supports_vortex = None),
            );
        }
        if let Some(v) = f.direct_download_enabled {
            push_chip(
                tri_state_bool_label("Descarga directa", Some(v)),
                Box::new(|this, _, _| this.nexus_filters.direct_download_enabled = None),
            );
        }

        div()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(theme.colors.border)
            .bg(self.palette.bg_secondary)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .children(chips)
            .child(
                Button::new("nx-chips-clear-all")
                    .xsmall()
                    .ghost()
                    .icon(IconName::RotateCcw)
                    .label("Limpiar")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.nexus_reset_all_filters(window, cx);
                    })),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_filter_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        div()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.colors.border)
            .bg(self.palette.bg_card)
            .flex()
            .flex_col()
            .gap_2p5()
            .child(self.render_nexus_filter_row_facets(cx))
            .child(self.render_nexus_filter_row_text(cx))
            .child(self.render_nexus_filter_row_ranges(cx))
            .child(self.render_nexus_filter_row_flags(cx))
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_filter_row_facets(&self, cx: &mut Context<Self>) -> AnyElement {
        let app_entity = cx.entity().clone();
        let f = &self.nexus_filters;
        let facets = self.nexus_facets.clone();
        let facets_loading = self.nexus_facets_loading;

        let cat_label = f
            .category
            .clone()
            .unwrap_or_else(|| "Categoría: Todas".to_string());
        let lang_label = f
            .language
            .clone()
            .unwrap_or_else(|| "Idioma: Todos".to_string());
        let inc_tags_label = if f.include_tags.is_empty() {
            "Incluir etiquetas".to_string()
        } else {
            format!("Incluir etiquetas ({})", f.include_tags.len())
        };
        let exc_tags_label = if f.exclude_tags.is_empty() {
            "Excluir etiquetas".to_string()
        } else {
            format!("Excluir etiquetas ({})", f.exclude_tags.len())
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Button::new("nx-fp-category")
                    .small()
                    .when(f.category.is_some(), |b| b.primary())
                    .when(f.category.is_none(), |b| b.outline())
                    .icon(IconName::Layers)
                    .label(cat_label)
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let facets_c = facets.clone();
                        let cur = f.category.clone();
                        move |mut menu, _, _| {
                            let e_all = e.clone();
                            menu = menu.item(
                                PopupMenuItem::new("Todas las categorías")
                                    .checked(cur.is_none())
                                    .on_click(move |_, window, cx| {
                                        e_all.update(cx, |app, cx| {
                                            app.nexus_filters.category = None;
                                            app.nexus_browse_game(true, window, cx);
                                        });
                                    }),
                            );
                            if let Some(ref fc) = facets_c {
                                for item in &fc.categories {
                                    let e_item = e.clone();
                                    let name = item.name.clone();
                                    let checked = cur.as_deref() == Some(name.as_str());
                                    menu = menu.item(
                                        PopupMenuItem::new(format!(
                                            "{} ({})",
                                            item.name, item.count
                                        ))
                                        .checked(checked)
                                        .on_click(move |_, window, cx| {
                                            let val = name.clone();
                                            e_item.update(cx, |app, cx| {
                                                app.nexus_filters.category = Some(val);
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        }),
                                    );
                                }
                            } else if facets_loading {
                                menu = menu.item(
                                    PopupMenuItem::new("Cargando categorías...").disabled(true),
                                );
                            }
                            menu
                        }
                    }),
            )
            .child(
                Button::new("nx-fp-language")
                    .small()
                    .when(f.language.is_some(), |b| b.primary())
                    .when(f.language.is_none(), |b| b.outline())
                    .icon(IconName::Globe)
                    .label(lang_label)
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let facets_c = facets.clone();
                        let cur = f.language.clone();
                        move |mut menu, _, _| {
                            let e_all = e.clone();
                            menu = menu.item(
                                PopupMenuItem::new("Todos los idiomas")
                                    .checked(cur.is_none())
                                    .on_click(move |_, window, cx| {
                                        e_all.update(cx, |app, cx| {
                                            app.nexus_filters.language = None;
                                            app.nexus_browse_game(true, window, cx);
                                        });
                                    }),
                            );
                            if let Some(ref fc) = facets_c {
                                for item in &fc.languages {
                                    let e_item = e.clone();
                                    let name = item.name.clone();
                                    let checked = cur.as_deref() == Some(name.as_str());
                                    menu = menu.item(
                                        PopupMenuItem::new(format!(
                                            "{} ({})",
                                            item.name, item.count
                                        ))
                                        .checked(checked)
                                        .on_click(move |_, window, cx| {
                                            let val = name.clone();
                                            e_item.update(cx, |app, cx| {
                                                app.nexus_filters.language = Some(val);
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        }),
                                    );
                                }
                            } else if facets_loading {
                                menu = menu.item(
                                    PopupMenuItem::new("Cargando idiomas...").disabled(true),
                                );
                            }
                            menu
                        }
                    }),
            )
            .child(
                Button::new("nx-fp-inc-tags")
                    .small()
                    .when(!f.include_tags.is_empty(), |b| b.primary())
                    .when(f.include_tags.is_empty(), |b| b.outline())
                    .icon(IconName::Check)
                    .label(inc_tags_label)
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let facets_c = facets.clone();
                        let cur = f.include_tags.clone();
                        move |mut menu, _, _| {
                            if !cur.is_empty() {
                                let e_clr = e.clone();
                                menu = menu.item(
                                    PopupMenuItem::new("Limpiar etiquetas incluidas").on_click(
                                        move |_, window, cx| {
                                            e_clr.update(cx, |app, cx| {
                                                app.nexus_filters.include_tags.clear();
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        },
                                    ),
                                );
                            }
                            if let Some(ref fc) = facets_c {
                                for item in fc.tags.iter().take(40) {
                                    let e_item = e.clone();
                                    let name = item.name.clone();
                                    let checked = cur.iter().any(|t| t == &name);
                                    menu = menu.item(
                                        PopupMenuItem::new(format!(
                                            "{} ({})",
                                            item.name, item.count
                                        ))
                                        .checked(checked)
                                        .on_click(move |_, window, cx| {
                                            let val = name.clone();
                                            e_item.update(cx, |app, cx| {
                                                let tags = &mut app.nexus_filters.include_tags;
                                                if let Some(pos) =
                                                    tags.iter().position(|t| t == &val)
                                                {
                                                    tags.remove(pos);
                                                } else {
                                                    tags.push(val.clone());
                                                    app.nexus_filters
                                                        .exclude_tags
                                                        .retain(|t| t != &val);
                                                }
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        }),
                                    );
                                }
                            } else if facets_loading {
                                menu = menu.item(
                                    PopupMenuItem::new("Cargando etiquetas...").disabled(true),
                                );
                            }
                            menu
                        }
                    }),
            )
            .child(
                Button::new("nx-fp-exc-tags")
                    .small()
                    .when(!f.exclude_tags.is_empty(), |b| b.primary())
                    .when(f.exclude_tags.is_empty(), |b| b.outline())
                    .icon(IconName::X)
                    .label(exc_tags_label)
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let facets_c = facets.clone();
                        let cur = f.exclude_tags.clone();
                        move |mut menu, _, _| {
                            if !cur.is_empty() {
                                let e_clr = e.clone();
                                menu = menu.item(
                                    PopupMenuItem::new("Limpiar etiquetas excluidas").on_click(
                                        move |_, window, cx| {
                                            e_clr.update(cx, |app, cx| {
                                                app.nexus_filters.exclude_tags.clear();
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        },
                                    ),
                                );
                            }
                            if let Some(ref fc) = facets_c {
                                for item in fc.tags.iter().take(40) {
                                    let e_item = e.clone();
                                    let name = item.name.clone();
                                    let checked = cur.iter().any(|t| t == &name);
                                    menu = menu.item(
                                        PopupMenuItem::new(format!(
                                            "{} ({})",
                                            item.name, item.count
                                        ))
                                        .checked(checked)
                                        .on_click(move |_, window, cx| {
                                            let val = name.clone();
                                            e_item.update(cx, |app, cx| {
                                                let tags = &mut app.nexus_filters.exclude_tags;
                                                if let Some(pos) =
                                                    tags.iter().position(|t| t == &val)
                                                {
                                                    tags.remove(pos);
                                                } else {
                                                    tags.push(val.clone());
                                                    app.nexus_filters
                                                        .include_tags
                                                        .retain(|t| t != &val);
                                                }
                                                app.nexus_browse_game(true, window, cx);
                                            });
                                        }),
                                    );
                                }
                            } else if facets_loading {
                                menu = menu.item(
                                    PopupMenuItem::new("Cargando etiquetas...").disabled(true),
                                );
                            }
                            menu
                        }
                    }),
            )
            .child(
                Button::new("nx-fp-created")
                    .small()
                    .when(f.created_within != NexusTimeRange::Any, |b| b.primary())
                    .when(f.created_within == NexusTimeRange::Any, |b| b.outline())
                    .icon(IconName::Clock)
                    .label(format!("Creado: {}", f.created_within.label()))
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let cur = f.created_within;
                        move |menu, _, _| {
                            build_time_range_menu(menu, cur, e.clone(), |flt, v| {
                                flt.created_within = v;
                            })
                        }
                    }),
            )
            .child(
                Button::new("nx-fp-updated-range")
                    .small()
                    .when(f.updated_within != NexusTimeRange::Any, |b| b.primary())
                    .when(f.updated_within == NexusTimeRange::Any, |b| b.outline())
                    .icon(IconName::Clock)
                    .label(format!("Actualizado: {}", f.updated_within.label()))
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, {
                        let e = app_entity.clone();
                        let cur = f.updated_within;
                        move |menu, _, _| {
                            build_time_range_menu(menu, cur, e.clone(), |flt, v| {
                                flt.updated_within = v;
                            })
                        }
                    }),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_filter_row_text(&self, _cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(170.0))
                    .child(Input::new(&self.nexus_filter_author_input).small().cleanable(true)),
            )
            .child(
                div()
                    .w(px(170.0))
                    .child(Input::new(&self.nexus_filter_uploader_input).small().cleanable(true)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .child(Input::new(&self.nexus_filter_description_input).small().cleanable(true)),
            )
            .child(
                div()
                    .w(px(120.0))
                    .child(Input::new(&self.nexus_filter_mod_id_input).small().cleanable(true)),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_filter_row_ranges(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Descargas:"),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .child(Input::new(&self.nexus_filter_min_downloads_input).small()),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .child(Input::new(&self.nexus_filter_max_downloads_input).small()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Endorsements:"),
                    )
                    .child(
                        div()
                            .w(px(120.0))
                            .child(Input::new(&self.nexus_filter_min_endorsements_input).small()),
                    )
                    .child(
                        div()
                            .w(px(120.0))
                            .child(Input::new(&self.nexus_filter_max_endorsements_input).small()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Tamaño (MB):"),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .child(Input::new(&self.nexus_filter_min_size_mb_input).small()),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .child(Input::new(&self.nexus_filter_max_size_mb_input).small()),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_filter_row_flags(&self, cx: &mut Context<Self>) -> AnyElement {
        let app_entity = cx.entity().clone();
        let f = &self.nexus_filters;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("nx-fp-has-updated")
                            .small()
                            .when(f.has_updated.is_some(), |b| b.primary())
                            .when(f.has_updated.is_none(), |b| b.outline())
                            .label(tri_state_bool_label("Actualizado", f.has_updated))
                            .dropdown_caret(true)
                            .dropdown_menu_with_anchor(Anchor::TopLeft, {
                                let e = app_entity.clone();
                                let cur = f.has_updated;
                                move |menu, _, _| {
                                    build_tri_state_bool_menu(menu, cur, e.clone(), |flt, v| {
                                        flt.has_updated = v;
                                    })
                                }
                            }),
                    )
                    .child(
                        Button::new("nx-fp-vortex")
                            .small()
                            .when(f.supports_vortex.is_some(), |b| b.primary())
                            .when(f.supports_vortex.is_none(), |b| b.outline())
                            .label(tri_state_bool_label("Vortex", f.supports_vortex))
                            .dropdown_caret(true)
                            .dropdown_menu_with_anchor(Anchor::TopLeft, {
                                let e = app_entity.clone();
                                let cur = f.supports_vortex;
                                move |menu, _, _| {
                                    build_tri_state_bool_menu(menu, cur, e.clone(), |flt, v| {
                                        flt.supports_vortex = v;
                                    })
                                }
                            }),
                    )
                    .child(
                        Button::new("nx-fp-direct-dl")
                            .small()
                            .when(f.direct_download_enabled.is_some(), |b| b.primary())
                            .when(f.direct_download_enabled.is_none(), |b| b.outline())
                            .label(tri_state_bool_label(
                                "Descarga directa",
                                f.direct_download_enabled,
                            ))
                            .dropdown_caret(true)
                            .dropdown_menu_with_anchor(Anchor::TopLeft, {
                                let e = app_entity.clone();
                                let cur = f.direct_download_enabled;
                                move |menu, _, _| {
                                    build_tri_state_bool_menu(menu, cur, e.clone(), |flt, v| {
                                        flt.direct_download_enabled = v;
                                    })
                                }
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("nx-fp-clear")
                            .small()
                            .outline()
                            .icon(IconName::RotateCcw)
                            .label("Limpiar todo")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nexus_reset_all_filters(window, cx);
                            })),
                    )
                    .child(
                        Button::new("nx-fp-apply")
                            .small()
                            .primary()
                            .icon(IconName::Search)
                            .label("Aplicar filtros")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.nexus_browse_game(true, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_inspector(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let inspector_w = (360.0 * self.ui_scale).min(430.0);
        let account = self.nexus_account.clone();
        let is_premium = account.as_ref().is_some_and(|a| a.is_premium);
        let nxm_registered = is_nxm_protocol_registered();
        let selected_mod_id = self.nexus_selected_mod_id;
        let insp_entity = cx.entity().clone();
        let name_mode = self.nexus_install_name_mode;
        let group_by_mod_id = self.nexus_group_by_mod_id;
        let installed_mods_for_detail: Vec<mcp_core::engine::catalog::ModItem> = selected_mod_id
            .map(|nid| {
                self.all_mods()
                    .into_iter()
                    .filter(|m| m.nexus_mod_id == Some(nid))
                    .collect()
            })
            .unwrap_or_default();

        let header = div()
            .px_3p5()
            .py_2p5()
            .border_b_1()
            .border_color(theme.colors.border)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child("Detalle en Nexus Mods"),
            )
            .child(
                Button::new("nx-close-inspector")
                    .xsmall()
                    .ghost()
                    .icon(IconName::X)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nexus_selected_mod_id = None;
                        this.nexus_selected_detail = None;
                        this.nexus_detail_error = None;
                        cx.notify();
                    })),
            );

        let body: AnyElement = if self.nexus_detail_loading {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .child(Spinner::new().color(self.palette.accent))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.colors.muted_foreground)
                        .child("Cargando archivos y metadatos..."),
                )
                .into_any_element()
        } else if let Some(detail) = self.nexus_selected_detail.clone() {
            let mod_id = detail.summary.mod_id;
            let domain = detail.summary.game_domain.clone();
            let web_url = detail.web_url.clone();
            let installing_id = self.nexus_installing_file_id;
            let cover_key = nexus_thumb_key(&domain, mod_id);
            let ready_cover = detail
                .summary
                .picture_url
                .as_ref()
                .and_then(|u| self.nexus_gallery_paths.get(u))
                .and_then(|p| {
                    self.image_cache
                        .get(p, 1)
                        .or_else(|| self.image_cache.get(p, 0))
                })
                .or_else(|| {
                    self.nexus_thumb_paths
                        .get(&cover_key)
                        .and_then(|p| self.image_cache.get(p, 0))
                });
            let cover_elem: AnyElement = if let Some(ImageEntry::Ready(img_ref)) = ready_cover {
                div()
                    .w_full()
                    .h(px(176.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .rounded(px(6.0))
                    .bg(self.palette.bg_secondary)
                    .child(
                        img(img_ref.clone())
                            .w_full()
                            .h_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .h(px(120.0))
                    .rounded(px(6.0))
                    .bg(self.palette.bg_secondary)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(IconName::Image)
                            .size_5()
                            .text_color(theme.colors.muted_foreground),
                    )
                    .into_any_element()
            };

            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p_3p5()
                .flex()
                .flex_col()
                .gap_3p5()
                .child(cover_elem)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .child(detail.summary.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(theme.colors.muted_foreground)
                                .child(format!(
                                    "por {} · {} · #{}",
                                    detail.summary.author,
                                    format_nexus_version(&detail.summary.version),
                                    mod_id
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .pt_1()
                                .child(
                                    Button::new("nx-detail-open-full")
                                        .xsmall()
                                        .primary()
                                        .icon(IconName::Eye)
                                        .label("Ver ficha completa")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.nexus_full_view = true;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("nx-detail-open-web")
                                        .xsmall()
                                        .outline()
                                        .icon(IconName::ExternalLink)
                                        .label("Ver en Nexus")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if let Err(e) =
                                                mcp_core::engine::platform::open_url(&web_url)
                                            {
                                                this.notify_user(
                                                    "error",
                                                    e.to_string(),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .pt_1()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(theme.colors.muted_foreground)
                                .child(format!(
                                    "★ {} · ↓ {}",
                                    format_compact_count(detail.summary.endorsements),
                                    format_compact_count(detail.summary.downloads)
                                ))
                                .when(detail.gallery_urls.len() > 1, |d| {
                                    d.child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(theme.colors.secondary)
                                            .child(format!("{} imágenes", detail.gallery_urls.len())),
                                    )
                                })
                                .when(
                                    detail.virus_status.as_deref().is_some_and(|s| {
                                        let u = s.to_ascii_uppercase();
                                        u.contains("VERIFIED") || u.contains("CLEAN") || u.contains("SAFE")
                                    }),
                                    |d| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(self.palette.emerald.opacity(0.2))
                                                .text_color(self.palette.emerald)
                                                .font_semibold()
                                                .child("✓ Seguro"),
                                        )
                                    },
                                ),
                        ),
                )
                .when(!detail.description_plain.is_empty(), |d| {
                    let excerpt: String = detail.description_plain.chars().take(420).collect();
                    d.child(
                        div()
                            .p_2p5()
                            .rounded(px(6.0))
                            .bg(theme.colors.background)
                            .border_1()
                            .border_color(theme.colors.border)
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child(excerpt),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(format!("ARCHIVOS DISPONIBLES ({})", detail.files.len())),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_wrap()
                                        .child(
                                            Button::new("nx-group-mode-btn")
                                                .xsmall()
                                                .outline()
                                                .label(nexus_group_mode_label(group_by_mod_id))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.set_nexus_group_by_mod_id(
                                                        !this.nexus_group_by_mod_id,
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .when(!group_by_mod_id, |d| {
                                            d.child(
                                                Button::new("nx-name-mode-btn")
                                                    .xsmall()
                                                    .outline()
                                                    .label(nexus_name_mode_label(name_mode))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.nexus_install_name_mode =
                                                            next_nexus_name_mode(
                                                                this.nexus_install_name_mode,
                                                            );
                                                        cx.notify();
                                                    })),
                                            )
                                        }),
                                ),
                        )
                        .when(account.is_none(), |d| {
                            d.child(
                                div()
                                    .p_2p5()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(self.palette.accent.opacity(0.45))
                                    .bg(self.palette.accent.opacity(0.1))
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .child("Conecta tu cuenta de Nexus para instalar en 1 clic."),
                                    )
                                    .child(
                                        Button::new("nx-insp-connect")
                                            .xsmall()
                                            .primary()
                                            .label("Conectar")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.settings_subtab = SettingsTab::Nexus;
                                                this.select_tab(NavTab::Settings, window, cx);
                                            })),
                                    ),
                            )
                        })
                        .when(account.is_some() && !is_premium && !nxm_registered, |d| {
                            d.child(
                                div()
                                    .p_2p5()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(theme.colors.border)
                                    .bg(self.palette.bg_card)
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Registra nxm:// para capturar descargas desde Nexus."),
                                    )
                                    .child(
                                        Button::new("nx-insp-reg-nxm")
                                            .xsmall()
                                            .outline()
                                            .label("Registrar nxm://")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.register_nxm_handler(window, cx);
                                            })),
                                    ),
                            )
                        })
                        .children(detail.files.iter().map(|f| {
                            let file_id = f.file_id;
                            let is_busy = installing_id == Some(file_id);
                            let has_cached_archive =
                                self.core.find_cached_nexus_download(mod_id, f).is_some();
                            let installed_match =
                                find_installed_nexus_file(&installed_mods_for_detail, file_id);
                            let is_this_file_installed = installed_match.is_some();
                            let installed_ver = installed_match.and_then(|(m, comp)| {
                                comp.and_then(|c| c.nexus_version.as_deref())
                                    .or(m.nexus_version.as_deref())
                            });
                            let has_newer = installed_match
                                .is_some_and(|_| is_version_newer(installed_ver, &f.version));
                            let detail_for_install = detail.clone();
                            let file_for_install = f.clone();
                            let detail_for_redl = detail.clone();
                            let file_for_redl = f.clone();
                            let nmm_url = format!(
                                "https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1"
                            );
                            let cm_nmm_url = nmm_url.clone();
                            let cm_file_title = f.name.clone();
                            let cm_mod_title = detail.summary.name.clone();
                            let cm_archive_name = f.file_name.clone();
                            let cm_file_entity = insp_entity.clone();
                            let tip_text = if f.description.trim().is_empty() {
                                f.name.clone()
                            } else {
                                format!("{}\n{}", f.name, f.description)
                            };

                            div()
                                .id(SharedString::from(format!("nx-file-{file_id}")))
                                .p_2p5()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(self.palette.bg_card)
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .context_menu(move |mut menu, _, _| {
                                    if has_cached_archive {
                                        let e0 = cm_file_entity.clone();
                                        let d0 = detail_for_redl.clone();
                                        let f0 = file_for_redl.clone();
                                        let u0 = cm_nmm_url.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Volver a descargar desde Nexus")
                                                .icon(Icon::new(IconName::Download))
                                                .on_click(move |_, window, cx| {
                                                    e0.update(cx, |this, cx| {
                                                        if is_premium {
                                                            this.nexus_install_file_with_cache(
                                                                d0.clone(),
                                                                f0.clone(),
                                                                false,
                                                                window,
                                                                cx,
                                                            );
                                                        } else {
                                                            this.nexus_open_free_download(
                                                                d0.summary.name.clone(),
                                                                f0.name.clone(),
                                                                u0.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        }
                                                    });
                                                }),
                                        );
                                    }
                                    let e1 = cm_file_entity.clone();
                                    let ft = cm_file_title.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Copiar nombre del archivo")
                                            .icon(Icon::new(IconName::Copy))
                                            .on_click(move |_, window, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(ft.clone()));
                                                e1.update(cx, |app, cx| {
                                                    app.notify_user("success", format!("Copiado: {ft}"), window, cx);
                                                });
                                            }),
                                    );
                                    let e2 = cm_file_entity.clone();
                                    let mt = cm_mod_title.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Copiar nombre del mod")
                                            .icon(Icon::new(IconName::Copy))
                                            .on_click(move |_, window, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(mt.clone()));
                                                e2.update(cx, |app, cx| {
                                                    app.notify_user("success", format!("Copiado: {mt}"), window, cx);
                                                });
                                            }),
                                    );
                                    let e3 = cm_file_entity.clone();
                                    let both = format!("{cm_mod_title} - {cm_file_title}");
                                    menu = menu.item(
                                        PopupMenuItem::new("Copiar Mod + Archivo")
                                            .icon(Icon::new(IconName::Copy))
                                            .on_click(move |_, window, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(both.clone()));
                                                e3.update(cx, |app, cx| {
                                                    app.notify_user("success", format!("Copiado: {both}"), window, cx);
                                                });
                                            }),
                                    );
                                    let e4 = cm_file_entity.clone();
                                    let arch = cm_archive_name.clone();
                                    menu.item(
                                        PopupMenuItem::new("Copiar nombre del comprimido")
                                            .icon(Icon::new(IconName::Copy))
                                            .on_click(move |_, window, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(arch.clone()));
                                                e4.update(cx, |app, cx| {
                                                    app.notify_user("success", format!("Copiado: {arch}"), window, cx);
                                                });
                                            }),
                                    )
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_start()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "nx-file-name-{file_id}"
                                                )))
                                                .flex_1()
                                                .min_w_0()
                                                .text_sm()
                                                .font_medium()
                                                .line_clamp(2)
                                                .tooltip(move |window, cx| {
                                                    Tooltip::new(tip_text.clone()).build(window, cx)
                                                })
                                                .child(f.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .flex_shrink_0()
                                                .when(has_cached_archive, |d| {
                                                    d.child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(self.palette.accent.opacity(0.2))
                                                            .text_color(self.palette.accent)
                                                            .text_xs()
                                                            .font_semibold()
                                                            .child("En caché"),
                                                    )
                                                })
                                                .when(is_this_file_installed, |d| {
                                                    d.child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(if has_newer {
                                                                self.palette.warning
                                                            } else {
                                                                self.palette.emerald
                                                            })
                                                            .text_color(rgb(0x0f1015))
                                                            .text_xs()
                                                            .font_semibold()
                                                            .child(if has_newer {
                                                                "Actualizable"
                                                            } else {
                                                                "Instalado"
                                                            }),
                                                    )
                                                })
                                                .child(
                                                    div()
                                                        .px_1p5()
                                                        .py(px(1.0))
                                                        .rounded(px(4.0))
                                                        .bg(theme.colors.secondary)
                                                        .text_xs()
                                                        .font_family(mono_font.clone())
                                                        .child(f.category.clone()),
                                                ),
                                        ),
                                )
                                .when(!f.description.trim().is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .truncate()
                                            .child(f.description.clone()),
                                    )
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(mono_font.clone())
                                                .text_color(theme.colors.muted_foreground)
                                                .child(format!(
                                                    "{} · {}",
                                                    format_nexus_version(&f.version),
                                                    format_nexus_size(f.size_bytes)
                                                )),
                                        )
                                        .child(if has_cached_archive || is_premium {
                                            Button::new(SharedString::from(format!(
                                                "nx-inst-{file_id}"
                                            )))
                                            .xsmall()
                                            .primary()
                                            .disabled(installing_id.is_some())
                                            .icon(IconName::Download)
                                            .label(if is_busy {
                                                if has_cached_archive {
                                                    "Instalando..."
                                                } else {
                                                    "Descargando..."
                                                }
                                            } else if has_cached_archive {
                                                if has_newer {
                                                    "Actualizar local"
                                                } else if is_this_file_installed {
                                                    "Reinstalar local"
                                                } else {
                                                    "Instalar local"
                                                }
                                            } else if has_newer {
                                                "Actualizar"
                                            } else if is_this_file_installed {
                                                "Reinstalar"
                                            } else {
                                                "Instalar"
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.nexus_install_file(
                                                    detail_for_install.clone(),
                                                    file_for_install.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }))
                                        } else {
                                            Button::new(SharedString::from(format!(
                                                "nx-dl-{file_id}"
                                            )))
                                            .xsmall()
                                            .secondary()
                                            .icon(IconName::Download)
                                            .label(if has_newer {
                                                "Actualizar (nxm://)"
                                            } else {
                                                "Descargar (nxm://)"
                                            })
                                            .on_click(cx.listener({
                                                let mod_n = detail.summary.name.clone();
                                                let file_n = f.name.clone();
                                                let url_n = nmm_url.clone();
                                                move |this, _, window, cx| {
                                                    this.nexus_open_free_download(
                                                        mod_n.clone(),
                                                        file_n.clone(),
                                                        url_n.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }))
                                        }),
                                )
                        })),
                )
                .into_any_element()
        } else if let Some(ref err_msg) = self.nexus_detail_error {
            let retry_mod_id = self.nexus_selected_mod_id;
            let retry_domain = self
                .active_game()
                .and_then(|g| g.nexus_domain.clone())
                .or_else(|| {
                    self.active_game_id
                        .as_deref()
                        .and_then(mcp_core::engine::vortex::nexus_game_slug)
                        .map(ToString::to_string)
                });
            div()
                .flex_1()
                .p_5()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Icon::new(IconName::TriangleAlert).size_6().text_color(self.palette.danger))
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .child("No se pudieron cargar los detalles"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.colors.muted_foreground)
                        .text_center()
                        .child(err_msg.clone()),
                )
                .when_some(retry_domain.zip(retry_mod_id), |d, (dom, mid)| {
                    d.child(
                        Button::new("nx-detail-retry")
                            .small()
                            .primary()
                            .icon(IconName::RefreshCw)
                            .label("Reintentar")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.nexus_load_mod_detail(dom.clone(), mid, window, cx);
                            })),
                    )
                })
                .into_any_element()
        } else {
            div().flex_1().into_any_element()
        };

        div()
            .w(px(inspector_w))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.colors.sidebar)
            .border_l_1()
            .border_color(theme.colors.border)
            .child(header)
            .child(body)
            .into_any_element()
    }

    #[inline(never)]
    fn render_nexus_full_detail(
        &mut self,
        game: &GameProfile,
        fallback_domain: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let account = self.nexus_account.clone();
        let is_premium = account.as_ref().is_some_and(|a| a.is_premium);
        let nxm_registered = is_nxm_protocol_registered();
        let installing_id = self.nexus_installing_file_id;
        let selected_mod_id = self.nexus_selected_mod_id;

        if self.nexus_detail_loading {
            return div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(theme.colors.border)
                        .bg(self.palette.bg_secondary)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            Button::new("nx-full-back")
                                .small()
                                .outline()
                                .icon(IconName::ArrowLeft)
                                .label("Volver a la lista")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.nexus_full_view = false;
                                    this.ensure_visible_nexus_thumbnails_loaded(cx);
                                    cx.notify();
                                })),
                        )
                        .child(div().text_sm().font_semibold().child("Cargando ficha del mod...")),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(Spinner::new().color(self.palette.accent))
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.colors.muted_foreground)
                                .child("Cargando galería, requisitos, descripción y archivos..."),
                        ),
                )
                .into_any_element();
        }

        let Some(detail) = self.nexus_selected_detail.clone() else {
            let err_msg = self
                .nexus_detail_error
                .clone()
                .unwrap_or_else(|| "No se pudo cargar la ficha del mod.".to_string());
            let retry_dom = fallback_domain.map(ToString::to_string);
            return div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(theme.colors.border)
                        .bg(self.palette.bg_secondary)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            Button::new("nx-full-back")
                                .small()
                                .outline()
                                .icon(IconName::ArrowLeft)
                                .label("Volver a la lista")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.nexus_full_view = false;
                                    this.ensure_visible_nexus_thumbnails_loaded(cx);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .p_8()
                        .child(
                            Icon::new(IconName::TriangleAlert)
                                .size_8()
                                .text_color(self.palette.danger),
                        )
                        .child(div().text_base().font_semibold().child(err_msg))
                        .when_some(retry_dom.zip(selected_mod_id), |d, (dom, mid)| {
                            d.child(
                                Button::new("nx-full-retry")
                                    .small()
                                    .primary()
                                    .icon(IconName::RefreshCw)
                                    .label("Reintentar")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.nexus_load_mod_detail(dom.clone(), mid, window, cx);
                                    })),
                            )
                        }),
                )
                .into_any_element();
        };

        let mod_id = detail.summary.mod_id;
        let domain = detail.summary.game_domain.clone();
        let web_url = detail.web_url.clone();
        let name_mode = self.nexus_install_name_mode;
        let group_by_mod_id = self.nexus_group_by_mod_id;
        let installed_mods: Vec<mcp_core::engine::catalog::ModItem> = self
            .all_mods()
            .into_iter()
            .filter(|m| m.nexus_mod_id == Some(mod_id))
            .collect();
        let status_badge: Option<(&'static str, Hsla, Hsla)> = if installed_mods.is_empty() {
            None
        } else if installed_mods
            .iter()
            .any(|local| is_version_newer(local.nexus_version.as_deref(), &detail.summary.version))
        {
            Some(("Actualización", self.palette.warning, rgb(0x0f1015).into()))
        } else {
            Some(("Actualizado", self.palette.emerald, rgb(0x0f1015).into()))
        };

        let gallery: Vec<String> = if detail.gallery_urls.is_empty() {
            detail
                .summary
                .picture_url
                .clone()
                .or_else(|| detail.summary.thumbnail_url.clone())
                .into_iter()
                .collect()
        } else {
            detail.gallery_urls.clone()
        };
        let active_idx = if gallery.is_empty() {
            0
        } else {
            self.nexus_gallery_index.min(gallery.len().saturating_sub(1))
        };
        let active_url = gallery.get(active_idx).cloned();
        let thumb_key = nexus_thumb_key(&domain, mod_id);
        let ready_stage = active_url
            .as_ref()
            .and_then(|u| self.nexus_gallery_paths.get(u))
            .and_then(|p| {
                self.image_cache
                    .get(p, 1)
                    .or_else(|| self.image_cache.get(p, 0))
            })
            .or_else(|| {
                (active_idx == 0)
                    .then(|| self.nexus_thumb_paths.get(&thumb_key))
                    .flatten()
                    .and_then(|p| self.image_cache.get(p, 0))
            });

        let stage_elem: AnyElement = if let Some(ImageEntry::Ready(img_ref)) = ready_stage {
            img(img_ref.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else if active_url.is_some() {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().color(self.palette.accent))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.colors.muted_foreground)
                        .child("Cargando imagen..."),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Image)
                        .size_8()
                        .text_color(theme.colors.muted_foreground),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.colors.muted_foreground)
                        .child("Sin imagen de vista previa"),
                )
                .into_any_element()
        };

        let primary_file = detail.files.first().cloned();
        let updated_str = detail
            .updated_at
            .as_deref()
            .or(detail.summary.updated_at.as_deref())
            .map(format_nexus_iso_date)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "—".to_string());
        let created_str = detail
            .created_at
            .as_deref()
            .map(format_nexus_iso_date)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "—".to_string());
        let uploader_str = detail
            .uploader_name
            .clone()
            .unwrap_or_else(|| detail.summary.author.clone());
        let virus_raw = detail.virus_status.as_deref().unwrap_or("Sin datos");
        let virus_clean = {
            let u = virus_raw.to_ascii_uppercase();
            u.contains("VERIFIED") || u.contains("CLEAN") || u.contains("SAFE")
        };
        let virus_label = if virus_clean {
            "✓ Seguro para usar".to_string()
        } else {
            virus_raw.to_string()
        };
        let cat_label = detail
            .summary
            .category_name
            .clone()
            .unwrap_or_else(|| "Mod".to_string());
        let detail_tab = self.nexus_detail_tab;
        let paragraphs: Vec<String> = detail
            .description_plain
            .split("\n\n")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();

        let stat_card = |label: &str, val: String| {
            div()
                .px_3()
                .py_2()
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.colors.border)
                .bg(self.palette.bg_card)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.colors.muted_foreground)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .font_family(mono_font.clone())
                        .child(val),
                )
        };

        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                // Header / Breadcrumb
                div()
                    .px_4()
                    .py_2p5()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_secondary)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .min_w_0()
                            .child(
                                Button::new("nx-full-back")
                                    .small()
                                    .outline()
                                    .icon(IconName::ArrowLeft)
                                    .label("Volver a la lista")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.nexus_full_view = false;
                                        this.ensure_visible_nexus_thumbnails_loaded(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .truncate()
                                    .child(format!(
                                        "{} / {} / {}",
                                        game.name, cat_label, detail.summary.name
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(status_badge, |d, (lbl, bg, fg)| {
                                d.child(
                                    div()
                                        .px_2()
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(bg)
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(fg)
                                        .child(lbl),
                                )
                            })
                            .child({
                                let web_url_header = web_url.clone();
                                Button::new("nx-full-open-web")
                                    .small()
                                    .outline()
                                    .icon(IconName::ExternalLink)
                                    .label("Ver en Nexus")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Err(e) =
                                            mcp_core::engine::platform::open_url(&web_url_header)
                                        {
                                            this.notify_user(
                                                "error",
                                                e.to_string(),
                                                window,
                                                cx,
                                            );
                                        }
                                    }))
                            }),
                    ),
            )
            .child(
                // Main scrollable body
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        // Hero title + stats + primary install action
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap_4()
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(260.0))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_bold()
                                            .child(detail.summary.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono_font.clone())
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format!(
                                                "por {} · {} · {} · Nexus #{}",
                                                detail.summary.author,
                                                cat_label,
                                                format_nexus_version(&detail.summary.version),
                                                mod_id
                                            )),
                                    )
                                    .when(!detail.summary.summary.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .pt_1()
                                                .text_sm()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(detail.summary.summary.clone()),
                                        )
                                    }),
                            )
                            .when_some(primary_file, |d, pf| {
                                let pf_id = pf.file_id;
                                let is_busy = installing_id == Some(pf_id);
                                let d_clone = detail.clone();
                                let pf_clone = pf.clone();
                                let nmm_url = format!(
                                    "https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={pf_id}&nmm=1"
                                );
                                d.child(if is_premium {
                                    Button::new("nx-full-quick-inst")
                                        .small()
                                        .primary()
                                        .disabled(installing_id.is_some())
                                        .icon(IconName::Download)
                                        .label(if is_busy {
                                            format!("Descargando {}...", pf.name)
                                        } else {
                                            format!("Instalar ({})", pf.name)
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.nexus_install_file(
                                                d_clone.clone(),
                                                pf_clone.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                } else {
                                    Button::new("nx-full-quick-dl")
                                        .small()
                                        .primary()
                                        .icon(IconName::Download)
                                        .label(format!("Descargar ({})", pf.name))
                                        .on_click(cx.listener({
                                            let mod_n = detail.summary.name.clone();
                                            let file_n = pf.name.clone();
                                            let url_n = nmm_url.clone();
                                            move |this, _, window, cx| {
                                                this.nexus_open_free_download(
                                                    mod_n.clone(),
                                                    file_n.clone(),
                                                    url_n.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }))
                                })
                            }),
                    )
                    .child(
                        // Stat tiles
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .flex_wrap()
                            .child(stat_card(
                                "Endorsements",
                                format_compact_count(detail.summary.endorsements),
                            ))
                            .when(detail.unique_downloads > 0, |d| {
                                d.child(stat_card(
                                    "Descargas únicas",
                                    format_compact_count(detail.unique_downloads),
                                ))
                            })
                            .child(stat_card(
                                "Descargas totales",
                                format_compact_count(detail.summary.downloads),
                            ))
                            .child(stat_card(
                                "Versión",
                                format_nexus_version(&detail.summary.version),
                            ))
                            .child(stat_card("Archivos", detail.files.len().to_string())),
                    )
                    .child(self.render_full_detail_gallery_and_meta(
                        &detail,
                        &gallery,
                        active_idx,
                        stage_elem,
                        &updated_str,
                        &created_str,
                        &uploader_str,
                        virus_clean,
                        &virus_label,
                        cx,
                    ))
                    .child({
                        // Sub-tabs + direct web tab shortcuts (Posts / Bugs)
                        let web_posts = format!("{web_url}?tab=posts");
                        let web_bugs = format!("{web_url}?tab=bugs");
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .flex_wrap()
                            .border_b_1()
                            .border_color(theme.colors.border)
                            .pb_2p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .flex_wrap()
                                    .child({
                                        let b = Button::new("nx-full-tab-desc")
                                            .small()
                                            .label("Descripción")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_detail_tab = NexusDetailTab::Description;
                                                cx.notify();
                                            }));
                                        if detail_tab == NexusDetailTab::Description {
                                            b.primary()
                                        } else {
                                            b.outline()
                                        }
                                    })
                                    .child({
                                        let b = Button::new("nx-full-tab-files")
                                            .small()
                                            .label(format!("Archivos ({})", detail.files.len()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_detail_tab = NexusDetailTab::Files;
                                                cx.notify();
                                            }));
                                        if detail_tab == NexusDetailTab::Files {
                                            b.primary()
                                        } else {
                                            b.outline()
                                        }
                                    })
                                    .child({
                                        let b = Button::new("nx-full-tab-images")
                                            .small()
                                            .label(format!("Imágenes ({})", gallery.len()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_detail_tab = NexusDetailTab::Images;
                                                cx.notify();
                                            }));
                                        if detail_tab == NexusDetailTab::Images {
                                            b.primary()
                                        } else {
                                            b.outline()
                                        }
                                    })
                                    .child({
                                        let b = Button::new("nx-full-tab-logs")
                                            .small()
                                            .label(format!("Logs ({})", detail.changelogs.len()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_detail_tab = NexusDetailTab::Logs;
                                                cx.notify();
                                            }));
                                        if detail_tab == NexusDetailTab::Logs {
                                            b.primary()
                                        } else {
                                            b.outline()
                                        }
                                    })
                                    .child({
                                        let b = Button::new("nx-full-tab-stats")
                                            .small()
                                            .label("Stats")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_detail_tab = NexusDetailTab::Stats;
                                                cx.notify();
                                            }));
                                        if detail_tab == NexusDetailTab::Stats {
                                            b.primary()
                                        } else {
                                            b.outline()
                                        }
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("nx-full-open-posts")
                                            .xsmall()
                                            .ghost()
                                            .icon(IconName::ExternalLink)
                                            .label("Posts")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Err(e) =
                                                    mcp_core::engine::platform::open_url(&web_posts)
                                                {
                                                    this.notify_user("error", e.to_string(), window, cx);
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("nx-full-open-bugs")
                                            .xsmall()
                                            .ghost()
                                            .icon(IconName::ExternalLink)
                                            .label("Bugs")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Err(e) =
                                                    mcp_core::engine::platform::open_url(&web_bugs)
                                                {
                                                    this.notify_user("error", e.to_string(), window, cx);
                                                }
                                            })),
                                    ),
                            )
                    })
                    .child(match detail_tab {
                        NexusDetailTab::Description => {
                            self.render_full_detail_desc_tab(&detail, &domain, &paragraphs, cx)
                        }
                        NexusDetailTab::Files => self.render_full_detail_files_tab(
                            &detail,
                            &domain,
                            &installed_mods,
                            account.is_some(),
                            is_premium,
                            nxm_registered,
                            installing_id,
                            name_mode,
                            group_by_mod_id,
                            cx,
                        ),
                        NexusDetailTab::Images => self.render_full_detail_images_tab(
                            &web_url,
                            &gallery,
                            active_idx,
                            cx,
                        ),
                        NexusDetailTab::Logs => {
                            self.render_full_detail_logs_tab(&detail, &web_url, cx)
                        }
                        NexusDetailTab::Stats => {
                            self.render_full_detail_stats_tab(&detail, &web_url, cx)
                        }
                    }),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_full_detail_desc_tab(
        &self,
        detail: &NexusModDetail,
        domain: &str,
        paragraphs: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let domain = domain.to_string();
        div()
            .flex()
            .flex_col()
            .gap_3p5()
            .when(!detail.tags.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .children(detail.tags.iter().map(|t| {
                                            div()
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded(px(999.0))
                                                .bg(theme.colors.secondary)
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(t.clone())
                                        })),
                                )
                            })
                            .when(!detail.required_by.is_empty(), |d| {
                                d.child(
                                    div()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(self.palette.accent.opacity(0.45))
                                        .bg(self.palette.accent.opacity(0.08))
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(self.palette.accent)
                                                .child(format!(
                                                    "MODS QUE USAN ESTE MOD ({})",
                                                    detail.required_by.len()
                                                )),
                                        )
                                        .children(detail.required_by.iter().enumerate().map(|(r_idx, req)| {
                                            let dom_open = domain.clone();
                                            let ext_url = req.url.clone();
                                            let req_mid = req.mod_id;
                                            div()
                                                .p_2()
                                                .rounded(px(6.0))
                                                .border_1()
                                                .border_color(theme.colors.border)
                                                .bg(self.palette.bg_card)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_medium()
                                                        .child(req.mod_name.clone()),
                                                )
                                                .when_some(req_mid.filter(|_| !req.external), |b, id| {
                                                    b.child(
                                                        Button::new(SharedString::from(format!(
                                                            "nx-reqby-mod-{r_idx}"
                                                        )))
                                                        .xsmall()
                                                        .outline()
                                                        .label("Ver mod")
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.nexus_load_mod_detail(
                                                                dom_open.clone(),
                                                                id,
                                                                window,
                                                                cx,
                                                            );
                                                        })),
                                                    )
                                                })
                                                .when_some(
                                                    ext_url.filter(|_| req.external || req_mid.is_none()),
                                                    |b, u| {
                                                        b.child(
                                                            Button::new(SharedString::from(format!(
                                                                "nx-reqby-url-{r_idx}"
                                                            )))
                                                            .xsmall()
                                                            .outline()
                                                            .icon(IconName::ExternalLink)
                                                            .label("Abrir")
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                let _ = mcp_core::engine::platform::open_url(&u);
                                                                let _ = (this, window, cx);
                                                            })),
                                                        )
                                                    },
                                                )
                                        })),
                                )
                            })
                            .when(!detail.requirements.is_empty() || !self.active_game_id.as_deref().map(|gid| {
                                let files: Vec<String> = detail.files.iter().map(|f| f.file_name.clone()).collect();
                                self.core.find_missing_dependencies_sync(gid, &detail.summary.name, Some(detail.summary.mod_id), &files, &detail.requirements)
                            }).unwrap_or_default().is_empty(), |d| {
                                let file_names: Vec<String> = detail.files.iter().map(|f| f.file_name.clone()).collect();
                                let missing_deps = self
                                    .active_game_id
                                    .as_deref()
                                    .map(|gid| {
                                        self.core.find_missing_dependencies_sync(
                                            gid,
                                            &detail.summary.name,
                                            Some(detail.summary.mod_id),
                                            &file_names,
                                            &detail.requirements,
                                        )
                                    })
                                    .unwrap_or_default();
                                let extra_recipe_deps: Vec<_> = missing_deps
                                    .iter()
                                    .filter(|md| {
                                        !detail.requirements.iter().any(|r| {
                                            (r.mod_id.is_some() && r.mod_id == md.nexus_mod_id)
                                                || r.mod_name.eq_ignore_ascii_case(&md.name)
                                        })
                                    })
                                    .cloned()
                                    .collect();
                                let total_req_count = detail.requirements.len() + extra_recipe_deps.len();
                                let missing_urls: Vec<String> = missing_deps
                                    .iter()
                                    .filter_map(|m| m.url.clone())
                                    .collect();
                                let has_missing = !missing_deps.is_empty();
                                d.child(
                                    div()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(self.palette.warning.opacity(0.45))
                                        .bg(self.palette.warning.opacity(0.08))
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .text_color(self.palette.warning)
                                                        .child(format!(
                                                            "REQUISITOS ({total_req_count}){}",
                                                            if has_missing {
                                                                format!(" · {} faltantes", missing_deps.len())
                                                            } else {
                                                                " · Todo instalado".to_string()
                                                            }
                                                        )),
                                                )
                                                .when(!missing_urls.is_empty(), |hdr| {
                                                    hdr.child(
                                                        Button::new("nx-req-download-all")
                                                            .xsmall()
                                                            .primary()
                                                            .icon(IconName::ExternalLink)
                                                            .label("Descargar faltantes")
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                for u in missing_urls.iter().take(3) {
                                                                    let _ = mcp_core::engine::platform::open_url(u);
                                                                }
                                                                this.notify_user(
                                                                    "info",
                                                                    "Se abrieron las páginas de descarga de los requisitos faltantes.",
                                                                    window,
                                                                    cx,
                                                                );
                                                            })),
                                                    )
                                                }),
                                        )
                                        .children(detail.requirements.iter().enumerate().map(|(r_idx, req)| {
                                            let dom_open = domain.clone();
                                            let ext_url = req.url.clone();
                                            let req_mid = req.mod_id;
                                            let is_missing = missing_deps.iter().any(|md| {
                                                (req.mod_id.is_some() && md.nexus_mod_id == req.mod_id)
                                                    || md.name.eq_ignore_ascii_case(&req.mod_name)
                                            });
                                            div()
                                                .p_2()
                                                .rounded(px(6.0))
                                                .border_1()
                                                .border_color(theme.colors.border)
                                                .bg(self.palette.bg_card)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_0p5()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_medium()
                                                                .child(req.mod_name.clone()),
                                                        )
                                                        .when(!req.notes.is_empty(), |n| {
                                                            n.child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(theme.colors.muted_foreground)
                                                                    .child(req.notes.clone()),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .flex_shrink_0()
                                                        .child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(if is_missing {
                                                                    self.palette.warning.opacity(0.2)
                                                                } else {
                                                                    self.palette.emerald.opacity(0.2)
                                                                })
                                                                .text_xs()
                                                                .text_color(if is_missing {
                                                                    self.palette.warning
                                                                } else {
                                                                    self.palette.emerald
                                                                })
                                                                .child(if is_missing { "Falta" } else { "Instalado" }),
                                                        )
                                                        .child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(theme.colors.secondary)
                                                                .text_xs()
                                                                .child(if req.external {
                                                                    "Externo"
                                                                } else {
                                                                    "Nexus"
                                                                }),
                                                        )
                                                        .when_some(req_mid.filter(|_| !req.external), |b, id| {
                                                            b.child(
                                                                Button::new(SharedString::from(format!(
                                                                    "nx-req-mod-{r_idx}"
                                                                )))
                                                                .xsmall()
                                                                .outline()
                                                                .label("Ver mod")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.nexus_load_mod_detail(
                                                                        dom_open.clone(),
                                                                        id,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })),
                                                            )
                                                        })
                                                        .when_some(
                                                            ext_url.filter(|_| req.external || req_mid.is_none()),
                                                            |b, u| {
                                                                b.child(
                                                                    Button::new(SharedString::from(format!(
                                                                        "nx-req-url-{r_idx}"
                                                                    )))
                                                                    .xsmall()
                                                                    .outline()
                                                                    .icon(IconName::ExternalLink)
                                                                    .label("Abrir")
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        if let Err(e) =
                                                                            mcp_core::engine::platform::open_url(&u)
                                                                        {
                                                                            this.notify_user(
                                                                                "error",
                                                                                e.to_string(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        }
                                                                    })),
                                                                )
                                                            },
                                                        ),
                                                )
                                        }))
                                        .children(extra_recipe_deps.into_iter().enumerate().map(|(e_idx, dep)| {
                                            let dep_url = dep.url.clone();
                                            let dep_dom = dep.nexus_domain.clone();
                                            let dep_id = dep.nexus_mod_id;
                                            div()
                                                .p_2()
                                                .rounded(px(6.0))
                                                .border_1()
                                                .border_color(theme.colors.border)
                                                .bg(self.palette.bg_card)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_0p5()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_medium()
                                                                .child(dep.name.clone()),
                                                        )
                                                        .when(!dep.note.is_empty(), |n| {
                                                            n.child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(theme.colors.muted_foreground)
                                                                    .child(dep.note.clone()),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .flex_shrink_0()
                                                        .child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(self.palette.warning.opacity(0.2))
                                                                .text_xs()
                                                                .text_color(self.palette.warning)
                                                                .child("Receta · Falta"),
                                                        )
                                                        .when_some(dep_dom.zip(dep_id), |b, (dom, id)| {
                                                            b.child(
                                                                Button::new(SharedString::from(format!(
                                                                    "nx-rec-mod-{e_idx}"
                                                                )))
                                                                .xsmall()
                                                                .outline()
                                                                .label("Ver mod")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.nexus_load_mod_detail(dom.clone(), id, window, cx);
                                                                })),
                                                            )
                                                        })
                                                        .when_some(dep_url, |b, u| {
                                                            b.child(
                                                                Button::new(SharedString::from(format!(
                                                                    "nx-rec-url-{e_idx}"
                                                                )))
                                                                .xsmall()
                                                                .outline()
                                                                .icon(IconName::ExternalLink)
                                                                .label("Abrir")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    if let Err(e) = mcp_core::engine::platform::open_url(&u) {
                                                                        this.notify_user("error", e.to_string(), window, cx);
                                                                    }
                                                                })),
                                                            )
                                                        }),
                                                )
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .p_3p5()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(theme.colors.border)
                                    .bg(self.palette.bg_card)
                                    .flex()
                                    .flex_col()
                                    .gap_2p5()
                                    .when(paragraphs.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_sm()
                                                .text_color(theme.colors.muted_foreground)
                                                .child("Este mod no incluye descripción adicional."),
                                        )
                                    })
                                    .children(paragraphs.iter().map(|para| {
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.foreground)
                                            .child(para.clone())
                                    })),
                            )
                            .into_any_element()
    }


    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn render_full_detail_files_tab(
        &self,
        detail: &NexusModDetail,
        domain: &str,
        installed_mods: &[mcp_core::engine::catalog::ModItem],
        has_account: bool,
        is_premium: bool,
        nxm_registered: bool,
        installing_id: Option<u64>,
        name_mode: NexusInstallNameMode,
        group_by_mod_id: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let mod_id = detail.summary.mod_id;
        let domain = domain.to_string();
        let full_entity = cx.entity().clone();
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .when(has_account && !is_premium && !nxm_registered, |d| {
                                d.child(
                                    div()
                                        .p_2p5()
                                        .rounded(px(6.0))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .bg(self.palette.bg_card)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child("Registra el protocolo nxm:// para instalar archivos con Nexus Free en 1 clic."),
                                        )
                                        .child(
                                            Button::new("nx-full-reg-nxm")
                                                .xsmall()
                                                .outline()
                                                .label("Registrar nxm://")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.register_nxm_handler(window, cx);
                                                })),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(if group_by_mod_id {
                                                "Los archivos descargados de este mod se agrupan como partes dentro de un solo paquete."
                                            } else {
                                                "Cada archivo se instala como una tarjeta separada en tu biblioteca."
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .child(
                                                Button::new("nx-full-group-mode-btn")
                                                    .xsmall()
                                                    .outline()
                                                    .label(nexus_group_mode_label(group_by_mod_id))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.set_nexus_group_by_mod_id(
                                                            !this.nexus_group_by_mod_id,
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .when(!group_by_mod_id, |d| {
                                                d.child(
                                                    Button::new("nx-full-name-mode-btn")
                                                        .xsmall()
                                                        .outline()
                                                        .label(nexus_name_mode_label(name_mode))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.nexus_install_name_mode =
                                                                next_nexus_name_mode(
                                                                    this.nexus_install_name_mode,
                                                                );
                                                            cx.notify();
                                                        })),
                                                )
                                            }),
                                    ),
                            )
                            .children(detail.files.iter().map(|f| {
                                let file_id = f.file_id;
                                let is_busy = installing_id == Some(file_id);
                                let has_cached_archive =
                                    self.core.find_cached_nexus_download(mod_id, f).is_some();
                                let installed_match =
                                    find_installed_nexus_file(installed_mods, file_id);
                                let is_this_file_installed = installed_match.is_some();
                                let installed_ver = installed_match.and_then(|(m, comp)| {
                                    comp.and_then(|c| c.nexus_version.as_deref())
                                        .or(m.nexus_version.as_deref())
                                });
                                let has_newer = installed_match
                                    .is_some_and(|_| is_version_newer(installed_ver, &f.version));
                                let detail_for_install = detail.clone();
                                let file_for_install = f.clone();
                                let detail_for_redl = detail.clone();
                                let file_for_redl = f.clone();
                                let nmm_url = format!(
                                    "https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1"
                                );
                                let cm_nmm_url = nmm_url.clone();
                                let cm_file_title = f.name.clone();
                                let cm_mod_title = detail.summary.name.clone();
                                let cm_archive_name = f.file_name.clone();
                                let cm_file_entity = full_entity.clone();
                                let date_str = f
                                    .uploaded_at
                                    .map(format_unix_date)
                                    .filter(|s| !s.is_empty());
                                let dl_str = if f.unique_downloads > 0 || f.total_downloads > 0 {
                                    Some(format!(
                                        "{} únicas · {} totales",
                                        format_compact_count(f.unique_downloads),
                                        format_compact_count(f.total_downloads)
                                    ))
                                } else {
                                    None
                                };
                                let mut meta_parts = vec![
                                    format_nexus_version(&f.version),
                                    format_nexus_size(f.size_bytes),
                                ];
                                if let Some(ds) = date_str {
                                    meta_parts.push(ds);
                                }
                                if let Some(dls) = dl_str {
                                    meta_parts.push(dls);
                                }

                                div()
                                    .id(SharedString::from(format!("nx-full-file-{file_id}")))
                                    .p_3()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(theme.colors.border)
                                    .bg(self.palette.bg_card)
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .context_menu(move |mut menu, _, _| {
                                        if has_cached_archive {
                                            let e0 = cm_file_entity.clone();
                                            let d0 = detail_for_redl.clone();
                                            let f0 = file_for_redl.clone();
                                            let u0 = cm_nmm_url.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Volver a descargar desde Nexus")
                                                    .icon(Icon::new(IconName::Download))
                                                    .on_click(move |_, window, cx| {
                                                        e0.update(cx, |this, cx| {
                                                            if is_premium {
                                                                this.nexus_install_file_with_cache(
                                                                    d0.clone(),
                                                                    f0.clone(),
                                                                    false,
                                                                    window,
                                                                    cx,
                                                                );
                                                            } else {
                                                                this.nexus_open_free_download(
                                                                    d0.summary.name.clone(),
                                                                    f0.name.clone(),
                                                                    u0.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            }
                                                        });
                                                    }),
                                            );
                                        }
                                        let e1 = cm_file_entity.clone();
                                        let ft = cm_file_title.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Copiar nombre del archivo")
                                                .icon(Icon::new(IconName::Copy))
                                                .on_click(move |_, window, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(ft.clone()));
                                                    e1.update(cx, |app, cx| {
                                                        app.notify_user("success", format!("Copiado: {ft}"), window, cx);
                                                    });
                                                }),
                                        );
                                        let e2 = cm_file_entity.clone();
                                        let mt = cm_mod_title.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Copiar nombre del mod")
                                                .icon(Icon::new(IconName::Copy))
                                                .on_click(move |_, window, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(mt.clone()));
                                                    e2.update(cx, |app, cx| {
                                                        app.notify_user("success", format!("Copiado: {mt}"), window, cx);
                                                    });
                                                }),
                                        );
                                        let e3 = cm_file_entity.clone();
                                        let both = format!("{cm_mod_title} - {cm_file_title}");
                                        menu = menu.item(
                                            PopupMenuItem::new("Copiar Mod + Archivo")
                                                .icon(Icon::new(IconName::Copy))
                                                .on_click(move |_, window, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(both.clone()));
                                                    e3.update(cx, |app, cx| {
                                                        app.notify_user("success", format!("Copiado: {both}"), window, cx);
                                                    });
                                                }),
                                        );
                                        let e4 = cm_file_entity.clone();
                                        let arch = cm_archive_name.clone();
                                        menu.item(
                                            PopupMenuItem::new("Copiar nombre del comprimido")
                                                .icon(Icon::new(IconName::Copy))
                                                .on_click(move |_, window, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(arch.clone()));
                                                    e4.update(cx, |app, cx| {
                                                        app.notify_user("success", format!("Copiado: {arch}"), window, cx);
                                                    });
                                                }),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_3()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .flex_wrap()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .child(f.name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(theme.colors.secondary)
                                                            .text_xs()
                                                            .font_family(mono_font.clone())
                                                            .child(f.category.clone()),
                                                    )
                                                    .when_some(f.virus_status.clone(), |d, vs| {
                                                        let clean = {
                                                            let u = vs.to_ascii_uppercase();
                                                            u.contains("VERIFIED")
                                                                || u.contains("CLEAN")
                                                                || u.contains("SAFE")
                                                        };
                                                        d.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(if clean {
                                                                    self.palette.emerald.opacity(0.2)
                                                                } else {
                                                                    theme.colors.secondary
                                                                })
                                                                .text_xs()
                                                                .text_color(if clean {
                                                                    self.palette.emerald
                                                                } else {
                                                                    theme.colors.muted_foreground
                                                                })
                                                                .child(if clean {
                                                                    "✓ Seguro".to_string()
                                                                } else {
                                                                    vs
                                                                }),
                                                        )
                                                    })
                                                    .when(has_cached_archive, |d| {
                                                        d.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(self.palette.accent.opacity(0.2))
                                                                .text_color(self.palette.accent)
                                                                .text_xs()
                                                                .font_semibold()
                                                                .child("En caché"),
                                                        )
                                                    })
                                                    .when(is_this_file_installed, |d| {
                                                        d.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(if has_newer {
                                                                    self.palette.warning
                                                                } else {
                                                                    self.palette.emerald
                                                                })
                                                                .text_color(rgb(0x0f1015))
                                                                .text_xs()
                                                                .font_semibold()
                                                                .child(if has_newer {
                                                                    "Actualizable"
                                                                } else {
                                                                    "Instalado"
                                                                }),
                                                        )
                                                    }),
                                            )
                                            .child(if has_cached_archive || is_premium {
                                                Button::new(SharedString::from(format!(
                                                    "nx-full-inst-{file_id}"
                                                )))
                                                .small()
                                                .primary()
                                                .disabled(installing_id.is_some())
                                                .icon(IconName::Download)
                                                .label(if is_busy {
                                                    if has_cached_archive {
                                                        "Instalando..."
                                                    } else {
                                                        "Descargando..."
                                                    }
                                                } else if has_cached_archive {
                                                    if has_newer {
                                                        "Actualizar local"
                                                    } else if is_this_file_installed {
                                                        "Reinstalar local"
                                                    } else {
                                                        "Instalar local"
                                                    }
                                                } else if has_newer {
                                                    "Actualizar"
                                                } else if is_this_file_installed {
                                                    "Reinstalar"
                                                } else {
                                                    "Instalar"
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.nexus_install_file(
                                                        detail_for_install.clone(),
                                                        file_for_install.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                            } else {
                                                Button::new(SharedString::from(format!(
                                                    "nx-full-dl-{file_id}"
                                                )))
                                                .small()
                                                .secondary()
                                                .icon(IconName::Download)
                                                .label(if has_newer {
                                                    "Actualizar (nxm://)"
                                                } else {
                                                    "Descargar (nxm://)"
                                                })
                                                .on_click(cx.listener({
                                                    let mod_n = detail.summary.name.clone();
                                                    let file_n = f.name.clone();
                                                    let url_n = nmm_url.clone();
                                                    move |this, _, window, cx| {
                                                        this.nexus_open_free_download(
                                                            mod_n.clone(),
                                                            file_n.clone(),
                                                            url_n.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                }))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono_font.clone())
                                            .text_color(theme.colors.muted_foreground)
                                            .child(meta_parts.join(" · ")),
                                    )
                                    .when(!f.description.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.colors.foreground)
                                                .child(f.description.clone()),
                                        )
                                    })
                                    .when_some(f.changelog.clone(), |d, chg| {
                                        d.child(
                                            div()
                                                .p_2()
                                                .rounded(px(4.0))
                                                .bg(theme.colors.background)
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(format!("Cambios: {chg}")),
                                        )
                                    })
                            }))
                            .into_any_element()
    }


    #[inline(never)]
    fn render_full_detail_images_tab(
        &self,
        web_url: &str,
        gallery: &[String],
        active_idx: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let web_imgs = format!("{web_url}?tab=images");
        let gallery_note = if gallery.len() <= 1 {
            "Nexus no expone la galería del mod en su API: solo se muestra la portada (y las capturas incrustadas en la descripción, si las hay). Abre la galería completa en la web.".to_string()
        } else {
            format!(
                "Mostrando {} imagen(es): portada y capturas incluidas en la descripción. Nexus no expone la galería completa del mod por API.",
                gallery.len()
            )
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
                                .child(
                                    div()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .bg(self.palette.bg_card)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(gallery_note),
                                        )
                                        .child(
                                            Button::new("nx-full-open-images-web")
                                                .xsmall()
                                                .outline()
                                                .icon(IconName::ExternalLink)
                                                .label("Ver todas en Nexus")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Err(e) =
                                                        mcp_core::engine::platform::open_url(&web_imgs)
                                                    {
                                                        this.notify_user("error", e.to_string(), window, cx);
                                                    }
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_3()
                                        .children(gallery.iter().enumerate().map(|(idx, u)| {
                                            let thumb_p = self.nexus_gallery_paths.get(u);
                                            let img_el: AnyElement = if let Some(p) = thumb_p {
                                                match self
                                                    .image_cache
                                                    .get(p, 1)
                                                    .or_else(|| self.image_cache.get(p, 0))
                                                {
                                                    Some(ImageEntry::Ready(img_ref)) => {
                                                        img(img_ref.clone())
                                                            .w_full()
                                                            .h_full()
                                                            .object_fit(ObjectFit::Cover)
                                                            .into_any_element()
                                                    }
                                                    _ => div()
                                                        .size_full()
                                                        .bg(self.palette.bg_secondary)
                                                        .into_any_element(),
                                                }
                                            } else {
                                                div()
                                                    .size_full()
                                                    .bg(self.palette.bg_secondary)
                                                    .into_any_element()
                                            };
                                            div()
                                                .id(SharedString::from(format!("nx-full-img-card-{idx}")))
                                                .w(px(260.0))
                                                .h(px(160.0))
                                                .rounded(px(6.0))
                                                .overflow_hidden()
                                                .border_1()
                                                .border_color(if idx == active_idx {
                                                    self.palette.accent
                                                } else {
                                                    theme.colors.border
                                                })
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.nexus_gallery_index = idx;
                                                    cx.notify();
                                                }))
                                                .child(img_el)
                                        })),
                                )
                                .into_any_element()
    }


    #[inline(never)]
    fn render_full_detail_logs_tab(
        &self,
        detail: &NexusModDetail,
        web_url: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let web_logs = format!("{web_url}?tab=logs");
        div()
            .flex()
            .flex_col()
            .gap_2p5()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(format!(
                                                    "HISTORIAL DE CAMBIOS ({})",
                                                    detail.changelogs.len()
                                                )),
                                        )
                                        .child(
                                            Button::new("nx-full-open-logs-web")
                                                .xsmall()
                                                .outline()
                                                .icon(IconName::ExternalLink)
                                                .label("Ver logs en Nexus")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Err(e) =
                                                        mcp_core::engine::platform::open_url(&web_logs)
                                                    {
                                                        this.notify_user("error", e.to_string(), window, cx);
                                                    }
                                                })),
                                        ),
                                )
                                .when(detail.changelogs.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .p_4()
                                            .rounded(px(8.0))
                                            .border_1()
                                            .border_color(theme.colors.border)
                                            .bg(self.palette.bg_card)
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("El autor no publicó notas de cambios en la API de Nexus para este mod."),
                                    )
                                })
                                .children(detail.changelogs.iter().map(|(ver, lines)| {
                                    div()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .bg(self.palette.bg_card)
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .font_family(mono_font.clone())
                                                .child(format_nexus_version(ver)),
                                        )
                                        .children(lines.iter().map(|line| {
                                            div()
                                                .text_xs()
                                                .text_color(theme.colors.foreground)
                                                .child(format!("• {line}"))
                                        }))
                                }))
                                .into_any_element()
    }


    #[inline(never)]
    fn render_full_detail_stats_tab(
        &self,
        detail: &NexusModDetail,
        web_url: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let web_stats = format!("{web_url}?tab=stats");
        let max_file_dl = detail
            .files
            .iter()
            .map(|f| f.total_downloads)
            .max()
            .unwrap_or(1)
            .max(1);
        div()
            .flex()
            .flex_col()
            .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(theme.colors.muted_foreground)
                                                .child("ESTADÍSTICAS DEL MOD Y POR ARCHIVO"),
                                        )
                                        .child(
                                            Button::new("nx-full-open-stats-web")
                                                .xsmall()
                                                .outline()
                                                .icon(IconName::ExternalLink)
                                                .label("Ver gráficas en Nexus")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Err(e) =
                                                        mcp_core::engine::platform::open_url(&web_stats)
                                                    {
                                                        this.notify_user("error", e.to_string(), window, cx);
                                                    }
                                                })),
                                        ),
                                )
                                .children(detail.files.iter().map(|f| {
                                    let ratio = (f.total_downloads as f32 / max_file_dl as f32)
                                        .clamp(0.03, 1.0);
                                    div()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .bg(self.palette.bg_card)
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(div().text_sm().font_medium().child(f.name.clone()))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_family(mono_font.clone())
                                                        .text_color(theme.colors.muted_foreground)
                                                        .child(format!(
                                                            "{} únicas · {} totales",
                                                            format_compact_count(f.unique_downloads),
                                                            format_compact_count(f.total_downloads)
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(px(6.0))
                                                .rounded(px(999.0))
                                                .bg(theme.colors.secondary)
                                                .overflow_hidden()
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(relative(ratio))
                                                        .bg(self.palette.accent),
                                                ),
                                        )
                                }))
                                .into_any_element()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn render_full_detail_gallery_and_meta(
        &self,
        detail: &NexusModDetail,
        gallery: &[String],
        active_idx: usize,
        stage_elem: AnyElement,
        updated_str: &str,
        created_str: &str,
        uploader_str: &str,
        virus_clean: bool,
        virus_label: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(!gallery.is_empty(), |d| {
                let total_imgs = gallery.len();
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(360.0))
                                .flex_shrink_0()
                                .overflow_hidden()
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(self.palette.bg_secondary)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(stage_elem)
                                .when(total_imgs > 1, |stage| {
                                    stage
                                        .child(
                                            div()
                                                .absolute()
                                                .bottom_2()
                                                .right_2()
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded(px(4.0))
                                                .bg(rgba(0x000000aa))
                                                .text_xs()
                                                .font_family(mono_font.clone())
                                                .text_color(rgb(0xffffff))
                                                .child(format!("{} / {}", active_idx + 1, total_imgs)),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .left_2()
                                                .child(
                                                    Button::new("nx-full-gal-prev")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(IconName::ChevronLeft)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if this.nexus_gallery_index == 0 {
                                                                this.nexus_gallery_index =
                                                                    total_imgs.saturating_sub(1);
                                                            } else {
                                                                this.nexus_gallery_index -= 1;
                                                            }
                                                            cx.notify();
                                                        })),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .right_2()
                                                .child(
                                                    Button::new("nx-full-gal-next")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(IconName::ChevronRight)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.nexus_gallery_index =
                                                                (this.nexus_gallery_index + 1)
                                                                    % total_imgs;
                                                            cx.notify();
                                                        })),
                                                ),
                                        )
                                }),
                        )
                        .when(total_imgs > 1, |gal_wrap| {
                            gal_wrap.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_2()
                                    .children(gallery.iter().enumerate().map(|(idx, u)| {
                                        let is_cur = idx == active_idx;
                                        let thumb_p = self.nexus_gallery_paths.get(u);
                                        let thumb_el: AnyElement = if let Some(p) = thumb_p {
                                            match self
                                                .image_cache
                                                .get(p, 1)
                                                .or_else(|| self.image_cache.get(p, 0))
                                            {
                                                Some(ImageEntry::Ready(img_ref)) => img(img_ref.clone())
                                                    .w_full()
                                                    .h_full()
                                                    .object_fit(ObjectFit::Cover)
                                                    .into_any_element(),
                                                _ => div()
                                                    .size_full()
                                                    .bg(self.palette.bg_secondary)
                                                    .into_any_element(),
                                            }
                                        } else {
                                            div()
                                                .size_full()
                                                .bg(self.palette.bg_secondary)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    Icon::new(IconName::Image)
                                                        .size_4()
                                                        .text_color(theme.colors.muted_foreground),
                                                )
                                                .into_any_element()
                                        };
                                        div()
                                            .id(SharedString::from(format!("nx-full-gal-{idx}")))
                                            .w(px(96.0))
                                            .h(px(58.0))
                                            .flex_shrink_0()
                                            .overflow_hidden()
                                            .rounded(px(5.0))
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(if is_cur {
                                                self.palette.accent
                                            } else {
                                                theme.colors.border
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.nexus_gallery_index = idx;
                                                cx.notify();
                                            }))
                                            .child(thumb_el)
                                    })),
                            )
                        }),
                )
            })
            .child(
                div()
                    .p_3()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Última actualización"),
                            )
                            .child(div().text_sm().font_medium().child(updated_str.to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Subida original"),
                            )
                            .child(div().text_sm().font_medium().child(created_str.to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Creado por"),
                            )
                            .child(div().text_sm().font_medium().child(detail.summary.author.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Subido por"),
                            )
                            .child(div().text_sm().font_medium().child(uploader_str.to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Escaneo de virus"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(if virus_clean {
                                        self.palette.emerald
                                    } else {
                                        theme.colors.foreground
                                    })
                                    .child(virus_label.to_string()),
                            ),
                    ),
            )
            .into_any_element()
    }
}
