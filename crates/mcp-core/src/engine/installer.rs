use super::{
    catalog::{GameCatalog, ModItem},
    profiles::GameProfile,
    recipes::ConflictPolicy,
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
#[derive(Debug, Clone)]
struct PlannedFile {
    source: PathBuf,
    backup_existing: bool,
    conflict_policy: ConflictPolicy,
    executable: bool,
}
#[derive(Debug, Clone)]
struct ChangeEntry {
    source: PathBuf,
    executable: bool,
}
type Changes = BTreeMap<String, Option<ChangeEntry>>;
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
        for (relative, planned) in &plan {
            let source = &planned.source;
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), relative)?;
            let (action, detail) = if let Some(old) = deployments.get(relative) {
                if old.category != category
                    || (!slot
                        && planned.conflict_policy != ConflictPolicy::OverwriteSlot
                        && old.mod_name != name)
                {
                    (
                        "blocked",
                        format!("Pertenece a {}. Desactívalo primero.", old.mod_name),
                    )
                } else if planned.conflict_policy == ConflictPolicy::KeepExisting {
                    (
                        "skip",
                        "Se conservará el archivo existente según la receta.".into(),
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
                if planned.conflict_policy == ConflictPolicy::KeepExisting {
                    (
                        "skip",
                        "Se conservará el archivo existente según la receta.".into(),
                    )
                } else {
                    let same = Self::hash_with_cache(&target, cache)?
                        == Self::hash_with_cache(source, cache)?;
                    let config = planned.backup_existing
                        || target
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
        if profile.process_names.is_empty() {
            return Ok(());
        }
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            sysinfo::ProcessRefreshKind::new(),
        );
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
        for (relative, planned) in Self::plan(profile, item)? {
            let source = planned.source;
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
                    if !item.is_active {
                        for component in &mut item.components {
                            component.is_active = false;
                        }
                    }
                    continue;
                }
                let file_exists = |r: &str| {
                    checked_join_case_insensitive(&profile.get_active_game_dir(), r)
                        .ok()
                        .is_some_and(|(p, _)| p.is_file())
                };
                item.is_active = owned.iter().any(|(r, _)| file_exists(r));
                let mod_root = Path::new(&item.path);
                for component in &mut item.components {
                    let files: Vec<_> = owned
                        .iter()
                        .filter(|(r, d)| {
                            let r_low = r.replace('\\', "/").to_lowercase();
                            component.files.iter().any(|f| {
                                let f_norm = f.replace('\\', "/");
                                let deploy_f = component.deploy_relative_path(&f_norm).to_lowercase();
                                let path_matches = r_low == deploy_f
                                    || r_low.ends_with(&format!("/{deploy_f}"))
                                    || (component.source_subdir.is_none()
                                        && Path::new(f).file_name() == Path::new(r).file_name());
                                if !path_matches {
                                    return false;
                                }
                                if component.source_subdir.is_some() {
                                    if let Ok(src) = checked_join(mod_root, &f_norm) {
                                        if let Some(src_hash) = cache.get_hash(&src) {
                                            return src_hash == d.hash;
                                        }
                                    }
                                }
                                true
                            })
                        })
                        .collect();
                    component.is_active =
                        !files.is_empty() && files.iter().any(|(r, _)| file_exists(r));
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
            || relative.starts_with("bepinex/")
            || relative.ends_with(".tpf")
            || relative.ends_with(".def")
            || relative
                .split('/')
                .any(|part| part == "mods" || part == "~mods" || part == "mod" || part == "logicmods")
    }

    fn is_unity_package_metadata_file(name: &str) -> bool {
        let low = name.to_ascii_lowercase();
        matches!(
            low.as_str(),
            "readme.md"
                | "readme.txt"
                | "readme"
                | "changelog.md"
                | "changelog.txt"
                | "license"
                | "license.txt"
                | "license.md"
                | "sha256sums"
                | "manifest.json"
                | "icon.png"
        )
    }

    fn sanitize_single_dir_name(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                _ => c,
            })
            .collect();
        let trimmed = cleaned.trim().trim_matches('.');
        if trimmed.is_empty() {
            "Mod".to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn is_bepinex_framework_file_name(name: &str) -> bool {
        matches!(
            name.to_ascii_lowercase().as_str(),
            "winhttp.dll"
                | "doorstop_config.ini"
                | ".doorstop_version"
                | "libdoorstop.so"
                | "run_bepinex.sh"
                | "bepinex.preloader.dll"
        )
    }

    fn unity_bepinex_framework_target(deploy_rel: &str, name: &str) -> Option<String> {
        let rel_low = deploy_rel.to_ascii_lowercase();
        let name_low = name.to_ascii_lowercase();
        if rel_low.starts_with("bepinex/") || rel_low.starts_with("doorstop_libs/") {
            return Some(deploy_rel.to_string());
        }
        if matches!(
            name_low.as_str(),
            "winhttp.dll"
                | "doorstop_config.ini"
                | ".doorstop_version"
                | "libdoorstop.so"
                | "run_bepinex.sh"
        ) {
            return Some(name.to_string());
        }
        if name_low.starts_with("bepinex.")
            || name_low.starts_with("0harmony")
            || name_low.starts_with("harmonyx")
            || name_low.starts_with("mono.")
            || name_low.starts_with("monomod.")
        {
            return Some(format!("BepInEx/core/{name}"));
        }
        if name_low.starts_with("configurationmanager") {
            return Some(format!("BepInEx/plugins/ConfigurationManager/{name}"));
        }
        if Self::is_unity_package_metadata_file(name) {
            return None;
        }
        Some(name.to_string())
    }

    fn normalize_unity_customizer_skin_target(
        base: &str,
        skin_pack_name: &str,
        deploy_rel: &str,
        name: &str,
    ) -> String {
        let norm = deploy_rel.replace('\\', "/");
        let mut stripped = norm.trim_start_matches('/');
        loop {
            let low = stripped.to_ascii_lowercase();
            if let Some(rest) = low
                .strip_prefix("hollow knight silksong_data/mods/customizer/")
                .map(|r| &stripped[stripped.len() - r.len()..])
            {
                stripped = rest.trim_start_matches('/');
                continue;
            }
            if let Some(rest) = low
                .strip_prefix("mods/customizer/")
                .map(|r| &stripped[stripped.len() - r.len()..])
            {
                stripped = rest.trim_start_matches('/');
                continue;
            }
            if let Some(rest) = low
                .strip_prefix("customizer/")
                .map(|r| &stripped[stripped.len() - r.len()..])
            {
                stripped = rest.trim_start_matches('/');
                continue;
            }
            break;
        }
        let base = base.trim_matches('/');
        let pack = skin_pack_name.trim_matches('/');
        if !stripped.contains('/') {
            if name.eq_ignore_ascii_case("active.txt") {
                format!("{base}/{pack}/active.txt")
            } else if name.to_ascii_lowercase().ends_with(".png") {
                format!("{base}/{pack}/Texture2D/{name}")
            } else {
                format!("{base}/{pack}/{name}")
            }
        } else {
            let pack_prefix = format!("{}/", pack.to_ascii_lowercase());
            if stripped.to_ascii_lowercase().starts_with(&pack_prefix) {
                format!("{base}/{stripped}")
            } else {
                format!("{base}/{pack}/{stripped}")
            }
        }
    }

    fn matches_any_variant_dir(rel: &str, item: &ModItem) -> bool {
        if item.variants.is_empty() {
            return false;
        }
        let rel_low = rel.to_ascii_lowercase();
        if item
            .variants
            .iter()
            .any(|v| rel_low.starts_with(&format!("{}/", v.name.to_ascii_lowercase())))
        {
            return true;
        }
        item.components.iter().any(|c| {
            c.source_subdir.as_deref().is_some_and(|sub| {
                let trimmed = sub.trim_matches(['/', '\\']).to_ascii_lowercase();
                !trimmed.is_empty()
                    && rel_low.strip_prefix(&format!("{trimmed}/")).is_some_and(|tail| {
                        item.variants
                            .iter()
                            .any(|v| tail.starts_with(&format!("{}/", v.name.to_ascii_lowercase())))
                    })
            })
        })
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
            let is_listed_mod_file = !item.files.is_empty()
                && item.files.iter().any(|f| {
                    f.replace('\\', "/") == rel
                        || Path::new(f).file_name() == Some(entry.file_name())
                });
            if !is_listed_mod_file
                && item.preview_images.iter().any(|img| {
                    let img_norm = img.replace('\\', "/");
                    img_norm == rel || img_norm.ends_with(&format!("/{rel}"))
                })
            {
                continue;
            }
            if Self::matches_any_variant_dir(&rel, item) {
                continue;
            }
            if !item.files.is_empty() && !is_listed_mod_file {
                continue;
            }
            checked_join(root, &rel)?;
            files.insert(rel, entry.path().to_path_buf());
        }
        if let Some(variant) = selected {
            let direct_root = checked_join(root, &variant.name)?;
            let mut variant_roots: Vec<(Option<String>, PathBuf)> = Vec::new();
            if direct_root.is_dir() {
                variant_roots.push((None, direct_root));
            } else {
                for comp in &item.components {
                    let Some(sub) = comp.source_subdir.as_deref() else {
                        continue;
                    };
                    let trimmed = sub.trim_matches(['/', '\\']);
                    if trimmed.is_empty() {
                        continue;
                    }
                    let candidate = checked_join(root, &format!("{trimmed}/{}", variant.name))?;
                    if candidate.is_dir() {
                        variant_roots.push((Some(trimmed.to_string()), candidate));
                    }
                }
            }
            if variant_roots.is_empty() {
                return Err(AppError::NotFound(format!(
                    "Faltan los archivos de la variante {}. Reimporta el mod.",
                    variant.name
                )));
            }
            for (comp_prefix, variant_root) in variant_roots {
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
                        let map_key = match &comp_prefix {
                            Some(prefix) => format!("{prefix}/{rel}"),
                            None => rel,
                        };
                        files.insert(map_key, entry.path().to_path_buf());
                    }
                }
            }
        }
        Ok(files)
    }

    fn plan(
        profile: &GameProfile,
        item: &ModItem,
    ) -> Result<BTreeMap<String, PlannedFile>, AppError> {
        let mut plan: BTreeMap<String, PlannedFile> = BTreeMap::new();
        let source_map = Self::source_files(item)?;
        let active_recipe = profile
            .recipe
            .as_ref()
            .filter(|r| !r.install_rules.is_empty() && r.is_supported_schema());

        struct PlanCandidate {
            deploy_rel: String,
            name: String,
            category: String,
            cat: super::profiles::GameCategory,
            source: PathBuf,
        }

        let mut grouped: BTreeMap<Option<String>, Vec<PlanCandidate>> = BTreeMap::new();
        for (relative, source) in source_map {
            let name = source.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let rel_norm = relative.replace('\\', "/");
            let component = item
                .components
                .iter()
                .find(|c| {
                    c.files
                        .iter()
                        .any(|f| f.replace('\\', "/").eq_ignore_ascii_case(&rel_norm))
                })
                .or_else(|| {
                    let rel_low = rel_norm.to_lowercase();
                    item.components.iter().find(|c| {
                        c.source_subdir.as_deref().is_some_and(|sub| {
                            let trimmed = sub.trim_matches(['/', '\\']).to_lowercase();
                            !trimmed.is_empty() && rel_low.starts_with(&format!("{trimmed}/"))
                        })
                    })
                })
                .or_else(|| {
                    item.components.iter().find(|c| {
                        c.source_subdir.is_none()
                            && c.files
                                .iter()
                                .any(|f| Path::new(f).file_name() == source.file_name())
                    })
                });
            if component.is_some_and(|c| !c.is_active) {
                continue;
            }
            let scope_key = component.map(|c| c.id.clone());
            let deploy_rel = component
                .map(|c| c.deploy_relative_path(&rel_norm).to_string())
                .unwrap_or(rel_norm);
            let category = component
                .map(|c| c.category.as_str())
                .unwrap_or(&item.category)
                .to_string();
            let cat = profile
                .categories
                .iter()
                .find(|c| c.id == category)
                .ok_or_else(|| AppError::Custom(format!("Categoría inválida: {category}")))?;
            grouped.entry(scope_key).or_default().push(PlanCandidate {
                deploy_rel,
                name,
                category,
                cat: cat.clone(),
                source,
            });
        }

        let is_unity = matches!(profile.engine, super::profiles::GameEngineKind::Unity);
        let unity_skins_target = profile
            .categories
            .iter()
            .find(|c| c.id == "Skins")
            .map(|c| c.target_dir.trim_matches('/').to_string());

        for candidates in grouped.into_values() {
            let archive_entries: Vec<(String, String)> = candidates
                .iter()
                .map(|c| (c.deploy_rel.clone(), c.name.clone()))
                .collect();
            let scope_category = candidates
                .first()
                .map(|c| c.category.as_str())
                .unwrap_or(&item.category);
            let unity_is_bepinex_framework = is_unity
                && (scope_category == "BepInEx"
                    || candidates.iter().any(|c| {
                        Self::is_bepinex_framework_file_name(&c.name)
                            || c.deploy_rel.to_ascii_lowercase().contains("bepinex/core/")
                    }));
            let unity_is_customizer_skin = is_unity
                && !unity_is_bepinex_framework
                && (scope_category == "Skins"
                    || (!candidates
                        .iter()
                        .any(|c| c.name.to_ascii_lowercase().ends_with(".dll"))
                        && candidates
                            .iter()
                            .any(|c| c.name.eq_ignore_ascii_case("active.txt"))
                        && candidates
                            .iter()
                            .any(|c| c.name.to_ascii_lowercase().ends_with(".png"))));
            let skin_pack_name = if unity_is_customizer_skin {
                let mut top_dirs: HashSet<String> = HashSet::new();
                for cand in &candidates {
                    let norm = cand.deploy_rel.replace('\\', "/");
                    let trimmed = norm.trim_start_matches('/');
                    if let Some((first, _)) = trimmed.split_once('/') {
                        let low = first.to_ascii_lowercase();
                        if !first.is_empty()
                            && !matches!(
                                low.as_str(),
                                "customizer" | "mods" | "texture2d" | "hollow knight silksong_data"
                            )
                        {
                            top_dirs.insert(first.to_string());
                        }
                    }
                }
                if top_dirs.len() == 1 {
                    top_dirs.into_iter().next().unwrap()
                } else {
                    Self::sanitize_single_dir_name(&item.name)
                }
            } else {
                String::new()
            };

            for PlanCandidate {
                deploy_rel,
                name,
                category,
                cat,
                source,
            } in candidates
            {
                let (target, backup_existing, conflict_policy, executable) =
                    if let Some(recipe) = active_recipe {
                        let Some(resolved) = recipe.resolve_for_mod(
                            &deploy_rel,
                            &name,
                            &item.name,
                            item.nexus_mod_id,
                            &cat.target_dir,
                            &archive_entries,
                        ) else {
                            continue;
                        };
                        let target_rel = if unity_is_customizer_skin {
                            let base = unity_skins_target
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Hollow Knight Silksong_Data/Mods/Customizer");
                            Self::normalize_unity_customizer_skin_target(
                                base,
                                &skin_pack_name,
                                &resolved.target_rel,
                                &name,
                            )
                        } else {
                            resolved.target_rel
                        };
                        (
                            target_rel,
                            resolved.backup_existing,
                            resolved.conflict_policy,
                            resolved.executable,
                        )
                    } else {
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
                        let shader_asset = category == "ReShade"
                            && deploy_rel.to_lowercase().starts_with("reshade-shaders/");
                        if !shader_asset
                            && !cat
                                .file_patterns
                                .iter()
                                .any(|p| glob_matches(p, &deploy_rel) || glob_matches(p, &name))
                        {
                            continue;
                        }
                        let target = if unity_is_bepinex_framework {
                            match Self::unity_bepinex_framework_target(&deploy_rel, &name) {
                                Some(t) => t,
                                None => continue,
                            }
                        } else if unity_is_customizer_skin {
                            if Self::is_unity_package_metadata_file(&name) {
                                continue;
                            }
                            let base = unity_skins_target
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Hollow Knight Silksong_Data/Mods/Customizer");
                            Self::normalize_unity_customizer_skin_target(
                                base,
                                &skin_pack_name,
                                &deploy_rel,
                                &name,
                            )
                        } else if is_unity {
                            if Self::is_unity_package_metadata_file(&name) {
                                continue;
                            }
                            let rel_low = deploy_rel.to_ascii_lowercase();
                            if rel_low.starts_with("bepinex/") {
                                deploy_rel.clone()
                            } else {
                                let base = cat.target_dir.trim_matches('/');
                                let mod_dir = Self::sanitize_single_dir_name(&item.name);
                                if base.is_empty() {
                                    format!("{mod_dir}/{deploy_rel}")
                                } else {
                                    format!("{base}/{mod_dir}/{deploy_rel}")
                                }
                            }
                        } else if category == "Texture" {
                            format!("{}/{}/{}", cat.target_dir, item.name, deploy_rel)
                        } else if category == "ReShade" && name.to_lowercase().ends_with(".fx") {
                            format!("{}/reshade-shaders/Shaders/{name}", cat.target_dir)
                        } else {
                            format!("{}/{}", cat.target_dir, deploy_rel)
                        };
                        (target, false, ConflictPolicy::Block, false)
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
                if plan
                    .insert(
                        target.clone(),
                        PlannedFile {
                            source,
                            backup_existing,
                            conflict_policy,
                            executable,
                        },
                    )
                    .is_some()
                {
                    return Err(AppError::Custom(format!("Destino duplicado: {target}")));
                }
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
        changes.insert(
            relative.into(),
            d.original.as_ref().map(|p| ChangeEntry {
                source: PathBuf::from(p),
                executable: false,
            }),
        );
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
        for (relative, entry) in changes {
            let (target, _) = checked_join_case_insensitive(&game, relative)?;
            if target.is_dir() {
                return Err(AppError::Custom(format!(
                    "El destino {} es una carpeta; se conserva sin borrarla.",
                    target.display()
                )));
            }
            if let Some(entry) = entry {
                fs::File::open(&entry.source)?;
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
            for (relative, entry) in changes {
                let (target, _) = checked_join_case_insensitive(&game, relative)?;
                if let Some(entry) = entry {
                    atomic_deploy(&entry.source, &target)?;
                    #[cfg(unix)]
                    if entry.executable {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
                    }
                } else if target.exists() {
                    fs::remove_file(&target)?;
                    Self::prune_empty_parents(target.parent(), &game);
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

    fn prune_empty_parents(mut current: Option<&Path>, game_root: &Path) {
        while let Some(dir) = current {
            if dir == game_root || !dir.starts_with(game_root) {
                break;
            }
            let name = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "bepinex" | "plugins" | "core" | "mods" | "~mods" | "data" | "pl" | "wp" | "paks"
            ) {
                break;
            }
            match fs::remove_dir(dir) {
                Ok(()) => current = dir.parent(),
                Err(_) => break,
            }
        }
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
        let mut affected = 0usize;
        for (relative, planned) in &plan {
            let source = &planned.source;
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), relative)?;
            let old = original_deployments.get(relative);
            let hash = Self::hash_with_cache(source, cache)?;
            if let Some(old) = old {
                if old.mod_name != mod_name && planned.conflict_policy == ConflictPolicy::KeepExisting
                {
                    continue;
                }
                if old.category != category
                    || (!slot
                        && planned.conflict_policy != ConflictPolicy::OverwriteSlot
                        && old.mod_name != mod_name)
                {
                    return Err(AppError::Custom(format!(
                        "{relative} pertenece al mod {}. Desactívalo primero.",
                        old.mod_name
                    )));
                }
                if target.is_file()
                    && old.mod_name == mod_name
                    && Self::hash_with_cache(&target, cache)? != old.hash
                {
                    return Err(AppError::Custom(format!(
                        "Archivo modificado externamente: {relative}"
                    )));
                }
            } else if target.is_file() {
                if planned.conflict_policy == ConflictPolicy::KeepExisting {
                    continue;
                }
                let is_config = planned.backup_existing
                    || target
                        .file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("ReShade.ini"))
                    || category == "Config";
                if (Self::hash_with_cache(&target, cache)? != hash
                    || !Self::temporary_target(relative))
                    && !is_config
                {
                    return Err(AppError::Custom(format!("{relative} ya existe y no pertenece a este mod. Se conserva el archivo original.")));
                }
            }
            let original = if let Some(old) = old {
                old.original.clone()
            } else if target.is_file()
                && (planned.backup_existing
                    || !Self::temporary_target(relative)
                    || Self::hash_with_cache(&target, cache)? != hash)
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
            changes.insert(
                relative.clone(),
                Some(ChangeEntry {
                    source: source.clone(),
                    executable: planned.executable,
                }),
            );
            affected += 1;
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
                changes.insert(
                    rel,
                    Some(ChangeEntry {
                        source: staged,
                        executable: false,
                    }),
                );
            }
        }
        Self::apply(profile, &changes, &deployments)?;
        Ok(InstallResult {
            success: true,
            message: format!("Mod '{mod_name}' activado ({affected} archivos)."),
            files_affected: affected,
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
        let mut preserved_modified = Vec::new();
        for (relative, d) in owned {
            if Self::protected(profile, &relative) {
                deployments.remove(&relative);
                continue;
            }
            let (target, _) =
                checked_join_case_insensitive(&profile.get_active_game_dir(), &relative)?;
            if !target.exists() {
                deployments.remove(&relative);
                continue;
            }
            if target.is_file() && Self::hash_with_cache(&target, cache)? == d.hash {
                changes.insert(
                    relative.clone(),
                    d.original.as_ref().map(|p| ChangeEntry {
                        source: PathBuf::from(p),
                        executable: false,
                    }),
                );
            } else {
                // Keep externally edited user files on disk while releasing ownership to avoid deadlocks.
                preserved_modified.push(relative.clone());
            }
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
                    let planned = match Self::plan(profile, item) {
                        Ok(p) => p,
                        Err(AppError::Custom(msg))
                            if msg.contains("No hay archivos compatibles") =>
                        {
                            BTreeMap::new()
                        }
                        Err(err) => return Err(err),
                    };
                    for (relative, planned) in planned {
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
                            && Self::hash_with_cache(&target, cache)?
                                == Self::hash_with_cache(&planned.source, cache)?
                            && Self::allowed_reset(profile, &relative)
                        {
                            changes.insert(relative, None);
                        }
                    }
                }
            }
        }
        Self::apply(profile, &changes, &deployments)?;
        let message = if preserved_modified.is_empty() {
            format!("Mod '{mod_name}' desactivado ({} archivos).", changes.len())
        } else {
            format!(
                "Mod '{mod_name}' desactivado ({} archivos retirados; se conservaron {} modificados externamente: {}).",
                changes.len(),
                preserved_modified.len(),
                preserved_modified.join(", ")
            )
        };
        Ok(InstallResult {
            success: true,
            message,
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

    #[test]
    fn subfolder_components_deploy_independently_and_reconcile_without_false_positives() {
        use crate::engine::catalog::ModComponent;
        use crate::engine::hash_cache::HashCache;

        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir.path().join("library").to_string_lossy().into_owned();
        fs::create_dir_all(game_dir.path().join("SB/Content/Paks/~mods")).unwrap();

        let mod_dir = profile.get_library_dir().join("Paks").join("MakeupPack");
        fs::create_dir_all(mod_dir.join("nx_101")).unwrap();
        fs::create_dir_all(mod_dir.join("nx_102")).unwrap();
        fs::create_dir_all(mod_dir.join("nx_103")).unwrap();
        fs::write(mod_dir.join("nx_101/Makeup_P.pak"), b"variant-normal").unwrap();
        fs::write(mod_dir.join("nx_102/Makeup_P.pak"), b"variant-nomoles").unwrap();
        fs::write(mod_dir.join("nx_103/Pale_P.pak"), b"addon-pale").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "MakeupPack".into(),
            category: "Paks".into(),
            files: vec![
                "nx_101/Makeup_P.pak".into(),
                "nx_102/Makeup_P.pak".into(),
                "nx_103/Pale_P.pak".into(),
            ],
            path: mod_dir.to_string_lossy().into_owned(),
            components: vec![
                ModComponent {
                    id: "nx_101".into(),
                    name: "Normal".into(),
                    category: "Paks".into(),
                    files: vec!["nx_101/Makeup_P.pak".into()],
                    is_active: true,
                    source_subdir: Some("nx_101".into()),
                    nexus_file_id: Some(101),
                    ..Default::default()
                },
                ModComponent {
                    id: "nx_102".into(),
                    name: "No Moles".into(),
                    category: "Paks".into(),
                    files: vec!["nx_102/Makeup_P.pak".into()],
                    is_active: false,
                    source_subdir: Some("nx_102".into()),
                    nexus_file_id: Some(102),
                    ..Default::default()
                },
                ModComponent {
                    id: "nx_103".into(),
                    name: "Pale Addon".into(),
                    category: "Paks".into(),
                    files: vec!["nx_103/Pale_P.pak".into()],
                    is_active: true,
                    source_subdir: Some("nx_103".into()),
                    nexus_file_id: Some(103),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });

        let res = ModInstaller::activate_mod(&profile, &catalog, "Paks", "MakeupPack").unwrap();
        assert_eq!(res.files_affected, 2);
        let deployed_main = game_dir.path().join("SB/Content/Paks/~mods/Makeup_P.pak");
        let deployed_addon = game_dir.path().join("SB/Content/Paks/~mods/Pale_P.pak");
        assert!(deployed_main.is_file());
        assert!(deployed_addon.is_file());
        assert!(!game_dir.path().join("SB/Content/Paks/~mods/nx_101").exists());
        assert_eq!(fs::read(&deployed_main).unwrap(), b"variant-normal");

        let cache = HashCache::new(data_dir.path().join("hash_cache.json"));
        ModInstaller::reconcile_deployments(&profile, &mut catalog, &cache);
        let reconciled = catalog.get_mod_mut("Paks", "MakeupPack").unwrap();
        assert!(reconciled.is_active);
        assert!(reconciled.components[0].is_active);
        assert!(!reconciled.components[1].is_active, "conflicting inactive variant must not reconcile as active");
        assert!(reconciled.components[2].is_active);
    }

    #[test]
    fn unity_skin_mod_deploys_listed_png_and_txt_while_excluding_root_preview() {
        use crate::engine::catalog::ModComponent;
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("silksong")
            .to_string_lossy()
            .into_owned();
        fs::create_dir_all(game_dir.path().join("Mods")).unwrap();

        let mod_dir = profile.get_library_dir().join("Mods").join("Cute Hornet");
        let atlas_dir = mod_dir.join("nx_3102/CuteHornet");
        fs::create_dir_all(&atlas_dir).unwrap();
        let atlas_png = atlas_dir.join("atlas0.png");
        let t2d_png = mod_dir.join("nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png");
        fs::write(mod_dir.join("nx_3102/active.txt"), b"").unwrap();
        fs::write(&t2d_png, b"fake-t2d-png").unwrap();
        fs::write(&atlas_png, b"fake-atlas-png").unwrap();
        fs::write(mod_dir.join("preview.png"), b"nexus-cover").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "Cute Hornet".into(),
            category: "Mods".into(),
            files: vec![
                "nx_3102/active.txt".into(),
                "nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png".into(),
                "nx_3102/CuteHornet/atlas0.png".into(),
            ],
            path: mod_dir.to_string_lossy().into_owned(),
            preview_image: Some(mod_dir.join("preview.png").to_string_lossy().into_owned()),
            preview_images: vec![
                mod_dir.join("preview.png").to_string_lossy().into_owned(),
                atlas_png.to_string_lossy().into_owned(),
            ],
            components: vec![ModComponent {
                id: "nx_3102".into(),
                name: "CuteHornet".into(),
                category: "Mods".into(),
                files: vec![
                    "nx_3102/active.txt".into(),
                    "nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png".into(),
                    "nx_3102/CuteHornet/atlas0.png".into(),
                ],
                is_active: true,
                source_subdir: Some("nx_3102".into()),
                nexus_file_id: Some(3102),
                ..Default::default()
            }],
            ..Default::default()
        });

        let res = ModInstaller::activate_mod(&profile, &catalog, "Mods", "Cute Hornet").unwrap();
        assert_eq!(res.files_affected, 3);
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/active.txt")
            .is_file());
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/Texture2D/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png")
            .is_file());
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/atlas0.png")
            .is_file());
        assert!(!game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/preview.png")
            .exists());
    }

    #[test]
    fn unity_skin_and_companion_dll_component_deploy_to_separate_targets_together() {
        use crate::engine::catalog::ModComponent;
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("silksong")
            .to_string_lossy()
            .into_owned();
        fs::create_dir_all(game_dir.path().join("BepInEx/plugins")).unwrap();

        let mod_name = "Cute Hornet (and CustomizerT2D)";
        let mod_dir = profile.get_library_dir().join("Mods").join(mod_name);
        let atlas_dir = mod_dir.join("nx_3102/CuteHornet");
        let dll_dir = mod_dir.join("nx_3078");
        fs::create_dir_all(&atlas_dir).unwrap();
        fs::create_dir_all(&dll_dir).unwrap();
        fs::write(mod_dir.join("nx_3102/active.txt"), b"").unwrap();
        fs::write(
            mod_dir.join("nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png"),
            b"fake-t2d-png",
        )
        .unwrap();
        fs::write(atlas_dir.join("atlas0.png"), b"fake-atlas-png").unwrap();
        fs::write(dll_dir.join("CustomizerT2D.dll"), b"fake-dll").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: mod_name.into(),
            category: "Mods".into(),
            files: vec![
                "nx_3102/active.txt".into(),
                "nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png".into(),
                "nx_3102/CuteHornet/atlas0.png".into(),
                "nx_3078/CustomizerT2D.dll".into(),
            ],
            path: mod_dir.to_string_lossy().into_owned(),
            components: vec![
                ModComponent {
                    id: "nx_3102".into(),
                    name: "CuteHornet".into(),
                    category: "Skins".into(),
                    files: vec![
                        "nx_3102/active.txt".into(),
                        "nx_3102/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png".into(),
                        "nx_3102/CuteHornet/atlas0.png".into(),
                    ],
                    is_active: true,
                    source_subdir: Some("nx_3102".into()),
                    nexus_file_id: Some(3102),
                    nexus_category: Some("MAIN".into()),
                    ..Default::default()
                },
                ModComponent {
                    id: "nx_3078".into(),
                    name: "CustomizerT2D".into(),
                    category: "Mods".into(),
                    files: vec!["nx_3078/CustomizerT2D.dll".into()],
                    is_active: true,
                    source_subdir: Some("nx_3078".into()),
                    nexus_file_id: Some(3078),
                    nexus_category: Some("MAIN".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });

        let res = ModInstaller::activate_mod(&profile, &catalog, "Mods", mod_name).unwrap();
        assert_eq!(res.files_affected, 4);
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/active.txt")
            .is_file());
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/Texture2D/sactx-1-2048x2048-BC7-Hornet-5bdf1644.png")
            .is_file());
        assert!(game_dir
            .path()
            .join("Hollow Knight Silksong_Data/Mods/Customizer/CuteHornet/atlas0.png")
            .is_file());
        assert!(game_dir
            .path()
            .join("BepInEx/plugins/Cute Hornet (and CustomizerT2D)/CustomizerT2D.dll")
            .is_file());
    }

    #[test]
    fn unity_bepinex_plugins_isolate_subfolders_and_skip_readme_collisions() {
        use crate::engine::catalog::ModComponent;
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("silksong")
            .to_string_lossy()
            .into_owned();

        let automap_dir = profile.get_library_dir().join("Mods").join("AutoMap");
        fs::create_dir_all(automap_dir.join("nx_3532")).unwrap();
        fs::write(automap_dir.join("nx_3532/AutoMap.dll"), b"automap").unwrap();
        fs::write(automap_dir.join("nx_3532/README.md"), b"readme1").unwrap();
        fs::write(automap_dir.join("nx_3532/SHA256SUMS"), b"sum1").unwrap();

        let ssc_dir = profile
            .get_library_dir()
            .join("Mods")
            .join("SaveScopedConfig");
        fs::create_dir_all(ssc_dir.join("nx_3530")).unwrap();
        fs::write(ssc_dir.join("nx_3530/SaveScopedConfig.dll"), b"ssc").unwrap();
        fs::write(ssc_dir.join("nx_3530/README.md"), b"readme2").unwrap();
        fs::write(ssc_dir.join("nx_3530/SHA256SUMS"), b"sum2").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "AutoMap".into(),
            category: "Mods".into(),
            files: vec![
                "nx_3532/AutoMap.dll".into(),
                "nx_3532/README.md".into(),
                "nx_3532/SHA256SUMS".into(),
            ],
            path: automap_dir.to_string_lossy().into_owned(),
            components: vec![ModComponent {
                id: "nx_3532".into(),
                name: "AutoMap".into(),
                category: "Mods".into(),
                files: vec![
                    "nx_3532/AutoMap.dll".into(),
                    "nx_3532/README.md".into(),
                    "nx_3532/SHA256SUMS".into(),
                ],
                is_active: true,
                source_subdir: Some("nx_3532".into()),
                ..Default::default()
            }],
            ..Default::default()
        });
        catalog.add_or_update(ModItem {
            name: "SaveScopedConfig".into(),
            category: "Mods".into(),
            files: vec![
                "nx_3530/SaveScopedConfig.dll".into(),
                "nx_3530/README.md".into(),
                "nx_3530/SHA256SUMS".into(),
            ],
            path: ssc_dir.to_string_lossy().into_owned(),
            components: vec![ModComponent {
                id: "nx_3530".into(),
                name: "SaveScopedConfig".into(),
                category: "Mods".into(),
                files: vec![
                    "nx_3530/SaveScopedConfig.dll".into(),
                    "nx_3530/README.md".into(),
                    "nx_3530/SHA256SUMS".into(),
                ],
                is_active: true,
                source_subdir: Some("nx_3530".into()),
                ..Default::default()
            }],
            ..Default::default()
        });

        let r1 = ModInstaller::activate_mod(&profile, &catalog, "Mods", "AutoMap").unwrap();
        let r2 =
            ModInstaller::activate_mod(&profile, &catalog, "Mods", "SaveScopedConfig").unwrap();
        assert_eq!(r1.files_affected, 1);
        assert_eq!(r2.files_affected, 1);
        assert!(game_dir
            .path()
            .join("BepInEx/plugins/AutoMap/AutoMap.dll")
            .is_file());
        assert!(game_dir
            .path()
            .join("BepInEx/plugins/SaveScopedConfig/SaveScopedConfig.dll")
            .is_file());
        assert!(!game_dir
            .path()
            .join("BepInEx/plugins/AutoMap/README.md")
            .exists());
    }

    #[test]
    fn unity_flattened_bepinex_framework_routes_root_core_and_plugins() {
        use crate::engine::catalog::ModComponent;
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("silksong")
            .to_string_lossy()
            .into_owned();

        let bep_dir = profile
            .get_library_dir()
            .join("Mods")
            .join("BepInEx 5 with Configuration Manager");
        fs::create_dir_all(bep_dir.join("nx_40")).unwrap();
        fs::write(bep_dir.join("nx_40/winhttp.dll"), b"doorstop").unwrap();
        fs::write(bep_dir.join("nx_40/doorstop_config.ini"), b"[General]").unwrap();
        fs::write(bep_dir.join("nx_40/BepInEx.Preloader.dll"), b"preloader").unwrap();
        fs::write(bep_dir.join("nx_40/0Harmony.dll"), b"harmony").unwrap();
        fs::write(bep_dir.join("nx_40/ConfigurationManager.dll"), b"cfgmgr").unwrap();
        fs::write(bep_dir.join("nx_40/README.md"), b"readme").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "BepInEx 5 with Configuration Manager".into(),
            category: "Mods".into(),
            files: vec![
                "nx_40/winhttp.dll".into(),
                "nx_40/doorstop_config.ini".into(),
                "nx_40/BepInEx.Preloader.dll".into(),
                "nx_40/0Harmony.dll".into(),
                "nx_40/ConfigurationManager.dll".into(),
                "nx_40/README.md".into(),
            ],
            path: bep_dir.to_string_lossy().into_owned(),
            components: vec![ModComponent {
                id: "nx_40".into(),
                name: "BepInEx".into(),
                category: "Mods".into(),
                files: vec![
                    "nx_40/winhttp.dll".into(),
                    "nx_40/doorstop_config.ini".into(),
                    "nx_40/BepInEx.Preloader.dll".into(),
                    "nx_40/0Harmony.dll".into(),
                    "nx_40/ConfigurationManager.dll".into(),
                    "nx_40/README.md".into(),
                ],
                is_active: true,
                source_subdir: Some("nx_40".into()),
                ..Default::default()
            }],
            ..Default::default()
        });

        let res = ModInstaller::activate_mod(
            &profile,
            &catalog,
            "Mods",
            "BepInEx 5 with Configuration Manager",
        )
        .unwrap();
        assert_eq!(res.files_affected, 5);
        assert!(game_dir.path().join("winhttp.dll").is_file());
        assert!(game_dir.path().join("doorstop_config.ini").is_file());
        assert!(game_dir
            .path()
            .join("BepInEx/core/BepInEx.Preloader.dll")
            .is_file());
        assert!(game_dir.path().join("BepInEx/core/0Harmony.dll").is_file());
        assert!(game_dir
            .path()
            .join("BepInEx/plugins/ConfigurationManager/ConfigurationManager.dll")
            .is_file());
        assert!(!game_dir.path().join("README.md").exists());
    }

    #[test]
    fn stellar_blade_nexus_multi_variant_deploys_only_active_variant_and_switches() {
        use crate::engine::catalog::{ModComponent, ModVariant};
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("stellar_blade")
            .to_string_lossy()
            .into_owned();

        let mod_dir = profile.get_library_dir().join("Paks").join("Eve Outfit");
        fs::create_dir_all(mod_dir.join("nx_500/Barefoot")).unwrap();
        fs::create_dir_all(mod_dir.join("nx_500/High Heels")).unwrap();
        fs::write(mod_dir.join("nx_500/Barefoot/Outfit_P.pak"), b"barefoot-pak").unwrap();
        fs::write(mod_dir.join("nx_500/High Heels/Outfit_P.pak"), b"heels-pak").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "Eve Outfit".into(),
            category: "Paks".into(),
            files: vec![
                "nx_500/Barefoot/Outfit_P.pak".into(),
                "nx_500/High Heels/Outfit_P.pak".into(),
            ],
            path: mod_dir.to_string_lossy().into_owned(),
            components: vec![ModComponent {
                id: "nx_500".into(),
                name: "Eve Outfit".into(),
                category: "Paks".into(),
                files: vec![
                    "nx_500/Barefoot/Outfit_P.pak".into(),
                    "nx_500/High Heels/Outfit_P.pak".into(),
                ],
                is_active: true,
                source_subdir: Some("nx_500".into()),
                ..Default::default()
            }],
            variants: vec![
                ModVariant {
                    id: "var_0".into(),
                    name: "Barefoot".into(),
                    files: vec!["Outfit_P.pak".into()],
                    preview_image: None,
                },
                ModVariant {
                    id: "var_1".into(),
                    name: "High Heels".into(),
                    files: vec!["Outfit_P.pak".into()],
                    preview_image: None,
                },
            ],
            active_variant_id: Some("var_0".into()),
            ..Default::default()
        });

        let res = ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "Paks",
            "Eve Outfit",
            None,
            true,
        )
        .unwrap();
        assert_eq!(res.files_affected, 1);
        let deployed_pak = game_dir.path().join("SB/Content/Paks/~mods/Outfit_P.pak");
        assert_eq!(fs::read(&deployed_pak).unwrap(), b"barefoot-pak");
        assert!(!game_dir
            .path()
            .join("SB/Content/Paks/~mods/Barefoot")
            .exists());
        assert!(!game_dir
            .path()
            .join("SB/Content/Paks/~mods/High Heels")
            .exists());

        catalog
            .categories
            .get_mut("Paks")
            .unwrap()
            .get_mut("Eve Outfit")
            .unwrap()
            .active_variant_id = Some("var_1".into());
        let res2 = ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "Paks",
            "Eve Outfit",
            None,
            true,
        )
        .unwrap();
        assert_eq!(res2.files_affected, 1);
        assert_eq!(fs::read(&deployed_pak).unwrap(), b"heels-pak");
    }

    #[test]
    fn recipe_keep_existing_preserves_user_config_file() {
        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("stellar_blade")
            .to_string_lossy()
            .into_owned();

        let existing_ini = game_dir.path().join("SB/Binaries/Win64/UE4SS-settings.ini");
        fs::create_dir_all(existing_ini.parent().unwrap()).unwrap();
        fs::write(&existing_ini, b"user-custom-settings").unwrap();

        let mod_dir = profile.get_library_dir().join("UE4SS").join("UE4SS");
        fs::create_dir_all(mod_dir.join("ue4ss")).unwrap();
        fs::write(mod_dir.join("dwmapi.dll"), b"proxy").unwrap();
        fs::write(mod_dir.join("ue4ss/UE4SS-settings.ini"), b"default-settings").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "UE4SS".into(),
            category: "UE4SS".into(),
            files: vec!["dwmapi.dll".into(), "ue4ss/UE4SS-settings.ini".into()],
            path: mod_dir.to_string_lossy().into_owned(),
            ..Default::default()
        });

        let res = ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "UE4SS",
            "UE4SS",
            None,
            true,
        )
        .unwrap();
        assert_eq!(res.files_affected, 2);
        assert_eq!(fs::read(&existing_ini).unwrap(), b"user-custom-settings");

        // Now test KeepExisting on SB/Binaries/Win64/UE4SS-settings.ini directly at root
        let existing_root_ini = game_dir.path().join("SB/Binaries/Win64/UE4SS-settings.ini");
        let mod_dir2 = profile.get_library_dir().join("UE4SS").join("UE4SSRoot");
        fs::create_dir_all(&mod_dir2).unwrap();
        fs::write(mod_dir2.join("UE4SS-settings.ini"), b"overwrite-attempt").unwrap();
        fs::write(mod_dir2.join("UE4SS.dll"), b"core-dll").unwrap();
        catalog.add_or_update(ModItem {
            name: "UE4SSRoot".into(),
            category: "UE4SS".into(),
            files: vec!["UE4SS-settings.ini".into(), "UE4SS.dll".into()],
            path: mod_dir2.to_string_lossy().into_owned(),
            ..Default::default()
        });
        let res2 = ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "UE4SS",
            "UE4SSRoot",
            None,
            true,
        )
        .unwrap();
        assert_eq!(res2.files_affected, 1);
        assert_eq!(
            fs::read(&existing_root_ini).unwrap(),
            b"user-custom-settings"
        );
        assert!(game_dir
            .path()
            .join("SB/Binaries/Win64/UE4SS.dll")
            .is_file());
    }

    #[test]
    fn externally_modified_file_stays_reconciled_active_and_deactivates_without_deadlock() {
        use crate::engine::hash_cache::HashCache;

        let data_dir = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut profile = load_default_profiles(data_dir.path())
            .into_iter()
            .find(|p| p.id == "silksong")
            .unwrap();
        profile.game_path = game_dir.path().to_string_lossy().into_owned();
        profile.library_path = data_dir
            .path()
            .join("library")
            .join("silksong")
            .to_string_lossy()
            .into_owned();

        let linux_dir = profile.get_library_dir().join("BepInEx").join("BepInEx Linux");
        fs::create_dir_all(&linux_dir).unwrap();
        fs::write(linux_dir.join(".doorstop_version"), b"2.4").unwrap();
        fs::write(linux_dir.join("libdoorstop.so"), b"elf").unwrap();
        fs::write(linux_dir.join("run_bepinex.sh"), b"#!/bin/sh\norig\n").unwrap();

        let win_dir = profile.get_library_dir().join("BepInEx").join("BepInEx Windows");
        fs::create_dir_all(&win_dir).unwrap();
        fs::write(win_dir.join(".doorstop_version"), b"2.4").unwrap();
        fs::write(win_dir.join("winhttp.dll"), b"mz").unwrap();

        let mut catalog = GameCatalog::default();
        catalog.add_or_update(ModItem {
            name: "BepInEx Linux".into(),
            category: "BepInEx".into(),
            files: vec![
                ".doorstop_version".into(),
                "libdoorstop.so".into(),
                "run_bepinex.sh".into(),
            ],
            path: linux_dir.to_string_lossy().into_owned(),
            is_active: false,
            ..Default::default()
        });
        catalog.add_or_update(ModItem {
            name: "BepInEx Windows".into(),
            category: "BepInEx".into(),
            files: vec![".doorstop_version".into(), "winhttp.dll".into()],
            path: win_dir.to_string_lossy().into_owned(),
            is_active: false,
            ..Default::default()
        });

        ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "BepInEx",
            "BepInEx Linux",
            None,
            true,
        )
        .unwrap();

        // Simulate external edit of run_bepinex.sh by user
        let run_sh = game_dir.path().join("run_bepinex.sh");
        fs::write(&run_sh, b"#!/bin/sh\ncustom-user-edit\n").unwrap();

        let cache = HashCache::new(data_dir.path().join("hashes.json"));
        ModInstaller::reconcile_deployments(&profile, &mut catalog, &cache);
        assert!(
            catalog
                .categories
                .get("BepInEx")
                .unwrap()
                .get("BepInEx Linux")
                .unwrap()
                .is_active,
            "mod with remaining deployed files must stay reconciled active even after an external edit"
        );

        let deact = ModInstaller::deactivate_mod_with_cache(
            &profile,
            &catalog,
            "BepInEx",
            "BepInEx Linux",
            None,
            true,
        )
        .unwrap();
        assert!(deact.success);
        assert!(deact.message.contains("run_bepinex.sh"));
        assert!(!game_dir.path().join(".doorstop_version").exists());
        assert!(!game_dir.path().join("libdoorstop.so").exists());
        assert_eq!(
            fs::read(&run_sh).unwrap(),
            b"#!/bin/sh\ncustom-user-edit\n",
            "externally edited file must be preserved on disk"
        );

        // Now activating BepInEx Windows must succeed without deadlock
        let act_win = ModInstaller::activate_mod_with_cache(
            &profile,
            &catalog,
            "BepInEx",
            "BepInEx Windows",
            None,
            true,
        )
        .unwrap();
        assert_eq!(act_win.files_affected, 2);
        assert!(game_dir.path().join(".doorstop_version").is_file());
        assert!(game_dir.path().join("winhttp.dll").is_file());
    }
}
