pub mod commands;
pub mod engine;
pub mod error;

use std::path::PathBuf;
use std::sync::Arc;

use crate::commands::*;
use crate::engine::watcher::ModWatcher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let base_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\Documentos\\MOD"));
    let app_state = Arc::new(AppState::new(base_dir));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();
            let watch_paths = vec![
                PathBuf::from("C:\\Program Files (x86)\\Steam\\steamapps\\common\\NieRAutomata\\data\\pl"),
                PathBuf::from("C:\\Program Files (x86)\\Steam\\steamapps\\common\\NieRAutomata\\data\\wp"),
            ];
            ModWatcher::spawn_watcher(handle, watch_paths);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_games,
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
            scan_untracked_mods,
            adopt_untracked_mods,
            get_reshade_status,
            toggle_reshade_black_screen,
            detect_steam_games,
            add_custom_game,
            remove_game_profile,
            pick_folder,
            pick_archive_file,
            pick_image_file,
            set_mod_preview_image,
            remove_mod_preview_image,
            get_mod_image_data_url,
            save_mod_preview_base64,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
