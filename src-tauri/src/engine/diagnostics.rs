use super::{
    adoption::AdoptionEngine, catalog::GameCatalog, images, installer::ModInstaller,
    profiles::GameProfile,
};
use serde::Serialize;
use std::{fs, path::Path};

#[derive(Debug, Serialize)]
pub struct DiagnosticCheck {
    pub status: String,
    pub title: String,
    pub detail: String,
    pub action: String,
}

#[derive(Debug, Serialize)]
pub struct DiagnosticReport {
    pub game_id: String,
    pub checks: Vec<DiagnosticCheck>,
}

pub fn diagnose(profile: &GameProfile) -> DiagnosticReport {
    let mut report = DiagnosticReport {
        game_id: profile.id.clone(),
        checks: Vec::new(),
    };
    let mut add = |ok: bool, title: &str, detail: String, action: &str| {
        report.checks.push(DiagnosticCheck {
            status: if ok { "ok" } else { "warning" }.into(),
            title: title.into(),
            detail,
            action: if ok { "none" } else { action }.into(),
        });
    };
    let game = profile.get_active_game_dir();
    let configured = !profile.game_path.trim().is_empty() && game.is_dir();
    add(
        configured,
        "Carpeta del juego",
        if configured {
            game.display().to_string()
        } else {
            "Selecciona una carpeta existente en Configuración.".into()
        },
        "path",
    );
    if configured {
        let readable = fs::read_dir(&game).is_ok();
        add(
            readable,
            "Lectura de la instalación",
            if readable {
                "Se puede leer la carpeta. La escritura se comprueba al desplegar cada mod.".into()
            } else {
                "No se puede leer la carpeta. Revisa los permisos.".into()
            },
            "path",
        );
        if let Some(exe) = &profile.direct_executable {
            let path = game.join(exe);
            add(
                path.is_file(),
                "Ejecutable",
                path.display().to_string(),
                "path",
            );
        } else if !profile.process_names.is_empty() {
            let found = walkdir::WalkDir::new(&game)
                .follow_links(false)
                .max_depth(4)
                .into_iter()
                .take(5000)
                .filter_map(Result::ok)
                .any(|entry| {
                    entry.file_type().is_file()
                        && profile.process_names.iter().any(|name| {
                            entry
                                .file_name()
                                .to_string_lossy()
                                .eq_ignore_ascii_case(name)
                        })
                });
            add(
                found,
                "Ejecutable esperado",
                if found {
                    "Se encontró un ejecutable reconocido por el perfil.".into()
                } else {
                    format!("No se encontró {} en la búsqueda limitada a cuatro niveles y 5000 entradas. Revisa la carpeta seleccionada.", profile.process_names.join(" / "))
                },
                "path",
            );
        }
    }
    let library = profile.get_library_dir();
    let writable = fs::create_dir_all(&library)
        .and_then(|_| tempfile::NamedTempFile::new_in(&library).map(|_| ()));
    add(
        writable.is_ok(),
        "Escritura de la biblioteca",
        writable
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| library.display().to_string()),
        "storage",
    );
    let path = library.join("catalog.json");
    match GameCatalog::load_or_create(&path) {
        Err(error) => {
            report.checks.push(DiagnosticCheck {
                status: "error".into(),
                title: "Catálogo ilegible".into(),
                detail: error.to_string(),
                action: "backups".into(),
            });
        }
        Ok(catalog) => {
            let mut missing = Vec::new();
            let mut invalid_images = Vec::new();
            for (category, mods) in &catalog.categories {
                for (name, item) in mods {
                    if !item.has_library_files(Path::new(&item.path)) {
                        missing.push(format!("{category}/{name}"));
                    }
                    if let Some(path) = &item.preview_image {
                        if let Err(error) = images::read(Path::new(path)) {
                            invalid_images.push(format!("{name}: {error}"));
                        }
                    }
                }
            }
            report.checks.push(DiagnosticCheck {
                status: if missing.is_empty() { "ok" } else { "warning" }.into(),
                title: "Archivos de mods".into(),
                detail: if missing.is_empty() {
                    "Todos los mods catalogados tienen sus archivos.".into()
                } else {
                    missing.join("\n")
                },
                action: if missing.is_empty() { "none" } else { "repair" }.into(),
            });
            report.checks.push(DiagnosticCheck {
                status: if invalid_images.is_empty() {
                    "ok"
                } else {
                    "warning"
                }
                .into(),
                title: "Portadas".into(),
                detail: if invalid_images.is_empty() {
                    "Las portadas asignadas se pueden decodificar.".into()
                } else {
                    invalid_images.join("\n")
                },
                action: if invalid_images.is_empty() {
                    "none"
                } else {
                    "covers"
                }
                .into(),
            });
            if configured {
                let external = AdoptionEngine::scan_untracked_mods(profile, &catalog);
                report.checks.push(DiagnosticCheck {
                    status: if external.is_empty() { "ok" } else { "warning" }.into(),
                    title: "Mods externos".into(),
                    detail: format!("{} grupos pendientes de adopción.", external.len()),
                    action: if external.is_empty() {
                        "none"
                    } else {
                        "library"
                    }
                    .into(),
                });
            }
        }
    }
    if let Err(error) = ModInstaller::ensure_game_not_running(profile) {
        report.checks.push(DiagnosticCheck {
            status: "warning".into(),
            title: "Juego en ejecución".into(),
            detail: error.to_string(),
            action: "none".into(),
        });
    }
    report
}
