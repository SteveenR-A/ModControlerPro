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
