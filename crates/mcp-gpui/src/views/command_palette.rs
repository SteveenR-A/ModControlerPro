use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::THEMES;
use crate::views::app::{ActiveOverlay, ModControlerApp, NavTab, SettingsTab};

#[derive(Clone)]
pub enum PaletteCommand {
    SelectGame { id: String, name: String },
    OpenTab(NavTab, &'static str),
    OpenSettingsSubtab(SettingsTab, &'static str),
    SetTheme(&'static str, &'static str),
    ImportArchive,
    OpenNexusMods,
    EnrichFromNexus,
    CheckNexusUpdates,
    ScanUntracked,
    SafeVanillaReset,
    RefreshLibrary,
    QuitApp,
}

impl ModControlerApp {
    pub fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.command_palette_open = true;
        self.command_selected_idx = 0;
        let input = self.command_query.clone();
        input.update(cx, |s, cx| {
            s.set_value("", window, cx);
        });
        input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub fn close_command_palette(&mut self, cx: &mut Context<Self>) {
        self.command_palette_open = false;
        cx.notify();
    }

    fn build_palette_entries(&self, query: &str) -> Vec<(String, String, IconName, PaletteCommand)> {
        let q = query.trim().to_lowercase();
        let mut items: Vec<(String, String, IconName, PaletteCommand)> = Vec::new();

        items.push((
            "Importar archivos de mods (.zip / .7z / .rar)".into(),
            "Acción".into(),
            IconName::Plus,
            PaletteCommand::ImportArchive,
        ));
        items.push((
            "Explorar Nexus Mods dentro de la aplicación".into(),
            "Nexus".into(),
            IconName::Compass,
            PaletteCommand::OpenTab(NavTab::Nexus, "Explorar Nexus"),
        ));
        items.push((
            "Ver cola de Descargas".into(),
            "Navegación".into(),
            IconName::Download,
            PaletteCommand::OpenTab(NavTab::Downloads, "Descargas"),
        ));
        items.push((
            "Buscar actualizaciones de mods en Nexus".into(),
            "Nexus".into(),
            IconName::RefreshCw,
            PaletteCommand::CheckNexusUpdates,
        ));
        items.push((
            "Enriquecer portadas desde Nexus Mods".into(),
            "Nexus".into(),
            IconName::Sparkles,
            PaletteCommand::EnrichFromNexus,
        ));
        items.push((
            "Configurar cuenta oficial de Nexus Mods".into(),
            "Nexus".into(),
            IconName::KeyRound,
            PaletteCommand::OpenSettingsSubtab(SettingsTab::Nexus, "Nexus Mods"),
        ));
        items.push((
            "Abrir página web de Nexus Mods".into(),
            "Web".into(),
            IconName::ExternalLink,
            PaletteCommand::OpenNexusMods,
        ));
        items.push((
            "Actualizar catálogo y estado del juego".into(),
            "Acción".into(),
            IconName::RefreshCw,
            PaletteCommand::RefreshLibrary,
        ));
        items.push((
            "Escanear mods externos no catalogados".into(),
            "Acción".into(),
            IconName::Search,
            PaletteCommand::ScanUntracked,
        ));
        items.push((
            "Safe Vanilla Reset (retirar mods activos)".into(),
            "Seguridad".into(),
            IconName::RotateCcw,
            PaletteCommand::SafeVanillaReset,
        ));
        items.push((
            "Ir a Biblioteca de mods".into(),
            "Navegación".into(),
            IconName::Package,
            PaletteCommand::OpenTab(NavTab::Library, "Biblioteca"),
        ));
        items.push((
            "Ir a Diagnóstico del juego".into(),
            "Mantenimiento".into(),
            IconName::Stethoscope,
            PaletteCommand::OpenSettingsSubtab(SettingsTab::Diagnostics, "Diagnóstico"),
        ));
        items.push((
            "Ir a Editor de recetas".into(),
            "Configuración".into(),
            IconName::SlidersHorizontal,
            PaletteCommand::OpenSettingsSubtab(SettingsTab::Recipes, "Editor de recetas"),
        ));
        items.push((
            "Ir a Copias de seguridad".into(),
            "Mantenimiento".into(),
            IconName::ArchiveRestore,
            PaletteCommand::OpenSettingsSubtab(SettingsTab::Backups, "Copias de seguridad"),
        ));
        items.push((
            "Ir a Historial de actividad".into(),
            "Mantenimiento".into(),
            IconName::Clock,
            PaletteCommand::OpenSettingsSubtab(SettingsTab::Activity, "Historial"),
        ));
        items.push((
            "Salir de ModControlerPro (Ctrl+Q)".into(),
            "Aplicación".into(),
            IconName::LogOut,
            PaletteCommand::QuitApp,
        ));

        for g in &self.games {
            let status_tag = if g.is_installed {
                "Instalado"
            } else if !g.game_path.trim().is_empty() {
                "Ruta manual"
            } else {
                "Sin detectar"
            };
            items.push((
                format!("Cambiar a juego: {}", g.name),
                status_tag.into(),
                IconName::Gamepad2,
                PaletteCommand::SelectGame {
                    id: g.id.clone(),
                    name: g.name.clone(),
                },
            ));
        }

        for t in THEMES {
            items.push((
                format!("Tema visual: {}", t.name),
                t.badge.into(),
                IconName::Palette,
                PaletteCommand::SetTheme(t.id, t.name),
            ));
        }

        if !q.is_empty() {
            items.retain(|(label, group, _, _)| {
                label.to_lowercase().contains(&q) || group.to_lowercase().contains(&q)
            });
        }
        items.truncate(32);
        items
    }

    pub fn move_palette_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let query = self.command_query.read(cx).value().to_string();
        let len = self.build_palette_entries(&query).len();
        if len == 0 {
            self.command_selected_idx = 0;
            return;
        }
        let next = (self.command_selected_idx as isize + delta).rem_euclid(len as isize);
        self.command_selected_idx = next as usize;
        cx.notify();
    }

    pub fn execute_selected_palette_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.command_query.read(cx).value().to_string();
        let entries = self.build_palette_entries(&query);
        if let Some((_, _, _, cmd)) = entries
            .get(self.command_selected_idx)
            .or_else(|| entries.first())
            .cloned()
        {
            self.execute_palette_command(cmd, window, cx);
        }
    }

    pub fn execute_palette_command(
        &mut self,
        cmd: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.command_palette_open = false;
        match cmd {
            PaletteCommand::SelectGame { id, .. } => {
                self.select_game(id, window, cx);
            }
            PaletteCommand::OpenTab(tab, _) => {
                self.select_tab(tab, window, cx);
            }
            PaletteCommand::OpenSettingsSubtab(sub, _) => {
                self.current_tab = NavTab::Settings;
                self.settings_subtab = sub;
                self.refresh_settings_subtab_data(window, cx);
            }
            PaletteCommand::SetTheme(theme_id, _) => {
                self.change_theme(theme_id, cx);
            }
            PaletteCommand::ImportArchive => {
                self.pick_and_analyze_archives(window, cx);
            }
            PaletteCommand::OpenNexusMods => {
                self.open_nexus_mods(None, window, cx);
            }
            PaletteCommand::EnrichFromNexus => {
                self.nexus_enrich_active_library(window, cx);
            }
            PaletteCommand::CheckNexusUpdates => {
                self.nexus_check_updates(window, cx);
            }
            PaletteCommand::ScanUntracked => {
                self.open_untracked_adoption(window, cx);
            }
            PaletteCommand::SafeVanillaReset => {
                self.active_overlay = Some(ActiveOverlay::ConfirmReset);
                cx.notify();
            }
            PaletteCommand::RefreshLibrary => {
                self.manual_refresh_active_game(window, cx);
            }
            PaletteCommand::QuitApp => {
                cx.quit();
            }
        }
    }

    pub fn render_command_palette(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let query = self.command_query.read(cx).value().to_string();
        let entries = self.build_palette_entries(&query);
        let entry_count = entries.len();
        let selected_idx = if entry_count == 0 {
            0
        } else {
            self.command_selected_idx.min(entry_count - 1)
        };
        let list_h = if entry_count == 0 {
            56.0
        } else {
            // Exact multiple of row height (36px + 2px gap) + 12px padding so rows aren't clipped mid-line.
            (entry_count as f32 * 38.0 + 10.0).min(352.0)
        };

        div()
            .id("command-palette-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(0x00000099))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(64.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_command_palette(cx);
            }))
            .child(
                div()
                    .id("command-palette-card")
                    .w(px(600.0))
                    .max_h(px(472.0))
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .rounded(px(10.0))
                    .bg(theme.colors.popover)
                    .border_1()
                    .border_color(self.palette.accent.opacity(0.4))
                    .overflow_hidden()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex_shrink_0()
                            .p_2p5()
                            .border_b_1()
                            .border_color(theme.colors.border)
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                gpui_kit::component::Icon::new(IconName::Search)
                                    .size_4()
                                    .text_color(self.palette.accent),
                            )
                            .child(div().flex_1().child(Input::new(&self.command_query)))
                            .child(
                                Button::new("close-palette")
                                    .xsmall()
                                    .ghost()
                                    .label("Esc")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_command_palette(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(list_h))
                            .overflow_y_scrollbar()
                            .flex()
                            .flex_col()
                            .p_1p5()
                            .gap_0p5()
                            .when(entries.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p_4()
                                        .text_base()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("Sin coincidencias para tu búsqueda."),
                                )
                            })
                            .children(entries.into_iter().enumerate().map(|(idx, (label, badge, icon, cmd))| {
                                let selected = idx == selected_idx;
                                div()
                                    .id(SharedString::from(format!("cmd-{idx}")))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .h(px(36.0))
                                    .flex_shrink_0()
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(6.0))
                                    .bg(if selected {
                                        theme.colors.list_active
                                    } else {
                                        gpui_kit::transparent_black()
                                    })
                                    .hover(|s| s.bg(theme.colors.list_hover))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.execute_palette_command(cmd.clone(), window, cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(theme.colors.foreground)
                                            .child(
                                                gpui_kit::component::Icon::new(icon)
                                                    .size_4()
                                                    .text_color(self.palette.accent),
                                            )
                                            .child(div().truncate().child(label)),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(badge),
                                    )
                            })),
                    )
                    .child(
                        div()
                            .id("command-palette-footer")
                            .flex_shrink_0()
                            .px_3()
                            .py_1p5()
                            .border_t_1()
                            .border_color(theme.colors.border)
                            .bg(self.palette.bg_secondary)
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(theme.colors.muted_foreground)
                            .child("↑↓ Navegar · Enter Ejecutar · Esc Cerrar")
                            .child(format!("{entry_count} resultados")),
                    ),
            )
    }
}
