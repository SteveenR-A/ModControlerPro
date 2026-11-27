use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::nexus::{
    format_nexus_iso_date, format_nexus_version, format_unix_date, is_nxm_protocol_registered,
    is_version_newer, NexusModDetail, NexusModFile, NexusModSummary, NexusSort,
};
use mcp_core::engine::profiles::GameProfile;
use mcp_core::engine::vortex::{nexus_mods_url_for_profile, NxmLink};
use mcp_core::services::NexusInstallNameMode;

use crate::state::images::ImageEntry;
use crate::views::app::{ModControlerApp, NavTab, NexusDetailTab, SettingsTab};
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

impl ModControlerApp {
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

    pub fn nexus_browse_game(
        &mut self,
        reset_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game) = self.active_game().cloned() else {
            return;
        };
        if reset_page {
            self.nexus_offset = 0;
        }
        let search_raw = self.nexus_search_input.read(cx).value().trim().to_string();
        let search = if search_raw.is_empty() {
            None
        } else {
            Some(search_raw)
        };
        let sort = self.nexus_sort;
        let include_adult = self.nexus_include_adult;
        let offset = self.nexus_offset;
        let count = 24;
        let game_id = game.id.clone();

        self.nexus_browse_seq = self.nexus_browse_seq.wrapping_add(1);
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
                        core.nexus_browse_mods(&game_id, search, sort, include_adult, offset, count)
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

    fn prefetch_nexus_thumbnails(
        &mut self,
        items: &[NexusModSummary],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut to_fetch = Vec::new();
        for item in items {
            let key = nexus_thumb_key(&item.game_domain, item.mod_id);
            if self.nexus_thumb_paths.contains_key(&key) {
                continue;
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
                    app.ensure_image_loaded(&path_str, 0, cx);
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
                                        a.ensure_image_loaded(&p, 1, cx);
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

    pub fn nexus_install_file(
        &mut self,
        detail: NexusModDetail,
        file: NexusModFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        let rt = self.runtime.clone();
        let mod_name = detail.summary.name.clone();
        let task_id = self.next_download_id;
        self.next_download_id += 1;
        let file_id = file.file_id;
        let dl_progress = self.download_progress.clone();
        let name_mode = self.nexus_install_name_mode;
        let total_hint = (file.size_bytes > 0).then_some(file.size_bytes);

        self.downloads.insert(
            0,
            DownloadTask {
                id: task_id,
                mod_name: mod_name.clone(),
                file_name: file.file_name.clone(),
                bytes_downloaded: 0,
                total_bytes: total_hint,
                stage_label: "En cola...".to_string(),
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
        self.active_operation = Some(format!("Descargando {}...", mod_name));
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let dl_ref = dl_progress.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move {
                        core.nexus_install_mod_file_with_options(
                            &game_id,
                            &detail,
                            &file,
                            None,
                            None,
                            name_mode,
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
                match res {
                    Ok(item) => {
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.status = DownloadStatus::Completed;
                            task.stage_label = format!("Instalado en [{}]", item.category);
                            if let Some(t) = task.total_bytes {
                                task.bytes_downloaded = t;
                            }
                        }
                        app.notify_user(
                            "success",
                            format!("'{}' instalado en [{}] con portada.", item.name, item.category),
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
        let name_mode = self.nexus_install_name_mode;

        let nxm_file_label = link
            .file_id
            .map(|id| format!("archivo #{id}"))
            .unwrap_or_else(|| "archivo nxm://".to_string());

        self.downloads.insert(
            0,
            DownloadTask {
                id: task_id,
                mod_name: format!("Mod Nexus #{}", link.mod_id),
                file_name: nxm_file_label,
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
                        core.nexus_install_from_nxm_with_options(
                            &game_id,
                            &link,
                            name_mode,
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
                match res {
                    Ok(item) => {
                        if let Some(task) = app.downloads.iter_mut().find(|d| d.id == task_id) {
                            task.mod_name = item.name.clone();
                            task.status = DownloadStatus::Completed;
                            task.stage_label = format!("Instalado en [{}]", item.category);
                            if let Some(t) = task.total_bytes {
                                task.bytes_downloaded = t;
                            }
                        }
                        app.notify_user(
                            "success",
                            format!(
                                "'{}' descargado e instalado en [{}] con portada.",
                                item.name, item.category
                            ),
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
        match mcp_core::engine::platform::open_url(&nmm_url) {
            Ok(()) => {
                self.notify_user(
                    "info",
                    format!(
                        "Nexus Free: haz clic en 'Slow Download' en tu navegador para '{mod_name}' ({file_name}); la descarga iniciará automáticamente aquí."
                    ),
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
        let mono_font = theme.mono_font_family.clone();
        let active_game = self.active_game().cloned();
        let app_entity = cx.entity().clone();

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

        let current_sort = self.nexus_sort;
        let include_adult = self.nexus_include_adult;
        let account = self.nexus_account.clone();
        let account_label = match &account {
            Some(acc) => format!(
                "@{} · {}",
                acc.name,
                if acc.is_premium { "Premium" } else { "Free" }
            ),
            None => "Conectar Nexus".to_string(),
        };
        let web_fallback_url = nexus_mods_url_for_profile(Some(&game), None);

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
                    // Header / Toolbar estilo Zed
                    .child(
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
                                            .dropdown_menu_with_anchor(
                                                Anchor::TopRight,
                                                {
                                                    let sort_entity = app_entity.clone();
                                                    move |mut menu, _, _| {
                                                        for sort_opt in [
                                                            NexusSort::Endorsements,
                                                            NexusSort::Downloads,
                                                            NexusSort::Updated,
                                                            NexusSort::Created,
                                                        ] {
                                                            let e = sort_entity.clone();
                                                        menu = menu.item(
                                                            PopupMenuItem::new(sort_opt.label())
                                                                .checked(current_sort == sort_opt)
                                                                .on_click(move |_, window, cx| {
                                                                    e.update(cx, |app, cx| {
                                                                        app.nexus_sort = sort_opt;
                                                                        app.nexus_browse_game(
                                                                            true, window, cx,
                                                                        );
                                                                    });
                                                                }),
                                                        );
                                                    }
                                                    menu
                                                    }
                                                },
                                            ),
                                    )
                                    .child(
                                        Button::new("nexus-adult-toggle")
                                            .small()
                                            .when(include_adult, |b| b.primary())
                                            .when(!include_adult, |b| b.outline())
                                            .icon(if include_adult {
                                                IconName::Eye
                                            } else {
                                                IconName::EyeOff
                                            })
                                            .label("+18")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.nexus_include_adult = !this.nexus_include_adult;
                                                this.nexus_browse_game(true, window, cx);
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
                                                    mcp_core::engine::platform::open_url(
                                                        &web_fallback_url,
                                                    )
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
                            ),
                    )
                    // Main content
                    .child(if nexus_domain.is_none() {
                        let web_url = nexus_mods_url_for_profile(Some(&game), None);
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
                                    .child(format!(
                                        "'{}' no tiene dominio Nexus configurado",
                                        game.name
                                    )),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Puedes definir 'nexus_domain' en un manifiesto TOML dentro de game_defs/ o buscar en la web."),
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
                            )
                            .into_any_element()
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
                            .into_any_element()
                    } else {
                        let items: Vec<NexusModSummary> = self
                            .nexus_results
                            .iter()
                            .filter(|item| {
                                nexus_domain.as_deref().is_none_or(|dom| {
                                    item.game_domain.trim().is_empty()
                                        || item.game_domain.eq_ignore_ascii_case(dom)
                                })
                            })
                            .cloned()
                            .collect();
                        let selected_id = self.nexus_selected_mod_id;
                        let total = self.nexus_total_count;
                        let offset = self.nexus_offset;
                        let page_num = (offset / 24) + 1;
                        let total_pages = ((total.max(1) - 1) / 24) + 1;
                        let rows: Vec<Vec<NexusModSummary>> =
                            items.chunks(cols).map(|c| c.to_vec()).collect();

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
                                                let thumb_key = nexus_thumb_key(
                                                    &item.game_domain,
                                                    item.mod_id,
                                                );
                                                let thumb_elem: AnyElement = if let Some(path) =
                                                    self.nexus_thumb_paths.get(&thumb_key)
                                                {
                                                    match self.image_cache.get(path, 0) {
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
                                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                                        name_copy.clone(),
                                                                    ));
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
                                                                    let _ = mcp_core::engine::platform::open_url(&url_open);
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
                                                                            .text_color(theme.colors.muted_foreground)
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
                                                                        d.child(format_nexus_version(
                                                                            &item.version,
                                                                        ))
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
                                            .child(format!(
                                                "{total} mods · Página {page_num} / {total_pages}"
                                            )),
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
                                                    .disabled(
                                                        (offset as u64 + 24) >= total
                                                            || self.nexus_loading,
                                                    )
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
                    }),
            )
            .when(inspect_open, |root| {
                root.child(self.render_nexus_inspector(cx))
            })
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
                                    Button::new("nx-name-mode-btn")
                                        .xsmall()
                                        .outline()
                                        .label(nexus_name_mode_label(name_mode))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.nexus_install_name_mode =
                                                next_nexus_name_mode(this.nexus_install_name_mode);
                                            cx.notify();
                                        })),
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
                        .children(detail.files.iter().take(12).map(|f| {
                            let file_id = f.file_id;
                            let is_busy = installing_id == Some(file_id);
                            let installed_file_mod = installed_mods_for_detail
                                .iter()
                                .find(|m| m.nexus_file_id == Some(file_id));
                            let is_this_file_installed = installed_file_mod.is_some();
                            let has_newer = installed_file_mod.is_some_and(|m| {
                                is_version_newer(m.nexus_version.as_deref(), &f.version)
                            });
                            let detail_for_install = detail.clone();
                            let file_for_install = f.clone();
                            let nmm_url = format!(
                                "https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1"
                            );
                            let cm_file_title = f.name.clone();
                            let cm_mod_title = detail.summary.name.clone();
                            let cm_archive_name = f.file_name.clone();
                            let cm_file_entity = insp_entity.clone();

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
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_medium()
                                                .truncate()
                                                .child(f.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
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
                                        .child(if is_premium {
                                            Button::new(SharedString::from(format!(
                                                "nx-inst-{file_id}"
                                            )))
                                            .xsmall()
                                            .primary()
                                            .disabled(installing_id.is_some())
                                            .icon(IconName::Download)
                                            .label(if is_busy {
                                                "Descargando..."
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
                            .when(!detail.requirements.is_empty(), |d| {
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
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(self.palette.warning)
                                                .child(format!(
                                                    "REQUISITOS ({})",
                                                    detail.requirements.len()
                                                )),
                                        )
                                        .children(detail.requirements.iter().enumerate().map(|(r_idx, req)| {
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
                                            .child("Elige cómo nombrar el mod en tu biblioteca al instalar:"),
                                    )
                                    .child(
                                        Button::new("nx-full-name-mode-btn")
                                            .xsmall()
                                            .outline()
                                            .label(nexus_name_mode_label(name_mode))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nexus_install_name_mode =
                                                    next_nexus_name_mode(this.nexus_install_name_mode);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .children(detail.files.iter().map(|f| {
                                let file_id = f.file_id;
                                let is_busy = installing_id == Some(file_id);
                                let installed_file_mod = installed_mods
                                    .iter()
                                    .find(|m| m.nexus_file_id == Some(file_id));
                                let is_this_file_installed = installed_file_mod.is_some();
                                let has_newer = installed_file_mod.is_some_and(|m| {
                                    is_version_newer(m.nexus_version.as_deref(), &f.version)
                                });
                                let detail_for_install = detail.clone();
                                let file_for_install = f.clone();
                                let nmm_url = format!(
                                    "https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1"
                                );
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
                                            .child(if is_premium {
                                                Button::new(SharedString::from(format!(
                                                    "nx-full-inst-{file_id}"
                                                )))
                                                .small()
                                                .primary()
                                                .disabled(installing_id.is_some())
                                                .icon(IconName::Download)
                                                .label(if is_busy {
                                                    "Descargando..."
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
                                                .child(format!(
                                                    "Mostrando {} imagen(es) expuesta(s) por la API de Nexus (portada y descripción). La galería completa del autor está en la web.",
                                                    gallery.len()
                                                )),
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
