use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{category_color, THEMES};
use crate::views::app::{ModControlerApp, NavTab};
use crate::views::downloads::DownloadStatus;

impl ModControlerApp {
    pub fn render_sidebar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed {
            px(64.0)
        } else {
            px((248.0 * self.ui_scale).min(300.0))
        };

        let active_game = self.active_game().cloned();
        let active_thumb = active_game
            .as_ref()
            .map(|g| self.render_game_thumbnail(g, 34.0, false, 7.0, cx));
        let supports_vortex = active_game
            .as_ref()
            .is_some_and(|g| g.supports_vortex_bridge);
        let categories = active_game
            .as_ref()
            .map(|g| g.categories.clone())
            .unwrap_or_default();

        let total_mods = self.total_mods_count();
        let hide_empty = self.hide_empty_categories;
        let active_theme_id = self.theme_id.clone();
        let app_entity = cx.entity().clone();

        let active_dl_count = self.active_downloads_count();
        let nav_items: Vec<(NavTab, &'static str, IconName, bool, usize)> = vec![
            (NavTab::Library, "Biblioteca", IconName::Package, true, 0),
            (NavTab::Nexus, "Explorar Nexus", IconName::Compass, true, 0),
            (NavTab::Downloads, "Descargas", IconName::Download, true, active_dl_count),
            (NavTab::Vortex, "Vortex Bridge", IconName::Share2, supports_vortex, 0),
            (NavTab::Settings, "Configuración", IconName::Settings, true, 0),
        ];

        div()
            .w(width)
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .bg(theme.colors.sidebar)
            .border_r_1()
            .border_color(theme.colors.sidebar_border)
            .p_2p5()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .when(collapsed, |d| d.justify_center())
                            .when(!collapsed, |d| d.justify_between().px_1())
                            .when(!collapsed, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("NAVEGACIÓN"),
                                )
                            })
                            .child(if collapsed {
                                Button::new("toggle-sidebar")
                                    .outline()
                                    .w_full()
                                    .h(px(36.0))
                                    .tooltip("Expandir barra lateral")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_collapsed = false;
                                        this.persist_ui_settings();
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::PanelLeftOpen)
                                                    .size(px(18.0))
                                                    .text_color(self.palette.accent),
                                            ),
                                    )
                            } else {
                                Button::new("toggle-sidebar")
                                    .small()
                                    .outline()
                                    .tooltip("Contraer barra lateral")
                                    .icon(IconName::PanelLeftClose)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_collapsed = true;
                                        this.persist_ui_settings();
                                        cx.notify();
                                    }))
                            }),
                    )
                    .when(collapsed, |this| {
                        this.when_some(active_game.clone(), |this, game| {
                            this.child(
                                Button::new("sidebar-game-quick")
                                    .ghost()
                                    .w_full()
                                    .h(px(40.0))
                                    .p_0()
                                    .tooltip(game.name)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_game_selector(window, cx);
                                    }))
                                    .when_some(active_thumb, |d, thumb| {
                                        d.child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(thumb),
                                        )
                                    }),
                            )
                        })
                    })
                    .child(
                        div().flex().flex_col().gap_1p5().children(
                            nav_items
                                .into_iter()
                                .filter(|(_, _, _, visible, _)| *visible)
                                .map(|(tab, label, icon, _, badge_count)| {
                                    let selected = self.current_tab == tab;
                                    div()
                                        .id(SharedString::from(format!("nav-{label}")))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .when(!collapsed && badge_count > 0, |d| d.justify_between())
                                        .rounded(px(7.0))
                                        .when(collapsed, |d| {
                                            d.justify_center()
                                                .h(px(38.0))
                                                .border_1()
                                                .border_color(if selected {
                                                    self.palette.accent.opacity(0.75)
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                                .bg(if selected {
                                                    self.palette.accent.opacity(0.22)
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                                .tooltip(move |window, cx| {
                                                    Tooltip::new(label).build(window, cx)
                                                })
                                        })
                                        .when(!collapsed, |d| {
                                            d.px_2p5()
                                                .py_1p5()
                                                .bg(if selected {
                                                    self.palette.accent.opacity(0.18)
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                        })
                                        .text_sm()
                                        .font_medium()
                                        .text_color(if selected {
                                            self.palette.accent
                                        } else {
                                            theme.colors.sidebar_foreground
                                        })
                                        .hover(|s| s.bg(theme.colors.sidebar_accent))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.select_tab(tab, window, cx);
                                        }))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .when(!collapsed, |d| d.gap_2p5())
                                                .when(!collapsed, |d| {
                                                    d.child(
                                                        div()
                                                            .w(px(3.0))
                                                            .h(px(16.0))
                                                            .rounded_full()
                                                            .bg(if selected {
                                                                self.palette.accent
                                                            } else {
                                                                gpui_kit::transparent_black()
                                                            }),
                                                    )
                                                })
                                                .child(Icon::new(icon).size(px(if collapsed {
                                                    18.0
                                                } else {
                                                    16.0
                                                })))
                                                .when(!collapsed, |d| d.child(label)),
                                        )
                                        .when(!collapsed && badge_count > 0, |d| {
                                            d.child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(1.0))
                                                    .rounded(px(999.0))
                                                    .bg(self.palette.accent)
                                                    .text_xs()
                                                    .font_bold()
                                                    .text_color(self.palette.accent_fg)
                                                    .child(badge_count.to_string()),
                                            )
                                        })
                                }),
                        ),
                    )
                    .when(
                        !collapsed && self.current_tab == NavTab::Library && !categories.is_empty(),
                        |this| {
                            let counts_by_cat = self.category_counts();
                            let all_selected = self.selected_category == "ALL";
                            let categories_ref = categories.clone();
                            this.child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .pt_3()
                                    .border_t_1()
                                    .border_color(theme.colors.sidebar_border)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .px_1()
                                            .pb_1()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child("CATEGORÍAS"),
                                            )
                                            .child(
                                                Button::new("toggle-hide-empty-categories")
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(if hide_empty {
                                                        IconName::EyeOff
                                                    } else {
                                                        IconName::Eye
                                                    })
                                                    .tooltip(if hide_empty {
                                                        "Mostrar categorías vacías"
                                                    } else {
                                                        "Ocultar categorías vacías"
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.toggle_hide_empty_categories(cx);
                                                    })),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("sidebar-categories-scroll")
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_y_scrollbar()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .id("cat-ALL")
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .px_2p5()
                                                    .py_1p5()
                                                    .rounded(px(6.0))
                                                    .bg(if all_selected {
                                                        self.palette.accent.opacity(0.18)
                                                    } else {
                                                        gpui_kit::transparent_black()
                                                    })
                                                    .text_sm()
                                                    .font_medium()
                                                    .text_color(if all_selected {
                                                        self.palette.accent
                                                    } else {
                                                        theme.colors.sidebar_foreground
                                                    })
                                                    .hover(|s| s.bg(theme.colors.sidebar_accent))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.selected_category = "ALL".to_string();
                                                        this.reset_pinned_library_view();
                                                        this.capture_pinned_order_if_needed();
                                                        this.reset_library_scroll();
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .w(px(3.0))
                                                                    .h(px(14.0))
                                                                    .rounded_full()
                                                                    .bg(if all_selected {
                                                                        self.palette.accent
                                                                    } else {
                                                                        gpui_kit::transparent_black()
                                                                    }),
                                                            )
                                                            .child("Todas"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme.colors.muted_foreground)
                                                            .child(total_mods.to_string()),
                                                    ),
                                            )
                                            .children(
                                                categories
                                                    .into_iter()
                                                    .filter(|cat| {
                                                        let count =
                                                            counts_by_cat.get(&cat.id).copied().unwrap_or(0);
                                                        !hide_empty
                                                            || count > 0
                                                            || self.selected_category == cat.id
                                                    })
                                                    .map(|cat| {
                                                        let is_sel = self.selected_category == cat.id;
                                                        let count = counts_by_cat
                                                            .get(&cat.id)
                                                            .copied()
                                                            .unwrap_or(0);
                                                        let cat_id = cat.id.clone();
                                                        let dot_color = category_color(
                                                            &cat.id,
                                                            &categories_ref,
                                                            &self.palette,
                                                        );
                                                        let label_tip = cat.label.clone();
                                                        let mut item = div()
                                                            .id(SharedString::from(format!(
                                                                "cat-{}",
                                                                cat.id
                                                            )))
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_2()
                                                            .px_2p5()
                                                            .py_1p5()
                                                            .rounded(px(6.0))
                                                            .bg(if is_sel {
                                                                self.palette.accent.opacity(0.18)
                                                            } else {
                                                                gpui_kit::transparent_black()
                                                            })
                                                            .text_sm()
                                                            .text_color(if is_sel {
                                                                self.palette.accent
                                                            } else {
                                                                theme.colors.sidebar_foreground
                                                            })
                                                            .hover(|s| s.bg(theme.colors.sidebar_accent))
                                                            .tooltip(move |window, cx| {
                                                                Tooltip::new(label_tip.clone())
                                                                    .build(window, cx)
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.selected_category = cat_id.clone();
                                                                    this.reset_pinned_library_view();
                                                                    this.capture_pinned_order_if_needed();
                                                                    this.reset_library_scroll();
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .child(
                                                                        div()
                                                                            .w(px(3.0))
                                                                            .h(px(14.0))
                                                                            .flex_shrink_0()
                                                                            .rounded_full()
                                                                            .bg(if is_sel {
                                                                                self.palette.accent
                                                                            } else {
                                                                                gpui_kit::transparent_black()
                                                                            }),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .w(px(7.0))
                                                                            .h(px(7.0))
                                                                            .flex_shrink_0()
                                                                            .rounded(px(999.0))
                                                                            .bg(dot_color),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .line_clamp(2)
                                                                            .child(cat.label),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.colors.muted_foreground,
                                                                    )
                                                                    .child(count.to_string()),
                                                            );
                                                        if count == 0 && !is_sel {
                                                            item = item.opacity(0.55);
                                                        }
                                                        item
                                                    }),
                                            ),
                                    ),
                            )
                        },
                    ),
            )
            .child({
                let active_task = self.downloads.iter().find(|d| {
                    matches!(
                        d.status,
                        DownloadStatus::Queued
                            | DownloadStatus::Downloading
                            | DownloadStatus::Installing
                    )
                });
                let dl_indicator: Option<(String, String, Option<u8>, f32)> =
                    if let Some(t) = active_task {
                        let ratio = t
                            .total_bytes
                            .filter(|tot| *tot > 0)
                            .map(|tot| (t.bytes_downloaded as f32 / tot as f32).clamp(0.0, 1.0));
                        let pct = ratio.map(|r| ((r * 100.0).round() as u8).min(100));
                        let title = if active_dl_count > 1 {
                            format!("{} (+{})", t.mod_name, active_dl_count - 1)
                        } else {
                            t.mod_name.clone()
                        };
                        Some((title, t.stage_label.clone(), pct, ratio.unwrap_or(0.08)))
                    } else {
                        self.active_operation
                            .clone()
                            .map(|op| (op, "En curso...".to_string(), None, 0.25))
                    };

                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.colors.sidebar_border)
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .when_some(dl_indicator, |foot, (dl_title, dl_stage, pct, ratio)| {
                        let pct_label = pct
                            .map(|p| format!("{p}%"))
                            .unwrap_or_else(|| "...".to_string());
                        let ring = div()
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex_shrink_0()
                            .rounded(px(999.0))
                            .border_2()
                            .border_color(if pct == Some(100) {
                                self.palette.emerald
                            } else {
                                self.palette.accent
                            })
                            .bg(self.palette.accent.opacity(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if pct.is_some() {
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(self.palette.accent)
                                    .child(pct_label.clone())
                                    .into_any_element()
                            } else {
                                Spinner::new()
                                    .xsmall()
                                    .color(self.palette.accent)
                                    .into_any_element()
                            });

                        foot.child(
                            Button::new("sidebar-dl-progress")
                                .ghost()
                                .w_full()
                                .h(if collapsed { px(38.0) } else { px(42.0) })
                                .tooltip(format!("{dl_title} · {dl_stage}"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.select_tab(NavTab::Downloads, window, cx);
                                }))
                                .child(if collapsed {
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(ring)
                                        .into_any_element()
                                } else {
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .child(ring)
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_semibold()
                                                                .child(dl_title),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(self.palette.accent)
                                                                .child(pct_label),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .h(px(3.0))
                                                        .rounded(px(999.0))
                                                        .bg(theme.colors.secondary)
                                                        .overflow_hidden()
                                                        .child(
                                                            div()
                                                                .h_full()
                                                                .w(relative(ratio.clamp(0.06, 1.0)))
                                                                .bg(self.palette.accent),
                                                        ),
                                                ),
                                        )
                                        .into_any_element()
                                }),
                        )
                    })
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .when(!collapsed, |this| {
                        let active_theme_id = active_theme_id.clone();
                        let app_entity = app_entity.clone();
                        this.child(
                            Button::new("sidebar-theme-switcher")
                                .xsmall()
                                .ghost()
                                .w_full()
                                .tooltip("Cambiar tema de color")
                                .child(
                                    div()
                                        .w_full()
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
                                                        .w(px(8.0))
                                                        .h(px(8.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(999.0))
                                                        .bg(self.palette.accent),
                                                )
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_xs()
                                                        .text_color(self.palette.accent)
                                                        .child(self.palette.def.name),
                                                ),
                                        )
                                        .child(
                                            gpui_kit::component::Icon::new(IconName::ChevronDown)
                                                .size(px(12.0))
                                                .text_color(theme.colors.muted_foreground),
                                        ),
                                )
                                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                                    populate_theme_menu(menu, &active_theme_id, &app_entity)
                                }),
                        )
                    })
                    .when(collapsed, |this| {
                        let active_theme_id = active_theme_id.clone();
                        let app_entity = app_entity.clone();
                        this.justify_center().child(
                            Button::new("sidebar-theme-switcher-collapsed")
                                .small()
                                .outline()
                                .w_full()
                                .h(px(34.0))
                                .tooltip(format!("Tema: {} (clic para cambiar)", self.palette.def.name))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(14.0))
                                                .h(px(14.0))
                                                .rounded(px(999.0))
                                                .bg(self.palette.accent)
                                                .border_1()
                                                .border_color(self.palette.border_strong),
                                        ),
                                )
                                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                                    populate_theme_menu(menu, &active_theme_id, &app_entity)
                                }),
                        )
                    }),
                    )
            })
    }
}

fn populate_theme_menu(
    mut menu: PopupMenu,
    active_theme_id: &str,
    app_entity: &Entity<ModControlerApp>,
) -> PopupMenu {
    for theme_def in THEMES {
        let tid = theme_def.id;
        let is_cur = tid == active_theme_id;
        let entity = app_entity.clone();
        menu = menu.item(
            PopupMenuItem::new(theme_def.name)
                .checked(is_cur)
                .on_click(move |_, _, cx| {
                    entity.update(cx, |app, cx| {
                        app.change_theme(tid, cx);
                    });
                }),
        );
    }
    menu
}
