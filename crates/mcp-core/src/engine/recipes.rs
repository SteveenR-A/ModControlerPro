use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

use super::catalog::GameCatalog;
use super::nexus::NexusModRequirement;
use super::profiles::GameProfile;
use super::storage::{glob_matches, relative_path};

pub const CURRENT_RECIPE_SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    CURRENT_RECIPE_SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModLoaderSpec {
    pub name: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub verify_files: Vec<String>,
    #[serde(default)]
    pub launch_hint_linux: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModLoaderStatus {
    pub name: String,
    pub required: bool,
    pub installed: bool,
    pub missing_files: Vec<String>,
    pub launch_hint_linux: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    Block,
    OverwriteSlot,
    KeepExisting,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallRule {
    #[serde(rename = "match")]
    pub pattern: String,
    pub dest: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub strip_prefixes: Vec<String>,
    #[serde(default)]
    pub when_archive_has: Vec<String>,
    #[serde(default)]
    pub when_archive_lacks: Vec<String>,
    #[serde(default)]
    pub backup_existing: bool,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub executable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModDependencySpec {
    pub name: String,
    #[serde(default)]
    pub nexus_mod_id: Option<u64>,
    #[serde(default)]
    pub nexus_domain: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub when_mod_name_matches: Option<String>,
    #[serde(default)]
    pub when_files_match: Option<String>,
    #[serde(default)]
    pub verify_game_file: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModOverrideRule {
    #[serde(default)]
    pub nexus_mod_id: Option<u64>,
    #[serde(default)]
    pub name_pattern: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub install_rules: Vec<InstallRule>,
    #[serde(default)]
    pub dependencies: Vec<ModDependencySpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingDependency {
    pub name: String,
    pub nexus_mod_id: Option<u64>,
    pub nexus_domain: Option<String>,
    pub url: Option<String>,
    pub note: String,
    pub is_nexus: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecipeRules {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub mod_loader: Option<ModLoaderSpec>,
    #[serde(default)]
    pub ignore_files: Vec<String>,
    #[serde(default)]
    pub install_rules: Vec<InstallRule>,
    #[serde(default)]
    pub mod_overrides: Vec<ModOverrideRule>,
    #[serde(default)]
    pub dependencies: Vec<ModDependencySpec>,
}

impl Default for RecipeRules {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_RECIPE_SCHEMA_VERSION,
            mod_loader: None,
            ignore_files: Vec::new(),
            install_rules: Vec::new(),
            mod_overrides: Vec::new(),
            dependencies: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRuleTarget {
    pub target_rel: String,
    pub category: Option<String>,
    pub backup_existing: bool,
    pub conflict_policy: ConflictPolicy,
    pub executable: bool,
}

pub fn sanitize_mod_dir_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "Mod".to_string()
    } else {
        trimmed.to_string()
    }
}

fn expand_glob_candidates(pattern: &str) -> Vec<String> {
    let norm = pattern.replace('\\', "/").trim_start_matches('/').to_string();
    let mut candidates = vec![norm.clone()];
    if let Some(stripped) = norm.strip_prefix("**/") {
        candidates.push(stripped.to_string());
    }
    let mut idx = 0;
    while idx < candidates.len() {
        let cur = candidates[idx].clone();
        if cur.contains("/**/") {
            let collapsed = cur.replacen("/**/", "/", 1);
            if !candidates.contains(&collapsed) {
                candidates.push(collapsed);
            }
        }
        if let Some(stripped_end) = cur.strip_suffix("/**") {
            let with_star = format!("{stripped_end}/*");
            if !candidates.contains(&with_star) {
                candidates.push(with_star);
            }
        }
        idx += 1;
    }
    candidates
}

pub fn recipe_glob_matches(pattern: &str, rel_path: &str, filename: &str) -> bool {
    let pat_norm = pattern.replace('\\', "/");
    if !pat_norm.contains('/') {
        return glob_matches(&pat_norm, filename);
    }
    let rel_norm = rel_path.replace('\\', "/");
    let rel_trimmed = rel_norm.trim_start_matches('/');
    expand_glob_candidates(&pat_norm)
        .iter()
        .any(|cand| glob_matches(cand, rel_trimmed))
}

fn strip_rule_prefixes<'a>(
    rel_trimmed: &'a str,
    filename: &'a str,
    strip_prefixes: &[String],
) -> &'a str {
    let rel_low = rel_trimmed.to_ascii_lowercase();
    for prefix in strip_prefixes {
        let p_norm = prefix.replace('\\', "/");
        let p_trimmed = p_norm.trim_start_matches('/');
        if p_trimmed.is_empty() {
            continue;
        }
        let p_low = p_trimmed.to_ascii_lowercase();
        if let Some(pos) = rel_low.find(&p_low) {
            let tail = rel_trimmed[pos + p_trimmed.len()..].trim_start_matches('/');
            return if tail.is_empty() { filename } else { tail };
        }
    }
    if rel_trimmed.is_empty() {
        filename
    } else {
        rel_trimmed
    }
}

fn collapse_slashes(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut prev_slash = false;
    for ch in value.chars() {
        let mapped = if ch == '\\' { '/' } else { ch };
        if mapped == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(mapped);
            prev_slash = false;
        }
    }
    out.trim_matches('/').to_string()
}

impl RecipeRules {
    pub fn is_supported_schema(&self) -> bool {
        self.schema_version >= 1 && self.schema_version <= CURRENT_RECIPE_SCHEMA_VERSION
    }

    pub fn is_ignored(&self, rel_path: &str, filename: &str) -> bool {
        self.ignore_files
            .iter()
            .any(|pat| recipe_glob_matches(pat, rel_path, filename))
    }

    fn override_matches(ov: &ModOverrideRule, mod_name: &str, nexus_mod_id: Option<u64>) -> bool {
        if let (Some(req_id), Some(actual_id)) = (ov.nexus_mod_id, nexus_mod_id) {
            if req_id == actual_id {
                return true;
            }
        }
        if let Some(ref pat) = ov.name_pattern {
            if glob_matches(pat, mod_name)
                || mod_name
                    .to_ascii_lowercase()
                    .contains(&pat.trim_matches('*').to_ascii_lowercase())
            {
                return true;
            }
        }
        false
    }

    fn eval_rule_list(
        rules: &[InstallRule],
        rel_trimmed: &str,
        filename: &str,
        safe_mod: &str,
        cat_dir_clean: &str,
        archive_entries: &[(String, String)],
    ) -> Option<ResolvedRuleTarget> {
        for rule in rules {
            let has_ok = rule.when_archive_has.iter().all(|req| {
                archive_entries
                    .iter()
                    .any(|(r, f)| recipe_glob_matches(req, r, f))
            });
            if !has_ok {
                continue;
            }
            let lacks_ok = rule.when_archive_lacks.iter().all(|forbid| {
                !archive_entries
                    .iter()
                    .any(|(r, f)| recipe_glob_matches(forbid, r, f))
            });
            if !lacks_ok {
                continue;
            }
            if !recipe_glob_matches(&rule.pattern, rel_trimmed, filename) {
                continue;
            }

            let stripped_rel = strip_rule_prefixes(rel_trimmed, filename, &rule.strip_prefixes);
            let substituted = rule
                .dest
                .replace("{filename}", filename)
                .replace("{relpath}", stripped_rel)
                .replace("{mod_name}", safe_mod)
                .replace("{category_dir}", cat_dir_clean);
            let target_rel = collapse_slashes(&substituted);
            if relative_path(&target_rel).is_err() {
                return None;
            }
            return Some(ResolvedRuleTarget {
                target_rel,
                category: rule.category.clone(),
                backup_existing: rule.backup_existing,
                conflict_policy: rule.conflict_policy,
                executable: rule.executable,
            });
        }
        None
    }

    pub fn resolve(
        &self,
        rel_path: &str,
        filename: &str,
        mod_name: &str,
        category_dir: &str,
        archive_entries: &[(String, String)],
    ) -> Option<ResolvedRuleTarget> {
        self.resolve_for_mod(
            rel_path,
            filename,
            mod_name,
            None,
            category_dir,
            archive_entries,
        )
    }

    pub fn resolve_for_mod(
        &self,
        rel_path: &str,
        filename: &str,
        mod_name: &str,
        nexus_mod_id: Option<u64>,
        category_dir: &str,
        archive_entries: &[(String, String)],
    ) -> Option<ResolvedRuleTarget> {
        if !self.is_supported_schema() || self.is_ignored(rel_path, filename) {
            return None;
        }

        let rel_norm = rel_path.replace('\\', "/");
        let rel_trimmed = rel_norm.trim_start_matches('/');
        let safe_mod = sanitize_mod_dir_name(mod_name);
        let cat_dir_clean = category_dir.replace('\\', "/");
        let cat_dir_clean = cat_dir_clean.trim_matches('/');

        for ov in &self.mod_overrides {
            if Self::override_matches(ov, mod_name, nexus_mod_id) {
                if let Some(hit) = Self::eval_rule_list(
                    &ov.install_rules,
                    rel_trimmed,
                    filename,
                    &safe_mod,
                    cat_dir_clean,
                    archive_entries,
                ) {
                    return Some(hit);
                }
            }
        }

        Self::eval_rule_list(
            &self.install_rules,
            rel_trimmed,
            filename,
            &safe_mod,
            cat_dir_clean,
            archive_entries,
        )
    }

    pub fn check_mod_loader(&self, game_dir: &Path) -> Option<ModLoaderStatus> {
        let loader = self.mod_loader.as_ref()?;
        let mut missing_files = Vec::new();
        for rel in &loader.verify_files {
            if let Ok(safe_rel) = relative_path(rel) {
                if !game_dir.join(safe_rel).exists() {
                    missing_files.push(rel.clone());
                }
            } else {
                missing_files.push(rel.clone());
            }
        }
        let installed = !loader.verify_files.is_empty() && missing_files.is_empty();
        Some(ModLoaderStatus {
            name: loader.name.clone(),
            required: loader.required,
            installed,
            missing_files,
            launch_hint_linux: loader.launch_hint_linux.clone(),
        })
    }
}

fn normalize_dep_token(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn dep_words(value: &str) -> Vec<String> {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

fn tokens_overlap(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || (a.len() >= 4 && b.contains(a)) || (b.len() >= 4 && a.contains(b))
}

fn names_match_dependency(a_raw: &str, b_raw: &str) -> bool {
    let a = normalize_dep_token(a_raw);
    let b = normalize_dep_token(b_raw);
    if tokens_overlap(&a, &b) {
        return true;
    }
    let words_a = dep_words(a_raw);
    let words_b = dep_words(b_raw);
    if words_a.len() >= 2 && words_b.len() >= 2 {
        let (shorter, longer) = if words_a.len() <= words_b.len() {
            (&words_a, &words_b)
        } else {
            (&words_b, &words_a)
        };
        if shorter.iter().all(|w| longer.contains(w)) {
            return true;
        }
    }
    false
}

pub fn catalog_has_mod(catalog: &GameCatalog, req_mod_id: Option<u64>, req_name: &str) -> bool {
    let target_norm = normalize_dep_token(req_name);
    for mods in catalog.categories.values() {
        for (item_key, item) in mods {
            if let (Some(want_id), Some(have_id)) = (req_mod_id, item.nexus_mod_id) {
                if want_id == have_id {
                    return true;
                }
            }
            if !target_norm.is_empty() {
                let key_norm = normalize_dep_token(item_key);
                let name_norm = normalize_dep_token(&item.name);
                if key_norm == target_norm
                    || name_norm == target_norm
                    || (target_norm.len() >= 5
                        && (key_norm.contains(&target_norm) || name_norm.contains(&target_norm)))
                    || (key_norm.len() >= 5 && target_norm.contains(&key_norm))
                    || (name_norm.len() >= 5 && target_norm.contains(&name_norm))
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn find_missing_dependencies(
    profile: &GameProfile,
    catalog: &GameCatalog,
    mod_name: &str,
    nexus_mod_id: Option<u64>,
    mod_files: &[String],
    nexus_requirements: &[NexusModRequirement],
) -> Vec<MissingDependency> {
    let mut missing = Vec::new();
    let mut seen_ids: HashSet<u64> = HashSet::new();
    let mut seen_names: Vec<String> = Vec::new();
    let default_domain = profile.nexus_domain.clone();

    let mut push_missing = |dep: MissingDependency| {
        if let (Some(dep_id), Some(cur_id)) = (dep.nexus_mod_id, nexus_mod_id) {
            if dep_id == cur_id {
                return;
            }
        }
        if names_match_dependency(mod_name, &dep.name) {
            return;
        }
        if let Some(id) = dep.nexus_mod_id {
            if !seen_ids.insert(id) {
                return;
            }
        }
        if seen_names
            .iter()
            .any(|existing| names_match_dependency(existing, &dep.name))
        {
            return;
        }
        seen_names.push(dep.name.clone());
        missing.push(dep);
    };

    for req in nexus_requirements {
        if catalog_has_mod(catalog, req.mod_id, &req.mod_name) {
            continue;
        }
        let is_nexus = !req.external && req.mod_id.is_some();
        let url = req
            .url
            .clone()
            .filter(|u| !u.trim().is_empty())
            .or_else(|| {
                if is_nexus {
                    match (&default_domain, req.mod_id) {
                        (Some(domain), Some(id)) => {
                            Some(format!("https://www.nexusmods.com/{domain}/mods/{id}?tab=files"))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            });
        push_missing(MissingDependency {
            name: req.mod_name.clone(),
            nexus_mod_id: req.mod_id,
            nexus_domain: is_nexus.then(|| default_domain.clone()).flatten(),
            url,
            note: req.notes.clone(),
            is_nexus,
        });
    }

    if let Some(recipe) = profile.recipe.as_ref().filter(|r| r.is_supported_schema()) {
        let game_dir = profile.get_active_game_dir();
        let mut recipe_deps: Vec<&ModDependencySpec> = recipe.dependencies.iter().collect();
        for ov in &recipe.mod_overrides {
            if RecipeRules::override_matches(ov, mod_name, nexus_mod_id) {
                recipe_deps.extend(ov.dependencies.iter());
            }
        }

        for dep in recipe_deps {
            if let Some(ref pat) = dep.when_mod_name_matches {
                if !glob_matches(pat, mod_name)
                    && !mod_name
                        .to_ascii_lowercase()
                        .contains(&pat.trim_matches('*').to_ascii_lowercase())
                {
                    continue;
                }
            }
            if let Some(ref file_pat) = dep.when_files_match {
                let matched = mod_files.iter().any(|f| {
                    let fname = Path::new(f)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(f);
                    recipe_glob_matches(file_pat, f, fname)
                });
                if !matched {
                    continue;
                }
            }
            if let Some(ref game_rel) = dep.verify_game_file {
                if let Ok(safe_rel) = relative_path(game_rel) {
                    if game_dir.join(safe_rel).exists() {
                        continue;
                    }
                }
            }
            if catalog_has_mod(catalog, dep.nexus_mod_id, &dep.name) {
                continue;
            }
            let dep_domain = dep
                .nexus_domain
                .clone()
                .or_else(|| default_domain.clone());
            let is_nexus = dep.nexus_mod_id.is_some();
            let url = dep.url.clone().or_else(|| match (&dep_domain, dep.nexus_mod_id) {
                (Some(domain), Some(id)) => {
                    Some(format!("https://www.nexusmods.com/{domain}/mods/{id}?tab=files"))
                }
                _ => None,
            });
            push_missing(MissingDependency {
                name: dep.name.clone(),
                nexus_mod_id: dep.nexus_mod_id,
                nexus_domain: dep_domain,
                url,
                note: dep.note.clone().unwrap_or_default(),
                is_nexus,
            });
        }
    }

    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_glob_matches_root_and_nested_files() {
        assert!(recipe_glob_matches("**/*.dll", "AutoMap.dll", "AutoMap.dll"));
        assert!(recipe_glob_matches(
            "**/*.dll",
            "BepInEx/plugins/AutoMap.dll",
            "AutoMap.dll"
        ));
        assert!(recipe_glob_matches(
            "**/LogicMods/**/*.pak",
            "LogicMods/MyMod_P.pak",
            "MyMod_P.pak"
        ));
        assert!(recipe_glob_matches(
            "**/LogicMods/**/*.pak",
            "SB/Content/Paks/LogicMods/Sub/MyMod_P.pak",
            "MyMod_P.pak"
        ));
        assert!(!recipe_glob_matches(
            "**/LogicMods/**/*.pak",
            "SB/Content/Paks/~mods/MyMod_P.pak",
            "MyMod_P.pak"
        ));
    }

    #[test]
    fn resolve_evaluates_conditions_prefixes_ignores_and_traversal_safety() {
        let rules = RecipeRules {
            schema_version: 1,
            mod_loader: None,
            ignore_files: vec!["README.md".into(), "*.png".into()],
            mod_overrides: vec![],
            dependencies: vec![],
            install_rules: vec![
                InstallRule {
                    pattern: "**/BepInEx.Preloader.dll".into(),
                    dest: "BepInEx/core/{filename}".into(),
                    category: Some("BepInEx".into()),
                    strip_prefixes: vec![],
                    when_archive_has: vec!["BepInEx.Preloader.dll".into()],
                    when_archive_lacks: vec![],
                    backup_existing: false,
                    conflict_policy: ConflictPolicy::Block,
                    executable: false,
                },
                InstallRule {
                    pattern: "*.evil".into(),
                    dest: "../../{filename}".into(),
                    category: None,
                    strip_prefixes: vec![],
                    when_archive_has: vec![],
                    when_archive_lacks: vec![],
                    backup_existing: false,
                    conflict_policy: ConflictPolicy::Block,
                    executable: false,
                },
                InstallRule {
                    pattern: "**/*".into(),
                    dest: "{category_dir}/{mod_name}/{relpath}".into(),
                    category: Some("Mods".into()),
                    strip_prefixes: vec!["BepInEx/plugins/".into()],
                    when_archive_has: vec![],
                    when_archive_lacks: vec!["BepInEx.Preloader.dll".into()],
                    backup_existing: false,
                    conflict_policy: ConflictPolicy::Block,
                    executable: false,
                },
            ],
        };

        let plugin_entries = vec![
            ("BepInEx/plugins/AutoMap.dll".into(), "AutoMap.dll".into()),
            ("README.md".into(), "README.md".into()),
        ];
        assert!(rules
            .resolve(
                "README.md",
                "README.md",
                "AutoMap",
                "BepInEx/plugins",
                &plugin_entries
            )
            .is_none());
        let resolved = rules
            .resolve(
                "BepInEx/plugins/AutoMap.dll",
                "AutoMap.dll",
                "AutoMap",
                "BepInEx/plugins",
                &plugin_entries,
            )
            .unwrap();
        assert_eq!(resolved.target_rel, "BepInEx/plugins/AutoMap/AutoMap.dll");

        // Traversal dest must be rejected cleanly
        assert!(rules
            .resolve(
                "payload.evil",
                "payload.evil",
                "EvilMod",
                "Mods",
                &[("payload.evil".into(), "payload.evil".into())]
            )
            .is_none());

        // Unsupported schema_version must refuse resolution
        let bad = RecipeRules {
            schema_version: 99,
            ..rules
        };
        assert!(!bad.is_supported_schema());
        assert!(bad
            .resolve(
                "BepInEx/plugins/AutoMap.dll",
                "AutoMap.dll",
                "AutoMap",
                "BepInEx/plugins",
                &plugin_entries
            )
            .is_none());
    }

    #[test]
    fn mod_overrides_prioritize_by_nexus_id_and_name_pattern() {
        let rules = RecipeRules {
            schema_version: 1,
            mod_loader: None,
            ignore_files: vec![],
            install_rules: vec![InstallRule {
                pattern: "**/*.pak".into(),
                dest: "SB/Content/Paks/~mods/{filename}".into(),
                category: Some("Paks".into()),
                strip_prefixes: vec![],
                when_archive_has: vec![],
                when_archive_lacks: vec![],
                backup_existing: false,
                conflict_policy: ConflictPolicy::Block,
                executable: false,
            }],
            mod_overrides: vec![
                ModOverrideRule {
                    nexus_mod_id: Some(777),
                    name_pattern: None,
                    note: Some("Logic override".into()),
                    install_rules: vec![InstallRule {
                        pattern: "**/*.pak".into(),
                        dest: "SB/Content/Paks/LogicMods/{filename}".into(),
                        category: Some("LogicMods".into()),
                        strip_prefixes: vec![],
                        when_archive_has: vec![],
                        when_archive_lacks: vec![],
                        backup_existing: false,
                        conflict_policy: ConflictPolicy::Block,
                        executable: false,
                    }],
                    dependencies: vec![],
                },
                ModOverrideRule {
                    nexus_mod_id: None,
                    name_pattern: Some("*SpecialPreset*".into()),
                    note: None,
                    install_rules: vec![InstallRule {
                        pattern: "**/*.ini".into(),
                        dest: "Custom/{filename}".into(),
                        category: Some("ReShade".into()),
                        strip_prefixes: vec![],
                        when_archive_has: vec![],
                        when_archive_lacks: vec![],
                        backup_existing: false,
                        conflict_policy: ConflictPolicy::OverwriteSlot,
                        executable: false,
                    }],
                    dependencies: vec![],
                },
            ],
            dependencies: vec![],
        };

        let entries = vec![("Mod_P.pak".into(), "Mod_P.pak".into())];
        let hit_id = rules
            .resolve_for_mod(
                "Mod_P.pak",
                "Mod_P.pak",
                "Whatever",
                Some(777),
                "SB/Content/Paks/~mods",
                &entries,
            )
            .unwrap();
        assert_eq!(hit_id.target_rel, "SB/Content/Paks/LogicMods/Mod_P.pak");

        let fallback = rules
            .resolve_for_mod(
                "Mod_P.pak",
                "Mod_P.pak",
                "NormalOutfit",
                Some(123),
                "SB/Content/Paks/~mods",
                &entries,
            )
            .unwrap();
        assert_eq!(fallback.target_rel, "SB/Content/Paks/~mods/Mod_P.pak");

        let hit_name = rules
            .resolve_for_mod(
                "My.ini",
                "My.ini",
                "My SpecialPreset v2",
                None,
                "SB/Binaries/Win64",
                &[("My.ini".into(), "My.ini".into())],
            )
            .unwrap();
        assert_eq!(hit_name.target_rel, "Custom/My.ini");
        assert_eq!(hit_name.conflict_policy, ConflictPolicy::OverwriteSlot);
    }

    #[test]
    fn find_missing_dependencies_deduplicates_and_checks_disk_and_catalog() {
        use super::super::catalog::ModItem;
        use super::super::game_defs::load_default_profiles;

        let dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();

        let mut catalog = GameCatalog::default();
        let nexus_reqs = vec![NexusModRequirement {
            mod_id: Some(150),
            mod_name: "Custom Nanosuit System (CNS)".into(),
            url: None,
            notes: "Required for CNS outfits".into(),
            external: false,
        }];

        let missing = find_missing_dependencies(
            &profile,
            &catalog,
            "Viessa _CNS_",
            Some(286),
            &["Viessa_P.pak".into()],
            &nexus_reqs,
        );
        // Should contain CNS (deduplicated against recipe dep) + UE4SS (since dwmapi.dll missing)
        assert_eq!(missing.len(), 2);
        assert!(missing.iter().any(|d| d.name.contains("CNS")));
        assert!(missing.iter().any(|d| d.name == "UE4SS"));

        // Creating dwmapi.dll satisfies UE4SS via verify_game_file, and adding CNS to catalog satisfies CNS
        std::fs::create_dir_all(game_dir.path().join("SB/Binaries/Win64")).unwrap();
        std::fs::write(game_dir.path().join("SB/Binaries/Win64/dwmapi.dll"), b"dll").unwrap();
        catalog.add_or_update(ModItem {
            name: "Custom Nanosuit System".into(),
            category: "UE4SS".into(),
            nexus_mod_id: Some(150),
            ..Default::default()
        });
        let missing_after = find_missing_dependencies(
            &profile,
            &catalog,
            "Viessa _CNS_",
            Some(286),
            &["Viessa_P.pak".into()],
            &nexus_reqs,
        );
        assert!(missing_after.is_empty());
    }

    #[test]
    fn find_missing_dependencies_skips_self_and_deduplicates_partial_names() {
        use super::super::game_defs::load_default_profiles;

        let dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();

        let catalog = GameCatalog::default();
        let nexus_reqs = vec![NexusModRequirement {
            mod_id: Some(18),
            mod_name: "UE4SS For Stellar Blade".into(),
            url: None,
            notes: String::new(),
            external: false,
        }];

        let missing = find_missing_dependencies(
            &profile,
            &catalog,
            "CNS - Custom Nanosuit System",
            Some(1496),
            &["CustomNanosuitSystem_P.pak".into()],
            &nexus_reqs,
        );
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].name, "UE4SS For Stellar Blade");
    }
}
