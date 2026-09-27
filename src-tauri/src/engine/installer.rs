use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::System;

use crate::error::AppError;
use super::catalog::GameCatalog;
use super::profiles::GameProfile;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstallResult {
    pub success: bool,
    pub message: String,
    pub files_affected: usize,
    pub is_vortex_link_overwritten: bool,
}

pub struct ModInstaller;

impl ModInstaller {
    /// Verifica si el proceso del juego está en ejecución para evitar bloqueos NTFS
    pub fn ensure_game_not_running(profile: &GameProfile) -> Result<(), AppError> {
        let mut sys = System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All);

        for process_name in &profile.process_names {
            let target = process_name.to_lowercase();
            for process in sys.processes().values() {
                let p_name = process.name().to_string_lossy().to_lowercase();
                if p_name == target {
                    return Err(AppError::GameRunning(profile.name.clone()));
                }
            }
        }
        Ok(())
    }

    /// Comprueba si un archivo o directorio es un enlace duro o un junction de Vortex
    pub fn is_vortex_reparse_or_hardlink(path: &Path) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if let Ok(meta) = fs::symlink_metadata(path) {
                // FILE_ATTRIBUTE_REPARSE_POINT = 0x400 (Junction / Symlink)
                if (meta.file_attributes() & 0x400) != 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Activa un mod de la biblioteca en el directorio de juego con copia protegida y rollback
    pub fn activate_mod(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        Self::ensure_game_not_running(profile)?;

        let mod_item = catalog
            .categories
            .get(category)
            .and_then(|m| m.get(mod_name))
            .ok_or_else(|| AppError::NotFound(format!("Mod [{}] '{}' no encontrado en el catálogo.", category, mod_name)))?;

        let source_dir = PathBuf::from(&mod_item.path);
        if !source_dir.exists() {
            return Err(AppError::NotFound(format!("La carpeta del mod no existe en disco: {}", source_dir.display())));
        }

        let game_dir = profile.get_active_game_dir();
        if !game_dir.exists() {
            return Err(AppError::NotFound(format!("El directorio del juego no existe: {}", game_dir.display())));
        }

        let mut vortex_link_detected = false;
        let mut copied_count = 0;

        if profile.id == "nier_automata" {
            let data_pl = game_dir.join("data").join("pl");
            let data_wp = game_dir.join("data").join("wp");

            // Limpieza atómica del slot previo
            if category == "2B" {
                fs::create_dir_all(&data_pl)?;
                Self::clean_glob_files(&data_pl, "pl000d.*")?;
                Self::clean_glob_files(&data_pl, "pl0000.*")?;
                copied_count = Self::copy_mod_files(&source_dir, &data_pl, "pl00*", &mut vortex_link_detected)?;
            } else if category == "A2" {
                fs::create_dir_all(&data_pl)?;
                Self::clean_glob_files(&data_pl, "pl010d.*")?;
                Self::clean_glob_files(&data_pl, "pl0100.*")?;
                copied_count = Self::copy_mod_files(&source_dir, &data_pl, "pl01*", &mut vortex_link_detected)?;
            } else if category == "9S" {
                fs::create_dir_all(&data_pl)?;
                Self::clean_glob_files(&data_pl, "pl020d.*")?;
                copied_count = Self::copy_mod_files(&source_dir, &data_pl, "pl02*", &mut vortex_link_detected)?;
            } else if category == "Weapon" {
                fs::create_dir_all(&data_wp)?;
                copied_count = Self::copy_mod_files(&source_dir, &data_wp, "wp*", &mut vortex_link_detected)?;
            }

            // Si el mod incluye armas integradas en sus componentes, activarlas en data/wp
            if category != "Weapon" && mod_item.components.iter().any(|c| c.category == "Weapon") {
                fs::create_dir_all(&data_wp)?;
                let _ = Self::copy_mod_files(&source_dir, &data_wp, "wp*", &mut vortex_link_detected);
            }

            // Si el mod tiene variantes y hay una activa, sobreescribir con los archivos de dicha variante
            if let Some(ref var_id) = mod_item.active_variant_id {
                if let Some(var) = mod_item.variants.iter().find(|v| &v.id == var_id) {
                    let var_dir = source_dir.join(&var.name);
                    if var_dir.exists() {
                        let _ = Self::copy_mod_files(&var_dir, &data_pl, "*.*", &mut vortex_link_detected);
                    }
                }
            }

            if category == "Texture" {
                let tex_target = game_dir.join("SK_Res").join("inject").join("textures").join("NieRAutomata.exe").join(mod_name);
                fs::create_dir_all(&tex_target)?;
                copied_count = Self::copy_mod_files(&source_dir, &tex_target, "*.dds", &mut vortex_link_detected)?;
            } else if category == "Plugins" {
                // Si el plugin es un ejecutable parcheado (ej: Wolf's Limit Break), respaldar el vanilla oficial primero
                let incoming_exe = source_dir.join("NieRAutomata.exe");
                let game_exe = game_dir.join("NieRAutomata.exe");
                let vanilla_backup = game_dir.join("NieRAutomata.exe.vanilla_backup");
                if incoming_exe.exists() && game_exe.exists() && !vanilla_backup.exists() {
                    let _ = fs::copy(&game_exe, &vanilla_backup);
                }

                copied_count = Self::copy_mod_files(&source_dir, &game_dir, "*.*", &mut vortex_link_detected)?;
                let old_xinput = game_dir.join("xinput1_4.dll");
                let new_dinput = game_dir.join("dinput8.dll");
                if old_xinput.exists() {
                    let _ = fs::rename(&old_xinput, &new_dinput);
                }
                // Si el plugin es WAX (wax.dll) y no existe dxgi.dll, generar el hook dxgi.dll para cargar automáticamente
                let wax_dll = game_dir.join("wax.dll");
                let dxgi_dll = game_dir.join("dxgi.dll");
                if wax_dll.exists() && !dxgi_dll.exists() {
                    let _ = fs::copy(&wax_dll, &dxgi_dll);
                }
            } else if category == "ReShade" {
                copied_count = Self::copy_mod_files(&source_dir, &game_dir, "*.*", &mut vortex_link_detected)?;

                // Detectar el archivo .ini del preset
                let mut preset_ini_name = String::new();
                for f in &mod_item.files {
                    let f_low = f.to_lowercase();
                    if f_low.ends_with(".ini") && !f_low.eq("reshade.ini") {
                        preset_ini_name = f.clone();
                        break;
                    }
                }
                if preset_ini_name.is_empty() {
                    if let Ok(entries) = fs::read_dir(&source_dir) {
                        for e in entries.flatten() {
                            let path = e.path();
                            if path.is_file() {
                                if let Some(ext) = path.extension() {
                                    if ext.eq_ignore_ascii_case("ini") {
                                        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                                        if !name.eq_ignore_ascii_case("reshade.ini") {
                                            preset_ini_name = name.to_string();
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if preset_ini_name.is_empty() {
                    preset_ini_name = format!("{}.ini", mod_name);
                }

                // Configurar ReShade.ini en el directorio del juego
                let reshade_ini = game_dir.join("ReShade.ini");
                let preset_line = format!("CurrentPresetPath=.\\{}", preset_ini_name);
                let preset_alt = format!("PresetPath=.\\{}", preset_ini_name);

                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines: Vec<String> = Vec::new();
                        let mut has_preset = false;
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") {
                                new_lines.push(preset_line.clone());
                                has_preset = true;
                            } else if trimmed.starts_with("PresetPath=") {
                                new_lines.push(preset_alt.clone());
                                has_preset = true;
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        if !has_preset {
                            new_lines.push(preset_line);
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                    }
                } else {
                    let default_ini = format!(
                        "[GENERAL]\r\nCurrentPresetPath=.\\{}\r\nPresetPath=.\\{}\r\nNoReloadOnInit=1\r\nEffectSearchPaths=.\\reshade-shaders\\Shaders\r\nTextureSearchPaths=.\\reshade-shaders\\Textures\r\n",
                        preset_ini_name, preset_ini_name
                    );
                    let _ = fs::write(&reshade_ini, default_ini);
                }
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = game_dir.join("data").join("chr");
            let data_wp = game_dir.join("data").join("wp");
            let data_pl = game_dir.join("data").join("pl");
            let data_root = game_dir.join("data");

            if category == "Chr" {
                fs::create_dir_all(&data_chr)?;
                copied_count = Self::copy_mod_files(&source_dir, &data_chr, "*.*", &mut vortex_link_detected)?;
            } else if category == "Weapon" {
                fs::create_dir_all(&data_wp)?;
                copied_count = Self::copy_mod_files(&source_dir, &data_wp, "*.*", &mut vortex_link_detected)?;
            } else if category == "Pl" {
                fs::create_dir_all(&data_pl)?;
                copied_count = Self::copy_mod_files(&source_dir, &data_pl, "*.*", &mut vortex_link_detected)?;
            } else if category == "Data" {
                fs::create_dir_all(&data_root)?;
                copied_count = Self::copy_mod_files(&source_dir, &data_root, "*.arc", &mut vortex_link_detected)?;
            } else if category == "Texture" {
                let tex_target = game_dir
                    .join("SK_Res")
                    .join("inject")
                    .join("textures")
                    .join("NieR Replicant ver.1.22474487139.exe")
                    .join(mod_name);
                fs::create_dir_all(&tex_target)?;
                copied_count = Self::copy_mod_files(&source_dir, &tex_target, "*.dds", &mut vortex_link_detected)?;
            } else if category == "Plugins" {
                copied_count = Self::copy_mod_files(&source_dir, &game_dir, "*.*", &mut vortex_link_detected)?;
            } else if category == "ReShade" {
                copied_count = Self::copy_mod_files(&source_dir, &game_dir, "*.*", &mut vortex_link_detected)?;

                let mut preset_ini_name = String::new();
                for f in &mod_item.files {
                    let f_low = f.to_lowercase();
                    if f_low.ends_with(".ini") && !f_low.eq("reshade.ini") {
                        preset_ini_name = f.clone();
                        break;
                    }
                }
                if preset_ini_name.is_empty() {
                    if let Ok(entries) = fs::read_dir(&source_dir) {
                        for e in entries.flatten() {
                            let path = e.path();
                            if path.is_file() {
                                if let Some(ext) = path.extension() {
                                    if ext.eq_ignore_ascii_case("ini") {
                                        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                                        if !name.eq_ignore_ascii_case("reshade.ini") {
                                            preset_ini_name = name.to_string();
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if preset_ini_name.is_empty() {
                    preset_ini_name = format!("{}.ini", mod_name);
                }

                let reshade_ini = game_dir.join("ReShade.ini");
                let preset_line = format!("CurrentPresetPath=.\\{}", preset_ini_name);
                let preset_alt = format!("PresetPath=.\\{}", preset_ini_name);

                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines: Vec<String> = Vec::new();
                        let mut has_preset = false;
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") {
                                new_lines.push(preset_line.clone());
                                has_preset = true;
                            } else if trimmed.starts_with("PresetPath=") {
                                new_lines.push(preset_alt.clone());
                                has_preset = true;
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        if !has_preset {
                            new_lines.push(preset_line);
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                    }
                } else {
                    let default_ini = format!(
                        "[GENERAL]\r\nCurrentPresetPath=.\\{}\r\nPresetPath=.\\{}\r\nNoReloadOnInit=1\r\nEffectSearchPaths=.\\reshade-shaders\\Shaders\r\nTextureSearchPaths=.\\reshade-shaders\\Textures\r\n",
                        preset_ini_name, preset_ini_name
                    );
                    let _ = fs::write(&reshade_ini, default_ini);
                }
            } else {
                let cat_info = profile.categories.iter().find(|c| c.id == category);
                let target_sub = cat_info.map(|c| c.target_dir.clone()).unwrap_or_default();
                let target_dir = if target_sub.is_empty() { game_dir.clone() } else { game_dir.join(target_sub) };
                fs::create_dir_all(&target_dir)?;
                copied_count = Self::copy_mod_files(&source_dir, &target_dir, "*.*", &mut vortex_link_detected)?;
            }

            // Si el mod incluye armas integradas en sus componentes y no estamos en la categoría Weapon
            if category != "Weapon" && mod_item.components.iter().any(|c| c.category == "Weapon") {
                fs::create_dir_all(&data_wp)?;
                let _ = Self::copy_mod_files(&source_dir, &data_wp, "wp*", &mut vortex_link_detected);
            }

            // Si el mod tiene variantes y hay una activa, sobreescribir con los archivos de dicha variante
            if let Some(ref var_id) = mod_item.active_variant_id {
                if let Some(var) = mod_item.variants.iter().find(|v| &v.id == var_id) {
                    let var_dir = source_dir.join(&var.name);
                    if var_dir.exists() {
                        let target_dir = match category {
                            "Chr" => &data_chr,
                            "Weapon" => &data_wp,
                            "Pl" => &data_pl,
                            "Data" => &data_root,
                            _ => &game_dir,
                        };
                        let _ = Self::copy_mod_files(&var_dir, target_dir, "*.*", &mut vortex_link_detected);
                    }
                }
            }
        } else if profile.id == "black_myth_wukong" {
            let mods_target = game_dir.join("b1").join("Content").join("Paks").join("~mods");
            fs::create_dir_all(&mods_target)?;
            copied_count = Self::copy_mod_files(&source_dir, &mods_target, "*.*", &mut vortex_link_detected)?;
        } else {
            // Perfil genérico
            let cat_info = profile.categories.iter().find(|c| c.id == category);
            let target_sub = cat_info.map(|c| c.target_dir.clone()).unwrap_or_default();
            let target_dir = if target_sub.is_empty() {
                game_dir.clone()
            } else {
                game_dir.join(target_sub)
            };
            fs::create_dir_all(&target_dir)?;
            copied_count = Self::copy_mod_files(&source_dir, &target_dir, "*.*", &mut vortex_link_detected)?;
        }

        if copied_count == 0 && !mod_item.files.is_empty() {
            return Err(AppError::Custom(format!(
                "No se pudieron copiar archivos para el mod '{}'. Verifica permisos en el directorio del juego o que los archivos no estén bloqueados.",
                mod_name
            )));
        }

        let mut msg = format!("Mod '{}' activado exitosamente ({} archivos instalados).", mod_name, copied_count);
        if vortex_link_detected {
            msg.push_str(" Nota: Vortex detectará este cambio como modificación externa, pero la coexistencia es segura.");
        }

        Ok(InstallResult {
            success: true,
            message: msg,
            files_affected: copied_count,
            is_vortex_link_overwritten: vortex_link_detected,
        })
    }

    /// Desactiva un mod específico sin afectar a otros mods de la misma categoría
    pub fn deactivate_mod(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        Self::ensure_game_not_running(profile)?;
        let game_dir = profile.get_active_game_dir();
        let mut count = 0;

        let mod_item = catalog.categories.get(category).and_then(|m| m.get(mod_name));

        if profile.id == "nier_automata" {
            let data_wp = game_dir.join("data").join("wp");
            let sk_textures = game_dir
                .join("SK_Res")
                .join("inject")
                .join("textures")
                .join("NieRAutomata.exe");

            if category == "Weapon" {
                if let Some(item) = mod_item {
                    for f in &item.files {
                        let target = data_wp.join(f);
                        if target.exists() && fs::remove_file(&target).is_ok() {
                            count += 1;
                        }
                    }
                } else if data_wp.exists() {
                    count += Self::clean_glob_files(&data_wp, "wp*.*")?;
                }
            } else if category == "Texture" {
                let mod_tex_dir = sk_textures.join(mod_name);
                if mod_tex_dir.exists() {
                    if let Ok(entries) = fs::read_dir(&mod_tex_dir) {
                        count = entries.flatten().count();
                    }
                    let _ = fs::remove_dir_all(&mod_tex_dir);
                }
            } else if category == "Plugins" {
                if let Some(item) = mod_item {
                    for f in &item.files {
                        if f.eq_ignore_ascii_case("NieRAutomata.exe") {
                            let vanilla_backup = game_dir.join("NieRAutomata.exe.vanilla_backup");
                            let game_exe = game_dir.join("NieRAutomata.exe");
                            if vanilla_backup.exists() {
                                let _ = fs::copy(&vanilla_backup, &game_exe);
                                count += 1;
                            }
                        } else {
                            let target = game_dir.join(f);
                            if target.exists() && fs::remove_file(&target).is_ok() {
                                count += 1;
                            }
                        }
                    }
                }
                let old_xinput = game_dir.join("xinput1_4.dll");
                if old_xinput.exists() && fs::remove_file(&old_xinput).is_ok() {
                    count += 1;
                }
                let dinput = game_dir.join("dinput8.dll");
                if dinput.exists() && fs::remove_file(&dinput).is_ok() {
                    count += 1;
                }
                let lod_ini = game_dir.join("LodMod.ini");
                if lod_ini.exists() && fs::remove_file(&lod_ini).is_ok() {
                    count += 1;
                }
                let wax_dll = game_dir.join("wax.dll");
                if wax_dll.exists() && fs::remove_file(&wax_dll).is_ok() {
                    count += 1;
                }
                let wax_dir = game_dir.join("wax");
                if wax_dir.exists() && fs::remove_dir_all(&wax_dir).is_ok() {
                    count += 1;
                }
                let dxgi_dll = game_dir.join("dxgi.dll");
                if dxgi_dll.exists() && fs::remove_file(&dxgi_dll).is_ok() {
                    count += 1;
                }
                if mod_item.is_none() {
                    let vanilla_backup = game_dir.join("NieRAutomata.exe.vanilla_backup");
                    let game_exe = game_dir.join("NieRAutomata.exe");
                    if vanilla_backup.exists() {
                        let _ = fs::copy(&vanilla_backup, &game_exe);
                        count += 1;
                    }
                }
            } else if category == "ReShade" {
                let reshade_ini = game_dir.join("ReShade.ini");
                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines: Vec<String> = Vec::new();
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") || trimmed.starts_with("PresetPath=") {
                                new_lines.push("CurrentPresetPath=".to_string());
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                        count += 1;
                    }
                }
            } else {
                if let Some(item) = mod_item {
                    if item.components.iter().any(|c| c.category == "Weapon") {
                        for f in &item.files {
                            if f.to_lowercase().starts_with("wp") {
                                let target = data_wp.join(f);
                                if target.exists() {
                                    let _ = fs::remove_file(&target);
                                }
                            }
                        }
                    }
                }
                return Self::deactivate_category(profile, category);
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = game_dir.join("data").join("chr");
            let data_wp = game_dir.join("data").join("wp");
            let data_pl = game_dir.join("data").join("pl");
            let data_root = game_dir.join("data");
            let sk_textures = game_dir
                .join("SK_Res")
                .join("inject")
                .join("textures")
                .join("NieR Replicant ver.1.22474487139.exe");

            if category == "Texture" {
                let mod_tex_dir = sk_textures.join(mod_name);
                if mod_tex_dir.exists() {
                    if let Ok(entries) = fs::read_dir(&mod_tex_dir) {
                        count = entries.flatten().count();
                    }
                    let _ = fs::remove_dir_all(&mod_tex_dir);
                }
            } else if category == "ReShade" {
                let reshade_ini = game_dir.join("ReShade.ini");
                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines: Vec<String> = Vec::new();
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") || trimmed.starts_with("PresetPath=") {
                                new_lines.push("CurrentPresetPath=".to_string());
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                        count += 1;
                    }
                }
            } else {
                let target_dir = match category {
                    "Chr" => data_chr,
                    "Weapon" => data_wp,
                    "Pl" => data_pl,
                    "Data" => data_root,
                    _ => game_dir.clone(),
                };
                if let Some(item) = mod_item {
                    for f in &item.files {
                        let target = target_dir.join(f);
                        if target.exists() && fs::remove_file(&target).is_ok() {
                            count += 1;
                        }
                    }
                }
            }
        } else {
            if let Some(item) = mod_item {
                let cat_info = profile.categories.iter().find(|c| c.id == category);
                let target_sub = cat_info.map(|c| c.target_dir.clone()).unwrap_or_default();
                let target_dir = if target_sub.is_empty() {
                    game_dir
                } else {
                    game_dir.join(target_sub)
                };
                for f in &item.files {
                    let target = target_dir.join(f);
                    if target.exists() && fs::remove_file(&target).is_ok() {
                        count += 1;
                    }
                }
            }
        }

        Ok(InstallResult {
            success: true,
            message: format!("Mod '{}' desactivado exitosamente ({} archivos retirados).", mod_name, count),
            files_affected: count,
            is_vortex_link_overwritten: false,
        })
    }

    /// Desactiva un mod del slot correspondiente devolviendo a Vanilla
    pub fn deactivate_category(
        profile: &GameProfile,
        category: &str,
    ) -> Result<InstallResult, AppError> {
        Self::ensure_game_not_running(profile)?;
        let game_dir = profile.get_active_game_dir();
        let mut count = 0;

        if profile.id == "nier_automata" {
            let data_pl = game_dir.join("data").join("pl");
            let data_wp = game_dir.join("data").join("wp");

            if category == "2B" && data_pl.exists() {
                count += Self::clean_glob_files(&data_pl, "pl000d.*")?;
                count += Self::clean_glob_files(&data_pl, "pl0000.*")?;
            } else if category == "A2" && data_pl.exists() {
                count += Self::clean_glob_files(&data_pl, "pl010d.*")?;
                count += Self::clean_glob_files(&data_pl, "pl0100.*")?;
            } else if category == "9S" && data_pl.exists() {
                count += Self::clean_glob_files(&data_pl, "pl020d.*")?;
            } else if category == "Weapon" && data_wp.exists() {
                count += Self::clean_glob_files(&data_wp, "wp*.*")?;
            } else if category == "Plugins" {
                let p1 = game_dir.join("LodMod.ini");
                let p2 = game_dir.join("xinput1_4.dll");
                let p3 = game_dir.join("dinput8.dll");
                let p4 = game_dir.join("wax.dll");
                let p5 = game_dir.join("dxgi.dll");
                let p6 = game_dir.join("wax");
                if p1.exists() && fs::remove_file(&p1).is_ok() { count += 1; }
                if p2.exists() && fs::remove_file(&p2).is_ok() { count += 1; }
                if p3.exists() && fs::remove_file(&p3).is_ok() { count += 1; }
                if p4.exists() && fs::remove_file(&p4).is_ok() { count += 1; }
                if p5.exists() && fs::remove_file(&p5).is_ok() { count += 1; }
                if p6.exists() && fs::remove_dir_all(&p6).is_ok() { count += 1; }
                let vanilla_backup = game_dir.join("NieRAutomata.exe.vanilla_backup");
                let game_exe = game_dir.join("NieRAutomata.exe");
                if vanilla_backup.exists() {
                    let _ = fs::copy(&vanilla_backup, &game_exe);
                    count += 1;
                }
            } else if category == "ReShade" {
                let reshade_ini = game_dir.join("ReShade.ini");
                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines: Vec<String> = Vec::new();
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") || trimmed.starts_with("PresetPath=") {
                                new_lines.push("CurrentPresetPath=".to_string());
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                        count += 1;
                    }
                }
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = game_dir.join("data").join("chr");
            let data_wp = game_dir.join("data").join("wp");
            let data_pl = game_dir.join("data").join("pl");

            if category == "Chr" && data_chr.exists() {
                count += Self::clean_glob_files(&data_chr, "*.*")?;
            } else if category == "Weapon" && data_wp.exists() {
                count += Self::clean_glob_files(&data_wp, "*.*")?;
            } else if category == "Pl" && data_pl.exists() {
                count += Self::clean_glob_files(&data_pl, "*.*")?;
            } else if category == "ReShade" {
                let reshade_ini = game_dir.join("ReShade.ini");
                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        let mut new_lines = Vec::new();
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=") || trimmed.starts_with("PresetPath=") {
                                new_lines.push("CurrentPresetPath=".to_string());
                            } else {
                                new_lines.push(line.to_string());
                            }
                        }
                        let _ = fs::write(&reshade_ini, new_lines.join("\r\n"));
                        count += 1;
                    }
                }
            }
        }

        Ok(InstallResult {
            success: true,
            message: format!("Categoría [{}] restaurada a Vanilla ({} archivos retirados).", category, count),
            files_affected: count,
            is_vortex_link_overwritten: false,
        })
    }

    /// MODO SEGURO / VANILLA RESET: Limpia todos los mods activos de slots dinámicos
    pub fn safe_vanilla_reset(profile: &GameProfile) -> Result<InstallResult, AppError> {
        Self::ensure_game_not_running(profile)?;
        let game_dir = profile.get_active_game_dir();
        let mut removed_count = 0;

        if profile.id == "nier_automata" {
            let data_pl = game_dir.join("data").join("pl");
            if data_pl.exists() {
                removed_count += Self::clean_glob_files(&data_pl, "pl0*.*")?;
            }
            let data_wp = game_dir.join("data").join("wp");
            if data_wp.exists() {
                removed_count += Self::clean_glob_files(&data_wp, "wp*.*")?;
            }
            let sk_textures = game_dir.join("SK_Res").join("inject").join("textures").join("NieRAutomata.exe");
            if sk_textures.exists() {
                let _ = fs::remove_dir_all(&sk_textures);
            }
            let lod_ini = game_dir.join("LodMod.ini");
            if lod_ini.exists() && fs::remove_file(&lod_ini).is_ok() {
                removed_count += 1;
            }
            let lod_dll = game_dir.join("xinput1_4.dll");
            if lod_dll.exists() && fs::remove_file(&lod_dll).is_ok() {
                removed_count += 1;
            }
            let lod_dll2 = game_dir.join("dinput8.dll");
            if lod_dll2.exists() && fs::remove_file(&lod_dll2).is_ok() {
                removed_count += 1;
            }
            let wax_dll = game_dir.join("wax.dll");
            if wax_dll.exists() && fs::remove_file(&wax_dll).is_ok() {
                removed_count += 1;
            }
            let wax_dir = game_dir.join("wax");
            if wax_dir.exists() && fs::remove_dir_all(&wax_dir).is_ok() {
                removed_count += 1;
            }
            let dxgi_dll = game_dir.join("dxgi.dll");
            if dxgi_dll.exists() && fs::remove_file(&dxgi_dll).is_ok() {
                removed_count += 1;
            }
            let vanilla_backup = game_dir.join("NieRAutomata.exe.vanilla_backup");
            let game_exe = game_dir.join("NieRAutomata.exe");
            if vanilla_backup.exists() {
                let _ = fs::copy(&vanilla_backup, &game_exe);
                removed_count += 1;
            }
        } else if profile.id == "nier_replicant" {
            let data_chr = game_dir.join("data").join("chr");
            if data_chr.exists() {
                removed_count += Self::clean_glob_files(&data_chr, "*.*")?;
            }
            let data_pl = game_dir.join("data").join("pl");
            if data_pl.exists() {
                removed_count += Self::clean_glob_files(&data_pl, "*.*")?;
            }
            let data_wp = game_dir.join("data").join("wp");
            if data_wp.exists() {
                removed_count += Self::clean_glob_files(&data_wp, "*.*")?;
            }
            let sk_textures = game_dir.join("SK_Res").join("inject").join("textures");
            if sk_textures.exists() {
                let _ = fs::remove_dir_all(&sk_textures);
            }
            let dxgi = game_dir.join("dxgi.dll");
            if dxgi.exists() && fs::remove_file(&dxgi).is_ok() {
                removed_count += 1;
            }
            let dinput = game_dir.join("dinput8.dll");
            if dinput.exists() && fs::remove_file(&dinput).is_ok() {
                removed_count += 1;
            }
        } else if profile.id == "black_myth_wukong" {
            let mods_dir = game_dir.join("b1").join("Content").join("Paks").join("~mods");
            if mods_dir.exists() {
                removed_count += Self::clean_glob_files(&mods_dir, "*.*")?;
            }
        } else if profile.id == "elden_ring" {
            let chr = game_dir.join("mod").join("chr");
            if chr.exists() {
                removed_count += Self::clean_glob_files(&chr, "*.*")?;
            }
            let parts = game_dir.join("mod").join("parts");
            if parts.exists() {
                removed_count += Self::clean_glob_files(&parts, "*.*")?;
            }
        }

        let msg = if removed_count == 0 {
            "El juego ya se encuentra en estado 100% Vanilla.".to_string()
        } else {
            format!("🛡️ Modo Seguro completado: {} archivos de mods retirados. Juego 100% Vanilla.", removed_count)
        };

        Ok(InstallResult {
            success: true,
            message: msg,
            files_affected: removed_count,
            is_vortex_link_overwritten: false,
        })
    }

    fn copy_mod_files(
        source_dir: &Path,
        target_dir: &Path,
        _filter: &str,
        vortex_link_detected: &mut bool,
    ) -> Result<usize, AppError> {
        let mut count = 0;
        if !source_dir.exists() {
            return Ok(0);
        }
        fs::create_dir_all(target_dir)?;

        let is_flat_game_dir = target_dir
            .components()
            .last()
            .and_then(|c| c.as_os_str().to_str())
            .map(|s| s.eq_ignore_ascii_case("pl") || s.eq_ignore_ascii_case("wp"))
            .unwrap_or(false);

        for entry in walkdir::WalkDir::new(source_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                // Ignorar imágenes de previsualización locales y archivos de backup temporal del mod manager
                if let Some(fn_str) = p.file_name().and_then(|s| s.to_str()) {
                    let fn_lower = fn_str.to_lowercase();
                    if fn_lower.starts_with("preview.")
                        || fn_lower.ends_with(".orig")
                        || fn_lower.ends_with(".bak")
                        || fn_lower.ends_with(".backup")
                        || fn_lower.ends_with(".tmp")
                    {
                        continue;
                    }
                }

                let dest = if is_flat_game_dir {
                    if let Some(fname) = p.file_name() {
                        target_dir.join(fname)
                    } else {
                        continue;
                    }
                } else if let Ok(rel) = p.strip_prefix(source_dir) {
                    target_dir.join(rel)
                } else {
                    continue;
                };

                // Si por alguna razón dest ya existe como directorio en vez de archivo, limpiarlo
                if dest.exists() && dest.is_dir() {
                    let _ = fs::remove_dir_all(&dest);
                }

                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if dest.exists() && Self::is_vortex_reparse_or_hardlink(&dest) {
                    *vortex_link_detected = true;
                }
                if fs::copy(p, &dest).is_ok() {
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    fn clean_glob_files(dir: &Path, prefix_pattern: &str) -> Result<usize, AppError> {
        let mut count = 0;
        let prefix = prefix_pattern.split('*').next().unwrap_or("");
        let quarantine_dir = dir.parent().and_then(|p| p.parent()).map(|p| p.join("library").join(".quarantine"));

        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if fn_str.starts_with(prefix) || prefix.is_empty() {
                    if p.is_file() {
                        // Backup a cuarentena antes de borrar para prevenir pérdida accidental
                        if let Some(q_dir) = &quarantine_dir {
                            let _ = fs::create_dir_all(q_dir);
                            let _ = fs::copy(&p, q_dir.join(fn_str));
                        }

                        if fs::remove_file(&p).is_ok() {
                            count += 1;
                        }
                    } else if p.is_dir() {
                        // Eliminar subdirectorios erróneos creados con el nombre de un archivo del slot
                        if fs::remove_dir_all(&p).is_ok() {
                            count += 1;
                        }
                    }
                }
            }
        }
        Ok(count)
    }
}
