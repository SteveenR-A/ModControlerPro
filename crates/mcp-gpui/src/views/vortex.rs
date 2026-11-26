use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::views::app::ModControlerApp;

impl ModControlerApp {
    pub fn render_vortex(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(game) = self.active_game().cloned() else {
            return div().flex_1().into_any_element();
        };

        let vortex_path = game
            .vortex_downloads
            .clone()
            .unwrap_or_else(|| "Sin carpeta de descargas configurada".to_string());
        let cosmetic_pending = self
            .vortex_items
            .iter()
            .filter(|i| !i.is_system_mod && !i.is_imported)
            .count();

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
                            .child(div().text_xl().font_semibold().child("Puente Inteligente con Vortex"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!("Carpeta de descargas: {vortex_path}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("vortex-pick-dir")
                                    .small()
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .label("Carpeta Vortex")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_vortex_folder(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("vortex-rescan")
                                    .small()
                                    .outline()
                                    .icon(IconName::RefreshCw)
                                    .label("Escanear")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.load_vortex_downloads(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("vortex-batch-import")
                                    .small()
                                    .primary()
                                    .disabled(cosmetic_pending == 0 || self.vortex_loading)
                                    .icon(IconName::Download)
                                    .label(format!("Importar estéticos ({cosmetic_pending})"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.batch_import_vortex(window, cx);
                                    })),
                            ),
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
                    .when(self.vortex_loading, |this| {
                        this.child(
                            div()
                                .p_6()
                                .text_base()
                                .text_color(theme.colors.muted_foreground)
                                .child("Escaneando descargas de Vortex..."),
                        )
                    })
                    .when(!self.vortex_loading && self.vortex_items.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(theme.colors.border)
                                .bg(self.palette.bg_card)
                                .text_base()
                                .text_color(theme.colors.muted_foreground)
                                .child("No se encontraron archivos compatibles en la carpeta configurada de Vortex."),
                        )
                    })
                    .children(self.vortex_items.iter().map(|item| {
                        div()
                            .px_3p5()
                            .py_2p5()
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
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .truncate()
                                            .child(item.clean_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.colors.muted_foreground)
                                            .truncate()
                                            .child(format!(
                                                "{} • {:.1} MB • {}",
                                                item.filename, item.size_mb, item.suggested_category
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2p5()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(if item.is_system_mod {
                                        self.palette.warning.opacity(0.15)
                                    } else if item.is_imported {
                                        self.palette.emerald.opacity(0.15)
                                    } else {
                                        self.palette.accent.opacity(0.15)
                                    })
                                    .text_sm()
                                    .text_color(if item.is_system_mod {
                                        self.palette.warning
                                    } else if item.is_imported {
                                        self.palette.emerald
                                    } else {
                                        self.palette.accent
                                    })
                                    .child(if item.is_system_mod {
                                        "Motor (Vortex)"
                                    } else if item.is_imported {
                                        "Importado"
                                    } else {
                                        "Listo para importar"
                                    }),
                            )
                    })),
            )
            .into_any_element()
    }
}
