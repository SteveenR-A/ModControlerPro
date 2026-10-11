//! Read-only diagnostics by default; --import-windows copies a previous app library.
use std::path::PathBuf;
use tauri_app_lib::engine::{library_import, platform, profiles, steam_detector::SteamDetector};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let base = platform::app_data_dir()?;
    println!("Datos persistentes: {}", base.display());
    let games = SteamDetector::scan_steam_games();
    println!("Steam: {} instalaciones detectadas", games.len());
    for game in &games {
        println!("{} [{}]: {}", game.name, game.app_id, game.path);
    }
    if args.is_empty() {
        return Ok(());
    }
    if args.len() != 2 || args[0] != "--import-windows" {
        return Err("Uso: check_installation [--import-windows <carpeta ModControlerPro>]".into());
    }
    let source = PathBuf::from(&args[1]);
    if !source.join("profiles.json").is_file() || !source.join("library").is_dir() {
        return Err("Selecciona la carpeta ModControlerPro de AppData/Roaming".into());
    }
    let profiles = profiles::load_profiles(&base);
    for profile in &profiles {
        if source
            .join("library")
            .join(&profile.id)
            .join("catalog.json")
            .is_file()
        {
            let report = library_import::import_library(&source, profile)?;
            println!("{}: {}", profile.name, serde_json::to_string(&report)?);
        }
    }
    profiles::save_profiles(&base, &profiles)?;
    Ok(())
}
