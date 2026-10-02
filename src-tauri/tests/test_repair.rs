use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use tempfile::tempdir;

use tauri_app_lib::engine::catalog::{GameCatalog, ModItem};
use tauri_app_lib::engine::profiles::{GameCategory, GameProfile};
use tauri_app_lib::engine::repair::ModRepairEngine;

#[test]
fn test_repair_relocated_strategy() {
    let tmp = tempdir().unwrap();
    let lib_dir = tmp.path().join("library").join("test_game");
    let mod_dir = lib_dir.join("Costumes").join("Hero Outfit");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(mod_dir.join("hero.dat"), b"fake dat").unwrap();
    fs::write(mod_dir.join("preview.png"), b"fake png").unwrap();

    let profile = GameProfile {
        id: "test_game".to_string(),
        name: "Test Game".to_string(),
        icon: "Gamepad".to_string(),
        banner_color: "#123456".to_string(),
        banner_image: None,
        steam_app_id: None,
        process_names: vec![],
        game_path: tmp.path().join("game").to_string_lossy().to_string(),
        direct_executable: None,
        vortex_downloads: None,
        library_path: lib_dir.to_string_lossy().to_string(),
        categories: vec![GameCategory {
            id: "Costumes".to_string(),
            label: "Costumes".to_string(),
            target_dir: "mods/costumes".to_string(),
            file_patterns: vec!["*.dat".to_string()],
            primary_file: "hero.dat".to_string(),
            slot_based: false,
        }],
        safe_reset_targets: vec![],
        supports_reshade: false,
        supports_vortex_bridge: false,
        is_installed: true,
    };

    let mut catalog = GameCatalog::default();
    let mut mods = HashMap::new();
    mods.insert(
        "Hero Outfit".to_string(),
        ModItem {
            name: "Hero Outfit".to_string(),
            category: "Costumes".to_string(),
            files: vec!["hero.dat".to_string()],
            source_archive: None,
            path: "C:\\NonExistentPath\\OldFolder".to_string(),
            is_active: false,
            is_orphaned: true,
            size_bytes: 0,
            is_adopted: false,
            quarantine_path: None,
            preview_image: None,
            ..Default::default()
        },
    );
    catalog.categories.insert("Costumes".to_string(), mods);

    let cat_path = lib_dir.join("catalog.json");
    let summary = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path).unwrap();

    assert_eq!(summary.repaired_count, 1);
    assert_eq!(summary.failed_count, 0);
    assert_eq!(summary.results[0].recovered_from, "relocated");

    let updated_mod = catalog
        .categories
        .get("Costumes")
        .unwrap()
        .get("Hero Outfit")
        .unwrap();
    assert!(!updated_mod.is_orphaned);
    assert_eq!(updated_mod.path, mod_dir.to_string_lossy().to_string());
    assert!(updated_mod.preview_image.is_some());
}

#[test]
fn test_repair_from_zip_archive_strategy() {
    let tmp = tempdir().unwrap();
    let lib_dir = tmp.path().join("library").join("rpg_game");
    let downloads_dir = tmp.path().join("vortex_downloads");
    fs::create_dir_all(&downloads_dir).unwrap();

    // Crear un archivo zip real para el test
    let zip_path = downloads_dir.join("ArmorMod-1-0.zip");
    {
        let file = File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();

        zip.start_file("armor.dat", options).unwrap();
        zip.write_all(b"armor data content").unwrap();

        zip.start_file("preview.png", options).unwrap();
        zip.write_all(b"preview image bytes").unwrap();

        zip.finish().unwrap();
    }

    let profile = GameProfile {
        id: "rpg_game".to_string(),
        name: "RPG Game".to_string(),
        icon: "Shield".to_string(),
        banner_color: "#abcdef".to_string(),
        banner_image: None,
        steam_app_id: None,
        process_names: vec![],
        game_path: tmp.path().join("game").to_string_lossy().to_string(),
        direct_executable: None,
        vortex_downloads: Some(downloads_dir.to_string_lossy().to_string()),
        library_path: lib_dir.to_string_lossy().to_string(),
        categories: vec![GameCategory {
            id: "Armor".to_string(),
            label: "Armor".to_string(),
            target_dir: "data/armor".to_string(),
            file_patterns: vec!["*.dat".to_string()],
            primary_file: "armor.dat".to_string(),
            slot_based: false,
        }],
        safe_reset_targets: vec![],
        supports_reshade: false,
        supports_vortex_bridge: true,
        is_installed: true,
    };

    let mut catalog = GameCatalog::default();
    let mut mods = HashMap::new();
    mods.insert(
        "ArmorMod".to_string(),
        ModItem {
            name: "ArmorMod".to_string(),
            category: "Armor".to_string(),
            files: vec!["armor.dat".to_string()],
            source_archive: Some(zip_path.to_string_lossy().to_string()),
            path: "C:\\DeletedPath\\ArmorMod".to_string(),
            is_active: false,
            is_orphaned: true,
            size_bytes: 0,
            is_adopted: false,
            quarantine_path: None,
            preview_image: None,
            ..Default::default()
        },
    );
    catalog.categories.insert("Armor".to_string(), mods);

    let cat_path = lib_dir.join("catalog.json");
    let summary = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path).unwrap();

    assert_eq!(summary.repaired_count, 1);
    assert_eq!(summary.results[0].recovered_from, "source_archive");

    let restored_mod = catalog
        .categories
        .get("Armor")
        .unwrap()
        .get("ArmorMod")
        .unwrap();
    assert!(!restored_mod.is_orphaned);
    assert!(std::path::Path::new(&restored_mod.path).exists());
    assert!(std::path::Path::new(&restored_mod.path)
        .join("armor.dat")
        .exists());
}

#[test]
fn test_repair_nier_live_catalog() {
    let cat_path = std::path::PathBuf::from("library")
        .join("nier_automata")
        .join("catalog.json");
    if !cat_path.exists() {
        return;
    }

    let base_dir = std::path::PathBuf::from(".");
    let profiles = tauri_app_lib::engine::profiles::load_profiles(&base_dir);
    let nier_profile = profiles.into_iter().find(|p| p.id == "nier_automata");
    if let Some(profile) = nier_profile {
        let mut catalog = GameCatalog::load_or_create(&cat_path).unwrap();
        let summary = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path).unwrap();
        println!("Resumen de auto-reparación NieR: {:?}", summary);
        assert_eq!(summary.failed_count, 0, "No debe fallar ninguna reparación");
    }
}
