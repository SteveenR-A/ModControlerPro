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
use crate::state::library::{plural, split_mod_title_and_tech_tag};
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

        const MAX_INSPECTOR_GALLERY_PREVIEWS: usize = 18;
        for img_path in item.preview_images.iter().take(MAX_INSPECTOR_GALLERY_PREVIEWS) {
            self.ensure_image_loaded(img_path, item.preview_revision, cx);
        }
        for c in &item.components {
            if let Some(ref c_img) = c.preview_image {
                self.ensure_image_loaded(c_img, item.preview_revision, cx);
            }
        }
        for v in &item.variants {
            if let Some(ref v_img) = v.preview_image {
                self.ensure_image_loaded(v_img, item.preview_revision, cx);
            }
        }

        let is_active = self.is_mod_active(&item);
        let cat = item.category.clone();
        let name = item.name.clone();
        let insp_key = crate::state::library::mod_key(&cat, &name);
        let is_nsfw_blurred = self.blur_nsfw_covers
            && item.nexus_adult_content
            && !self.revealed_nsfw_keys.contains(&insp_key);
        let inspector_w = (360.0 * self.ui_scale).min(460.0);

        if !item.preview_hidden {
            if let Some(ref p) = item.preview_image {
                if is_nsfw_blurred {
                    self.ensure_blurred_image_loaded(p, item.preview_revision, cx);
                } else {
                    self.ensure_image_loaded(p, item.preview_revision, cx);
                }
            }
        }

        let cover_preview: AnyElement = if !item.preview_hidden {
            if let Some(ref path) = item.preview_image {
                let entry = if is_nsfw_blurred {
                    self.image_cache.get_blurred(path, item.preview_revision)
                } else {
                    self.image_cache.get(path, item.preview_revision)
                };
                match entry {
                    Some(ImageEntry::Ready(img_ref)) => {
                        let key_btn = insp_key.clone();
                        div()
                            .relative()
                            .w_full()
                            .h(px(176.0))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .rounded(px(6.0))
                            .bg(theme.colors.secondary)
                            .child(Self::render_cover_img(
                                img_ref.clone(),
                                (inspector_w - 28.0).max(180.0),
                                176.0,
                                &self.cover_fit_mode,
                            ))
                            .when(self.blur_nsfw_covers && item.nexus_adult_content, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .bottom_2()
                                        .right_2()
                                        .child(
                                            Button::new("insp-toggle-nsfw")
                                                .xsmall()
                                                .secondary()
                                                .label(if is_nsfw_blurred {
                                                    "Mostrar +18"
                                                } else {
                                                    "Ocultar +18"
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if !this.revealed_nsfw_keys.remove(&key_btn) {
                                                        this.revealed_nsfw_keys
                                                            .insert(key_btn.clone());
                                                    }
                                                    cx.notify();
                                                })),
                                        ),
                                )
                            })
                            .into_any_element()
                    }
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
        let can_delete_component = item.components.len() >= 2;
        div()
            .w(px(inspector_w))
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
                                    .icon(IconName::Compass)
                                    .tooltip("Buscar este mod en el explorador Nexus")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_nexus_explorer_with_query(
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
                            .child({
                                let cat_gal = cat.clone();
                                let name_gal = name.clone();
                                Button::new("insp-add-gallery")
                                    .xsmall()
                                    .outline()
                                    .icon(IconName::Plus)
                                    .label("Captura")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.pick_and_add_gallery_image(
                                            cat_gal.clone(),
                                            name_gal.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                            })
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
                    // Multi-cover gallery selector
                    .when(item.preview_images.len() > 1, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(theme.colors.muted_foreground)
                                        .child(format!("GALERÍA ({})", item.preview_images.len())),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .children(item.preview_images.iter().take(18).enumerate().map(|(idx, img_path)| {
                                            let is_current =
                                                item.preview_image.as_deref() == Some(img_path.as_str());
                                            let cat_g = cat.clone();
                                            let name_g = name.clone();
                                            let path_g = img_path.clone();
                                            let thumb = match self
                                                .image_cache
                                                .get(img_path, item.preview_revision)
                                            {
                                                Some(ImageEntry::Ready(img_ref)) => img(img_ref.clone())
                                                    .size_full()
                                                    .object_fit(ObjectFit::Cover)
                                                    .into_any_element(),
                                                _ => div()
                                                    .size_full()
                                                    .bg(self.palette.bg_secondary)
                                                    .into_any_element(),
                                            };
                                            div()
                                                .id(SharedString::from(format!("insp-gal-{idx}")))
                                                .w(px(58.0))
                                                .h(px(38.0))
                                                .rounded(px(4.0))
                                                .overflow_hidden()
                                                .cursor_pointer()
                                                .border_1()
                                                .border_color(if is_current {
                                                    self.palette.accent
                                                } else {
                                                    theme.colors.border
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.set_active_mod_preview(
                                                        cat_g.clone(),
                                                        name_g.clone(),
                                                        path_g.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(thumb)
                                        })),
                                ),
                        )
                    })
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
                                .child(div().flex().flex_wrap().gap_1p5().children(
                                    item.variants.iter().map(|v| {
                                        let is_var = active_var.as_deref() == Some(&v.id);
                                        let cat_v = cat.clone();
                                        let name_v = name.clone();
                                        let var_id = v.id.clone();
                                        let cat_vc = cat.clone();
                                        let name_vc = name.clone();
                                        let var_id_c = v.id.clone();
                                        let cat_vp = cat.clone();
                                        let name_vp = name.clone();
                                        let var_id_p = v.id.clone();
                                        let v_thumb = v.preview_image.as_ref().and_then(|p| {
                                            match self.image_cache.get(p, item.preview_revision) {
                                                Some(ImageEntry::Ready(img_ref)) => Some(
                                                    div()
                                                        .w(px(28.0))
                                                        .h(px(20.0))
                                                        .rounded(px(3.0))
                                                        .overflow_hidden()
                                                        .child(
                                                            img(img_ref.clone())
                                                                .w_full()
                                                                .h_full()
                                                                .object_fit(ObjectFit::Cover),
                                                        ),
                                                ),
                                                _ => None,
                                            }
                                        });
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
                                        let btn = if is_var {
                                            btn.primary()
                                        } else {
                                            btn.outline()
                                        };
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .when_some(v_thumb, |d, t| d.child(t))
                                            .child(btn)
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "var-cov-{}",
                                                    v.id
                                                )))
                                                .xsmall()
                                                .ghost()
                                                .icon(IconName::FileImage)
                                                .tooltip("Portada de variante")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.pick_and_set_variant_preview(
                                                        cat_vc.clone(),
                                                        name_vc.clone(),
                                                        var_id_c.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            )
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "var-paste-{}",
                                                    v.id
                                                )))
                                                .xsmall()
                                                .ghost()
                                                .icon(IconName::Clipboard)
                                                .tooltip("Pegar portada de variante")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.paste_variant_preview(
                                                        cat_vp.clone(),
                                                        name_vp.clone(),
                                                        var_id_p.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            )
                                    }),
                                )),
                        )
                    })
                    // Modular components / packages
                    .when(!item.components.is_empty(), |this| {
                        let pkg_title = if item.components.len() >= 2 {
                            format!("PAQUETES DEL MOD ({})", item.components.len())
                        } else {
                            "COMPONENTES".to_string()
                        };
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
                                        .child(pkg_title),
                                )
                                .children(item.components.iter().map(|c| {
                                    let cat_c = cat.clone();
                                    let name_c = name.clone();
                                    let comp_id = c.id.clone();
                                    let cat_cov = cat.clone();
                                    let name_cov = name.clone();
                                    let comp_id_cov = c.id.clone();
                                    let cat_paste_c = cat.clone();
                                    let name_paste_c = name.clone();
                                    let comp_id_paste = c.id.clone();
                                    let cat_del_c = cat.clone();
                                    let name_del_c = name.clone();
                                    let comp_id_del = c.id.clone();
                                    let can_remove_part = can_delete_component && c.source_subdir.is_some();
                                    let mut sub_parts = vec![
                                        c.category.clone(),
                                        plural(c.files.len(), "archivo", "archivos"),
                                    ];
                                    if let Some(ref ncat) = c.nexus_category {
                                        sub_parts.push(ncat.clone());
                                    }
                                    if let Some(ref nver) = c.nexus_version {
                                        sub_parts.push(mcp_core::engine::nexus::format_nexus_version(nver));
                                    }
                                    let sub_meta = sub_parts.join(" · ");
                                    let comp_thumb: Option<AnyElement> =
                                        c.preview_image.as_ref().map(|img_path| {
                                            match self
                                                .image_cache
                                                .get(img_path, item.preview_revision)
                                            {
                                                Some(ImageEntry::Ready(img_ref)) => div()
                                                    .w(px(40.0))
                                                    .h(px(28.0))
                                                    .flex_shrink_0()
                                                    .overflow_hidden()
                                                    .rounded(px(4.0))
                                                    .child(
                                                        img(img_ref.clone())
                                                            .w_full()
                                                            .h_full()
                                                            .object_fit(ObjectFit::Cover),
                                                    )
                                                    .into_any_element(),
                                                _ => div()
                                                    .w(px(40.0))
                                                    .h(px(28.0))
                                                    .rounded(px(4.0))
                                                    .bg(self.palette.bg_card)
                                                    .flex_shrink_0()
                                                    .into_any_element(),
                                            }
                                        });
                                    div()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
                                        .bg(theme.colors.secondary)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .flex_1()
                                                .min_w_0()
                                                .when_some(comp_thumb, |d, el| d.child(el))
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
                                                                .text_xs()
                                                                .text_color(
                                                                    theme.colors.muted_foreground,
                                                                )
                                                                .truncate()
                                                                .child(sub_meta),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .flex_shrink_0()
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "comp-cov-{}",
                                                        c.id
                                                    )))
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(IconName::FileImage)
                                                    .tooltip("Asignar portada a este paquete")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.pick_and_set_component_preview(
                                                                cat_cov.clone(),
                                                                name_cov.clone(),
                                                                comp_id_cov.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "comp-paste-{}",
                                                        c.id
                                                    )))
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(IconName::Clipboard)
                                                    .tooltip("Pegar portada desde portapapeles")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.paste_component_preview(
                                                                cat_paste_c.clone(),
                                                                name_paste_c.clone(),
                                                                comp_id_paste.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                                .when(can_remove_part, |d| {
                                                    d.child(
                                                        Button::new(SharedString::from(format!(
                                                            "comp-del-{}",
                                                            c.id
                                                        )))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(IconName::Trash)
                                                        .tooltip("Eliminar esta parte del paquete")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.remove_mod_component(
                                                                    cat_del_c.clone(),
                                                                    name_del_c.clone(),
                                                                    comp_id_del.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                    )
                                                })
                                                .child(
                                                    Switch::new(SharedString::from(format!(
                                                        "comp-{}",
                                                        c.id
                                                    )))
                                                    .small()
                                                    .checked(c.is_active)
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.toggle_mod_component(
                                                                cat_c.clone(),
                                                                name_c.clone(),
                                                                comp_id.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                ),
                                        )
                                })),
                        )
                    })
                    .when(
                        item.nexus_mod_id.is_some()
                            || item.nexus_author.is_some()
                            || item.nexus_version.is_some(),
                        |this| {
                            let mono_font = theme.mono_font_family.clone();
                            let update_ver = item
                                .nexus_latest_version
                                .as_deref()
                                .filter(|rv| {
                                    mcp_core::engine::nexus::is_version_newer(
                                        item.nexus_version.as_deref(),
                                        rv,
                                    )
                                })
                                .map(mcp_core::engine::nexus::format_nexus_version);
                            let meta = [
                                item.nexus_author.as_ref().map(|a| format!("por {a}")),
                                item.nexus_version
                                    .as_ref()
                                    .map(|v| mcp_core::engine::nexus::format_nexus_version(v)),
                                item.nexus_mod_id.map(|id| format!("Nexus #{id}")),
                            ]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · ");
                            let mod_link = item
                                .nexus_game_domain
                                .as_ref()
                                .zip(item.nexus_mod_id)
                                .map(|(d, id)| (d.clone(), id));
                            this.child(
                                div()
                                    .p_2p5()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(if update_ver.is_some() {
                                        self.palette.warning.opacity(0.6)
                                    } else {
                                        theme.colors.border
                                    })
                                    .bg(theme.colors.background)
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono_font)
                                            .text_color(theme.colors.muted_foreground)
                                            .child(meta),
                                    )
                                    .when_some(update_ver, |d, rv| {
                                        d.child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(4.0))
                                                .bg(self.palette.warning.opacity(0.16))
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(self.palette.warning)
                                                .child(format!("Nueva versión disponible: {rv}")),
                                        )
                                    })
                                    .when_some(item.nexus_summary.clone(), |d, sum| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.colors.foreground)
                                                .line_clamp(3)
                                                .child(sum),
                                        )
                                    })
                                    .when_some(mod_link, |d, (domain, mod_id)| {
                                        d.child(
                                            Button::new("insp-nexus-detail")
                                                .xsmall()
                                                .outline()
                                                .icon(IconName::Compass)
                                                .label("Ver ficha en Explorar Nexus")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.current_tab =
                                                        crate::views::app::NavTab::Nexus;
                                                    this.nexus_load_mod_detail(
                                                        domain.clone(),
                                                        mod_id,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        )
                                    }),
                            )
                        },
                    )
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
