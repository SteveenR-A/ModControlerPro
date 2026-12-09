use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::UI_SCALE_PRESETS;
use crate::views::app::{ActiveOverlay, ModControlerApp, NavTab, SettingsTab};

impl ModControlerApp {
    pub fn render_titlebar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let active_game = self.active_game().cloned();
        let is_running = self
            .game_state
            .as_ref()
            .is_some_and(|s| s.is_game_running);
        let game_label = active_game
            .as_ref()
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Seleccionar juego".to_string());
        let nexus_tooltip = active_game
            .as_ref()
            .map(|g| format!("Explorar e instalar mods de {} desde Nexus Mods", g.name))
            .unwrap_or_else(|| "Explorar Nexus Mods dentro de la aplicación".to_string());
        let has_game = active_game.is_some();
        let active_op = self.active_operation.clone();
        let active_dl_count = self.active_downloads_count();
        let ui_scale = self.ui_scale;
        let reduce_motion = self.reduce_motion;
        let hide_empty = self.hide_empty_categories;
        let app_entity = cx.entity().clone();

        let active_thumb = active_game
            .as_ref()
            .map(|g| self.render_game_thumbnail(g, 20.0, false, 4.0, cx));

        TitleBar::new().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .pr_2()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .text_sm()
                                .font_semibold()
                                .text_color(theme.colors.foreground)
                                .child(
                                    Icon::new(IconName::Gamepad2)
                                        .size_4()
                                        .text_color(self.palette.accent),
                                )
                                .child("ModControler")
                                .child(
                                    div()
                                        .px_1p5()
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .bg(self.palette.accent.opacity(0.16))
                                        .text_color(self.palette.accent)
                                        .text_xs()
                                        .font_bold()
                                        .child("PRO"),
                                ),
                        )
                        .child(
                            Button::new("switch-game-pill")
                                .small()
                                .compact()
                                .outline()
                                .tooltip("Cambiar o detectar juego activo")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_game_selector(window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .when_some(active_thumb, |this, thumb| this.child(thumb))
                                        .child(
                                            div()
                                                .max_w(px(210.0))
                                                .truncate()
                                                .text_sm()
                                                .font_medium()
                                                .text_color(theme.colors.foreground)
                                                .child(game_label),
                                        )
                                        .child(
                                            Icon::new(IconName::ChevronDown)
                                                .size(px(13.0))
                                                .text_color(theme.colors.muted_foreground),
                                        ),
                                ),
                        )
                        .when(active_dl_count > 0, |this| {
                            this.child(
                                Button::new("titlebar-downloads-pill")
                                    .xsmall()
                                    .outline()
                                    .icon(IconName::Download)
                                    .label(format!("{active_dl_count} desc."))
                                    .tooltip("Ver progreso en Gestor de Descargas")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.select_tab(NavTab::Downloads, window, cx);
                                    })),
                            )
                        })
                        .when_some(active_op, |this, op_text| {
                            this.child(
                                div()
                                    .id("active-operation-pill")
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2p5()
                                    .py(px(2.0))
                                    .rounded(px(999.0))
                                    .border_1()
                                    .border_color(self.palette.accent.opacity(0.45))
                                    .bg(self.palette.accent.opacity(0.12))
                                    .text_xs()
                                    .text_color(self.palette.accent)
                                    .child(Spinner::new().xsmall().color(self.palette.accent))
                                    .child(op_text),
                            )
                        })
                        .when(is_running, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .px_2p5()
                                    .py(px(2.0))
                                    .rounded(px(999.0))
                                    .border_1()
                                    .border_color(self.palette.warning.opacity(0.45))
                                    .bg(self.palette.warning.opacity(0.12))
                                    .text_xs()
                                    .text_color(self.palette.warning)
                                    .child("En ejecución"),
                            )
                        }),
                )
                .child(
                    Button::new("command-palette-trigger")
                        .small()
                        .compact()
                        .ghost()
                        .text_sm()
                        .icon(IconName::Search)
                        .label("Comandos (Ctrl+K)")
                        .tooltip("Abrir paleta rápida de comandos, juegos y temas (Ctrl+K)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_command_palette(window, cx);
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("btn-open-nexus")
                                .small()
                                .compact()
                                .outline()
                                .text_sm()
                                .icon(IconName::Compass)
                                .label("Explorar Nexus")
                                .tooltip(nexus_tooltip)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.select_tab(NavTab::Nexus, window, cx);
                                })),
                        )
                        .when(has_game, |this| {
                            this.child(
                                Button::new("btn-import-archive")
                                    .small()
                                    .compact()
                                    .secondary()
                                    .text_sm()
                                    .icon(IconName::Plus)
                                    .label("Importar")
                                    .tooltip("Importar archivo de mod (.zip, .7z, .rar)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_and_analyze_archives(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-launch-game")
                                    .small()
                                    .compact()
                                    .primary()
                                    .text_sm()
                                    .px_2p5()
                                    .icon(IconName::Play)
                                    .label("Jugar")
                                    .tooltip("Iniciar el juego activo")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.launch_active_game(window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("btn-titlebar-menu")
                                .small()
                                .compact()
                                .ghost()
                                .icon(IconName::Ellipsis)
                                .tooltip("Más acciones y ajustes rápidos")
                                .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, window, cx| {
                                    if has_game {
                                        menu = menu.item(PopupMenuItem::label("Acciones del juego"));

                                        let e = app_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Actualizar biblioteca (Ctrl+R)")
                                                .icon(Icon::new(IconName::RefreshCw))
                                                .on_click(move |_, window, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.manual_refresh_active_game(window, cx);
                                                    });
                                                }),
                                        );

                                        let e = app_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Escanear mods externos")
                                                .icon(Icon::new(IconName::Search))
                                                .on_click(move |_, window, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.open_untracked_adoption(window, cx);
                                                    });
                                                }),
                                        );

                                        let e = app_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Enriquecer portadas desde Nexus")
                                                .icon(Icon::new(IconName::Sparkles))
                                                .on_click(move |_, window, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.nexus_enrich_active_library(window, cx);
                                                    });
                                                }),
                                        );

                                        let e = app_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Abrir carpeta del juego")
                                                .icon(Icon::new(IconName::FolderOpen))
                                                .on_click(move |_, window, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.open_active_game_folder(window, cx);
                                                    });
                                                }),
                                        );

                                        let e = app_entity.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new("Reset Vainilla...")
                                                .icon(Icon::new(IconName::RotateCcw))
                                                .on_click(move |_, _, cx| {
                                                    e.update(cx, |app, cx| {
                                                        app.active_overlay =
                                                            Some(ActiveOverlay::ConfirmReset);
                                                        cx.notify();
                                                    });
                                                }),
                                        );
                                        menu = menu.separator();
                                    }

                                    menu = menu.item(PopupMenuItem::label("Ajustes rápidos"));
                                    let e_scale = app_entity.clone();
                                    menu = menu.submenu(
                                        "Escala de interfaz",
                                        window,
                                        cx,
                                        move |mut sub, _, _| {
                                            for (scale, label) in UI_SCALE_PRESETS {
                                                let s_val = *scale;
                                                let is_cur = (ui_scale - s_val).abs() < 0.02;
                                                let e = e_scale.clone();
                                                sub = sub.item(
                                                    PopupMenuItem::new(*label)
                                                        .checked(is_cur)
                                                        .on_click(move |_, _, cx| {
                                                            e.update(cx, |app, cx| {
                                                                app.change_ui_scale(s_val, cx);
                                                            });
                                                        }),
                                                );
                                            }
                                            sub
                                        },
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Reducir movimiento")
                                            .checked(reduce_motion)
                                            .on_click(move |_, _, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.set_reduce_motion(!reduce_motion, cx);
                                                });
                                            }),
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Ocultar categorías vacías")
                                            .checked(hide_empty)
                                            .on_click(move |_, _, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.toggle_hide_empty_categories(cx);
                                                });
                                            }),
                                    );

                                    menu = menu.separator();
                                    menu = menu.item(PopupMenuItem::label(
                                        "Configuración y mantenimiento",
                                    ));

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Configuración general")
                                            .icon(Icon::new(IconName::Settings))
                                            .on_click(move |_, window, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.settings_subtab = SettingsTab::General;
                                                    app.select_tab(NavTab::Settings, window, cx);
                                                });
                                            }),
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Diagnóstico del juego")
                                            .icon(Icon::new(IconName::Stethoscope))
                                            .on_click(move |_, window, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.settings_subtab = SettingsTab::Diagnostics;
                                                    app.select_tab(NavTab::Settings, window, cx);
                                                    app.refresh_settings_subtab_data(window, cx);
                                                });
                                            }),
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Copias de seguridad")
                                            .icon(Icon::new(IconName::ArchiveRestore))
                                            .on_click(move |_, window, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.settings_subtab = SettingsTab::Backups;
                                                    app.select_tab(NavTab::Settings, window, cx);
                                                    app.refresh_settings_subtab_data(window, cx);
                                                });
                                            }),
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Historial de actividad")
                                            .icon(Icon::new(IconName::Clock))
                                            .on_click(move |_, window, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.settings_subtab = SettingsTab::Activity;
                                                    app.select_tab(NavTab::Settings, window, cx);
                                                    app.refresh_settings_subtab_data(window, cx);
                                                });
                                            }),
                                    );

                                    let e = app_entity.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new("Abrir carpeta de datos")
                                            .icon(Icon::new(IconName::ExternalLink))
                                            .on_click(move |_, window, cx| {
                                                e.update(cx, |app, cx| {
                                                    app.open_data_folder(window, cx);
                                                });
                                            }),
                                    );

                                    menu = menu.separator();
                                    menu.item(
                                        PopupMenuItem::new("Salir (Ctrl+Q)")
                                            .icon(Icon::new(IconName::LogOut))
                                            .on_click(move |_, _, cx| {
                                                cx.quit();
                                            }),
                                    )
                                }),
                        ),
                ),
        )
    }
}
