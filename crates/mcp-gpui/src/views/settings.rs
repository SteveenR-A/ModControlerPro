use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{effective_font_size, THEMES, UI_SCALE_PRESETS};
use crate::views::app::{ModControlerApp, NavTab, SettingsTab};

impl ModControlerApp {
    pub fn refresh_settings_subtab_data(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        let subtab = self.settings_subtab;

        match subtab {
            SettingsTab::Diagnostics => {
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move { core.diagnose_game_sync(&game_id) })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        match res {
                            Ok(report) => app.diagnostic_report = Some(report),
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            SettingsTab::Backups => {
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let catalog = core.list_backups_sync(&game_id, "catalog")?;
                            let profiles = core.list_backups_sync(&game_id, "profiles")?;
                            Ok::<_, mcp_core::error::AppError>((catalog, profiles))
                        })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        match res {
                            Ok((catalog, profiles)) => {
                                app.backups_catalog = catalog;
                                app.backups_profiles = profiles;
                            }
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            SettingsTab::Activity => {
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move { core.get_activity_sync(&game_id) })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        match res {
                            Ok(entries) => app.activity_entries = entries,
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            SettingsTab::General | SettingsTab::Themes => {}
        }
    }

    pub fn pick_game_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.active_game().cloned() else {
            return;
        };
        let default_dir = if game.game_path.is_empty() {
            None
        } else {
            Some(game.game_path.clone())
        };
        let game_id = game.id.clone();
        let core = self.core.clone();

        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_folder_sync(default_dir) })
                .await;
            let Some(new_path) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    let ok = core.save_game_path_sync(&game_id, new_path.clone())?;
                    Ok::<_, mcp_core::error::AppError>((ok, new_path))
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok((_, path)) => {
                        app.notify_user("success", format!("Ruta guardada: {path}"), window, cx);
                        app.reload_games_and_refresh(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn import_windows_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();

        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_folder_sync(None) })
                .await;
            let Some(source_dir) = picked else {
                return;
            };
            let res = cx
                .background_executor()
                .spawn(async move { core.import_windows_library_sync(&game_id, &source_dir) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(report) => {
                        app.notify_user(
                            "success",
                            format!(
                                "Biblioteca importada: {} mods importados ({} omitidos).",
                                report.imported, report.skipped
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

    pub fn open_data_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.open_app_data_dir_sync() })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(path) => app.notify_user("info", format!("Carpeta de datos: {path}"), window, cx),
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn migrate_legacy_python(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.migrate_python_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(report) => {
                        app.notify_user(
                            "success",
                            format!(
                                "Migración completada: {} mods encontrados ({}).",
                                report.total_mods_imported, report.message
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

    pub fn restore_backup_file(
        &mut self,
        target: &'static str,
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
                .spawn(async move { core.restore_backup_sync(&game_id, target, &name) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(()) => {
                        app.notify_user("success", "Copia de seguridad restaurada.", window, cx);
                        app.reload_games_and_refresh(window, cx);
                        app.refresh_settings_subtab_data(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn render_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let subtabs = [
            (SettingsTab::General, "General", IconName::FolderCog),
            (SettingsTab::Themes, "Apariencia", IconName::Palette),
            (SettingsTab::Diagnostics, "Diagnóstico", IconName::Stethoscope),
            (SettingsTab::Backups, "Backups", IconName::ArchiveRestore),
            (SettingsTab::Activity, "Actividad", IconName::Clock),
        ];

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
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .pb_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_xl().font_semibold().child("Configuración & Mantenimiento"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!("Almacenamiento local: {}", self.core.base_dir.display())),
                            ),
                    )
                    .child(
                        div().flex().flex_wrap().items_center().gap_1p5().children(
                            subtabs.into_iter().map(|(tab, label, icon)| {
                                let active = self.settings_subtab == tab;
                                Button::new(SharedString::from(format!("settings-sub-{label}")))
                                    .small()
                                    .when(active, |b| b.primary())
                                    .when(!active, |b| b.outline())
                                    .icon(icon)
                                    .label(label)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.settings_subtab = tab;
                                        this.refresh_settings_subtab_data(window, cx);
                                        cx.notify();
                                    }))
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(match self.settings_subtab {
                        SettingsTab::General => self.render_settings_general(window, cx).into_any_element(),
                        SettingsTab::Themes => self.render_settings_themes(cx).into_any_element(),
                        SettingsTab::Diagnostics => self.render_settings_diagnostics(cx).into_any_element(),
                        SettingsTab::Backups => self.render_settings_backups(cx).into_any_element(),
                        SettingsTab::Activity => self.render_settings_activity(cx).into_any_element(),
                    }),
            )
    }

    fn render_settings_general(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active_game = self.active_game().cloned();
        let folder_btn_label = if cfg!(target_os = "windows") {
            "Abrir Explorador de Windows 11"
        } else {
            "Seleccionar carpeta del juego"
        };

        let proton_prefix = self.active_proton_prefix.clone();
        let app_entity = cx.entity().clone();

        div()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(active_game.clone(), |this, game| {
                let img_info = self.game_images.get(&game.id).cloned().unwrap_or_default();
                let has_cover = img_info.has_custom_cover || img_info.cover_path.is_some();
                let cover_status = if img_info.has_custom_cover {
                    "Portada personalizada guardada en caché local"
                } else if img_info.cover_path.is_some() || img_info.icon_path.is_some() {
                    "Miniatura detectada desde Steam"
                } else {
                    "Monograma automático (sin imagen personalizada)"
                };
                let game_thumb = self.render_game_thumbnail(&game, 64.0, true, 10.0, cx);
                let gid_set = game.id.clone();
                let gid_rem = game.id.clone();
                let supports_vortex = game.supports_vortex_bridge;
                let tools_entity = app_entity.clone();

                this.child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.colors.border)
                        .bg(theme.colors.secondary.opacity(0.35))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .child(format!("Rutas y bibliotecas — {}", game.name)),
                                )
                                .child(
                                    Button::new("btn-settings-advanced-tools")
                                        .small()
                                        .outline()
                                        .icon(IconName::Wrench)
                                        .label("Herramientas")
                                        .dropdown_caret(true)
                                        .tooltip("Opciones avanzadas de biblioteca, Vortex, migración y carpeta de datos")
                                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                            if supports_vortex {
                                                let e = tools_entity.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new("Cambiar carpeta Vortex")
                                                        .icon(Icon::new(IconName::Share2))
                                                        .on_click(move |_, window, cx| {
                                                            e.update(cx, |app, cx| {
                                                                app.pick_vortex_folder(window, cx);
                                                            });
                                                        }),
                                                );
                                            }
                                            let e = tools_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Importar biblioteca externa / Windows")
                                                    .icon(Icon::new(IconName::HardDriveDownload))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.import_windows_library(window, cx);
                                                        });
                                                    }),
                                            );
                                            let e = tools_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Migrar mods previos Python")
                                                    .icon(Icon::new(IconName::Sparkles))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.migrate_legacy_python(window, cx);
                                                        });
                                                    }),
                                            );
                                            menu = menu.separator();
                                            let e = tools_entity.clone();
                                            menu.item(
                                                PopupMenuItem::new("Abrir carpeta de datos")
                                                    .icon(Icon::new(IconName::ExternalLink))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.open_data_folder(window, cx);
                                                        });
                                                    }),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("Carpeta raíz del videojuego:"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .px_3()
                                        .py_2()
                                        .rounded(px(6.0))
                                        .bg(theme.colors.background)
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .child(
                                            div().text_sm().child(if game.game_path.is_empty() {
                                                "No configurada aún".to_string()
                                            } else {
                                                game.game_path.clone()
                                            }),
                                        )
                                        .child(
                                            Button::new("settings-pick-game-folder")
                                                .small()
                                                .primary()
                                                .icon(IconName::FolderOpen)
                                                .label(folder_btn_label)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.pick_game_folder(window, cx);
                                                })),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.colors.border)
                        .bg(theme.colors.secondary.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .min_w_0()
                                .child(game_thumb)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .child("Portada e icono del perfil"),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(cover_status),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("settings-set-game-cover")
                                        .small()
                                        .outline()
                                        .icon(IconName::FileImage)
                                        .label("Cambiar portada...")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pick_and_set_game_cover(
                                                gid_set.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("settings-remove-game-cover")
                                        .small()
                                        .ghost()
                                        .disabled(!has_cover)
                                        .icon(IconName::Trash)
                                        .label("Quitar")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.remove_game_cover(gid_rem.clone(), window, cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(proton_prefix, |this, prefix| {
                let drive_c_open = prefix.drive_c_path.clone();
                let ver_text = prefix
                    .proton_version
                    .as_deref()
                    .map(|v| format!("Proton {v}"))
                    .unwrap_or_else(|| "Steam Play / Proton".to_string());
                let perm_text = if prefix.writable {
                    "escritura OK"
                } else {
                    "solo lectura"
                };
                this.child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(self.palette.accent.opacity(0.35))
                        .bg(self.palette.accent.opacity(0.06))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .child(format!("Prefix Proton ({ver_text} • {perm_text})")),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .truncate()
                                        .child(prefix.drive_c_path.display().to_string()),
                                ),
                        )
                        .child(
                            Button::new("open-proton-drive-c")
                                .small()
                                .outline()
                                .icon(IconName::FolderOpen)
                                .label("Abrir drive_c")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Err(e) =
                                        mcp_core::engine::platform::open_folder(&drive_c_open)
                                    {
                                        this.notify_user("error", e.to_string(), window, cx);
                                    }
                                })),
                        ),
                )
            })
            .when(active_game.is_none(), |this| {
                this.child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.colors.border)
                        .bg(theme.colors.secondary.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(div().text_base().font_semibold().child("Directorio de datos aislado"))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(self.core.base_dir.display().to_string()),
                                ),
                        )
                        .child(
                            Button::new("open-app-data")
                                .small()
                                .outline()
                                .icon(IconName::ExternalLink)
                                .label("Abrir carpeta de datos")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_data_folder(window, cx);
                                })),
                        ),
                )
            })
    }

    fn render_settings_themes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let current_scale = self.ui_scale;
        let current_px = effective_font_size(current_scale);
        let current_scale_label = UI_SCALE_PRESETS
            .iter()
            .find(|(s, _)| (current_scale - *s).abs() < 0.02)
            .map(|(_, label)| *label)
            .unwrap_or("Escala");
        let scale_entity = cx.entity().clone();

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .p_4()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(theme.colors.secondary.opacity(0.35))
                    .flex()
                    .flex_col()
                    .gap_3()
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
                                    .child(div().text_base().font_semibold().child("Escala tipográfica (HiDPI / Linux)"))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format!(
                                                "Tamaño base actual: {:.1}px (se aplica al instante sin reiniciar)",
                                                current_px
                                            )),
                                    ),
                            )
                            .child(
                                Button::new("btn-settings-ui-scale")
                                    .small()
                                    .outline()
                                    .label(current_scale_label)
                                    .dropdown_caret(true)
                                    .tooltip("Elegir escala de interfaz")
                                    .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                        for (scale, label) in UI_SCALE_PRESETS {
                                            let s_val = *scale;
                                            let is_active = (current_scale - s_val).abs() < 0.02;
                                            let e = scale_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new(*label)
                                                    .checked(is_active)
                                                    .on_click(move |_, _, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.change_ui_scale(s_val, cx);
                                                        });
                                                    }),
                                            );
                                        }
                                        menu
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .pt_3()
                            .border_t_1()
                            .border_color(theme.colors.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(div().text_base().font_semibold().child("Reducir movimiento"))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Desactiva animaciones y transiciones en interruptores, indicadores y diálogos."),
                                    ),
                            )
                            .child(
                                Switch::new("reduce-motion-switch")
                                    .checked(self.reduce_motion)
                                    .on_click(cx.listener(|this, next, _, cx| {
                                        this.set_reduce_motion(*next, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .children(THEMES.iter().map(|spec| {
                        let selected = self.theme_id == spec.id;
                        let theme_id = spec.id;
                        let accent_hsla: Hsla = rgb(spec.accent).into();
                        let card_hsla: Hsla = rgb(spec.bg_card).into();
                        let primary_hsla: Hsla = rgb(spec.bg_primary).into();
                        let emerald_hsla: Hsla = rgb(spec.emerald_active).into();
                        let border_hsla: Hsla = rgba(spec.border_rgba).into();
                        let text_main_hsla: Hsla = rgb(spec.text_main).into();
                        let text_muted_hsla: Hsla = rgb(spec.text_muted).into();

                        div()
                            .id(SharedString::from(format!("theme-card-{theme_id}")))
                            .cursor_pointer()
                            .w(px(230.0))
                            .p_3()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if selected {
                                accent_hsla
                            } else {
                                theme.colors.border
                            })
                            .bg(card_hsla)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_theme(theme_id, cx);
                            }))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(text_main_hsla)
                                            .child(spec.name),
                                    )
                                    .when(selected, |this| {
                                        this.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(accent_hsla.opacity(0.2))
                                                .text_sm()
                                                .text_color(accent_hsla)
                                                .child("Activo"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().w(px(18.0)).h(px(18.0)).rounded(px(4.0)).bg(primary_hsla).border_1().border_color(border_hsla))
                                    .child(div().w(px(18.0)).h(px(18.0)).rounded(px(4.0)).bg(accent_hsla))
                                    .child(div().w(px(18.0)).h(px(18.0)).rounded(px(4.0)).bg(emerald_hsla))
                                    .children(spec.dots.iter().map(|c| {
                                        div().w(px(14.0)).h(px(14.0)).rounded(px(999.0)).bg(rgb(*c))
                                    })),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(text_muted_hsla)
                                    .child(spec.desc),
                            )
                    })),
            )
    }

    fn render_settings_diagnostics(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let report = self.diagnostic_report.clone();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().font_semibold().child("Chequeos automáticos del perfil"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("diag-copy")
                                    .small()
                                    .outline()
                                    .disabled(report.is_none())
                                    .icon(IconName::Copy)
                                    .label("Copiar informe JSON")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(ref rep) = this.diagnostic_report {
                                            if let Ok(json) = serde_json::to_string_pretty(rep) {
                                                cx.write_to_clipboard(ClipboardItem::new_string(json));
                                                this.notify_user(
                                                    "success",
                                                    "Informe de diagnóstico copiado al portapapeles.",
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }
                                    })),
                            )
                            .child(
                                Button::new("diag-rerun")
                                    .small()
                                    .primary()
                                    .icon(IconName::Stethoscope)
                                    .label("Volver a analizar")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_settings_subtab_data(window, cx);
                                    })),
                            ),
                    ),
            )
            .when(report.is_none(), |this| {
                this.child(
                    div()
                        .p_4()
                        .text_xs()
                        .text_color(theme.colors.muted_foreground)
                        .child("Ejecuta un análisis para revisar carpetas, ejecutables, huérfanos y permisos."),
                )
            })
            .when_some(report.as_ref().map(|r| r.checks.clone()), |this, checks| {
                this.children(checks.into_iter().enumerate().map(|(idx, chk)| {
                    let ok = chk.status == "ok";
                    let action = chk.action.clone();
                    div()
                        .id(SharedString::from(format!("diag-row-{idx}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_3()
                        .py_2p5()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(if ok {
                            theme.colors.border
                        } else {
                            self.palette.warning.opacity(0.55)
                        })
                        .bg(theme.colors.secondary.opacity(0.35))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            gpui_kit::component::Icon::new(if ok {
                                                IconName::CircleCheck
                                            } else {
                                                IconName::TriangleAlert
                                            })
                                            .size_4()
                                            .text_color(if ok {
                                                self.palette.emerald
                                            } else {
                                                self.palette.warning
                                            }),
                                        )
                                        .child(div().text_base().font_semibold().child(chk.title)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(chk.detail),
                                ),
                        )
                        .when(action != "none", |row| {
                            row.child(
                                Button::new(SharedString::from(format!("diag-fix-{idx}")))
                                    .xsmall()
                                    .outline()
                                    .label(match action.as_str() {
                                        "repair" => "Reparar huérfanos",
                                        "adopt" => "Adoptar externos",
                                        "path" | "settings" => "Configurar",
                                        _ => "Abrir",
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        match action.as_str() {
                                            "repair" => this.repair_all_orphans(window, cx),
                                            "adopt" => this.open_untracked_adoption(window, cx),
                                            "path" | "settings" => this.settings_subtab = SettingsTab::General,
                                            _ => this.current_tab = NavTab::Library,
                                        }
                                        cx.notify();
                                    })),
                            )
                        })
                }))
            })
    }

    fn render_settings_backups(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let catalog_backups = self.backups_catalog.clone();
        let profile_backups = self.backups_profiles.clone();

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_base().font_semibold().child("Historial automático (hasta 10 copias por archivo)"))
                    .child(
                        Button::new("backups-refresh")
                            .small()
                            .outline()
                            .icon(IconName::RefreshCw)
                            .label("Refrescar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_settings_subtab_data(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.colors.muted_foreground)
                            .child(format!("CATÁLOGO DE MODS ({})", catalog_backups.len())),
                    )
                    .when(catalog_backups.is_empty(), |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(theme.colors.muted_foreground)
                                .child("Aún no hay copias previas de catalog.json."),
                        )
                    })
                    .children(catalog_backups.into_iter().enumerate().map(|(i, b)| {
                        let b_name = b.name.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_2()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.colors.border)
                            .bg(theme.colors.secondary.opacity(0.3))
                            .child(div().text_sm().child(format!("{} ({} bytes)", b.name, b.size_bytes)))
                            .child(
                                Button::new(SharedString::from(format!("restore-cat-{i}")))
                                    .xsmall()
                                    .outline()
                                    .label("Restaurar")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.restore_backup_file("catalog", b_name.clone(), window, cx);
                                    })),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.colors.muted_foreground)
                            .child(format!("PERFILES DE JUEGOS ({})", profile_backups.len())),
                    )
                    .when(profile_backups.is_empty(), |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(theme.colors.muted_foreground)
                                .child("Aún no hay copias previas de profiles.json."),
                        )
                    })
                    .children(profile_backups.into_iter().enumerate().map(|(i, b)| {
                        let b_name = b.name.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_2()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.colors.border)
                            .bg(theme.colors.secondary.opacity(0.3))
                            .child(div().text_sm().child(format!("{} ({} bytes)", b.name, b.size_bytes)))
                            .child(
                                Button::new(SharedString::from(format!("restore-prof-{i}")))
                                    .xsmall()
                                    .outline()
                                    .label("Restaurar")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.restore_backup_file("profiles", b_name.clone(), window, cx);
                                    })),
                            )
                    })),
            )
    }

    fn render_settings_activity(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entries = self.activity_entries.clone();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_base().font_semibold().child("Registro reciente de acciones"))
                    .child(
                        Button::new("activity-refresh")
                            .small()
                            .outline()
                            .icon(IconName::RefreshCw)
                            .label("Refrescar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_settings_subtab_data(window, cx);
                            })),
                    ),
            )
            .when(entries.is_empty(), |this| {
                this.child(
                    div()
                        .p_4()
                        .text_sm()
                        .text_color(theme.colors.muted_foreground)
                        .child("No hay eventos registrados todavía para este juego."),
                )
            })
            .children(entries.into_iter().map(|e| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(theme.colors.secondary.opacity(0.25))
                    .child(div().text_sm().child(e.message))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.colors.muted_foreground)
                            .child(format!("#{}", e.timestamp)),
                    )
            }))
    }
}
