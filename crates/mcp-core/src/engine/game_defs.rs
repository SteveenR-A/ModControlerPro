use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::profiles::{GameCategory, GameEngineKind, GameProfile};

const EMBEDDED_GAME_DEFS: &[(&str, &str)] = &[
    (
        "nier_automata",
        include_str!("../../game_defs/nier_automata.toml"),
    ),
    (
        "nier_replicant",
        include_str!("../../game_defs/nier_replicant.toml"),
    ),
    ("silksong", include_str!("../../game_defs/silksong.toml")),
    (
        "alice_madness_returns",
        include_str!("../../game_defs/alice_madness_returns.toml"),
    ),
    (
        "stellar_blade",
        include_str!("../../game_defs/stellar_blade.toml"),
    ),
];

#[derive(Debug, Clone, Deserialize)]
struct GameDefManifest {
    id: String,
    name: String,
    #[serde(default)]
    nexus_domain: Option<String>,
    #[serde(default)]
    engine: GameEngineKind,
    #[serde(default = "default_icon")]
    icon: String,
    #[serde(default = "default_banner_color")]
    banner_color: String,
    #[serde(default)]
    banner_image: Option<String>,
    #[serde(default)]
    steam_app_id: Option<u32>,
    #[serde(default)]
    process_names: Vec<String>,
    #[serde(default)]
    default_windows_path: String,
    #[serde(default)]
    direct_executable: Option<String>,
    #[serde(default)]
    vortex_subpath: Option<String>,
    #[serde(default)]
    supports_reshade: bool,
    #[serde(default)]
    supports_vortex_bridge: bool,
    #[serde(default)]
    safe_reset_targets: Vec<String>,
    #[serde(default)]
    categories: Vec<GameCategory>,
}

fn default_icon() -> String {
    "Gamepad2".to_string()
}

fn default_banner_color() -> String {
    "#7aa2f7".to_string()
}

impl GameDefManifest {
    fn into_profile(self, base_data_dir: &Path) -> GameProfile {
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let vortex_downloads = self.vortex_subpath.and_then(|sub| {
            let trimmed = sub.trim();
            if appdata.is_empty() || trimmed.is_empty() {
                None
            } else {
                Some(format!("{}\\Vortex\\downloads\\{}", appdata, trimmed))
            }
        });

        let banner_image = self.banner_image.or_else(|| {
            self.steam_app_id.map(|app_id| {
                format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg")
            })
        });

        GameProfile {
            id: self.id.clone(),
            name: self.name,
            nexus_domain: self.nexus_domain,
            engine: self.engine,
            icon: self.icon,
            banner_color: self.banner_color,
            banner_image,
            steam_app_id: self.steam_app_id,
            process_names: self.process_names,
            game_path: self.default_windows_path,
            direct_executable: self.direct_executable,
            vortex_downloads,
            library_path: base_data_dir
                .join("library")
                .join(&self.id)
                .to_string_lossy()
                .to_string(),
            categories: self.categories,
            safe_reset_targets: self.safe_reset_targets,
            supports_reshade: self.supports_reshade,
            supports_vortex_bridge: self.supports_vortex_bridge,
            is_installed: false,
        }
    }
}

fn parse_manifest(toml_str: &str, base_data_dir: &Path) -> Option<GameProfile> {
    let manifest: GameDefManifest = toml::from_str(toml_str).ok()?;
    let rel = super::storage::relative_path(&manifest.id).ok()?;
    if rel.components().count() != 1 {
        return None;
    }
    Some(manifest.into_profile(base_data_dir))
}

/// Loads built-in TOML game manifests and merges any user overrides/additions from `<base_data_dir>/game_defs/*.toml`.
pub fn load_default_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    let mut profiles: Vec<GameProfile> = Vec::new();

    for (name, content) in EMBEDDED_GAME_DEFS {
        match parse_manifest(content, base_data_dir) {
            Some(profile) => profiles.push(profile),
            None => eprintln!("Error parsing embedded game manifest '{name}'"),
        }
    }

    let user_defs_dir = base_data_dir.join("game_defs");
    if let Ok(entries) = fs::read_dir(&user_defs_dir) {
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
            })
            .collect();
        paths.sort();

        for path in paths {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Some(profile) = parse_manifest(&content, base_data_dir) {
                    if let Some(existing) = profiles.iter_mut().find(|p| p.id == profile.id) {
                        *existing = profile;
                    } else {
                        profiles.push(profile);
                    }
                }
            }
        }
    }

    profiles
}

/// Detects the underlying game engine and recommended relative mod folder from an installation directory.
pub fn detect_engine_from_game_dir(game_dir: &Path) -> (GameEngineKind, Option<String>) {
    if !game_dir.is_dir() {
        return (GameEngineKind::Generic, None);
    }

    if game_dir.join("Content").join("Paks").is_dir() {
        return (
            GameEngineKind::Unreal,
            Some("Content/Paks/~mods".to_string()),
        );
    }

    if let Ok(entries) = fs::read_dir(game_dir) {
        let mut subdirs: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        for subdir in subdirs {
            if subdir.join("Content").join("Paks").is_dir() {
                if let Some(folder_name) = subdir.file_name().and_then(|n| n.to_str()) {
                    return (
                        GameEngineKind::Unreal,
                        Some(format!("{folder_name}/Content/Paks/~mods")),
                    );
                }
            }
        }
    }

    if game_dir.join("UnityPlayer.dll").is_file() || game_dir.join("BepInEx").is_dir() {
        return (GameEngineKind::Unity, Some("BepInEx/plugins".to_string()));
    }

    (GameEngineKind::Generic, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_embedded_manifests_including_stellar_blade() {
        let dir = tempfile::tempdir().unwrap();
        let profiles = load_default_profiles(dir.path());
        assert!(profiles.len() >= 5);

        let sb = profiles
            .iter()
            .find(|p| p.id == "stellar_blade")
            .expect("stellar_blade manifest should load");
        assert_eq!(sb.name, "Stellar Blade");
        assert_eq!(sb.nexus_domain.as_deref(), Some("stellarblade"));
        assert_eq!(sb.engine, GameEngineKind::Unreal);
        assert_eq!(sb.steam_app_id, Some(3489700));
        assert!(sb
            .process_names
            .iter()
            .any(|p| p == "SB-Win64-Shipping.exe"));
        assert!(sb
            .categories
            .iter()
            .any(|c| c.id == "Paks" && c.target_dir == "SB/Content/Paks/~mods"));
        assert!(sb
            .categories
            .iter()
            .any(|c| c.id == "LogicMods" && c.target_dir == "SB/Content/Paks/LogicMods"));
        assert!(!sb
            .safe_reset_targets
            .iter()
            .any(|t| t == "SB/Content/Paks/*.pak" || t.contains("SB-Win64-Shipping.exe")));
    }

    #[test]
    fn loads_custom_toml_overrides_and_additions_from_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        let defs_dir = dir.path().join("game_defs");
        fs::create_dir_all(&defs_dir).unwrap();
        fs::write(
            defs_dir.join("expedition33.toml"),
            r#"
id = "clair_obscur"
name = "Clair Obscur: Expedition 33"
nexus_domain = "clairobscurexpedition33"
engine = "unreal"
steam_app_id = 1903340
process_names = ["Sandfall-Win64-Shipping.exe"]
supports_reshade = true
safe_reset_targets = ["Sandfall/Content/Paks/~mods/*"]

[[categories]]
id = "Paks"
label = "Mods (~mods)"
target_dir = "Sandfall/Content/Paks/~mods"
file_patterns = ["*.pak", "*.ucas", "*.utoc"]
primary_file = ""
slot_based = false
"#,
        )
        .unwrap();

        let profiles = load_default_profiles(dir.path());
        let custom = profiles
            .iter()
            .find(|p| p.id == "clair_obscur")
            .expect("user TOML game_def should load");
        assert_eq!(custom.engine, GameEngineKind::Unreal);
        assert_eq!(
            custom.nexus_domain.as_deref(),
            Some("clairobscurexpedition33")
        );
    }

    #[test]
    fn detects_unreal_and_unity_engines_from_disk() {
        let unreal_dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(unreal_dir.path().join("SB/Content/Paks")).unwrap();
        assert_eq!(
            detect_engine_from_game_dir(unreal_dir.path()),
            (
                GameEngineKind::Unreal,
                Some("SB/Content/Paks/~mods".to_string())
            )
        );

        let unity_dir = tempfile::tempdir().unwrap();
        fs::write(unity_dir.path().join("UnityPlayer.dll"), b"mz").unwrap();
        assert_eq!(
            detect_engine_from_game_dir(unity_dir.path()),
            (GameEngineKind::Unity, Some("BepInEx/plugins".to_string()))
        );
    }
}
