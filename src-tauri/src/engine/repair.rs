use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::engine::catalog::{GameCatalog, ModItem};
use crate::engine::detector::{FileMapping, ModDetector};
use crate::engine::extractor::Extractor;
use crate::engine::profiles::GameProfile;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModRepairResult {
    pub mod_name: String,
    pub category: String,
    pub success: bool,
    pub message: String,
    pub recovered_from: String, // "relocated", "source_archive", "game_dir", "none"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRepairSummary {
    pub game_id: String,
    pub total_orphans: usize,
    pub repaired_count: usize,
    pub failed_count: usize,
    pub results: Vec<ModRepairResult>,
}

pub struct ModRepairEngine;

impl ModRepairEngine {
    /// Repara un mod específico huérfano intentando las 3 estrategias universales
    pub fn repair_single_mod(
        profile: &GameProfile,
        catalog: &mut GameCatalog,
        cat_path: &Path,
        category: &str,
        mod_name: &str,
    ) -> Result<ModRepairResult, AppError> {
        let mod_item = catalog
            .categories
            .get_mut(category)
            .and_then(|m| m.get_mut(mod_name))
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Mod [{}] '{}' no encontrado en el catálogo de {}",
                    category, mod_name, profile.name
                ))
            })?;

        if !mod_item.is_orphaned && mod_item.has_library_files(Path::new(&mod_item.path)) {
            return Ok(ModRepairResult {
                mod_name: mod_item.name.clone(),
                category: mod_item.category.clone(),
                success: true,
                message: "El mod ya tiene archivos válidos en disco.".to_string(),
                recovered_from: "relocated".to_string(),
            });
        }
        mod_item.is_orphaned = true;

        let result = Self::attempt_repair_item(profile, mod_item);

        if result.success {
            catalog.save(cat_path)?;
        }

        Ok(result)
    }

    /// Repara todos los mods huérfanos de un juego
    pub fn repair_game(
        profile: &GameProfile,
        catalog: &mut GameCatalog,
        cat_path: &Path,
    ) -> Result<GameRepairSummary, AppError> {
        let mut results = Vec::new();
        let mut total_orphans = 0;
        let mut repaired_count = 0;
        let mut failed_count = 0;

        for (_cat_name, mods) in catalog.categories.iter_mut() {
            for (_name, item) in mods.iter_mut() {
                let is_orphan = item.is_orphaned || !item.has_library_files(Path::new(&item.path));
                if is_orphan {
                    item.is_orphaned = true;
                    total_orphans += 1;
                    let res = Self::attempt_repair_item(profile, item);
                    if res.success {
                        repaired_count += 1;
                    } else {
                        failed_count += 1;
                    }
                    results.push(res);
                }
            }
        }

        if repaired_count > 0 {
            catalog.save(cat_path)?;
        }

        Ok(GameRepairSummary {
            game_id: profile.id.clone(),
            total_orphans,
            repaired_count,
            failed_count,
            results,
        })
    }

    /// Intenta recuperar un ModItem usando las 3 estrategias universales
    fn attempt_repair_item(profile: &GameProfile, item: &mut ModItem) -> ModRepairResult {
        let lib_dir = profile.get_library_dir();
        let target_mod_dir = lib_dir.join(&item.category).join(&item.name);

        // -------------------------------------------------------------
        // ESTRATEGIA 1: Reubicación / Detección de ruta existente en disco
        // -------------------------------------------------------------
        let candidates = [target_mod_dir.clone(), lib_dir.join(&item.name)];

        for cand in &candidates {
            if item.has_library_files(cand) {
                if let Ok(entries) = fs::read_dir(cand) {
                    if entries.flatten().count() > 0 {
                        item.path = cand.to_string_lossy().to_string();
                        item.is_orphaned = false;
                        item.size_bytes = GameCatalog::calculate_dir_size(cand);
                        if item.preview_image.is_none() && !item.preview_hidden {
                            item.preview_image = GameCatalog::detect_preview_image(cand);
                        }
                        return ModRepairResult {
                            mod_name: item.name.clone(),
                            category: item.category.clone(),
                            success: true,
                            message: format!(
                                "Ruta reubicada exitosamente en biblioteca: {}",
                                cand.display()
                            ),
                            recovered_from: "relocated".to_string(),
                        };
                    }
                }
            }
        }

        // -------------------------------------------------------------
        // ESTRATEGIA 2: Re-extracción desde Archivo Fuente (Vortex / Local)
        // -------------------------------------------------------------
        if let Some(archive_path) = Self::find_source_archive(profile, item) {
            match Self::extract_and_restore_mod(profile, item, &archive_path, &target_mod_dir) {
                Ok(msg) => {
                    item.path = target_mod_dir.to_string_lossy().to_string();
                    item.is_orphaned = false;
                    item.source_archive = Some(archive_path.to_string_lossy().to_string());
                    item.size_bytes = GameCatalog::calculate_dir_size(&target_mod_dir);
                    item.preview_image = if item.preview_hidden {
                        None
                    } else {
                        GameCatalog::detect_preview_image(&target_mod_dir)
                    };

                    return ModRepairResult {
                        mod_name: item.name.clone(),
                        category: item.category.clone(),
                        success: true,
                        message: msg,
                        recovered_from: "source_archive".to_string(),
                    };
                }
                Err(err) => {
                    // Si falla la extracción, continuamos a estrategia 3
                    eprintln!(
                        "Error re-extrayendo mod '{}' desde {}: {}",
                        item.name,
                        archive_path.display(),
                        err
                    );
                }
            }
        }

        // -------------------------------------------------------------
        // ESTRATEGIA 3: Rescate desde los archivos activos del juego
        // -------------------------------------------------------------
        if let Some(rescue_msg) = Self::rescue_from_game_dir(profile, item, &target_mod_dir) {
            item.path = target_mod_dir.to_string_lossy().to_string();
            item.is_orphaned = false;
            item.is_adopted = true;
            item.size_bytes = GameCatalog::calculate_dir_size(&target_mod_dir);
            item.preview_image = if item.preview_hidden {
                None
            } else {
                GameCatalog::detect_preview_image(&target_mod_dir)
            };

            return ModRepairResult {
                mod_name: item.name.clone(),
                category: item.category.clone(),
                success: true,
                message: rescue_msg,
                recovered_from: "game_dir".to_string(),
            };
        }

        // Si ninguna estrategia funcionó
        ModRepairResult {
            mod_name: item.name.clone(),
            category: item.category.clone(),
            success: false,
            message:
                "No se encontró el archivo fuente (.zip/.rar/.7z) ni archivos activos en el juego."
                    .to_string(),
            recovered_from: "none".to_string(),
        }
    }

    /// Busca de forma resiliente el archivo comprimido del mod
    pub fn find_source_archive(profile: &GameProfile, item: &ModItem) -> Option<PathBuf> {
        // 1. Ruta exacta almacenada en el mod
        if let Some(ref src) = item.source_archive {
            let p = Path::new(src);
            if p.is_file() {
                return Some(p.to_path_buf());
            }

            // 2. Si no existe la ruta exacta, buscar por nombre de archivo en vortex_downloads
            if let Some(ref v_downloads) = profile.vortex_downloads {
                let v_path = Path::new(v_downloads);
                if v_path.is_dir() {
                    if let Some(file_name) = p.file_name() {
                        let cand = v_path.join(file_name);
                        if cand.is_file() {
                            return Some(cand);
                        }
                    }
                }
            }
        }

        // 3. Búsqueda por coincidencia de nombre en vortex_downloads
        if let Some(ref v_downloads) = profile.vortex_downloads {
            let v_path = Path::new(v_downloads);
            if v_path.is_dir() {
                if let Ok(entries) = fs::read_dir(v_path) {
                    let clean_target = item.name.to_lowercase();
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() {
                            let stem = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            let clean_stem = ModDetector::clean_mod_name(&stem).to_lowercase();
                            if clean_stem.contains(&clean_target)
                                || clean_target.contains(&clean_stem)
                            {
                                return Some(path);
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Descomprime y restaura el mod a su directorio de biblioteca
    fn extract_and_restore_mod(
        profile: &GameProfile,
        item: &mut ModItem,
        archive_path: &Path,
        dest_dir: &Path,
    ) -> Result<String, AppError> {
        let entries = Extractor::list_archive_entries(archive_path)?;
        let mut mappings: Vec<FileMapping> = Vec::new();
        let expected: std::collections::BTreeSet<_> = item.library_files().cloned().collect();

        for file in &expected {
            let relative = super::storage::relative_path(file)?
                .to_string_lossy()
                .replace('\\', "/");
            let lower = relative.to_lowercase();
            let matching: Vec<_> = entries
                .iter()
                .filter(|entry| {
                    let entry = entry.replace('\\', "/").to_lowercase();
                    entry == lower || entry.ends_with(&format!("/{lower}"))
                })
                .collect();
            // A flat catalog may refer to a file inside an archive wrapper folder.
            // Multiple matches are ambiguous: never choose a variant arbitrarily.
            if matching.len() != 1 {
                return Err(AppError::Archive(format!(
                    "No se puede recuperar de forma inequívoca el archivo {file}"
                )));
            }
            mappings.push(FileMapping {
                internal_path: matching[0].replace('\\', "/"),
                target_relative_path: relative.clone(),
                file_name: Path::new(&relative)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            });
        }

        if expected.is_empty() {
            let proposal =
                ModDetector::analyze_entries(&entries, profile, &archive_path.to_string_lossy());
            mappings = proposal.file_mappings;
        }

        // Preview images are optional and must never be the only recovered payload.
        if mappings.is_empty()
            || mappings
                .iter()
                .all(|mapping| mapping.file_name.to_lowercase().starts_with("preview."))
        {
            return Err(AppError::Archive(
                "No hay archivos del mod para recuperar".into(),
            ));
        }
        for entry in &entries {
            let normalized = entry.replace('\\', "/");
            let filename = normalized.rsplit('/').next().unwrap_or("");
            let lower = filename.to_lowercase();
            if lower.starts_with("preview.")
                && !mappings
                    .iter()
                    .any(|m| m.file_name.eq_ignore_ascii_case(filename))
            {
                mappings.push(FileMapping {
                    internal_path: normalized.clone(),
                    target_relative_path: filename.into(),
                    file_name: filename.into(),
                });
            }
        }

        let extracted = if expected.is_empty() {
            Extractor::extract_archive(archive_path, dest_dir, &mappings)?
        } else {
            Extractor::extract_archive_preserving_paths(archive_path, dest_dir, &mappings)?
        };

        // Actualizar lista de archivos si estaba vacía
        if expected.is_empty() {
            item.files = extracted
                .iter()
                .filter_map(|p| {
                    p.strip_prefix(dest_dir)
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                })
                .filter(|name| {
                    let l = name.to_lowercase();
                    !l.rsplit('/').next().unwrap_or("").starts_with("preview.")
                })
                .collect();
        }

        Ok(format!(
            "Restaurado exitosamente desde archivo fuente ({} archivos extraídos).",
            extracted.len()
        ))
    }

    /// Rescata archivos directamente desde la carpeta del juego si el mod estaba activo
    fn rescue_from_game_dir(
        profile: &GameProfile,
        item: &mut ModItem,
        dest_dir: &Path,
    ) -> Option<String> {
        let game_dir = profile.get_active_game_dir();
        if !game_dir.is_dir() || item.files.is_empty() {
            return None;
        }

        let cat_info = profile.categories.iter().find(|c| c.id == item.category);
        let target_sub = cat_info.map(|c| c.target_dir.as_str()).unwrap_or("");
        let search_dir = if target_sub.is_empty() {
            game_dir.clone()
        } else {
            game_dir.join(target_sub)
        };

        if !search_dir.is_dir() {
            return None;
        }

        let files: std::collections::BTreeSet<_> = item.library_files().cloned().collect();
        if files.is_empty() {
            return None;
        }
        fs::create_dir_all(profile.get_library_dir()).ok()?;
        let staging = tempfile::tempdir_in(profile.get_library_dir()).ok()?;
        for file in &files {
            let source = super::storage::checked_join(&search_dir, file).ok()?;
            let staged = super::storage::checked_join(staging.path(), file).ok()?;
            if !source.is_file() {
                return None;
            }
            super::storage::atomic_copy(&source, &staged).ok()?;
        }
        for file in &files {
            let source = super::storage::checked_join(staging.path(), file).ok()?;
            let target = super::storage::checked_join(dest_dir, file).ok()?;
            super::storage::atomic_copy(&source, &target).ok()?;
        }

        for preview in ["preview.png", "preview.webp", "preview.jpg"] {
            let source = super::storage::checked_join(&search_dir, preview).ok()?;
            if source.is_file() {
                let target = super::storage::checked_join(dest_dir, preview).ok()?;
                let _ = super::storage::atomic_copy(&source, &target);
                break;
            }
        }
        Some(format!(
            "Archivos rescatados y adoptados desde la carpeta activa del juego ({} archivos).",
            files.len()
        ))
    }
}
