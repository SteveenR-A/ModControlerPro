use std::fs::{self, File};
use std::io::Write;
use tempfile::tempdir;

use tauri_app_lib::engine::adoption::AdoptionEngine;
use tauri_app_lib::engine::catalog::GameCatalog;
use tauri_app_lib::engine::profiles::get_default_profiles;

#[test]
fn test_adoption_of_untracked_game_files() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("NieRAutomata");
    let fake_library_dir = root_path.join("library");

    // Simular archivos sueltos pegados manualmente por el usuario en data/pl/
    let data_pl = fake_game_dir.join("data").join("pl");
    fs::create_dir_all(&data_pl).unwrap();

    File::create(data_pl.join("pl000d.dat")).unwrap().write_all(b"MANUAL 2B DAT").unwrap();
    File::create(data_pl.join("pl000d.dtt")).unwrap().write_all(b"MANUAL 2B DTT").unwrap();

    let mut profile = get_default_profiles(root_path).into_iter().find(|p| p.id == "nier_automata").unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let mut catalog = GameCatalog::default();

    // 1. Escanear huérfanos
    let untracked = AdoptionEngine::scan_untracked_mods(&profile, &catalog);
    assert_eq!(untracked.len(), 1);

    let group = &untracked[0];
    assert_eq!(group.suggested_category, "2B");
    assert_eq!(group.files.len(), 2);

    // 2. Adoptar mod
    let adopted_item = AdoptionEngine::adopt_group(
        &profile,
        group,
        Some("Traje 2B Adoptado de Prueba".to_string()),
        &mut catalog,
    ).unwrap();

    assert_eq!(adopted_item.name, "Traje 2B Adoptado de Prueba");
    assert_eq!(adopted_item.category, "2B");
    assert!(adopted_item.is_adopted);
    assert!(adopted_item.is_active);

    // 3. Comprobar que se guardó en la biblioteca interna
    let adopted_lib_dir = fake_library_dir.join("2B").join("Traje 2B Adoptado de Prueba");
    assert!(adopted_lib_dir.join("pl000d.dat").exists());
    assert!(adopted_lib_dir.join("pl000d.dtt").exists());

    // 4. Comprobar que un segundo escaneo ya no lo detecta como huérfano
    let second_scan = AdoptionEngine::scan_untracked_mods(&profile, &catalog);
    assert_eq!(second_scan.len(), 0);
}

#[test]
fn test_alice_base_files_not_scanned_as_untracked() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("AliceMadnessReturns");
    let fake_library_dir = root_path.join("library");

    // Simular estructura oficial de Alice: Madness Returns
    let win32 = fake_game_dir.join("Binaries").join("Win32");
    let config = fake_game_dir.join("AliceGame").join("Config");
    let cooked = fake_game_dir.join("AliceGame").join("CookedPC");
    fs::create_dir_all(&win32).unwrap();
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&cooked).unwrap();

    // Archivos oficiales base del juego
    File::create(win32.join("AliceMadnessReturns.exe")).unwrap().write_all(b"EXE").unwrap();
    File::create(win32.join("PhysXCore.dll")).unwrap().write_all(b"DLL").unwrap();
    File::create(win32.join("binkw32.dll")).unwrap().write_all(b"DLL").unwrap();
    File::create(win32.join("vorbisfile.dll")).unwrap().write_all(b"DLL").unwrap();
    File::create(config.join("DefaultEngine.ini")).unwrap().write_all(b"INI").unwrap();
    File::create(cooked.join("Startup.upk")).unwrap().write_all(b"UPK").unwrap();

    // Archivo de mod legítimo .tpf suelto en Win32
    File::create(win32.join("CustomSkin.tpf")).unwrap().write_all(b"TPF").unwrap();

    let mut profile = get_default_profiles(root_path).into_iter().find(|p| p.id == "alice_madness_returns").unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let catalog = GameCatalog::default();

    // Escanear huérfanos
    let untracked = AdoptionEngine::scan_untracked_mods(&profile, &catalog);

    // Solo debe encontrar el mod legítimo CustomSkin.tpf, NINGUNO de los archivos base oficiales
    assert_eq!(untracked.len(), 1);
    assert_eq!(untracked[0].suggested_name, "CustomSkin");
    assert_eq!(untracked[0].suggested_category, "TexMod");
}
