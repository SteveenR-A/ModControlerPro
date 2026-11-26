use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mcp_core::engine::catalog::ModItem;

use crate::state::images::ImageEntry;
use crate::state::library::split_mod_title_and_tech_tag;
use crate::views::app::ModControlerApp;

impl ModControlerApp {
    pub fn inspect_mod(
        &mut self,
        category: String,
        mod_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inspected_mod = Some((category, mod_name.clone()));
        let input = self.rename_input.clone();
        input.update(cx, |s, cx| s.set_value(&mod_name, window, cx));
        cx.notify();
    }

    pub fn find_inspected_mod(&self) -> Option<ModItem> {
        let (cat, name) = self.inspected_mod.as_ref()?;
        self.catalog
            .as_ref()?
            .categories
            .get(cat)?
            .get(name)
            .cloned()
    }

    pub fn render_inspector(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(item) = self.find_inspected_mod() else {
            return div().into_any_element();
        };

        let is_active = self.is_mod_active(&item);
        let cat = item.category.clone();
        let name = item.name.clone();

        if !item.preview_hidden {
            if let Some(ref p) = item.preview_image {
                self.ensure_image_loaded(p, item.preview_revision, cx);
            }
        }

        let cover_preview: AnyElement = if !item.preview_hidden {
            if let Some(ref path) = item.preview_image {
                match self.image_cache.get(path, item.preview_revision) {
                    Some(ImageEntry::Ready(img_ref)) => img(img_ref.clone())
                        .w_full()
                        .h(px(176.0))
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(6.0))
                        .into_any_element(),
                    Some(ImageEntry::Failed(err)) => div()
                        .w_full()
                        .h(px(140.0))
                        .rounded(px(6.0))
                        .bg(theme.colors.secondary)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .p_3()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .text_color(self.palette.danger)
                                .child(format!("Error: {err}")),
                        )
                        .into_any_element(),
                    _ => div()
                        .w_full()
                        .h(px(140.0))
                        .rounded(px(6.0))
                        .bg(theme.colors.secondary)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(theme.colors.muted_foreground)
                        .child("Cargando portada...")
                        .into_any_element(),
                }
            } else {
                div()
                    .w_full()
                    .h(px(120.0))
                    .rounded(px(6.0))
                    .bg(theme.colors.secondary)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.colors.muted_foreground)
                    .child("Sin portada (Ctrl+V o arrastra imagen)")
                    .into_any_element()
            }
        } else {
            div()
                .w_full()
                .h(px(100.0))
                .rounded(px(6.0))
                .bg(theme.colors.secondary)
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme.colors.muted_foreground)
                .child("Portada oculta manualmente")
                .into_any_element()
        };

        let cat_act = cat.clone();
        let name_act = name.clone();
        let cat_prev = cat.clone();
        let name_prev = name.clone();
        let cat_paste = cat.clone();
        let name_paste = name.clone();
        let cat_pick = cat.clone();
        let name_pick = name.clone();
        let cat_rem_cov = cat.clone();
        let name_rem_cov = name.clone();
        let cat_ren = cat.clone();
        let name_ren = name.clone();
        let cat_rep = cat.clone();
        let name_rep = name.clone();
        let cat_del = cat.clone();
        let name_del = name.clone();
        let name_copy = name.clone();
        let (nexus_title, _) = split_mod_title_and_tech_tag(&item.name);

        div()
            .w(px(360.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.colors.sidebar)
            .border_l_1()
            .border_color(theme.colors.border)
            // Inspector header
            .child(
                div()
                    .px_3p5()
                    .py_2p5()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .child(
                                Button::new("copy-mod-name")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Copy)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            name_copy.clone(),
                                        ));
                                        this.notify_user(
                                            "success",
                                            "Nombre copiado al portapapeles",
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("insp-open-nexus")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::ExternalLink)
                                    .tooltip("Buscar este mod en Nexus Mods")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_nexus_mods(
                                            Some(nexus_title.clone()),
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    )
                    .child(
                        Button::new("close-inspector")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inspected_mod = None;
                                cx.notify();
                            })),
                    ),
            )
            // Inspector scrollable body
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_3p5()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(cover_preview)
                    // Cover controls
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                Button::new("insp-paste-cover")
                                    .xsmall()
                                    .secondary()
                                    .icon(IconName::Clipboard)
                                    .label("Pegar (Ctrl+V)")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.paste_cover_for_mod(
                                            cat_paste.clone(),
                                            name_paste.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("insp-pick-cover")
                                    .xsmall()
                                    .outline()
                                    .icon(IconName::FileImage)
                                    .label("Elegir imagen")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.pick_and_set_preview(
                                            cat_pick.clone(),
                                            name_pick.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .when(item.preview_image.is_some() && !item.preview_hidden, |this| {
                                this.child(
                                    Button::new("insp-remove-cover")
                                        .xsmall()
                                        .ghost()
                                        .label("Quitar")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.remove_cover_for_mod(
                                                cat_rem_cov.clone(),
                                                name_rem_cov.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            }),
                    )
                    // Primary deployment controls
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("insp-toggle-active")
                                    .small()
                                    .primary()
                                    .disabled(item.is_orphaned)
                                    .label(if is_active { "Desactivar" } else { "Activar mod" })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.toggle_mod_active(
                                            cat_act.clone(),
                                            name_act.clone(),
                                            is_active,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("insp-preview-activation")
                                    .small()
                                    .outline()
                                    .label("Ver cambios")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_activation_preview_single(
                                            cat_prev.clone(),
                                            name_prev.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .when(item.is_orphaned, |this| {
                                this.child(
                                    Button::new("insp-repair-single")
                                        .small()
                                        .danger()
                                        .icon(IconName::Wrench)
                                        .label("Reparar")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.repair_single_mod(
                                                cat_rep.clone(),
                                                name_rep.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            }),
                    )
                    // Rename field
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.colors.muted_foreground)
                                    .child("RENOMBRAR MOD"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().flex_1().child(Input::new(&self.rename_input)))
                                    .child(
                                        Button::new("insp-rename-save")
                                            .small()
                                            .secondary()
                                            .label("Guardar")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let new_name = this
                                                    .rename_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .to_string();
                                                this.rename_mod(
                                                    cat_ren.clone(),
                                                    name_ren.clone(),
                                                    new_name,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    )
                    // Variants
                    .when(!item.variants.is_empty(), |this| {
                        let active_var = item.active_variant_id.clone();
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("VARIANTES"),
                                )
                                .child(div().flex().flex_wrap().gap_1().children(
                                    item.variants.iter().map(|v| {
                                        let is_var = active_var.as_deref() == Some(&v.id);
                                        let cat_v = cat.clone();
                                        let name_v = name.clone();
                                        let var_id = v.id.clone();
                                        let btn = Button::new(SharedString::from(format!(
                                            "var-{}",
                                            v.id
                                        )))
                                        .xsmall()
                                        .label(v.name.clone())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_mod_variant(
                                                cat_v.clone(),
                                                name_v.clone(),
                                                var_id.clone(),
                                                window,
                                                cx,
                                            );
                                        }));
                                        if is_var {
                                            btn.primary()
                                        } else {
                                            btn.outline()
                                        }
                                    }),
                                )),
                        )
                    })
                    // Modular components
                    .when(!item.components.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child("COMPONENTES"),
                                )
                                .children(item.components.iter().map(|c| {
                                    let cat_c = cat.clone();
                                    let name_c = name.clone();
                                    let comp_id = c.id.clone();
                                    div()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
                                        .bg(theme.colors.secondary)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .font_medium()
                                                        .truncate()
                                                        .child(c.name.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(theme.colors.muted_foreground)
                                                        .child(c.category.clone()),
                                                ),
                                        )
                                        .child(
                                            Switch::new(SharedString::from(format!(
                                                "comp-{}",
                                                c.id
                                            )))
                                            .small()
                                            .checked(c.is_active)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.toggle_mod_component(
                                                    cat_c.clone(),
                                                    name_c.clone(),
                                                    comp_id.clone(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        )
                                })),
                        )
                    })
                    // Files preview
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(format!("ARCHIVOS ({})", item.files.len())),
                            )
                            .children(item.files.iter().take(12).map(|f| {
                                div()
                                    .text_sm()
                                    .text_color(theme.colors.muted_foreground)
                                    .truncate()
                                    .child(f.clone())
                            }))
                            .when(item.files.len() > 12, |this| {
                                this.child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(format!("... y {} más", item.files.len() - 12)),
                                )
                            }),
                    )
                    // Danger delete action
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(theme.colors.border)
                            .child(
                                Button::new("insp-delete-mod")
                                    .small()
                                    .danger()
                                    .icon(IconName::Trash)
                                    .label("Eliminar mod de la biblioteca")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.delete_mod(
                                            cat_del.clone(),
                                            name_del.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
