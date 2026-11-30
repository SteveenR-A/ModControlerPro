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
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub expires: Option<u64>,
    #[serde(default)]
    pub user_id: Option<u64>,
    pub nexus_mod_url: String,
}

pub fn nexus_game_slug(game_id: &str) -> Option<&'static str> {
    match game_id {
        "nier_automata" => Some("nierautomata"),
        "nier_replicant" => Some("nierreplicant"),
        "stellar_blade" => Some("stellarblade"),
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

pub fn nexus_mods_url_for_profile(
    profile: Option<&super::profiles::GameProfile>,
    search_query: Option<&str>,
) -> String {
    let query = search_query.map(str::trim).filter(|s| !s.is_empty());
    if let Some(prof) = profile {
        if let Some(domain) = prof
            .nexus_domain
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(q) = query {
                return format!(
                    "https://www.nexusmods.com/{domain}/mods?keyword={}",
                    percent_encode_query(q)
                );
            }
            return format!("https://www.nexusmods.com/{domain}");
        }
        return nexus_mods_url(Some(&prof.id), Some(&prof.name), search_query);
    }
    nexus_mods_url(None, None, search_query)
}

pub fn match_nxm_game_profile<'a>(
    domain: &str,
    profiles: &'a [super::profiles::GameProfile],
) -> Option<&'a super::profiles::GameProfile> {
    let domain_low = domain.trim().to_ascii_lowercase();
    if let Some(found) = profiles.iter().find(|p| {
        p.nexus_domain
            .as_deref()
            .is_some_and(|d| d.eq_ignore_ascii_case(&domain_low))
    }) {
        return Some(found);
    }
    match_nxm_game_id(&domain_low).and_then(|id| profiles.iter().find(|p| p.id == id))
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
        "stellarblade" => Some("stellar_blade"),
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
    let mut parts = without_scheme.splitn(2, '?');
    let without_query = parts.next().unwrap_or("");
    let query_part = parts.next().unwrap_or("");
    let segments: Vec<&str> = without_query
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 3 {
        return None;
    }
    let game_domain = segments[0].to_ascii_lowercase();
    if game_domain.is_empty()
        || game_domain.len() > 64
        || !game_domain
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return None;
    }
    if !segments[1].eq_ignore_ascii_case("mods") {
        return None;
    }
    let mod_id = segments[2].parse::<u64>().ok()?;
    let file_id = if segments.len() >= 5 && segments[3].eq_ignore_ascii_case("files") {
        segments[4].parse::<u64>().ok()
    } else {
        None
    };

    let mut key = None;
    let mut expires = None;
    let mut user_id = None;
    if !query_part.is_empty() {
        for (k, v) in url::form_urlencoded::parse(query_part.as_bytes()) {
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            match k.as_ref() {
                "key" => key = Some(val.to_string()),
                "expires" => expires = val.parse::<u64>().ok(),
                "user_id" => user_id = val.parse::<u64>().ok(),
                _ => {}
            }
        }
    }

    let nexus_mod_url = format!("https://www.nexusmods.com/{game_domain}/mods/{mod_id}?tab=files");
    Some(NxmLink {
        raw_url: trimmed.to_string(),
        matched_game_id: match_nxm_game_id(&game_domain).map(ToString::to_string),
        game_domain,
        mod_id,
        file_id,
        key,
        expires,
        user_id,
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
    fn rejects_invalid_nxm_game_domains() {
        for bad in [
            "nxm://nier@evil.com/mods/1",
            "nxm://nier#frag/mods/1",
            "nxm://nier..auto/mods/1",
            "nxm://nier auto/mods/1",
            &format!("nxm://{}/mods/1", "a".repeat(65)),
        ] {
            assert_eq!(parse_nxm_url(bad), None, "expected rejection for {bad}");
        }
        assert!(parse_nxm_url("nxm://witcher_3-next/mods/10").is_some());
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

    #[test]
    fn parses_stellar_blade_nxm_query_params_and_profile_domain() {
        let parsed = parse_nxm_url(
            "nxm://stellarblade/mods/1496/files/13020?key=xyz123&expires=1771099999&user_id=77",
        )
        .unwrap();
        assert_eq!(parsed.game_domain, "stellarblade");
        assert_eq!(parsed.matched_game_id.as_deref(), Some("stellar_blade"));
        assert_eq!(parsed.mod_id, 1496);
        assert_eq!(parsed.file_id, Some(13020));
        assert_eq!(parsed.key.as_deref(), Some("xyz123"));
        assert_eq!(parsed.expires, Some(1771099999));
        assert_eq!(parsed.user_id, Some(77));

        let custom_profile = crate::engine::profiles::GameProfile {
            id: "custom_expedition".to_string(),
            name: "Expedition 33".to_string(),
            nexus_domain: Some("clairobscurexpedition33".to_string()),
            engine: crate::engine::profiles::GameEngineKind::Unreal,
            icon: "Gamepad2".to_string(),
            banner_color: "#7aa2f7".to_string(),
            banner_image: None,
            steam_app_id: None,
            process_names: vec![],
            game_path: String::new(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: String::new(),
            categories: vec![],
            safe_reset_targets: vec![],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: false,
            recipe: None,
        };
        assert_eq!(
            nexus_mods_url_for_profile(Some(&custom_profile), Some("Maelle")),
            "https://www.nexusmods.com/clairobscurexpedition33/mods?keyword=Maelle"
        );
        let profiles = [custom_profile];
        assert_eq!(
            match_nxm_game_profile("clairobscurexpedition33", &profiles).map(|p| p.id.as_str()),
            Some("custom_expedition")
        );
    }
}
