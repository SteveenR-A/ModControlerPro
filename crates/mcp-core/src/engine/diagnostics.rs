use super::{
    adoption::AdoptionEngine, catalog::GameCatalog, extractor::Extractor, images,
    installer::ModInstaller, profiles::GameProfile,
};
#[cfg(target_os = "linux")]
use super::steam_detector::SteamDetector;
use serde::Serialize;
use std::{fs, path::Path};

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticCheck {
    pub status: String,
    pub title: String,
    pub detail: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize)]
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

    match Extractor::rar_extraction_tool() {
        Some((tool, path)) => {
            report.checks.push(DiagnosticCheck {
                status: "ok".into(),
                title: "Soporte de archivos .rar".into(),
                detail: format!("Disponible mediante {tool}: {}", path.display()),
                action: "none".into(),
            });
        }
        None => {
            report.checks.push(DiagnosticCheck {
                status: "warning".into(),
                title: "Soporte de archivos .rar".into(),
                detail: "No se encontró 7zz/7z ni unrar. Instala p7zip o unrar para importar mods en .rar.".into(),
                action: "none".into(),
            });
        }
    }

    #[cfg(target_os = "linux")]
    {
        if profile.steam_app_id.is_some() {
            match SteamDetector::find_proton_prefix(profile) {
                Some(prefix) => {
                    let version_info = prefix
                        .proton_version
                        .as_deref()
                        .map(|v| format!(" (Proton {v})"))
                        .unwrap_or_default();
                    let status = if prefix.writable { "ok" } else { "warning" };
                    let perm = if prefix.writable {
                        "con permisos de escritura"
                    } else {
                        "solo lectura — revisa permisos de compatdata"
                    };
                    report.checks.push(DiagnosticCheck {
                        status: status.into(),
                        title: "Prefix Proton (compatdata)".into(),
                        detail: format!(
                            "Detectado{version_info} ({perm}): {}",
                            prefix.drive_c_path.display()
                        ),
                        action: "settings".into(),
                    });
                }
                None => {
                    report.checks.push(DiagnosticCheck {
                        status: "warning".into(),
                        title: "Prefix Proton (compatdata)".into(),
                        detail: "No se encontró pfx/drive_c para este AppID. Inicia el juego una vez desde Steam/Proton para generarlo.".into(),
                        action: "settings".into(),
                    });
                }
            }
        }

        let portal = detect_xdg_desktop_portal();
        report.checks.push(DiagnosticCheck {
            status: if portal.available { "ok" } else { "warning" }.into(),
            title: "Portal de escritorio Linux (xdg-desktop-portal)".into(),
            detail: portal.detail,
            action: "none".into(),
        });
    }

    report
}

#[cfg(target_os = "linux")]
struct PortalStatus {
    available: bool,
    detail: String,
}

#[cfg(target_os = "linux")]
fn detect_xdg_desktop_portal() -> PortalStatus {
    let active = std::process::Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "xdg-desktop-portal"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let binary_found = [
        "/usr/lib/xdg-desktop-portal",
        "/usr/libexec/xdg-desktop-portal",
        "/usr/bin/xdg-desktop-portal",
    ]
    .iter()
    .any(|p| Path::new(p).is_file());

    let mut backends = Vec::new();
    for dir in ["/usr/share/xdg-desktop-portal/portals"] {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Some(stem) = entry
                    .path()
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(ToString::to_string)
                {
                    backends.push(stem);
                }
            }
        }
    }
    backends.sort();
    backends.dedup();

    let available = active || binary_found;
    let backend_text = if backends.is_empty() {
        "sin backends detectados en /usr/share/xdg-desktop-portal/portals".to_string()
    } else {
        format!("backends: {}", backends.join(", "))
    };
    let detail = if active {
        format!("Servicio activo ({backend_text}). Los selectores nativos funcionarán correctamente.")
    } else if binary_found {
        format!("Binario presente ({backend_text}), servicio inactivo hasta primer uso o sesión D-Bus.")
    } else {
        "No se detectó xdg-desktop-portal ni backends compatibles; el selector nativo de archivos puede fallar.".to_string()
    };

    PortalStatus { available, detail }
}
