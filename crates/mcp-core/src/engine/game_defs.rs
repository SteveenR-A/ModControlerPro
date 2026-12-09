use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::profiles::{GameCategory, GameEngineKind, GameProfile};
use super::recipes::{
    ConflictPolicy, InstallRule, ModDependencySpec, ModLoaderSpec, ModOverrideRule, RecipeRules,
    CURRENT_RECIPE_SCHEMA_VERSION,
};

pub const DEFAULT_RECIPES_REPO: &str = "SteveenR-A/ModControlerPro-Recipes";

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
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    recipe: Option<RecipeRules>,
    #[serde(default)]
    mod_loader: Option<ModLoaderSpec>,
    #[serde(default)]
    ignore_files: Vec<String>,
    #[serde(default)]
    install_rules: Vec<InstallRule>,
    #[serde(default)]
    mod_overrides: Vec<ModOverrideRule>,
    #[serde(default)]
    dependencies: Vec<ModDependencySpec>,
}

fn default_icon() -> String {
    "Gamepad2".to_string()
}

fn default_banner_color() -> String {
    "#7aa2f7".to_string()
}

impl GameDefManifest {
    fn resolved_recipe(&self) -> Result<Option<RecipeRules>, String> {
        let mut recipe = self.recipe.clone();
        if recipe.is_none()
            && (self.schema_version.is_some()
                || self.mod_loader.is_some()
                || !self.ignore_files.is_empty()
                || !self.install_rules.is_empty()
                || !self.mod_overrides.is_empty()
                || !self.dependencies.is_empty())
        {
            recipe = Some(RecipeRules {
                schema_version: self.schema_version.unwrap_or(CURRENT_RECIPE_SCHEMA_VERSION),
                mod_loader: self.mod_loader.clone(),
                ignore_files: self.ignore_files.clone(),
                install_rules: self.install_rules.clone(),
                mod_overrides: self.mod_overrides.clone(),
                dependencies: self.dependencies.clone(),
            });
        } else if let Some(ref mut r) = recipe {
            if let Some(sv) = self.schema_version {
                r.schema_version = sv;
            }
            if r.mod_loader.is_none() && self.mod_loader.is_some() {
                r.mod_loader = self.mod_loader.clone();
            }
            if r.ignore_files.is_empty() && !self.ignore_files.is_empty() {
                r.ignore_files = self.ignore_files.clone();
            }
            if r.install_rules.is_empty() && !self.install_rules.is_empty() {
                r.install_rules = self.install_rules.clone();
            }
            if r.mod_overrides.is_empty() && !self.mod_overrides.is_empty() {
                r.mod_overrides = self.mod_overrides.clone();
            }
            if r.dependencies.is_empty() && !self.dependencies.is_empty() {
                r.dependencies = self.dependencies.clone();
            }
        }
        if let Some(ref r) = recipe {
            if !r.is_supported_schema() {
                return Err(format!(
                    "Receta '{}' tiene schema_version={} no soportada (máximo {}).",
                    self.id, r.schema_version, CURRENT_RECIPE_SCHEMA_VERSION
                ));
            }
        }
        Ok(recipe)
    }

    fn into_profile(self, base_data_dir: &Path) -> Result<GameProfile, String> {
        let recipe = self.resolved_recipe()?;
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

        Ok(GameProfile {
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
            recipe,
        })
    }
}

pub fn recipes_dir(base_data_dir: &Path) -> PathBuf {
    base_data_dir.join("recipes")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecipeSourceDocument {
    pub game_id: String,
    pub file_path: String,
    pub is_json: bool,
    pub content: String,
    pub source_kind: String,
    pub has_embedded_default: bool,
}

#[derive(Debug, Serialize)]
struct GameDefExport<'a> {
    id: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    nexus_domain: Option<&'a str>,
    engine: GameEngineKind,
    icon: &'a str,
    banner_color: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    steam_app_id: Option<u32>,
    process_names: &'a [String],
    supports_reshade: bool,
    supports_vortex_bridge: bool,
    safe_reset_targets: &'a [String],
    categories: &'a [GameCategory],
    recipe: RecipeRules,
}

pub fn embedded_game_def_source(game_id: &str) -> Option<&'static str> {
    EMBEDDED_GAME_DEFS
        .iter()
        .find(|(id, _)| *id == game_id)
        .map(|(_, content)| *content)
}

pub fn generate_starter_recipe_toml(profile: &GameProfile) -> String {
    let first_cat = profile.categories.first();
    let base_dir = first_cat
        .map(|c| c.target_dir.trim_matches('/'))
        .filter(|s| !s.is_empty())
        .unwrap_or("mods");
    let cat_id = first_cat
        .map(|c| c.id.clone())
        .unwrap_or_else(|| "Mods".to_string());

    let recipe = profile.recipe.clone().unwrap_or_else(|| RecipeRules {
        schema_version: CURRENT_RECIPE_SCHEMA_VERSION,
        mod_loader: None,
        ignore_files: vec![
            "README.md".into(),
            "README.txt".into(),
            "CHANGELOG.txt".into(),
            "LICENSE.txt".into(),
        ],
        install_rules: vec![InstallRule {
            pattern: "**/*".into(),
            dest: format!("{base_dir}/{{relpath}}"),
            category: Some(cat_id),
            strip_prefixes: Vec::new(),
            when_archive_has: Vec::new(),
            when_archive_lacks: Vec::new(),
            backup_existing: false,
            conflict_policy: ConflictPolicy::Block,
            executable: false,
        }],
        mod_overrides: Vec::new(),
        dependencies: Vec::new(),
    });

    let export = GameDefExport {
        id: &profile.id,
        name: &profile.name,
        nexus_domain: profile.nexus_domain.as_deref(),
        engine: profile.engine,
        icon: &profile.icon,
        banner_color: &profile.banner_color,
        steam_app_id: profile.steam_app_id,
        process_names: &profile.process_names,
        supports_reshade: profile.supports_reshade,
        supports_vortex_bridge: profile.supports_vortex_bridge,
        safe_reset_targets: &profile.safe_reset_targets,
        categories: &profile.categories,
        recipe,
    };

    toml::to_string_pretty(&export).unwrap_or_else(|_| {
        format!(
            "id = {:?}\nname = {:?}\n\n[recipe]\nschema_version = {}\n",
            profile.id, profile.name, CURRENT_RECIPE_SCHEMA_VERSION
        )
    })
}

pub fn load_recipe_source(
    base_data_dir: &Path,
    profile: &GameProfile,
) -> Result<RecipeSourceDocument, String> {
    let rel = super::storage::relative_path(&profile.id)
        .map_err(|e| format!("ID de receta inválido '{}': {e}", profile.id))?;
    if rel.components().count() != 1 {
        return Err(format!("ID de receta inválido '{}'", profile.id));
    }

    let rec_dir = recipes_dir(base_data_dir);
    let defs_dir = base_data_dir.join("game_defs");
    let candidates = [
        (rec_dir.join(format!("{}.toml", profile.id)), false),
        (rec_dir.join(format!("{}.json", profile.id)), true),
        (defs_dir.join(format!("{}.toml", profile.id)), false),
        (defs_dir.join(format!("{}.json", profile.id)), true),
    ];

    let has_embedded_default = embedded_game_def_source(&profile.id).is_some();

    for (path, is_json) in candidates {
        if path.is_file() {
            let content = fs::read_to_string(&path)
                .map_err(|e| format!("No se pudo leer {}: {e}", path.display()))?;
            return Ok(RecipeSourceDocument {
                game_id: profile.id.clone(),
                file_path: path.to_string_lossy().to_string(),
                is_json,
                content,
                source_kind: "user".to_string(),
                has_embedded_default,
            });
        }
    }

    let default_target = rec_dir.join(format!("{}.toml", profile.id));
    if let Some(src) = embedded_game_def_source(&profile.id) {
        return Ok(RecipeSourceDocument {
            game_id: profile.id.clone(),
            file_path: default_target.to_string_lossy().to_string(),
            is_json: false,
            content: src.to_string(),
            source_kind: "embedded".to_string(),
            has_embedded_default: true,
        });
    }

    Ok(RecipeSourceDocument {
        game_id: profile.id.clone(),
        file_path: default_target.to_string_lossy().to_string(),
        is_json: false,
        content: generate_starter_recipe_toml(profile),
        source_kind: "generated".to_string(),
        has_embedded_default: false,
    })
}

pub fn validate_recipe_content(
    content: &str,
    is_json: bool,
    base_data_dir: &Path,
) -> Result<String, String> {
    let profile = parse_manifest_result(content, is_json, base_data_dir)?;
    Ok(profile.id)
}

fn parse_manifest_result(
    content: &str,
    is_json: bool,
    base_data_dir: &Path,
) -> Result<GameProfile, String> {
    let manifest: GameDefManifest = if is_json {
        serde_json::from_str(content).map_err(|e| format!("JSON inválido: {e}"))?
    } else {
        toml::from_str(content).map_err(|e| format!("TOML inválido: {e}"))?
    };
    let rel = super::storage::relative_path(&manifest.id)
        .map_err(|e| format!("ID de receta inválido '{}': {e}", manifest.id))?;
    if rel.components().count() != 1 {
        return Err(format!("ID de receta inválido '{}'", manifest.id));
    }
    manifest.into_profile(base_data_dir)
}

fn load_recipes_from_dir(
    dir: &Path,
    base_data_dir: &Path,
    profiles: &mut Vec<GameProfile>,
    diagnostics: &mut Vec<String>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('_'))
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("toml") || ext.eq_ignore_ascii_case("json")
                    })
        })
        .collect();
    paths.sort();

    for path in paths {
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        match fs::read_to_string(&path) {
            Ok(content) => match parse_manifest_result(&content, is_json, base_data_dir) {
                Ok(profile) => {
                    if let Some(existing) = profiles.iter_mut().find(|p| p.id == profile.id) {
                        *existing = profile;
                    } else {
                        profiles.push(profile);
                    }
                }
                Err(err) => {
                    let msg = format!("{}: {err}", path.display());
                    eprintln!("Receta ignorada ({msg})");
                    diagnostics.push(msg);
                }
            },
            Err(err) => {
                let msg = format!("{}: {err}", path.display());
                eprintln!("No se pudo leer receta ({msg})");
                diagnostics.push(msg);
            }
        }
    }
}

pub fn list_recipe_diagnostics(base_data_dir: &Path) -> Vec<String> {
    let mut profiles = Vec::new();
    let mut diagnostics = Vec::new();
    load_recipes_from_dir(
        &base_data_dir.join("game_defs"),
        base_data_dir,
        &mut profiles,
        &mut diagnostics,
    );
    load_recipes_from_dir(
        &recipes_dir(base_data_dir),
        base_data_dir,
        &mut profiles,
        &mut diagnostics,
    );
    diagnostics
}

/// Loads built-in TOML game manifests and overlays user recipes from
/// `<base_data_dir>/game_defs/*.{toml,json}` and `<base_data_dir>/recipes/*.{toml,json}`.
pub fn load_default_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    let mut profiles: Vec<GameProfile> = Vec::new();
    let mut diagnostics: Vec<String> = Vec::new();

    for (name, content) in EMBEDDED_GAME_DEFS {
        match parse_manifest_result(content, false, base_data_dir) {
            Ok(profile) => profiles.push(profile),
            Err(err) => eprintln!("Error parsing embedded game manifest '{name}': {err}"),
        }
    }

    load_recipes_from_dir(
        &base_data_dir.join("game_defs"),
        base_data_dir,
        &mut profiles,
        &mut diagnostics,
    );
    load_recipes_from_dir(
        &recipes_dir(base_data_dir),
        base_data_dir,
        &mut profiles,
        &mut diagnostics,
    );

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

    #[test]
    fn loads_toml_and_json_recipes_overrides_builtin_and_rejects_bad_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let rec_dir = recipes_dir(dir.path());
        fs::create_dir_all(&rec_dir).unwrap();

        fs::write(
            rec_dir.join("override_silksong.json"),
            r#"{
  "schema_version": 1,
  "id": "silksong",
  "name": "Silksong Custom Recipe",
  "engine": "unity",
  "categories": [
    {
      "id": "Mods",
      "label": "Plugins",
      "target_dir": "BepInEx/plugins",
      "file_patterns": ["*.*"],
      "primary_file": "",
      "slot_based": false
    }
  ],
  "install_rules": [
    {
      "match": "**/*.dll",
      "dest": "BepInEx/plugins/{filename}",
      "category": "Mods",
      "conflict_policy": "overwrite_slot"
    }
  ]
}"#,
        )
        .unwrap();

        fs::write(
            rec_dir.join("future_schema.toml"),
            r#"
schema_version = 99
id = "future_game"
name = "Future Game"
"#,
        )
        .unwrap();

        let profiles = load_default_profiles(dir.path());
        let silksong = profiles
            .iter()
            .find(|p| p.id == "silksong")
            .expect("silksong override should exist");
        assert_eq!(silksong.name, "Silksong Custom Recipe");
        assert!(silksong
            .recipe
            .as_ref()
            .is_some_and(|r| r.install_rules.len() == 1));
        assert!(!profiles.iter().any(|p| p.id == "future_game"));

        let diags = list_recipe_diagnostics(dir.path());
        assert_eq!(diags.len(), 1);
        assert!(diags[0].contains("schema_version=99"));
    }

    #[test]
    fn load_recipe_source_resolves_embedded_user_and_generated_starter() {
        let dir = tempfile::tempdir().unwrap();
        let profiles = load_default_profiles(dir.path());
        let silksong = profiles.iter().find(|p| p.id == "silksong").unwrap();

        let embedded = load_recipe_source(dir.path(), silksong).unwrap();
        assert_eq!(embedded.source_kind, "embedded");
        assert!(embedded.has_embedded_default);
        assert!(!embedded.is_json);
        assert!(embedded.content.contains("id = \"silksong\""));

        let rec_dir = recipes_dir(dir.path());
        fs::create_dir_all(&rec_dir).unwrap();
        fs::write(rec_dir.join("silksong.json"), r#"{"id":"silksong","name":"Custom"}"#).unwrap();
        let user_doc = load_recipe_source(dir.path(), silksong).unwrap();
        assert_eq!(user_doc.source_kind, "user");
        assert!(user_doc.is_json);
        assert!(user_doc.has_embedded_default);

        let custom_profile = GameProfile {
            id: "custom_game_123".into(),
            name: "Juego \"Especial\" \\ Test".into(),
            nexus_domain: None,
            engine: GameEngineKind::Generic,
            icon: "Gamepad2".into(),
            banner_color: "#3498db".into(),
            banner_image: None,
            steam_app_id: Some(99999),
            process_names: vec!["Game.exe".into()],
            game_path: "C:\\Games\\Test".into(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: dir.path().join("library/custom_game_123").to_string_lossy().into(),
            categories: vec![GameCategory {
                id: "Mods".into(),
                label: "Mods".into(),
                target_dir: "mods".into(),
                file_patterns: vec!["*.*".into()],
                primary_file: String::new(),
                slot_based: false,
            }],
            safe_reset_targets: vec!["mods/*".into()],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: true,
            recipe: None,
        };
        let generated = load_recipe_source(dir.path(), &custom_profile).unwrap();
        assert_eq!(generated.source_kind, "generated");
        assert!(!generated.has_embedded_default);
        assert_eq!(
            validate_recipe_content(&generated.content, false, dir.path()).unwrap(),
            "custom_game_123"
        );
    }
}
