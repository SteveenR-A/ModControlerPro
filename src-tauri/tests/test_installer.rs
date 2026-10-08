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
    File::create(&cpk_file)
        .unwrap()
        .write_all(b"OFFICIAL CPK")
        .unwrap();

    // Simular mod en biblioteca
    let mod_lucia_dir = fake_library_dir.join("2B").join("PGR Lucia");
    fs::create_dir_all(&mod_lucia_dir).unwrap();
    File::create(mod_lucia_dir.join("pl000d.dat"))
        .unwrap()
        .write_all(b"LUCIA DAT")
        .unwrap();
    File::create(mod_lucia_dir.join("pl000d.dtt"))
        .unwrap()
        .write_all(b"LUCIA DTT")
        .unwrap();

    let mut profile = get_default_profiles(root_path)
        .into_iter()
        .find(|p| p.id == "nier_automata")
        .unwrap();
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
fn test_nier_slot_directory_collision_preserves_unexpected_data() {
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
    File::create(rogue_dir1.join("nested.dat"))
        .unwrap()
        .write_all(b"ROGUE")
        .unwrap();

    // Simular mod de A2 en biblioteca
    let mod_yurie_dir = fake_library_dir.join("A2").join("Yurie");
    fs::create_dir_all(&mod_yurie_dir).unwrap();
    File::create(mod_yurie_dir.join("pl010d.dat"))
        .unwrap()
        .write_all(b"YURIE DAT")
        .unwrap();
    File::create(mod_yurie_dir.join("pl010d.dtt"))
        .unwrap()
        .write_all(b"YURIE DTT")
        .unwrap();

    let mut profile = get_default_profiles(root_path)
        .into_iter()
        .find(|p| p.id == "nier_automata")
        .unwrap();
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

    // An unexpected directory may contain user data; refuse the whole deployment.
    assert!(ModInstaller::activate_mod(&profile, &catalog, "A2", "Yurie").is_err());
    assert!(rogue_dir1.is_dir());
    assert_eq!(fs::read(rogue_dir1.join("nested.dat")).unwrap(), b"ROGUE");
    assert!(rogue_dir2.is_dir());
}

#[test]
fn test_replicant_installer_activation_and_safe_reset() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("NieR Replicant ver.1.22474487139");
    let fake_library_dir = root_path.join("library").join("nier_replicant");

    // Simular estructura de juego
    let data_chr = fake_game_dir.join("data").join("chr");
    let data_wp = fake_game_dir.join("data").join("wp");
    let data_dir = fake_game_dir.join("data");
    fs::create_dir_all(&data_chr).unwrap();
    fs::create_dir_all(&data_wp).unwrap();

    // Archivo oficial del juego que NUNCA debe ser eliminado por el Safe Reset
    let official_arc = data_dir.join("common.arc");
    File::create(&official_arc)
        .unwrap()
        .write_all(b"OFFICIAL BASE ARC ARCHIVE")
        .unwrap();

    // Simular mod en biblioteca (Papa Nier)
    let mod_papanier_dir = fake_library_dir.join("Chr").join("Papa Nier");
    fs::create_dir_all(&mod_papanier_dir).unwrap();
    File::create(mod_papanier_dir.join("chr0000.arc"))
        .unwrap()
        .write_all(b"PAPANIER ARC")
        .unwrap();

    let mut profile = get_default_profiles(root_path)
        .into_iter()
        .find(|p| p.id == "nier_replicant")
        .unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Papa Nier".to_string(),
        category: "Chr".to_string(),
        files: vec!["chr0000.arc".to_string()],
        source_archive: None,
        path: mod_papanier_dir.to_string_lossy().to_string(),
        is_active: false,
        is_orphaned: false,
        size_bytes: 500,
        is_adopted: false,
        quarantine_path: None,
        preview_image: None,
        ..Default::default()
    });

    // 1. Activar Mod
    let res = ModInstaller::activate_mod(&profile, &catalog, "Chr", "Papa Nier").unwrap();
    assert!(res.success);
    assert_eq!(res.files_affected, 1);
    assert!(data_chr.join("chr0000.arc").exists());
    assert_eq!(
        fs::read(data_chr.join("chr0000.arc")).unwrap(),
        b"PAPANIER ARC"
    );

    // 2. Safe Vanilla Reset
    let reset_res = ModInstaller::safe_vanilla_reset(&profile).unwrap();
    assert!(reset_res.success);
    assert_eq!(reset_res.files_affected, 1);

    // Comprobar que los archivos de mod inyectados se retiraron
    assert!(!data_chr.join("chr0000.arc").exists());

    // Comprobar que el archivo oficial .arc SIGUE 100% INTACTO
    assert!(official_arc.exists());
    assert_eq!(
        fs::read(&official_arc).unwrap(),
        b"OFFICIAL BASE ARC ARCHIVE"
    );
}

#[test]
fn test_nier_limit_break_cannot_replace_official_executable() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("NieRAutomata");
    let fake_library_dir = root_path.join("library");
    fs::create_dir_all(&fake_game_dir).unwrap();

    // 1. Crear el NieRAutomata.exe oficial
    let official_exe = fake_game_dir.join("NieRAutomata.exe");
    File::create(&official_exe)
        .unwrap()
        .write_all(b"OFFICIAL STEAM EXE")
        .unwrap();

    // 2. Simular mod de Wolf's Limit Break en Plugins
    let mod_limit_dir = fake_library_dir.join("Plugins").join("Wolf's Limit Break");
    fs::create_dir_all(&mod_limit_dir).unwrap();
    File::create(mod_limit_dir.join("NieRAutomata.exe"))
        .unwrap()
        .write_all(b"PATCHED LIMIT BREAK EXE")
        .unwrap();

    let mut profile = get_default_profiles(root_path)
        .into_iter()
        .find(|p| p.id == "nier_automata")
        .unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Wolf's Limit Break".to_string(),
        category: "Plugins".to_string(),
        files: vec!["NieRAutomata.exe".to_string()],
        source_archive: None,
        path: mod_limit_dir.to_string_lossy().to_string(),
        is_active: false,
        is_orphaned: false,
        size_bytes: 100,
        is_adopted: false,
        quarantine_path: None,
        preview_image: None,
        ..Default::default()
    });

    assert!(
        ModInstaller::activate_mod(&profile, &catalog, "Plugins", "Wolf's Limit Break").is_err()
    );
    assert_eq!(fs::read(&official_exe).unwrap(), b"OFFICIAL STEAM EXE");
    // Even an old backup must not replace the current official executable during reset.
    fs::write(
        fake_game_dir.join("NieRAutomata.exe.vanilla_backup"),
        b"OUTDATED BACKUP",
    )
    .unwrap();
    ModInstaller::safe_vanilla_reset(&profile).unwrap();
    assert_eq!(fs::read(&official_exe).unwrap(), b"OFFICIAL STEAM EXE");
}

#[test]
fn test_alice_installer_activation_deactivation_and_safe_reset() {
    let temp_root = tempdir().unwrap();
    let root_path = temp_root.path();

    let fake_game_dir = root_path.join("AliceMadnessReturns");
    let fake_library_dir = root_path.join("library");

    // 1. Simular estructura oficial de Alice: Madness Returns
    let win32 = fake_game_dir.join("Binaries").join("Win32");
    let config = fake_game_dir.join("AliceGame").join("Config");
    let cooked = fake_game_dir.join("AliceGame").join("CookedPC");
    fs::create_dir_all(&win32).unwrap();
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&cooked).unwrap();

    // Archivos oficiales base del juego
    File::create(win32.join("AliceMadnessReturns.exe")).unwrap().write_all(b"OFFICIAL EXE").unwrap();
    File::create(win32.join("PhysXCore.dll")).unwrap().write_all(b"OFFICIAL PHYSX").unwrap();
    File::create(config.join("DefaultEngine.ini")).unwrap().write_all(b"VANILLA ENGINE CONFIG").unwrap();
    File::create(cooked.join("Startup.upk")).unwrap().write_all(b"OFFICIAL STARTUP UPK").unwrap();

    // 2. Simular mod de Config en biblioteca
    let mod_config_dir = fake_library_dir.join("Config").join("Alice 60FPS Unlock");
    fs::create_dir_all(&mod_config_dir).unwrap();
    File::create(mod_config_dir.join("DefaultEngine.ini"))
        .unwrap()
        .write_all(b"MODDED 60FPS CONFIG")
        .unwrap();

    // 3. Simular mod de TexMod en biblioteca
    let mod_texmod_dir = fake_library_dir.join("TexMod").join("Late Dark Skin");
    fs::create_dir_all(&mod_texmod_dir).unwrap();
    File::create(mod_texmod_dir.join("Late_Skin.tpf"))
        .unwrap()
        .write_all(b"CUSTOM TPF SKIN")
        .unwrap();

    // 4. Simular mod de UPK en biblioteca
    let mod_upk_dir = fake_library_dir.join("Packages").join("Alice Custom Dress");
    fs::create_dir_all(&mod_upk_dir).unwrap();
    File::create(mod_upk_dir.join("Alice_CustomDress.upk"))
        .unwrap()
        .write_all(b"CUSTOM DRESS UPK")
        .unwrap();

    let mut profile = get_default_profiles(root_path)
        .into_iter()
        .find(|p| p.id == "alice_madness_returns")
        .unwrap();
    profile.game_path = fake_game_dir.to_string_lossy().to_string();
    profile.library_path = fake_library_dir.to_string_lossy().to_string();

    let hash_cache = tauri_app_lib::engine::hash_cache::HashCache::new(root_path.join("hash_cache.json"));

    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Alice 60FPS Unlock".to_string(),
        category: "Config".to_string(),
        files: vec!["DefaultEngine.ini".to_string()],
        path: mod_config_dir.to_string_lossy().to_string(),
        is_active: false,
        ..Default::default()
    });
    catalog.add_or_update(ModItem {
        name: "Late Dark Skin".to_string(),
        category: "TexMod".to_string(),
        files: vec!["Late_Skin.tpf".to_string()],
        path: mod_texmod_dir.to_string_lossy().to_string(),
        is_active: false,
        ..Default::default()
    });
    catalog.add_or_update(ModItem {
        name: "Alice Custom Dress".to_string(),
        category: "Packages".to_string(),
        files: vec!["Alice_CustomDress.upk".to_string()],
        path: mod_upk_dir.to_string_lossy().to_string(),
        is_active: false,
        ..Default::default()
    });

    // TEST A: Reconciliación en estado vanilla NO debe marcar como activo ningún mod
    catalog.reconcile_active_state(&profile, &hash_cache);
    assert!(
        !catalog.categories.get("Config").and_then(|m| m.get("Alice 60FPS Unlock")).unwrap().is_active,
        "Mod de Config no debe detectarse activo en juego vanilla"
    );
    assert!(
        !catalog.categories.get("TexMod").and_then(|m| m.get("Late Dark Skin")).unwrap().is_active,
        "Mod de TexMod no debe detectarse activo en juego vanilla"
    );
    assert!(
        !catalog.categories.get("Packages").and_then(|m| m.get("Alice Custom Dress")).unwrap().is_active,
        "Mod de Packages no debe detectarse activo en juego vanilla"
    );

    // TEST B: Activar Mod de Config y Mod de TexMod
    let res_cfg = ModInstaller::activate_mod(&profile, &catalog, "Config", "Alice 60FPS Unlock").unwrap();
    assert!(res_cfg.success);
    assert_eq!(fs::read(config.join("DefaultEngine.ini")).unwrap(), b"MODDED 60FPS CONFIG");

    let res_tex = ModInstaller::activate_mod(&profile, &catalog, "TexMod", "Late Dark Skin").unwrap();
    assert!(res_tex.success);
    assert!(win32.join("Late_Skin.tpf").exists());

    catalog.reconcile_active_state(&profile, &hash_cache);
    assert!(
        catalog.categories.get("Config").and_then(|m| m.get("Alice 60FPS Unlock")).unwrap().is_active,
        "Mod de Config debe estar activo tras activación"
    );
    assert!(
        catalog.categories.get("TexMod").and_then(|m| m.get("Late Dark Skin")).unwrap().is_active,
        "Mod de TexMod debe estar activo tras activación"
    );

    // TEST C: Desactivar Mod de Config -> debe restaurar el archivo original y desmarcarse como activo
    let deact_cfg = ModInstaller::deactivate_mod(&profile, &catalog, "Config", "Alice 60FPS Unlock").unwrap();
    assert!(deact_cfg.success);
    assert_eq!(
        fs::read(config.join("DefaultEngine.ini")).unwrap(),
        b"VANILLA ENGINE CONFIG",
        "DefaultEngine.ini debe restaurarse a vanilla"
    );

    catalog.reconcile_active_state(&profile, &hash_cache);
    assert!(
        !catalog.categories.get("Config").and_then(|m| m.get("Alice 60FPS Unlock")).unwrap().is_active,
        "Mod de Config DEBE quedar desmarcado tras desactivar"
    );
    assert!(
        catalog.categories.get("TexMod").and_then(|m| m.get("Late Dark Skin")).unwrap().is_active,
        "Mod de TexMod debe seguir activo"
    );

    // TEST D: Activar todos y luego ejecutar Safe Vanilla Reset
    ModInstaller::activate_mod(&profile, &catalog, "Config", "Alice 60FPS Unlock").unwrap();
    ModInstaller::activate_mod(&profile, &catalog, "Packages", "Alice Custom Dress").unwrap();
    assert!(cooked.join("Alice_CustomDress.upk").exists());

    let reset_res = ModInstaller::safe_vanilla_reset(&profile).unwrap();
    assert!(reset_res.success);

    // Archivos de mods eliminados/restaurados
    assert!(!win32.join("Late_Skin.tpf").exists(), "Late_Skin.tpf debió eliminarse con Safe Reset");
    assert!(!cooked.join("Alice_CustomDress.upk").exists(), "Alice_CustomDress.upk debió eliminarse con Safe Reset");
    assert_eq!(
        fs::read(config.join("DefaultEngine.ini")).unwrap(),
        b"VANILLA ENGINE CONFIG",
        "DefaultEngine.ini debió restaurarse con Safe Reset"
    );
    // Archivos oficiales intactos
    assert_eq!(fs::read(win32.join("AliceMadnessReturns.exe")).unwrap(), b"OFFICIAL EXE");
    assert_eq!(fs::read(win32.join("PhysXCore.dll")).unwrap(), b"OFFICIAL PHYSX");
    assert_eq!(fs::read(cooked.join("Startup.upk")).unwrap(), b"OFFICIAL STARTUP UPK");

    // En el catálogo todo debe reconciliarse como inactivo
    catalog.reconcile_active_state(&profile, &hash_cache);
    assert!(
        !catalog.categories.get("Config").and_then(|m| m.get("Alice 60FPS Unlock")).unwrap().is_active,
        "Mod de Config debe ser inactivo tras Safe Reset"
    );
    assert!(
        !catalog.categories.get("TexMod").and_then(|m| m.get("Late Dark Skin")).unwrap().is_active,
        "Mod de TexMod debe ser inactivo tras Safe Reset"
    );
    assert!(
        !catalog.categories.get("Packages").and_then(|m| m.get("Alice Custom Dress")).unwrap().is_active,
        "Mod de Packages debe ser inactivo tras Safe Reset"
    );
}
