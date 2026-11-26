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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NxmLink {
    pub raw_url: String,
    pub game_domain: String,
    pub matched_game_id: Option<String>,
    pub mod_id: u64,
    pub file_id: Option<u64>,
    pub nexus_mod_url: String,
}

pub fn nexus_game_slug(game_id: &str) -> Option<&'static str> {
    match game_id {
        "nier_automata" => Some("nierautomata"),
        "nier_replicant" => Some("nierreplicant"),
        "alice_madness_returns" => Some("alicemadnessreturns"),
        "silksong" => Some("hollowknightsilksong"),
        "hollow_knight" => Some("hollowknight"),
        "elden_ring" => Some("eldenring"),
        "black_myth_wukong" => Some("blackmythwukong"),
        "cyberpunk_2077" => Some("cyberpunk2077"),
        "witcher_3" => Some("witcher3"),
        _ => None,
    }
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub fn nexus_mods_url(
    game_id: Option<&str>,
    game_name: Option<&str>,
    search_query: Option<&str>,
) -> String {
    let query = search_query.map(str::trim).filter(|s| !s.is_empty());
    let name = game_name.map(str::trim).filter(|s| !s.is_empty());

    if let Some(slug) = game_id.and_then(nexus_game_slug) {
        if let Some(q) = query {
            return format!(
                "https://www.nexusmods.com/{slug}/mods?keyword={}",
                percent_encode_query(q)
            );
        }
        return format!("https://www.nexusmods.com/{slug}");
    }

    let combined = match (name, query) {
        (Some(n), Some(q)) => Some(format!("{n} {q}")),
        (Some(n), None) => Some(n.to_string()),
        (None, Some(q)) => Some(q.to_string()),
        (None, None) => None,
    };

    if let Some(term) = combined {
        format!(
            "https://www.nexusmods.com/search/?gsearch={}",
            percent_encode_query(&term)
        )
    } else {
        "https://www.nexusmods.com".to_string()
    }
}

pub fn match_nxm_game_id(domain: &str) -> Option<&'static str> {
    match domain.to_ascii_lowercase().as_str() {
        "nierautomata" => Some("nier_automata"),
        "nierreplicant" => Some("nier_replicant"),
        "blackmythwukong" => Some("black_myth_wukong"),
        "eldenring" => Some("elden_ring"),
        "hollowknight" => Some("hollow_knight"),
        "hollowknightsilksong" | "silksong" => Some("silksong"),
        "witcher3" => Some("witcher_3"),
        "alicemadnessreturns" => Some("alice_madness_returns"),
        _ => None,
    }
}

/// Parsea enlaces `nxm://<game_domain>/mods/<mod_id>/files/<file_id>?...`.
pub fn parse_nxm_url(raw_url: &str) -> Option<NxmLink> {
    let trimmed = raw_url.trim();
    let without_scheme = trimmed
        .strip_prefix("nxm://")
        .or_else(|| trimmed.strip_prefix("NXM://"))?;
    let without_query = without_scheme.split('?').next().unwrap_or("");
    let segments: Vec<&str> = without_query
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 3 {
        return None;
    }
    let game_domain = segments[0].to_ascii_lowercase();
    if !segments[1].eq_ignore_ascii_case("mods") {
        return None;
    }
    let mod_id = segments[2].parse::<u64>().ok()?;
    let file_id = if segments.len() >= 5 && segments[3].eq_ignore_ascii_case("files") {
        segments[4].parse::<u64>().ok()
    } else {
        None
    };
    let nexus_mod_url = format!("https://www.nexusmods.com/{game_domain}/mods/{mod_id}?tab=files");
    Some(NxmLink {
        raw_url: trimmed.to_string(),
        matched_game_id: match_nxm_game_id(&game_domain).map(ToString::to_string),
        game_domain,
        mod_id,
        file_id,
        nexus_mod_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_nxm_link() {
        let parsed = parse_nxm_url(
            "nxm://nierautomata/mods/157/files/999?key=abc&expires=123456&user_id=42",
        )
        .unwrap();
        assert_eq!(parsed.game_domain, "nierautomata");
        assert_eq!(parsed.matched_game_id.as_deref(), Some("nier_automata"));
        assert_eq!(parsed.mod_id, 157);
        assert_eq!(parsed.file_id, Some(999));
        assert_eq!(
            parsed.nexus_mod_url,
            "https://www.nexusmods.com/nierautomata/mods/157?tab=files"
        );
    }

    #[test]
    fn rejects_invalid_nxm_link() {
        assert_eq!(parse_nxm_url("https://example.com/mods/1"), None);
        assert_eq!(parse_nxm_url("nxm://nierautomata/collections/1"), None);
    }

    #[test]
    fn builds_nexus_mods_urls_for_known_and_custom_games() {
        assert_eq!(
            nexus_mods_url(Some("nier_automata"), Some("NieR: Automata"), None),
            "https://www.nexusmods.com/nierautomata"
        );
        assert_eq!(
            nexus_mods_url(
                Some("nier_automata"),
                Some("NieR: Automata"),
                Some("  2B Dress ")
            ),
            "https://www.nexusmods.com/nierautomata/mods?keyword=2B%20Dress"
        );
        assert_eq!(
            nexus_mods_url(Some("custom_game"), Some("Elden Ring"), None),
            "https://www.nexusmods.com/search/?gsearch=Elden%20Ring"
        );
        assert_eq!(
            nexus_mods_url(Some("custom_game"), Some("My Game"), Some("HD Pack")),
            "https://www.nexusmods.com/search/?gsearch=My%20Game%20HD%20Pack"
        );
        assert_eq!(
            nexus_mods_url(None, None, None),
            "https://www.nexusmods.com"
        );
    }
}
