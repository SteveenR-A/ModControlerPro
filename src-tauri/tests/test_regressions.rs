use std::{fs, io::Write, path::Path};
use tauri_app_lib::{
    commands::AppState,
    engine::{
        catalog::{GameCatalog, ModComponent, ModItem, ModVariant},
        detector::FileMapping,
        extractor::Extractor,
        installer::ModInstaller,
        profiles::{get_default_profiles, GameProfile},
        watcher::ModWatcher,
    },
};
use tempfile::tempdir;

fn profile(root: &Path) -> GameProfile {
    let mut p = get_default_profiles(root)
        .into_iter()
        .find(|p| p.id == "nier_automata")
        .unwrap();
    p.game_path = root.join("game").to_string_lossy().into_owned();
    p.process_names.clear();
    fs::create_dir_all(&p.game_path).unwrap();
    p
}
fn item(root: &Path, category: &str, name: &str, files: &[(&str, &[u8])]) -> ModItem {
    let dir = root.join(category).join(name);
    for (file, bytes) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    ModItem {
        name: name.into(),
        category: category.into(),
        path: dir.to_string_lossy().into_owned(),
        files: files.iter().map(|(f, _)| f.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn mixed_pack_routes_outfit_and_weapon_to_separate_directories() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    let mut pack = item(
        temp.path(),
        "2B",
        "Pack",
        &[("pl000d.dat", b"outfit"), ("wp0000.dat", b"weapon")],
    );
    pack.components = vec![ModComponent {
        id: "weapon".into(),
        name: "Weapon".into(),
        category: "Weapon".into(),
        files: vec!["wp0000.dat".into()],
        is_active: true,
        ..Default::default()
    }];
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(pack);
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    assert_eq!(
        fs::read(game.join("data/pl/pl000d.dat")).unwrap(),
        b"outfit"
    );
    assert_eq!(
        fs::read(game.join("data/wp/wp0000.dat")).unwrap(),
        b"weapon"
    );
    assert!(!game.join("data/pl/wp0000.dat").exists());
    assert!(!game.join("data/wp/pl000d.dat").exists());
    ModInstaller::deactivate_mod(&p, &catalog, "2B", "Pack").unwrap();
    assert!(!game.join("data/wp/wp0000.dat").exists());
}

#[test]
fn deactivating_one_plugin_preserves_other_plugins_and_reshade() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "Plugins",
        "LodMod",
        &[("LodMod.ini", b"lod")],
    ));
    catalog.add_or_update(item(temp.path(), "Plugins", "WAX", &[("wax.dll", b"wax")]));
    fs::write(game.join("dxgi.dll"), b"external reshade").unwrap();
    ModInstaller::activate_mod(&p, &catalog, "Plugins", "LodMod").unwrap();
    ModInstaller::activate_mod(&p, &catalog, "Plugins", "WAX").unwrap();
    ModInstaller::deactivate_mod(&p, &catalog, "Plugins", "LodMod").unwrap();
    assert!(!game.join("LodMod.ini").exists());
    assert_eq!(fs::read(game.join("wax.dll")).unwrap(), b"wax");
    assert_eq!(
        fs::read(game.join("dxgi.dll")).unwrap(),
        b"external reshade"
    );
}

#[test]
fn selected_variant_is_the_only_variant_deployed_and_can_be_switched() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let mut pack = item(
        temp.path(),
        "2B",
        "Pack",
        &[("Option A/pl000d.dat", b"A"), ("Option B/pl000d.dat", b"B")],
    );
    pack.variants = vec![
        ModVariant {
            id: "a".into(),
            name: "Option A".into(),
            files: vec!["pl000d.dat".into()],
            ..Default::default()
        },
        ModVariant {
            id: "b".into(),
            name: "Option B".into(),
            files: vec!["pl000d.dat".into()],
            ..Default::default()
        },
    ];
    pack.active_variant_id = Some("a".into());
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(pack);
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    let target = Path::new(&p.game_path).join("data/pl/pl000d.dat");
    assert_eq!(fs::read(&target).unwrap(), b"A");
    assert!(!Path::new(&p.game_path).join("data/pl/Option B").exists());
    catalog.get_mod_mut("2B", "Pack").unwrap().active_variant_id = Some("b".into());
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"B");
    catalog.reconcile_active_state(
        &p,
        &tauri_app_lib::engine::hash_cache::HashCache::new(temp.path().join("hash.json")),
    );
    assert!(catalog.get_mod_mut("2B", "Pack").unwrap().is_active);
}

#[test]
fn preflight_failure_preserves_previous_slot_and_unmanaged_file() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "2B",
        "First",
        &[("pl000d.dat", b"first")],
    ));
    catalog.add_or_update(item(
        temp.path(),
        "2B",
        "Second",
        &[("pl000d.dat", b"second"), ("pl0000.dat", b"new")],
    ));
    ModInstaller::activate_mod(&p, &catalog, "2B", "First").unwrap();
    fs::write(game.join("data/pl/pl0000.dat"), b"external").unwrap();
    assert!(ModInstaller::activate_mod(&p, &catalog, "2B", "Second").is_err());
    assert_eq!(fs::read(game.join("data/pl/pl000d.dat")).unwrap(), b"first");
    assert_eq!(
        fs::read(game.join("data/pl/pl0000.dat")).unwrap(),
        b"external"
    );
}

#[test]
fn reset_preserves_official_archives_and_external_root_hooks() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    fs::create_dir_all(game.join("data/pl")).unwrap();
    fs::write(game.join("data/pl/pl000d.cpk"), b"official").unwrap();
    fs::write(game.join("data/pl/pl000d.pak"), b"official pak").unwrap();
    fs::write(game.join("data/pl/pl000d.dat"), b"loose mod").unwrap();
    fs::write(game.join("dxgi.dll"), b"external hook").unwrap();
    ModInstaller::safe_vanilla_reset(&p).unwrap();
    assert_eq!(
        fs::read(game.join("data/pl/pl000d.cpk")).unwrap(),
        b"official"
    );
    assert_eq!(
        fs::read(game.join("data/pl/pl000d.pak")).unwrap(),
        b"official pak"
    );
    assert_eq!(fs::read(game.join("dxgi.dll")).unwrap(), b"external hook");
    assert!(!game.join("data/pl/pl000d.dat").exists());
    assert!(!game.join("library").exists());
    assert!(p.get_library_dir().join(".quarantine").exists());
}

#[test]
fn external_edit_is_preserved_on_deactivation_and_reset() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "2B",
        "Pack",
        &[("pl000d.dat", b"original")],
    ));
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    let target = Path::new(&p.game_path).join("data/pl/pl000d.dat");
    fs::write(&target, b"user edit").unwrap();
    assert!(ModInstaller::safe_vanilla_reset(&p).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"user edit");
    let deact = ModInstaller::deactivate_mod(&p, &catalog, "2B", "Pack").unwrap();
    assert!(deact.success);
    assert!(deact.message.contains("pl000d.dat"));
    assert_eq!(fs::read(target).unwrap(), b"user edit");
}

#[test]
fn archive_uses_exact_paths_and_preserves_variant_directories() {
    let temp = tempdir().unwrap();
    let archive = temp.path().join("variants.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for (path, content) in [("Option A/pl000d.dat", b"A"), ("Option B/pl000d.dat", b"B")] {
        writer
            .start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap();
    let mapping = |name: &str| FileMapping {
        internal_path: format!("Option {name}/pl000d.dat"),
        file_name: "pl000d.dat".into(),
        target_relative_path: "data/pl/pl000d.dat".into(),
    };
    let single = temp.path().join("single");
    Extractor::extract_archive(&archive, &single, &[mapping("B")]).unwrap();
    assert_eq!(fs::read(single.join("pl000d.dat")).unwrap(), b"B");
    let both = temp.path().join("both");
    Extractor::extract_archive(&archive, &both, &[mapping("A"), mapping("B")]).unwrap();
    assert_eq!(fs::read(both.join("Option A/pl000d.dat")).unwrap(), b"A");
    assert_eq!(fs::read(both.join("Option B/pl000d.dat")).unwrap(), b"B");
    assert!(Extractor::extract_archive(&archive, &single, &[mapping("Missing")]).is_err());
    assert_eq!(fs::read(single.join("pl000d.dat")).unwrap(), b"B");
}

#[test]
fn corrupt_catalog_is_reported_and_preserved() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("catalog.json");
    fs::write(&path, b"{\"categories\":").unwrap();
    assert!(GameCatalog::load_or_create(&path).is_err());
    assert_eq!(fs::read(path).unwrap(), b"{\"categories\":");
}

#[test]
fn concurrent_catalog_updates_are_serialized_per_game() {
    let temp = tempdir().unwrap();
    let state = AppState::new(temp.path().into());
    let path = temp.path().join("catalog.json");
    std::thread::scope(|scope| {
        for n in 0..8 {
            let state = &state;
            let path = &path;
            scope.spawn(move || {
                let lock = state.catalog_lock("game").unwrap();
                let _guard = lock.lock().unwrap();
                let mut catalog = GameCatalog::load_or_create(path).unwrap();
                catalog.add_or_update(ModItem {
                    name: n.to_string(),
                    category: "Mods".into(),
                    ..Default::default()
                });
                catalog.save(path).unwrap();
            });
        }
    });
    assert_eq!(
        GameCatalog::load_or_create(&path).unwrap().categories["Mods"].len(),
        8
    );
    assert!(!std::sync::Arc::ptr_eq(
        &state.catalog_lock("a").unwrap(),
        &state.catalog_lock("b").unwrap()
    ));
}

#[test]
fn watcher_paths_follow_profiles_instead_of_fixed_steam_locations() {
    let temp = tempdir().unwrap();
    let mut p = profile(temp.path());
    assert_eq!(
        ModWatcher::paths(&[p.clone()]),
        vec![Path::new(&p.game_path).canonicalize().unwrap()]
    );
    let custom = temp.path().join("another drive");
    fs::create_dir_all(&custom).unwrap();
    p.game_path = custom.to_string_lossy().into_owned();
    assert_eq!(
        ModWatcher::paths(&[p.clone(), p]),
        vec![custom.canonicalize().unwrap()]
    );
}

#[test]
fn atomic_replacement_does_not_modify_vortex_hardlink_source() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "2B",
        "Pack",
        &[("pl000d.dat", b"original")],
    ));
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    let target = Path::new(&p.game_path).join("data/pl/pl000d.dat");
    let vortex = temp.path().join("vortex.dat");
    fs::hard_link(&target, &vortex).unwrap();
    fs::write(
        Path::new(&catalog.categories["2B"]["Pack"].path).join("pl000d.dat"),
        b"updated",
    )
    .unwrap();
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    assert_eq!(fs::read(vortex).unwrap(), b"original");
    assert_eq!(fs::read(target).unwrap(), b"updated");
}

#[test]
#[cfg(windows)]
fn manifest_write_failure_rolls_back_changed_game_files() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "2B",
        "Pack",
        &[("pl000d.dat", b"original")],
    ));
    ModInstaller::activate_mod(&p, &catalog, "2B", "Pack").unwrap();
    let manifest = fs::read_dir(p.get_library_dir().join("deployments"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let original_manifest = fs::read(&manifest).unwrap();
    let mut permissions = fs::metadata(&manifest).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&manifest, permissions).unwrap();
    fs::write(
        Path::new(&catalog.categories["2B"]["Pack"].path).join("pl000d.dat"),
        b"updated",
    )
    .unwrap();
    let result = ModInstaller::activate_mod(&p, &catalog, "2B", "Pack");
    let mut permissions = fs::metadata(&manifest).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&manifest, permissions).unwrap();
    assert!(result.is_err());
    assert_eq!(
        fs::read(Path::new(&p.game_path).join("data/pl/pl000d.dat")).unwrap(),
        b"original"
    );
    assert_eq!(fs::read(&manifest).unwrap(), original_manifest);
}

#[test]
fn reshade_preserves_shaders_and_restores_previous_settings() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    fs::write(
        game.join("ReShade.ini"),
        b"[GENERAL]\nCurrentPresetPath=previous.ini\nUserSetting=1\n",
    )
    .unwrap();
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "ReShade",
        "Preset",
        &[
            ("Cinema.ini", b"preset"),
            ("reshade-shaders/Shaders/effect.fx", b"shader"),
            ("reshade-shaders/Textures/lut.png", b"texture"),
        ],
    ));
    ModInstaller::activate_mod(&p, &catalog, "ReShade", "Preset").unwrap();
    assert!(fs::read_to_string(game.join("ReShade.ini"))
        .unwrap()
        .contains("Cinema.ini"));
    assert_eq!(
        fs::read(game.join("reshade-shaders/Shaders/effect.fx")).unwrap(),
        b"shader"
    );
    assert_eq!(
        fs::read(game.join("reshade-shaders/Textures/lut.png")).unwrap(),
        b"texture"
    );
    ModInstaller::deactivate_mod(&p, &catalog, "ReShade", "Preset").unwrap();
    assert_eq!(
        fs::read(game.join("ReShade.ini")).unwrap(),
        b"[GENERAL]\nCurrentPresetPath=previous.ini\nUserSetting=1\n"
    );
    assert!(!game.join("Cinema.ini").exists());
}

#[test]
fn disabling_a_registered_proxy_keeps_ownership_and_can_be_deactivated() {
    let temp = tempdir().unwrap();
    let p = profile(temp.path());
    let game = Path::new(&p.game_path);
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(item(
        temp.path(),
        "Plugins",
        "Hook",
        &[("dxgi.dll", b"hook")],
    ));
    ModInstaller::activate_mod(&p, &catalog, "Plugins", "Hook").unwrap();
    let enabled = game.join("dxgi.dll");
    let disabled = game.join("dxgi.dll.disabled");
    ModInstaller::relocate_proxy(&p, &enabled, &disabled).unwrap();
    ModInstaller::deactivate_mod(&p, &catalog, "Plugins", "Hook").unwrap();
    assert!(!enabled.exists());
    assert!(!disabled.exists());
}
