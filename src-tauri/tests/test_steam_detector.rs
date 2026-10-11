use std::path::PathBuf;
use tauri_app_lib::engine::steam_detector::SteamDetector;

#[test]
fn test_parse_library_folders_vdf() {
    let sample_vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"c:\\program files (x86)\\steam"
		"label"		""
		"apps"
		{
			"524220"		"43897584850"
			"1030300"		"8207380004"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"label"		"Games Drive"
	}
}
"#;

    let libs = SteamDetector::parse_library_folders_vdf(sample_vdf);
    assert!(libs.contains(&PathBuf::from(r"c:\program files (x86)\steam")));
    assert!(libs.contains(&PathBuf::from(r"D:\SteamLibrary")));
    assert_eq!(libs.len(), 2);
}

#[test]
fn test_parse_app_manifest() {
    let sample_acf = r#"
"AppState"
{
	"appid"		"524220"
	"Universe"		"1"
	"name"		"NieR:Automata"
	"installdir"		"NieRAutomata"
	"StateFlags"		"4"
}
"#;

    let parsed = SteamDetector::parse_app_manifest(sample_acf);
    assert!(parsed.is_some());
    let (app_id, name, install_dir) = parsed.unwrap();
    assert_eq!(app_id, 524220);
    assert_eq!(name, "NieR:Automata");
    assert_eq!(install_dir, "NieRAutomata");
}

#[test]
fn test_parse_corrupt_manifest_resilience() {
    let corrupt_acf = "THIS IS NOT A VALID VDF FILE ### 12345 { { }";
    let parsed = SteamDetector::parse_app_manifest(corrupt_acf);
    // Debe ser None sin entrar en pánico
    assert!(parsed.is_none());
}

#[test]
fn unix_and_legacy_libraries_preserve_separators_and_spaces() {
    let modern = r#""libraryfolders" { "0" { "path" "/home/user/.local/share/Steam" }
        "1" { "path" "/mnt/Game Drive/SteamLibrary" } }"#;
    assert_eq!(
        SteamDetector::parse_library_folders_vdf(modern),
        vec![
            PathBuf::from("/home/user/.local/share/Steam"),
            PathBuf::from("/mnt/Game Drive/SteamLibrary")
        ]
    );
    let legacy = r#""LibraryFolders" { "TimeNextStatsReport" "1234" "1" "D:\\SteamLibrary" "2" "/mnt/Steam" }"#;
    assert_eq!(
        SteamDetector::parse_library_folders_vdf(legacy),
        vec![
            PathBuf::from(r"D:\SteamLibrary"),
            PathBuf::from("/mnt/Steam")
        ]
    );
}

#[test]
fn manifest_rejects_paths_outside_common_and_ignores_nested_fields() {
    for dir in ["../outside", "/etc", r"C:\outside", r"..\outside"] {
        assert!(SteamDetector::parse_app_manifest(&format!(
            r#""AppState" {{ "appid" "1" "installdir" "{dir}" }}"#
        ))
        .is_none());
    }
    let manifest = r#""AppState" { "appid" "524220" "name" "NieR" "installdir" "NieRAutomata"
        "depots" { "1" { "name" "Depot name" } } }"#;
    assert_eq!(
        SteamDetector::parse_app_manifest(manifest).unwrap().1,
        "NieR"
    );
}

#[test]
fn scans_secondary_library_skips_stale_manifests_and_deduplicates_roots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Steam");
    let secondary = temp.path().join("Game Drive");
    std::fs::create_dir_all(root.join("steamapps")).unwrap();
    std::fs::create_dir_all(secondary.join("steamapps/common/NieRAutomata")).unwrap();
    std::fs::write(
        root.join("steamapps/libraryfolders.vdf"),
        format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} }}"#,
            secondary.to_string_lossy().replace('\\', "\\\\")
        ),
    )
    .unwrap();
    let manifest = r#""AppState" { "appid" "524220" "name" "NieR" "installdir" "NieRAutomata" }"#;
    std::fs::write(secondary.join("steamapps/appmanifest_524220.acf"), manifest).unwrap();
    std::fs::write(
        root.join("steamapps/appmanifest_1.acf"),
        r#""AppState" { "appid" "1" "installdir" "Missing" }"#,
    )
    .unwrap();
    std::fs::write(root.join("steamapps/unrelated.acf"), manifest).unwrap();
    let games = SteamDetector::scan_roots(&[root.clone(), root, secondary]);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].app_id, 524220);
    assert!(games[0].is_installed);
}
