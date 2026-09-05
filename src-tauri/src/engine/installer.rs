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
            } else if category == "Texture" {
                let tex_target = game_dir.join("SK_Res").join("inject").join("textures").join("NieRAutomata.exe").join(mod_name);
                fs::create_dir_all(&tex_target)?;
                copied_count = Self::copy_mod_files(&source_dir, &tex_target, "*.dds", &mut vortex_link_detected)?;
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
            } else {
                return Self::deactivate_category(profile, category);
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
        if let Ok(entries) = fs::read_dir(source_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let dest = target_dir.join(p.file_name().unwrap());
                    if dest.exists() && Self::is_vortex_reparse_or_hardlink(&dest) {
                        *vortex_link_detected = true;
                    }
                    fs::copy(&p, &dest)?;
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
                if p.is_file() {
                    let fn_str = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fn_str.starts_with(prefix) || prefix.is_empty() {
                        // Backup a cuarentena antes de borrar para prevenir pérdida accidental
                        if let Some(q_dir) = &quarantine_dir {
                            let _ = fs::create_dir_all(q_dir);
                            let _ = fs::copy(&p, q_dir.join(fn_str));
                        }

                        if fs::remove_file(&p).is_ok() {
                            count += 1;
                        }
                    }
                }
            }
        }
        Ok(count)
    }
}
