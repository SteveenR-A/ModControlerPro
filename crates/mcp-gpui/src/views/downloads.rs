use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::nexus::{NexusModDetail, NexusModFile};
use mcp_core::engine::vortex::NxmLink;

use crate::views::app::{ModControlerApp, NavTab};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Installing,
    Completed,
    Failed,
}

#[derive(Debug, Clone)]
pub enum DownloadRetrySource {
    NexusFile {
        game_id: String,
        detail: NexusModDetail,
        file: NexusModFile,
    },
    NxmLink {
        game_id: String,
        link: NxmLink,
    },
}

#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub id: u64,
    pub mod_name: String,
    pub file_name: String,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub stage_label: String,
    pub status: DownloadStatus,
    pub error: Option<String>,
    pub retry_source: Option<DownloadRetrySource>,
}

fn format_dl_size(bytes: u64) -> String {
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

impl ModControlerApp {
    pub fn active_downloads_count(&self) -> usize {
        self.downloads
            .iter()
            .filter(|d| {
                matches!(
                    d.status,
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Installing
                )
            })
            .count()
    }

    pub fn retry_download_task(
        &mut self,
        task_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self
            .downloads
            .iter()
            .find(|d| d.id == task_id)
            .and_then(|d| d.retry_source.clone())
        else {
            return;
        };
        self.downloads.retain(|d| d.id != task_id);
        match source {
            DownloadRetrySource::NexusFile {
                game_id,
                detail,
                file,
            } => {
                self.active_game_id = Some(game_id);
                self.nexus_install_file(detail, file, window, cx);
            }
            DownloadRetrySource::NxmLink { game_id, link } => {
                self.nexus_install_nxm_direct(game_id, link, window, cx);
            }
        }
    }

    pub fn clear_finished_downloads(&mut self, cx: &mut Context<Self>) {
        self.downloads.retain(|d| {
            !matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed)
        });
        cx.notify();
    }

    pub fn open_downloads_cache_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.core.base_dir.join("cache").join("nexus_downloads");
        let _ = std::fs::create_dir_all(&dir);
        if let Err(e) = mcp_core::engine::platform::open_folder(&dir) {
            self.notify_user("error", e.to_string(), window, cx);
        }
    }

    pub fn render_downloads(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let active_count = self.active_downloads_count();
        let finished_count = self
            .downloads
            .iter()
            .filter(|d| matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed))
            .count();
        let tasks = self.downloads.clone();

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .min_h_0()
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
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_xl().font_semibold().child("Gestor de Descargas"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!(
                                        "{active_count} en curso · {} en historial",
                                        tasks.len()
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("dl-open-folder")
                                    .small()
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .label("Carpeta de descargas")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_downloads_cache_folder(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("dl-clear-finished")
                                    .small()
                                    .outline()
                                    .disabled(finished_count == 0)
                                    .icon(IconName::Trash)
                                    .label("Limpiar completadas")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_finished_downloads(cx);
                                    })),
                            )
                            .child(
                                Button::new("dl-goto-nexus")
                                    .small()
                                    .primary()
                                    .icon(IconName::Compass)
                                    .label("Explorar Nexus")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.select_tab(NavTab::Nexus, window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .when(tasks.is_empty(), |d| {
                        d.child(
                            div()
                                .p_8()
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(self.palette.bg_card)
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::Download)
                                        .size_7()
                                        .text_color(theme.colors.muted_foreground),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .child("No hay descargas recientes"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("Selecciona cualquier mod en Explorar Nexus o abre un enlace nxm:// para ver su progreso aquí."),
                                ),
                        )
                    })
                    .children(tasks.into_iter().rev().map(|task| {
                        let task_id = task.id;
                        let ratio = match task.total_bytes {
                            Some(tot) if tot > 0 => {
                                (task.bytes_downloaded as f32 / tot as f32).clamp(0.0, 1.0)
                            }
                            _ if task.status == DownloadStatus::Completed => 1.0,
                            _ => 0.0,
                        };
                        let pct = (ratio * 100.0).round() as u32;
                        let progress_text = match task.total_bytes {
                            Some(tot) if tot > 0 => format!(
                                "{} / {} ({pct}%)",
                                format_dl_size(task.bytes_downloaded),
                                format_dl_size(tot)
                            ),
                            _ if task.bytes_downloaded > 0 => {
                                format_dl_size(task.bytes_downloaded)
                            }
                            _ => task.stage_label.clone(),
                        };
                        let (status_label, status_color) = match task.status {
                            DownloadStatus::Queued => ("En cola", theme.colors.muted_foreground),
                            DownloadStatus::Downloading => ("Descargando", self.palette.accent),
                            DownloadStatus::Installing => ("Instalando", self.palette.accent),
                            DownloadStatus::Completed => ("Completado", self.palette.emerald),
                            DownloadStatus::Failed => ("Error", self.palette.danger),
                        };
                        let is_running = matches!(
                            task.status,
                            DownloadStatus::Queued
                                | DownloadStatus::Downloading
                                | DownloadStatus::Installing
                        );
                        let can_retry = task.status == DownloadStatus::Failed
                            && task.retry_source.is_some();

                        div()
                            .id(SharedString::from(format!("dl-card-{task_id}")))
                            .p_3p5()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if task.status == DownloadStatus::Failed {
                                self.palette.danger.opacity(0.55)
                            } else if is_running {
                                self.palette.accent.opacity(0.45)
                            } else {
                                theme.colors.border
                            })
                            .bg(self.palette.bg_card)
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .when(is_running, |d| {
                                                d.child(Spinner::new().xsmall().color(self.palette.accent))
                                            })
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .truncate()
                                                            .child(task.mod_name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_family(mono_font.clone())
                                                            .text_color(theme.colors.muted_foreground)
                                                            .truncate()
                                                            .child(task.file_name.clone()),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_family(mono_font.clone())
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child(progress_text),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(1.5))
                                                    .rounded(px(4.0))
                                                    .bg(status_color.opacity(0.16))
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(status_color)
                                                    .child(status_label),
                                            )
                                            .when(can_retry, |d| {
                                                d.child(
                                                    Button::new(SharedString::from(format!(
                                                        "dl-retry-{task_id}"
                                                    )))
                                                    .xsmall()
                                                    .primary()
                                                    .icon(IconName::RefreshCw)
                                                    .label("Reintentar")
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.retry_download_task(task_id, window, cx);
                                                    })),
                                                )
                                            }),
                                    ),
                            )
                            .when(is_running || task.status == DownloadStatus::Completed, |d| {
                                d.child(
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
                                                .bg(if task.status == DownloadStatus::Completed {
                                                    self.palette.emerald
                                                } else {
                                                    self.palette.accent
                                                }),
                                        ),
                                )
                            })
                            .when_some(task.error, |d, err| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(self.palette.danger)
                                        .child(err),
                                )
                            })
                    })),
            )
            .into_any_element()
    }
}
