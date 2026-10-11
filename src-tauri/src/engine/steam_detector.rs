use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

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
        let token = regex::Regex::new(r#"(?m)//[^\n]*|"(?:\\.|[^"\\])*"|[{}]"#).unwrap();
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

    /// Busca si existe una imagen de cabecera o portada en el caché local de Steam para un AppID
    pub fn get_local_steam_image(steam_root: &Path, app_id: u64) -> Option<PathBuf> {
        let app_cache = steam_root
            .join("appcache")
            .join("librarycache")
            .join(app_id.to_string());
        let candidates = [
            app_cache.join("header.jpg"),
            app_cache.join("library_600x900.jpg"),
            app_cache.join("library_hero.jpg"),
            steam_root
                .join("appcache")
                .join("librarycache")
                .join(format!("{}_header.jpg", app_id)),
        ];
        for c in &candidates {
            if c.exists() {
                return Some(c.clone());
            }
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
}
