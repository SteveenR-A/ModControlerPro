use std::fs::{self, File};
use std::io::Write;
use tempfile::tempdir;

use tauri_app_lib::engine::catalog::{GameCatalog, ModItem};
use tauri_app_lib::engine::installer::ModInstaller;
use tauri_app_lib::engine::profiles::get_default_profiles;

#[test]
fn test_installer_activation_and_safe_reset() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("NieRAutomata");
    let fake_library_dir = root_path.join("library");

    // Simular estructura de juego
    let data_pl = fake_game_dir.join("data").join("pl");
    let data_wp = fake_game_dir.join("data").join("wp");
    fs::create_dir_all(&data_pl).unwrap();
    fs::create_dir_all(&data_wp).unwrap();

    // Archivo oficial del juego que NUNCA debe tocarse
    let cpk_file = fake_game_dir.join("data000.cpk");
    File::create(&cpk_file).unwrap().write_all(b"OFFICIAL CPK").unwrap();

    // Simular mod en biblioteca
    let mod_lucia_dir = fake_library_dir.join("2B").join("PGR Lucia");
    fs::create_dir_all(&mod_lucia_dir).unwrap();
    File::create(mod_lucia_dir.join("pl000d.dat")).unwrap().write_all(b"LUCIA DAT").unwrap();
    File::create(mod_lucia_dir.join("pl000d.dtt")).unwrap().write_all(b"LUCIA DTT").unwrap();

    let mut profile = get_default_profiles(root_path).into_iter().find(|p| p.id == "nier_automata").unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "PGR Lucia".to_string(),
        category: "2B".to_string(),
        files: vec!["pl000d.dat".to_string(), "pl000d.dtt".to_string()],
        source_archive: None,
        path: mod_lucia_dir.to_string_lossy().to_string(),
        is_active: false,
        is_orphaned: false,
        size_bytes: 100,
        is_adopted: false,
        quarantine_path: None,
        preview_image: None,
    });

    // 1. Activar Mod
    let res = ModInstaller::activate_mod(&profile, &catalog, "2B", "PGR Lucia").unwrap();
    assert!(res.success);
    assert_eq!(res.files_affected, 2);
    assert!(data_pl.join("pl000d.dat").exists());
    assert!(data_pl.join("pl000d.dtt").exists());

    // 2. Safe Vanilla Reset
    let reset_res = ModInstaller::safe_vanilla_reset(&profile).unwrap();
    assert!(reset_res.success);
    assert_eq!(reset_res.files_affected, 2);

    // Comprobar que los archivos inyectados se borraron
    assert!(!data_pl.join("pl000d.dat").exists());
    assert!(!data_pl.join("pl000d.dtt").exists());

    // Comprobar que el archivo oficial .cpk SIGUE INTACTO
    assert!(cpk_file.exists());
    let cpk_content = fs::read(&cpk_file).unwrap();
    assert_eq!(cpk_content, b"OFFICIAL CPK");
}
