use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::catalog::ModItem;
use mcp_core::engine::profiles::GameCategory;

use crate::state::images::ImageEntry;
use crate::state::library::{
    detect_mod_exceptions, filter_library_stable, format_active_mods_summary, mod_key, plural,
    should_show_card_checkbox, split_mod_title_and_tech_tag, CatalogLoadStatus, LibraryFilter,
    LibrarySort, ModExceptionState, ViewMode,
};
use crate::theme::category_color;
use crate::views::app::{game_monogram, ModControlerApp};

fn category_icon(cat_id: &str) -> IconName {
    match cat_id.to_lowercase().as_str() {
        "2b" | "a2" | "9s" | "outfits" | "costumes" => IconName::Shirt,
        "weapon" | "weapons" => IconName::Swords,
        "reshade" | "presets" => IconName::Palette,
        "texture" | "textures" => IconName::Image,
        "plugins" | "scripts" => IconName::Puzzle,
        _ => IconName::Package,
    }
}

fn format_size(bytes: u64) -> String {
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
    pub fn render_library(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active_game = self.active_game().cloned();

        let Some(game) = active_game else {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_8()
                .child(
                    gpui_kit::component::Icon::new(IconName::Gamepad2)
                        .size_8()
                        .text_color(self.palette.accent),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .child("Selecciona o detecta un juego para comenzar"),
                )
                .child(
                    Button::new("empty-select-game")
                        .primary()
                        .icon(IconName::Layers)
                        .label("Abrir selector de juegos")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_game_selector(window, cx);
                        })),
                )
                .into_any_element();
        };

        let all_mods = self.all_mods();
        let query = self.search_input.read(cx).value().to_string();
        let filtered: Vec<ModItem> = filter_library_stable(
            &all_mods,
            &self.selected_category,
            &query,
            self.library_filter,
            self.library_sort,
            self.game_state.as_ref(),
            &self.pinned_mod_order,
            &self.session_kept_visible_keys,
        )
        .into_iter()
        .cloned()
        .collect();

        let orphaned_count = all_mods.iter().filter(|m| m.is_orphaned).count();
        let untracked_count = self.untracked_groups.len();
        let selected_count = self.selected_mod_keys.len();
        let active_count = all_mods.iter().filter(|m| self.is_mod_active(m)).count();
        let total_count = all_mods.len();
        let no_cover_count = all_mods
            .iter()
            .filter(|m| m.preview_image.is_none() || m.preview_hidden)
            .count();
        let filtered_keys: Vec<String> = filtered
            .iter()
            .map(|m| mod_key(&m.category, &m.name))
            .collect();
        let all_refs: Vec<&ModItem> = all_mods.iter().collect();
        let exceptions_map =
            detect_mod_exceptions(&all_refs, self.game_state.as_ref(), &self.untracked_groups);

        let rev = *self.game_image_revisions.get(&game.id).unwrap_or(&0);
        let blurred_header = self
            .game_images
            .get(&game.id)
            .and_then(|info| info.cover_path.as_deref())
            .and_then(|p| match self.image_cache.get_blurred(p, rev) {
                Some(ImageEntry::Ready(render_img)) => Some(render_img.clone()),
                _ => None,
            });
        let thumb_px = 40.0 * self.ui_scale;
        let game_thumb = self.render_game_thumbnail(&game, thumb_px, false, 9.0, cx);
        let source_label = if let Some(ref pfx) = self.active_proton_prefix {
            if let Some(ref ver) = pfx.proton_version {
                format!("Proton {ver}")
            } else {
                "Steam + Proton".to_string()
            }
        } else if game.steam_app_id.is_some() {
            "Steam".to_string()
        } else {
            "Manual".to_string()
        };
        let summary_text = format_active_mods_summary(active_count, all_mods.len());
        let app_entity = cx.entity().clone();
        let categories_for_bulk = game.categories.clone();
        let current_filter = self.library_filter;
        let current_sort = self.library_sort;
        let current_view = self.view_mode;
        let hide_empty = self.hide_empty_categories;
        let blur_nsfw = self.blur_nsfw_covers;
        let curr_fit = self.cover_fit_mode.clone();
        let mod_sets = self.mod_sets.clone();
        let min_ctrl_h = px((32.0 * self.ui_scale).max(32.0));
        let ctrl_text_px = px(14.0 * self.ui_scale);

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            // Contextual Game Header con fondo desenfocado y scrim oscuro
            .child(
                div()
                    .relative()
                    .overflow_hidden()
                    .px_4()
                    .py_2p5()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_secondary)
                    .when_some(blurred_header, |this, header_img| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(img(header_img).size_full().object_fit(ObjectFit::Cover))
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .bg(self.palette.bg_secondary.opacity(0.76)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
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
                                            .gap_0p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_xl()
                                                            .font_semibold()
                                                            .truncate()
                                                            .text_color(theme.colors.foreground)
                                                            .child(game.name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .px_2()
                                                            .py(px(1.5))
                                                            .rounded(px(999.0))
                                                            .bg(self.palette.accent.opacity(0.18))
                                                            .text_xs()
                                                            .font_semibold()
                                                            .text_color(self.palette.accent)
                                                            .child(source_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .truncate()
                                                    .child(summary_text),
                                            ),
                                    ),
                            ),
                    ),
            )
            // Top Library Toolbar / Bulk Actions Bar
            .child(
                div()
                    .px_4()
                    .py_2p5()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .bg(theme.colors.background)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(selected_count == 0, |this| {
                        let filter_entity = app_entity.clone();
                        let options_entity = app_entity.clone();
                        let filter_btn = Button::new("btn-library-filter")
                            .small()
                            .min_h(min_ctrl_h)
                            .text_size(ctrl_text_px)
                            .icon(IconName::ListFilter)
                            .label(current_filter.label())
                            .dropdown_caret(true)
                            .tooltip("Filtrar biblioteca");
                        let filter_btn = if current_filter != LibraryFilter::All {
                            filter_btn.primary()
                        } else {
                            filter_btn.outline()
                        };

                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2p5()
                                .flex_wrap()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_1()
                                        .min_w(px(200.0))
                                        .max_w(px(400.0))
                                        .child(
                                            div().flex_1().min_h(min_ctrl_h).child(
                                                Input::new(&self.search_input)
                                                    .prefix(
                                                        Icon::new(IconName::Search)
                                                            .size(px(14.0))
                                                            .text_color(theme.colors.muted_foreground),
                                                    )
                                                    .when(query.is_empty(), |i| {
                                                        i.suffix(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .border_1()
                                                                .border_color(
                                                                    self.palette.border_strong.opacity(0.55),
                                                                )
                                                                .text_xs()
                                                                .text_color(theme.colors.muted_foreground)
                                                                .child("/"),
                                                        )
                                                    })
                                                    .cleanable(true),
                                            ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            filter_btn.dropdown_menu_with_anchor(
                                                Anchor::TopRight,
                                                move |mut menu, _, _| {
                                                    let entries = [
                                                        (
                                                            LibraryFilter::All,
                                                            format!("Todos ({total_count})"),
                                                        ),
                                                        (
                                                            LibraryFilter::Active,
                                                            format!("Activos ({active_count})"),
                                                        ),
                                                        (
                                                            LibraryFilter::Incomplete,
                                                            format!("Incompletos ({orphaned_count})"),
                                                        ),
                                                        (
                                                            LibraryFilter::NoCover,
                                                            format!("Sin portada ({no_cover_count})"),
                                                        ),
                                                    ];
                                                    for (f, label) in entries {
                                                        let e = filter_entity.clone();
                                                        menu = menu.item(
                                                            PopupMenuItem::new(label)
                                                                .checked(current_filter == f)
                                                                .on_click(move |_, _, cx| {
                                                                    e.update(cx, |app, cx| {
                                                                        app.library_filter = f;
                                                                        app.reset_pinned_library_view();
                                                                        app.capture_pinned_order_if_needed();
                                                                        cx.notify();
                                                                    });
                                                                }),
                                                        );
                                                    }
                                                    menu
                                                },
                                            ),
                                        )
                                        .child(
                                            Button::new("btn-library-options")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .text_size(ctrl_text_px)
                                                .outline()
                                                .icon(IconName::SlidersHorizontal)
                                                .label("Opciones")
                                                .dropdown_caret(true)
                                                .tooltip("Orden, vista, selección y Mod Sets")
                                                .dropdown_menu_with_anchor(
                                                    Anchor::TopRight,
                                                    move |mut menu, window, cx| {
                                                        menu = menu.item(PopupMenuItem::label("Ordenar por"));
                                                        for s in [
                                                            LibrarySort::Name,
                                                            LibrarySort::Date,
                                                            LibrarySort::Size,
                                                        ] {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new(s.label())
                                                                    .checked(current_sort == s)
                                                                    .on_click(move |_, _, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.library_sort = s;
                                                                            app.reset_pinned_library_view();
                                                                            app.capture_pinned_order_if_needed();
                                                                            cx.notify();
                                                                        });
                                                                    }),
                                                            );
                                                        }

                                                        menu = menu.separator();
                                                        menu = menu.item(PopupMenuItem::label("Vista"));
                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Cuadrícula")
                                                                    .checked(current_view == ViewMode::Grid)
                                                                    .on_click(move |_, _, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.view_mode = ViewMode::Grid;
                                                                            app.persist_ui_settings();
                                                                            cx.notify();
                                                                        });
                                                                    }),
                                                            );
                                                        }
                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Lista densa")
                                                                    .checked(current_view == ViewMode::List)
                                                                    .on_click(move |_, _, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.view_mode = ViewMode::List;
                                                                            app.persist_ui_settings();
                                                                            cx.notify();
                                                                        });
                                                                    }),
                                                            );
                                                        }
                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Ocultar categorías vacías")
                                                                    .checked(hide_empty)
                                                                    .on_click(move |_, _, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.toggle_hide_empty_categories(cx);
                                                                        });
                                                                    }),
                                                            );
                                                        }

                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Difuminar portadas +18")
                                                                    .checked(blur_nsfw)
                                                                    .on_click(move |_, _, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.set_blur_nsfw_covers(
                                                                                !app.blur_nsfw_covers,
                                                                                cx,
                                                                            );
                                                                        });
                                                                    }),
                                                            );
                                                        }
                                                        {
                                                            let e = options_entity.clone();
                                                            let curr_fit_sub = curr_fit.clone();
                                                            menu = menu.submenu(
                                                                "Encuadre de portadas",
                                                                window,
                                                                cx,
                                                                move |mut sub, _, _| {
                                                                    for (mode_id, mode_lbl) in [
                                                                        ("cover_top", "Superior (retratos)"),
                                                                        ("cover", "Centrado"),
                                                                        ("contain", "Ajustar completa"),
                                                                    ] {
                                                                        let ee = e.clone();
                                                                        sub = sub.item(
                                                                            PopupMenuItem::new(mode_lbl)
                                                                                .checked(curr_fit_sub == mode_id)
                                                                                .on_click(move |_, _, cx| {
                                                                                    ee.update(cx, |app, cx| {
                                                                                        app.set_cover_fit_mode(mode_id, cx);
                                                                                    });
                                                                                }),
                                                                        );
                                                                    }
                                                                    sub
                                                                },
                                                            );
                                                        }

                                                        menu = menu.separator();
                                                        menu = menu.item(PopupMenuItem::label("Biblioteca"));
                                                        {
                                                            let e = options_entity.clone();
                                                            let keys = filtered_keys.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new(format!(
                                                                    "Seleccionar visibles ({})",
                                                                    keys.len()
                                                                ))
                                                                .icon(Icon::new(IconName::CheckCheck))
                                                                .disabled(keys.is_empty())
                                                                .on_click(move |_, _, cx| {
                                                                    e.update(cx, |app, cx| {
                                                                        for k in &keys {
                                                                            app.selected_mod_keys
                                                                                .insert(k.clone());
                                                                        }
                                                                        cx.notify();
                                                                    });
                                                                }),
                                                            );
                                                        }
                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Actualizar biblioteca")
                                                                    .icon(Icon::new(IconName::RefreshCw))
                                                                    .on_click(move |_, window, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.manual_refresh_active_game(
                                                                                window, cx,
                                                                            );
                                                                        });
                                                                    }),
                                                            );
                                                        }
                                                        {
                                                            let e = options_entity.clone();
                                                            menu = menu.item(
                                                                PopupMenuItem::new("Buscar actualizaciones (Nexus)")
                                                                    .icon(Icon::new(IconName::Compass))
                                                                    .on_click(move |_, window, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.nexus_check_updates(
                                                                                window, cx,
                                                                            );
                                                                        });
                                                                    }),
                                                            );
                                                        }

                                                        if !mod_sets.is_empty() {
                                                            menu = menu.separator();
                                                            menu = menu.item(PopupMenuItem::label("Mod Sets"));
                                                            for set in &mod_sets {
                                                                let set_clone = set.clone();
                                                                let e = options_entity.clone();
                                                                menu = menu.item(
                                                                    PopupMenuItem::new(format!(
                                                                        "{} ({})",
                                                                        set.name,
                                                                        set.mods.len()
                                                                    ))
                                                                    .on_click(move |_, window, cx| {
                                                                        e.update(cx, |app, cx| {
                                                                            app.apply_mod_set(
                                                                                &set_clone, window, cx,
                                                                            );
                                                                        });
                                                                    }),
                                                                );
                                                            }
                                                            let sets_for_del = mod_sets.clone();
                                                            let e_del = options_entity.clone();
                                                            menu = menu.submenu(
                                                                "Eliminar Mod Set",
                                                                window,
                                                                cx,
                                                                move |mut sub, _, _| {
                                                                    for set in &sets_for_del {
                                                                        let name = set.name.clone();
                                                                        let e = e_del.clone();
                                                                        sub = sub.item(
                                                                            PopupMenuItem::new(
                                                                                set.name.clone(),
                                                                            )
                                                                            .on_click(
                                                                                move |_, window, cx| {
                                                                                    e.update(
                                                                                        cx,
                                                                                        |app, cx| {
                                                                                            app.delete_mod_set(
                                                                                                name.clone(),
                                                                                                window,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    );
                                                                                },
                                                                            ),
                                                                        );
                                                                    }
                                                                    sub
                                                                },
                                                            );
                                                        }

                                                        menu
                                                    },
                                                ),
                                        ),
                                ),
                        )
                    })
                    .when(selected_count > 0, |this| {
                        this.child(
                            div()
                                .id("bulk-actions-bar")
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_wrap()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(8.0))
                                .bg(self.palette.accent.opacity(0.12))
                                .border_1()
                                .border_color(self.palette.accent.opacity(0.4))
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
                                                .text_color(self.palette.accent)
                                                .child(plural(selected_count, "seleccionado", "seleccionados")),
                                        )
                                        .child(
                                            Button::new("activate-selected")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .primary()
                                                .icon(IconName::Check)
                                                .label("Activar")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.open_activation_review_for_selection(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("deactivate-selected")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .outline()
                                                .label("Desactivar")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.deactivate_selected_mods(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("bulk-move-category")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .outline()
                                                .icon(IconName::FolderOpen)
                                                .label("Mover de categoría")
                                                .dropdown_menu(move |mut menu, _, _| {
                                                    for cat in &categories_for_bulk {
                                                        let cid = cat.id.clone();
                                                        let label = cat.label.clone();
                                                        let entity = app_entity.clone();
                                                        menu = menu.item(
                                                            PopupMenuItem::new(label).on_click(
                                                                move |_, window, cx| {
                                                                    entity.update(cx, |app, cx| {
                                                                        app.move_selected_mods_to_category(
                                                                            cid.clone(),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    });
                                                                },
                                                            ),
                                                        );
                                                    }
                                                    menu
                                                }),
                                        )
                                        .child(
                                            Button::new("delete-selected")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .danger()
                                                .icon(IconName::Trash)
                                                .label("Eliminar")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.request_delete_selected_mods(cx);
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .w(px(140.0))
                                                .child(Input::new(&self.set_name_input)),
                                        )
                                        .child(
                                            Button::new("save-mod-set")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .secondary()
                                                .icon(IconName::Save)
                                                .label("Guardar set")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.save_current_mod_set(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("clear-selected")
                                                .small()
                                                .min_h(min_ctrl_h)
                                                .ghost()
                                                .label("Cancelar")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.selected_mod_keys.clear();
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                    }),
            )
            // Warning / Untracked / Orphan Banners
            .when(!self.warnings.is_empty(), |this| {
                this.child(
                    div()
                        .mx_4()
                        .mt_2()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(self.palette.warning.opacity(0.10))
                        .border_1()
                        .border_color(self.palette.warning.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_sm()
                        .text_color(self.palette.warning)
                        .child(self.warnings.join(" • "))
                        .child(
                            Button::new("dismiss-warnings")
                                .xsmall()
                                .ghost()
                                .icon(IconName::X)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.warnings.clear();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(untracked_count > 0, |this| {
                this.child(
                    div()
                        .mx_4()
                        .mt_2()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(self.palette.accent.opacity(0.10))
                        .border_1()
                        .border_color(self.palette.accent.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_sm()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_color(self.palette.accent)
                                .child(gpui_kit::component::Icon::new(IconName::Sparkles).size_4())
                                .child(format!(
                                    "{} {} de mods colocados manualmente en el juego.",
                                    if untracked_count == 1 { "Detectado" } else { "Detectados" },
                                    plural(untracked_count, "grupo", "grupos")
                                )),
                        )
                        .child(
                            Button::new("open-adopt-overlay")
                                .xsmall()
                                .primary()
                                .label("Adoptar mods")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_untracked_adoption(window, cx);
                                })),
                        ),
                )
            })
            .when(orphaned_count > 0, |this| {
                this.child(
                    div()
                        .mx_4()
                        .mt_2()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(self.palette.danger.opacity(0.10))
                        .border_1()
                        .border_color(self.palette.danger.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_sm()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_color(self.palette.danger)
                                .child(gpui_kit::component::Icon::new(IconName::TriangleAlert).size_4())
                                .child(format!(
                                    "{} {} archivos faltantes o incompletos.",
                                    plural(orphaned_count, "mod", "mods"),
                                    if orphaned_count == 1 { "tiene" } else { "tienen" }
                                )),
                        )
                        .child(
                            Button::new("repair-all-orphans")
                                .xsmall()
                                .danger()
                                .icon(IconName::Wrench)
                                .label("Reparar incompletos")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.repair_all_orphans(window, cx);
                                })),
                        ),
                )
            })
            // Main Catalog Area (Loading / Error / Empty / Grid or List)
            .child(self.render_catalog_body(
                &game,
                &all_mods,
                &filtered,
                &exceptions_map,
                window,
                cx,
            ))
            .into_any_element()
    }

    fn render_catalog_body(
        &mut self,
        game: &mcp_core::engine::profiles::GameProfile,
        all_mods: &[ModItem],
        filtered: &[ModItem],
        exceptions_map: &HashMap<String, Vec<ModExceptionState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();

        match self.catalog_status {
            CatalogLoadStatus::Idle | CatalogLoadStatus::Loading => {
                return div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.colors.muted_foreground)
                    .child(format!("Cargando biblioteca de {}...", game.name))
                    .into_any_element();
            }
            CatalogLoadStatus::Error => {
                let err = self
                    .catalog_error
                    .clone()
                    .unwrap_or_else(|| "Error desconocido leyendo el catálogo".into());
                return div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_8()
                    .child(
                        gpui_kit::component::Icon::new(IconName::CircleX)
                            .size_8()
                            .text_color(self.palette.danger),
                    )
                    .child(div().text_sm().font_semibold().child("Error al leer el catálogo"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .max_w(px(460.0))
                            .child(err),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("retry-catalog-load")
                                    .primary()
                                    .icon(IconName::RefreshCw)
                                    .label("Reintentar")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_active_game(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("goto-backups-from-err")
                                    .outline()
                                    .icon(IconName::ArchiveRestore)
                                    .label("Copias de seguridad")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.current_tab = crate::views::app::NavTab::Settings;
                                        this.settings_subtab = crate::views::app::SettingsTab::Backups;
                                        this.refresh_settings_subtab_data(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element();
            }
            CatalogLoadStatus::Ready => {}
        }

        if all_mods.is_empty() {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_8()
                .child(
                    gpui_kit::component::Icon::new(IconName::Package)
                        .size_8()
                        .text_color(theme.colors.muted_foreground),
                )
                .child(
                    div()
                        .text_lg()
                        .font_semibold()
                        .child(format!("La biblioteca de {} está vacía", game.name)),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(theme.colors.muted_foreground)
                        .child("Importa o arrastra un archivo .zip / .7z / .rar o adopta mods ya instalados en la carpeta del juego."),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("empty-import-btn")
                                .primary()
                                .icon(IconName::Plus)
                                .label("Importar mod")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pick_and_analyze_archives(window, cx);
                                })),
                        )
                        .child(
                            Button::new("empty-scan-btn")
                                .outline()
                                .icon(IconName::Search)
                                .label("Escanear carpeta del juego")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_untracked_adoption(window, cx);
                                })),
                        ),
                )
                .into_any_element();
        }

        if filtered.is_empty() {
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_8()
                .child(
                    div()
                        .w(px(56.0))
                        .h(px(56.0))
                        .rounded(px(14.0))
                        .bg(self.palette.bg_card)
                        .border_1()
                        .border_color(self.palette.border_strong.opacity(0.5))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui_kit::component::Icon::new(IconName::SearchX)
                                .size_6()
                                .text_color(self.palette.accent),
                        ),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(theme.colors.foreground)
                        .child("Sin resultados"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.colors.muted_foreground)
                        .child("Ningún mod coincide con la búsqueda, categoría o filtros activos."),
                )
                .child(
                    Button::new("reset-filters-btn")
                        .small()
                        .outline()
                        .icon(IconName::RotateCcw)
                        .label("Limpiar filtros")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.library_filter = LibraryFilter::All;
                            this.selected_category = "ALL".to_string();
                            this.reset_pinned_library_view();
                            this.capture_pinned_order_if_needed();
                            let input = this.search_input.clone();
                            input.update(cx, |s, cx| s.set_value("", window, cx));
                            cx.notify();
                        })),
                )
                .into_any_element();
        }

        match self.view_mode {
            ViewMode::List => self
                .render_dense_list(filtered, &game.categories, exceptions_map, cx)
                .into_any_element(),
            ViewMode::Grid => self
                .render_responsive_grid(filtered, &game.categories, exceptions_map, window, cx)
                .into_any_element(),
        }
    }

    fn render_responsive_grid(
        &mut self,
        mods: &[ModItem],
        categories: &[GameCategory],
        exceptions_map: &HashMap<String, Vec<ModExceptionState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport_w = f32::from(window.viewport_size().width);
        let sidebar_w = if self.sidebar_collapsed {
            64.0
        } else {
            (248.0 * self.ui_scale).min(300.0)
        };
        let inspector_w = if self.inspected_mod.is_some() {
            (360.0 * self.ui_scale).min(460.0)
        } else {
            0.0
        };
        let avail_w = (viewport_w - sidebar_w - inspector_w - 32.0).max(240.0);
        let min_card_w = 220.0 * self.ui_scale;
        let gap_px = 16.0_f32;
        let cols = ((avail_w + gap_px) / (min_card_w + gap_px))
            .floor()
            .max(1.0) as usize;
        let cols = cols.clamp(1, 6);
        self.last_grid_cols = cols;

        let card_w = (avail_w - gap_px * (cols.saturating_sub(1) as f32)) / (cols as f32);
        let cover_h = (card_w * 9.0 / 16.0).clamp(112.0, 220.0);
        let card_h = cover_h + (124.0 * self.ui_scale).round();

        let rows: Vec<Vec<ModItem>> = mods.chunks(cols).map(|c| c.to_vec()).collect();
        let row_count = rows.len();
        let categories_owned = categories.to_vec();
        let exceptions_owned = exceptions_map.clone();

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .vertical_scrollbar(&self.grid_scroll_handle)
            .child(
                uniform_list(
                    "library-grid-scroll",
                    row_count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        let overscan_end = (range.end + 2).min(rows.len());
                        for row in &rows[range.start..overscan_end] {
                            for item in row {
                                if !item.preview_hidden {
                                    if let Some(ref preview_path) = item.preview_image {
                                        let key = mod_key(&item.category, &item.name);
                                        if this.blur_nsfw_covers
                                            && item.nexus_adult_content
                                            && !this.revealed_nsfw_keys.contains(&key)
                                        {
                                            this.ensure_blurred_image_loaded(
                                                preview_path,
                                                item.preview_revision,
                                                cx,
                                            );
                                        } else {
                                            this.ensure_image_loaded(
                                                preview_path,
                                                item.preview_revision,
                                                cx,
                                            );
                                        }
                                    }
                                }
                            }
                        }

                        range
                            .map(|row_idx| {
                                let chunk = &rows[row_idx];
                                let fillers = cols.saturating_sub(chunk.len());
                                div()
                                    .id(SharedString::from(format!("grid-row-{row_idx}")))
                                    .w_full()
                                    .pb(px(gap_px))
                                    .flex()
                                    .gap(px(gap_px))
                                    .children(chunk.iter().cloned().map(|item| {
                                        let key = mod_key(&item.category, &item.name);
                                        let ex = exceptions_owned
                                            .get(&key)
                                            .map(|v| v.as_slice())
                                            .unwrap_or(&[]);
                                        this.render_mod_card(
                                            item,
                                            &categories_owned,
                                            ex,
                                            min_card_w,
                                            card_w,
                                            cover_h,
                                            card_h,
                                            cx,
                                        )
                                        .into_any_element()
                                    }))
                                    .children((0..fillers).map(|_| div().flex_1().into_any_element()))
                                    .into_any_element()
                            })
                            .collect()
                    }),
                )
                .track_scroll(&self.grid_scroll_handle)
                .size_full()
                .p_4(),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_mod_card(
        &mut self,
        item: ModItem,
        categories: &[GameCategory],
        exceptions: &[ModExceptionState],
        min_card_w: f32,
        card_w: f32,
        cover_h: f32,
        card_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mono_font = theme.mono_font_family.clone();
        let key = mod_key(&item.category, &item.name);
        let is_selected = self.selected_mod_keys.contains(&key);
        let selected_count = self.selected_mod_keys.len();
        let is_active = self.is_mod_active(&item);
        let is_hovered = self.hovered_mod_key.as_deref() == Some(key.as_str());
        let is_focused = self.focused_mod_key.as_deref() == Some(key.as_str());
        let is_inspected = self
            .inspected_mod
            .as_ref()
            .is_some_and(|(c, n)| c == &item.category && n == &item.name);
        let show_checkbox =
            should_show_card_checkbox(is_hovered || is_focused, is_selected, selected_count);
        let show_cover_actions = is_hovered || is_focused;

        let cat_color = category_color(&item.category, categories, &self.palette);
        let cat_icon = category_icon(&item.category);
        let (display_title, tech_tag) = split_mod_title_and_tech_tag(&item.name);
        let full_name_tooltip = item.name.clone();
        let cat_label = categories
            .iter()
            .find(|c| c.id == item.category)
            .map(|c| c.label.clone())
            .unwrap_or_else(|| item.category.clone());

        let cat_open = item.category.clone();
        let name_open = item.name.clone();
        let cat_toggle = item.category.clone();
        let name_toggle = item.name.clone();
        let key_check = key.clone();
        let key_hover = key.clone();
        let key_focus = key.clone();
        let cat_paste = item.category.clone();
        let name_paste = item.name.clone();
        let cat_pick = item.category.clone();
        let name_pick = item.name.clone();
        let preview_path_retry = item.preview_image.clone();
        let preview_rev = item.preview_revision;
        let mod_folder_path = item.path.clone();

        // Clones para context_menu
        let app_entity = cx.entity().clone();
        let cm_cat = item.category.clone();
        let cm_name = item.name.clone();
        let cm_path = mod_folder_path.clone();
        let cm_nexus_title = display_title.clone();

        let is_nsfw_blurred = self.blur_nsfw_covers
            && item.nexus_adult_content
            && !self.revealed_nsfw_keys.contains(&key);
        let key_reveal = key.clone();
        let cover_element: AnyElement = if !item.preview_hidden {
            if let Some(ref path) = item.preview_image {
                let entry = if is_nsfw_blurred {
                    self.image_cache.get_blurred(path, preview_rev)
                } else {
                    self.image_cache.get(path, preview_rev)
                };
                match entry {
                    Some(ImageEntry::Ready(render_img)) => {
                        let base_img = Self::render_cover_img(
                            render_img.clone(),
                            card_w,
                            cover_h,
                            &self.cover_fit_mode,
                        );
                        if is_nsfw_blurred {
                            div()
                                .relative()
                                .size_full()
                                .child(base_img)
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .bg(rgba(0x00000044))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(rgba(0x000000b8))
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .text_color(rgb(0xffffff))
                                                        .child("+18"),
                                                )
                                                .when(show_cover_actions, |d| {
                                                    d.child(
                                                        Button::new(SharedString::from(format!(
                                                            "reveal-nsfw-{key_reveal}"
                                                        )))
                                                        .xsmall()
                                                        .secondary()
                                                        .label("Mostrar")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            this.revealed_nsfw_keys
                                                                .insert(key_reveal.clone());
                                                            cx.notify();
                                                        })),
                                                    )
                                                }),
                                        ),
                                )
                                .into_any_element()
                        } else {
                            base_img
                        }
                    }
                    Some(ImageEntry::Failed(_err)) => {
                        let retry_p = preview_path_retry.clone().unwrap_or_default();
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_1p5()
                            .bg(theme.colors.secondary)
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(self.palette.danger)
                                    .child("Portada ilegible"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(
                                        Button::new(SharedString::from(format!("retry-img-{key}")))
                                            .xsmall()
                                            .outline()
                                            .label("Reintentar")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.image_cache.retry(&retry_p, preview_rev);
                                                this.ensure_image_loaded(&retry_p, preview_rev, cx);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("change-img-{key}")))
                                            .xsmall()
                                            .secondary()
                                            .label("Cambiar")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                this.pick_and_set_preview(
                                                    cat_pick.clone(),
                                                    name_pick.clone(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                            .into_any_element()
                    }
                    _ => div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(theme.colors.muted_foreground)
                        .child("Cargando...")
                        .into_any_element(),
                }
            } else {
                let initials = game_monogram(&display_title);
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .bg(cat_color.opacity(0.14))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                gpui_kit::component::Icon::new(cat_icon)
                                    .size_5()
                                    .text_color(cat_color),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .font_bold()
                                    .text_color(cat_color.opacity(0.9))
                                    .child(initials),
                            ),
                    )
                    .when(show_cover_actions, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_2()
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .flex()
                                        .gap_1()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(self.palette.bg_secondary.opacity(0.92))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .child(
                                            Button::new(SharedString::from(format!("paste-cov-{key}")))
                                                .xsmall()
                                                .ghost()
                                                .icon(IconName::Clipboard)
                                                .label("Pegar")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.paste_cover_for_mod(
                                                        cat_paste.clone(),
                                                        name_paste.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!("pick-cov-{key}")))
                                                .xsmall()
                                                .ghost()
                                                .label("Elegir")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.pick_and_set_preview(
                                                        cat_pick.clone(),
                                                        name_pick.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                    })
                    .into_any_element()
            }
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(cat_color.opacity(0.08))
                .child(
                    gpui_kit::component::Icon::new(cat_icon)
                        .size_5()
                        .text_color(theme.colors.muted_foreground),
                )
                .into_any_element()
        };

        div()
            .id(SharedString::from(format!("card-{key}")))
            .flex_1()
            .min_w(px(min_card_w))
            .h(px(card_h))
            .flex()
            .flex_col()
            .rounded(px(6.0))
            .overflow_hidden()
            .bg(self.palette.bg_card)
            .border_1()
            .border_color(if is_focused || is_inspected {
                self.palette.accent
            } else if is_active {
                self.palette.emerald.opacity(0.65)
            } else if is_selected {
                self.palette.accent.opacity(0.65)
            } else {
                theme.colors.border
            })
            .when(is_active, |d| d.border_l_2().border_color(self.palette.emerald))
            .hover(|s| s.bg(self.palette.bg_card_hover))
            .active(|s| s.opacity(0.92))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    if this.hovered_mod_key.as_deref() != Some(key_hover.as_str()) {
                        this.hovered_mod_key = Some(key_hover.clone());
                        cx.notify();
                    }
                } else if this.hovered_mod_key.as_deref() == Some(key_hover.as_str()) {
                    this.hovered_mod_key = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _ev: &ClickEvent, window, cx| {
                this.focused_mod_key = Some(key_focus.clone());
                this.inspect_mod(cat_open.clone(), name_open.clone(), window, cx);
            }))
            .context_menu(move |mut menu, _, _| {
                let entity_toggle = app_entity.clone();
                let tc = cm_cat.clone();
                let tn = cm_name.clone();
                menu = menu.item(
                    PopupMenuItem::new(if is_active { "Desactivar" } else { "Activar" }).on_click(
                        move |_, window, cx| {
                            entity_toggle.update(cx, |app, cx| {
                                app.toggle_mod_active(tc.clone(), tn.clone(), is_active, window, cx);
                            });
                        },
                    ),
                );

                let entity_inspect = app_entity.clone();
                let ic = cm_cat.clone();
                let iname = cm_name.clone();
                menu = menu.item(PopupMenuItem::new("Inspeccionar").on_click(
                    move |_, window, cx| {
                        entity_inspect.update(cx, |app, cx| {
                            app.inspect_mod(ic.clone(), iname.clone(), window, cx);
                        });
                    },
                ));

                let entity_cover = app_entity.clone();
                let cc = cm_cat.clone();
                let cn = cm_name.clone();
                menu = menu.item(PopupMenuItem::new("Cambiar portada").on_click(
                    move |_, window, cx| {
                        entity_cover.update(cx, |app, cx| {
                            app.pick_and_set_preview(cc.clone(), cn.clone(), window, cx);
                        });
                    },
                ));

                let folder = cm_path.clone();
                menu = menu.item(PopupMenuItem::new("Abrir carpeta").on_click(move |_, _, _| {
                    let _ = mcp_core::engine::platform::open_folder(std::path::Path::new(&folder));
                }));

                let entity_nx = app_entity.clone();
                let nx_title = cm_nexus_title.clone();
                menu = menu.item(PopupMenuItem::new("Buscar en Nexus Mods").on_click(
                    move |_, window, cx| {
                        entity_nx.update(cx, |app, cx| {
                            app.open_nexus_mods(Some(nx_title.clone()), window, cx);
                        });
                    },
                ));

                let entity_copy = app_entity.clone();
                let copy_name = cm_name.clone();
                menu = menu.item(PopupMenuItem::new("Copiar nombre del mod").on_click(
                    move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_name.clone()));
                        entity_copy.update(cx, |app, cx| {
                            app.notify_user("success", format!("Nombre copiado: {copy_name}"), window, cx);
                        });
                    },
                ));

                menu = menu.separator();
                let entity_del = app_entity.clone();
                let dc = cm_cat.clone();
                let dn = cm_name.clone();
                menu.item(PopupMenuItem::new("Eliminar").on_click(move |_, _, cx| {
                    entity_del.update(cx, |app, cx| {
                        app.request_delete_mods(vec![(dc.clone(), dn.clone())], cx);
                    });
                }))
            })
            // Cover thumbnail container (uniform 16:9 height)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(cover_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .bg(self.palette.bg_secondary)
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .child(cover_element)
                    .when(show_checkbox, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("chk-wrap-{key}")))
                                .absolute()
                                .top_2()
                                .left_2()
                                .p(px(2.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(self.palette.accent.opacity(0.75))
                                .bg(rgba(0x00000099))
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    Checkbox::new(SharedString::from(format!("chk-{key}")))
                                        .checked(is_selected)
                                        .on_click(cx.listener(move |this, checked, _, cx| {
                                            if *checked {
                                                this.selected_mod_keys.insert(key_check.clone());
                                            } else {
                                                this.selected_mod_keys.remove(&key_check);
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .when(!exceptions.is_empty(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_2()
                                .right_2()
                                .flex()
                                .flex_col()
                                .items_end()
                                .gap_1()
                                .children(exceptions.iter().map(|ex| {
                                    let (bg, fg): (Hsla, Hsla) = match ex {
                                        ModExceptionState::Incomplete => {
                                            (self.palette.danger, rgb(0xffffff).into())
                                        }
                                        ModExceptionState::Conflict => {
                                            (self.palette.warning, rgb(0x0f1015).into())
                                        }
                                        ModExceptionState::ExternallyModified => {
                                            (self.palette.accent, self.palette.accent_fg)
                                        }
                                    };
                                    div()
                                        .px_1p5()
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(bg)
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(fg)
                                        .child(ex.label())
                                })),
                        )
                    }),
            )
            // Card Footer
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(self.palette.bg_card)
                    .p_3()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .id(SharedString::from(format!("title-{key}")))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .tooltip(move |window, cx| {
                                Tooltip::new(full_name_tooltip.clone()).build(window, cx)
                            })
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.colors.foreground)
                                    .line_clamp(2)
                                    .child(display_title),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_wrap()
                                    .when_some(tech_tag, |d, tag| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(self.palette.bg_secondary)
                                                .border_1()
                                                .border_color(theme.colors.border)
                                                .font_family(mono_font.clone())
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(tag),
                                        )
                                    })
                                    .child({
                                        let has_update = item
                                            .nexus_latest_version
                                            .as_deref()
                                            .is_some_and(|rv| {
                                                mcp_core::engine::nexus::is_version_newer(
                                                    item.nexus_version.as_deref(),
                                                    rv,
                                                )
                                            });
                                        let (lbl, bg, fg): (&'static str, Hsla, Hsla) = if has_update {
                                            ("Actualización", self.palette.warning, rgb(0x0f1015).into())
                                        } else if item.nexus_mod_id.is_some() {
                                            ("Actualizado", self.palette.emerald.opacity(0.22), self.palette.emerald)
                                        } else if item.is_adopted {
                                            ("Adoptado", self.palette.bg_secondary, theme.colors.muted_foreground)
                                        } else {
                                            ("Local", self.palette.bg_secondary, theme.colors.muted_foreground)
                                        };
                                        div()
                                            .px_1p5()
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(bg)
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child(lbl)
                                    })
                                    .when(item.components.len() >= 2, |d| {
                                        let active_pkgs = item.components.iter().filter(|c| c.is_active).count();
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(self.palette.bg_secondary)
                                                .border_1()
                                                .border_color(theme.colors.border)
                                                .font_family(mono_font.clone())
                                                .text_xs()
                                                .text_color(theme.colors.muted_foreground)
                                                .child(format!("{active_pkgs}/{} paq.", item.components.len())),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child({
                                let cat_tip = cat_label.clone();
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("cat-chip-{key}")))
                                            .max_w_full()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .px_1p5()
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(theme.colors.secondary)
                                            .border_1()
                                            .border_color(theme.colors.border)
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(cat_tip.clone()).build(window, cx)
                                            })
                                            .child(
                                                div()
                                                    .w(px(6.0))
                                                    .h(px(6.0))
                                                    .flex_shrink_0()
                                                    .rounded(px(999.0))
                                                    .bg(cat_color),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(theme.colors.foreground)
                                                    .truncate()
                                                    .child(cat_label),
                                            ),
                                    )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format_size(item.size_bytes)),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("sw-wrap-{key}")))
                                            .on_click(|_, _, cx| cx.stop_propagation())
                                            .child(
                                                Switch::new(SharedString::from(format!(
                                                    "sw-{key}"
                                                )))
                                                .checked(is_active)
                                                .disabled(item.is_orphaned)
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.toggle_mod_active(
                                                        cat_toggle.clone(),
                                                        name_toggle.clone(),
                                                        is_active,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            ),
                                    ),
                            ),
                    ),
            )
    }

    fn render_dense_list(
        &mut self,
        mods: &[ModItem],
        categories: &[GameCategory],
        exceptions_map: &HashMap<String, Vec<ModExceptionState>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mods_owned = mods.to_vec();
        let categories_owned = categories.to_vec();
        let exceptions_owned = exceptions_map.clone();
        let row_h = (42.0 * self.ui_scale).round();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p_4()
            .gap_1()
            .child(
                div()
                    .px_3()
                    .py_1p5()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_semibold()
                    .text_color(theme.colors.muted_foreground)
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .child(div().w(px(28.0)))
                    .child(div().flex_1().child("Nombre"))
                    .child(div().w(px(130.0)).child("Categoría"))
                    .child(div().w(px(84.0)).child("Tamaño"))
                    .child(div().w(px(130.0)).child("Estado"))
                    .child(div().w(px(64.0)).child("Activo")),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .vertical_scrollbar(&self.list_scroll_handle)
                    .child(
                        uniform_list(
                            "library-list-scroll",
                            mods_owned.len(),
                            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                                let theme = cx.theme().clone();
                                let mono_font = theme.mono_font_family.clone();
                                let selected_count = this.selected_mod_keys.len();
                                let app_entity = cx.entity().clone();

                                range
                                    .map(|idx| {
                                        let item = mods_owned[idx].clone();
                                        let key = mod_key(&item.category, &item.name);
                                        let is_selected = this.selected_mod_keys.contains(&key);
                                        let is_active = this.is_mod_active(&item);
                                        let is_hovered =
                                            this.hovered_mod_key.as_deref() == Some(key.as_str());
                                        let is_focused =
                                            this.focused_mod_key.as_deref() == Some(key.as_str());
                                        let is_inspected = this
                                            .inspected_mod
                                            .as_ref()
                                            .is_some_and(|(c, n)| {
                                                c == &item.category && n == &item.name
                                            });
                                        let show_chk = should_show_card_checkbox(
                                            is_hovered || is_focused,
                                            is_selected,
                                            selected_count,
                                        );
                                        let exceptions = exceptions_owned
                                            .get(&key)
                                            .map(|v| v.as_slice())
                                            .unwrap_or(&[]);
                                        let cat_color = category_color(
                                            &item.category,
                                            &categories_owned,
                                            &this.palette,
                                        );
                                        let (display_title, tech_tag) =
                                            split_mod_title_and_tech_tag(&item.name);
                                        let cat_label = categories_owned
                                            .iter()
                                            .find(|c| c.id == item.category)
                                            .map(|c| c.label.clone())
                                            .unwrap_or_else(|| item.category.clone());

                                        let cat_open = item.category.clone();
                                        let name_open = item.name.clone();
                                        let cat_toggle = item.category.clone();
                                        let name_toggle = item.name.clone();
                                        let key_chk = key.clone();
                                        let key_hover = key.clone();
                                        let key_focus = key.clone();

                                        let entity_cm = app_entity.clone();
                                        let cm_cat = item.category.clone();
                                        let cm_name = item.name.clone();
                                        let cm_path = item.path.clone();
                                        let cm_nexus_title = display_title.clone();

                                        let (status_label, status_color) =
                                            if let Some(first_ex) = exceptions.first() {
                                                let col = match first_ex {
                                                    ModExceptionState::Incomplete => {
                                                        this.palette.danger
                                                    }
                                                    ModExceptionState::Conflict => {
                                                        this.palette.warning
                                                    }
                                                    ModExceptionState::ExternallyModified => {
                                                        this.palette.accent
                                                    }
                                                };
                                                (first_ex.label(), col)
                                            } else if is_active {
                                                ("Desplegado", this.palette.emerald)
                                            } else {
                                                ("Inactivo", theme.colors.muted_foreground)
                                            };

                                        div()
                                            .id(SharedString::from(format!("row-{key}")))
                                            .cursor_pointer()
                                            .h(px(row_h))
                                            .px_3()
                                            .rounded(px(6.0))
                                            .flex()
                                            .items_center()
                                            .bg(if is_inspected || is_focused {
                                                theme.colors.list_active
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .border_1()
                                            .border_color(if is_focused || is_inspected {
                                                this.palette.accent.opacity(0.65)
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .when(is_active, |d| {
                                                d.border_l_3().border_color(this.palette.emerald)
                                            })
                                            .hover(|s| s.bg(theme.colors.list_hover))
                                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                                if *hovered {
                                                    if this.hovered_mod_key.as_deref()
                                                        != Some(key_hover.as_str())
                                                    {
                                                        this.hovered_mod_key =
                                                            Some(key_hover.clone());
                                                        cx.notify();
                                                    }
                                                } else if this.hovered_mod_key.as_deref()
                                                    == Some(key_hover.as_str())
                                                {
                                                    this.hovered_mod_key = None;
                                                    cx.notify();
                                                }
                                            }))
                                            .on_click(cx.listener(
                                                move |this, _ev: &ClickEvent, window, cx| {
                                                    this.focused_mod_key = Some(key_focus.clone());
                                                    this.inspect_mod(
                                                        cat_open.clone(),
                                                        name_open.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                },
                                            ))
                                            .context_menu(move |mut menu, _, _| {
                                                let e1 = entity_cm.clone();
                                                let c1 = cm_cat.clone();
                                                let n1 = cm_name.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new(if is_active {
                                                        "Desactivar"
                                                    } else {
                                                        "Activar"
                                                    })
                                                    .on_click(move |_, window, cx| {
                                                        e1.update(cx, |app, cx| {
                                                            app.toggle_mod_active(
                                                                c1.clone(),
                                                                n1.clone(),
                                                                is_active,
                                                                window,
                                                                cx,
                                                            );
                                                        });
                                                    }),
                                                );
                                                let e2 = entity_cm.clone();
                                                let c2 = cm_cat.clone();
                                                let n2 = cm_name.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new("Inspeccionar").on_click(
                                                        move |_, window, cx| {
                                                            e2.update(cx, |app, cx| {
                                                                app.inspect_mod(
                                                                    c2.clone(),
                                                                    n2.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            });
                                                        },
                                                    ),
                                                );
                                                let entity_copy = entity_cm.clone();
                                                let copy_name = cm_name.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new("Copiar nombre del mod").on_click(
                                                        move |_, window, cx| {
                                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                                copy_name.clone(),
                                                            ));
                                                            entity_copy.update(cx, |app, cx| {
                                                                app.notify_user(
                                                                    "success",
                                                                    format!("Nombre copiado: {copy_name}"),
                                                                    window,
                                                                    cx,
                                                                );
                                                            });
                                                        },
                                                    ),
                                                );
                                                let folder = cm_path.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new("Abrir carpeta").on_click(
                                                        move |_, _, _| {
                                                            let _ =
                                                                mcp_core::engine::platform::open_folder(
                                                                    std::path::Path::new(&folder),
                                                                );
                                                        },
                                                    ),
                                                );
                                                let e_nx = entity_cm.clone();
                                                let nx_title = cm_nexus_title.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new("Buscar en Nexus Mods")
                                                        .on_click(move |_, window, cx| {
                                                            e_nx.update(cx, |app, cx| {
                                                                app.open_nexus_mods(
                                                                    Some(nx_title.clone()),
                                                                    window,
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                );
                                                menu = menu.separator();
                                                let e3 = entity_cm.clone();
                                                let c3 = cm_cat.clone();
                                                let n3 = cm_name.clone();
                                                menu.item(PopupMenuItem::new("Eliminar").on_click(
                                                    move |_, _, cx| {
                                                        e3.update(cx, |app, cx| {
                                                            app.request_delete_mods(
                                                                vec![(c3.clone(), n3.clone())],
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                ))
                                            })
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "rchk-wrap-{key}"
                                                    )))
                                                    .w(px(28.0))
                                                    .on_click(|_, _, cx| cx.stop_propagation())
                                                    .when(show_chk, |d| {
                                                        d.child(
                                                            Checkbox::new(SharedString::from(
                                                                format!("rchk-{key}"),
                                                            ))
                                                            .checked(is_selected)
                                                            .on_click(cx.listener(
                                                                move |this, checked, _, cx| {
                                                                    if *checked {
                                                                        this.selected_mod_keys
                                                                            .insert(key_chk.clone());
                                                                    } else {
                                                                        this.selected_mod_keys
                                                                            .remove(&key_chk);
                                                                    }
                                                                    cx.notify();
                                                                },
                                                            )),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .pr_2()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_medium()
                                                            .truncate()
                                                            .child(display_title),
                                                    )
                                                    .when_some(tech_tag, |d, tag| {
                                                        d.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(this.palette.bg_secondary)
                                                                .font_family(mono_font.clone())
                                                                .text_xs()
                                                                .text_color(
                                                                    theme.colors.muted_foreground,
                                                                )
                                                                .child(tag),
                                                        )
                                                    })
                                                    .child({
                                                        let has_update = item
                                                            .nexus_latest_version
                                                            .as_deref()
                                                            .is_some_and(|rv| {
                                                                mcp_core::engine::nexus::is_version_newer(
                                                                    item.nexus_version.as_deref(),
                                                                    rv,
                                                                )
                                                            });
                                                        let (lbl, bg, fg): (&'static str, Hsla, Hsla) = if has_update {
                                                            ("Actualización", this.palette.warning, rgb(0x0f1015).into())
                                                        } else if item.nexus_mod_id.is_some() {
                                                            ("Actualizado", this.palette.emerald.opacity(0.22), this.palette.emerald)
                                                        } else if item.is_adopted {
                                                            ("Adoptado", this.palette.bg_secondary, theme.colors.muted_foreground)
                                                        } else {
                                                            ("Local", this.palette.bg_secondary, theme.colors.muted_foreground)
                                                        };
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(bg)
                                                            .text_xs()
                                                            .font_semibold()
                                                            .text_color(fg)
                                                            .child(lbl)
                                                    })
                                                    .when(item.components.len() >= 2, |d| {
                                                        let active_pkgs = item.components.iter().filter(|c| c.is_active).count();
                                                        d.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(this.palette.bg_secondary)
                                                                .font_family(mono_font.clone())
                                                                .text_xs()
                                                                .text_color(theme.colors.muted_foreground)
                                                                .child(format!("{active_pkgs}/{} paq.", item.components.len())),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .w(px(130.0))
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .w(px(6.0))
                                                            .h(px(6.0))
                                                            .flex_shrink_0()
                                                            .rounded(px(999.0))
                                                            .bg(cat_color),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(
                                                                theme.colors.muted_foreground,
                                                            )
                                                            .truncate()
                                                            .child(cat_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w(px(84.0))
                                                    .text_xs()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child(format_size(item.size_bytes)),
                                            )
                                            .child(
                                                div()
                                                    .w(px(130.0))
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(status_color)
                                                    .truncate()
                                                    .child(status_label),
                                            )
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "rsw-wrap-{key}"
                                                    )))
                                                    .w(px(64.0))
                                                    .on_click(|_, _, cx| cx.stop_propagation())
                                                    .child(
                                                        Switch::new(SharedString::from(format!(
                                                            "rsw-{key}"
                                                        )))
                                                        .checked(is_active)
                                                        .disabled(item.is_orphaned)
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.toggle_mod_active(
                                                                    cat_toggle.clone(),
                                                                    name_toggle.clone(),
                                                                    is_active,
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                    ),
                                            )
                                            .into_any_element()
                                    })
                                    .collect()
                            }),
                        )
                        .track_scroll(&self.list_scroll_handle)
                        .size_full(),
                    ),
            )
    }
}
