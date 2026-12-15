use crate::engine::steam_detector::{SteamDetector, SteamGameDetected};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GameEngineKind {
    #[default]
    Generic,
    Unreal,
    Unity,
    PlatinumNier,
    PlatinumReplicant,
    Unreal3,
    FromSoft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameCategory {
    pub id: String,
    pub label: String,
    pub target_dir: String,
    pub file_patterns: Vec<String>,
    pub primary_file: String,
    pub slot_based: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub nexus_domain: Option<String>,
    #[serde(default)]
    pub engine: GameEngineKind,
    pub icon: String,
    pub banner_color: String,
    #[serde(default)]
    pub banner_image: Option<String>,
    pub steam_app_id: Option<u32>,
    pub process_names: Vec<String>,
    pub game_path: String,
    pub direct_executable: Option<String>,
    pub vortex_downloads: Option<String>,
    pub library_path: String,
    pub categories: Vec<GameCategory>,
    pub safe_reset_targets: Vec<String>,
    pub supports_reshade: bool,
    pub supports_vortex_bridge: bool,
    #[serde(default)]
    pub is_installed: bool,
    #[serde(default)]
    pub recipe: Option<super::recipes::RecipeRules>,
}

impl GameProfile {
    pub fn get_active_game_dir(&self) -> PathBuf {
        PathBuf::from(&self.game_path)
    }

    pub fn get_library_dir(&self) -> PathBuf {
        PathBuf::from(&self.library_path)
    }

    pub fn update_installed_status(&mut self) {
        self.is_installed =
            !self.game_path.trim().is_empty() && PathBuf::from(&self.game_path).is_dir();
    }
}

fn dismissed_profiles_path(base_data_dir: &Path) -> PathBuf {
    base_data_dir.join("dismissed_profiles.json")
}

pub(crate) fn load_dismissed_profile_ids(base_data_dir: &Path) -> HashSet<String> {
    let Ok(bytes) = std::fs::read(dismissed_profiles_path(base_data_dir)) else {
        return HashSet::new();
    };
    serde_json::from_slice::<Vec<String>>(&bytes)
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn save_dismissed_profile_ids(base_data_dir: &Path, ids: &HashSet<String>) {
    let mut sorted: Vec<&String> = ids.iter().collect();
    sorted.sort();
    if let Ok(bytes) = serde_json::to_vec_pretty(&sorted) {
        let _ = super::storage::atomic_write(&dismissed_profiles_path(base_data_dir), &bytes);
    }
}

pub(crate) fn mark_profile_dismissed(base_data_dir: &Path, id: &str) {
    let mut ids = load_dismissed_profile_ids(base_data_dir);
    if ids.insert(id.to_string()) {
        save_dismissed_profile_ids(base_data_dir, &ids);
    }
}

pub(crate) fn unmark_profile_dismissed(base_data_dir: &Path, id: &str) {
    let mut ids = load_dismissed_profile_ids(base_data_dir);
    if ids.remove(id) {
        save_dismissed_profile_ids(base_data_dir, &ids);
    }
}

pub(crate) fn normalized_game_path_key(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = Path::new(trimmed);
    let resolved = if candidate.is_dir() {
        std::fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf())
    } else {
        candidate.to_path_buf()
    };
    let mut norm = resolved.to_string_lossy().replace('\\', "/");
    while norm.len() > 1 && norm.ends_with('/') {
        norm.pop();
    }
    if norm.is_empty() {
        None
    } else {
        Some(norm.to_ascii_lowercase())
    }
}

fn profile_has_cataloged_mods(base_data_dir: &Path, profile_id: &str) -> bool {
    let catalog_path = base_data_dir
        .join("library")
        .join(profile_id)
        .join("catalog.json");
    let Ok(bytes) = std::fs::read(&catalog_path) else {
        return false;
    };
    if let Ok(cat) = serde_json::from_slice::<super::catalog::GameCatalog>(&bytes) {
        return cat.categories.values().any(|mods| !mods.is_empty());
    }
    super::catalog::GameCatalog::load_or_create(&catalog_path)
        .map(|cat| cat.categories.values().any(|mods| !mods.is_empty()))
        .unwrap_or(false)
}

fn merge_official_metadata_into(target: &mut GameProfile, official: &GameProfile) -> bool {
    let mut changed = false;
    if target.nexus_domain.is_none() && official.nexus_domain.is_some() {
        target.nexus_domain = official.nexus_domain.clone();
        changed = true;
    }
    if target.engine == GameEngineKind::Generic && official.engine != GameEngineKind::Generic {
        target.engine = official.engine;
        changed = true;
    }
    if target.steam_app_id.is_none() && official.steam_app_id.is_some() {
        target.steam_app_id = official.steam_app_id;
        changed = true;
    }
    if target.direct_executable.is_none() && official.direct_executable.is_some() {
        target.direct_executable = official.direct_executable.clone();
        changed = true;
    }
    if !target.supports_reshade && official.supports_reshade {
        target.supports_reshade = true;
        changed = true;
    }
    for proc_name in &official.process_names {
        if !target
            .process_names
            .iter()
            .any(|p| p.eq_ignore_ascii_case(proc_name))
        {
            target.process_names.push(proc_name.clone());
            changed = true;
        }
    }
    for cat in &official.categories {
        if let Some(existing) = target.categories.iter_mut().find(|c| c.id == cat.id) {
            if target.engine == GameEngineKind::Unity
                && existing.id == "Mods"
                && existing.target_dir.eq_ignore_ascii_case("Mods")
                && !cat.target_dir.eq_ignore_ascii_case("Mods")
            {
                existing.target_dir = cat.target_dir.clone();
                existing.label = cat.label.clone();
                changed = true;
            }
            for pat in &cat.file_patterns {
                if !existing.file_patterns.contains(pat) {
                    existing.file_patterns.push(pat.clone());
                    changed = true;
                }
            }
        } else {
            target.categories.push(cat.clone());
            changed = true;
        }
    }
    for reset_t in &official.safe_reset_targets {
        if !target.safe_reset_targets.contains(reset_t) {
            target.safe_reset_targets.push(reset_t.clone());
            changed = true;
        }
    }
    if official.recipe.is_some() && target.recipe != official.recipe {
        target.recipe = official.recipe.clone();
        changed = true;
    }
    changed
}

fn profiles_conflict(a: &GameProfile, b: &GameProfile) -> bool {
    if a.steam_app_id.is_some() && a.steam_app_id == b.steam_app_id {
        return true;
    }
    let a_key = Path::new(&a.game_path)
        .is_dir()
        .then(|| normalized_game_path_key(&a.game_path))
        .flatten();
    let b_key = Path::new(&b.game_path)
        .is_dir()
        .then(|| normalized_game_path_key(&b.game_path))
        .flatten();
    a_key.is_some() && a_key == b_key
}

fn deduplicate_profiles(
    base_data_dir: &Path,
    profiles: &mut Vec<GameProfile>,
    official_ids: &HashSet<String>,
) -> bool {
    let mut modified = false;
    let mut i = 0;
    while i < profiles.len() {
        let mut j = i + 1;
        while j < profiles.len() {
            if !profiles_conflict(&profiles[i], &profiles[j]) {
                j += 1;
                continue;
            }
            let i_has_mods = profile_has_cataloged_mods(base_data_dir, &profiles[i].id);
            let j_has_mods = profile_has_cataloged_mods(base_data_dir, &profiles[j].id);
            if i_has_mods && j_has_mods {
                j += 1;
                continue;
            }

            let keep_i = if i_has_mods != j_has_mods {
                i_has_mods
            } else {
                let i_official = official_ids.contains(&profiles[i].id);
                let j_official = official_ids.contains(&profiles[j].id);
                !(j_official && !i_official)
            };

            let (keep_idx, drop_idx) = if keep_i { (i, j) } else { (j, i) };
            let dropped = profiles[drop_idx].clone();
            if (!Path::new(&profiles[keep_idx].game_path).is_dir()
                || profiles[keep_idx].game_path.trim().is_empty())
                && Path::new(&dropped.game_path).is_dir()
            {
                profiles[keep_idx].game_path = dropped.game_path.clone();
            }
            merge_official_metadata_into(&mut profiles[keep_idx], &dropped);

            if !keep_i {
                profiles.swap(i, j);
            }
            profiles.remove(j);
            modified = true;
        }
        i += 1;
    }
    modified
}

pub fn load_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    let detected = SteamDetector::scan_steam_games();
    load_profiles_with_detected(base_data_dir, &detected)
}

pub fn load_profiles_with_detected(
    base_data_dir: &Path,
    detected: &[SteamGameDetected],
) -> Vec<GameProfile> {
    let profiles_file = base_data_dir.join("profiles.json");
    let mut profiles = if profiles_file.exists() {
        if let Ok(data) = std::fs::read_to_string(&profiles_file) {
            serde_json::from_str::<Vec<GameProfile>>(&data).unwrap_or_default()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let mut modified = false;

    // Incorporar perfiles oficiales solo si el juego está presente en el equipo (Steam/carpeta/mods)
    // y limpiar perfiles oficiales fantasma sin ruta real ni mods.
    let dismissed_ids = load_dismissed_profile_ids(base_data_dir);
    let default_profiles = get_default_profiles(base_data_dir);
    let official_ids: HashSet<String> = default_profiles.iter().map(|p| p.id.clone()).collect();
    modified |= deduplicate_profiles(base_data_dir, &mut profiles, &official_ids);
    for def_p in default_profiles {
        let detected_match = def_p
            .steam_app_id
            .and_then(|aid| detected.iter().find(|g| g.app_id == u64::from(aid)));
        let has_mods = profile_has_cataloged_mods(base_data_dir, &def_p.id);
        let is_present =
            detected_match.is_some() || Path::new(&def_p.game_path).is_dir() || has_mods;

        if let Some(pos) = profiles.iter().position(|p| p.id == def_p.id) {
            let is_phantom_default = profiles[pos].game_path == def_p.game_path
                && !Path::new(&profiles[pos].game_path).is_dir()
                && detected_match.is_none()
                && !has_mods;
            if is_phantom_default {
                profiles.remove(pos);
                modified = true;
            } else {
                modified |= merge_official_metadata_into(&mut profiles[pos], &def_p);
            }
            continue;
        }
        if dismissed_ids.contains(&def_p.id) {
            continue;
        }

        let match_idx = profiles.iter().position(|p| {
            (def_p.steam_app_id.is_some() && p.steam_app_id == def_p.steam_app_id)
                || (Path::new(&p.game_path).is_dir()
                    && normalized_game_path_key(&p.game_path)
                        == normalized_game_path_key(&def_p.game_path)
                    && normalized_game_path_key(&def_p.game_path).is_some())
        });

        if let Some(idx) = match_idx {
            if !profile_has_cataloged_mods(base_data_dir, &profiles[idx].id) {
                let mut promoted = def_p;
                if Path::new(&profiles[idx].game_path).is_dir() {
                    promoted.game_path = profiles[idx].game_path.clone();
                }
                profiles[idx] = promoted;
                modified = true;
            } else {
                modified |= merge_official_metadata_into(&mut profiles[idx], &def_p);
            }
        } else if is_present {
            profiles.push(def_p);
            modified = true;
        }
    }

    let profile_count = profiles.len();
    profiles.retain(|p| {
        super::storage::relative_path(&p.id)
            .map(|id| id.components().count() == 1)
            .unwrap_or(false)
    });

    modified |= profiles.len() != profile_count;
    for p in &mut profiles {
        // Each profile always owns one library in the current user's persistent data directory.
        let library = base_data_dir
            .join("library")
            .join(&p.id)
            .to_string_lossy()
            .to_string();
        if p.library_path != library {
            p.library_path = library;
            modified = true;
        }
        if (!Path::new(&p.game_path).is_dir() || p.game_path.is_empty()) && p.steam_app_id.is_some()
        {
            if let Some(game) = detected
                .iter()
                .find(|g| Some(g.app_id) == p.steam_app_id.map(u64::from))
            {
                p.game_path = game.path.clone();
                modified = true;
            }
        }

        // Auto-detectar o asignar carátula/banner oficial (localmente desde Steam o CDN)
        if let Some(app_id) = p.steam_app_id {
            let cached = super::images::cache_steam_cover(&p.get_library_dir(), app_id as u64)
                .ok()
                .flatten();
            if let Some(lib_cover) = cached {
                let cover_str = lib_cover.to_string_lossy().to_string();
                if p.banner_image.as_ref() != Some(&cover_str) {
                    p.banner_image = Some(cover_str);
                    modified = true;
                }
            } else {
                let cdn_url = format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                    app_id
                );
                if p.banner_image.is_none()
                    || p.banner_image
                        .as_ref()
                        .map(|s| {
                            s.contains("fastly")
                                || (!s.starts_with("http")
                                    && !s.starts_with("data:")
                                    && !super::images::is_valid_image_file(Path::new(s)))
                        })
                        .unwrap_or(false)
                {
                    p.banner_image = Some(cdn_url);
                    modified = true;
                }
            }
        } else if p.banner_image.is_none() {
            let png = PathBuf::from(&p.library_path).join("cover.png");
            let lib_cover = if png.is_file() {
                png
            } else {
                PathBuf::from(&p.library_path).join("cover.jpg")
            };
            if lib_cover.exists() {
                p.banner_image = Some(lib_cover.to_string_lossy().to_string());
                modified = true;
            }
        }

        if p.supports_reshade {
            let prefix = p
                .categories
                .iter()
                .find(|c| c.id == "ReShade")
                .map(|c| c.target_dir.as_str())
                .unwrap_or("");
            let targets = [
                format!("{prefix}/ReShade.ini"),
                format!("{prefix}/dxgi.dll.disabled"),
                format!("{prefix}/d3d11.dll"),
                format!("{prefix}/*.ini"),
                format!("{prefix}/reshade-shaders/*"),
            ];
            for target in targets {
                let target = target.trim_start_matches('/').to_string();
                if !p.safe_reset_targets.contains(&target) {
                    p.safe_reset_targets.push(target);
                    modified = true;
                }
            }
        }
        if let Some(cat) = p.categories.iter().find(|c| c.id == "Texture") {
            let target = format!("{}/*", cat.target_dir);
            if !p.safe_reset_targets.contains(&target) {
                p.safe_reset_targets.push(target);
                modified = true;
            }
        }
        if p.id == "alice_madness_returns" {
            p.safe_reset_targets.retain(|t| t != "Binaries/Win32/*.dll");
            let alice_targets = [
                "AliceGame/CookedPC/*.*",
                "AliceGame/CookedPC/**",
                "AliceGame/Config/*.ini",
                "Binaries/Win32/d3d9.dll",
                "Binaries/Win32/dxgi.dll",
                "Binaries/Win32/dxgi.dll.disabled",
                "Binaries/Win32/d3d11.dll",
                "Binaries/Win32/ReShade.ini",
                "Binaries/Win32/*.asi",
                "Binaries/Win32/*.tpf",
                "Binaries/Win32/*.def",
                "Binaries/Win32/TexMod.exe",
                "Binaries/Win32/*.fx",
                "Binaries/Win32/reshade-shaders/*",
                "Binaries/Win32/reshade-shaders/**",
            ];
            for t in alice_targets {
                let target = t.to_string();
                if !p.safe_reset_targets.contains(&target) {
                    p.safe_reset_targets.push(target);
                    modified = true;
                }
            }
        }
        p.update_installed_status();
    }

    modified |= deduplicate_profiles(base_data_dir, &mut profiles, &official_ids);
    for p in &mut profiles {
        let library = base_data_dir
            .join("library")
            .join(&p.id)
            .to_string_lossy()
            .to_string();
        if p.library_path != library {
            p.library_path = library;
            modified = true;
        }
        p.update_installed_status();
    }

    if modified {
        let _ = save_profiles(base_data_dir, &profiles);
    }

    profiles
}

pub fn save_profiles(base_data_dir: &Path, profiles: &[GameProfile]) -> Result<(), std::io::Error> {
    let profiles_file = base_data_dir.join("profiles.json");
    if let Some(parent) = profiles_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(profiles)?;
    super::backups::write(&profiles_file, json.as_bytes())?;
    Ok(())
}

pub fn get_default_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    super::game_defs::load_default_profiles(base_data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::catalog::{GameCatalog, ModItem};

    #[test]
    fn load_profiles_deduplicates_custom_and_official_stellar_blade_preserving_path() {
        let dir = tempfile::tempdir().unwrap();
        let defs_dir = dir.path().join("game_defs");
        std::fs::create_dir_all(&defs_dir).unwrap();
        std::fs::write(
            defs_dir.join("mock_unreal.toml"),
            r#"
id = "mock_unreal_game"
name = "Mock Unreal Game"
nexus_domain = "mockunreal"
engine = "unreal"
steam_app_id = 9999998
process_names = ["Mock-Win64-Shipping.exe"]
safe_reset_targets = ["Mock/Content/Paks/~mods/*"]
"#,
        )
        .unwrap();

        let game_dir = dir.path().join("Games").join("MockUnreal");
        std::fs::create_dir_all(&game_dir).unwrap();

        let custom = GameProfile {
            id: "mock_unreal__12345".to_string(),
            name: "Mock Unreal™".to_string(),
            nexus_domain: None,
            engine: GameEngineKind::Generic,
            icon: "Gamepad2".to_string(),
            banner_color: "#3498db".to_string(),
            banner_image: None,
            steam_app_id: Some(9999998),
            process_names: vec![],
            game_path: game_dir.to_string_lossy().to_string(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: dir
                .path()
                .join("library")
                .join("mock_unreal__12345")
                .to_string_lossy()
                .to_string(),
            categories: vec![],
            safe_reset_targets: vec![],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: true,
            recipe: None,
        };
        let mut official = get_default_profiles(dir.path())
            .into_iter()
            .find(|p| p.id == "mock_unreal_game")
            .unwrap();
        official.game_path = String::new();

        save_profiles(dir.path(), &[custom, official]).unwrap();

        let loaded = load_profiles(dir.path());
        let matched: Vec<_> = loaded
            .iter()
            .filter(|p| p.steam_app_id == Some(9999998))
            .collect();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "mock_unreal_game");
        assert_eq!(matched[0].game_path, game_dir.to_string_lossy());
        assert_eq!(matched[0].nexus_domain.as_deref(), Some("mockunreal"));
        assert!(matched[0].is_installed);
    }

    #[test]
    fn dismissed_default_profile_is_not_readded_on_reload() {
        let dir = tempfile::tempdir().unwrap();
        let alice_dir = dir.path().join("Games").join("Alice");
        std::fs::create_dir_all(&alice_dir).unwrap();
        let detected = vec![SteamGameDetected {
            app_id: 19680,
            name: "Alice: Madness Returns".to_string(),
            install_dir: "Alice".to_string(),
            path: alice_dir.to_string_lossy().to_string(),
            is_installed: true,
            matched_profile_id: Some("alice_madness_returns".to_string()),
            image_url: None,
        }];

        let initial = load_profiles_with_detected(dir.path(), &detected);
        assert!(initial.iter().any(|p| p.id == "alice_madness_returns"));

        let filtered: Vec<_> = initial
            .into_iter()
            .filter(|p| p.id != "alice_madness_returns")
            .collect();
        save_profiles(dir.path(), &filtered).unwrap();
        mark_profile_dismissed(dir.path(), "alice_madness_returns");

        let reloaded = load_profiles_with_detected(dir.path(), &detected);
        assert!(!reloaded.iter().any(|p| p.id == "alice_madness_returns"));

        unmark_profile_dismissed(dir.path(), "alice_madness_returns");
        let restored = load_profiles_with_detected(dir.path(), &detected);
        assert!(restored.iter().any(|p| p.id == "alice_madness_returns"));
    }

    #[test]
    fn load_profiles_with_empty_steam_does_not_add_uninstalled_official_games() {
        let dir = tempfile::tempdir().unwrap();
        let empty = load_profiles_with_detected(dir.path(), &[]);
        assert!(empty.is_empty());

        let silksong_dir = dir.path().join("Games").join("Silksong");
        std::fs::create_dir_all(&silksong_dir).unwrap();
        let detected = vec![SteamGameDetected {
            app_id: 1030300,
            name: "Hollow Knight: Silksong".to_string(),
            install_dir: "Hollow Knight Silksong".to_string(),
            path: silksong_dir.to_string_lossy().to_string(),
            is_installed: true,
            matched_profile_id: Some("silksong".to_string()),
            image_url: None,
        }];

        let loaded = load_profiles_with_detected(dir.path(), &detected);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "silksong");
        assert_eq!(loaded[0].game_path, silksong_dir.to_string_lossy());
    }

    #[test]
    fn load_profiles_preserves_custom_profile_when_it_has_mods() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("Games").join("StellarBlade");
        std::fs::create_dir_all(&game_dir).unwrap();

        let lib_dir = dir.path().join("library").join("stellar_blade__999");
        std::fs::create_dir_all(&lib_dir).unwrap();
        let mut cat = GameCatalog::default();
        cat.add_or_update(ModItem {
            name: "Eve Suit".to_string(),
            category: "Mods".to_string(),
            path: lib_dir.join("Mods/Eve Suit").to_string_lossy().to_string(),
            ..Default::default()
        });
        cat.save(&lib_dir.join("catalog.json")).unwrap();

        let custom = GameProfile {
            id: "stellar_blade__999".to_string(),
            name: "Stellar Blade™".to_string(),
            nexus_domain: None,
            engine: GameEngineKind::Generic,
            icon: "Gamepad2".to_string(),
            banner_color: "#3498db".to_string(),
            banner_image: None,
            steam_app_id: Some(3489700),
            process_names: vec![],
            game_path: game_dir.to_string_lossy().to_string(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: lib_dir.to_string_lossy().to_string(),
            categories: vec![],
            safe_reset_targets: vec![],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: true,
            recipe: None,
        };
        save_profiles(dir.path(), &[custom]).unwrap();

        let loaded = load_profiles(dir.path());
        let sb_profiles: Vec<_> = loaded
            .iter()
            .filter(|p| p.steam_app_id == Some(3489700))
            .collect();
        assert_eq!(sb_profiles.len(), 1);
        assert_eq!(sb_profiles[0].id, "stellar_blade__999");
        assert_eq!(sb_profiles[0].nexus_domain.as_deref(), Some("stellarblade"));
        assert_eq!(sb_profiles[0].engine, GameEngineKind::Unreal);
    }

    #[test]
    fn load_profiles_merges_official_category_file_patterns_into_silksong() {
        let dir = tempfile::tempdir().unwrap();
        let silksong_dir = dir.path().join("Games").join("Silksong");
        std::fs::create_dir_all(&silksong_dir).unwrap();
        let mut official = get_default_profiles(dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        official.game_path = silksong_dir.to_string_lossy().to_string();
        official.categories[0].file_patterns = vec!["*.dll".to_string(), "*.zip".to_string()];
        save_profiles(dir.path(), &[official]).unwrap();

        let loaded = load_profiles_with_detected(dir.path(), &[]);
        let silksong = loaded.iter().find(|p| p.id == "silksong").unwrap();
        assert!(silksong.categories[0].file_patterns.contains(&"*.*".to_string()));
        assert!(silksong.safe_reset_targets.contains(&"Mods/*".to_string()));
    }
}
