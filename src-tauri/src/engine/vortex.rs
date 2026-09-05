use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use super::catalog::GameCatalog;
use super::detector::ModDetector;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VortexDownloadItem {
    pub filename: String,
    pub path: String,
    pub clean_name: String,
    pub size_mb: f64,
    pub is_imported: bool,
    pub is_system_mod: bool,
    pub suggested_category: String,
}

pub struct VortexBridge;

impl VortexBridge {
    pub fn scan_downloads(
        vortex_dir: &Path,
        catalog: &GameCatalog,
    ) -> Vec<VortexDownloadItem> {
        let mut results = Vec::new();
        if !vortex_dir.exists() || !vortex_dir.is_dir() {
            return results;
        }

        let mut imported_archives = std::collections::HashSet::new();
        let mut imported_names = std::collections::HashSet::new();

        for mods in catalog.categories.values() {
            for (name, item) in mods {
                if let Some(src) = &item.source_archive {
                    imported_archives.insert(src.to_lowercase());
                }
                imported_names.insert(name.to_lowercase());
            }
        }

        if let Ok(entries) = fs::read_dir(vortex_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                    if ext == "zip" || ext == "rar" || ext == "7z" {
                        let filename = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                        let clean_name = ModDetector::clean_mod_name(stem);

                        let size_mb = match fs::metadata(&p) {
                            Ok(m) => (m.len() as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
                            Err(_) => 0.0,
                        };

                        let full_path_low = p.to_string_lossy().to_lowercase();
                        let is_imported = imported_archives.contains(&full_path_low)
                            || imported_names.contains(&clean_name.to_lowercase());

                        let fn_low = filename.to_lowercase();
                        let is_system = fn_low.contains("limit break")
                            || fn_low.contains("wax")
                            || fn_low.contains("lodmod");

                        let mut suggested_cat = "Desconocido".to_string();
                        if fn_low.contains("pl00") || fn_low.contains("2b") {
                            suggested_cat = "2B".to_string();
                        } else if fn_low.contains("pl01") || fn_low.contains("a2") {
                            suggested_cat = "A2".to_string();
                        } else if fn_low.contains("pl02") || fn_low.contains("9s") {
                            suggested_cat = "9S".to_string();
                        } else if fn_low.contains("wp") || fn_low.contains("sword") || fn_low.contains("weapon") {
                            suggested_cat = "Weapon".to_string();
                        } else if fn_low.contains("reshade") || fn_low.contains("preset") {
                            suggested_cat = "ReShade".to_string();
                        } else if fn_low.contains("texture") || fn_low.contains("blur") || fn_low.contains("fog") {
                            suggested_cat = "Texture".to_string();
                        } else if is_system {
                            suggested_cat = "Sistema (Vortex)".to_string();
                        }

                        results.push(VortexDownloadItem {
                            filename,
                            path: p.to_string_lossy().to_string(),
                            clean_name,
                            size_mb,
                            is_imported,
                            is_system_mod: is_system,
                            suggested_category: suggested_cat,
                        });
                    }
                }
            }
        }

        results.sort_by(|a, b| {
            a.is_imported
                .cmp(&b.is_imported)
                .then(a.is_system_mod.cmp(&b.is_system_mod))
                .then(a.clean_name.cmp(&b.clean_name))
        });

        results
    }
}
