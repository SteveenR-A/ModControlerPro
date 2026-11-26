use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat};
use std::{fs, io::Cursor, path::Path};
use tauri_app_lib::engine::{
    backups,
    catalog::{GameCatalog, ModItem},
    diagnostics, images,
    installer::ModInstaller,
    mod_sets::{self, ModReference, ModSet},
    profiles::{get_default_profiles, GameProfile},
    recovery,
};

fn fixture(root: &Path) -> (GameProfile, GameCatalog) {
    let mut profile = get_default_profiles(root).remove(0);
    profile.game_path = root.join("game").to_string_lossy().into_owned();
    profile.process_names.clear();
    fs::create_dir_all(&profile.game_path).unwrap();
    let directory = profile.get_library_dir().join("2B/Skin");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("pl000d.dtt"), b"mod").unwrap();
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Skin".into(),
        category: "2B".into(),
        path: directory.to_string_lossy().into_owned(),
        files: vec!["pl000d.dtt".into()],
        ..Default::default()
    });
    catalog
        .save(&profile.get_library_dir().join("catalog.json"))
        .unwrap();
    (profile, catalog)
}

fn encoded(format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(4, 3)
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn real_png_jpeg_webp_gif_bmp_are_converted_and_survive_reload() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, _) = fixture(temp.path());
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Gif,
        ImageFormat::Bmp,
    ] {
        let data = images::from_base64(&format!(
            "data:image/other;base64,{}",
            STANDARD.encode(encoded(format))
        ))
        .unwrap();
        assert_eq!(image::guess_format(&data).unwrap(), ImageFormat::Png);
        assert_eq!(
            image::guess_format(&images::jpeg(&data).unwrap()).unwrap(),
            ImageFormat::Jpeg
        );
        images::store(&profile, "2B", "Skin", &data).unwrap();
        let catalog =
            GameCatalog::load_or_create(&profile.get_library_dir().join("catalog.json")).unwrap();
        let path = catalog.categories["2B"]["Skin"]
            .preview_image
            .as_ref()
            .unwrap();
        assert!(images::data_url(Path::new(path))
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert_eq!(
            image::load_from_memory(&fs::read(path).unwrap())
                .unwrap()
                .width(),
            4
        );
    }
}

#[test]
fn corrupt_or_oversized_inputs_never_replace_the_previous_cover() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, _) = fixture(temp.path());
    let item = images::store(&profile, "2B", "Skin", &encoded(ImageFormat::Png)).unwrap();
    let path = Path::new(item.preview_image.as_ref().unwrap());
    let old = fs::read(path).unwrap();
    assert!(images::store(&profile, "2B", "Skin", b"fake png").is_err());
    assert!(images::from_base64("%%%not base64").is_err());
    assert!(images::normalize(&vec![0; images::MAX_IMAGE_BYTES as usize + 1]).is_err());
    assert_eq!(fs::read(path).unwrap(), old);
}

#[test]
fn invalid_dimensions_are_rejected_before_full_decoding() {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(8193, 1)
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    assert!(images::normalize(bytes.get_ref()).is_err());
}

#[test]
fn failed_catalog_save_rolls_back_cover_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, _) = fixture(temp.path());
    let item = images::store(&profile, "2B", "Skin", &encoded(ImageFormat::Png)).unwrap();
    let preview = Path::new(item.preview_image.as_ref().unwrap());
    let original = fs::read(preview).unwrap();
    let history = profile.get_library_dir().join("history/catalog.json");
    fs::remove_dir_all(&history).unwrap();
    fs::write(&history, b"block backup directory").unwrap();
    let changed = DynamicImage::new_rgb8(8, 6);
    let mut data = Cursor::new(Vec::new());
    changed.write_to(&mut data, ImageFormat::Png).unwrap();
    assert!(images::store(&profile, "2B", "Skin", data.get_ref()).is_err());
    assert_eq!(fs::read(preview).unwrap(), original);
}

#[test]
fn detection_prioritizes_preview_and_ignores_texture_images() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("texture.png"), encoded(ImageFormat::Png)).unwrap();
    assert!(GameCatalog::detect_preview_image(temp.path()).is_none());
    fs::write(temp.path().join("cover.jpg"), encoded(ImageFormat::Jpeg)).unwrap();
    fs::write(temp.path().join("preview.png"), encoded(ImageFormat::Png)).unwrap();
    assert!(GameCatalog::detect_preview_image(temp.path())
        .unwrap()
        .ends_with("preview.png"));
}

#[test]
fn removed_covers_do_not_reappear_when_the_catalog_is_reloaded() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, mut catalog) = fixture(temp.path());
    let item = catalog.get_mod_mut("2B", "Skin").unwrap();
    item.preview_hidden = true;
    fs::write(
        Path::new(&item.path).join("cover.jpg"),
        encoded(ImageFormat::Jpeg),
    )
    .unwrap();
    let path = profile.get_library_dir().join("catalog.json");
    catalog.save(&path).unwrap();
    let mut loaded = GameCatalog::load_or_create(&path).unwrap();
    loaded.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
    assert!(loaded.categories["2B"]["Skin"].preview_image.is_none());
    assert!(!loaded.categories["2B"]["Skin"].is_orphaned);
}

#[test]
fn versioned_backups_are_bounded_and_restore_without_touching_game_files() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, mut catalog) = fixture(temp.path());
    let game = Path::new(&profile.game_path).join("official.cpk");
    fs::write(&game, b"official").unwrap();
    let path = profile.get_library_dir().join("catalog.json");
    for size in 1..=15 {
        catalog.get_mod_mut("2B", "Skin").unwrap().imported_at = size;
        catalog.save(&path).unwrap();
    }
    let entries = backups::list(&path).unwrap();
    assert_eq!(entries.len(), 10);
    recovery::restore_catalog(&profile, &entries[0].name).unwrap();
    let restored = GameCatalog::load_or_create(&path).unwrap();
    assert_eq!(restored.categories["2B"]["Skin"].imported_at, 14);
    assert_eq!(fs::read(&game).unwrap(), b"official");
    assert!(backups::read(&path, "../../profiles.json").is_err());
}

#[test]
fn recovery_rejects_a_catalog_pointing_at_another_games_library() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, mut catalog) = fixture(temp.path());
    catalog.get_mod_mut("2B", "Skin").unwrap().path = temp
        .path()
        .join("library/another-game/2B/Skin")
        .to_string_lossy()
        .into_owned();
    let path = profile.get_library_dir().join("catalog.json");
    let history = profile.get_library_dir().join("history/catalog.json");
    fs::create_dir_all(&history).unwrap();
    fs::write(
        history.join("edited.json"),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .unwrap();
    let original = fs::read(&path).unwrap();
    assert!(recovery::restore_catalog(&profile, "edited.json").is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn diagnostics_report_broken_images_missing_mod_files_and_corrupt_catalogs() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, mut catalog) = fixture(temp.path());
    let item = catalog.get_mod_mut("2B", "Skin").unwrap();
    let cover = Path::new(&item.path).join("preview.png");
    fs::write(&cover, b"bad image").unwrap();
    item.preview_image = Some(cover.to_string_lossy().into_owned());
    fs::remove_file(Path::new(&item.path).join("pl000d.dtt")).unwrap();
    let path = profile.get_library_dir().join("catalog.json");
    catalog.save(&path).unwrap();
    let report = diagnostics::diagnose(&profile);
    assert!(report.checks.iter().any(|c| c.action == "covers"));
    assert!(report.checks.iter().any(|c| c.action == "repair"));
    fs::write(&path, b"{broken").unwrap();
    assert!(diagnostics::diagnose(&profile)
        .checks
        .iter()
        .any(|c| c.action == "backups"));
    assert_eq!(fs::read(&path).unwrap(), b"{broken");
}

#[test]
fn saved_sets_are_isolated_and_reject_unknown_mods() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, catalog) = fixture(temp.path());
    mod_sets::save(
        &profile,
        &catalog,
        ModSet {
            name: "Daily".into(),
            mods: vec![ModReference {
                category: "2B".into(),
                name: "Skin".into(),
            }],
        },
    )
    .unwrap();
    assert_eq!(mod_sets::list(&profile).unwrap().len(), 1);
    let other = get_default_profiles(temp.path()).remove(1);
    assert!(mod_sets::list(&other).unwrap().is_empty());
    assert!(mod_sets::save(
        &other,
        &GameCatalog::default(),
        mod_sets::list(&profile).unwrap().remove(0)
    )
    .is_err());
}

#[test]
fn activation_preview_shows_external_conflicts_and_performs_no_writes() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, catalog) = fixture(temp.path());
    let target = Path::new(&profile.game_path).join("data/pl/pl000d.dtt");
    let preview = ModInstaller::preview_activation(&profile, &catalog, "2B", "Skin").unwrap();
    assert!(!preview.blocked);
    assert_eq!(preview.files[0].action, "create");
    assert!(!target.exists());
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"external mod").unwrap();
    let preview = ModInstaller::preview_activation(&profile, &catalog, "2B", "Skin").unwrap();
    assert!(preview.blocked);
    assert_eq!(fs::read(target).unwrap(), b"external mod");
}

#[test]
fn profiles_restore_preserves_current_version_and_rebases_libraries() {
    let temp = tempfile::tempdir().unwrap();
    let (mut profile, _) = fixture(temp.path());
    tauri_app_lib::engine::profiles::save_profiles(temp.path(), &[profile.clone()]).unwrap();
    let original_path = profile.game_path.clone();
    profile.game_path = temp
        .path()
        .join("changed-game")
        .to_string_lossy()
        .into_owned();
    tauri_app_lib::engine::profiles::save_profiles(temp.path(), &[profile]).unwrap();
    let profiles_path = temp.path().join("profiles.json");
    let backup = backups::list(&profiles_path).unwrap().remove(0);
    let restored = recovery::restore_profiles(temp.path(), &backup.name).unwrap();
    assert_eq!(restored[0].game_path, original_path);
    assert_eq!(
        restored[0].get_library_dir(),
        temp.path().join("library/nier_automata")
    );
    assert_eq!(backups::list(&profiles_path).unwrap().len(), 2);
}

#[test]
fn removing_a_cover_is_persistent_and_rolls_back_if_the_catalog_cannot_save() {
    let temp = tempfile::tempdir().unwrap();
    let (profile, _) = fixture(temp.path());
    let item = images::store(&profile, "2B", "Skin", &encoded(ImageFormat::Png)).unwrap();
    let path = Path::new(item.preview_image.as_ref().unwrap());
    let original = fs::read(path).unwrap();
    let history = profile.get_library_dir().join("history/catalog.json");
    fs::remove_dir_all(&history).unwrap();
    fs::write(&history, b"block backup directory").unwrap();
    assert!(images::remove(&profile, "2B", "Skin").is_err());
    assert_eq!(fs::read(path).unwrap(), original);
    fs::remove_file(history).unwrap();
    fs::write(
        path.parent().unwrap().join("cover.jpg"),
        encoded(ImageFormat::Jpeg),
    )
    .unwrap();
    images::remove(&profile, "2B", "Skin").unwrap();
    let mut loaded =
        GameCatalog::load_or_create(&profile.get_library_dir().join("catalog.json")).unwrap();
    loaded.validate_and_update_orphans_with_lib(Some(&profile.get_library_dir()));
    assert!(loaded.categories["2B"]["Skin"].preview_image.is_none());
    assert!(loaded.categories["2B"]["Skin"].preview_hidden);
    assert!(!path.exists());
}
