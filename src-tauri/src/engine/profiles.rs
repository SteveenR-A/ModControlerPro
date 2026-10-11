use crate::engine::steam_detector::SteamDetector;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

pub fn load_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    let profiles_file = base_data_dir.join("profiles.json");
    let mut profiles = if profiles_file.exists() {
        if let Ok(data) = std::fs::read_to_string(&profiles_file) {
            serde_json::from_str::<Vec<GameProfile>>(&data)
                .unwrap_or_else(|_| get_default_profiles(base_data_dir))
        } else {
            get_default_profiles(base_data_dir)
        }
    } else {
        get_default_profiles(base_data_dir)
    };

    let mut modified = false;
    let detected = SteamDetector::scan_steam_games();

    // Asegurar que perfiles oficiales nuevos (como NieR Replicant) se incorporen si el usuario ya tenía profiles.json
    let default_profiles = get_default_profiles(base_data_dir);
    for def_p in default_profiles {
        if !profiles.iter().any(|p| p.id == def_p.id) {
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
            let lib_dir = PathBuf::from(&p.library_path);
            let lib_cover = lib_dir.join("cover.jpg");
            if !lib_cover.exists() {
                if let Some(steam_root) = SteamDetector::get_steam_install_path() {
                    if let Some(local_img) =
                        SteamDetector::get_local_steam_image(&steam_root, app_id as u64)
                    {
                        let _ = std::fs::create_dir_all(&lib_dir);
                        let _ = std::fs::copy(&local_img, &lib_cover);
                    }
                }
            }

            if lib_cover.exists() {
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
                        .map(|s| s.contains("fastly"))
                        .unwrap_or(false)
                {
                    p.banner_image = Some(cdn_url);
                    modified = true;
                }
            }
        } else if p.banner_image.is_none() {
            let lib_cover = PathBuf::from(&p.library_path).join("cover.jpg");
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
    super::storage::atomic_write(&profiles_file, json.as_bytes())?;
    Ok(())
}

pub fn get_default_profiles(base_data_dir: &Path) -> Vec<GameProfile> {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let default_vortex_nier = if !appdata.is_empty() {
        Some(format!("{}\\Vortex\\downloads\\nierautomata", appdata))
    } else {
        None
    };
    let default_vortex_replicant = if !appdata.is_empty() {
        Some(format!("{}\\Vortex\\downloads\\nierreplicant", appdata))
    } else {
        None
    };

    vec![
        GameProfile {
            id: "nier_automata".to_string(),
            name: "NieR: Automata".to_string(),
            icon: "Sword".to_string(),
            banner_color: "#d4b26f".to_string(),
            banner_image: Some("https://cdn.cloudflare.steamstatic.com/steam/apps/524220/header.jpg".to_string()),
            steam_app_id: Some(524220),
            process_names: vec!["NieRAutomata.exe".to_string()],
            game_path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\NieRAutomata".to_string(),
            direct_executable: None,
            vortex_downloads: default_vortex_nier,
            library_path: base_data_dir.join("library").join("nier_automata").to_string_lossy().to_string(),
            categories: vec![
                GameCategory {
                    id: "2B".to_string(),
                    label: "2B Outfits".to_string(),
                    target_dir: "data/pl".to_string(),
                    file_patterns: vec!["pl000d.*".to_string(), "pl0000.*".to_string(), "pl001d.*".to_string(), "pl0010.*".to_string()],
                    primary_file: "pl000d.dtt".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "A2".to_string(),
                    label: "A2 Outfits".to_string(),
                    target_dir: "data/pl".to_string(),
                    file_patterns: vec!["pl010d.*".to_string(), "pl0100.*".to_string(), "pl011d.*".to_string(), "pl0110.*".to_string()],
                    primary_file: "pl010d.dtt".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "9S".to_string(),
                    label: "9S Outfits".to_string(),
                    target_dir: "data/pl".to_string(),
                    file_patterns: vec!["pl020d.*".to_string(), "pl0200.*".to_string(), "pl021d.*".to_string(), "pl0210.*".to_string()],
                    primary_file: "pl020d.dtt".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "Weapon".to_string(),
                    label: "Armas".to_string(),
                    target_dir: "data/wp".to_string(),
                    file_patterns: vec!["wp*.*".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "ReShade".to_string(),
                    label: "ReShade Presets".to_string(),
                    target_dir: "".to_string(),
                    file_patterns: vec!["*.ini".to_string(), "*.fx".to_string()],
                    primary_file: "ReShade.ini".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "Texture".to_string(),
                    label: "HD Texturas (Special K)".to_string(),
                    target_dir: "SK_Res/inject/textures/NieRAutomata.exe".to_string(),
                    file_patterns: vec!["*.dds".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Plugins".to_string(),
                    label: "Plugins (WAX / LodMod / Limit Break)".to_string(),
                    target_dir: "".to_string(),
                    file_patterns: vec![
                        "LodMod.*".to_string(),
                        "wax.*".to_string(),
                        "wax/*.*".to_string(),
                        "NieRAutomata.exe".to_string(),
                        "xinput1_4.dll".to_string(),
                        "dinput8.dll".to_string(),
                        "dxgi.dll".to_string(),
                        "*.asi".to_string(),
                    ],
                    primary_file: "LodMod.ini".to_string(),
                    slot_based: false,
                },
            ],
            safe_reset_targets: vec![
                "data/pl/pl0*.*".to_string(),
                "data/wp/wp*.*".to_string(),
                "LodMod.*".to_string(),
                "wax.*".to_string(),
                "wax/*.*".to_string(),
                "xinput1_4.dll".to_string(),
                "dinput8.dll".to_string(),
                "dxgi.dll".to_string(),
            ],
            supports_reshade: true,
            supports_vortex_bridge: true,
            is_installed: false,
        },
        GameProfile {
            id: "nier_replicant".to_string(),
            name: "NieR Replicant ver.1.22474487139...".to_string(),
            icon: "BookOpen".to_string(),
            banner_color: "#7e9a9a".to_string(),
            banner_image: Some("https://cdn.cloudflare.steamstatic.com/steam/apps/1113560/header.jpg".to_string()),
            steam_app_id: Some(1113560),
            process_names: vec![
                "NieR Replicant ver.1.22474487139.exe".to_string(),
                "NieRReplicant.exe".to_string(),
                "NieR Replicant.exe".to_string(),
            ],
            game_path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\NieR Replicant ver.1.22474487139".to_string(),
            direct_executable: None,
            vortex_downloads: default_vortex_replicant,
            library_path: base_data_dir.join("library").join("nier_replicant").to_string_lossy().to_string(),
            categories: vec![
                GameCategory {
                    id: "Chr".to_string(),
                    label: "Personajes & Trajes".to_string(),
                    target_dir: "data/chr".to_string(),
                    file_patterns: vec!["*.arc".to_string(), "*.dat".to_string(), "*.dtt".to_string(), "*.bxon".to_string(), "*.*".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Weapon".to_string(),
                    label: "Armas".to_string(),
                    target_dir: "data/wp".to_string(),
                    file_patterns: vec!["wp*.*".to_string(), "*.arc".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Pl".to_string(),
                    label: "Animaciones (PL)".to_string(),
                    target_dir: "data/pl".to_string(),
                    file_patterns: vec!["pl*.*".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Data".to_string(),
                    label: "Archivos Data (ARC)".to_string(),
                    target_dir: "data".to_string(),
                    file_patterns: vec!["*.arc".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "ReShade".to_string(),
                    label: "ReShade Presets".to_string(),
                    target_dir: "".to_string(),
                    file_patterns: vec!["*.ini".to_string(), "*.fx".to_string()],
                    primary_file: "ReShade.ini".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "Texture".to_string(),
                    label: "HD Texturas (Special K)".to_string(),
                    target_dir: "SK_Res/inject/textures/NieR Replicant ver.1.22474487139.exe".to_string(),
                    file_patterns: vec!["*.dds".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Plugins".to_string(),
                    label: "Plugins & Fixes (Special K)".to_string(),
                    target_dir: "".to_string(),
                    file_patterns: vec!["dxgi.dll".to_string(), "dinput8.dll".to_string(), "*.asi".to_string(), "*.dll".to_string(), "*.ini".to_string()],
                    primary_file: "dxgi.ini".to_string(),
                    slot_based: false,
                },
            ],
            safe_reset_targets: vec![
                "data/chr/*.*".to_string(),
                "data/pl/*.*".to_string(),
                "data/wp/*.*".to_string(),
                "SK_Res/inject/textures/NieR Replicant*/*.*".to_string(),
                "dxgi.dll".to_string(),
                "dinput8.dll".to_string(),
                "*.asi".to_string(),
            ],
            supports_reshade: true,
            supports_vortex_bridge: true,
            is_installed: false,
        },
        GameProfile {
            id: "silksong".to_string(),
            name: "Hollow Knight: Silksong".to_string(),
            icon: "Bug".to_string(),
            banner_color: "#e74c3c".to_string(),
            banner_image: Some("https://cdn.cloudflare.steamstatic.com/steam/apps/1030300/header.jpg".to_string()),
            steam_app_id: Some(1030300),
            process_names: vec!["Silksong.exe".to_string(), "Hollow Knight.exe".to_string()],
            game_path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Hollow Knight".to_string(),
            direct_executable: None,
            vortex_downloads: None,
            library_path: base_data_dir.join("library").join("silksong").to_string_lossy().to_string(),
            categories: vec![
                GameCategory {
                    id: "Mods".to_string(),
                    label: "Mods Generales".to_string(),
                    target_dir: "Mods".to_string(),
                    file_patterns: vec!["*.dll".to_string(), "*.zip".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
            ],
            safe_reset_targets: vec![
                "Mods/*.*".to_string(),
            ],
            supports_reshade: false,
            supports_vortex_bridge: false,
            is_installed: false,
        },
        GameProfile {
            id: "alice_madness_returns".to_string(),
            name: "Alice: Madness Returns".to_string(),
            icon: "Sparkles".to_string(),
            banner_color: "#b03a2e".to_string(),
            banner_image: Some("https://cdn.cloudflare.steamstatic.com/steam/apps/19680/header.jpg".to_string()),
            steam_app_id: Some(19680),
            process_names: vec!["AliceMadnessReturns.exe".to_string()],
            game_path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Alice Madness Returns".to_string(),
            direct_executable: Some("Binaries\\Win32\\AliceMadnessReturns.exe".to_string()),
            vortex_downloads: None,
            library_path: base_data_dir.join("library").join("alice_madness_returns").to_string_lossy().to_string(),
            categories: vec![
                GameCategory {
                    id: "Packages".to_string(),
                    label: "Paquetes & Modelos (UPK)".to_string(),
                    target_dir: "AliceGame/CookedPC".to_string(),
                    file_patterns: vec!["*.upk".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "Config".to_string(),
                    label: "Configuraciones & Fixes (INI)".to_string(),
                    target_dir: "AliceGame/Config".to_string(),
                    file_patterns: vec!["*.ini".to_string()],
                    primary_file: "DefaultEngine.ini".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "TexMod".to_string(),
                    label: "Skins & Texturas (TexMod / TPF)".to_string(),
                    target_dir: "Binaries/Win32".to_string(),
                    file_patterns: vec!["*.tpf".to_string(), "*.def".to_string(), "TexMod.exe".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
                GameCategory {
                    id: "ReShade".to_string(),
                    label: "ReShade Presets".to_string(),
                    target_dir: "Binaries/Win32".to_string(),
                    file_patterns: vec!["*.ini".to_string(), "*.fx".to_string(), "d3d9.dll".to_string(), "dxgi.dll".to_string()],
                    primary_file: "ReShade.ini".to_string(),
                    slot_based: true,
                },
                GameCategory {
                    id: "Plugins".to_string(),
                    label: "Parches & Mods (Binaries)".to_string(),
                    target_dir: "Binaries/Win32".to_string(),
                    file_patterns: vec!["*.dll".to_string(), "*.asi".to_string(), "*.exe".to_string()],
                    primary_file: "".to_string(),
                    slot_based: false,
                },
            ],
            safe_reset_targets: vec![
                "AliceGame/CookedPC/*.*".to_string(),
                "AliceGame/CookedPC/**".to_string(),
                "AliceGame/Config/*.ini".to_string(),
                "Binaries/Win32/d3d9.dll".to_string(),
                "Binaries/Win32/dxgi.dll".to_string(),
                "Binaries/Win32/dxgi.dll.disabled".to_string(),
                "Binaries/Win32/d3d11.dll".to_string(),
                "Binaries/Win32/ReShade.ini".to_string(),
                "Binaries/Win32/*.asi".to_string(),
                "Binaries/Win32/*.tpf".to_string(),
                "Binaries/Win32/*.def".to_string(),
                "Binaries/Win32/TexMod.exe".to_string(),
                "Binaries/Win32/*.fx".to_string(),
                "Binaries/Win32/reshade-shaders/*".to_string(),
                "Binaries/Win32/reshade-shaders/**".to_string(),
            ],
            supports_reshade: true,
            supports_vortex_bridge: false,
            is_installed: false,
        },
    ]
}
