use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    px, AppContext as _, Context, DevicePixels, ParentElement as _, Render, SharedString,
    Styled as _, TestAppContext, Window,
};
use image::{ImageBuffer, Rgba};
use mcp_core::engine::catalog::{GameCatalog, ModItem};
use mcp_core::{AppCore, UiSettings};
use mcp_gpui::state::images::{
    decode_blurred_image_blocking, decode_local_image_blocking, is_thumbnail_image_usable,
};
use mcp_gpui::state::library::{
    format_active_mods_summary, mod_key, plural, should_show_card_checkbox,
    split_mod_title_and_tech_tag, CatalogLoadStatus, LibraryFilter,
};
use mcp_gpui::theme::{
    apply_theme, apply_theme_with_scale, contrast_ratio_hsla, effective_font_size, Palette,
    THEMES, UI_SCALE_PRESETS,
};
use mcp_gpui::views::app::{game_monogram, ActiveOverlay, ModControlerApp, NavTab, SettingsTab};

struct TestRoot {
    inner: gpui_kit::Entity<ModControlerApp>,
}

impl Render for TestRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        gpui_kit::div().size_full().child(self.inner.clone())
    }
}

fn temp_core_and_runtime() -> (tempfile::TempDir, Arc<AppCore>, Arc<tokio::runtime::Runtime>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let core = Arc::new(AppCore::new(dir.path().to_path_buf()));
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("tokio runtime"),
    );
    (dir, core, runtime)
}

#[test]
fn decode_local_image_converts_png_and_rejects_corrupt_bytes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let png_path = dir.path().join("preview.png");
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(4, 4, Rgba([10, 120, 240, 255]));
    img.save(&png_path).expect("save png");

    let decoded = decode_local_image_blocking(&png_path).expect("decode png into RenderImage");
    assert_eq!(decoded.size(0), gpui_kit::size(DevicePixels(4), DevicePixels(4)));

    let bad_path = dir.path().join("broken.png");
    std::fs::write(&bad_path, b"not an image").expect("write corrupt");
    assert!(decode_local_image_blocking(&bad_path).is_err());
}

#[gpui_kit::test]
fn all_twelve_themes_apply_without_panic(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        assert_eq!(THEMES.len(), 12);
        for spec in THEMES {
            let palette = apply_theme(spec.id, cx);
            assert_eq!(palette.def.id, spec.id);
        }
    });
}

#[gpui_kit::test]
fn headless_workspace_navigation_and_overlays_work(cx: &mut TestAppContext) {
    let (_dir, core, runtime) = temp_core_and_runtime();
    let settings = UiSettings::default();

    cx.update(|cx| {
        gpui_kit::init(cx);
    });

    let mut view_entity = None;
    let window = cx.add_window(|window, cx| {
        let palette = apply_theme_with_scale(&settings.theme_id, settings.ui_scale, cx);
        let app = cx.new(|cx| {
            ModControlerApp::new(
                core.clone(),
                runtime.clone(),
                palette,
                settings.clone(),
                None,
                window,
                cx,
            )
        });
        view_entity = Some(app.clone());
        TestRoot { inner: app }
    });
    let app = view_entity.expect("view initialized");

    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("switch-game-pill").is_some());
        assert!(window.try_find("command-palette-trigger").is_some());
        assert!(window.try_find("btn-open-nexus").is_some());
        assert!(window.try_find("btn-titlebar-menu").is_some());
        assert!(window.try_find("btn-launch-game").is_some());
        assert!(window.try_find("btn-library-filter").is_some());
        assert!(window.try_find("btn-library-options").is_some());
        assert!(window.try_find("btn-safe-reset").is_none());
        assert!(window.try_find("cycle-sort").is_none());
        assert!(window.try_find("select-visible").is_none());

        // Expandido: tarjeta rápida de juego no se duplica en sidebar; al colapsar sí aparece
        assert!(window.try_find("sidebar-game-quick").is_none());
        assert!(window.try_find("sidebar-theme-switcher").is_some());
        assert!(window.try_find("sidebar-theme-switcher-collapsed").is_none());

        // Collapse and re-expand sidebar
        window.click("toggle-sidebar", cx);
        window.render_frame(cx);
        app.read_with(cx, |state, _| assert!(state.sidebar_collapsed));
        assert!(window.try_find("sidebar-game-quick").is_some());
        assert!(window.try_find("sidebar-theme-switcher-collapsed").is_some());
        window.click("toggle-sidebar", cx);
        window.render_frame(cx);
        app.read_with(cx, |state, _| assert!(!state.sidebar_collapsed));
        assert!(window.try_find("sidebar-game-quick").is_none());

        // Open, navigate and close Command Palette
        window.click("command-palette-trigger", cx);
        window.render_frame(cx);
        app.read_with(cx, |state, _| {
            assert!(state.command_palette_open);
            assert_eq!(state.command_selected_idx, 0);
        });
        assert!(window.try_find("close-palette").is_some());
        app.update(cx, |state, cx| {
            state.move_palette_selection(1, cx);
        });
        app.read_with(cx, |state, _| assert_eq!(state.command_selected_idx, 1));
        app.update(cx, |state, cx| {
            state.move_palette_selection(-1, cx);
        });
        app.read_with(cx, |state, _| assert_eq!(state.command_selected_idx, 0));
        app.update(cx, |state, cx| {
            state.command_query.update(cx, |s, cx| {
                s.set_value("Diagnóstico", window, cx);
            });
            state.execute_selected_palette_command(window, cx);
        });
        window.render_frame(cx);
        app.read_with(cx, |state, _| {
            assert!(!state.command_palette_open);
            assert_eq!(state.current_tab, NavTab::Settings);
            assert_eq!(state.settings_subtab, SettingsTab::Diagnostics);
        });
        assert!(window.try_find("close-palette").is_none());

        // Empty library hides "Seleccionar visibles (0)" and game switch resets filter/search
        app.update(cx, |state, cx| {
            state.select_tab(NavTab::Library, window, cx);
            state.library_filter = LibraryFilter::Incomplete;
            state.search_input.update(cx, |s, cx| {
                s.set_value("test", window, cx);
            });
            state.select_game("nier_automata".to_string(), window, cx);
        });
        window.render_frame(cx);
        app.read_with(cx, |state, cx| {
            assert_eq!(state.library_filter, LibraryFilter::All);
            assert_eq!(state.search_input.read(cx).value(), "");
            assert_eq!(
                state.active_nexus_mods_url(None),
                "https://www.nexusmods.com/nierautomata"
            );
            assert_eq!(
                state.active_nexus_mods_url(Some("2B Dress")),
                "https://www.nexusmods.com/nierautomata/mods?keyword=2B%20Dress"
            );
        });
        assert!(window.try_find("select-visible").is_none());

        // Open Settings -> General -> check dropdown tools, then Themes -> pick Catppuccin
        app.update(cx, |state, cx| {
            state.select_tab(NavTab::Settings, window, cx);
            state.settings_subtab = SettingsTab::General;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("btn-settings-advanced-tools").is_some());

        app.update(cx, |state, cx| {
            state.settings_subtab = SettingsTab::Themes;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("btn-settings-ui-scale").is_some());
        app.update(cx, |state, cx| {
            state.change_theme("catppuccin", cx);
        });
        window.render_frame(cx);
        app.read_with(cx, |state, _| assert_eq!(state.theme_id, "catppuccin"));

        // Open and close Game Selector overlay
        window.click("switch-game-pill", cx);
        window.render_frame(cx);
        app.read_with(cx, |state, _| {
            assert_eq!(state.active_overlay, Some(ActiveOverlay::GameSelector));
        });
        assert!(window.try_find("gs-close").is_some());
        window.click("gs-close", cx);
        window.render_frame(cx);
        app.read_with(cx, |state, _| assert_eq!(state.active_overlay, None));
        assert!(window.try_find("gs-close").is_none());

        // Verify typography scale updates immediately and persists in ui_settings.json
        for (preset, _) in UI_SCALE_PRESETS {
            app.update(cx, |state, cx| {
                state.change_ui_scale(*preset, cx);
            });
            window.render_frame(cx);
            assert_eq!(cx.theme().font_size, px(effective_font_size(*preset)));
        }
        let persisted = core.load_ui_settings_sync();
        assert!((persisted.ui_scale - 1.30).abs() < 0.001);
    })
    .expect("update_window succeeded");
}

#[gpui_kit::test]
fn game_cover_cache_and_monogram_fallback_work(cx: &mut TestAppContext) {
    let (dir, core, runtime) = temp_core_and_runtime();
    let img_path = dir.path().join("custom_banner.png");
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(8, 8, Rgba([220, 80, 40, 255]));
    img.save(&img_path).expect("save banner png");

    let custom_info = core
        .set_game_cover_sync("nier_automata", img_path.to_str().unwrap())
        .expect("store game cover");
    assert!(custom_info.has_custom_cover);
    assert!(custom_info.cover_path.is_some());

    let decoded = decode_local_image_blocking(std::path::Path::new(
        custom_info.cover_path.as_ref().unwrap(),
    ))
    .expect("decode cached custom game cover");
    assert_eq!(decoded.size(0), gpui_kit::size(DevicePixels(8), DevicePixels(8)));

    assert_eq!(game_monogram("NieR: Automata"), "NA");
    assert_eq!(game_monogram("Hollow Knight: Silksong"), "HK");
    assert_eq!(game_monogram("Wolf's Limit Break - Patched EXE"), "WL");

    let removed = core
        .remove_game_cover_sync("nier_automata")
        .expect("remove game cover");
    assert!(!removed.has_custom_cover);

    let settings = UiSettings::default();
    cx.update(|cx| gpui_kit::init(cx));
    let mut view_entity = None;
    let window = cx.add_window(|window, cx| {
        let palette = apply_theme_with_scale(&settings.theme_id, settings.ui_scale, cx);
        let app = cx.new(|cx| {
            ModControlerApp::new(
                core.clone(),
                runtime.clone(),
                palette,
                settings.clone(),
                Some("nxm://nierautomata/mods/157/files/999".to_string()),
                window,
                cx,
            )
        });
        view_entity = Some(app.clone());
        TestRoot { inner: app }
    });
    let app = view_entity.expect("view initialized");
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        app.read_with(cx, |state, _| {
            assert!(state.pending_nxm.is_some());
            assert_eq!(state.active_overlay, Some(ActiveOverlay::NxmPrompt));
        });
    })
    .expect("nxm window update");
}

#[test]
fn pluralization_checkbox_and_tech_tag_helpers_work() {
    assert_eq!(plural(0, "mod", "mods"), "0 mods");
    assert_eq!(plural(1, "mod", "mods"), "1 mod");
    assert_eq!(plural(3, "mod", "mods"), "3 mods");

    assert_eq!(format_active_mods_summary(1, 1), "1 de 1 mod activo");
    assert_eq!(format_active_mods_summary(3, 12), "3 de 12 mods activos");
    assert_eq!(format_active_mods_summary(0, 0), "0 de 0 mods activos");

    assert!(!should_show_card_checkbox(false, false, 0));
    assert!(should_show_card_checkbox(true, false, 0));
    assert!(should_show_card_checkbox(false, true, 0));
    assert!(should_show_card_checkbox(false, false, 2));

    assert_eq!(
        split_mod_title_and_tech_tag("[pl000f] YoRHa Dress"),
        ("YoRHa Dress".to_string(), Some("pl000f".to_string()))
    );
    assert_eq!(
        split_mod_title_and_tech_tag("10H (pl000d) and 127-Type"),
        ("10H and 127-Type".to_string(), Some("pl000d".to_string()))
    );
    assert_eq!(
        split_mod_title_and_tech_tag("Gayle (pl010d) - No prosthetic"),
        ("Gayle - No prosthetic".to_string(), Some("pl010d".to_string()))
    );
    assert_eq!(
        split_mod_title_and_tech_tag("Virtuous Treaty [wp0200]"),
        ("Virtuous Treaty".to_string(), Some("wp0200".to_string()))
    );
    assert_eq!(
        split_mod_title_and_tech_tag("pl000d_Black_Kaine"),
        ("Black Kaine".to_string(), Some("pl000d".to_string()))
    );
    assert_eq!(
        split_mod_title_and_tech_tag("Simple Texture Mod"),
        ("Simple Texture Mod".to_string(), None)
    );
}

#[test]
fn small_thumbnails_fallback_and_blurred_headers_decode() {
    let dir = tempfile::tempdir().expect("tempdir");

    let tiny_path = dir.path().join("tiny.png");
    let tiny: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(32, 32, Rgba([100, 180, 220, 255]));
    tiny.save(&tiny_path).expect("save tiny png");
    let tiny_img = decode_local_image_blocking(&tiny_path).expect("decode tiny");
    assert!(!is_thumbnail_image_usable(&tiny_img));

    let crisp_path = dir.path().join("crisp.png");
    let crisp: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(64, 64, Rgba([100, 180, 220, 255]));
    crisp.save(&crisp_path).expect("save crisp png");
    let crisp_img = decode_local_image_blocking(&crisp_path).expect("decode crisp");
    assert!(is_thumbnail_image_usable(&crisp_img));

    let header_path = dir.path().join("header.png");
    let header: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(128, 64, Rgba([40, 90, 160, 255]));
    header.save(&header_path).expect("save header png");
    let blurred = decode_blurred_image_blocking(&header_path, 12.0).expect("decode blurred header");
    assert_eq!(blurred.size(0), gpui_kit::size(DevicePixels(128), DevicePixels(64)));
}

#[gpui_kit::test]
fn all_twelve_themes_meet_wcag_aa_contrast_and_button_tokens(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        for spec in THEMES {
            let p = Palette::from_id(spec.id);
            for (bg_name, bg) in [
                ("bg_primary", p.bg_primary),
                ("bg_secondary", p.bg_secondary),
                ("bg_card", p.bg_card),
            ] {
                let main_ratio = contrast_ratio_hsla(p.text_main, bg);
                assert!(
                    main_ratio >= 4.5,
                    "theme {} text_main vs {} ratio {:.2} < 4.5",
                    spec.id,
                    bg_name,
                    main_ratio
                );
                let muted_ratio = contrast_ratio_hsla(p.text_muted, bg);
                assert!(
                    muted_ratio >= 4.5,
                    "theme {} text_muted vs {} ratio {:.2} < 4.5",
                    spec.id,
                    bg_name,
                    muted_ratio
                );
                let accent_ratio = contrast_ratio_hsla(p.accent, bg);
                assert!(
                    accent_ratio >= 3.0,
                    "theme {} accent vs {} ratio {:.2} < 3.0",
                    spec.id,
                    bg_name,
                    accent_ratio
                );
            }
            let accent_fg_ratio = contrast_ratio_hsla(p.accent_fg, p.accent);
            assert!(
                accent_fg_ratio >= 4.5,
                "theme {} accent_fg vs accent ratio {:.2} < 4.5",
                spec.id,
                accent_fg_ratio
            );
            assert!(contrast_ratio_hsla(p.border_strong, p.bg_card) >= 3.0);
            assert!(contrast_ratio_hsla(p.switch_off, p.bg_card) >= 3.0);
            assert!(contrast_ratio_hsla(p.switch_thumb, p.switch_off) >= 3.0);

            apply_theme(spec.id, cx);
            assert_eq!(cx.theme().colors.button_primary, p.accent);
            assert_eq!(cx.theme().colors.switch, p.switch_off);
        }
    });
}

#[gpui_kit::test]
fn bulk_bar_toast_stack_and_reduce_motion_work(cx: &mut TestAppContext) {
    let (_dir, core, runtime) = temp_core_and_runtime();
    let settings = UiSettings::default();
    cx.update(|cx| gpui_kit::init(cx));

    let mut view_entity = None;
    let window = cx.add_window(|window, cx| {
        let palette = apply_theme_with_scale(&settings.theme_id, settings.ui_scale, cx);
        let app = cx.new(|cx| {
            ModControlerApp::new(
                core.clone(),
                runtime.clone(),
                palette,
                settings.clone(),
                None,
                window,
                cx,
            )
        });
        view_entity = Some(app.clone());
        TestRoot { inner: app }
    });
    let app = view_entity.expect("view initialized");

    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);

        // Barra masiva aparece con >= 1 selección y se limpia con Cancelar
        assert!(window.try_find("clear-selected").is_none());
        app.update(cx, |state, cx| {
            state.selected_mod_keys.insert(mod_key("2B", "DemoMod"));
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("clear-selected").is_some());
        window.click("clear-selected", cx);
        window.render_frame(cx);
        assert!(window.try_find("clear-selected").is_none());

        // Reducir movimiento sincroniza con GPUI y persiste en disco
        app.update(cx, |state, cx| {
            state.set_reduce_motion(true, cx);
        });
        assert!(cx.reduce_motion());
        assert!(core.load_ui_settings_sync().reduce_motion);

        // Toasts flotantes muestran pila y permiten cierre manual
        app.update(cx, |state, cx| {
            state.push_toast("success", "Mod activado", None, window, cx);
        });
        window.render_frame(cx);
        let tid = app.read_with(cx, |s, _| s.toasts[0].id);
        assert!(window.try_find(("toast-close", tid)).is_some());
        app.update(cx, |state, cx| {
            state.dismiss_toast(tid, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find(("toast-close", tid)).is_none());
    })
    .expect("bulk_bar_toast_stack_and_reduce_motion_work");
}

#[gpui_kit::test]
fn silent_refresh_avoids_loading_flicker_and_preserves_pinned_order(cx: &mut TestAppContext) {
    let (_dir, core, runtime) = temp_core_and_runtime();
    let settings = UiSettings::default();
    cx.update(|cx| gpui_kit::init(cx));

    let mut view_entity = None;
    let window = cx.add_window(|window, cx| {
        let palette = apply_theme_with_scale(&settings.theme_id, settings.ui_scale, cx);
        let app = cx.new(|cx| {
            ModControlerApp::new(
                core.clone(),
                runtime.clone(),
                palette,
                settings.clone(),
                None,
                window,
                cx,
            )
        });
        view_entity = Some(app.clone());
        TestRoot { inner: app }
    });
    let app = view_entity.expect("view initialized");

    cx.update_window(window.into(), |_, window, cx| {
        app.update(cx, |state, cx| {
            state.active_game_id = Some("nier_automata".to_string());
            state.request_tracker.select_game("nier_automata");

            let mut mods_map = HashMap::new();
            mods_map.insert(
                "Active First".to_string(),
                ModItem {
                    name: "Active First".to_string(),
                    category: "2B".to_string(),
                    is_active: true,
                    ..Default::default()
                },
            );
            mods_map.insert(
                "Beta Inactive".to_string(),
                ModItem {
                    name: "Beta Inactive".to_string(),
                    category: "2B".to_string(),
                    is_active: false,
                    ..Default::default()
                },
            );
            mods_map.insert(
                "Zeta Target".to_string(),
                ModItem {
                    name: "Zeta Target".to_string(),
                    category: "2B".to_string(),
                    is_active: false,
                    ..Default::default()
                },
            );

            let mut categories = HashMap::new();
            categories.insert("2B".to_string(), mods_map);
            state.catalog = Some(GameCatalog { categories });
            state.catalog_status = CatalogLoadStatus::Ready;
            state.reset_pinned_library_view();
            state.capture_pinned_order_if_needed();
            cx.notify();
        });
        window.render_frame(cx);

        app.read_with(cx, |state, _| {
            assert_eq!(state.catalog_status, CatalogLoadStatus::Ready);
            assert_eq!(
                state.pinned_mod_order,
                vec![
                    mod_key("2B", "Active First"),
                    mod_key("2B", "Beta Inactive"),
                    mod_key("2B", "Zeta Target"),
                ]
            );
        });
        let first_switch_id = SharedString::from(format!("sw-{}", mod_key("2B", "Active First")));
        assert!(window.try_find(first_switch_id.clone()).is_some());

        // Refresco silencioso: nunca regresa a CatalogLoadStatus::Loading ni borra pinned_mod_order
        app.update(cx, |state, cx| {
            state.refresh_active_game(window, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find(first_switch_id).is_some());
        app.read_with(cx, |state, _| {
            assert_eq!(state.catalog_status, CatalogLoadStatus::Ready);
            assert_eq!(state.pinned_mod_order.len(), 3);
        });

        // Al activar "Zeta Target", la tarjeta se queda en su lugar actual sin teletransportarse
        app.update(cx, |state, cx| {
            if let Some(ref mut cat) = state.catalog {
                if let Some(m) = cat
                    .categories
                    .get_mut("2B")
                    .and_then(|c| c.get_mut("Zeta Target"))
                {
                    m.is_active = true;
                }
            }
            cx.notify();
        });
        app.read_with(cx, |state, cx| {
            let names: Vec<String> = state
                .visible_filtered_mods_snapshot(cx)
                .into_iter()
                .map(|(_, name, _)| name)
                .collect();
            assert_eq!(names, vec!["Active First", "Beta Inactive", "Zeta Target"]);
        });

        // Tras resetear el orden fijado (ej. cambio de categoría/actualización manual), sube al bloque activo
        app.update(cx, |state, cx| {
            state.reset_pinned_library_view();
            state.capture_pinned_order_if_needed();
            cx.notify();
        });
        app.read_with(cx, |state, cx| {
            let names: Vec<String> = state
                .visible_filtered_mods_snapshot(cx)
                .into_iter()
                .map(|(_, name, _)| name)
                .collect();
            assert_eq!(names, vec!["Active First", "Zeta Target", "Beta Inactive"]);
        });
    })
    .expect("silent_refresh_avoids_loading_flicker_and_preserves_pinned_order");
}
