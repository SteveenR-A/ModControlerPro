use std::fs;
use tauri_app_lib::engine::{
    catalog::{GameCatalog, ModComponent, ModItem, ModVariant},
    library_import::import_library,
    profiles::{get_default_profiles, GameProfile},
};

fn setup() -> (tempfile::TempDir, std::path::PathBuf, GameProfile) {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("Windows/ModControlerPro");
    let data = temp.path().join("Linux/ModControlerPro");
    let mut profile = get_default_profiles(&data).remove(0);
    profile.game_path = temp.path().join("Game").to_string_lossy().into();
    fs::create_dir_all(&profile.game_path).unwrap();
    fs::write(
        std::path::Path::new(&profile.game_path).join("base.cpk"),
        b"official",
    )
    .unwrap();
    let library = source.join("library/nier_automata");
    fs::create_dir_all(library.join("2B/Costume/variant")).unwrap();
    fs::write(library.join("2B/Costume/variant/pl000d.dtt"), b"costume").unwrap();
    fs::write(library.join("2B/Costume/preview.png"), b"preview").unwrap();
    let mut catalog = GameCatalog::default();
    catalog.add_or_update(ModItem {
        name: "Costume".into(),
        category: "2B".into(),
        path: r"C:\Users\someone\AppData\Roaming\ModControlerPro\library\nier_automata\2B\Costume"
            .into(),
        files: vec!["variant/pl000d.dtt".into()],
        is_active: true,
        is_adopted: true,
        quarantine_path: Some(r"C:\old\quarantine".into()),
        preview_image: Some(r"C:\old\preview.png".into()),
        components: vec![ModComponent {
            id: "outfit".into(),
            name: "Outfit".into(),
            category: "2B".into(),
            files: vec!["variant/pl000d.dtt".into()],
            is_active: true,
            ..Default::default()
        }],
        variants: vec![ModVariant {
            id: "variant".into(),
            name: "Variant".into(),
            files: vec!["variant/pl000d.dtt".into()],
            ..Default::default()
        }],
        active_variant_id: Some("variant".into()),
        imported_at: 0,
        preview_hidden: false,
        preview_revision: 0,
        ..Default::default()
    });
    catalog.save(&library.join("catalog.json")).unwrap();
    (temp, source, profile)
}

#[test]
fn imports_portable_files_and_preview_without_touching_game_or_source() {
    let (_temp, source, profile) = setup();
    let original = fs::read(source.join("library/nier_automata/catalog.json")).unwrap();
    let report = import_library(&source, &profile).unwrap();
    assert_eq!(report.imported, 1);
    let catalog =
        GameCatalog::load_or_create(&profile.get_library_dir().join("catalog.json")).unwrap();
    let item = &catalog.categories["2B"]["Costume"];
    assert!(!item.is_active && !item.is_adopted && !item.is_orphaned);
    assert!(item.quarantine_path.is_none());
    assert!(!item.components[0].is_active);
    assert_eq!(item.active_variant_id.as_deref(), Some("variant"));
    assert_eq!(
        fs::read(std::path::Path::new(&item.path).join("variant/pl000d.dtt")).unwrap(),
        b"costume"
    );
    assert_eq!(
        fs::read(item.preview_image.as_ref().unwrap()).unwrap(),
        b"preview"
    );
    assert_eq!(
        fs::read(std::path::Path::new(&profile.game_path).join("base.cpk")).unwrap(),
        b"official"
    );
    assert_eq!(
        fs::read(source.join("library/nier_automata/catalog.json")).unwrap(),
        original
    );
    assert!(!std::path::Path::new(&profile.game_path)
        .join("data/pl/pl000d.dtt")
        .exists());
    let again = import_library(&source, &profile).unwrap();
    assert_eq!(again.imported, 0);
    assert_eq!(again.skipped, 1);
}

#[test]
fn missing_files_are_reported_and_other_games_cannot_leak() {
    let (_temp, source, mut profile) = setup();
    fs::remove_dir_all(source.join("library/nier_automata/2B/Costume")).unwrap();
    let report = import_library(&source, &profile).unwrap();
    assert_eq!(report.imported, 0);
    assert_eq!(report.missing, ["2B/Costume"]);
    profile.id = "alice_madness_returns".into();
    assert!(import_library(&source, &profile).is_err());
}

#[test]
fn existing_files_are_never_overwritten() {
    let (_temp, source, profile) = setup();
    let target = profile.get_library_dir().join("2B/Costume");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("keep.txt"), b"existing").unwrap();
    assert_eq!(import_library(&source, &profile).unwrap().skipped, 1);
    assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"existing");
}

#[test]
fn incomplete_mods_are_reported_without_importing_broken_entries() {
    let (_temp, source, profile) = setup();
    fs::remove_file(source.join("library/nier_automata/2B/Costume/variant/pl000d.dtt")).unwrap();
    let report = import_library(&source, &profile).unwrap();
    assert_eq!(report.imported, 0);
    assert_eq!(report.missing, ["2B/Costume"]);
    assert!(!profile.get_library_dir().join("catalog.json").exists());
    assert!(!profile.get_library_dir().join("2B/Costume").exists());
}

#[cfg(unix)]
#[test]
fn linked_sources_are_rejected_without_committing_a_catalog() {
    let (temp, source, profile) = setup();
    let secret = temp.path().join("outside.txt");
    fs::write(&secret, b"outside").unwrap();
    std::os::unix::fs::symlink(
        &secret,
        source.join("library/nier_automata/2B/Costume/link.txt"),
    )
    .unwrap();
    assert!(import_library(&source, &profile).is_err());
    assert!(!profile.get_library_dir().join("catalog.json").exists());
    assert!(!profile.get_library_dir().join("2B/Costume").exists());
}
