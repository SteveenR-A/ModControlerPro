use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ModComponent {
    pub id: String,
    pub name: String,
    pub category: String,
    pub files: Vec<String>,
    pub is_active: bool,
    #[serde(default)]
    pub preview_image: Option<String>,
    #[serde(default)]
    pub source_subdir: Option<String>,
    #[serde(default)]
    pub nexus_file_id: Option<u64>,
    #[serde(default)]
    pub nexus_version: Option<String>,
    #[serde(default)]
    pub nexus_category: Option<String>,
}

impl ModComponent {
    /// Returns the path relative to the game target directory, stripping `source_subdir/` if set.
    pub fn deploy_relative_path<'a>(&self, rel: &'a str) -> &'a str {
        if let Some(ref sub) = self.source_subdir {
            let trimmed = sub.trim_matches(['/', '\\']);
            if !trimmed.is_empty() {
                if let Some(rest) = rel.strip_prefix(trimmed) {
                    return rest.trim_start_matches(['/', '\\']);
                }
            }
        }
        rel
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ModVariant {
    pub id: String,
    pub name: String,
    pub files: Vec<String>,
    #[serde(default)]
    pub preview_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModItem {
    pub name: String,
    pub category: String,
    pub files: Vec<String>,
    pub source_archive: Option<String>,
    pub path: String,
    pub is_active: bool,
    pub is_orphaned: bool,
    pub size_bytes: u64,
    #[serde(default)]
    pub is_adopted: bool,
    #[serde(default)]
    pub quarantine_path: Option<String>,
    #[serde(default)]
    pub preview_image: Option<String>,
    #[serde(default)]
    pub preview_images: Vec<String>,
    #[serde(default)]
    pub components: Vec<ModComponent>,
    #[serde(default)]
    pub variants: Vec<ModVariant>,
    #[serde(default)]
    pub active_variant_id: Option<String>,
    #[serde(default)]
    pub imported_at: u64,
    #[serde(default)]
    pub preview_hidden: bool,
    #[serde(default)]
    pub preview_is_custom: bool,
    #[serde(default)]
    pub preview_revision: u64,
    #[serde(default)]
    pub nexus_game_domain: Option<String>,
    #[serde(default)]
    pub nexus_mod_id: Option<u64>,
    #[serde(default)]
    pub nexus_file_id: Option<u64>,
    #[serde(default)]
    pub nexus_version: Option<String>,
    #[serde(default)]
    pub nexus_latest_version: Option<String>,
    #[serde(default)]
    pub nexus_author: Option<String>,
    #[serde(default)]
    pub nexus_summary: Option<String>,
    #[serde(default)]
    pub nexus_adult_content: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GameCatalog {
    pub categories: HashMap<String, HashMap<String, ModItem>>,
}

impl ModItem {
    /// The extracted file list is authoritative. Component/variant lists can contain
    /// basenames relative to their own folder, rather than paths from the mod root.
    pub fn library_files(&self) -> impl Iterator<Item = &String> {
        self.files.iter().filter(|file| {
            let normalized = file.replace('\\', "/");
            let file_name = normalized.rsplit('/').next().unwrap_or("").to_lowercase();
            if file_name.starts_with("preview.")
                || file_name.starts_with("preview_")
                || file_name.starts_with("gallery_")
            {
                return false;
            }
            !self.preview_images.iter().any(|img| {
                let img_norm = img.replace('\\', "/");
                img_norm == normalized || img_norm.ends_with(&format!("/{normalized}"))
            })
        })
    }

    pub fn has_library_files(&self, directory: &Path) -> bool {
        directory.is_dir()
            && self.library_files().next().is_some()
            && self.library_files().all(|file| {
                super::storage::checked_join(directory, file)
                    .map(|path| path.is_file())
                    .unwrap_or(false)
            })
    }
}

impl GameCatalog {
    pub fn load_or_create(catalog_path: &Path) -> Result<Self, crate::error::AppError> {
        let content = match fs::read_to_string(catalog_path) {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(error) => return Err(error.into()),
        };
        if let Ok(mut cat) = serde_json::from_str::<Self>(&content) {
            for mods in cat.categories.values_mut() {
                for item in mods.values_mut() {
                    if item.preview_image.is_none() && !item.preview_hidden {
                        item.preview_image = Self::detect_preview_image(Path::new(&item.path));
                    }
                }
            }
            return Ok(cat);
        }
        let value: serde_json::Value = serde_json::from_str(&content)?;
        if value.get("categories").is_some() {
            let mut cat: Self = serde_json::from_value(value)?;
            for mods in cat.categories.values_mut() {
                for item in mods.values_mut() {
                    if item.preview_image.is_none() && !item.preview_hidden {
                        item.preview_image = Self::detect_preview_image(Path::new(&item.path));
                    }
                }
            }
            return Ok(cat);
        }
        if !value.is_object() {
            return Err(crate::error::AppError::Custom(
                "Formato de catálogo inválido".into(),
            ));
        }
        let raw_map: HashMap<String, HashMap<String, serde_json::Value>> =
            serde_json::from_value(value)?;
        let mut converted = GameCatalog::default();
        for (cat_name, mods) in raw_map {
            let mut cat_mods = HashMap::new();
            for (mod_name, val) in mods {
                let files: Vec<String> = val
                    .get("files")
                    .and_then(|f| f.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let path = val
                    .get("path")
                    .and_then(|p| p.as_str())
                    .filter(|p| !p.is_empty())
                    .ok_or_else(|| {
                        crate::error::AppError::Custom(format!(
                            "Ruta inválida en el mod {mod_name}"
                        ))
                    })?
                    .to_string();
                let source = val
                    .get("source_archive")
                    .and_then(|s| s.as_str())
                    .map(String::from);
                let is_adopted = val
                    .get("is_adopted")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false);
                let quarantine = val
                    .get("quarantine_path")
                    .and_then(|s| s.as_str())
                    .map(String::from);

                let p_buf = PathBuf::from(&path);
                let is_orphaned = !p_buf.exists()
                    && quarantine
                        .as_ref()
                        .map(|q| !Path::new(q).exists())
                        .unwrap_or(true);
                let size_bytes = if p_buf.exists() {
                    fs::metadata(&p_buf).map(|m| m.len()).unwrap_or(0)
                } else {
                    0
                };
                let preview_image = Self::detect_preview_image(&p_buf);

                cat_mods.insert(
                    mod_name.clone(),
                    ModItem {
                        name: mod_name,
                        category: cat_name.clone(),
                        files,
                        source_archive: source,
                        path,
                        is_active: false,
                        is_orphaned,
                        size_bytes,
                        is_adopted,
                        quarantine_path: quarantine,
                        preview_image,
                        ..Default::default()
                    },
                );
            }
            converted.categories.insert(cat_name, cat_mods);
        }
        return Ok(converted);
    }

    pub fn detect_preview_images(mod_dir: &Path) -> Vec<String> {
        if !mod_dir.exists() || !mod_dir.is_dir() {
            return Vec::new();
        }
        let mut images: Vec<PathBuf> = walkdir::WalkDir::new(mod_dir)
            .max_depth(3)
            .into_iter()
            .flatten()
            .map(|entry| entry.into_path())
            .filter(|path| {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                path.is_file()
                    && ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&ext.as_str())
            })
            .collect();
        images.sort_by_key(|path| {
            let rel = path
                .strip_prefix(mod_dir)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let stem = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let priority = if matches!(name.as_str(), "preview.png" | "preview.jpg" | "preview.webp")
            {
                0
            } else if name.starts_with("preview.") {
                1
            } else if stem == "cover" {
                2
            } else if stem == "thumbnail" {
                3
            } else if stem.starts_with("screenshot") {
                4
            } else if stem.starts_with("gallery_") {
                5
            } else {
                6
            };
            (priority, rel)
        });
        images
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }

    pub fn detect_preview_image(mod_dir: &Path) -> Option<String> {
        Self::detect_preview_images(mod_dir)
            .into_iter()
            .find(|path| {
                let stem = Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                stem == "preview"
                    || stem == "cover"
                    || stem == "thumbnail"
                    || stem.starts_with("screenshot")
                    || stem.starts_with("gallery_")
            })
    }

    pub fn save(&self, catalog_path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = catalog_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        super::backups::write(catalog_path, json.as_bytes())?;
        Ok(())
    }

    pub fn add_or_update(&mut self, item: ModItem) {
        self.categories
            .entry(item.category.clone())
            .or_default()
            .insert(item.name.clone(), item);
    }

    pub fn remove_mod(&mut self, category: &str, mod_name: &str) -> Option<ModItem> {
        if let Some(mods) = self.categories.get_mut(category) {
            let removed = mods.remove(mod_name);
            removed
        } else {
            None
        }
    }

    pub fn get_mod_mut(&mut self, category: &str, mod_name: &str) -> Option<&mut ModItem> {
        self.categories.get_mut(category)?.get_mut(mod_name)
    }

    pub fn calculate_dir_size(dir: &Path) -> u64 {
        if !dir.exists() {
            return 0;
        }
        if dir.is_file() {
            return fs::metadata(dir).map(|m| m.len()).unwrap_or(0);
        }
        let mut total = 0;
        for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
            if entry.file_type().is_file() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("preview.")
                    || name.starts_with("preview_")
                    || name.starts_with("gallery_")
                    || name.ends_with(".orig")
                    || name.ends_with(".bak")
                    || name.ends_with(".backup")
                    || name.ends_with(".tmp")
                {
                    continue;
                }
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        total
    }

    pub fn validate_and_update_orphans(&mut self) {
        self.validate_and_update_orphans_with_lib(None);
    }

    pub fn validate_and_update_orphans_with_lib(&mut self, library_dir: Option<&Path>) {
        for mods in self.categories.values_mut() {
            for item in mods.values_mut() {
                let mut p = PathBuf::from(&item.path);

                // Auto-healing dinámico multijuego si la ruta no existe pero los archivos están en la biblioteca
                if !p.exists() {
                    let mut candidates = Vec::new();
                    if let Some(lib) = library_dir {
                        candidates.push(lib.join(&item.category).join(&item.name));
                        candidates.push(lib.join(&item.name));
                    }

                    for cand in candidates {
                        if cand.exists() {
                            item.path = cand.to_string_lossy().to_string();
                            p = cand;
                            break;
                        }
                    }
                }

                if item.imported_at == 0 {
                    item.imported_at = fs::metadata(&p)
                        .ok()
                        .and_then(|m| m.created().or_else(|_| m.modified()).ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|t| t.as_secs())
                        .unwrap_or(0);
                }
                item.is_orphaned = !item.has_library_files(&p);
                if !item.is_orphaned && item.size_bytes == 0 {
                    let calculated = Self::calculate_dir_size(&p);
                    if calculated > 0 {
                        item.size_bytes = calculated;
                    }
                }
                if !item.preview_hidden
                    && item
                        .preview_image
                        .as_ref()
                        .is_none_or(|image| !Path::new(image).is_file())
                {
                    item.preview_image = Self::detect_preview_image(&p);
                }
                if item.preview_images.is_empty()
                    || item.preview_images.iter().any(|img| !Path::new(img).is_file())
                {
                    item.preview_images = Self::detect_preview_images(&p);
                }
                if !item.preview_images.is_empty() {
                    let all_imgs = &item.preview_images;
                    for comp in &mut item.components {
                        if comp
                            .preview_image
                            .as_ref()
                            .is_none_or(|img| !Path::new(img).is_file())
                        {
                            comp.preview_image = Self::match_subpackage_preview(
                                &comp.id,
                                &comp.name,
                                &comp.files,
                                all_imgs,
                            );
                        }
                    }
                    for var in &mut item.variants {
                        if var
                            .preview_image
                            .as_ref()
                            .is_none_or(|img| !Path::new(img).is_file())
                        {
                            var.preview_image = Self::match_subpackage_preview(
                                &var.id,
                                &var.name,
                                &var.files,
                                all_imgs,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn match_subpackage_preview(
        id: &str,
        name: &str,
        files: &[String],
        all_images: &[String],
    ) -> Option<String> {
        let safe_id: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        for ext in ["jpg", "png", "webp"] {
            let explicit_name = format!("preview_{safe_id}.{ext}").to_lowercase();
            if let Some(found) = all_images
                .iter()
                .find(|img| img.to_lowercase().ends_with(&explicit_name))
            {
                return Some(found.clone());
            }
        }
        let folder_prefixes: Vec<String> = files
            .iter()
            .filter_map(|f| {
                let norm = f.replace('\\', "/");
                norm.rsplit_once('/').map(|(dir, _)| dir.to_lowercase())
            })
            .filter(|d| !d.is_empty())
            .collect();
        for dir in &folder_prefixes {
            if let Some(found) = all_images.iter().find(|img| {
                let low = img.replace('\\', "/").to_lowercase();
                low.contains(&format!("/{dir}/"))
            }) {
                return Some(found.clone());
            }
        }
        let name_low = name.to_lowercase();
        if !name_low.is_empty() {
            if let Some(found) = all_images.iter().find(|img| {
                Path::new(img)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|st| st.to_lowercase().contains(&name_low))
            }) {
                return Some(found.clone());
            }
        }
        None
    }

    pub fn reconcile_active_state(
        &mut self,
        profile: &super::profiles::GameProfile,
        hash_cache: &super::hash_cache::HashCache,
    ) {
        let game_dir = profile.get_active_game_dir();
        if !game_dir.exists() {
            for mods in self.categories.values_mut() {
                for item in mods.values_mut() {
                    item.is_active = false;
                }
            }
            return;
        }

        if profile.id == "nier_automata" {
            let data_pl = super::storage::resolve_dir_case_insensitive(&game_dir, "data/pl");
            let data_wp = super::storage::resolve_dir_case_insensitive(&game_dir, "data/wp");
            let sk_textures = super::storage::resolve_dir_case_insensitive(
                &game_dir,
                "SK_Res/inject/textures/NieRAutomata.exe",
            );
            let reshade_ini = super::storage::resolve_dir_case_insensitive(&game_dir, "ReShade.ini");

            // 1. Slot 2B
            Self::reconcile_nier_slot(
                &mut self.categories,
                "2B",
                &data_pl,
                &["pl000d.dtt", "pl0000.dtt", "pl000d.dat", "pl0000.dat"],
                hash_cache,
            );

            // 2. Slot A2
            Self::reconcile_nier_slot(
                &mut self.categories,
                "A2",
                &data_pl,
                &["pl010d.dtt", "pl0100.dtt", "pl010d.dat", "pl0100.dat"],
                hash_cache,
            );

            // 3. Slot 9S
            Self::reconcile_nier_slot(
                &mut self.categories,
                "9S",
                &data_pl,
                &["pl020d.dtt", "pl0200.dtt", "pl020d.dat", "pl0200.dat"],
                hash_cache,
            );

            // 4. Weapons
            if let Some(wp_mods) = self.categories.get_mut("Weapon") {
                for item in wp_mods.values_mut() {
                    let mut all_match = false;
                    if data_wp.exists() && !item.files.is_empty() {
                        let mut matches = 0;
                        let mut total = 0;
                        for file_name in &item.files {
                            let f_low = file_name.to_lowercase();
                            if f_low.starts_with("wp")
                                && (f_low.ends_with(".dat") || f_low.ends_with(".dtt"))
                            {
                                total += 1;
                                let active_file = data_wp.join(file_name);
                                let mod_file = Path::new(&item.path).join(file_name);
                                if active_file.exists() && mod_file.exists() {
                                    if let (Some(h1), Some(h2)) = (
                                        hash_cache.get_hash(&active_file),
                                        hash_cache.get_hash(&mod_file),
                                    ) {
                                        if h1 == h2 {
                                            matches += 1;
                                        }
                                    } else {
                                        matches += 1;
                                    }
                                } else if active_file.exists() {
                                    matches += 1;
                                }
                            }
                        }
                        all_match = total > 0 && matches >= total;
                    }
                    item.is_active = all_match;
                }
            }

            // 4b. Reconciliar componentes de Weapon en packs que están en otras categorías (ej: 2B)
            if data_wp.exists() {
                for mods in self.categories.values_mut() {
                    for item in mods.values_mut() {
                        let mod_path = PathBuf::from(&item.path);
                        for comp in &mut item.components {
                            if comp.category == "Weapon" && !comp.files.is_empty() {
                                let mut matches = 0;
                                let mut total = 0;
                                for f in &comp.files {
                                    let f_low = f.to_lowercase();
                                    if f_low.starts_with("wp")
                                        && (f_low.ends_with(".dat") || f_low.ends_with(".dtt"))
                                    {
                                        total += 1;
                                        let active_file = data_wp.join(f);
                                        let mod_file = mod_path.join(f);
                                        if active_file.exists() && mod_file.exists() {
                                            if let (Some(h1), Some(h2)) = (
                                                hash_cache.get_hash(&active_file),
                                                hash_cache.get_hash(&mod_file),
                                            ) {
                                                if h1 == h2 {
                                                    matches += 1;
                                                }
                                            } else {
                                                matches += 1;
                                            }
                                        } else if active_file.exists() {
                                            matches += 1;
                                        }
                                    }
                                }
                                comp.is_active = total > 0 && matches >= total;
                            }
                        }
                    }
                }
            }

            // Check Vortex deployment state
            let vortex_deployment = game_dir.join("vortex.deployment.json");
            let mut vortex_sources: Vec<String> = Vec::new();
            if vortex_deployment.exists() {
                if let Ok(content) = fs::read_to_string(&vortex_deployment) {
                    if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&content) {
                        if let Some(files) = json_val.get("files").and_then(|f| f.as_array()) {
                            for f in files {
                                if let Some(src) = f.get("source").and_then(|s| s.as_str()) {
                                    vortex_sources.push(src.to_lowercase());
                                }
                            }
                        }
                    }
                }
            }

            // 5. Textures (Special K / WAX)
            if let Some(tex_mods) = self.categories.get_mut("Texture") {
                for item in tex_mods.values_mut() {
                    let mut is_active = false;

                    // 1. Check if source archive is deployed by Vortex
                    if let Some(ref src) = item.source_archive {
                        let src_low = Path::new(src)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_lowercase();
                        if !src_low.is_empty()
                            && vortex_sources
                                .iter()
                                .any(|v| v.contains(&src_low) || src_low.contains(v))
                        {
                            is_active = true;
                        }
                    }

                    // 2. Check named mod folder in SK_Res
                    if !is_active {
                        let mod_folder = sk_textures.join(&item.name);
                        if mod_folder.exists() && mod_folder.is_dir() {
                            if let Ok(entries) = fs::read_dir(&mod_folder) {
                                let count = entries
                                    .flatten()
                                    .filter(|e| {
                                        e.path()
                                            .extension()
                                            .and_then(|s| s.to_str())
                                            .map(|s| s.eq_ignore_ascii_case("dds"))
                                            .unwrap_or(false)
                                    })
                                    .count();
                                if count > 0 {
                                    is_active = true;
                                }
                            }
                        }
                    }

                    // 3. Deep search for sample DDS files in SK_Res directory tree
                    if !is_active && sk_textures.exists() {
                        if let Some(s_file) = item
                            .files
                            .iter()
                            .find(|f| f.to_lowercase().ends_with(".dds"))
                        {
                            if Self::find_file_recursive(&sk_textures, s_file, 8) {
                                is_active = true;
                            }
                        }
                    }
                    item.is_active = is_active;
                }
            }

            // 6. ReShade
            if let Some(rs_mods) = self.categories.get_mut("ReShade") {
                let mut active_preset = String::new();
                if reshade_ini.exists() {
                    if let Ok(content) = fs::read_to_string(&reshade_ini) {
                        for line in content.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("CurrentPresetPath=")
                                || trimmed.starts_with("PresetPath=")
                            {
                                let path_val = trimmed.split('=').nth(1).unwrap_or("").trim();
                                if let Some(fn_str) =
                                    Path::new(path_val).file_name().and_then(|s| s.to_str())
                                {
                                    active_preset = fn_str.to_string();
                                }
                            }
                        }
                    }
                }
                for item in rs_mods.values_mut() {
                    item.is_active = !active_preset.is_empty()
                        && (item
                            .files
                            .iter()
                            .any(|f| f.eq_ignore_ascii_case(&active_preset))
                            || item
                                .name
                                .to_lowercase()
                                .contains(&active_preset.to_lowercase().replace(".ini", "")));
                }
            }
        } else {
            // Generic profile reconciliation (incluye Alice: Madness Returns)
            for cat in &profile.categories {
                if let Some(cat_mods) = self.categories.get_mut(&cat.id) {
                    let target_dir = if cat.target_dir.is_empty() {
                        game_dir.clone()
                    } else {
                        game_dir.join(&cat.target_dir)
                    };
                    for item in cat_mods.values_mut() {
                        let mut active = false;
                        if target_dir.exists() && !item.files.is_empty() {
                            let mod_folder = PathBuf::from(&item.path);
                            // Filtrar solo archivos reales del mod (ignorar subdirectorios, documentación y vistas previas)
                            let meaningful_files: Vec<&String> = item
                                .files
                                .iter()
                                .filter(|f| {
                                    let f_low = f.to_lowercase();
                                    if f_low.starts_with("preview.")
                                        || f_low.ends_with(".txt")
                                        || f_low.ends_with(".md")
                                        || f_low.ends_with(".rtf")
                                    {
                                        return false;
                                    }
                                    let p = mod_folder.join(f);
                                    if p.exists() {
                                        p.is_file()
                                    } else {
                                        Path::new(f).extension().is_some()
                                    }
                                })
                                .collect();

                            if !meaningful_files.is_empty() {
                                let mut matches = 0;
                                for f in &meaningful_files {
                                    let target_file = target_dir.join(f);
                                    let mod_file = mod_folder.join(f);
                                    if target_file.is_file() && mod_file.is_file() {
                                        if let (Some(h_target), Some(h_mod)) = (
                                            hash_cache.get_hash(&target_file),
                                            hash_cache.get_hash(&mod_file),
                                        ) {
                                            if h_target == h_mod {
                                                matches += 1;
                                            }
                                        }
                                    }
                                }
                                if matches == meaningful_files.len() {
                                    active = true;
                                }
                            }
                        }
                        item.is_active = active;
                    }
                }
            }
        }
        super::installer::ModInstaller::reconcile_deployments(profile, self, hash_cache);
    }

    fn reconcile_nier_slot(
        categories: &mut HashMap<String, HashMap<String, ModItem>>,
        category: &str,
        data_pl: &Path,
        primary_candidates: &[&str],
        hash_cache: &super::hash_cache::HashCache,
    ) {
        let mut active_path = None;
        for cand in primary_candidates {
            let p = data_pl.join(cand);
            if p.exists() && p.is_file() {
                active_path = Some(p);
                break;
            }
        }

        let cat_mods = match categories.get_mut(category) {
            Some(m) => m,
            None => return,
        };

        let current_hash = active_path.as_ref().and_then(|p| hash_cache.get_hash(p));

        for item in cat_mods.values_mut() {
            item.is_active = false;
        }

        let mut matched = false;
        // 1. Primero intentar emparejar con mods importados oficiales (!is_adopted)
        if let (Some(c_hash), Some(a_path)) = (&current_hash, &active_path) {
            if let Some(fname) = a_path.file_name() {
                for item in cat_mods.values_mut() {
                    if !item.is_adopted {
                        let mod_target = Path::new(&item.path).join(fname);
                        if mod_target.exists() && mod_target.is_file() {
                            if let Some(m_hash) = hash_cache.get_hash(&mod_target) {
                                if &m_hash == c_hash {
                                    item.is_active = true;
                                    matched = true;
                                    break;
                                }
                            }
                        }
                    }
                }

                // 2. Si no hubo coincidencia con importados, emparejar con mod adoptado
                if !matched {
                    for item in cat_mods.values_mut() {
                        let mod_target = Path::new(&item.path).join(fname);
                        if mod_target.exists() && mod_target.is_file() {
                            if let Some(m_hash) = hash_cache.get_hash(&mod_target) {
                                if &m_hash == c_hash {
                                    item.is_active = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn find_file_recursive(dir: &Path, filename: &str, depth: usize) -> bool {
        if depth == 0 {
            return false;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        if name.eq_ignore_ascii_case(filename) {
                            return true;
                        }
                    }
                } else if p.is_dir() {
                    if Self::find_file_recursive(&p, filename, depth - 1) {
                        return true;
                    }
                }
            }
        }
        false
    }
}
