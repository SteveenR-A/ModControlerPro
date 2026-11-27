use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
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

        let req_game_id = game_id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { core.get_reshade_status_sync(&game_id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.active_game_id.as_deref() != Some(req_game_id.as_str()) {
                    return;
                }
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
        self.render_reshade_settings_section(cx)
    }

    pub fn render_reshade_settings_section(
        &mut self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(_game) = self.active_game().cloned() else {
            return div().into_any_element();
        };

        let status = self.reshade_status.clone();
        let has_reshade = status.as_ref().is_some_and(|s| s.has_reshade);
        let is_disabled = status.as_ref().is_some_and(|s| s.is_disabled);
        let can_toggle_dll = has_reshade || is_disabled;
        let active_preset = status
            .as_ref()
            .and_then(|s| s.active_preset.clone())
            .unwrap_or_else(|| "Ninguno detectado".to_string());
        let status_text = status
            .as_ref()
            .map(|s| s.status_text.clone())
            .unwrap_or_else(|| "ReShade no instalado (opcional).".to_string());

        let presets: Vec<_> = self
            .catalog
            .as_ref()
            .and_then(|c| c.categories.get("ReShade"))
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();

        div()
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
                            .flex()
                            .flex_col()
                            .gap_0p5()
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
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .child("ReShade y Protección Anti-Black Screen (Opcional)"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("ReShade añade filtros visuales (dxgi.dll). Si no usas ReShade puedes ignorar este bloque; si lo instalaste y el juego da pantalla negra al abrir, desactiva o alterna dxgi.dll aquí."),
                            ),
                    )
                    .child(
                        Button::new("reshade-refresh")
                            .xsmall()
                            .outline()
                            .disabled(self.reshade_loading)
                            .icon(IconName::RefreshCw)
                            .label("Verificar DLL")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.load_reshade_status(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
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
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_color(if is_disabled {
                                        self.palette.emerald
                                    } else if has_reshade {
                                        self.palette.warning
                                    } else {
                                        theme.colors.muted_foreground
                                    })
                                    .child(status_text),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!("Preset activo: {active_preset}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("toggle-black-screen")
                                    .xsmall()
                                    .primary()
                                    .disabled(self.reshade_loading || !can_toggle_dll)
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
                                    .xsmall()
                                    .outline()
                                    .disabled(self.reshade_loading || !can_toggle_dll)
                                    .label("Alternar DXGI ↔ D3D11")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_reshade_proxy(window, cx);
                                    })),
                            ),
                    ),
            )
            .when(can_toggle_dll || !presets.is_empty(), |d| {
                d.child(
                    div()
                        .p_2p5()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(self.palette.accent.opacity(0.3))
                        .bg(self.palette.accent.opacity(0.06))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.colors.muted_foreground)
                                .child("Proton / Steam: WINEDLLOVERRIDES=\"dxgi,d3d11=n,b\" %command%"),
                        )
                        .child(
                            Button::new("reshade-copy-proton-launch")
                                .xsmall()
                                .outline()
                                .icon(IconName::Copy)
                                .label("Copiar")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        "WINEDLLOVERRIDES=\"dxgi,d3d11=n,b\" %command%".to_string(),
                                    ));
                                    this.notify_user(
                                        "success",
                                        "Parámetro Proton copiado al portapapeles.",
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
            })
            .when(!presets.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(theme.colors.muted_foreground)
                                .child(format!("PRESETS RESHADE ({})", presets.len())),
                        )
                        .children(presets.into_iter().enumerate().map(|(idx, preset)| {
                            let active = self.is_mod_active(&preset);
                            let cat = preset.category.clone();
                            let name = preset.name.clone();
                            div()
                                .id(SharedString::from(format!("preset-row-{idx}")))
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(theme.colors.background)
                                .child(div().text_sm().child(preset.name.clone()))
                                .child(
                                    Switch::new(SharedString::from(format!("preset-sw-{idx}")))
                                        .small()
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
                                )
                        })),
                )
            })
            .into_any_element()
    }
}
