use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::catalog::{GameCatalog, ModItem};
use super::profiles::GameProfile;
use super::storage::resolve_dir_case_insensitive;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackedFile {
    pub file_name: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub relative_game_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackedModGroup {
    pub group_id: String,
    pub suggested_name: String,
    pub suggested_category: String,
    pub files: Vec<UntrackedFile>,
    pub total_size_bytes: u64,
}

pub struct AdoptionEngine;

impl AdoptionEngine {
    /// Escanea las carpetas de mods del juego y detecta archivos sueltos no registrados
    pub fn scan_untracked_mods(
        profile: &GameProfile,
        catalog: &GameCatalog,
    ) -> Vec<UntrackedModGroup> {
        let game_dir = profile.get_active_game_dir();
        if !game_dir.exists() {
            return Vec::new();
        }

        // 1. Recopilar nombres de archivos ya gestionados en el catálogo
        let mut managed_files: HashSet<String> = HashSet::new();
        for cat_mods in catalog.categories.values() {
            for item in cat_mods.values() {
                for f in &item.files {
                    let fn_only = Path::new(f)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(f)
                        .to_lowercase();
                    managed_files.insert(fn_only);
                }
            }
        }

        let mut groups = Vec::new();

        if profile.id == "nier_automata" {
            let data_pl = resolve_dir_case_insensitive(&game_dir, "data/pl");
            let data_wp = resolve_dir_case_insensitive(&game_dir, "data/wp");

            if data_pl.exists() {
                Self::scan_nier_data_pl(&data_pl, &managed_files, &mut groups);
            }
            if data_wp.exists() {
                Self::scan_nier_data_wp(&data_wp, &managed_files, &mut groups);
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = resolve_dir_case_insensitive(&game_dir, "data/chr");
            let data_wp = resolve_dir_case_insensitive(&game_dir, "data/wp");
            let data_pl = resolve_dir_case_insensitive(&game_dir, "data/pl");

            if data_chr.exists() {
                Self::scan_loose_directory(&data_chr, "Chr", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
            if data_wp.exists() {
                Self::scan_loose_directory(&data_wp, "Weapon", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
            if data_pl.exists() {
                Self::scan_loose_directory(&data_pl, "Pl", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
        } else if profile.id == "black_myth_wukong" {
            let mods_dir = resolve_dir_case_insensitive(&game_dir, "b1/Content/Paks/~mods");
            if mods_dir.exists() {
                Self::scan_loose_directory(&mods_dir, "Paks", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
        } else if profile.id == "elden_ring" {
            let chr_dir = resolve_dir_case_insensitive(&game_dir, "mod/chr");
            let parts_dir = resolve_dir_case_insensitive(&game_dir, "mod/parts");
            if chr_dir.exists() {
                Self::scan_loose_directory(&chr_dir, "Chr", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
            if parts_dir.exists() {
                Self::scan_loose_directory(&parts_dir, "Parts", &[], &managed_files, &mut groups, &game_dir, profile, false);
            }
        } else if profile.id == "alice_madness_returns" {
            // En Alice: Madness Returns, solo escaneamos archivos no oficiales en Binaries/Win32 (como .tpf de TexMod)
            let win32_dir = resolve_dir_case_insensitive(&game_dir, "Binaries/Win32");
            if win32_dir.exists() {
                Self::scan_alice_win32(&win32_dir, &managed_files, &mut groups, &game_dir, profile);
            }
        } else {
            let is_unreal = matches!(profile.engine, super::profiles::GameEngineKind::Unreal);
            for cat in &profile.categories {
                if !cat.target_dir.is_empty() {
                    let cat_dir = resolve_dir_case_insensitive(&game_dir, &cat.target_dir);
                    if cat_dir.exists() {
                        let restrict_binaries =
                            cat.target_dir.to_lowercase().contains("binaries/win");
                        if is_unreal && !restrict_binaries {
                            Self::scan_unreal_directory(
                                &cat_dir,
                                &cat.id,
                                &cat.file_patterns,
                                &managed_files,
                                &mut groups,
                                &game_dir,
                                profile,
                            );
                        } else {
                            Self::scan_loose_directory(
                                &cat_dir,
                                &cat.id,
                                &cat.file_patterns,
                                &managed_files,
                                &mut groups,
                                &game_dir,
                                profile,
                                restrict_binaries,
                            );
                        }
                    }
                }
            }
        }

        groups
    }

    /// Adopta un grupo de archivos no gestionados, empaquetándolos en la biblioteca
    pub fn adopt_group(
        profile: &GameProfile,
        group: &UntrackedModGroup,
        custom_name: Option<String>,
        catalog: &mut GameCatalog,
    ) -> Result<ModItem, AppError> {
        let name = custom_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| group.suggested_name.clone());

        let category = &group.suggested_category;
        let dest_dir = profile.get_library_dir().join(category).join(&name);
        fs::create_dir_all(&dest_dir)?;

        let mut copied_files = Vec::new();
        let mut total_size = 0u64;

        for file in &group.files {
            let src_path = PathBuf::from(&file.full_path);
            if src_path.exists() {
                let dest_file = dest_dir.join(&file.file_name);
                fs::copy(&src_path, &dest_file)?;
                copied_files.push(file.file_name.clone());
                total_size += file.size_bytes;
            }
        }

        if copied_files.is_empty() {
            let _ = fs::remove_dir(&dest_dir);
            return Err(AppError::NotFound("No se encontraron archivos válidos para adoptar.".to_string()));
        }

        let preview_image = GameCatalog::detect_preview_image(&dest_dir);
        let mod_item = ModItem {
            name: name.clone(),
            category: category.clone(),
            files: copied_files,
            source_archive: Some("adopted_from_game_files".to_string()),
            path: dest_dir.to_string_lossy().to_string(),
            is_active: true, // Ya está activo en el juego
            is_orphaned: false,
            size_bytes: total_size,
            is_adopted: true,
            quarantine_path: None,
            preview_image,
            ..Default::default()
        };

        super::installer::ModInstaller::register_adopted(profile, &mod_item)?;
        catalog.add_or_update(mod_item.clone());
        let cat_path = profile.get_library_dir().join("catalog.json");
        catalog.save(&cat_path)?;

        Ok(mod_item)
    }

    fn scan_nier_data_pl(
        data_pl: &Path,
        managed_files: &HashSet<String>,
        groups: &mut Vec<UntrackedModGroup>,
    ) {
        if let Ok(entries) = fs::read_dir(data_pl) {
            let mut pl000_files = Vec::new();
            let mut pl010_files = Vec::new();
            let mut pl020_files = Vec::new();

            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    let fn_low = fn_str.to_lowercase();

                    if !managed_files.contains(&fn_low) {
                        let meta = p.metadata().ok();
                        let size = meta.map(|m| m.len()).unwrap_or(0);
                        let file = UntrackedFile {
                            file_name: fn_str.to_string(),
                            full_path: p.to_string_lossy().to_string(),
                            size_bytes: size,
                            relative_game_path: format!("data/pl/{}", fn_str),
                        };

                        if fn_low.starts_with("pl00") {
                            pl000_files.push(file);
                        } else if fn_low.starts_with("pl01") {
                            pl010_files.push(file);
                        } else if fn_low.starts_with("pl02") {
                            pl020_files.push(file);
                        }
                    }
                }
            }

            if !pl000_files.is_empty() {
                let total_size: u64 = pl000_files.iter().map(|f| f.size_bytes).sum();
                groups.push(UntrackedModGroup {
                    group_id: "nier_pl000_untracked".to_string(),
                    suggested_name: "Traje 2B Externo".to_string(),
                    suggested_category: "2B".to_string(),
                    files: pl000_files,
                    total_size_bytes: total_size,
                });
            }
            if !pl010_files.is_empty() {
                let total_size: u64 = pl010_files.iter().map(|f| f.size_bytes).sum();
                groups.push(UntrackedModGroup {
                    group_id: "nier_pl010_untracked".to_string(),
                    suggested_name: "Traje A2 Externo".to_string(),
                    suggested_category: "A2".to_string(),
                    files: pl010_files,
                    total_size_bytes: total_size,
                });
            }
            if !pl020_files.is_empty() {
                let total_size: u64 = pl020_files.iter().map(|f| f.size_bytes).sum();
                groups.push(UntrackedModGroup {
                    group_id: "nier_pl020_untracked".to_string(),
                    suggested_name: "Traje 9S Externo".to_string(),
                    suggested_category: "9S".to_string(),
                    files: pl020_files,
                    total_size_bytes: total_size,
                });
            }
        }
    }

    fn scan_nier_data_wp(
        data_wp: &Path,
        managed_files: &HashSet<String>,
        groups: &mut Vec<UntrackedModGroup>,
    ) {
        if let Ok(entries) = fs::read_dir(data_wp) {
            let mut weapon_clusters: HashMap<String, Vec<UntrackedFile>> = HashMap::new();

            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    let fn_low = fn_str.to_lowercase();

                    if !managed_files.contains(&fn_low) && fn_low.starts_with("wp") {
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("wp");
                        let meta = p.metadata().ok();
                        let size = meta.map(|m| m.len()).unwrap_or(0);
                        let file = UntrackedFile {
                            file_name: fn_str.to_string(),
                            full_path: p.to_string_lossy().to_string(),
                            size_bytes: size,
                            relative_game_path: format!("data/wp/{}", fn_str),
                        };
                        weapon_clusters.entry(stem.to_string()).or_default().push(file);
                    }
                }
            }

            for (stem, files) in weapon_clusters {
                let total_size: u64 = files.iter().map(|f| f.size_bytes).sum();
                groups.push(UntrackedModGroup {
                    group_id: format!("nier_wp_{}", stem),
                    suggested_name: format!("Arma {}", stem),
                    suggested_category: "Weapon".to_string(),
                    files,
                    total_size_bytes: total_size,
                });
            }
        }
    }

    fn scan_alice_win32(
        win32_dir: &Path,
        managed_files: &HashSet<String>,
        groups: &mut Vec<UntrackedModGroup>,
        game_dir: &Path,
        profile: &GameProfile,
    ) {
        if let Ok(entries) = fs::read_dir(win32_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    let fn_low = fn_str.to_lowercase();

                    if managed_files.contains(&fn_low) || Self::is_protected_game_file(fn_str, profile) {
                        continue;
                    }

                    // En Alice: Madness Returns solo los mods de TexMod (.tpf, .def, TexMod.exe) son seguros para adopción
                    if fn_low.ends_with(".tpf") || fn_low.ends_with(".def") || fn_low == "texmod.exe" {
                        let meta = p.metadata().ok();
                        let size = meta.map(|m| m.len()).unwrap_or(0);
                        let rel = p.strip_prefix(game_dir).unwrap_or(&p).to_string_lossy().to_string();
                        let file = UntrackedFile {
                            file_name: fn_str.to_string(),
                            full_path: p.to_string_lossy().to_string(),
                            size_bytes: size,
                            relative_game_path: rel,
                        };

                        let clean_stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(fn_str);
                        groups.push(UntrackedModGroup {
                            group_id: format!("alice_texmod_{}", fn_low),
                            suggested_name: clean_stem.to_string(),
                            suggested_category: "TexMod".to_string(),
                            files: vec![file],
                            total_size_bytes: size,
                        });
                    }
                }
            }
        }
    }

    fn is_allowed_binary_dir_mod(file_name: &str) -> bool {
        let low = file_name.to_lowercase();
        if matches!(
            low.as_str(),
            "dwmapi.dll"
                | "ue4ss.dll"
                | "dinput8.dll"
                | "dsound.dll"
                | "version.dll"
                | "dxgi.dll"
                | "d3d11.dll"
                | "d3d9.dll"
                | "reshade.ini"
                | "ue4ss-settings.ini"
                | "texmod.exe"
        ) {
            return true;
        }
        low.ends_with(".asi")
            || low.ends_with(".lua")
            || low.ends_with(".fx")
            || low.ends_with(".fxh")
            || low.ends_with(".tpf")
            || low.ends_with(".def")
    }

    fn scan_unreal_directory(
        dir: &Path,
        category: &str,
        patterns: &[String],
        managed_files: &HashSet<String>,
        groups: &mut Vec<UntrackedModGroup>,
        game_dir: &Path,
        profile: &GameProfile,
    ) {
        let mut pak_clusters: HashMap<String, Vec<UntrackedFile>> = HashMap::new();
        let mut other_loose: Vec<UntrackedFile> = Vec::new();

        for entry in walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let fn_low = fn_str.to_lowercase();
            if managed_files.contains(&fn_low)
                || Self::is_protected_game_file(fn_str, profile)
                || !Self::matches_pattern(fn_str, patterns)
            {
                continue;
            }
            let meta = p.metadata().ok();
            let size = meta.map(|m| m.len()).unwrap_or(0);
            let rel = p
                .strip_prefix(game_dir)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");
            let file = UntrackedFile {
                file_name: fn_str.to_string(),
                full_path: p.to_string_lossy().to_string(),
                size_bytes: size,
                relative_game_path: rel,
            };

            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(fn_str)
                .to_string();
            let is_pak_bundle = fn_low.ends_with(".pak")
                || fn_low.ends_with(".ucas")
                || fn_low.ends_with(".utoc")
                || fn_low.ends_with(".sig");
            if is_pak_bundle {
                pak_clusters.entry(stem).or_default().push(file);
            } else {
                other_loose.push(file);
            }
        }

        let mut cluster_list: Vec<_> = pak_clusters.into_iter().collect();
        cluster_list.sort_by(|a, b| a.0.cmp(&b.0));
        for (stem, files) in cluster_list {
            let total_size_bytes: u64 = files.iter().map(|f| f.size_bytes).sum();
            groups.push(UntrackedModGroup {
                group_id: format!("unreal_{}_{}", category.to_lowercase(), stem.to_lowercase()),
                suggested_name: stem,
                suggested_category: category.to_string(),
                files,
                total_size_bytes,
            });
        }
        for file in other_loose {
            let stem = Path::new(&file.file_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&file.file_name)
                .to_string();
            let size = file.size_bytes;
            groups.push(UntrackedModGroup {
                group_id: format!("loose_{}", file.file_name.to_lowercase()),
                suggested_name: stem,
                suggested_category: category.to_string(),
                files: vec![file],
                total_size_bytes: size,
            });
        }
    }

    fn scan_loose_directory(
        dir: &Path,
        category: &str,
        patterns: &[String],
        managed_files: &HashSet<String>,
        groups: &mut Vec<UntrackedModGroup>,
        game_dir: &Path,
        profile: &GameProfile,
        restrict_binaries: bool,
    ) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    let fn_low = fn_str.to_lowercase();

                    if restrict_binaries && !Self::is_allowed_binary_dir_mod(fn_str) {
                        continue;
                    }

                    if !managed_files.contains(&fn_low)
                        && !Self::is_protected_game_file(fn_str, profile)
                        && Self::matches_pattern(fn_str, patterns)
                    {
                        let meta = p.metadata().ok();
                        let size = meta.map(|m| m.len()).unwrap_or(0);
                        let rel = p.strip_prefix(game_dir).unwrap_or(&p).to_string_lossy().to_string();
                        let file = UntrackedFile {
                            file_name: fn_str.to_string(),
                            full_path: p.to_string_lossy().to_string(),
                            size_bytes: size,
                            relative_game_path: rel,
                        };

                        let clean_stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(fn_str);
                        groups.push(UntrackedModGroup {
                            group_id: format!("loose_{}", fn_low),
                            suggested_name: clean_stem.to_string(),
                            suggested_category: category.to_string(),
                            files: vec![file],
                            total_size_bytes: size,
                        });
                    }
                }
            }
        }
    }

    pub fn matches_pattern(filename: &str, patterns: &[String]) -> bool {
        if patterns.is_empty() {
            return true;
        }
        let l = filename.to_lowercase();
        for pat in patterns {
            let pat_clean = pat.trim_start_matches('*').to_lowercase();
            if pat_clean == ".*" || pat_clean == "*" {
                return true;
            }
            if l.ends_with(&pat_clean) {
                return true;
            }
        }
        false
    }

    pub fn is_protected_game_file(file_name: &str, profile: &GameProfile) -> bool {
        let lower = file_name.to_lowercase();
        for proc in &profile.process_names {
            if lower == proc.to_lowercase() {
                return true;
            }
        }
        if let Some(ref direct_exe) = profile.direct_executable {
            if let Some(exe_name) = Path::new(direct_exe).file_name().and_then(|s| s.to_str()) {
                if lower == exe_name.to_lowercase() {
                    return true;
                }
            }
        }
        const SYSTEM_AND_ENGINE_BINARIES: &[&str] = &[
            "binkw32.dll", "bink2w64.dll", "steam_api.dll", "steam_api64.dll",
            "physxcore.dll", "physxdevice.dll", "physxextensions.dll", "physxcooking.dll",
            "nxcharacter.dll", "apexframework_x86.dll", "apex_clothing_x86.dll",
            "apex_destructible_x86.dll", "apex_clothing_legacy_x86.dll", "apex_destructible_legacy_x86.dll",
            "cudart.dll", "cudart32_30_9.dll", "dbghelp.dll", "ogg.dll", "vorbis.dll",
            "vorbisenc.dll", "vorbisfile.dll", "msvcr100.dll", "msvcp100.dll",
            "msvcr120.dll", "msvcp120.dll", "vcruntime140.dll", "vcruntime140_1.dll",
            "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll", "concrt140.dll", "ucrtbase.dll",
            "kernel32.dll", "user32.dll", "gdi32.dll", "shell32.dll", "ole32.dll", "d3dx9_43.dll",
            "turbojpeg.dll", "crs-client.dll", "d3d12core.dll", "d3dcompiler_47.dll",
            "d3dcompiler_43.dll", "tbb.dll", "tbbmalloc.dll", "openimagedenoise.dll",
            "embree3.dll", "embree4.dll", "dstorage.dll", "dstoragecore.dll", "crashpad_handler.exe"
        ];
        if SYSTEM_AND_ENGINE_BINARIES.contains(&lower.as_str()) {
            return true;
        }
        const PROTECTED_DLL_PREFIXES: &[&str] = &[
            "eossdk", "amd_fidelityfx", "amd_ags", "nvngx", "sl.", "libxess", "xess",
            "oo2core_", "fmod", "wwise", "xaudio", "gfsdk", "libssl", "libcrypto",
            "msvcp140", "vcruntime140", "api-ms-win-", "d3dcompiler_", "sentry",
            "crashpad", "gameoverlayrenderer", "steamclient", "tier0", "vstdlib", "bink2"
        ];
        if lower.ends_with(".dll") && PROTECTED_DLL_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return true;
        }
        if lower.starts_with("default") && lower.ends_with(".ini") {
            return true;
        }
        if lower.ends_with(".u") || lower.ends_with(".tfc") {
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::game_defs::load_default_profiles;

    #[test]
    fn stellar_blade_protects_engine_dlls_and_groups_pak_bundles() {
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();

        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().to_string();

        let win64 = game_dir.path().join("SB/Binaries/Win64");
        let tilde_mods = game_dir.path().join("SB/Content/Paks/~mods");
        fs::create_dir_all(&win64).unwrap();
        fs::create_dir_all(&tilde_mods).unwrap();

        for dll in [
            "amd_fidelityfx_dx12.dll",
            "crs-client.dll",
            "EOSSDK-Win64-Shipping.dll",
            "turbojpeg.dll",
        ] {
            fs::write(win64.join(dll), b"vanilla-dll").unwrap();
        }
        fs::write(win64.join("dwmapi.dll"), b"ue4ss-loader").unwrap();

        for ext in ["pak", "ucas", "utoc"] {
            fs::write(tilde_mods.join(format!("EveSuit_P.{ext}")), b"mod").unwrap();
        }

        let catalog = GameCatalog::default();
        let groups = AdoptionEngine::scan_untracked_mods(&profile, &catalog);

        assert!(!groups.iter().any(|g| {
            g.files.iter().any(|f| {
                matches!(
                    f.file_name.as_str(),
                    "amd_fidelityfx_dx12.dll"
                        | "crs-client.dll"
                        | "EOSSDK-Win64-Shipping.dll"
                        | "turbojpeg.dll"
                )
            })
        }));

        assert!(groups.iter().any(|g| g.suggested_category == "UE4SS"
            && g.files.iter().any(|f| f.file_name == "dwmapi.dll")));

        let pak_group = groups
            .iter()
            .find(|g| g.suggested_category == "Paks" && g.suggested_name == "EveSuit_P")
            .expect("grouped pak bundle");
        assert_eq!(pak_group.files.len(), 3);
    }
}
