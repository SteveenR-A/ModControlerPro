pub mod commands;
pub use mcp_core::{engine, error};

use std::sync::Arc;
use tauri::Emitter;

use crate::commands::*;
use crate::engine::watcher::WatcherEvent;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    let hyprland = crate::engine::platform::is_hyprland(
        &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        &std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default(),
    );
    // Verified on Hyprland: the DMABUF compositor stalls while the page continues loading.
    // Apply before GTK/runtime threads start, and respect an explicit user override.
    #[cfg(target_os = "linux")]
    if hyprland && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    if hyprland {
        // Configure before GTK creates the window, avoiding a second decoration/size negotiation.
        for window in &mut context.config_mut().app.windows {
            window.decorations = false;
            window.min_width = Some(520.0);
            window.min_height = Some(360.0);
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            use tauri::Manager;
            let base_dir = crate::engine::platform::app_data_dir()?;
            let app_state =
                tauri::async_runtime::block_on(tauri::async_runtime::spawn_blocking(move || {
                    std::fs::create_dir_all(base_dir.join("library"))?;
                    std::fs::create_dir_all(base_dir.join("cache"))?;
                    Ok::<_, std::io::Error>(Arc::new(AppState::new(base_dir)))
                }))??;
            app.manage(app_state.clone());
            let handle = app.handle().clone();
            app_state
                .core
                .start_watcher(Arc::new(move |event| match event {
                    WatcherEvent::Status(status) => {
                        let _ = handle.emit("watcher-status", status);
                    }
                    WatcherEvent::GameStateChanged => {
                        let _ = handle.emit("game-state-changed", ());
                    }
                }))
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_games,
            diagnose_game,
            preview_activation,
            list_mod_sets,
            save_mod_set,
            delete_mod_set,
            get_watcher_status,
            list_backups,
            restore_backup,
            record_activity,
            get_activity,
            get_platform,
            get_graphics_mode,
            import_windows_library,
            save_vortex_path,
            get_catalog,
            get_game_state,
            analyze_archive,
            install_proposal,
            activate_mod,
            deactivate_category,
            deactivate_mod,
            safe_vanilla_reset,
            scan_vortex,
            batch_import_vortex,
            migrate_python,
            launch_game,
            delete_mod,
            rename_mod,
            toggle_reshade_proxy,
            save_game_path,
            export_game_image,
            export_steam_game_image,
            scan_untracked_mods,
            adopt_untracked_mods,
            get_reshade_status,
            toggle_reshade_black_screen,
            detect_steam_games,
            add_custom_game,
            remove_game_profile,
            pick_folder,
            pick_archive_file,
            pick_archive_files,
            pick_image_file,
            toggle_mod_component,
            set_mod_variant,
            set_mod_preview_image,
            remove_mod_preview_image,
            get_mod_image_data_url,
            save_mod_preview_base64,
            paste_mod_preview,
            open_app_data_dir,
            get_app_data_dir_path,
            repair_orphaned_mods,
            repair_single_mod,
        ])
        .run(context)
        .expect("error while running tauri application");
}
