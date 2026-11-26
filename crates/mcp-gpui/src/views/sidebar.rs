use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{category_color, THEMES};
use crate::views::app::{ModControlerApp, NavTab};

impl ModControlerApp {
    pub fn render_sidebar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed {
            px(58.0)
        } else {
            px((248.0 * self.ui_scale).min(300.0))
        };

        let active_game = self.active_game().cloned();
        let active_thumb = active_game
            .as_ref()
            .map(|g| self.render_game_thumbnail(g, 32.0, false, 7.0, cx));
        let supports_vortex = active_game
            .as_ref()
            .is_some_and(|g| g.supports_vortex_bridge);
        let supports_reshade = active_game.as_ref().is_some_and(|g| g.supports_reshade);
        let categories = active_game
            .as_ref()
            .map(|g| g.categories.clone())
            .unwrap_or_default();

        let total_mods = self.all_mods().len();
        let hide_empty = self.hide_empty_categories;
        let active_theme_id = self.theme_id.clone();
        let app_entity = cx.entity().clone();

        let nav_items: Vec<(NavTab, &'static str, IconName, bool)> = vec![
            (NavTab::Library, "Biblioteca", IconName::Package, true),
            (NavTab::Vortex, "Vortex Bridge", IconName::Share2, supports_vortex),
            (NavTab::Reshade, "ReShade Studio", IconName::SlidersHorizontal, supports_reshade),
            (NavTab::Settings, "Configuración", IconName::Settings, true),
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
                    .flex()
                    .flex_col()
                    .gap_3()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .when(!collapsed, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("NAVEGACIÓN"),
                                )
                            })
                            .child(
                                Button::new("toggle-sidebar")
                                    .xsmall()
                                    .ghost()
                                    .tooltip(if collapsed {
                                        "Expandir barra lateral"
                                    } else {
                                        "Contraer barra lateral"
                                    })
                                    .icon(if collapsed {
                                        IconName::PanelLeftOpen
                                    } else {
                                        IconName::PanelLeftClose
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_collapsed = !this.sidebar_collapsed;
                                        this.persist_ui_settings();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(collapsed, |this| {
                        this.when_some(active_game.clone(), |this, game| {
                            this.child(
                                Button::new("sidebar-game-quick")
                                    .ghost()
                                    .w_full()
                                    .p_1()
                                    .tooltip(game.name)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_game_selector(window, cx);
                                    }))
                                    .when_some(active_thumb, |d, thumb| d.child(thumb)),
                            )
                        })
                    })
                    .child(
                        div().flex().flex_col().gap_1().children(
                            nav_items
                                .into_iter()
                                .filter(|(_, _, _, visible)| *visible)
                                .map(|(tab, label, icon, _)| {
                                    let selected = self.current_tab == tab;
                                    div()
                                        .id(SharedString::from(format!("nav-{label}")))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
                                        .bg(if selected {
                                            self.palette.accent.opacity(0.15)
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .border_l_3()
                                        .border_color(if selected {
                                            self.palette.accent
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .text_sm()
                                        .font_medium()
                                        .text_color(if selected {
                                            self.palette.accent
                                        } else {
                                            theme.colors.sidebar_foreground
                                        })
                                        .hover(|s| s.bg(theme.colors.sidebar_accent))
                                        .when(collapsed, |d| {
                                            d.justify_center().tooltip(move |window, cx| {
                                                Tooltip::new(label).build(window, cx)
                                            })
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.select_tab(tab, window, cx);
                                        }))
                                        .child(gpui_kit::component::Icon::new(icon).size_4())
                                        .when(!collapsed, |this| this.child(label))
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
                                            .id("cat-ALL")
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .px_2p5()
                                            .py_1p5()
                                            .rounded(px(6.0))
                                            .bg(if all_selected {
                                                self.palette.accent.opacity(0.15)
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .border_l_3()
                                            .border_color(if all_selected {
                                                self.palette.accent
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
                                                cx.notify();
                                            }))
                                            .child("Todas")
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
                                                        self.palette.accent.opacity(0.15)
                                                    } else {
                                                        gpui_kit::transparent_black()
                                                    })
                                                    .border_l_3()
                                                    .border_color(if is_sel {
                                                        self.palette.accent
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
                            )
                        },
                    ),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.colors.sidebar_border)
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
                                .xsmall()
                                .ghost()
                                .w_full()
                                .tooltip(format!("Tema: {} (clic para cambiar)", self.palette.def.name))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(10.0))
                                                .h(px(10.0))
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
