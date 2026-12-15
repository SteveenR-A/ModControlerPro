use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use super::profiles::GameProfile;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SteamGameImages {
    pub icon: Option<PathBuf>,
    pub capsule: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtonPrefixInfo {
    pub app_id: u64,
    pub compatdata_path: PathBuf,
    pub pfx_path: PathBuf,
    pub drive_c_path: PathBuf,
    pub writable: bool,
    pub user_docs_dir: Option<PathBuf>,
    pub user_appdata_dir: Option<PathBuf>,
    pub proton_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamGameDetected {
    pub app_id: u64,
    pub name: String,
    pub install_dir: String,
    pub path: String,
    pub is_installed: bool,
    pub matched_profile_id: Option<String>,
    pub image_url: Option<String>,
}

pub struct SteamDetector;

impl SteamDetector {
    /// Obtiene la ruta raíz de instalación de Steam desde el registro de Windows o rutas conocidas
    pub fn get_steam_install_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
            use winreg::RegKey;

            // 1. HKCU\Software\Valve\Steam -> SteamPath
            if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam")
            {
                if let Ok(path_str) = hkcu.get_value::<String, _>("SteamPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }

            // 2. HKLM\SOFTWARE\WOW6432Node\Valve\Steam -> InstallPath
            if let Ok(hklm) =
                RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam")
            {
                if let Ok(path_str) = hklm.get_value::<String, _>("InstallPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }

            // 3. HKLM\SOFTWARE\Valve\Steam -> InstallPath
            if let Ok(hklm) =
                RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Valve\Steam")
            {
                if let Ok(path_str) = hklm.get_value::<String, _>("InstallPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }

        Self::known_steam_paths()
            .into_iter()
            .find(|p| p.join("steamapps").is_dir())
    }

    pub fn known_steam_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        #[cfg(windows)]
        {
            for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
                if let Some(base) = std::env::var_os(var) {
                    paths.push(PathBuf::from(base).join("Steam"));
                }
            }
            paths.extend(
                [
                    r"C:\Program Files (x86)\Steam",
                    r"C:\Program Files\Steam",
                    r"D:\Steam",
                    r"D:\SteamLibrary",
                    r"E:\Steam",
                    r"E:\SteamLibrary",
                ]
                .map(PathBuf::from),
            );
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                let home = PathBuf::from(home);
                paths.extend([
                    home.join(".local/share/Steam"),
                    home.join(".steam/steam"),
                    home.join(".steam/root"),
                    home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
                    home.join("snap/steam/common/.local/share/Steam"),
                ]);
            }
            if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
                paths.insert(0, PathBuf::from(data).join("Steam"));
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("HOME") {
            paths.push(PathBuf::from(home).join("Library/Application Support/Steam"));
        }
        paths
    }

    fn same_path(a: &Path, b: &Path) -> bool {
        if let (Ok(a), Ok(b)) = (fs::canonicalize(a), fs::canonicalize(b)) {
            return a == b;
        }
        #[cfg(windows)]
        {
            a.to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy())
        }
        #[cfg(not(windows))]
        {
            a == b
        }
    }

    /// Lee `libraryfolders.vdf` para encontrar todas las bibliotecas de Steam en todos los discos
    pub fn get_all_steam_libraries(steam_root: &Path) -> Vec<PathBuf> {
        let mut libraries = vec![steam_root.to_path_buf()];
        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");

        if let Ok(content) = fs::read_to_string(&vdf_path) {
            let parsed_libs = Self::parse_library_folders_vdf(&content);
            for lib in parsed_libs {
                let already_present = libraries
                    .iter()
                    .any(|existing| Self::same_path(existing, &lib));
                if !already_present && lib.exists() {
                    libraries.push(lib);
                }
            }
        }

        libraries
    }

    /// Parseador resiliente de `libraryfolders.vdf` (sin dependencias externas frágiles)
    pub fn parse_library_folders_vdf(content: &str) -> Vec<PathBuf> {
        let mut libraries = Vec::new();
        for (depth, key, value) in Self::vdf_pairs(content) {
            if (depth == 2 && key.eq_ignore_ascii_case("path"))
                || (depth == 1 && key.parse::<u32>().is_ok())
            {
                let path = PathBuf::from(value);
                if !libraries.contains(&path) {
                    libraries.push(path);
                }
            }
        }
        libraries
    }

    // Tokenize KeyValues, preserving spaces, escaped quotes and Unix separators.
    // Only pairs at the relevant depth count, so nested depot names cannot override a game.
    fn vdf_pairs(content: &str) -> Vec<(usize, String, String)> {
        static VDF_TOKEN_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let token = VDF_TOKEN_RE.get_or_init(|| {
            regex::Regex::new(r#"(?m)//[^\n]*|"(?:\\.|[^"\\])*"|[{}]"#).unwrap()
        });
        let mut pairs = Vec::new();
        let mut depth = 0usize;
        let mut key = None;
        for found in token.find_iter(content.trim_start_matches('\u{feff}')) {
            match found.as_str() {
                "{" => {
                    depth += 1;
                    key = None;
                }
                "}" => {
                    depth = depth.saturating_sub(1);
                    key = None;
                }
                text if text.starts_with('"') => {
                    let mut decoded = String::new();
                    let mut chars = text[1..text.len() - 1].chars().peekable();
                    while let Some(c) = chars.next() {
                        if c == '\\' && matches!(chars.peek(), Some('\\' | '"')) {
                            decoded.push(chars.next().unwrap());
                        } else {
                            decoded.push(c);
                        }
                    }
                    if let Some(k) = key.take() {
                        pairs.push((depth, k, decoded));
                    } else {
                        key = Some(decoded);
                    }
                }
                _ => {}
            }
        }
        pairs
    }

    pub fn parse_app_manifest(content: &str) -> Option<(u64, String, String)> {
        let mut app_id = 0;
        let mut name = String::new();
        let mut install_dir = String::new();
        for (depth, key, value) in Self::vdf_pairs(content) {
            if depth != 1 {
                continue;
            }
            match key.to_ascii_lowercase().as_str() {
                "appid" => app_id = value.parse().unwrap_or(0),
                "name" => name = value,
                "installdir" => install_dir = value,
                _ => {}
            }
        }
        // An install directory must be a single folder inside steamapps/common.
        let dir = super::storage::relative_path(&install_dir).ok()?;
        if app_id == 0 || dir.components().count() != 1 {
            return None;
        }
        Some((app_id, name, install_dir))
    }

    /// Busca icono cuadrado y portada/cabecera en el caché local de Steam (incluidos subdirectorios hashed)
    pub fn get_local_steam_images(steam_root: &Path, app_id: u64) -> SteamGameImages {
        let library_cache = steam_root.join("appcache").join("librarycache");
        let app_cache = library_cache.join(app_id.to_string());

        let mut search_dirs = vec![app_cache.clone()];
        if let Ok(entries) = fs::read_dir(&app_cache) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    search_dirs.push(path);
                }
            }
        }
        search_dirs.push(library_cache.clone());

        let icon_names = [
            "icon.png".to_string(),
            "icon.jpg".to_string(),
            "icon.jpeg".to_string(),
            "icon.webp".to_string(),
            format!("{}_icon.png", app_id),
            format!("{}_icon.jpg", app_id),
        ];
        let capsule_names = [
            "library_600x900_2x.jpg".to_string(),
            "library_600x900.jpg".to_string(),
            "library_600x900.png".to_string(),
            "library_capsule.jpg".to_string(),
            "library_capsule.png".to_string(),
            format!("{}_library_600x900.jpg", app_id),
            format!("{}_library_capsule.jpg", app_id),
        ];
        let cover_names = [
            "header.jpg".to_string(),
            "header.png".to_string(),
            format!("{}_header.jpg", app_id),
            "library_hero.jpg".to_string(),
            "library_600x900.jpg".to_string(),
            "library_capsule.jpg".to_string(),
        ];

        let pick_first = |names: &[String]| -> Option<PathBuf> {
            for dir in &search_dirs {
                for name in names {
                    let candidate = dir.join(name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
            None
        };

        SteamGameImages {
            icon: pick_first(&icon_names),
            capsule: pick_first(&capsule_names),
            cover: pick_first(&cover_names),
        }
    }

    /// Busca imágenes locales de Steam probando la ruta detectada y raíces estándar en Linux/Windows
    pub fn find_local_steam_images_anywhere(app_id: u64) -> SteamGameImages {
        let mut roots = Vec::new();
        if let Some(root) = Self::get_steam_install_path() {
            roots.push(root);
        }
        #[cfg(target_os = "linux")]
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for candidate in [
                home.join(".local/share/Steam"),
                home.join(".steam/steam"),
                home.join(".steam/root"),
                home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
                home.join(".var/app/com.valvesoftware.Steam/.steam/steam"),
            ] {
                if candidate.is_dir() && !roots.iter().any(|r| Self::same_path(r, &candidate)) {
                    roots.push(candidate);
                }
            }
        }

        let mut merged = SteamGameImages::default();
        for root in roots {
            let found = Self::get_local_steam_images(&root, app_id);
            if merged.icon.is_none() {
                merged.icon = found.icon;
            }
            if merged.capsule.is_none() {
                merged.capsule = found.capsule;
            }
            if merged.cover.is_none() {
                merged.cover = found.cover;
            }
            if merged.icon.is_some() && merged.capsule.is_some() && merged.cover.is_some() {
                break;
            }
        }
        merged
    }

    /// Busca si existe una imagen de cabecera o portada en el caché local de Steam para un AppID
    pub fn get_local_steam_image(steam_root: &Path, app_id: u64) -> Option<PathBuf> {
        let images = Self::get_local_steam_images(steam_root, app_id);
        images.cover.or(images.icon)
    }

    /// Detecta el prefix Proton (`compatdata/<app_id>/pfx/drive_c`) asociado a un perfil Steam/Proton
    pub fn find_proton_prefix(profile: &GameProfile) -> Option<ProtonPrefixInfo> {
        let app_id: u64 = profile.steam_app_id?.into();
        let app_id_str = app_id.to_string();

        let mut steamapps_candidates: Vec<PathBuf> = Vec::new();
        let active_dir = profile.get_active_game_dir();
        let raw_game_dir = PathBuf::from(&profile.game_path);
        for seed in [&active_dir, &raw_game_dir] {
            for ancestor in seed.ancestors() {
                if ancestor
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case("steamapps"))
                    .unwrap_or(false)
                {
                    if !steamapps_candidates
                        .iter()
                        .any(|p| Self::same_path(p, ancestor))
                    {
                        steamapps_candidates.push(ancestor.to_path_buf());
                    }
                }
                let direct_steamapps = ancestor.join("steamapps");
                if direct_steamapps.is_dir()
                    && !steamapps_candidates
                        .iter()
                        .any(|p| Self::same_path(p, &direct_steamapps))
                {
                    steamapps_candidates.push(direct_steamapps);
                }
            }
        }

        if let Some(steam_root) = Self::get_steam_install_path() {
            for lib in Self::get_all_steam_libraries(&steam_root) {
                let steamapps = lib.join("steamapps");
                if steamapps.is_dir()
                    && !steamapps_candidates
                        .iter()
                        .any(|p| Self::same_path(p, &steamapps))
                {
                    steamapps_candidates.push(steamapps);
                }
            }
        }

        for steamapps in steamapps_candidates {
            let compatdata = steamapps.join("compatdata").join(&app_id_str);
            let pfx = compatdata.join("pfx");
            let drive_c = pfx.join("drive_c");
            if !drive_c.is_dir() {
                continue;
            }
            let writable = tempfile::Builder::new()
                .prefix(".mcp_probe_")
                .tempfile_in(&drive_c)
                .is_ok();
            let steamuser = drive_c.join("users").join("steamuser");
            let user_docs_dir = ["Documents", "My Documents"]
                .iter()
                .map(|sub| steamuser.join(sub))
                .find(|p| p.is_dir());
            let user_appdata_dir = Some(steamuser.join("AppData")).filter(|p| p.is_dir());
            let proton_version = fs::read_to_string(compatdata.join("version"))
                .ok()
                .map(|raw| raw.trim().to_string())
                .filter(|s| !s.is_empty());

            return Some(ProtonPrefixInfo {
                app_id,
                compatdata_path: compatdata,
                pfx_path: pfx,
                drive_c_path: drive_c,
                writable,
                user_docs_dir,
                user_appdata_dir,
                proton_version,
            });
        }

        None
    }

    /// Escanea todas las bibliotecas de Steam en el equipo y detecta los juegos instalados sin duplicados
    pub fn scan_steam_games() -> Vec<SteamGameDetected> {
        let mut roots = Self::known_steam_paths();
        if let Some(root) = Self::get_steam_install_path() {
            roots.insert(0, root);
        }
        Self::scan_roots(&roots)
    }

    pub fn scan_roots(roots: &[PathBuf]) -> Vec<SteamGameDetected> {
        let mut found_games = Vec::new();
        let mut libraries: Vec<PathBuf> = Vec::new();
        for root in roots {
            for lib in Self::get_all_steam_libraries(root) {
                if !libraries.iter().any(|p| Self::same_path(p, &lib)) {
                    libraries.push(lib);
                }
            }
        }
        let steam_root = roots.first().cloned().unwrap_or_default();
        for lib in libraries {
            let steamapps = lib.join("steamapps");
            if !steamapps.exists() {
                continue;
            }

            for entry in WalkDir::new(&steamapps)
                .max_depth(1)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension() {
                        if ext.to_string_lossy().eq_ignore_ascii_case("acf")
                            && path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .starts_with("appmanifest_")
                        {
                            if let Ok(content) = fs::read_to_string(path) {
                                if let Some((app_id, name, install_dir)) =
                                    Self::parse_app_manifest(&content)
                                {
                                    if Self::is_non_game_steam_tool(app_id, &name, &install_dir) {
                                        continue;
                                    }
                                    let game_full_path =
                                        steamapps.join("common").join(&install_dir);
                                    let exists = game_full_path.is_dir();
                                    if !exists {
                                        continue;
                                    }

                                    // Deduplicar para evitar que la misma biblioteca en minúsculas/mayúsculas duplique el juego
                                    let already_exists =
                                        found_games.iter().any(|g: &SteamGameDetected| {
                                            g.app_id == app_id
                                                || Self::same_path(
                                                    Path::new(&g.path),
                                                    &game_full_path,
                                                )
                                        });

                                    if !already_exists {
                                        // Mapear con perfiles nativos conocidos
                                        let matched_profile_id = match app_id {
                                            524220 => Some("nier_automata".to_string()),
                                            1113560 => Some("nier_replicant".to_string()),
                                            2358720 => Some("black_myth_wukong".to_string()),
                                            1245620 => Some("elden_ring".to_string()),
                                            1030300 => Some("silksong".to_string()),
                                            367520 => Some("hollow_knight".to_string()),
                                            292030 => Some("witcher_3".to_string()),
                                            19680 => Some("alice_madness_returns".to_string()),
                                            _ => None,
                                        };

                                        // Portada local de Steam o URL oficial de Steam CDN
                                        let image_url = Self::get_local_steam_image(&steam_root, app_id)
                                            .map(|p| p.to_string_lossy().to_string())
                                            .or_else(|| {
                                                Some(format!(
                                                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                                                    app_id
                                                ))
                                            });

                                        found_games.push(SteamGameDetected {
                                            app_id,
                                            name,
                                            install_dir,
                                            path: game_full_path.to_string_lossy().to_string(),
                                            is_installed: exists,
                                            matched_profile_id,
                                            image_url,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Ordenar: primero los que tienen perfil nativo emparejado, luego por nombre
        found_games.sort_by(|a, b| {
            let a_match = a.matched_profile_id.is_some();
            let b_match = b.matched_profile_id.is_some();
            b_match.cmp(&a_match).then_with(|| a.name.cmp(&b.name))
        });

        found_games
    }

    /// Filtra runtimes de Proton, Steam Linux Runtime, redistributables y SteamVR.
    pub fn is_non_game_steam_tool(app_id: u64, name: &str, install_dir: &str) -> bool {
        if matches!(
            app_id,
            228980 | 1070560 | 1391110 | 1628350 | 1826330 | 1161040 | 1493710 | 2180100 | 250820
        ) {
            return true;
        }
        let n = name.trim().to_ascii_lowercase();
        let d = install_dir.trim().to_ascii_lowercase();
        let matches_pattern = |s: &str| {
            s == "proton"
                || s.starts_with("proton ")
                || s.starts_with("proton-")
                || s.starts_with("ge-proton")
                || s.starts_with("steam linux runtime")
                || s.starts_with("steamlinuxruntime")
                || s.contains("steamworks common redistributables")
                || s.contains("steamworks shared")
                || s.contains("easyanticheat runtime")
                || s.contains("battleye runtime")
        };
        matches_pattern(&n) || matches_pattern(&d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_images_detect_top_level_and_hashed_subdirs() {
        let root = tempfile::tempdir().unwrap();
        let app_dir = root.path().join("appcache/librarycache/524220");
        let hashed = app_dir.join("deadbeef1234");
        fs::create_dir_all(&hashed).unwrap();
        fs::write(hashed.join("icon.jpg"), b"ico").unwrap();
        fs::write(app_dir.join("header.jpg"), b"hdr").unwrap();

        let found = SteamDetector::get_local_steam_images(root.path(), 524220);
        assert_eq!(found.icon, Some(hashed.join("icon.jpg")));
        assert_eq!(found.cover, Some(app_dir.join("header.jpg")));
    }

    #[test]
    fn proton_prefix_detects_compatdata_from_game_path() {
        let root = tempfile::tempdir().unwrap();
        let game_dir = root.path().join("steamapps/common/NieRAutomata");
        let compatdata = root.path().join("steamapps/compatdata/524220");
        let drive_c = compatdata.join("pfx/drive_c");
        let docs = drive_c.join("users/steamuser/Documents");
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(&docs).unwrap();
        fs::write(compatdata.join("version"), "9.0-4\n").unwrap();

        let mut profile = crate::engine::profiles::get_default_profiles(root.path())
            .into_iter()
            .find(|p| p.id == "nier_automata")
            .unwrap();
        profile.game_path = game_dir.to_string_lossy().into_owned();

        let prefix = SteamDetector::find_proton_prefix(&profile).unwrap();
        assert_eq!(prefix.app_id, 524220);
        assert_eq!(prefix.drive_c_path, drive_c);
        assert!(prefix.writable);
        assert_eq!(prefix.user_docs_dir, Some(docs));
        assert_eq!(prefix.proton_version.as_deref(), Some("9.0-4"));
    }

    #[test]
    fn filters_proton_and_steam_runtime_tools_from_games() {
        assert!(SteamDetector::is_non_game_steam_tool(
            1493710,
            "Proton Experimental",
            "Proton - Experimental"
        ));
        assert!(SteamDetector::is_non_game_steam_tool(
            2805730,
            "Proton 9.0",
            "Proton 9.0"
        ));
        assert!(SteamDetector::is_non_game_steam_tool(
            1628350,
            "Steam Linux Runtime 3.0 (sniper)",
            "SteamLinuxRuntime_sniper"
        ));
        assert!(SteamDetector::is_non_game_steam_tool(
            1826330,
            "Proton EasyAntiCheat Runtime",
            "Proton EasyAntiCheat Runtime"
        ));
        assert!(SteamDetector::is_non_game_steam_tool(
            228980,
            "Steamworks Common Redistributables",
            "Steamworks Shared"
        ));
        assert!(!SteamDetector::is_non_game_steam_tool(
            1030300,
            "Hollow Knight: Silksong",
            "Hollow Knight Silksong"
        ));
        assert!(!SteamDetector::is_non_game_steam_tool(
            335300,
            "DARK SOULS™ II: Scholar of the First Sin",
            "Dark Souls II Scholar of the First Sin"
        ));
    }
}
