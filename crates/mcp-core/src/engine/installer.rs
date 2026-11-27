use super::{
    catalog::{GameCatalog, ModItem},
    profiles::GameProfile,
    storage::{
        atomic_copy, atomic_deploy, atomic_write, checked_join, checked_join_case_insensitive,
        glob_matches, relative_path,
    },
};
use crate::error::AppError;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub success: bool,
    pub message: String,
    pub files_affected: usize,
    pub is_vortex_link_overwritten: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActivationFile {
    pub path: String,
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActivationPreview {
    pub files: Vec<ActivationFile>,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Deployment {
    category: String,
    mod_name: String,
    hash: String,
    original: Option<String>,
}
type Deployments = BTreeMap<String, Deployment>;
type Changes = BTreeMap<String, Option<PathBuf>>;
pub struct ModInstaller;

impl ModInstaller {
    /// Read-only preview. Activation repeats all checks under the catalog lock.
    pub fn preview_activation(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        name: &str,
    ) -> Result<ActivationPreview, AppError> {
        Self::preview_activation_with_cache(profile, catalog, category, name, None, false)
    }

    pub fn preview_activation_with_cache(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        name: &str,
        cache: Option<&super::hash_cache::HashCache>,
        skip_process_check: bool,
    ) -> Result<ActivationPreview, AppError> {
        if !skip_process_check {
            Self::ensure_game_not_running(profile)?;
        }
        let item = catalog
            .categories
            .get(category)
            .and_then(|m| m.get(name))
            .ok_or_else(|| AppError::NotFound(format!("Mod {name} no encontrado")))?;
        let plan = Self::plan(profile, item)?;
        let deployments = Self::load_deployments(profile)?;
        let slot = profile
            .categories
            .iter()
            .any(|c| c.id == category && c.slot_based);
        let mut files = Vec::new();
        for (relative, source) in &plan {
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), relative)?;
            let (action, detail) = if let Some(old) = deployments.get(relative) {
                if old.category != category || (!slot && old.mod_name != name) {
                    (
                        "blocked",
                        format!("Pertenece a {}. Desactívalo primero.", old.mod_name),
                    )
                } else if target.is_file() && Self::hash_with_cache(&target, cache)? != old.hash {
                    (
                        "blocked",
                        "Archivo modificado fuera de la aplicación; se conservará.".into(),
                    )
                } else {
                    (
                        "replace",
                        format!("Sustituirá el archivo gestionado de {}.", old.mod_name),
                    )
                }
            } else if target.is_file() {
                let same = Self::hash_with_cache(&target, cache)? == Self::hash_with_cache(source, cache)?;
                let config = target
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("ReShade.ini"))
                    || category == "Config";
                if (!same || !Self::temporary_target(relative)) && !config {
                    (
                        "blocked",
                        "Archivo externo sin propiedad registrada; se conservará.".into(),
                    )
                } else if config {
                    (
                        "backup",
                        "Se respaldará la configuración existente antes de reemplazarla.".into(),
                    )
                } else {
                    ("adopt", "El archivo existente coincide con el mod.".into())
                }
            } else {
                ("create", "Se creará un archivo del mod.".into())
            };
            files.push(ActivationFile {
                path: relative.clone(),
                action: action.into(),
                detail,
            });
        }
        // Slot replacement can also remove files absent from the incoming mod.
        for (relative, old) in &deployments {
            if old.category == category
                && (slot || old.mod_name == name)
                && !plan.contains_key(relative)
            {
                let mut changes = Changes::new();
                let result = Self::removal_with_cache(profile, relative, old, &mut changes, cache);
                files.push(ActivationFile { path: relative.clone(), action: if result.is_ok() { "remove" } else { "blocked" }.into(), detail: result.err().map(|e| e.to_string()).unwrap_or_else(|| format!("Se retirará el archivo gestionado de {} y se recuperará su respaldo si existe.", old.mod_name)) });
            }
        }
        Ok(ActivationPreview {
            blocked: files.iter().any(|f| f.action == "blocked"),
            files,
        })
    }
    pub fn ensure_game_not_running(profile: &GameProfile) -> Result<(), AppError> {
        let mut sys = System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All);
        if sys.processes().values().any(|p| {
            profile
                .process_names
                .iter()
                .any(|n| p.name().to_string_lossy().eq_ignore_ascii_case(n))
        }) {
            return Err(AppError::GameRunning(profile.name.clone()));
        }
        Ok(())
    }

    pub fn is_vortex_reparse_or_hardlink(path: &Path) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            return fs::symlink_metadata(path)
                .map(|m| m.file_attributes() & 0x400 != 0)
                .unwrap_or(false);
        }
        #[cfg(not(windows))]
        fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }

    fn manifest_path(profile: &GameProfile) -> Result<PathBuf, AppError> {
        let game = profile.get_active_game_dir().canonicalize()?;
        let key = format!(
            "{:x}",
            Md5::digest(game.to_string_lossy().to_lowercase().as_bytes())
        );
        Ok(profile
            .get_library_dir()
            .join("deployments")
            .join(format!("{key}.json")))
    }

    fn load_deployments(profile: &GameProfile) -> Result<Deployments, AppError> {
        match fs::read(Self::manifest_path(profile)?) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn has_deployment(
        profile: &GameProfile,
        category: &str,
        mod_name: &str,
    ) -> Result<bool, AppError> {
        if !profile.get_active_game_dir().exists() {
            return Ok(false);
        }
        Ok(Self::load_deployments(profile)?
            .values()
            .any(|d| d.category == category && d.mod_name == mod_name))
    }

    pub fn register_adopted(profile: &GameProfile, item: &ModItem) -> Result<(), AppError> {
        let mut deployments = Self::load_deployments(profile)?;
        for (relative, source) in Self::plan(profile, item)? {
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), &relative)?;
            if !Self::allowed_reset(profile, &relative) || !target.is_file() {
                continue;
            }
            let hash = Self::hash(&source)?;
            if Self::hash(&target)? != hash {
                return Err(AppError::Custom(format!(
                    "El archivo {relative} cambió durante la adopción"
                )));
            }
            if let Some(owner) = deployments.get(&relative) {
                if owner.category != item.category || owner.mod_name != item.name {
                    return Err(AppError::Custom(format!(
                        "El archivo {relative} ya pertenece a otro mod"
                    )));
                }
            } else {
                deployments.insert(
                    relative,
                    Deployment {
                        category: item.category.clone(),
                        mod_name: item.name.clone(),
                        hash,
                        original: None,
                    },
                );
            }
        }
        atomic_write(
            &Self::manifest_path(profile)?,
            &serde_json::to_vec_pretty(&deployments)?,
        )?;
        Ok(())
    }

    pub fn rename_deployment(
        profile: &GameProfile,
        category: &str,
        old_name: &str,
        new_name: &str,
    ) -> Result<(), AppError> {
        if !profile.get_active_game_dir().exists() {
            return Ok(());
        }
        let mut deployments = Self::load_deployments(profile)?;
        for d in deployments
            .values_mut()
            .filter(|d| d.category == category && d.mod_name == old_name)
        {
            d.mod_name = new_name.into();
        }
        atomic_write(
            &Self::manifest_path(profile)?,
            &serde_json::to_vec_pretty(&deployments)?,
        )?;
        Ok(())
    }

    pub fn relocate_proxy(
        profile: &GameProfile,
        source: &Path,
        target: &Path,
    ) -> Result<(), AppError> {
        Self::ensure_game_not_running(profile)?;
        if target.exists() {
            return Err(AppError::Custom(format!(
                "El destino {} ya existe; se conservan ambas DLLs.",
                target.display()
            )));
        }
        let game = profile.get_active_game_dir();
        let relative = |p: &Path| {
            p.strip_prefix(&game)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .map_err(|e| AppError::Custom(e.to_string()))
        };
        let from = relative(source)?;
        let to = relative(target)?;
        checked_join(&game, &from)?;
        checked_join(&game, &to)?;
        let mut deployments = Self::load_deployments(profile)?;
        if let Some(d) = deployments.remove(&from) {
            if Self::hash(source)? != d.hash {
                return Err(AppError::Custom(
                    "La DLL cambió fuera de la aplicación".into(),
                ));
            }
            deployments.insert(to, d);
        }
        fs::rename(source, target)?;
        if let Err(error) = atomic_write(
            &Self::manifest_path(profile)?,
            &serde_json::to_vec_pretty(&deployments)?,
        ) {
            fs::rename(target, source)?;
            return Err(error.into());
        }
        Ok(())
    }

    pub fn reconcile_deployments(
        profile: &GameProfile,
        catalog: &mut GameCatalog,
        cache: &super::hash_cache::HashCache,
    ) {
        let Ok(deployments) = Self::load_deployments(profile) else {
            return;
        };
        for mods in catalog.categories.values_mut() {
            for item in mods.values_mut() {
                let owned: Vec<_> = deployments
                    .iter()
                    .filter(|(_, d)| d.category == item.category && d.mod_name == item.name)
                    .collect();
                if owned.is_empty() {
                    continue;
                }
                let matching = |r: &str, d: &Deployment| {
                    checked_join_case_insensitive(&profile.get_active_game_dir(), r)
                        .ok()
                        .and_then(|(p, _)| cache.get_hash(&p))
                        .is_some_and(|h| h == d.hash)
                };
                item.is_active = owned.iter().all(|(r, d)| matching(r, d));
                for component in &mut item.components {
                    let files: Vec<_> = owned
                        .iter()
                        .filter(|(r, _)| {
                            let r_low = r.replace('\\', "/").to_lowercase();
                            component.files.iter().any(|f| {
                                let f_low = f.replace('\\', "/").to_lowercase();
                                r_low == f_low
                                    || r_low.ends_with(&format!("/{f_low}"))
                                    || Path::new(f).file_name() == Path::new(r).file_name()
                            })
                        })
                        .collect();
                    component.is_active =
                        !files.is_empty() && files.iter().all(|(r, d)| matching(r, d));
                }
            }
        }
    }

    fn hash_with_cache(
        path: &Path,
        cache: Option<&super::hash_cache::HashCache>,
    ) -> Result<String, AppError> {
        if let Some(c) = cache {
            if let Some(h) = c.get_hash(path) {
                return Ok(h);
            }
        }
        Self::hash(path)
    }

    fn hash(path: &Path) -> Result<String, AppError> {
        use std::io::Read;
        let mut reader = fs::File::open(path)?;
        let mut digest = Md5::new();
        let mut buffer = [0u8; 65536];
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
        }
        Ok(format!("{:x}", digest.finalize()))
    }

    fn protected(profile: &GameProfile, relative: &str) -> bool {
        let name = Path::new(relative)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if name.ends_with(".cpk")
            || name.ends_with(".vanilla_backup")
            || (name.ends_with(".exe") && name != "texmod.exe")
        {
            return true;
        }
        if profile
            .process_names
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&name))
        {
            return true;
        }
        if [
            "kernel32.dll",
            "user32.dll",
            "ntdll.dll",
            "steam_api.dll",
            "steam_api64.dll",
            "gameassembly.dll",
            "unityplayer.dll",
            "turbojpeg.dll",
            "crs-client.dll",
            "d3d12core.dll",
            "d3dcompiler_47.dll",
            "d3dcompiler_43.dll",
            "tbb.dll",
            "tbbmalloc.dll",
            "openimagedenoise.dll",
            "embree3.dll",
            "embree4.dll",
            "dstorage.dll",
            "dstoragecore.dll",
            "crashpad_handler.exe",
        ]
        .contains(&name.as_str())
        {
            return true;
        }
        const PROTECTED_DLL_PREFIXES: &[&str] = &[
            "eossdk",
            "amd_fidelityfx",
            "amd_ags",
            "nvngx",
            "sl.",
            "libxess",
            "xess",
            "oo2core_",
            "fmod",
            "wwise",
            "xaudio",
            "gfsdk",
            "libssl",
            "libcrypto",
            "msvcp140",
            "vcruntime140",
            "api-ms-win-",
            "d3dcompiler_",
            "sentry",
            "crashpad",
            "gameoverlayrenderer",
            "steamclient",
            "tier0",
            "vstdlib",
            "bink2",
        ];
        if name.ends_with(".dll") && PROTECTED_DLL_PREFIXES.iter().any(|p| name.starts_with(p)) {
            return true;
        }
        name.ends_with(".pak")
            && !relative
                .to_lowercase()
                .split('/')
                .any(|s| s == "~mods" || s == "mods" || s == "mod" || s == "logicmods")
    }

    fn allowed_reset(profile: &GameProfile, relative: &str) -> bool {
        !Self::protected(profile, relative)
            && profile
                .safe_reset_targets
                .iter()
                .any(|p| glob_matches(p, relative))
    }

    fn temporary_target(relative: &str) -> bool {
        let relative = relative.to_lowercase();
        relative.starts_with("data/pl/")
            || relative.starts_with("data/wp/")
            || relative.starts_with("data/chr/")
            || relative.starts_with("sk_res/inject/textures/")
            || relative.ends_with(".tpf")
            || relative.ends_with(".def")
            || relative
                .split('/')
                .any(|part| part == "mods" || part == "~mods" || part == "mod" || part == "logicmods")
    }

    /// Variants overlay common files; unselected variant directories are never deployed.
    fn source_files(item: &ModItem) -> Result<BTreeMap<String, PathBuf>, AppError> {
        let root = Path::new(&item.path);
        let selected = item
            .active_variant_id
            .as_ref()
            .and_then(|id| item.variants.iter().find(|v| &v.id == id));
        if item.active_variant_id.is_some() && selected.is_none() {
            return Err(AppError::Custom(
                "La variante seleccionada no existe".into(),
            ));
        }
        let mut files = BTreeMap::new();
        for entry in walkdir::WalkDir::new(root).into_iter() {
            let entry = entry.map_err(|e| AppError::Custom(e.to_string()))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .map_err(|e| AppError::Custom(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("preview.")
                || name.starts_with("preview_")
                || name.starts_with("gallery_")
                || [".bak", ".orig", ".backup", ".tmp"]
                    .iter()
                    .any(|x| name.ends_with(x))
            {
                continue;
            }
            if item.preview_images.iter().any(|img| {
                let img_norm = img.replace('\\', "/");
                img_norm == rel || img_norm.ends_with(&format!("/{rel}"))
            }) {
                continue;
            }
            if item
                .variants
                .iter()
                .any(|v| rel.starts_with(&format!("{}/", v.name)))
            {
                continue;
            }
            if !item.files.is_empty()
                && !item.files.iter().any(|f| {
                    f.replace('\\', "/") == rel
                        || Path::new(f).file_name() == Some(entry.file_name())
                })
            {
                continue;
            }
            checked_join(root, &rel)?;
            files.insert(rel, entry.path().to_path_buf());
        }
        if let Some(variant) = selected {
            let variant_root = checked_join(root, &variant.name)?;
            if !variant_root.is_dir() {
                return Err(AppError::NotFound(format!(
                    "Faltan los archivos de la variante {}. Reimporta el mod.",
                    variant.name
                )));
            }
            for entry in walkdir::WalkDir::new(&variant_root).into_iter() {
                let entry = entry.map_err(|e| AppError::Custom(e.to_string()))?;
                if entry.file_type().is_file() {
                    let rel = entry
                        .path()
                        .strip_prefix(&variant_root)
                        .map_err(|e| AppError::Custom(e.to_string()))?
                        .to_string_lossy()
                        .replace('\\', "/");
                    checked_join(&variant_root, &rel)?;
                    files.insert(rel, entry.path().to_path_buf());
                }
            }
        }
        Ok(files)
    }

    fn plan(profile: &GameProfile, item: &ModItem) -> Result<BTreeMap<String, PathBuf>, AppError> {
        let mut plan = BTreeMap::new();
        for (relative, source) in Self::source_files(item)? {
            let name = source.file_name().unwrap_or_default().to_string_lossy();
            let rel_norm = relative.replace('\\', "/");
            if matches!(profile.engine, super::profiles::GameEngineKind::Unreal) {
                let name_low = name.to_lowercase();
                if name_low.ends_with(".png")
                    || name_low.ends_with(".jpg")
                    || name_low.ends_with(".jpeg")
                    || name_low.ends_with(".webp")
                    || name_low.ends_with(".bmp")
                {
                    continue;
                }
            }
            let component = item
                .components
                .iter()
                .find(|c| {
                    c.files
                        .iter()
                        .any(|f| f.replace('\\', "/").eq_ignore_ascii_case(&rel_norm))
                })
                .or_else(|| {
                    item.components.iter().find(|c| {
                        c.files
                            .iter()
                            .any(|f| Path::new(f).file_name() == source.file_name())
                    })
                });
            if component.is_some_and(|c| !c.is_active) {
                continue;
            }
            let category = component
                .map(|c| c.category.as_str())
                .unwrap_or(&item.category);
            let cat = profile
                .categories
                .iter()
                .find(|c| c.id == category)
                .ok_or_else(|| AppError::Custom(format!("Categoría inválida: {category}")))?;
            let shader_asset =
                category == "ReShade" && relative.to_lowercase().starts_with("reshade-shaders/");
            if !shader_asset
                && !cat
                    .file_patterns
                    .iter()
                    .any(|p| glob_matches(p, &relative) || glob_matches(p, &name))
            {
                continue;
            }
            let target = if category == "Texture" {
                format!("{}/{}/{}", cat.target_dir, item.name, relative)
            } else if category == "ReShade" && name.to_lowercase().ends_with(".fx") {
                format!("{}/reshade-shaders/Shaders/{name}", cat.target_dir)
            } else {
                format!("{}/{}", cat.target_dir, relative)
            };
            let target = target.trim_start_matches('/').replace('\\', "/");
            relative_path(&target)?;
            let (_, target) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), &target)?;
            if Self::protected(profile, &target) {
                return Err(AppError::Custom(format!(
                    "Archivo base protegido: {target}. Este mod requiere una herramienta externa."
                )));
            }
            if plan.insert(target.clone(), source).is_some() {
                return Err(AppError::Custom(format!("Destino duplicado: {target}")));
            }
        }
        if plan.is_empty() {
            return Err(AppError::Custom(
                "No hay archivos compatibles para desplegar".into(),
            ));
        }
        Ok(plan)
    }

    fn removal_with_cache(
        profile: &GameProfile,
        relative: &str,
        d: &Deployment,
        changes: &mut Changes,
        cache: Option<&super::hash_cache::HashCache>,
    ) -> Result<(), AppError> {
        if Self::protected(profile, relative) {
            return Ok(());
        }
        let (target, _) =
            checked_join_case_insensitive(&profile.get_active_game_dir(), relative)?;
        if !target.exists() {
            return Ok(());
        }
        if !target.is_file() || Self::hash_with_cache(&target, cache)? != d.hash {
            return Err(AppError::Custom(format!("El archivo {relative} cambió fuera de la aplicación; se conserva para evitar pérdida de datos.")));
        }
        changes.insert(relative.into(), d.original.as_ref().map(PathBuf::from));
        Ok(())
    }

    /// Snapshot the whole batch before modifying anything; restore it on failure.
    fn apply(
        profile: &GameProfile,
        changes: &Changes,
        deployments: &Deployments,
    ) -> Result<(), AppError> {
        let game = profile.get_active_game_dir();
        let quarantine = profile.get_library_dir().join(".quarantine");
        fs::create_dir_all(&quarantine)?;
        let backup = tempfile::Builder::new()
            .prefix("transaction-")
            .tempdir_in(&quarantine)?;
        let mut snapshots = Vec::new();
        for (relative, source) in changes {
            let (target, _) = checked_join_case_insensitive(&game, relative)?;
            if target.is_dir() {
                return Err(AppError::Custom(format!(
                    "El destino {} es una carpeta; se conserva sin borrarla.",
                    target.display()
                )));
            }
            if let Some(source) = source {
                fs::File::open(source)?;
            }
            let old = if target.exists() {
                let path = backup.path().join(snapshots.len().to_string());
                fs::copy(&target, &path)?;
                Some(path)
            } else {
                None
            };
            snapshots.push((target, old));
        }
        let index: Vec<_> = snapshots
            .iter()
            .filter_map(|(p, old)| {
                old.as_ref().map(|b| {
                    (
                        p.to_string_lossy().to_string(),
                        b.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                    )
                })
            })
            .collect();
        atomic_write(
            &backup.path().join("index.json"),
            &serde_json::to_vec_pretty(&index)?,
        )?;
        let result = (|| -> Result<(), AppError> {
            for (relative, source) in changes {
                let (target, _) = checked_join_case_insensitive(&game, relative)?;
                if let Some(source) = source {
                    atomic_deploy(source, &target)?;
                } else if target.exists() {
                    fs::remove_file(&target)?;
                }
            }
            atomic_write(
                &Self::manifest_path(profile)?,
                &serde_json::to_vec_pretty(deployments)?,
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            let mut rollback_errors = Vec::new();
            for (target, original) in snapshots.iter().rev() {
                let restored = if let Some(original) = original {
                    atomic_copy(original, target)
                } else if target.exists() {
                    fs::remove_file(target)
                } else {
                    Ok(())
                };
                if let Err(e) = restored {
                    rollback_errors.push(e.to_string());
                }
            }
            if !rollback_errors.is_empty() {
                let recovery = backup.keep();
                return Err(AppError::Custom(format!(
                    "{error}. Recuperación pendiente en {}: {}",
                    recovery.display(),
                    rollback_errors.join(", ")
                )));
            }
            return Err(error);
        }
        Ok(())
    }

    fn original_backup(profile: &GameProfile, target: &Path) -> Result<Option<String>, AppError> {
        if !target.is_file() {
            return Ok(None);
        }
        let dir = profile.get_library_dir().join("backups");
        fs::create_dir_all(&dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        fs::copy(target, file.path())?;
        Ok(Some(
            file.keep()
                .map_err(|e| AppError::Io(e.error))?
                .1
                .to_string_lossy()
                .to_string(),
        ))
    }

    pub fn activate_mod(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        Self::activate_mod_with_cache(profile, catalog, category, mod_name, None, false)
    }

    pub fn activate_mod_with_cache(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
        cache: Option<&super::hash_cache::HashCache>,
        skip_process_check: bool,
    ) -> Result<InstallResult, AppError> {
        if !skip_process_check {
            Self::ensure_game_not_running(profile)?;
        }
        let item = catalog
            .categories
            .get(category)
            .and_then(|m| m.get(mod_name))
            .ok_or_else(|| AppError::NotFound(format!("Mod {mod_name} no encontrado")))?;
        let plan = Self::plan(profile, item)?;
        let original_deployments = Self::load_deployments(profile)?;
        let mut deployments = original_deployments.clone();
        let mut changes = Changes::new();
        let slot = profile
            .categories
            .iter()
            .find(|c| c.id == category)
            .is_some_and(|c| c.slot_based);
        let previous: Vec<_> = deployments
            .iter()
            .filter(|(_, d)| d.category == category && (slot || d.mod_name == mod_name))
            .map(|(r, d)| (r.clone(), d.clone()))
            .collect();
        for (relative, d) in previous {
            Self::removal_with_cache(profile, &relative, &d, &mut changes, cache)?;
            deployments.remove(&relative);
        }
        for (relative, source) in &plan {
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), relative)?;
            let old = original_deployments.get(relative);
            let hash = Self::hash_with_cache(source, cache)?;
            if let Some(old) = old {
                if old.category != category || (!slot && old.mod_name != mod_name) {
                    return Err(AppError::Custom(format!(
                        "{relative} pertenece al mod {}. Desactívalo primero.",
                        old.mod_name
                    )));
                }
                if target.is_file() && Self::hash_with_cache(&target, cache)? != old.hash {
                    return Err(AppError::Custom(format!(
                        "Archivo modificado externamente: {relative}"
                    )));
                }
            } else if target.is_file()
                && (Self::hash_with_cache(&target, cache)? != hash || !Self::temporary_target(relative))
                && !target
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("ReShade.ini"))
                && category != "Config"
            {
                return Err(AppError::Custom(format!("{relative} ya existe y no pertenece a este mod. Se conserva el archivo original.")));
            }
            let original = if let Some(old) = old {
                old.original.clone()
            } else if target.is_file()
                && (!Self::temporary_target(relative) || Self::hash_with_cache(&target, cache)? != hash)
            {
                Self::original_backup(profile, &target)?
            } else {
                None
            };
            deployments.insert(
                relative.clone(),
                Deployment {
                    category: category.into(),
                    mod_name: mod_name.into(),
                    hash,
                    original,
                },
            );
            changes.insert(relative.clone(), Some(source.clone()));
        }
        let config_temp = tempfile::tempdir()?;
        if category == "ReShade" {
            let cat = profile
                .categories
                .iter()
                .find(|c| c.id == category)
                .ok_or_else(|| AppError::Custom("El perfil no incluye ReShade".into()))?;
            if let Some(preset) = plan.keys().find(|p| {
                p.to_lowercase().ends_with(".ini") && !p.to_lowercase().ends_with("reshade.ini")
            }) {
                let rel = format!("{}/ReShade.ini", cat.target_dir)
                    .trim_start_matches('/')
                    .to_string();
                let (target, rel) =
                    checked_join_case_insensitive(&profile.get_active_game_dir(), &rel)?;
                let content = if target.exists() {
                    fs::read_to_string(&target)?
                } else {
                    "[GENERAL]\n".into()
                };
                let preset_name = Path::new(preset).file_name().unwrap().to_string_lossy();
                let mut lines: Vec<String> = content
                    .lines()
                    .filter(|l| {
                        !l.starts_with("CurrentPresetPath=") && !l.starts_with("PresetPath=")
                    })
                    .map(String::from)
                    .collect();
                lines.push(format!("CurrentPresetPath=.\\{preset_name}"));
                lines.push(format!("PresetPath=.\\{preset_name}"));
                let staged = config_temp.path().join("ReShade.ini");
                fs::write(&staged, lines.join("\r\n"))?;
                let original = if let Some(d) = original_deployments.get(&rel) {
                    d.original.clone()
                } else {
                    Self::original_backup(profile, &target)?
                };
                deployments.insert(
                    rel.clone(),
                    Deployment {
                        category: category.into(),
                        mod_name: mod_name.into(),
                        hash: Self::hash_with_cache(&staged, cache)?,
                        original,
                    },
                );
                changes.insert(rel, Some(staged));
            }
        }
        Self::apply(profile, &changes, &deployments)?;
        Ok(InstallResult {
            success: true,
            message: format!("Mod '{mod_name}' activado ({} archivos).", plan.len()),
            files_affected: plan.len(),
            is_vortex_link_overwritten: false,
        })
    }

    pub fn deactivate_mod(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
    ) -> Result<InstallResult, AppError> {
        Self::deactivate_mod_with_cache(profile, catalog, category, mod_name, None, false)
    }

    pub fn deactivate_mod_with_cache(
        profile: &GameProfile,
        catalog: &GameCatalog,
        category: &str,
        mod_name: &str,
        cache: Option<&super::hash_cache::HashCache>,
        skip_process_check: bool,
    ) -> Result<InstallResult, AppError> {
        if !skip_process_check {
            Self::ensure_game_not_running(profile)?;
        }
        let mut deployments = Self::load_deployments(profile)?;
        let mut changes = Changes::new();
        let owned: Vec<_> = deployments
            .iter()
            .filter(|(_, d)| d.category == category && d.mod_name == mod_name)
            .map(|(r, d)| (r.clone(), d.clone()))
            .collect();
        let had_owned = !owned.is_empty();
        for (relative, d) in owned {
            Self::removal_with_cache(profile, &relative, &d, &mut changes, cache)?;
            deployments.remove(&relative);
        }
        // Legacy/adopted entries require an exact source hash before removing a file.
        if !had_owned {
            if let Some(item) = catalog
                .categories
                .get(category)
                .and_then(|m| m.get(mod_name))
            {
                if Path::new(&item.path).exists() {
                    for (relative, source) in Self::plan(profile, item)? {
                        if deployments.contains_key(&relative) {
                            continue;
                        }
                        let name_low = Path::new(&relative)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase();
                        if name_low.starts_with("default") && name_low.ends_with(".ini") {
                            continue;
                        }
                        let (target, _) = checked_join_case_insensitive(
                            &profile.get_active_game_dir(),
                            &relative,
                        )?;
                        if target.is_file()
                            && Self::hash_with_cache(&target, cache)? == Self::hash_with_cache(&source, cache)?
                            && Self::allowed_reset(profile, &relative)
                        {
                            changes.insert(relative, None);
                        }
                    }
                }
            }
        }
        Self::apply(profile, &changes, &deployments)?;
        Ok(InstallResult {
            success: true,
            message: format!("Mod '{mod_name}' desactivado ({} archivos).", changes.len()),
            files_affected: changes.len(),
            is_vortex_link_overwritten: false,
        })
    }

    pub fn deactivate_category(
        profile: &GameProfile,
        category: &str,
    ) -> Result<InstallResult, AppError> {
        Self::reset_matching(profile, Some(category))
    }
    pub fn safe_vanilla_reset(profile: &GameProfile) -> Result<InstallResult, AppError> {
        Self::reset_matching(profile, None)
    }

    fn reset_matching(
        profile: &GameProfile,
        category: Option<&str>,
    ) -> Result<InstallResult, AppError> {
        Self::ensure_game_not_running(profile)?;
        let mut deployments = Self::load_deployments(profile)?;
        let mut changes = Changes::new();
        let owned: Vec<_> = deployments
            .iter()
            .filter(|(r, d)| {
                Self::allowed_reset(profile, r) && category.is_none_or(|c| c == d.category)
            })
            .map(|(r, d)| (r.clone(), d.clone()))
            .collect();
        for (relative, d) in owned {
            Self::removal_with_cache(profile, &relative, &d, &mut changes, None)?;
            deployments.remove(&relative);
        }
        // Loose mods are only discovered in explicit temporary roots, never the game root.
        let roots: HashSet<_> = profile
            .safe_reset_targets
            .iter()
            .filter_map(|p| {
                p.replace('\\', "/")
                    .rsplit_once('/')
                    .map(|(d, _)| d.to_string())
            })
            .filter(|p| !p.contains('*') && !p.is_empty())
            .collect();
        for root in roots {
            let root_low = root.to_lowercase();
            if !(root_low.starts_with("data/pl")
                || root_low.starts_with("data/wp")
                || root_low.starts_with("data/chr")
                || root_low.starts_with("sk_res/")
                || root.eq_ignore_ascii_case("Binaries/Win32")
                || root_low.ends_with("binaries/win64")
                || root.eq_ignore_ascii_case("AliceGame/Config")
                || root_low
                    .split('/')
                    .any(|s| s == "mods" || s == "~mods" || s == "mod" || s == "logicmods"))
            {
                continue;
            }
            let (dir, _) = checked_join_case_insensitive(&profile.get_active_game_dir(), &root)?;
            if !dir.exists() {
                continue;
            }
            for entry in walkdir::WalkDir::new(dir).into_iter() {
                let entry = entry.map_err(|e| AppError::Custom(e.to_string()))?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let name_low = entry.file_name().to_string_lossy().to_lowercase();
                if name_low.starts_with("default") && name_low.ends_with(".ini") {
                    continue;
                }
                let rel = entry
                    .path()
                    .strip_prefix(profile.get_active_game_dir())
                    .map_err(|e| AppError::Custom(e.to_string()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                if deployments.contains_key(&rel)
                    || changes.contains_key(&rel)
                    || !Self::allowed_reset(profile, &rel)
                {
                    continue;
                }
                if let Some(category) = category {
                    let cat = profile
                        .categories
                        .iter()
                        .find(|c| c.id == category)
                        .ok_or_else(|| AppError::Custom("Categoría inválida".into()))?;
                    if !rel
                        .to_lowercase()
                        .starts_with(&format!("{}/", cat.target_dir.to_lowercase()))
                        || !cat
                            .file_patterns
                            .iter()
                            .any(|p| glob_matches(p, &entry.file_name().to_string_lossy()))
                    {
                        continue;
                    }
                }
                changes.insert(rel, None);
            }
        }
        Self::apply(profile, &changes, &deployments)?;
        Ok(InstallResult { success: true, message: format!("Restauración segura completada: {} archivos retirados o restaurados. Los archivos externos protegidos se conservan.", changes.len()), files_affected: changes.len(), is_vortex_link_overwritten: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::game_defs::load_default_profiles;

    #[test]
    fn stellar_blade_safe_vanilla_reset_preserves_base_game_files() {
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();

        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .expect("stellar_blade profile");
        profile.game_path = game_dir.path().to_string_lossy().to_string();

        let base_pak = game_dir
            .path()
            .join("SB/Content/Paks/SB-WindowsNoEditor.pak");
        let base_exe = game_dir
            .path()
            .join("SB/Binaries/Win64/SB-Win64-Shipping.exe");
        let mod_pak = game_dir
            .path()
            .join("SB/Content/Paks/~mods/EveSuit_P.pak");
        let logic_pak = game_dir
            .path()
            .join("SB/Content/Paks/LogicMods/Logic_P.pak");
        let reshade_ini = game_dir
            .path()
            .join("SB/Binaries/Win64/ReShade.ini");

        for file in [&base_pak, &base_exe, &mod_pak, &logic_pak, &reshade_ini] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"test-data").unwrap();
        }

        let res = ModInstaller::safe_vanilla_reset(&profile).unwrap();
        assert!(res.success);
        assert!(base_pak.exists(), "base game .pak must never be removed");
        assert!(base_exe.exists(), "base game .exe must never be removed");
        assert!(!mod_pak.exists(), "~mods pak should be removed");
        assert!(!logic_pak.exists(), "LogicMods pak should be removed");
        assert!(!reshade_ini.exists(), "ReShade.ini should be removed");
    }
}
