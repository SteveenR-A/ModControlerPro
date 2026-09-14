use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use super::catalog::{GameCatalog, ModItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub success: bool,
    pub message: String,
    pub total_mods_imported: usize,
    pub orphaned_count: usize,
    pub categories_imported: Vec<String>,
}

pub struct PythonMigration;

impl PythonMigration {
    pub fn default_python_dir() -> PathBuf {
        PathBuf::from("C:\\Documentos\\ModControler")
    }

    pub fn can_migrate() -> bool {
        let dir = Self::default_python_dir();
        let cat = dir.join("library").join("catalog.json");
        cat.exists()
    }

    pub fn migrate_into_catalog(
        python_dir: &Path,
        dest_catalog: &mut GameCatalog,
    ) -> Result<MigrationReport, crate::error::AppError> {
        let catalog_path = python_dir.join("library").join("catalog.json");
        if !catalog_path.exists() {
            return Err(crate::error::AppError::NotFound(format!(
                "No se encontró el catálogo de Python en: {}",
                catalog_path.display()
            )));
        }

        let content = fs::read_to_string(&catalog_path)?;
        let raw_data: std::collections::HashMap<String, std::collections::HashMap<String, serde_json::Value>> =
            serde_json::from_str(&content)?;

        let mut total_imported = 0;
        let mut orphaned = 0;
        let mut categories_list = Vec::new();

        for (category, mods) in raw_data {
            categories_list.push(category.clone());
            for (mod_name, val) in mods {
                let files: Vec<String> = val
                    .get("files")
                    .and_then(|f| f.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default();

                let path_str = val.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string();
                let source = val.get("source_archive").and_then(|s| s.as_str()).map(String::from);

                let p = PathBuf::from(&path_str);
                let is_orphaned = !p.exists();
                if is_orphaned {
                    orphaned += 1;
                }

                let size_bytes = if p.exists() {
                    fs::metadata(&p).map(|m| m.len()).unwrap_or(0)
                } else {
                    0
                };

                let preview_image = GameCatalog::detect_preview_image(&p);
                dest_catalog.add_or_update(ModItem {
                    name: mod_name,
                    category: category.clone(),
                    files,
                    source_archive: source,
                    path: path_str,
                    is_active: false,
                    is_orphaned,
                    size_bytes,
                    is_adopted: false,
                    quarantine_path: None,
                    preview_image,
                    ..Default::default()
                });
                total_imported += 1;
            }
        }

        Ok(MigrationReport {
            success: true,
            message: format!(
                "Migración completada con éxito: {} mods importados ({} huérfanos detectados).",
                total_imported, orphaned
            ),
            total_mods_imported: total_imported,
            orphaned_count: orphaned,
            categories_imported: categories_list,
        })
    }
}
