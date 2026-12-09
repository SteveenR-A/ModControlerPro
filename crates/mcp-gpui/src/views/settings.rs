use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Editor;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{effective_font_size, THEMES, UI_SCALE_PRESETS};
use crate::views::app::{ModControlerApp, NavTab, SettingsTab};

fn format_unix_timestamp(ts: u64) -> String {
    let days_since_epoch = (ts / 86_400) as i64;
    let secs_of_day = ts % 86_400;
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    // Howard Hinnant civil-from-days algorithm
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02} UTC")
}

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
                let req_game_id = game_id.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move { core.diagnose_game_sync(&game_id) })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                            return;
                        }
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
                let req_game_id = game_id.clone();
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
                        if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                            return;
                        }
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
                let req_game_id = game_id.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move { core.get_activity_sync(&game_id) })
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                            return;
                        }
                        match res {
                            Ok(entries) => app.activity_entries = entries,
                            Err(e) => app.notify_user("error", e.to_string(), window, cx),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            SettingsTab::General => {
                if self.active_game().is_some_and(|g| g.supports_reshade) {
                    self.load_reshade_status(window, cx);
                }
            }
            SettingsTab::Recipes => {
                self.load_active_recipe_into_editor(window, cx);
            }
            SettingsTab::Nexus => {
                self.refresh_nexus_cache_size(cx);
            }
            SettingsTab::Themes => {}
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

    pub fn open_recipes_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.open_recipes_folder_sync() })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok(path) => app.notify_user(
                    "info",
                    format!("Carpeta de recetas (TOML/JSON): {path}"),
                    window,
                    cx,
                ),
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn reload_recipes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.reload_recipes_sync() })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match res {
                Ok((count, diagnostics)) => {
                    if diagnostics.is_empty() {
                        app.notify_user(
                            "success",
                            format!("Recetas recargadas ({count} perfiles activos)."),
                            window,
                            cx,
                        );
                    } else {
                        app.notify_user(
                            "error",
                            format!(
                                "Recetas recargadas con advertencias: {}",
                                diagnostics.join(" | ")
                            ),
                            window,
                            cx,
                        );
                    }
                    app.reload_games_and_refresh(window, cx);
                    if app.settings_subtab == SettingsTab::Recipes {
                        app.load_active_recipe_into_editor(window, cx);
                    }
                }
                Err(e) => app.notify_user("error", e.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub fn sync_remote_recipes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.active_operation = Some("Sincronizando recetas desde GitHub...".into());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { rt.block_on(async move { core.sync_remote_recipes(None).await }) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_operation = None;
                match res {
                    Ok(report) => {
                        let level = if !report.errors.is_empty() {
                            "warning"
                        } else {
                            "success"
                        };
                        let err_suffix = if report.errors.is_empty() {
                            String::new()
                        } else {
                            format!(" · Errores: {}", report.errors.join(", "))
                        };
                        app.push_toast_rich(
                            level,
                            Some("Recetas sincronizadas".into()),
                            format!(
                                "{} recetas descargadas, {} omitidas.{err_suffix}",
                                report.synced, report.skipped
                            ),
                            None,
                            window,
                            cx,
                        );
                        app.reload_games_and_refresh(window, cx);
                        if app.settings_subtab == SettingsTab::Recipes {
                            app.load_active_recipe_into_editor(window, cx);
                        }
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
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
            (SettingsTab::Recipes, "Recetas", IconName::SlidersHorizontal),
            (SettingsTab::Nexus, "Nexus Mods", IconName::KeyRound),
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
                        SettingsTab::Recipes => self.render_settings_recipes(cx).into_any_element(),
                        SettingsTab::Nexus => self.render_settings_nexus(cx).into_any_element(),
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
                        .bg(self.palette.bg_card)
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
                                            menu = menu.item(
                                                PopupMenuItem::new("Editar receta del juego...")
                                                    .icon(Icon::new(IconName::SlidersHorizontal))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.settings_subtab = SettingsTab::Recipes;
                                                            app.refresh_settings_subtab_data(window, cx);
                                                            cx.notify();
                                                        });
                                                    }),
                                            );
                                            let e = tools_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Abrir carpeta de recetas (TOML/JSON)")
                                                    .icon(Icon::new(IconName::FolderCog))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.open_recipes_folder(window, cx);
                                                        });
                                                    }),
                                            );
                                            let e = tools_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Recargar recetas sin reiniciar")
                                                    .icon(Icon::new(IconName::RefreshCw))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.reload_recipes(window, cx);
                                                        });
                                                    }),
                                            );
                                            let e = tools_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new("Sincronizar recetas (GitHub)")
                                                    .icon(Icon::new(IconName::HardDriveDownload))
                                                    .on_click(move |_, window, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.sync_remote_recipes(window, cx);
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
                        )
                        .when_some(
                            game.recipe
                                .as_ref()
                                .and_then(|r| r.check_mod_loader(std::path::Path::new(&game.game_path))),
                            |this_div, loader| {
                                let status_text = if loader.installed {
                                    format!("Loader detectado: {}", loader.name)
                                } else if loader.required {
                                    format!("Falta loader requerido: {}", loader.name)
                                } else {
                                    format!("Loader no detectado: {}", loader.name)
                                };
                                let hint_text = loader.launch_hint_linux.clone().unwrap_or_default();
                                this_div.child(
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
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(if loader.installed {
                                                        IconName::CircleCheck
                                                    } else {
                                                        IconName::TriangleAlert
                                                    })
                                                    .small(),
                                                )
                                                .child(div().text_xs().child(status_text)),
                                        )
                                        .when(!hint_text.is_empty() && cfg!(target_os = "linux"), |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child(format!("Steam: {hint_text}")),
                                            )
                                        }),
                                )
                            },
                        ),
                )
                .child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.colors.border)
                        .bg(self.palette.bg_card)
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
                .when(game.supports_reshade, |d| {
                    d.child(self.render_reshade_settings_section(cx))
                })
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
                        .bg(self.palette.bg_card)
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
                    .bg(self.palette.bg_card)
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

    pub fn load_active_recipe_into_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            self.recipe_editor_game_id = None;
            self.recipe_editor_path = None;
            self.recipe_editor_is_json = false;
            self.recipe_editor_source_kind.clear();
            self.recipe_editor_has_embedded = false;
            self.recipe_editor_error = None;
            return;
        };
        let core = self.core.clone();
        let req_game_id = game_id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.get_recipe_source_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                    return;
                }
                match res {
                    Ok(doc) => {
                        app.recipe_editor_game_id = Some(doc.game_id.clone());
                        app.recipe_editor_path = Some(doc.file_path.clone());
                        app.recipe_editor_is_json = doc.is_json;
                        app.recipe_editor_source_kind = doc.source_kind.clone();
                        app.recipe_editor_has_embedded = doc.has_embedded_default;
                        app.recipe_editor_error = None;
                        let content = doc.content;
                        app.recipe_editor.update(cx, |ed, cx| {
                            ed.set_value(content, window, cx);
                        });
                    }
                    Err(e) => {
                        app.recipe_editor_error = Some(e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_recipe_from_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        if self.recipe_editor_saving {
            return;
        }
        let content = self.recipe_editor.read(cx).value().to_string();
        let is_json = self.recipe_editor_is_json;
        let core = self.core.clone();
        let req_game_id = game_id.clone();
        self.recipe_editor_saving = true;
        self.recipe_editor_error = None;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.save_recipe_source_sync(&game_id, &content, is_json) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.recipe_editor_saving = false;
                if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                    cx.notify();
                    return;
                }
                match res {
                    Ok((saved_path, count, diagnostics)) => {
                        app.recipe_editor_path = Some(saved_path);
                        app.recipe_editor_source_kind = "user".to_string();
                        app.recipe_editor_error = None;
                        app.reload_games_and_refresh(window, cx);
                        if diagnostics.is_empty() {
                            app.notify_user(
                                "success",
                                format!("Receta guardada y recargada ({count} perfiles activos)."),
                                window,
                                cx,
                            );
                        } else {
                            app.notify_user(
                                "warning",
                                format!(
                                    "Receta guardada; advertencias en otras recetas: {}",
                                    diagnostics.join(" | ")
                                ),
                                window,
                                cx,
                            );
                        }
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        app.recipe_editor_error = Some(msg.clone());
                        app.notify_user("error", msg, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reset_recipe_from_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        if self.recipe_editor_saving {
            return;
        }
        let core = self.core.clone();
        let req_game_id = game_id.clone();
        self.recipe_editor_saving = true;
        self.recipe_editor_error = None;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.reset_recipe_override_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.recipe_editor_saving = false;
                if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                    cx.notify();
                    return;
                }
                match res {
                    Ok((_count, _diagnostics)) => {
                        app.reload_games_and_refresh(window, cx);
                        app.load_active_recipe_into_editor(window, cx);
                        app.notify_user(
                            "success",
                            "Receta restaurada a la versión predeterminada.",
                            window,
                            cx,
                        );
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        app.recipe_editor_error = Some(msg.clone());
                        app.notify_user("error", msg, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_settings_recipes(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active_game = self.active_game().cloned();
        let source_label = match self.recipe_editor_source_kind.as_str() {
            "user" => "Personalizada",
            "embedded" => "Integrada",
            "generated" => "Plantilla nueva",
            _ => "Sin cargar",
        };
        let format_label = if self.recipe_editor_is_json {
            "JSON"
        } else {
            "TOML"
        };
        let path_text = self
            .recipe_editor_path
            .clone()
            .unwrap_or_else(|| "Selecciona un juego para editar su receta.".to_string());
        let can_reset =
            self.recipe_editor_source_kind == "user" && self.recipe_editor_has_embedded;

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .p_4()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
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
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(div().text_base().font_semibold().child(
                                                match active_game.as_ref() {
                                                    Some(g) => format!("Editor de receta — {}", g.name),
                                                    None => "Editor de receta".to_string(),
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(4.0))
                                                    .bg(self.palette.accent.opacity(0.14))
                                                    .text_xs()
                                                    .text_color(self.palette.accent)
                                                    .child(format!("{source_label} · {format_label}")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format!(
                                                "Al guardar se valida el {format_label} y se recarga en caliente sin reiniciar. Archivo: {path_text}"
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(
                                        Button::new("recipes-save")
                                            .small()
                                            .primary()
                                            .disabled(
                                                active_game.is_none() || self.recipe_editor_saving,
                                            )
                                            .icon(IconName::Save)
                                            .label(if self.recipe_editor_saving {
                                                "Guardando..."
                                            } else {
                                                "Guardar y recargar"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_recipe_from_editor(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("recipes-reload-disk")
                                            .small()
                                            .outline()
                                            .disabled(
                                                active_game.is_none() || self.recipe_editor_saving,
                                            )
                                            .icon(IconName::RefreshCw)
                                            .label("Recargar desde disco")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.load_active_recipe_into_editor(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("recipes-sync-github")
                                            .small()
                                            .outline()
                                            .disabled(self.recipe_editor_saving)
                                            .icon(IconName::HardDriveDownload)
                                            .label("Sincronizar (GitHub)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.sync_remote_recipes(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("recipes-open-folder")
                                            .small()
                                            .outline()
                                            .icon(IconName::FolderOpen)
                                            .label("Abrir carpeta")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_recipes_folder(window, cx);
                                            })),
                                    )
                                    .when(can_reset, |b| {
                                        b.child(
                                            Button::new("recipes-reset-default")
                                                .small()
                                                .ghost()
                                                .disabled(self.recipe_editor_saving)
                                                .icon(IconName::RotateCcw)
                                                .label("Restaurar predeterminada")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.reset_recipe_from_editor(window, cx);
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .when_some(self.recipe_editor_error.clone(), |d, err| {
                        d.child(
                            div()
                                .px_3()
                                .py_2()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(self.palette.danger.opacity(0.6))
                                .bg(self.palette.danger.opacity(0.1))
                                .text_xs()
                                .text_color(self.palette.danger)
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.colors.border)
                            .bg(theme.colors.background)
                            .overflow_hidden()
                            .child(Editor::new(&self.recipe_editor).h(px(460.0))),
                    ),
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
                    .child(div().text_base().font_semibold().child("Chequeos automáticos del perfil"))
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
                        .bg(self.palette.bg_card)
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
                            .bg(self.palette.bg_card)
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
                            .bg(self.palette.bg_card)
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
                    .bg(self.palette.bg_card)
                    .child(div().text_sm().child(e.message))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child(format_unix_timestamp(e.timestamp)),
                    )
            }))
    }

    fn render_settings_nexus(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let account = self.nexus_account.clone();
        let active_game = self.active_game().cloned();

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .p_4()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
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
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::UserCheck)
                                            .size_5()
                                            .text_color(self.palette.accent),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .child("Cuenta oficial de Nexus Mods"),
                                    ),
                            )
                            .when_some(account.clone(), |d, acc| {
                                let tier = if acc.is_premium { "Premium" } else { "Free" };
                                d.child(
                                    div()
                                        .px_2()
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(if acc.is_premium {
                                            self.palette.emerald.opacity(0.18)
                                        } else {
                                            theme.colors.secondary
                                        })
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(if acc.is_premium {
                                            self.palette.emerald
                                        } else {
                                            theme.colors.foreground
                                        })
                                        .child(format!("@{} · {}", acc.name, tier)),
                                )
                            }),
                    )
                    .when_some(account.clone(), |d, acc| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .p_3()
                                .rounded(px(6.0))
                                .bg(theme.colors.background)
                                .border_1()
                                .border_color(theme.colors.border)
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(if acc.is_premium {
                                            "Sesión activa con descarga directa CDN en 1 clic desde ModControlerPro."
                                        } else {
                                            "Sesión activa (cuenta Free): las descargas se inician vía enlace oficial nxm:// y se importan con portada al volver a la app."
                                        }),
                                )
                                .child(
                                    Button::new("nexus-logout-btn")
                                        .small()
                                        .outline()
                                        .icon(IconName::LogOut)
                                        .label("Cerrar sesión")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.nexus_disconnect(window, cx);
                                        })),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(
                                div()
                                    .p_3()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(self.palette.accent.opacity(0.4))
                                    .bg(self.palette.accent.opacity(0.08))
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.colors.foreground)
                                            .child("¿Cuál clave debes copiar? → Personal API Key (al final de la página)"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("1. Pulsa «Abrir API Keys en Nexus» e inicia sesión en nexusmods.com."),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("2. Baja hasta el final de la página hasta la sección «Personal API Key» y pulsa «Request an API Key» (NO copies claves de otras apps como Vortex, MO2 o Wabbajack)."),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("3. Pega esa clave aquí abajo y pulsa «Conectar y validar». Se guarda solo en tu equipo (llavero del sistema o archivo 0600)."),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.foreground)
                                            .child("• Explorar y portadas: sin cuenta  • Cuenta Free: descargas vía nxm://  • Cuenta Premium: 1 clic directo."),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(260.0))
                                            .child(gpui_kit::component::input::Input::new(
                                                &self.nexus_api_key_input,
                                            )),
                                    )
                                    .child(
                                        Button::new("nexus-get-apikey-btn")
                                            .small()
                                            .outline()
                                            .icon(IconName::ExternalLink)
                                            .label("Abrir API Keys en Nexus")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Err(e) = mcp_core::engine::platform::open_url(
                                                    "https://www.nexusmods.com/users/myaccount?tab=api",
                                                ) {
                                                    this.notify_user(
                                                        "error",
                                                        e.to_string(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("nexus-connect-btn")
                                            .small()
                                            .primary()
                                            .icon(IconName::LogIn)
                                            .label("Conectar y validar")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.nexus_connect_api_key(window, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .p_4()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .child("Protocolo nxm:// (Mod Manager Download)"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("Asocia enlaces nxm:// del navegador directamente con ModControlerPro para descargar e instalar mods con portada automática."),
                            ),
                    )
                    .child(
                        Button::new("nexus-register-nxm-btn")
                            .small()
                            .secondary()
                            .icon(IconName::Link)
                            .label("Registrar manejador nxm://")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.register_nxm_handler(window, cx);
                            })),
                    ),
            )
            .child({
                let cache_bytes = self.nexus_cache_bytes;
                let cache_label = if cache_bytes >= 1024 * 1024 {
                    format!("{:.1} MB", cache_bytes as f64 / (1024.0 * 1024.0))
                } else if cache_bytes >= 1024 {
                    format!("{:.0} KB", cache_bytes as f64 / 1024.0)
                } else {
                    format!("{cache_bytes} B")
                };
                let fit_label = match self.cover_fit_mode.as_str() {
                    "cover" => "Centrado",
                    "contain" => "Ajustar completa",
                    _ => "Superior (retratos)",
                };
                let fit_mode_curr = self.cover_fit_mode.clone();
                let fit_entity = cx.entity().clone();
                div()
                    .p_4()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child("Paquetes, portadas y caché de Nexus"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(div().text_sm().font_medium().child("Agrupar archivos del mismo mod en un paquete"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Los archivos MAIN/OPTIONAL de un mismo mod se guardan en una sola tarjeta con partes activables."),
                                    ),
                            )
                            .child(
                                Switch::new("settings-nexus-group")
                                    .checked(self.nexus_group_by_mod_id)
                                    .on_click(cx.listener(|this, next, _, cx| {
                                        this.set_nexus_group_by_mod_id(*next, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt_2p5()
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
                                    .child(div().text_sm().font_medium().child("Guardar galería de la descripción al instalar"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Guarda hasta 5 capturas adicionales incrustadas en la ficha del mod."),
                                    ),
                            )
                            .child(
                                Switch::new("settings-nexus-gallery")
                                    .checked(self.nexus_save_gallery)
                                    .on_click(cx.listener(|this, next, _, cx| {
                                        this.set_nexus_save_gallery(*next, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt_2p5()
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
                                    .child(div().text_sm().font_medium().child("Borrar archivo comprimido tras instalar"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Elimina automáticamente los .zip/.7z de caché después de extraerlos."),
                                    ),
                            )
                            .child(
                                Switch::new("settings-nexus-autoclean")
                                    .checked(self.nexus_auto_clean_downloads)
                                    .on_click(cx.listener(|this, next, _, cx| {
                                        this.set_nexus_auto_clean_downloads(*next, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt_2p5()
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
                                    .child(div().text_sm().font_medium().child("Difuminar portadas +18 en la biblioteca"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Aplica desenfoque en mods marcados como contenido adulto hasta que pulses Mostrar."),
                                    ),
                            )
                            .child(
                                Switch::new("settings-blur-nsfw")
                                    .checked(self.blur_nsfw_covers)
                                    .on_click(cx.listener(|this, next, _, cx| {
                                        this.set_blur_nsfw_covers(*next, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt_2p5()
                            .border_t_1()
                            .border_color(theme.colors.border)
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
                                    .child(div().text_sm().font_medium().child("Encuadre de portadas"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Superior prioriza rostros en retratos verticales sin recortarlos."),
                                    ),
                            )
                            .child(
                                Button::new("settings-cover-fit")
                                    .small()
                                    .outline()
                                    .label(fit_label)
                                    .dropdown_caret(true)
                                    .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                        for (mode_id, mode_lbl) in [
                                            ("cover_top", "Superior (retratos)"),
                                            ("cover", "Centrado"),
                                            ("contain", "Ajustar completa"),
                                        ] {
                                            let e = fit_entity.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new(mode_lbl)
                                                    .checked(fit_mode_curr == mode_id)
                                                    .on_click(move |_, _, cx| {
                                                        e.update(cx, |app, cx| {
                                                            app.set_cover_fit_mode(mode_id, cx);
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
                            .pt_2p5()
                            .border_t_1()
                            .border_color(theme.colors.border)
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
                                    .child(div().text_sm().font_medium().child("Caché de descargas y miniaturas"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format!("Uso actual: {cache_label}")),
                                    ),
                            )
                            .child(
                                Button::new("settings-clear-nexus-cache")
                                    .small()
                                    .outline()
                                    .disabled(cache_bytes == 0)
                                    .icon(IconName::Trash)
                                    .label(format!("Limpiar caché ({cache_label})"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.clear_nexus_cache(window, cx);
                                    })),
                            ),
                    )
            })
            .when_some(active_game, |this, game| {
                this.child(
                    div()
                        .p_4()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(theme.colors.border)
                        .bg(self.palette.bg_card)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .child(format!("Enriquecer biblioteca — {}", game.name)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("Descarga automáticamente portadas oficiales y metadatos desde Nexus Mods para mods ya importados sin imagen."),
                                ),
                        )
                        .child(
                            Button::new("nexus-enrich-btn")
                                .small()
                                .outline()
                                .icon(IconName::Sparkles)
                                .label("Enriquecer portadas")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.nexus_enrich_active_library(window, cx);
                                })),
                        ),
                )
            })
    }
}
