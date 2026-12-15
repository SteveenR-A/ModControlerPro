use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use sysinfo::System;

use super::catalog::GameCatalog;
use super::hash_cache::HashCache;
use super::profiles::GameProfile;
use super::storage::resolve_dir_case_insensitive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameStateResponse {
    pub is_game_running: bool,
    pub active_slots: HashMap<String, String>,
    pub active_weapons_count: usize,
    pub active_mods: Vec<String>,
    pub reshade_active_preset: Option<String>,
}

pub struct GameStateManager;

impl GameStateManager {
    pub fn get_state(
        profile: &GameProfile,
        catalog: &GameCatalog,
        hash_cache: &HashCache,
    ) -> GameStateResponse {
        // 1. Process check
        let is_game_running = Self::is_process_running(&profile.process_names);

        let mut active_slots = HashMap::new();
        let mut active_mods = Vec::new();
        let mut weapons_count = 0;
        let game_dir = profile.get_active_game_dir();

        if profile.id == "nier_automata" {
            let data_pl = resolve_dir_case_insensitive(&game_dir, "data/pl");
            let data_wp = resolve_dir_case_insensitive(&game_dir, "data/wp");

            // 2B
            let active_2b = Self::match_nier_slot(&data_pl, "pl000d.dtt", "pl0000.dtt", "2B", catalog, hash_cache);
            if !active_2b.contains("Vanilla") {
                active_mods.push(active_2b.clone());
            }
            active_slots.insert("2B".to_string(), active_2b);

            // A2
            let active_a2 = Self::match_nier_slot(&data_pl, "pl010d.dtt", "pl0100.dtt", "A2", catalog, hash_cache);
            if !active_a2.contains("Vanilla") {
                active_mods.push(active_a2.clone());
            }
            active_slots.insert("A2".to_string(), active_a2);

            // 9S
            let active_9s = Self::match_nier_slot(&data_pl, "pl020d.dtt", "pl0200.dtt", "9S", catalog, hash_cache);
            if !active_9s.contains("Vanilla") {
                active_mods.push(active_9s.clone());
            }
            active_slots.insert("9S".to_string(), active_9s);

            // Weapons
            if data_wp.exists() {
                if let Ok(entries) = std::fs::read_dir(&data_wp) {
                    weapons_count = entries.flatten().filter(|e| e.path().is_file()).count();
                }
            }

            // Identify active weapon mods from catalog (tanto directos como de packs modulares)
            let mut active_wp_names = Vec::new();
            if let Some(wp_mods) = catalog.categories.get("Weapon") {
                for (name, item) in wp_mods {
                    if item.is_active {
                        active_wp_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
            }
            for mods in catalog.categories.values() {
                for item in mods.values() {
                    for comp in &item.components {
                        if comp.category == "Weapon" && comp.is_active {
                            let label = format!("{} ({})", comp.name, item.name);
                            if !active_wp_names.contains(&label) && !active_wp_names.contains(&item.name) {
                                active_wp_names.push(label);
                                active_mods.push(item.name.clone());
                            }
                        }
                    }
                }
            }
            if !active_wp_names.is_empty() {
                active_slots.insert("Weapon".to_string(), active_wp_names.join(", "));
            } else if weapons_count > 0 {
                active_slots.insert("Weapon".to_string(), format!("{} archivos de arma activos", weapons_count));
            }

            // Identify active texture mods from catalog
            if let Some(tex_mods) = catalog.categories.get("Texture") {
                let mut active_tex_names = Vec::new();
                for (name, item) in tex_mods {
                    if item.is_active {
                        active_tex_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_tex_names.is_empty() {
                    active_slots.insert("Texture".to_string(), active_tex_names.join(", "));
                }
            }

            // Plugins (LodMod)
            if let Some(plugin_mods) = catalog.categories.get("Plugins") {
                let mut active_plugin_names = Vec::new();
                for (name, item) in plugin_mods {
                    if item.is_active {
                        active_plugin_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_plugin_names.is_empty() {
                    active_slots.insert("Plugins".to_string(), active_plugin_names.join(", "));
                }
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = resolve_dir_case_insensitive(&game_dir, "data/chr");
            let data_wp = resolve_dir_case_insensitive(&game_dir, "data/wp");
            let data_pl = resolve_dir_case_insensitive(&game_dir, "data/pl");

            // Chr / Models
            if let Some(chr_mods) = catalog.categories.get("Chr") {
                let mut active_chr_names = Vec::new();
                for (name, item) in chr_mods {
                    if item.is_active {
                        active_chr_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_chr_names.is_empty() {
                    active_slots.insert("Chr".to_string(), active_chr_names.join(", "));
                }
            } else if data_chr.exists() {
                if let Ok(entries) = std::fs::read_dir(&data_chr) {
                    let c = entries.flatten().filter(|e| e.path().is_file()).count();
                    if c > 0 {
                        active_slots.insert("Chr".to_string(), format!("{} archivos de personaje", c));
                    }
                }
            }

            // Weapons
            if let Some(wp_mods) = catalog.categories.get("Weapon") {
                let mut active_wp_names = Vec::new();
                for (name, item) in wp_mods {
                    if item.is_active {
                        active_wp_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_wp_names.is_empty() {
                    active_slots.insert("Weapon".to_string(), active_wp_names.join(", "));
                }
            } else if data_wp.exists() {
                if let Ok(entries) = std::fs::read_dir(&data_wp) {
                    weapons_count = entries.flatten().filter(|e| e.path().is_file()).count();
                    if weapons_count > 0 {
                        active_slots.insert("Weapon".to_string(), format!("{} archivos de arma", weapons_count));
                    }
                }
            }

            // Pl / Animations
            if let Some(pl_mods) = catalog.categories.get("Pl") {
                let mut active_pl_names = Vec::new();
                for (name, item) in pl_mods {
                    if item.is_active {
                        active_pl_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_pl_names.is_empty() {
                    active_slots.insert("Pl".to_string(), active_pl_names.join(", "));
                }
            } else if data_pl.exists() {
                if let Ok(entries) = std::fs::read_dir(&data_pl) {
                    let c = entries.flatten().filter(|e| e.path().is_file()).count();
                    if c > 0 {
                        active_slots.insert("Pl".to_string(), format!("{} archivos PL", c));
                    }
                }
            }

            // Textures (Special K)
            if let Some(tex_mods) = catalog.categories.get("Texture") {
                let mut active_tex_names = Vec::new();
                for (name, item) in tex_mods {
                    if item.is_active {
                        active_tex_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_tex_names.is_empty() {
                    active_slots.insert("Texture".to_string(), active_tex_names.join(", "));
                }
            }

            // Plugins & Fixes
            if let Some(plugin_mods) = catalog.categories.get("Plugins") {
                let mut active_plugin_names = Vec::new();
                for (name, item) in plugin_mods {
                    if item.is_active {
                        active_plugin_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_plugin_names.is_empty() {
                    active_slots.insert("Plugins".to_string(), active_plugin_names.join(", "));
                }
            }

            // Data archives
            if let Some(data_mods) = catalog.categories.get("Data") {
                let mut active_data_names = Vec::new();
                for (name, item) in data_mods {
                    if item.is_active {
                        active_data_names.push(name.clone());
                        active_mods.push(name.clone());
                    }
                }
                if !active_data_names.is_empty() {
                    active_slots.insert("Data".to_string(), active_data_names.join(", "));
                }
            }
        } else if profile.id == "black_myth_wukong" {
            let mods_dir = resolve_dir_case_insensitive(&game_dir, "b1/Content/Paks/~mods");
            let count = if mods_dir.exists() {
                std::fs::read_dir(mods_dir).map(|e| e.flatten().count()).unwrap_or(0)
            } else {
                0
            };
            active_slots.insert("Paks".to_string(), format!("{} mods activos", count));
        } else {
            for (cat_id, cat_mods) in &catalog.categories {
                for (name, item) in cat_mods {
                    if item.is_active {
                        if let Ok(key) = serde_json::to_string(&(cat_id, name)) {
                            active_mods.push(key);
                        } else {
                            active_mods.push(name.clone());
                        }
                    }
                }
            }
        }

        // ReShade check
        let reshade_preset = Self::detect_reshade_preset(profile, &game_dir);
        if let Some(ref p_name) = reshade_preset {
            active_slots.insert("ReShade".to_string(), p_name.clone());
        }

        GameStateResponse {
            is_game_running,
            active_slots,
            active_weapons_count: weapons_count,
            active_mods,
            reshade_active_preset: reshade_preset,
        }
    }

    fn is_process_running(process_names: &[String]) -> bool {
        if process_names.is_empty() {
            return false;
        }
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            sysinfo::ProcessRefreshKind::new(),
        );

        for p_name in process_names {
            for process in sys.processes().values() {
                if process.name().to_string_lossy().eq_ignore_ascii_case(p_name) {
                    return true;
                }
            }
        }
        false
    }

    fn match_nier_slot(
        data_pl: &Path,
        primary_file: &str,
        secondary_file: &str,
        category: &str,
        catalog: &GameCatalog,
        hash_cache: &HashCache,
    ) -> String {
        let primary_path = resolve_dir_case_insensitive(data_pl, primary_file);
        let active_file = if primary_path.exists() {
            Some(primary_path)
        } else {
            let sec_path = resolve_dir_case_insensitive(data_pl, secondary_file);
            if sec_path.exists() {
                Some(sec_path)
            } else {
                None
            }
        };

        let active_path = match active_file {
            Some(p) => p,
            None => return "Vanilla (Original del Juego)".to_string(),
        };

        let current_hash = match hash_cache.get_hash(&active_path) {
            Some(h) => h,
            None => return "Mod Personalizado (Desconocido)".to_string(),
        };

        if let Some(cat_mods) = catalog.categories.get(category) {
            for (name, item) in cat_mods {
                let mod_dir = PathBuf::from(&item.path);
                if let Some(file_name) = active_path.file_name() {
                    let target_candidate = mod_dir.join(file_name);
                    if target_candidate.exists() {
                        if let Some(cand_hash) = hash_cache.get_hash(&target_candidate) {
                            if cand_hash == current_hash {
                                return name.clone();
                            }
                        }
                    }
                }
            }
        }

        "Mod Desconocido".to_string()
    }

    fn detect_reshade_preset(profile: &GameProfile, game_dir: &Path) -> Option<String> {
        let mut candidates = Vec::new();
        if let Some(cat) = profile.categories.iter().find(|c| c.id == "ReShade") {
            if !cat.target_dir.trim().is_empty() {
                candidates.push(resolve_dir_case_insensitive(
                    game_dir,
                    &format!("{}/ReShade.ini", cat.target_dir.trim_matches('/')),
                ));
            }
        }
        candidates.push(resolve_dir_case_insensitive(game_dir, "Binaries/Win32/ReShade.ini"));
        candidates.push(resolve_dir_case_insensitive(game_dir, "ReShade.ini"));

        for ini_path in &candidates {
            if ini_path.exists() {
                if let Ok(content) = std::fs::read_to_string(ini_path) {
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("CurrentPresetPath=") || trimmed.starts_with("PresetPath=") {
                            let path_val = trimmed
                                .trim_start_matches("CurrentPresetPath=")
                                .trim_start_matches("PresetPath=")
                                .trim()
                                .trim_matches('"');
                            let name = path_val
                                .rsplit(['/', '\\'])
                                .next()
                                .unwrap_or(path_val)
                                .trim();
                            if !name.is_empty() {
                                return Some(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        None
    }
}
