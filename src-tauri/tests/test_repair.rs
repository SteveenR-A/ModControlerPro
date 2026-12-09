use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use tempfile::tempdir;

use tauri_app_lib::engine::catalog::{GameCatalog, ModItem};
use tauri_app_lib::engine::profiles::{GameCategory, GameEngineKind, GameProfile};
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
        nexus_domain: None,
        engine: GameEngineKind::Generic,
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
        recipe: None,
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
        nexus_domain: None,
        engine: GameEngineKind::Generic,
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
        recipe: None,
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

fn repair_fixture(files: &[&str]) -> (tempfile::TempDir, GameProfile, GameCatalog) {
    let temp = tempdir().unwrap();
    let mut profile = tauri_app_lib::engine::profiles::get_default_profiles(temp.path()).remove(0);
    profile.game_path = temp.path().join("game").to_string_lossy().into_owned();
    fs::create_dir_all(std::path::Path::new(&profile.game_path).join("data/pl")).unwrap();
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Costume".into(),
        category: "2B".into(),
        path: profile
            .get_library_dir()
            .join("2B/Costume")
            .to_string_lossy()
            .into_owned(),
        files: files.iter().map(|file| file.to_string()).collect(),
        is_orphaned: true,
        ..Default::default()
    });
    (temp, profile, catalog)
}

fn source_zip(temp: &std::path::Path, catalog: &mut GameCatalog, files: &[(&str, &[u8])]) {
    let archive = temp.join("source.zip");
    let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    catalog.get_mod_mut("2B", "Costume").unwrap().source_archive =
        Some(archive.to_string_lossy().into_owned());
}

#[test]
fn repair_preserves_variant_paths_inside_archive_wrappers() {
    let (temp, profile, mut catalog) = repair_fixture(&["Red/pl000d.dtt", "Blue/pl000d.dtt"]);
    catalog.get_mod_mut("2B", "Costume").unwrap().variants = vec![
        tauri_app_lib::engine::catalog::ModVariant {
            id: "red".into(),
            name: "Red".into(),
            files: vec!["pl000d.dtt".into()],
            ..Default::default()
        },
        tauri_app_lib::engine::catalog::ModVariant {
            id: "blue".into(),
            name: "Blue".into(),
            files: vec!["pl000d.dtt".into()],
            ..Default::default()
        },
    ];
    source_zip(
        temp.path(),
        &mut catalog,
        &[
            ("Wrapper/Red/pl000d.dtt", b"red"),
            ("Wrapper/Blue/pl000d.dtt", b"blue"),
            ("Wrapper/preview.png", b"preview"),
        ],
    );
    let summary = ModRepairEngine::repair_game(
        &profile,
        &mut catalog,
        &profile.get_library_dir().join("catalog.json"),
    )
    .unwrap();
    assert_eq!(summary.repaired_count, 1);
    let directory = profile.get_library_dir().join("2B/Costume");
    assert_eq!(fs::read(directory.join("Red/pl000d.dtt")).unwrap(), b"red");
    assert_eq!(
        fs::read(directory.join("Blue/pl000d.dtt")).unwrap(),
        b"blue"
    );
    assert!(!directory.join("pl000d.dtt").exists());
    assert!(!directory.join("Wrapper").exists());
    assert!(catalog.categories["2B"]["Costume"].has_library_files(&directory));
}

#[test]
fn repair_rejects_preview_only_archives_and_remains_retryable() {
    let (temp, profile, mut catalog) = repair_fixture(&["pl000d.dtt"]);
    source_zip(temp.path(), &mut catalog, &[("preview.png", b"preview")]);
    for _ in 0..2 {
        let summary = ModRepairEngine::repair_game(
            &profile,
            &mut catalog,
            &profile.get_library_dir().join("catalog.json"),
        )
        .unwrap();
        assert_eq!(summary.failed_count, 1);
        assert_eq!(summary.repaired_count, 0);
        assert!(catalog.categories["2B"]["Costume"].is_orphaned);
    }
    assert!(!profile.get_library_dir().join("catalog.json").exists());
    assert!(!profile.get_library_dir().join("2B/Costume").exists());
}

#[test]
fn rescue_requires_all_files_and_preserves_nested_paths() {
    let (_temp, profile, mut catalog) = repair_fixture(&["nested/pl000d.dtt", "nested/pl000d.dat"]);
    let source = std::path::Path::new(&profile.game_path).join("data/pl/nested");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("pl000d.dtt"), b"texture").unwrap();
    let cat_path = profile.get_library_dir().join("catalog.json");
    let partial = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path).unwrap();
    assert_eq!(partial.failed_count, 1);
    assert!(!profile.get_library_dir().join("2B/Costume").exists());
    fs::write(source.join("pl000d.dat"), b"model").unwrap();
    let complete = ModRepairEngine::repair_game(&profile, &mut catalog, &cat_path).unwrap();
    assert_eq!(complete.repaired_count, 1);
    assert_eq!(complete.results[0].recovered_from, "game_dir");
    assert_eq!(
        fs::read(
            profile
                .get_library_dir()
                .join("2B/Costume/nested/pl000d.dtt")
        )
        .unwrap(),
        b"texture"
    );
    assert_eq!(fs::read(source.join("pl000d.dat")).unwrap(), b"model");
}

#[test]
fn catalog_detects_partial_mods_but_previews_are_optional() {
    let (_temp, profile, mut catalog) = repair_fixture(&["pl000d.dtt", "preview.png"]);
    let directory = profile.get_library_dir().join("2B/Costume");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("preview.png"), b"preview").unwrap();
    catalog.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
    assert!(catalog.categories["2B"]["Costume"].is_orphaned);
    fs::write(directory.join("pl000d.dtt"), b"texture").unwrap();
    fs::remove_file(directory.join("preview.png")).unwrap();
    catalog.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
    assert!(!catalog.categories["2B"]["Costume"].is_orphaned);
    assert!(catalog.categories["2B"]["Costume"].preview_image.is_none());
}
