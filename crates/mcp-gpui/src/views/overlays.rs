use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::adoption::UntrackedModGroup;
use mcp_core::engine::detector::ModProposal;
use mcp_core::engine::installer::ActivationPreview;
use mcp_core::engine::steam_detector::SteamGameDetected;
use mcp_core::NewCustomGamePayload;

use crate::state::library::plural;
use crate::views::app::{ActiveOverlay, ModControlerApp};

#[derive(Clone, Debug)]
pub struct ActivationQueueItem {
    pub category: String,
    pub mod_name: String,
    pub preview: ActivationPreview,
}

#[derive(Clone, Debug)]
pub struct ImportReviewState {
    pub proposals: Vec<ModProposal>,
    pub current_idx: usize,
    pub selected_category: String,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GameSelectorTab {
    #[default]
    MyGames,
    SteamImport,
    AddCustom,
}

#[derive(Clone, Debug)]
pub struct GameSelectorState {
    pub active_tab: GameSelectorTab,
    pub steam_scanning: bool,
    pub steam_importing: bool,
    pub steam_games: Vec<SteamGameDetected>,
    pub last_import_notice: Option<(String, String)>,
}

impl ModControlerApp {
    pub fn render_active_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let overlay = self.active_overlay.clone()?;
        let content: AnyElement = match overlay {
            ActiveOverlay::ConfirmReset => self.render_confirm_reset_modal(cx).into_any_element(),
            ActiveOverlay::ConfirmDelete => self.render_confirm_delete_modal(cx).into_any_element(),
            ActiveOverlay::GameSelector => self.render_game_selector_modal(cx).into_any_element(),
            ActiveOverlay::Import => self.render_import_modal(cx).into_any_element(),
            ActiveOverlay::ActivationReview => {
                self.render_activation_review_modal(cx).into_any_element()
            }
            ActiveOverlay::UntrackedAdoption => {
                self.render_untracked_adoption_modal(cx).into_any_element()
            }
            ActiveOverlay::RepairSummary => self.render_repair_summary_modal(cx).into_any_element(),
            ActiveOverlay::NxmPrompt => self.render_nxm_prompt_modal(cx).into_any_element(),
        };
        let _ = window;

        Some(
            div()
                .id("modal-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x00000099))
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.active_overlay = None;
                    this.pending_delete.clear();
                    cx.notify();
                }))
                .child(content)
                .into_any_element(),
        )
    }

    fn render_confirm_delete_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let count = self.pending_delete.len();
        let title = if count == 1 {
            "Confirmar eliminación de mod".to_string()
        } else {
            format!("Eliminar {}", plural(count, "mod", "mods"))
        };
        let detail = if count == 1 {
            let (cat, name) = &self.pending_delete[0];
            format!("Se eliminará '{name}' ({cat}) de tu biblioteca y del juego si está activo.")
        } else {
            format!(
                "Se eliminarán {} seleccionados del catálogo y de sus carpetas temporales si están activos.",
                plural(count, "mod", "mods")
            )
        };

        div()
            .id("confirm-delete-card")
            .w(px(440.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.danger.opacity(0.55))
            .flex()
            .flex_col()
            .gap_3()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        gpui_kit::component::Icon::new(IconName::Trash)
                            .size_5()
                            .text_color(self.palette.danger),
                    )
                    .child(div().text_lg().font_semibold().child(title)),
            )
            .child(
                div()
                    .text_base()
                    .text_color(theme.colors.muted_foreground)
                    .child(detail),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .pt_2()
                    .child(
                        Button::new("cancel-delete-btn")
                            .small()
                            .outline()
                            .label("Cancelar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                this.pending_delete.clear();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("confirm-delete-btn")
                            .small()
                            .danger()
                            .icon(IconName::Trash)
                            .label("Eliminar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_delete_pending(window, cx);
                            })),
                    ),
            )
    }

    fn render_confirm_reset_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let game_name = self
            .active_game()
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "el juego actual".to_string());

        div()
            .id("confirm-reset-card")
            .w(px(460.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.danger.opacity(0.55))
            .flex()
            .flex_col()
            .gap_3()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        gpui_kit::component::Icon::new(IconName::ShieldAlert)
                            .size_5()
                            .text_color(self.palette.danger),
                    )
                    .child(div().text_lg().font_semibold().child("Confirmar Safe Vanilla Reset")),
            )
            .child(
                div()
                    .text_base()
                    .text_color(theme.colors.muted_foreground)
                    .child(format!(
                        "Se retirarán todos los archivos inyectados por Mod Controler Pro en {game_name}, dejando intactos los archivos originales del juego y tu biblioteca aislada."
                    )),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .pt_2()
                    .child(
                        Button::new("cancel-reset-btn")
                            .small()
                            .outline()
                            .label("Cancelar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("confirm-reset-btn")
                            .small()
                            .danger()
                            .icon(IconName::RotateCcw)
                            .label("Ejecutar Safe Vanilla Reset")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.execute_safe_vanilla_reset(window, cx);
                            })),
                    ),
            )
    }

    fn render_game_selector_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let state = self.game_selector_state.clone();
        let mut games = self.games.clone();
        games.sort_by(|a, b| {
            b.is_installed
                .cmp(&a.is_installed)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let total_games = games.len();
        let active_id = self.active_game_id.clone();

        let pending_steam_count = state
            .steam_games
            .iter()
            .filter(|sg| sg.matched_profile_id.is_none())
            .count();
        let steam_tab_label = if state.steam_scanning {
            "Importar de Steam (...)".to_string()
        } else if pending_steam_count > 0 {
            format!("Importar de Steam ({pending_steam_count} nuevos)")
        } else if !state.steam_games.is_empty() {
            format!("Importar de Steam ({})", state.steam_games.len())
        } else {
            "Importar de Steam".to_string()
        };

        div()
            .id("game-selector-card")
            .w(px(780.0))
            .max_h(px(640.0))
            .p_5()
            .rounded(px(8.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(theme.colors.border)
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .on_click(|_, _, cx| cx.stop_propagation())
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
                            .child(
                                gpui_kit::component::Icon::new(IconName::Gamepad2)
                                    .size_5()
                                    .text_color(self.palette.accent),
                            )
                            .child(div().text_lg().font_semibold().child("Selector de Juegos & Steam")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("gs-tab-my-games")
                                    .small()
                                    .when(state.active_tab == GameSelectorTab::MyGames, |b| b.primary())
                                    .when(state.active_tab != GameSelectorTab::MyGames, |b| b.outline())
                                    .label(format!("Mis juegos ({total_games})"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.game_selector_state.active_tab = GameSelectorTab::MyGames;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("gs-tab-steam")
                                    .small()
                                    .when(state.active_tab == GameSelectorTab::SteamImport, |b| b.primary())
                                    .when(state.active_tab != GameSelectorTab::SteamImport, |b| b.outline())
                                    .icon(IconName::Download)
                                    .label(steam_tab_label)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.game_selector_state.active_tab =
                                            GameSelectorTab::SteamImport;
                                        if this.game_selector_state.steam_games.is_empty()
                                            && !this.game_selector_state.steam_scanning
                                        {
                                            this.scan_steam_games_internal(None, false, window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("gs-tab-custom")
                                    .small()
                                    .when(state.active_tab == GameSelectorTab::AddCustom, |b| b.primary())
                                    .when(state.active_tab != GameSelectorTab::AddCustom, |b| b.outline())
                                    .icon(IconName::Plus)
                                    .label("Manual")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.game_selector_state.active_tab =
                                            GameSelectorTab::AddCustom;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("gs-close")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::X)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_overlay = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(match state.active_tab {
                GameSelectorTab::AddCustom => div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(self.render_add_custom_game_form(cx))
                    .into_any_element(),
                GameSelectorTab::MyGames => div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(
                        div().flex().flex_wrap().gap_2p5().children(
                            games.into_iter().enumerate().map(|(idx, g)| {
                                let is_active = active_id.as_deref() == Some(g.id.as_str());
                                let g_id = g.id.clone();
                                let rm_id = g.id.clone();
                                let can_remove = total_games > 1;
                                let g_thumb = self.render_game_thumbnail(&g, 46.0, true, 6.0, cx);
                                let source_badge = if let Some(app_id) = g.steam_app_id {
                                    if self
                                        .active_proton_prefix
                                        .as_ref()
                                        .is_some_and(|p| p.app_id == u64::from(app_id))
                                    {
                                        "Proton"
                                    } else {
                                        "Steam"
                                    }
                                } else {
                                    "Manual"
                                };
                                div()
                                    .id(SharedString::from(format!("gs-game-{idx}")))
                                    .cursor_pointer()
                                    .w(px(350.0))
                                    .p_3()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(if is_active {
                                        self.palette.accent
                                    } else {
                                        theme.colors.border
                                    })
                                    .bg(self.palette.bg_card)
                                    .hover(|s| s.border_color(self.palette.accent.opacity(0.7)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.active_overlay = None;
                                        this.select_game(g_id.clone(), window, cx);
                                    }))
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(g_thumb)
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
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_base()
                                                            .font_semibold()
                                                            .truncate()
                                                            .child(g.name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(
                                                                div()
                                                                    .px_1p5()
                                                                    .py(px(1.0))
                                                                    .rounded(px(4.0))
                                                                    .bg(self.palette.accent.opacity(0.14))
                                                                    .text_xs()
                                                                    .text_color(self.palette.accent)
                                                                    .child(source_badge),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(if g.is_installed {
                                                                        self.palette.emerald
                                                                    } else {
                                                                        theme.colors.muted_foreground
                                                                    })
                                                                    .child(if g.is_installed {
                                                                        "Instalado"
                                                                    } else {
                                                                        "Sin ruta"
                                                                    }),
                                                            )
                                                            .when(can_remove, |r| {
                                                                r.child(
                                                                    Button::new(SharedString::from(format!(
                                                                        "rm-prof-{idx}"
                                                                    )))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .icon(IconName::Trash)
                                                                    .tooltip("Quitar perfil de la lista")
                                                                    .on_click(cx.listener(
                                                                        move |this, _, window, cx| {
                                                                            cx.stop_propagation();
                                                                            this.remove_game_profile(
                                                                                rm_id.clone(),
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    )),
                                                                )
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .truncate()
                                                    .text_color(theme.colors.muted_foreground)
                                                    .child(if g.game_path.is_empty() {
                                                        "Selecciona su carpeta en Configuración".to_string()
                                                    } else {
                                                        g.game_path.clone()
                                                    }),
                                            ),
                                    )
                            }),
                        ),
                    )
                    .into_any_element(),
                GameSelectorTab::SteamImport => {
                    let steam_q = self.steam_search_input.read(cx).value().trim().to_lowercase();
                    let mut filtered: Vec<SteamGameDetected> = state
                        .steam_games
                        .into_iter()
                        .filter(|sg| {
                            steam_q.is_empty()
                                || sg.name.to_lowercase().contains(&steam_q)
                                || sg.path.to_lowercase().contains(&steam_q)
                        })
                        .collect();
                    filtered.sort_by(|a, b| {
                        a.matched_profile_id
                            .is_some()
                            .cmp(&b.matched_profile_id.is_some())
                            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });

                    let pending_batch: Vec<(String, String, u64)> = filtered
                        .iter()
                        .filter(|sg| sg.matched_profile_id.is_none())
                        .map(|sg| (sg.name.clone(), sg.path.clone(), sg.app_id))
                        .collect();
                    let pending_batch_count = pending_batch.len();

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
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    div().flex_1().min_w(px(200.0)).child(
                                        Input::new(&self.steam_search_input)
                                            .small()
                                            .prefix(
                                                Icon::new(IconName::Search)
                                                    .size(px(14.0))
                                                    .text_color(theme.colors.muted_foreground),
                                            )
                                            .cleanable(true),
                                    ),
                                )
                                .child(
                                    Button::new("gs-scan-steam")
                                        .small()
                                        .outline()
                                        .disabled(state.steam_scanning || state.steam_importing)
                                        .icon(IconName::RefreshCw)
                                        .label(if state.steam_scanning {
                                            "Escaneando..."
                                        } else {
                                            "Re-escanear"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.scan_steam_games(None, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("gs-pick-steam")
                                        .small()
                                        .outline()
                                        .disabled(state.steam_scanning || state.steam_importing)
                                        .icon(IconName::FolderOpen)
                                        .label("Otra carpeta...")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.pick_steam_and_scan(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("gs-import-all-steam")
                                        .small()
                                        .primary()
                                        .disabled(
                                            pending_batch_count == 0
                                                || state.steam_importing
                                                || state.steam_scanning,
                                        )
                                        .icon(IconName::Download)
                                        .label(if state.steam_importing {
                                            "Importando...".to_string()
                                        } else {
                                            format!("Importar nuevos ({pending_batch_count})")
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.import_all_steam_games(
                                                pending_batch.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .when_some(state.last_import_notice.clone(), |d, (notice_gid, notice_msg)| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(self.palette.emerald.opacity(0.45))
                                    .bg(self.palette.emerald.opacity(0.12))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                Icon::new(IconName::Check)
                                                    .size_4()
                                                    .text_color(self.palette.emerald),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .truncate()
                                                    .child(notice_msg),
                                            ),
                                    )
                                    .child(
                                        Button::new("gs-open-last-imported")
                                            .xsmall()
                                            .outline()
                                            .label("Abrir juego")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.active_overlay = None;
                                                this.select_game(notice_gid.clone(), window, cx);
                                            })),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .when(state.steam_scanning && filtered.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .p_6()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("Buscando bibliotecas de Steam instaladas..."),
                                    )
                                })
                                .when(!state.steam_scanning && filtered.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .p_6()
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(theme.colors.border)
                                            .bg(self.palette.bg_secondary)
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child("No se encontraron juegos de Steam que coincidan. Usa «Otra carpeta...» si tu biblioteca está en otra unidad."),
                                    )
                                })
                                .children(filtered.into_iter().enumerate().map(|(s_idx, sg)| {
                                    let matched = sg.matched_profile_id.clone();
                                    let sg_name = sg.name.clone();
                                    let sg_path = sg.path.clone();
                                    let sg_app = sg.app_id;

                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .px_3()
                                        .py_2()
                                        .rounded(px(6.0))
                                        .border_1()
                                        .border_color(theme.colors.border)
                                        .bg(self.palette.bg_secondary)
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_semibold()
                                                        .truncate()
                                                        .child(sg.name),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .truncate()
                                                        .text_color(theme.colors.muted_foreground)
                                                        .child(sg.path),
                                                ),
                                        )
                                        .child(if let Some(pid) = matched {
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .px_1p5()
                                                        .py(px(1.5))
                                                        .rounded(px(4.0))
                                                        .bg(self.palette.emerald.opacity(0.16))
                                                        .text_xs()
                                                        .font_semibold()
                                                        .text_color(self.palette.emerald)
                                                        .child("En biblioteca"),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "sg-use-{s_idx}"
                                                    )))
                                                    .xsmall()
                                                    .outline()
                                                    .label("Abrir")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.active_overlay = None;
                                                            this.select_game(
                                                                pid.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                                .into_any_element()
                                        } else {
                                            Button::new(SharedString::from(format!(
                                                "sg-add-{s_idx}"
                                            )))
                                            .xsmall()
                                            .primary()
                                            .disabled(state.steam_importing)
                                            .icon(IconName::Plus)
                                            .label("Importar")
                                            .on_click(cx.listener(
                                                move |this, _, window, cx| {
                                                    this.add_steam_game_as_profile(
                                                        sg_name.clone(),
                                                        sg_path.clone(),
                                                        sg_app,
                                                        window,
                                                        cx,
                                                    );
                                                },
                                            ))
                                            .into_any_element()
                                        })
                                })),
                        )
                        .into_any_element()
                }
            })
    }

    fn render_add_custom_game_form(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        div()
            .p_4()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.colors.border)
            .bg(self.palette.bg_card)
            .flex()
            .flex_col()
            .gap_2p5()
            .child(div().text_sm().font_semibold().child("Nuevo perfil de juego personalizado"))
            .child(Input::new(&self.custom_name_input).small())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.custom_path_input).small()))
                    .child(
                        Button::new("custom-pick-dir")
                            .small()
                            .outline()
                            .icon(IconName::FolderOpen)
                            .label("Elegir carpeta")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_custom_game_dir(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.custom_exe_input).small()))
                    .child(div().flex_1().child(Input::new(&self.custom_mod_folder_input).small())),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("custom-game-cancel")
                            .small()
                            .outline()
                            .label("Volver")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.game_selector_state.active_tab = GameSelectorTab::MyGames;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("custom-game-save")
                            .small()
                            .primary()
                            .icon(IconName::Check)
                            .label("Crear perfil")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_custom_game(window, cx);
                            })),
                    ),
            )
    }

    fn render_import_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(state) = self.import_review.clone() else {
            return div().into_any_element();
        };
        let Some(proposal) = state.proposals.get(state.current_idx).cloned() else {
            return div().into_any_element();
        };

        let categories = self
            .active_game()
            .map(|g| g.categories.clone())
            .unwrap_or_default();

        div()
            .id("import-modal-card")
            .w(px(620.0))
            .max_h(px(580.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.accent.opacity(0.45))
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div().text_base().font_semibold().child(format!(
                            "Importar mod ({}/{})",
                            state.current_idx + 1,
                            state.proposals.len()
                        )),
                    )
                    .child(
                        Button::new("import-close")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.import_review = None;
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Nombre en biblioteca:"),
                    )
                    .child(Input::new(&self.import_name_input).small()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("Categoría destino:"),
                    )
                    .child(
                        div().flex().flex_wrap().gap_1p5().children(categories.into_iter().map(
                            |cat| {
                                let selected = state.selected_category == cat.id;
                                let cid = cat.id.clone();
                                Button::new(SharedString::from(format!("imp-cat-{}", cat.id)))
                                    .xsmall()
                                    .when(selected, |b| b.primary())
                                    .when(!selected, |b| b.outline())
                                    .label(cat.label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(ref mut rev) = this.import_review {
                                            rev.selected_category = cid.clone();
                                        }
                                        cx.notify();
                                    }))
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.colors.muted_foreground)
                    .child(format!(
                        "{} {} • Confianza {:.0}% • {}",
                        plural(proposal.total_files, "archivo", "archivos"),
                        if proposal.total_files == 1 { "detectado" } else { "detectados" },
                        proposal.confidence * 100.0,
                        if proposal.is_flat_structure {
                            "Estructura plana"
                        } else {
                            "Con subcarpetas"
                        }
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_2()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(theme.colors.background)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(proposal.file_mappings.iter().take(80).map(|m| {
                        div()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child(m.target_relative_path.clone())
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("import-skip")
                            .small()
                            .outline()
                            .disabled(state.busy)
                            .label("Omitir")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.advance_import_proposal(window, cx);
                            })),
                    )
                    .child(
                        Button::new("import-confirm")
                            .small()
                            .primary()
                            .disabled(state.busy)
                            .icon(IconName::Download)
                            .label(if state.busy {
                                "Importando..."
                            } else {
                                "Importar a biblioteca"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_current_import_proposal(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_activation_review_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let queue = self.activation_queue.clone();
        let blocked = queue.iter().any(|q| q.preview.blocked);

        div()
            .id("activation-review-card")
            .w(px(640.0))
            .max_h(px(580.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.accent.opacity(0.45))
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(format!("Previsualización de despliegue ({} mods)", queue.len())),
                    )
                    .child(
                        Button::new("act-close")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    ),
            )
            .when(blocked, |this| {
                this.child(
                    div()
                        .p_2p5()
                        .rounded(px(6.0))
                        .bg(self.palette.danger.opacity(0.14))
                        .border_1()
                        .border_color(self.palette.danger.opacity(0.45))
                        .text_sm()
                        .text_color(self.palette.danger)
                        .child("Hay conflictos o archivos bloqueados en la cola; revisa antes de aplicar."),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .children(queue.into_iter().map(|entry| {
                        div()
                            .p_3()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(theme.colors.border)
                            .bg(self.palette.bg_card)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .child(format!("{} [{}]", entry.mod_name, entry.category)),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(format!("{} archivos", entry.preview.files.len())),
                                    ),
                            )
                            .children(entry.preview.files.into_iter().take(12).map(|f| {
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(f.path)
                                    .child(f.action)
                            }))
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("act-cancel")
                            .small()
                            .outline()
                            .label("Cancelar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("act-confirm")
                            .small()
                            .primary()
                            .disabled(blocked || self.activation_busy)
                            .icon(IconName::Play)
                            .label(if self.activation_busy {
                                "Activando..."
                            } else {
                                "Confirmar activación"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.execute_activation_queue(window, cx);
                            })),
                    ),
            )
    }

    fn render_untracked_adoption_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let groups: Vec<UntrackedModGroup> = self.untracked_groups.clone();
        let selected_count = groups
            .iter()
            .filter(|g| self.selected_untracked_ids.contains(&g.group_id))
            .count();

        div()
            .id("untracked-adoption-card")
            .w(px(620.0))
            .max_h(px(580.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.warning.opacity(0.5))
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(format!("Mods externos detectados ({})", groups.len())),
                    )
                    .child(
                        Button::new("adopt-close")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(groups.iter().map(|g| {
                        let gid = g.group_id.clone();
                        let gid_toggle = g.group_id.clone();
                        let is_checked = self.selected_untracked_ids.contains(&gid);
                        let files_preview = g
                            .files
                            .iter()
                            .take(2)
                            .map(|f| f.file_name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        let subtitle = if files_preview.is_empty() {
                            format!(
                                "{} • {}",
                                g.suggested_category,
                                plural(g.files.len(), "archivo", "archivos")
                            )
                        } else {
                            format!(
                                "{} • {} ({files_preview})",
                                g.suggested_category,
                                plural(g.files.len(), "archivo", "archivos")
                            )
                        };
                        div()
                            .px_3()
                            .py_2()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if is_checked {
                                self.palette.accent.opacity(0.55)
                            } else {
                                theme.colors.border
                            })
                            .bg(self.palette.bg_card)
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                Checkbox::new(SharedString::from(format!("adopt-chk-{gid}")))
                                    .checked(is_checked)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.selected_untracked_ids.remove(&gid_toggle) {
                                            this.selected_untracked_ids.insert(gid_toggle.clone());
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .truncate()
                                            .child(g.suggested_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .truncate()
                                            .child(subtitle),
                                    ),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("adopt-cancel")
                            .small()
                            .outline()
                            .label("Más tarde")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("adopt-all")
                            .small()
                            .primary()
                            .disabled(selected_count == 0)
                            .icon(IconName::ShieldCheck)
                            .label(format!("Adoptar seleccionados ({selected_count})"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.adopt_all_untracked(window, cx);
                            })),
                    ),
            )
    }

    fn render_repair_summary_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(summary) = self.repair_summary.clone() else {
            return div().into_any_element();
        };

        div()
            .id("repair-summary-card")
            .w(px(580.0))
            .max_h(px(540.0))
            .p_5()
            .rounded(px(10.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(theme.colors.border)
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_base().font_semibold().child("Resultado de reparación automática"))
                    .child(
                        Button::new("rep-close")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.colors.muted_foreground)
                    .child(format!(
                        "{} {}, {} con fallos de {} huérfanos.",
                        summary.repaired_count,
                        if summary.repaired_count == 1 { "reparado" } else { "reparados" },
                        summary.failed_count,
                        summary.total_orphans
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(summary.results.into_iter().map(|r| {
                        div()
                            .px_3()
                            .py_2()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if r.success {
                                self.palette.emerald.opacity(0.4)
                            } else {
                                self.palette.danger.opacity(0.4)
                            })
                            .bg(self.palette.bg_card)
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(div().text_xs().font_semibold().child(r.mod_name))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(r.recovered_from),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(r.message),
                            )
                    })),
            )
            .into_any_element()
    }

    fn render_nxm_prompt_modal(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some((link, candidates)) = self.pending_nxm.clone() else {
            return div().into_any_element();
        };
        let web_url = link.nexus_mod_url.clone();
        let game_label = link
            .matched_game_id
            .as_deref()
            .and_then(|id| self.games.iter().find(|g| g.id == id))
            .map(|g| g.name.clone())
            .unwrap_or_else(|| link.game_domain.clone());

        let link_for_install = link.clone();
        let can_direct_nexus = self.nexus_account.is_some() && link.file_id.is_some();
        let target_game_id = link
            .matched_game_id
            .clone()
            .or_else(|| self.active_game_id.clone());

        div()
            .id("nxm-prompt-card")
            .w(px(560.0))
            .p_5()
            .rounded(px(8.0))
            .bg(theme.colors.popover)
            .border_1()
            .border_color(self.palette.accent.opacity(0.6))
            .flex()
            .flex_col()
            .gap_3()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().font_semibold().child("Enlace Nexus Mods (nxm://)"))
                    .child(
                        Button::new("nxm-close")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_overlay = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .p_3()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(self.palette.bg_card)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(format!("{} — Mod #{}", game_label, link.mod_id)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.colors.muted_foreground)
                            .child(
                                link.file_id
                                    .map(|fid| format!("Archivo solicitado #{fid} • {web_url}"))
                                    .unwrap_or_else(|| web_url.clone()),
                            ),
                    ),
            )
            .when(can_direct_nexus && target_game_id.is_some(), |box_div| {
                let gid = target_game_id.clone().unwrap_or_default();
                let nxm_link = link_for_install.clone();
                box_div.child(
                    div()
                        .p_3()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(self.palette.accent.opacity(0.45))
                        .bg(self.palette.accent.opacity(0.1))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .child("Tu cuenta de Nexus está conectada. Puedes descargar e instalar este archivo automáticamente con su portada."),
                        )
                        .child(
                            Button::new("nxm-direct-install-btn")
                                .small()
                                .primary()
                                .icon(IconName::Download)
                                .label("Descargar e instalar")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.nexus_install_nxm_direct(
                                        gid.clone(),
                                        nxm_link.clone(),
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
            })
            .when(!candidates.is_empty(), |box_div| {
                box_div.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(self.palette.emerald)
                                .child("Descargas recientes encontradas en Descargas:"),
                        )
                        .children(candidates.into_iter().take(4).enumerate().map(|(i, path)| {
                            let label = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("archivo")
                                .to_string();
                            let p_str = path.to_string_lossy().into_owned();
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(theme.colors.background)
                                .child(div().text_sm().truncate().child(label))
                                .child(
                                    Button::new(SharedString::from(format!("nxm-import-cand-{i}")))
                                        .small()
                                        .primary()
                                        .label("Importar")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.active_overlay = None;
                                            this.analyze_archive_paths(vec![p_str.clone()], window, cx);
                                        })),
                                )
                        })),
                )
            })
            .child(
                div()
                    .text_sm()
                    .text_color(theme.colors.muted_foreground)
                    .child("Si todavía no descargaste el archivo, ábrelo en Nexus Mods o selecciona o arrastra el .zip/.7z/.rar descargado."),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("nxm-open-browser")
                            .small()
                            .outline()
                            .icon(IconName::ExternalLink)
                            .label("Abrir en Nexus Mods")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Err(e) = mcp_core::engine::platform::open_url(&web_url) {
                                    this.notify_user("error", e.to_string(), window, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new("nxm-pick-file")
                            .small()
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label("Importar archivo...")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.active_overlay = None;
                                this.pick_and_analyze_archives(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    pub fn scan_steam_games(
        &mut self,
        steam_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scan_steam_games_internal(steam_path, true, window, cx);
    }

    pub fn scan_steam_games_internal(
        &mut self,
        steam_path: Option<String>,
        notify_result: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        self.game_selector_state.steam_scanning = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.detect_steam_games_sync(steam_path) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.game_selector_state.steam_scanning = false;
                match res {
                    Ok(games) => {
                        if notify_result {
                            app.notify_user(
                                "info",
                                format!(
                                    "{} {} en Steam.",
                                    plural(games.len(), "juego", "juegos"),
                                    if games.len() == 1 { "encontrado" } else { "encontrados" }
                                ),
                                window,
                                cx,
                            );
                        }
                        app.game_selector_state.steam_games = games;
                    }
                    Err(e) if notify_result => app.notify_user("error", e.to_string(), window, cx),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_steam_and_scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_folder_sync(None) })
                .await;
            if let Some(dir) = picked {
                let _ = this.update_in(cx, |app, window, cx| {
                    app.scan_steam_games(Some(dir), window, cx);
                });
            }
        })
        .detach();
    }

    pub fn add_steam_game_as_profile(
        &mut self,
        name: String,
        path: String,
        app_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.game_selector_state.steam_importing = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.import_steam_game(name, path, app_id).await })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.game_selector_state.steam_importing = false;
                match res {
                    Ok(prof) => {
                        for sg in &mut app.game_selector_state.steam_games {
                            if sg.app_id == app_id {
                                sg.matched_profile_id = Some(prof.id.clone());
                            }
                        }
                        let domain_note = prof
                            .nexus_domain
                            .as_deref()
                            .map(|d| format!(" · Nexus: {d}"))
                            .unwrap_or_default();
                        let msg = format!(
                            "Juego '{}' importado ({:?}{domain_note}).",
                            prof.name, prof.engine
                        );
                        app.game_selector_state.last_import_notice =
                            Some((prof.id.clone(), msg.clone()));
                        app.notify_user("success", msg, window, cx);
                        app.active_game_id = Some(prof.id.clone());
                        app.reload_games_and_refresh(window, cx);
                        app.refresh_game_images(prof.id, false, window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_all_steam_games(
        &mut self,
        batch: Vec<(String, String, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if batch.is_empty() {
            return;
        }
        let core = self.core.clone();
        let rt = self.runtime.clone();
        self.game_selector_state.steam_importing = true;
        self.active_operation = Some(format!("Importando {} juegos de Steam...", batch.len()));
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    rt.block_on(async move { core.import_steam_games_batch(batch).await })
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.game_selector_state.steam_importing = false;
                app.active_operation = None;
                match res {
                    Ok(imported) => {
                        for prof in &imported {
                            if let Some(app_id) = prof.steam_app_id {
                                for sg in &mut app.game_selector_state.steam_games {
                                    if sg.app_id == u64::from(app_id) {
                                        sg.matched_profile_id = Some(prof.id.clone());
                                    }
                                }
                            }
                        }
                        let msg = format!(
                            "{} importados con detección de motor y portadas.",
                            plural(imported.len(), "juego", "juegos")
                        );
                        if let Some(first_prof) = imported.first() {
                            app.game_selector_state.last_import_notice =
                                Some((first_prof.id.clone(), msg.clone()));
                        }
                        app.notify_user("success", msg, window, cx);
                        app.reload_games_and_refresh(window, cx);
                        app.resolve_all_game_images(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_custom_game_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.custom_path_input.clone();
        cx.spawn_in(window, async move |_, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { mcp_core::AppCore::pick_folder_sync(None) })
                .await;
            if let Some(path) = picked {
                let _ = cx.update(|window, cx| {
                    input.update(cx, |s, cx| s.set_value(&path, window, cx));
                });
            }
        })
        .detach();
        let _ = cx;
    }

    pub fn submit_custom_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.custom_name_input.read(cx).value().trim().to_string();
        let game_path = self.custom_path_input.read(cx).value().trim().to_string();
        let exe_name = self.custom_exe_input.read(cx).value().trim().to_string();
        let mod_folder = self.custom_mod_folder_input.read(cx).value().trim().to_string();
        if name.is_empty() || game_path.is_empty() {
            self.notify_user(
                "warning",
                "Indica al menos el nombre del juego y su carpeta.",
                window,
                cx,
            );
            return;
        }
        let payload = NewCustomGamePayload {
            name,
            game_path,
            exe_name,
            mod_folder,
            icon: Some("Gamepad2".to_string()),
            banner_color: None,
            steam_app_id: None,
            nexus_domain: None,
        };
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.add_custom_game_sync(payload) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(prof) => {
                        app.game_selector_state.active_tab = GameSelectorTab::MyGames;
                        app.active_overlay = None;
                        app.active_game_id = Some(prof.id.clone());
                        app.notify_user(
                            "success",
                            format!("Perfil '{}' añadido.", prof.name),
                            window,
                            cx,
                        );
                        app.reload_games_and_refresh(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn remove_game_profile(
        &mut self,
        game_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        let removed_id = game_id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.remove_game_profile_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(true) => {
                        for sg in &mut app.game_selector_state.steam_games {
                            if sg.matched_profile_id.as_deref() == Some(removed_id.as_str()) {
                                sg.matched_profile_id = None;
                            }
                        }
                        app.notify_user("info", "Perfil eliminado.", window, cx);
                        app.reload_games_and_refresh(window, cx);
                    }
                    Ok(false) => {}
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
            });
        })
        .detach();
    }

    pub fn adopt_all_untracked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let group_ids: Vec<String> = self
            .untracked_groups
            .iter()
            .filter(|g| self.selected_untracked_ids.contains(&g.group_id))
            .map(|g| g.group_id.clone())
            .collect();
        if group_ids.is_empty() {
            return;
        }
        let core = self.core.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.adopt_untracked_mods_sync(&game_id, &group_ids) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.active_overlay = None;
                match res {
                    Ok(adopted) => {
                        app.notify_user(
                            "success",
                            format!(
                                "{} {} al catálogo.",
                                plural(adopted.len(), "mod", "mods"),
                                if adopted.len() == 1 { "adoptado" } else { "adoptados" }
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

    pub fn advance_import_proposal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ref mut rev) = self.import_review else {
            return;
        };
        rev.current_idx += 1;
        if rev.current_idx >= rev.proposals.len() {
            self.import_review = None;
            self.active_overlay = None;
            cx.notify();
            return;
        }
        let next = rev.proposals[rev.current_idx].clone();
        rev.selected_category = next.primary_category.clone();
        let input = self.import_name_input.clone();
        input.update(cx, |s, cx| s.set_value(&next.clean_name, window, cx));
        cx.notify();
    }

    pub fn confirm_current_import_proposal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let Some(ref mut rev) = self.import_review else {
            return;
        };
        let Some(mut proposal) = rev.proposals.get(rev.current_idx).cloned() else {
            return;
        };
        let chosen_name = {
            let v = self.import_name_input.read(cx).value().trim().to_string();
            if v.is_empty() {
                proposal.clean_name.clone()
            } else {
                v
            }
        };
        let chosen_cat = rev.selected_category.clone();
        proposal.clean_name = chosen_name;
        proposal.primary_category = chosen_cat;
        rev.busy = true;
        let core = self.core.clone();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.install_proposal_sync(&game_id, proposal) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                if let Some(ref mut rev) = app.import_review {
                    rev.busy = false;
                }
                match res {
                    Ok(res) => {
                        app.notify_user("success", res.message, window, cx);
                        app.advance_import_proposal(window, cx);
                        app.refresh_active_game(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
