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
            if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam") {
                if let Ok(path_str) = hkcu.get_value::<String, _>("SteamPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }

            // 2. HKLM\SOFTWARE\WOW6432Node\Valve\Steam -> InstallPath
            if let Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam") {
                if let Ok(path_str) = hklm.get_value::<String, _>("InstallPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }

            // 3. HKLM\SOFTWARE\Valve\Steam -> InstallPath
            if let Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Valve\Steam") {
                if let Ok(path_str) = hklm.get_value::<String, _>("InstallPath") {
                    let p = PathBuf::from(path_str.replace('/', "\\"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }

        // 4. Fallback a rutas estándar en Windows
        let fallbacks = [
            r"C:\Program Files (x86)\Steam",
            r"C:\Program Files\Steam",
            r"D:\Steam",
            r"D:\SteamLibrary",
            r"E:\Steam",
            r"E:\SteamLibrary",
        ];

        for fb in fallbacks {
            let p = PathBuf::from(fb);
            if p.exists() {
                return Some(p);
            }
        }

        None
    }

    /// Lee `libraryfolders.vdf` para encontrar todas las bibliotecas de Steam en todos los discos
    pub fn get_all_steam_libraries(steam_root: &Path) -> Vec<PathBuf> {
        let mut libraries = vec![steam_root.to_path_buf()];
        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");

        if let Ok(content) = fs::read_to_string(&vdf_path) {
            let parsed_libs = Self::parse_library_folders_vdf(&content);
            for lib in parsed_libs {
                let already_present = libraries.iter().any(|existing| {
                    existing.to_string_lossy().eq_ignore_ascii_case(&lib.to_string_lossy())
                });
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

        for line in content.lines() {
            let trimmed = line.trim();
            // Formato moderno: "path" "D:\\SteamLibrary" o antiguo: "1" "D:\\SteamLibrary"
            if trimmed.contains('"') && (trimmed.contains(":\\") || trimmed.contains(":/")) {
                let parts: Vec<&str> = trimmed
                    .split('"')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();

                if let Some(path_str) = parts.iter().find(|s| s.contains(":\\") || s.contains(":/")) {
                    let sanitized = path_str.replace("\\\\", "\\").replace('/', "\\");
                    let p = PathBuf::from(sanitized);
                    if !libraries.iter().any(|existing: &PathBuf| existing.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
                        libraries.push(p);
                    }
                }
            }
        }

        libraries
    }

    /// Parseador de archivos `appmanifest_<appid>.acf`
    pub fn parse_app_manifest(content: &str) -> Option<(u64, String, String)> {
        let mut app_id = 0u64;
        let mut name = String::new();
        let mut install_dir = String::new();

        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with('"') {
                continue;
            }

            let parts: Vec<&str> = trimmed
                .split('"')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();

            if parts.len() >= 2 {
                let key = parts[0].to_lowercase();
                let val = parts[1].to_string();

                match key.as_str() {
                    "appid" => {
                        app_id = val.parse::<u64>().unwrap_or(0);
                    }
                    "name" => {
                        name = val;
                    }
                    "installdir" => {
                        install_dir = val;
                    }
                    _ => {}
                }
            }
        }

        if app_id > 0 && !install_dir.is_empty() {
            Some((app_id, name, install_dir))
        } else {
            None
        }
    }

    /// Busca si existe una imagen de cabecera o portada en el caché local de Steam para un AppID
    pub fn get_local_steam_image(steam_root: &Path, app_id: u64) -> Option<PathBuf> {
        let app_cache = steam_root.join("appcache").join("librarycache").join(app_id.to_string());
        let candidates = [
            app_cache.join("header.jpg"),
            app_cache.join("library_600x900.jpg"),
            app_cache.join("library_hero.jpg"),
            steam_root.join("appcache").join("librarycache").join(format!("{}_header.jpg", app_id)),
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
        let mut found_games = Vec::new();
        let steam_root = match Self::get_steam_install_path() {
            Some(r) => r,
            None => return found_games,
        };

        let libraries = Self::get_all_steam_libraries(&steam_root);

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
                        if ext.to_string_lossy().eq_ignore_ascii_case("acf") {
                            if let Ok(content) = fs::read_to_string(path) {
                                if let Some((app_id, name, install_dir)) = Self::parse_app_manifest(&content) {
                                    let game_full_path = steamapps.join("common").join(&install_dir);
                                    let exists = game_full_path.exists();

                                    // Deduplicar para evitar que la misma biblioteca en minúsculas/mayúsculas duplique el juego
                                    let already_exists = found_games.iter().any(|g: &SteamGameDetected| {
                                        g.app_id == app_id || g.path.eq_ignore_ascii_case(&game_full_path.to_string_lossy())
                                    });

                                    if !already_exists {
                                        // Mapear con perfiles nativos conocidos
                                        let matched_profile_id = match app_id {
                                            524220 => Some("nier_automata".to_string()),
                                            1113560 => Some("nier_replicant".to_string()),
                                            2358720 => Some("black_myth_wukong".to_string()),
                                            1245620 => Some("elden_ring".to_string()),
                                            1030300 | 1936180 => Some("silksong".to_string()),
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
