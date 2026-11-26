use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::views::app::ModControlerApp;

impl ModControlerApp {
    pub fn load_reshade_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        self.reshade_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.get_reshade_status_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.reshade_loading = false;
                match res {
                    Ok(status) => app.reshade_status = Some(status),
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_reshade_black_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        self.reshade_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.toggle_reshade_black_screen_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.reshade_loading = false;
                match res {
                    Ok(status) => {
                        let msg = status.status_text.clone();
                        app.reshade_status = Some(status);
                        app.notify_user("success", msg, window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_reshade_proxy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game_id) = self.active_game_id.clone() else {
            return;
        };
        let core = self.core.clone();
        self.reshade_loading = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.toggle_reshade_proxy_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.reshade_loading = false;
                match res {
                    Ok(msg) => {
                        app.notify_user("success", msg, window, cx);
                        app.load_reshade_status(window, cx);
                    }
                    Err(e) => app.notify_user("error", e.to_string(), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn render_reshade(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(game) = self.active_game().cloned() else {
            return div().flex_1().into_any_element();
        };

        let status = self.reshade_status.clone();
        let has_reshade = status.as_ref().is_some_and(|s| s.has_reshade);
        let is_disabled = status.as_ref().is_some_and(|s| s.is_disabled);
        let active_preset = status
            .as_ref()
            .and_then(|s| s.active_preset.clone())
            .unwrap_or_else(|| "Ninguno detectado".to_string());
        let status_text = status
            .as_ref()
            .map(|s| s.status_text.clone())
            .unwrap_or_else(|| "Comprueba el estado de dxgi.dll / ReShade.".to_string());

        let presets: Vec<_> = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get("ReShade"))
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();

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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xl().font_semibold().child("ReShade Studio & Anti-Black Screen"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!(
                                        "Diagnóstico y protección segura de dxgi.dll para {}",
                                        game.name
                                    )),
                            ),
                    )
                    .child(
                        Button::new("reshade-refresh")
                            .small()
                            .outline()
                            .disabled(self.reshade_loading)
                            .icon(IconName::RefreshCw)
                            .label("Verificar DLL")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.load_reshade_status(window, cx);
                            })),
                    ),
            )
            // Protection & Proxy cards
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .p_4()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if is_disabled {
                                self.palette.emerald.opacity(0.45)
                            } else if has_reshade {
                                self.palette.accent.opacity(0.45)
                            } else {
                                theme.colors.border
                            })
                            .bg(theme.colors.secondary.opacity(0.35))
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
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                gpui_kit::component::Icon::new(IconName::ShieldCheck)
                                                    .size_4()
                                                    .text_color(self.palette.accent),
                                            )
                                            .child(div().text_base().font_semibold().child("Protección Anti-Black Screen")),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(if is_disabled {
                                                self.palette.emerald
                                            } else if has_reshade {
                                                self.palette.warning
                                            } else {
                                                theme.colors.muted_foreground
                                            })
                                            .child(if !has_reshade && !is_disabled {
                                                "Sin ReShade"
                                            } else if is_disabled {
                                                "DLL desactivado"
                                            } else {
                                                "dxgi.dll activo"
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(status_text),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .pt_1()
                                    .child(
                                        Button::new("toggle-black-screen")
                                            .small()
                                            .primary()
                                            .disabled(self.reshade_loading)
                                            .label(if is_disabled {
                                                "Reactivar dxgi.dll"
                                            } else {
                                                "Desactivar dxgi.dll (.disabled)"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.toggle_reshade_black_screen(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("toggle-dxgi-d3d11")
                                            .small()
                                            .outline()
                                            .disabled(self.reshade_loading)
                                            .label("Alternar DXGI ↔ D3D11")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.toggle_reshade_proxy(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w(px(300.0))
                            .p_4()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(theme.colors.border)
                            .bg(theme.colors.secondary.opacity(0.35))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("PRESET ACTIVO"),
                            )
                            .child(div().text_base().font_semibold().child(active_preset))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(
                                        "Cambia a d3d11.dll o desactiva dxgi.dll antes de iniciar si experimentas pantalla negra con HDR.",
                                    ),
                            ),
                    ),
            )
            // Proton WINEDLLOVERRIDES notice + quick-copy
            .child(
                div()
                    .p_3p5()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(self.palette.accent.opacity(0.35))
                    .bg(self.palette.accent.opacity(0.08))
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
                                    .child("Guía rápida de ReShade en Proton / Wine"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(
                                        "Añade esto en Steam → Propiedades → Opciones de lanzamiento para que Proton cargue dxgi.dll / d3d11.dll:",
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(self.palette.accent)
                                    .child("WINEDLLOVERRIDES=\"dxgi,d3d11=n,b\" %command%"),
                            ),
                    )
                    .child(
                        Button::new("reshade-copy-proton-launch")
                            .small()
                            .outline()
                            .icon(IconName::Copy)
                            .label("Copiar parámetro")
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    "WINEDLLOVERRIDES=\"dxgi,d3d11=n,b\" %command%".to_string(),
                                ));
                                this.notify_user(
                                    "success",
                                    "Opciones de lanzamiento para Proton copiadas al portapapeles.",
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            // Presets section
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(format!("Presets ReShade en catálogo ({})", presets.len())),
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
                    .when(presets.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .text_base()
                                .text_color(theme.colors.muted_foreground)
                                .child(
                                    "No hay presets .ini importados en la categoría ReShade. Usa \"Importar mod\" para añadir un archivo .ini o paquete de shaders.",
                                ),
                        )
                    })
                    .children(presets.into_iter().enumerate().map(|(idx, preset)| {
                        let active = self.is_mod_active(&preset);
                        let cat = preset.category.clone();
                        let name = preset.name.clone();
                        let insp_cat = cat.clone();
                        let insp_name = name.clone();

                        div()
                            .id(SharedString::from(format!("preset-row-{idx}")))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_2p5()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if active {
                                self.palette.accent.opacity(0.6)
                            } else {
                                theme.colors.border
                            })
                            .bg(theme.colors.secondary.opacity(0.3))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(div().text_base().font_semibold().child(preset.name.clone()))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .child(crate::state::library::plural(
                                                preset.files.len(),
                                                "archivo",
                                                "archivos",
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Button::new(SharedString::from(format!("preset-inspect-{idx}")))
                                            .xsmall()
                                            .ghost()
                                            .label("Inspeccionar")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.inspect_mod(
                                                    insp_cat.clone(),
                                                    insp_name.clone(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Switch::new(SharedString::from(format!("preset-sw-{idx}")))
                                            .checked(active)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.toggle_mod_active(
                                                    cat.clone(),
                                                    name.clone(),
                                                    active,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                    })),
            )
            .into_any_element()
    }
}
