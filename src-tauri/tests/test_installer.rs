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
        ..Default::default()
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

#[test]
fn test_nier_slot_directory_collision_recovery() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("NieRAutomata");
    let fake_library_dir = root_path.join("library");

    let data_pl = fake_game_dir.join("data").join("pl");
    fs::create_dir_all(&data_pl).unwrap();

    // Simular que existían carpetas erróneas con nombre de archivo (el bug reportado)
    let rogue_dir1 = data_pl.join("pl010d.dat");
    let rogue_dir2 = data_pl.join("pl010d.dtt");
    fs::create_dir_all(&rogue_dir1).unwrap();
    fs::create_dir_all(&rogue_dir2).unwrap();
    File::create(rogue_dir1.join("nested.dat")).unwrap().write_all(b"ROGUE").unwrap();

    // Simular mod de A2 en biblioteca
    let mod_yurie_dir = fake_library_dir.join("A2").join("Yurie");
    fs::create_dir_all(&mod_yurie_dir).unwrap();
    File::create(mod_yurie_dir.join("pl010d.dat")).unwrap().write_all(b"YURIE DAT").unwrap();
    File::create(mod_yurie_dir.join("pl010d.dtt")).unwrap().write_all(b"YURIE DTT").unwrap();

    let mut profile = get_default_profiles(root_path).into_iter().find(|p| p.id == "nier_automata").unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Yurie".to_string(),
        category: "A2".to_string(),
        files: vec!["pl010d.dat".to_string(), "pl010d.dtt".to_string()],
        source_archive: None,
        path: mod_yurie_dir.to_string_lossy().to_string(),
        is_active: false,
        is_orphaned: false,
        size_bytes: 200,
        is_adopted: false,
        quarantine_path: None,
        preview_image: None,
        ..Default::default()
    });

    // Activar Mod: debe limpiar las carpetas erróneas y copiar los archivos reales correctamente
    let res = ModInstaller::activate_mod(&profile, &catalog, "A2", "Yurie").unwrap();
    assert!(res.success);
    assert_eq!(res.files_affected, 2);

    let installed_dat = data_pl.join("pl010d.dat");
    let installed_dtt = data_pl.join("pl010d.dtt");
    assert!(installed_dat.is_file());
    assert!(installed_dtt.is_file());
    assert_eq!(fs::read(&installed_dat).unwrap(), b"YURIE DAT");
    assert_eq!(fs::read(&installed_dtt).unwrap(), b"YURIE DTT");
}
