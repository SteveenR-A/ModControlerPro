use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use super::catalog::{ModComponent, ModVariant};
use super::profiles::GameProfile;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileMapping {
    pub internal_path: String,
    pub target_relative_path: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ModProposal {
    pub archive_path: String,
    pub clean_name: String,
    pub primary_category: String,
    pub confidence: f32,
    pub file_mappings: Vec<FileMapping>,
    pub total_files: usize,
    pub is_flat_structure: bool,
    #[serde(default)]
    pub components: Vec<ModComponent>,
    #[serde(default)]
    pub variants: Vec<ModVariant>,
}

pub struct ModDetector;

impl ModDetector {
    pub fn clean_mod_name(stem: &str) -> String {
        use std::sync::OnceLock;
        static RE_NEXUS_TS: OnceLock<Regex> = OnceLock::new();
        static RE_DATE: OnceLock<Regex> = OnceLock::new();
        static RE_NEXUS_SUFFIX: OnceLock<Regex> = OnceLock::new();
        static RE_HASH: OnceLock<Regex> = OnceLock::new();
        static RE_OPEN_PAREN: OnceLock<Regex> = OnceLock::new();
        static RE_CLOSE_PAREN: OnceLock<Regex> = OnceLock::new();
        static RE_UNDERSCORES: OnceLock<Regex> = OnceLock::new();
        static RE_SPACES: OnceLock<Regex> = OnceLock::new();

        let re_nexus_ts = RE_NEXUS_TS.get_or_init(|| {
            Regex::new(r"\s+\d+\s+\d+\s+\d{4}-\d{2}-\d{2}T[\d\-Zz]+\s+[a-zA-Z0-9]+").unwrap()
        });
        let re_date = RE_DATE
            .get_or_init(|| Regex::new(r"[\s_]\d{4}[-_]\d{2}[-_]\d{2}(T[\d\-Zz]+)?").unwrap());
        let re_nexus_suffix = RE_NEXUS_SUFFIX.get_or_init(|| Regex::new(r"-\d+-\d+.*$").unwrap());
        let re_hash = RE_HASH.get_or_init(|| Regex::new(r"[\s_\-][a-fA-F0-9]{10,}$").unwrap());
        let re_open_paren = RE_OPEN_PAREN.get_or_init(|| Regex::new(r"([a-zA-Z0-9])\(").unwrap());
        let re_close_paren =
            RE_CLOSE_PAREN.get_or_init(|| Regex::new(r"\)([a-zA-Z0-9])").unwrap());
        let re_underscores = RE_UNDERSCORES.get_or_init(|| Regex::new(r"[_]+").unwrap());
        let re_spaces = RE_SPACES.get_or_init(|| Regex::new(r"\s{2,}").unwrap());

        let mut name = stem.to_string();
        name = re_nexus_ts.replace_all(&name, "").into_owned();
        name = re_date.replace_all(&name, "").into_owned();
        name = re_nexus_suffix.replace_all(&name, "").into_owned();
        name = re_hash.replace_all(&name, "").into_owned();
        name = re_open_paren.replace_all(&name, "$1 (").into_owned();
        name = re_close_paren.replace_all(&name, ") $1").into_owned();
        name = re_underscores.replace_all(&name, " ").into_owned();
        name = re_spaces.replace_all(&name, " ").into_owned();

        let clean = name.trim().to_string();
        if clean.is_empty() {
            stem.to_string()
        } else {
            clean
        }
    }

    pub fn analyze_entries(
        entries: &[String],
        profile: &GameProfile,
        archive_path: &str,
    ) -> ModProposal {
        let path_obj = Path::new(archive_path);
        let stem = path_obj
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Mod");
        let clean_name = Self::clean_mod_name(stem);

        let mut category_scores: HashMap<String, f32> = HashMap::new();
        let mut file_mappings: Vec<FileMapping> = Vec::new();
        let mut has_flat_files = false;

        // Normalizar rutas internas y descartar entradas que solo representan carpetas
        let cleaned_entries: Vec<String> = entries
            .iter()
            .filter(|e| !e.ends_with('/') && !e.ends_with('\\'))
            .map(|e| e.replace('\\', "/").trim_matches('/').to_string())
            .filter(|e| !e.is_empty())
            .collect();
        let norm_entries: Vec<(String, String)> = cleaned_entries
            .iter()
            .enumerate()
            .filter(|(idx, norm)| {
                let prefix = format!("{norm}/");
                !cleaned_entries
                    .iter()
                    .enumerate()
                    .any(|(j, other)| j != *idx && other.starts_with(&prefix))
            })
            .map(|(_, norm)| {
                let filename = norm.split('/').last().unwrap_or("").to_string();
                (norm.clone(), filename)
            })
            .collect();

        // 1. Análisis heurístico según receta declarativa o motor del juego
        if let Some(recipe) = profile
            .recipe
            .as_ref()
            .filter(|r| !r.install_rules.is_empty() && r.is_supported_schema())
        {
            Self::analyze_recipe_entries(
                &norm_entries,
                &clean_name,
                profile,
                recipe,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else {
            match profile.engine {
                super::profiles::GameEngineKind::PlatinumNier => {
                    Self::analyze_nier_entries(
                        &norm_entries,
                        &clean_name,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::PlatinumReplicant => {
                    Self::analyze_replicant_entries(
                        &norm_entries,
                        &clean_name,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::FromSoft => {
                    Self::analyze_elden_entries(
                        &norm_entries,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::Unreal3 => {
                    Self::analyze_alice_entries(
                        &norm_entries,
                        &clean_name,
                        profile,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::Unreal => {
                    Self::analyze_unreal_entries(
                        &norm_entries,
                        &clean_name,
                        profile,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::Unity => {
                    Self::analyze_unity_entries(
                        &norm_entries,
                        profile,
                        &mut category_scores,
                        &mut file_mappings,
                        &mut has_flat_files,
                    );
                }
                super::profiles::GameEngineKind::Generic => {
                    if profile.id == "black_myth_wukong" {
                        Self::analyze_wukong_entries(
                            &norm_entries,
                            &mut category_scores,
                            &mut file_mappings,
                            &mut has_flat_files,
                        );
                    } else {
                        Self::analyze_generic_entries(
                            &norm_entries,
                            profile,
                            &mut category_scores,
                            &mut file_mappings,
                            &mut has_flat_files,
                        );
                    }
                }
            }
        }

        // Determinar categoría primaria con mayor score
        let mut best_cat = profile
            .categories
            .first()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "Other".to_string());
        let mut highest_score = 0.0f32;

        for (cat, score) in &category_scores {
            if *score > highest_score {
                highest_score = *score;
                best_cat = cat.clone();
            }
        }

        let confidence = if norm_entries.is_empty() {
            0.0
        } else {
            (highest_score / (norm_entries.len() as f32 * 10.0)).clamp(0.4, 1.0)
        };

        let (components, variants) =
            Self::detect_components_and_variants(&file_mappings, &norm_entries, profile);

        ModProposal {
            archive_path: archive_path.to_string(),
            clean_name,
            primary_category: best_cat,
            confidence,
            total_files: file_mappings.len(),
            file_mappings,
            is_flat_structure: has_flat_files,
            components,
            variants,
        }
    }

    fn is_image_filename(filename: &str) -> bool {
        let l = filename.to_lowercase();
        l.ends_with(".png")
            || l.ends_with(".jpg")
            || l.ends_with(".jpeg")
            || l.ends_with(".webp")
            || l.ends_with(".bmp")
            || l.ends_with(".gif")
    }

    fn strip_single_wrapper(entries: &[(String, String)]) -> Vec<(String, String)> {
        let mut root: Option<String> = None;
        for (norm, _) in entries {
            let trimmed = norm.trim_start_matches('/');
            let Some((head, _)) = trimmed.split_once('/') else {
                root = None;
                break;
            };
            if head.is_empty() {
                root = None;
                break;
            }
            match &root {
                Some(r) if !r.eq_ignore_ascii_case(head) => {
                    root = None;
                    break;
                }
                None => root = Some(head.to_string()),
                _ => {}
            }
        }
        if let Some(r) = root {
            let prefix = format!("{r}/");
            entries
                .iter()
                .map(|(norm, fname)| {
                    let trimmed = norm.trim_start_matches('/');
                    let stripped = trimmed
                        .strip_prefix(&prefix)
                        .unwrap_or(trimmed)
                        .to_string();
                    (stripped, fname.clone())
                })
                .collect()
        } else {
            entries.to_vec()
        }
    }

    pub fn detect_components_and_variants(
        file_mappings: &[FileMapping],
        entries: &[(String, String)],
        profile: &GameProfile,
    ) -> (Vec<ModComponent>, Vec<ModVariant>) {
        let mut components: Vec<ModComponent> = Vec::new();
        let mut variants: Vec<ModVariant> = Vec::new();

        // 1. Detección de Componentes (Separación Trajes / Armas para NieR)
        let mut outfit_files: Vec<String> = Vec::new();
        let mut outfit_cat = "2B".to_string();
        let mut weapon_files: Vec<String> = Vec::new();

        for m in file_mappings {
            let l = m.file_name.to_lowercase();
            if l.starts_with("pl00") {
                outfit_files.push(m.file_name.clone());
                outfit_cat = "2B".to_string();
            } else if l.starts_with("pl01") {
                outfit_files.push(m.file_name.clone());
                outfit_cat = "A2".to_string();
            } else if l.starts_with("pl02") {
                outfit_files.push(m.file_name.clone());
                outfit_cat = "9S".to_string();
            } else if l.starts_with("wp") {
                weapon_files.push(m.file_name.clone());
            }
        }

        // Si hay mezcla de trajes y armas, creamos componentes individuales
        if !outfit_files.is_empty() && !weapon_files.is_empty() {
            components.push(ModComponent {
                id: "comp_outfit".to_string(),
                name: format!("Vestimenta / Aspecto ({})", outfit_cat),
                category: outfit_cat,
                files: outfit_files,
                is_active: true,
                preview_image: None,
                ..Default::default()
            });
            components.push(ModComponent {
                id: "comp_weapon".to_string(),
                name: "Armas Temáticas".to_string(),
                category: "Weapon".to_string(),
                files: weapon_files,
                is_active: true,
                preview_image: None,
                ..Default::default()
            });
        }

        // 2. Detección de Variantes o Sub-paquetes modulares por subcarpetas / bundles
        let stripped = Self::strip_single_wrapper(entries);
        let mut folder_groups: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (norm, filename) in &stripped {
            if Self::is_image_filename(filename) {
                continue;
            }
            let fl = filename.to_lowercase();
            if fl == "readme.txt" || fl == "readme.md" || fl == "changelog.txt" || fl == "license.txt" {
                continue;
            }
            let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
            if parts.len() >= 2 {
                let folder = parts[0].trim();
                let f_low = folder.to_lowercase();
                if matches!(
                    f_low.as_str(),
                    "sb" | "content" | "paks" | "~mods" | "logicmods" | "binaries" | "win64" | "win32" | "ue4ss" | "data" | "mod"
                ) {
                    continue;
                }
                folder_groups
                    .entry(folder.to_string())
                    .or_default()
                    .push((norm.clone(), filename.clone()));
            }
        }

        let variant_keywords = [
            "skirt", "color", "ver", "alt", "skin", "falda", "v1", "v2", "with ", "no ",
            "body", "barefoot", "heels", "pubic", "nude", "topless", "slim", "curvy",
            "stockings", "original", "default", "hat", "hair",
        ];

        if folder_groups.len() >= 2 {
            let mut sorted_groups: Vec<_> = folder_groups.into_iter().collect();
            sorted_groups.sort_by(|a, b| a.0.cmp(&b.0));

            let has_variant_keywords = sorted_groups.iter().any(|(folder_name, _)| {
                let f_low = folder_name.to_lowercase();
                variant_keywords.iter().any(|kw| f_low.contains(kw))
            });

            // Check if different folders produce identical filenames (conflicting replacements => Variants)
            let mut seen_filenames: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut has_filename_collision = false;
            for (_, items) in &sorted_groups {
                let mut folder_unique = std::collections::HashSet::new();
                for (_, fname) in items {
                    folder_unique.insert(fname.to_lowercase());
                }
                for fname in folder_unique {
                    if !seen_filenames.insert(fname) {
                        has_filename_collision = true;
                        break;
                    }
                }
                if has_filename_collision {
                    break;
                }
            }

            if has_variant_keywords || has_filename_collision {
                for (idx, (folder_name, items)) in sorted_groups.into_iter().enumerate() {
                    variants.push(ModVariant {
                        id: format!("var_{idx}"),
                        name: folder_name,
                        files: items.into_iter().map(|(_, f)| f).collect(),
                        preview_image: None,
                    });
                }
            } else if components.is_empty() {
                let default_cat = profile
                    .categories
                    .first()
                    .map(|c| c.id.clone())
                    .unwrap_or_else(|| "Paks".to_string());
                for (idx, (folder_name, items)) in sorted_groups.into_iter().enumerate() {
                    let comp_cat = items
                        .iter()
                        .find_map(|(_, fname)| {
                            let l = fname.to_lowercase();
                            if l.ends_with(".lua") || l.ends_with(".dll") || l.ends_with(".asi") {
                                profile
                                    .categories
                                    .iter()
                                    .find(|c| c.id == "UE4SS" || c.id == "Plugins")
                                    .map(|c| c.id.clone())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| default_cat.clone());
                    components.push(ModComponent {
                        id: format!("pkg_{idx}"),
                        name: folder_name,
                        category: comp_cat,
                        files: items.into_iter().map(|(rel, _)| rel).collect(),
                        is_active: true,
                        preview_image: None,
                        ..Default::default()
                    });
                }
            }
        } else if components.is_empty()
            && matches!(profile.engine, super::profiles::GameEngineKind::Unreal)
        {
            // Group flat or single-folder Unreal archives with >= 2 independent .pak stems into toggleable packages
            let mut pak_bundles: HashMap<String, Vec<String>> = HashMap::new();
            for m in file_mappings {
                let l = m.file_name.to_lowercase();
                if l.ends_with(".pak") || l.ends_with(".ucas") || l.ends_with(".utoc") || l.ends_with(".sig") {
                    let stem = Path::new(&m.file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&m.file_name)
                        .to_string();
                    pak_bundles.entry(stem).or_default().push(m.file_name.clone());
                }
            }
            if pak_bundles.len() >= 2 {
                let default_cat = profile
                    .categories
                    .iter()
                    .find(|c| c.id == "Paks")
                    .or_else(|| profile.categories.first())
                    .map(|c| c.id.clone())
                    .unwrap_or_else(|| "Paks".to_string());
                let mut sorted_bundles: Vec<_> = pak_bundles.into_iter().collect();
                sorted_bundles.sort_by(|a, b| a.0.cmp(&b.0));
                for (idx, (stem, files)) in sorted_bundles.into_iter().enumerate() {
                    components.push(ModComponent {
                        id: format!("pak_{idx}"),
                        name: stem.replace('_', " "),
                        category: default_cat.clone(),
                        files,
                        is_active: true,
                        preview_image: None,
                        ..Default::default()
                    });
                }
            }
        }

        (components, variants)
    }

    fn analyze_nier_entries(
        entries: &[(String, String)],
        clean_name: &str,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        has_flat_files: &mut bool,
    ) {
        // Verificar si es un preset de ReShade
        let is_reshade = entries.iter().any(|(norm, fn_low)| {
            let l = fn_low.to_lowercase();
            (l.ends_with(".ini")
                && (l.contains("reshade") || l.contains("fantasy") || l.contains("preset")))
                || norm.to_lowercase().contains("reshade-shaders")
                || l.ends_with(".fx")
                || l.ends_with(".fxh")
        });

        if is_reshade {
            *category_scores.entry("ReShade".to_string()).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                let norm_l = norm.to_lowercase();
                if l.ends_with(".ini") && !l.starts_with("readme") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: filename.clone(),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".fx") || l.ends_with(".fxh") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Shaders/{}", filename),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".dds")
                    && (norm_l.contains("reshade") || norm_l.contains("textures"))
                {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Textures/{}", filename),
                        file_name: filename.clone(),
                    });
                }
            }
            return;
        }

        // Verificar si es un plugin o fix de motor (ej: Automata-LodMod, WAX, Wolf's Limit Break)
        let is_plugin = entries.iter().any(|(_norm, fn_low)| {
            let l = fn_low.to_lowercase();
            l.contains("lodmod")
                || l.contains("wax")
                || l.contains("limit break")
                || l.contains("limitbreak")
                || l == "nierautomata.exe"
                || l == "xinput1_4.dll"
                || l == "dinput8.dll"
                || l == "dxgi.dll"
                || l.ends_with(".asi")
        }) || clean_name.to_lowercase().contains("limit break")
            || clean_name.to_lowercase().contains("limitbreak")
            || clean_name.to_lowercase().contains("wax")
            || clean_name.to_lowercase().contains("lodmod");

        if is_plugin {
            *category_scores.entry("Plugins".to_string()).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                let norm_l = norm.to_lowercase();

                if norm_l.starts_with("wax/") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: norm.clone(),
                        file_name: filename.clone(),
                    });
                } else if l.contains("lodmod")
                    || l.contains("wax")
                    || l.contains("limit")
                    || l == "nierautomata.exe"
                    || l == "xinput1_4.dll"
                    || l == "dinput8.dll"
                    || l == "dxgi.dll"
                    || l.ends_with(".asi")
                    || l.ends_with(".dll")
                    || l.ends_with(".ini")
                    || l.ends_with(".exe")
                {
                    let target_name = if l == "xinput1_4.dll" {
                        "dinput8.dll".to_string()
                    } else if l == "wax.dll" {
                        // En NieR: Automata, WAX se puede inyectar como dxgi.dll para coexistir limpiamente con LodMod
                        "dxgi.dll".to_string()
                    } else if l == "nierautomata.exe" {
                        "NieRAutomata.exe".to_string()
                    } else {
                        filename.clone()
                    };
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: target_name.clone(),
                        file_name: target_name,
                    });
                }
            }
            return;
        }

        // Inspeccionar archivos de personajes, armas y texturas
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            let is_in_correct_data_pl = norm.to_lowercase().contains("data/pl/");

            // 1. Trajes de 2B: pl000d, pl0000, pl001d, pl0010
            if l.starts_with("pl000d.")
                || l.starts_with("pl0000.")
                || l.starts_with("pl001d.")
                || l.starts_with("pl0010.")
            {
                *category_scores.entry("2B".to_string()).or_insert(0.0) += 50.0;
                if !is_in_correct_data_pl {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/pl/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // 2. Trajes de A2: pl0100, pl010d, pl0110, pl011d
            else if l.starts_with("pl010d.")
                || l.starts_with("pl0100.")
                || l.starts_with("pl011d.")
                || l.starts_with("pl0110.")
            {
                *category_scores.entry("A2".to_string()).or_insert(0.0) += 50.0;
                if !is_in_correct_data_pl {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/pl/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // 3. Trajes de 9S: pl0200, pl020d, pl0210, pl021d
            else if l.starts_with("pl020d.")
                || l.starts_with("pl0200.")
                || l.starts_with("pl021d.")
                || l.starts_with("pl0210.")
            {
                *category_scores.entry("9S".to_string()).or_insert(0.0) += 50.0;
                if !is_in_correct_data_pl {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/pl/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // 4. Otros modelos pl generales -> 2B por defecto
            else if l.starts_with("pl") && (l.ends_with(".dat") || l.ends_with(".dtt")) {
                *category_scores.entry("2B".to_string()).or_insert(0.0) += 30.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/pl/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // 5. Armas (wp*.dat, wp*.dtt)
            else if l.starts_with("wp") && (l.ends_with(".dat") || l.ends_with(".dtt")) {
                *category_scores.entry("Weapon".to_string()).or_insert(0.0) += 40.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/wp/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // 6. Texturas Special K (.dds)
            else if l.ends_with(".dds") {
                *category_scores.entry("Texture".to_string()).or_insert(0.0) += 5.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!(
                        "SK_Res/inject/textures/NieRAutomata.exe/{}/{}",
                        clean_name, filename
                    ),
                    file_name: filename.clone(),
                });
            }
            // 7. Imágenes de vista previa empaquetadas en el zip (preview.png, cover.jpg, etc.)
            else if l.ends_with(".png")
                || l.ends_with(".jpg")
                || l.ends_with(".jpeg")
                || l.ends_with(".webp")
                || l.ends_with(".bmp")
            {
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: filename.clone(),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn analyze_replicant_entries(
        entries: &[(String, String)],
        clean_name: &str,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        has_flat_files: &mut bool,
    ) {
        // 1. ReShade check
        let is_reshade = entries.iter().any(|(norm, fn_low)| {
            let l = fn_low.to_lowercase();
            (l.ends_with(".ini")
                && (l.contains("reshade")
                    || l.contains("preset")
                    || l.contains("color")
                    || l.contains("nier")))
                || norm.to_lowercase().contains("reshade-shaders")
                || l.ends_with(".fx")
                || l.ends_with(".fxh")
        });

        if is_reshade {
            *category_scores.entry("ReShade".to_string()).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                let norm_l = norm.to_lowercase();
                if l.ends_with(".ini") && !l.starts_with("readme") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: filename.clone(),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".fx") || l.ends_with(".fxh") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Shaders/{}", filename),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".dds")
                    && (norm_l.contains("reshade") || norm_l.contains("textures"))
                {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Textures/{}", filename),
                        file_name: filename.clone(),
                    });
                }
            }
            return;
        }

        // 2. Plugins / Special K check (dxgi.dll, dinput8.dll, *.asi)
        let is_plugin = entries.iter().any(|(_norm, fn_low)| {
            let l = fn_low.to_lowercase();
            l == "dxgi.dll"
                || l == "dinput8.dll"
                || l == "specialk64.dll"
                || l.ends_with(".asi")
                || l == "dxgi.ini"
        });

        if is_plugin {
            *category_scores.entry("Plugins".to_string()).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                if l == "dxgi.dll"
                    || l == "dinput8.dll"
                    || l == "specialk64.dll"
                    || l.ends_with(".asi")
                    || l.ends_with(".dll")
                    || l.ends_with(".ini")
                {
                    let target_name = if l == "specialk64.dll" {
                        "dxgi.dll".to_string()
                    } else {
                        filename.clone()
                    };
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: target_name.clone(),
                        file_name: target_name,
                    });
                }
            }
            return;
        }

        // 3. Inspección de archivos y rutas
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            let norm_l = norm.to_lowercase();

            // Special K Textures (.dds)
            if l.ends_with(".dds") {
                *category_scores.entry("Texture".to_string()).or_insert(0.0) += 15.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!(
                        "SK_Res/inject/textures/NieR Replicant ver.1.22474487139.exe/{}/{}",
                        clean_name, filename
                    ),
                    file_name: filename.clone(),
                });
            }
            // Armas (wp*.*, data/wp, weapon)
            else if l.starts_with("wp") || norm_l.contains("/wp/") || norm_l.contains("weapon") {
                *category_scores.entry("Weapon".to_string()).or_insert(0.0) += 30.0;
                if !norm_l.contains("data/wp") {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/wp/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // Player / Animaciones (pl*.*, data/pl)
            else if (l.starts_with("pl")
                && (l.ends_with(".dat") || l.ends_with(".dtt") || l.ends_with(".arc")))
                || norm_l.contains("/pl/")
            {
                *category_scores.entry("Pl".to_string()).or_insert(0.0) += 25.0;
                if !norm_l.contains("data/pl") {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/pl/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // Personajes / Modelos (data/chr, chr*, nier, kaine, emil, papa, etc.)
            else if norm_l.contains("chr")
                || l.starts_with("chr")
                || norm_l.contains("nier")
                || norm_l.contains("kaine")
                || norm_l.contains("emil")
                || norm_l.contains("papa")
            {
                *category_scores.entry("Chr".to_string()).or_insert(0.0) += 30.0;
                if !norm_l.contains("data/chr") {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/chr/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // Archivos .arc generales
            else if l.ends_with(".arc") {
                *category_scores.entry("Data".to_string()).or_insert(0.0) += 20.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/{}", filename),
                    file_name: filename.clone(),
                });
            }
            // Imágenes de vista previa
            else if l.ends_with(".png")
                || l.ends_with(".jpg")
                || l.ends_with(".jpeg")
                || l.ends_with(".webp")
                || l.ends_with(".bmp")
            {
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: filename.clone(),
                    file_name: filename.clone(),
                });
            }
            // Otros archivos
            else {
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("data/{}", filename),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn analyze_wukong_entries(
        entries: &[(String, String)],
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        has_flat_files: &mut bool,
    ) {
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            if l.ends_with(".pak") || l.ends_with(".ucas") || l.ends_with(".utoc") {
                *category_scores.entry("Paks".to_string()).or_insert(0.0) += 10.0;
                let has_tilde_mods = norm.contains("~mods");
                if !has_tilde_mods {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("b1/Content/Paks/~mods/{}", filename),
                    file_name: filename.clone(),
                });
            } else if l.ends_with(".ini") {
                *category_scores.entry("Config".to_string()).or_insert(0.0) += 5.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("b1/Saved/Config/Windows/{}", filename),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn analyze_elden_entries(
        entries: &[(String, String)],
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        has_flat_files: &mut bool,
    ) {
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            if l.starts_with("c")
                && (l.ends_with(".dcx") || l.ends_with(".chrbnd") || l.ends_with(".chrbnd.dcx"))
            {
                *category_scores.entry("Chr".to_string()).or_insert(0.0) += 10.0;
                if !norm.contains("mod/chr") {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("mod/chr/{}", filename),
                    file_name: filename.clone(),
                });
            } else if l.starts_with("wp")
                && (l.ends_with(".dcx") || l.ends_with(".partsbnd") || l.ends_with(".partsbnd.dcx"))
            {
                *category_scores.entry("Parts".to_string()).or_insert(0.0) += 10.0;
                if !norm.contains("mod/parts") {
                    *has_flat_files = true;
                }
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("mod/parts/{}", filename),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn analyze_alice_entries(
        entries: &[(String, String)],
        clean_name: &str,
        profile: &GameProfile,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        let is_reshade = entries.iter().any(|(_norm, fn_low)| {
            let l = fn_low.to_lowercase();
            l.ends_with(".fx") || l.ends_with(".fxh") || l == "reshade.ini"
        }) || clean_name.to_lowercase().contains("reshade");

        if is_reshade {
            *category_scores.entry("ReShade".to_string()).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                let norm_l = norm.to_lowercase();
                if l.ends_with(".ini") && !l.starts_with("readme") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: filename.clone(),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".fx") || l.ends_with(".fxh") {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Shaders/{}", filename),
                        file_name: filename.clone(),
                    });
                } else if l.ends_with(".dds")
                    && (norm_l.contains("reshade") || norm_l.contains("textures"))
                {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: format!("reshade-shaders/Textures/{}", filename),
                        file_name: filename.clone(),
                    });
                } else {
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: filename.clone(),
                        file_name: filename.clone(),
                    });
                }
            }
            return;
        }

        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            let norm_l = norm.to_lowercase();

            if l.ends_with(".upk") {
                *category_scores.entry("Packages".to_string()).or_insert(0.0) += 20.0;
                let rel = if let Some(pos) = norm_l.find("cookedpc/") {
                    norm[pos + 9..].to_string()
                } else {
                    filename.clone()
                };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("AliceGame/CookedPC/{}", rel),
                    file_name: filename.clone(),
                });
            } else if l.ends_with(".tpf") || l.ends_with(".def") || l == "texmod.exe" {
                *category_scores.entry("TexMod".to_string()).or_insert(0.0) += 20.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("Binaries/Win32/{}", filename),
                    file_name: filename.clone(),
                });
            } else if l.ends_with(".ini") {
                *category_scores.entry("Config".to_string()).or_insert(0.0) += 15.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("AliceGame/Config/{}", filename),
                    file_name: filename.clone(),
                });
            } else if l.ends_with(".dll") || l.ends_with(".asi") {
                *category_scores.entry("Plugins".to_string()).or_insert(0.0) += 20.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("Binaries/Win32/{}", filename),
                    file_name: filename.clone(),
                });
            } else {
                let first_cat = profile
                    .categories
                    .first()
                    .map(|c| c.id.clone())
                    .unwrap_or_else(|| "Packages".to_string());
                *category_scores.entry(first_cat).or_insert(0.0) += 1.0;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: filename.clone(),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn strip_unreal_prefix<'a>(norm: &'a str, target_dir: &str) -> &'a str {
        let norm_trimmed = norm.trim_start_matches('/');
        let norm_low = norm_trimmed.to_lowercase();
        let target_low = target_dir.trim_matches('/').to_lowercase();

        if !target_low.is_empty() {
            let needle = format!("{target_low}/");
            if let Some(pos) = norm_low.find(&needle) {
                return &norm_trimmed[pos + needle.len()..];
            }
        }

        for marker in [
            "content/paks/~mods/",
            "content/paks/logicmods/",
            "paks/~mods/",
            "paks/logicmods/",
            "~mods/",
            "logicmods/",
            "binaries/win64/",
        ] {
            if let Some(pos) = norm_low.find(marker) {
                return &norm_trimmed[pos + marker.len()..];
            }
        }

        norm_trimmed
    }

    fn analyze_unreal_entries(
        entries: &[(String, String)],
        clean_name: &str,
        profile: &GameProfile,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        let paks_cat = profile
            .categories
            .iter()
            .find(|c| c.id == "Paks" || c.target_dir.to_lowercase().contains("~mods"))
            .or_else(|| profile.categories.first());
        let paks_cat_id = paks_cat
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "Paks".to_string());
        let paks_target = paks_cat
            .map(|c| c.target_dir.trim_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "~mods".to_string());

        let logic_cat = profile
            .categories
            .iter()
            .find(|c| c.id == "LogicMods" || c.target_dir.to_lowercase().contains("logicmods"));
        let logic_cat_id = logic_cat
            .map(|c| c.id.clone())
            .unwrap_or_else(|| paks_cat_id.clone());
        let logic_target = logic_cat
            .map(|c| c.target_dir.trim_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| paks_target.replace("~mods", "LogicMods"));

        let ue4ss_cat = profile
            .categories
            .iter()
            .find(|c| c.id == "UE4SS" || c.id == "Plugins");
        let ue4ss_cat_id = ue4ss_cat
            .map(|c| c.id.clone())
            .unwrap_or_else(|| paks_cat_id.clone());
        let ue4ss_target = ue4ss_cat
            .map(|c| c.target_dir.trim_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Binaries/Win64".to_string());

        let reshade_cat = profile.categories.iter().find(|c| c.id == "ReShade");
        let reshade_cat_id = reshade_cat
            .map(|c| c.id.clone())
            .unwrap_or_else(|| ue4ss_cat_id.clone());
        let reshade_target = reshade_cat
            .map(|c| c.target_dir.trim_matches('/').to_string())
            .unwrap_or_default();

        let is_reshade = entries.iter().any(|(_norm, fname)| {
            let l = fname.to_lowercase();
            l.ends_with(".fx") || l.ends_with(".fxh") || l == "reshade.ini"
        }) || clean_name.to_lowercase().contains("reshade");

        if is_reshade {
            *category_scores.entry(reshade_cat_id).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let l = filename.to_lowercase();
                let norm_l = norm.to_lowercase();
                let rel = if l.ends_with(".fx") || l.ends_with(".fxh") {
                    format!("reshade-shaders/Shaders/{filename}")
                } else if l.ends_with(".dds")
                    && (norm_l.contains("reshade") || norm_l.contains("textures"))
                {
                    format!("reshade-shaders/Textures/{filename}")
                } else if l.ends_with(".ini") || l.ends_with(".dll") {
                    filename.clone()
                } else {
                    continue;
                };
                let target_relative_path = if reshade_target.is_empty() {
                    rel
                } else {
                    format!("{reshade_target}/{rel}")
                };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path,
                    file_name: filename.clone(),
                });
            }
            return;
        }

        let has_real_mod_files = entries.iter().any(|(norm, fname)| {
            let l = fname.to_lowercase();
            let nl = norm.to_lowercase();
            l.ends_with(".pak")
                || l.ends_with(".ucas")
                || l.ends_with(".utoc")
                || l.ends_with(".sig")
                || l.ends_with(".lua")
                || l.ends_with(".dll")
                || l.ends_with(".asi")
                || l.ends_with(".json")
                || nl.contains("ue4ss")
                || nl.contains("logicmods")
        });

        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            let norm_l = norm.to_lowercase();

            if has_real_mod_files
                && !norm.contains('/')
                && (l == "readme.txt"
                    || l == "readme.md"
                    || l == "changelog.txt"
                    || l == "license.txt")
            {
                continue;
            }

            let is_pak_bundle = l.ends_with(".pak")
                || l.ends_with(".ucas")
                || l.ends_with(".utoc")
                || l.ends_with(".sig");

            if norm_l.contains("logicmods/") && is_pak_bundle {
                *category_scores.entry(logic_cat_id.clone()).or_insert(0.0) += 30.0;
                let rel = Self::strip_unreal_prefix(norm, &logic_target);
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("{logic_target}/{rel}"),
                    file_name: filename.clone(),
                });
            } else if is_pak_bundle || (l.ends_with(".json") && has_real_mod_files) {
                *category_scores.entry(paks_cat_id.clone()).or_insert(0.0) += 25.0;
                let rel = Self::strip_unreal_prefix(norm, &paks_target);
                let rel_clean = if rel.is_empty() { filename.as_str() } else { rel };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("{paks_target}/{rel_clean}"),
                    file_name: filename.clone(),
                });
            } else if norm_l.contains("ue4ss/")
                || norm_l.contains("/scripts/")
                || l.ends_with(".lua")
                || l.ends_with(".dll")
                || l.ends_with(".asi")
                || (l.ends_with(".ini") && (norm_l.contains("ue4ss") || l == "ue4ss-settings.ini"))
            {
                *category_scores.entry(ue4ss_cat_id.clone()).or_insert(0.0) += 22.0;
                let rel = Self::strip_unreal_prefix(norm, &ue4ss_target);
                let rel_clean = if rel.is_empty() { filename.as_str() } else { rel };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("{ue4ss_target}/{rel_clean}"),
                    file_name: filename.clone(),
                });
            } else if Self::is_image_filename(filename) {
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: filename.clone(),
                    file_name: filename.clone(),
                });
            } else {
                *category_scores.entry(paks_cat_id.clone()).or_insert(0.0) += 2.0;
                let rel = Self::strip_unreal_prefix(norm, &paks_target);
                let rel_clean = if rel.is_empty() { filename.as_str() } else { rel };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: format!("{paks_target}/{rel_clean}"),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn analyze_recipe_entries(
        entries: &[(String, String)],
        clean_name: &str,
        profile: &GameProfile,
        recipe: &super::recipes::RecipeRules,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        let default_cat = profile
            .categories
            .first()
            .map(|c| c.id.as_str())
            .unwrap_or("Mods");
        let default_dir = profile
            .categories
            .first()
            .map(|c| c.target_dir.as_str())
            .unwrap_or("");

        for (norm, filename) in entries {
            if let Some(resolved) = recipe.resolve(norm, filename, clean_name, default_dir, entries)
            {
                let cat_id = resolved
                    .category
                    .unwrap_or_else(|| default_cat.to_string());
                let weight = if cat_id == "ReShade" || cat_id == "BepInEx" {
                    50.0
                } else if cat_id == "LogicMods" || cat_id == "Skins" {
                    30.0
                } else {
                    20.0
                };
                *category_scores.entry(cat_id).or_insert(0.0) += weight;
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: resolved.target_rel,
                    file_name: filename.clone(),
                });
            } else if Self::is_image_filename(filename)
                && matches!(profile.engine, super::profiles::GameEngineKind::Unreal)
            {
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: filename.clone(),
                    file_name: filename.clone(),
                });
            }
        }
    }

    fn is_unity_package_metadata_file(filename: &str) -> bool {
        let low = filename.to_ascii_lowercase();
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

    fn is_bepinex_framework_archive(entries: &[(String, String)]) -> bool {
        entries.iter().any(|(norm, filename)| {
            let l = filename.to_ascii_lowercase();
            let norm_l = norm.to_ascii_lowercase();
            matches!(
                l.as_str(),
                "winhttp.dll"
                    | "doorstop_config.ini"
                    | ".doorstop_version"
                    | "libdoorstop.so"
                    | "run_bepinex.sh"
                    | "bepinex.preloader.dll"
            ) || norm_l.contains("bepinex/core/")
        })
    }

    fn analyze_unity_entries(
        entries: &[(String, String)],
        profile: &GameProfile,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        if Self::is_bepinex_framework_archive(entries) {
            let cat_id = profile
                .categories
                .iter()
                .find(|c| c.id == "BepInEx")
                .or_else(|| profile.categories.first())
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "BepInEx".to_string());
            *category_scores.entry(cat_id).or_insert(0.0) += 100.0;
            for (norm, filename) in entries {
                let norm_l = norm.to_ascii_lowercase();
                let target = if let Some(pos) = norm_l.find("bepinex/") {
                    norm[pos..].to_string()
                } else if let Some(pos) = norm_l.find("doorstop_libs/") {
                    norm[pos..].to_string()
                } else {
                    filename.clone()
                };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: target,
                    file_name: filename.clone(),
                });
            }
            return;
        }

        let has_dll = entries
            .iter()
            .any(|(_, f)| f.to_ascii_lowercase().ends_with(".dll"));
        let has_active_txt = entries
            .iter()
            .any(|(_, f)| f.eq_ignore_ascii_case("active.txt"));
        let has_png = entries
            .iter()
            .any(|(_, f)| f.to_ascii_lowercase().ends_with(".png"));
        if !has_dll && has_active_txt && has_png {
            if let Some(skin_cat) = profile.categories.iter().find(|c| c.id == "Skins") {
                *category_scores.entry(skin_cat.id.clone()).or_insert(0.0) += 100.0;
                let base = skin_cat.target_dir.trim_matches('/');
                for (norm, filename) in entries {
                    let norm_l = norm.to_ascii_lowercase();
                    let rel = if let Some(pos) = norm_l.find("customizer/") {
                        &norm[pos + "customizer/".len()..]
                    } else {
                        norm.as_str()
                    };
                    let target = if base.is_empty() {
                        rel.to_string()
                    } else {
                        format!("{base}/{rel}")
                    };
                    file_mappings.push(FileMapping {
                        internal_path: norm.clone(),
                        target_relative_path: target,
                        file_name: filename.clone(),
                    });
                }
                return;
            }
        }

        let plugin_cat = profile
            .categories
            .iter()
            .find(|c| c.id == "Mods")
            .or_else(|| profile.categories.first())
            .cloned();
        let Some(c) = plugin_cat else {
            return;
        };
        let dir_clean = c.target_dir.trim_matches('/');
        let dir_low = dir_clean.to_ascii_lowercase();

        for (norm, filename) in entries {
            if Self::is_unity_package_metadata_file(filename) {
                continue;
            }
            let norm_l = norm.to_ascii_lowercase();
            *category_scores.entry(c.id.clone()).or_insert(0.0) += 10.0;
            let target = if dir_clean.is_empty() {
                norm.clone()
            } else if let Some(pos) = norm_l.find("bepinex/plugins/") {
                let tail = &norm[pos + "bepinex/plugins/".len()..];
                format!("{dir_clean}/{tail}")
            } else if let Some(pos) = norm_l.find(&format!("{dir_low}/")) {
                let tail = &norm[pos + dir_low.len() + 1..];
                format!("{dir_clean}/{tail}")
            } else {
                format!("{dir_clean}/{norm}")
            };
            file_mappings.push(FileMapping {
                internal_path: norm.clone(),
                target_relative_path: target,
                file_name: filename.clone(),
            });
        }
    }

    fn analyze_generic_entries(
        entries: &[(String, String)],
        profile: &GameProfile,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
            let norm_l = norm.to_lowercase();
            let mut matched_cat = None;

            for cat in &profile.categories {
                for pat in &cat.file_patterns {
                    let pat_clean = pat.trim_start_matches('*').to_lowercase();
                    if l.ends_with(&pat_clean) {
                        matched_cat = Some(cat.clone());
                        break;
                    }
                }
                if matched_cat.is_some() {
                    break;
                }
            }

            let cat = matched_cat.or_else(|| profile.categories.first().cloned());
            if let Some(c) = cat {
                *category_scores.entry(c.id.clone()).or_insert(0.0) += 5.0;
                let target = if c.target_dir.is_empty() {
                    norm.clone()
                } else {
                    let dir_low = c.target_dir.trim_matches('/').to_lowercase();
                    if let Some(pos) = norm_l.find(&format!("{dir_low}/")) {
                        format!("{}/{}", c.target_dir.trim_matches('/'), &norm[pos + dir_low.len() + 1..])
                    } else if norm_l.starts_with("bepinex/plugins/") && dir_low == "bepinex/plugins" {
                        norm.clone()
                    } else {
                        format!("{}/{}", c.target_dir.trim_matches('/'), filename)
                    }
                };
                file_mappings.push(FileMapping {
                    internal_path: norm.clone(),
                    target_relative_path: target,
                    file_name: filename.clone(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::game_defs::load_default_profiles;

    fn stellar_blade_profile() -> GameProfile {
        let dir = tempfile::tempdir().unwrap();
        load_default_profiles(dir.path())
            .into_iter()
            .find(|p| p.id == "stellar_blade")
            .unwrap()
    }

    #[test]
    fn analyzes_stellar_blade_paks_logicmods_ue4ss_and_reshade() {
        let profile = stellar_blade_profile();

        let paks = ModDetector::analyze_entries(
            &[
                "SB/Content/Paks/~mods/CustomOutfit/Suit_P.pak".into(),
                "SB/Content/Paks/~mods/CustomOutfit/Suit_P.ucas".into(),
                "SB/Content/Paks/~mods/CustomOutfit/Suit_P.utoc".into(),
                "SB/Content/Paks/~mods/CustomOutfit/suit.json".into(),
            ],
            &profile,
            "/tmp/StellarSuit-1496-1-0.zip",
        );
        assert_eq!(paks.primary_category, "Paks");
        assert!(paks
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Content/Paks/~mods/CustomOutfit/Suit_P.pak"));
        assert!(paks
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Content/Paks/~mods/CustomOutfit/suit.json"));

        let flat_paks = ModDetector::analyze_entries(
            &["EveSkin_P.pak".into(), "EveSkin_P.utoc".into(), "EveSkin_P.ucas".into()],
            &profile,
            "/tmp/EveSkin.zip",
        );
        assert_eq!(flat_paks.primary_category, "Paks");
        assert!(flat_paks
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Content/Paks/~mods/EveSkin_P.pak"));

        let logic = ModDetector::analyze_entries(
            &["SB/Content/Paks/LogicMods/CNS_Logic.pak".into()],
            &profile,
            "/tmp/CNS.zip",
        );
        assert_eq!(logic.primary_category, "LogicMods");
        assert_eq!(
            logic.file_mappings[0].target_relative_path,
            "SB/Content/Paks/LogicMods/CNS_Logic.pak"
        );

        let ue4ss = ModDetector::analyze_entries(
            &[
                "ue4ss/Mods/MyMod/Scripts/main.lua".into(),
                "dwmapi.dll".into(),
            ],
            &profile,
            "/tmp/ScriptMod.zip",
        );
        assert_eq!(ue4ss.primary_category, "UE4SS");
        assert!(ue4ss
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Binaries/Win64/ue4ss/Mods/MyMod/Scripts/main.lua"));

        let reshade = ModDetector::analyze_entries(
            &["MyPreset.ini".into(), "Bloom.fx".into()],
            &profile,
            "/tmp/StellarReShade.zip",
        );
        assert_eq!(reshade.primary_category, "ReShade");
        assert!(reshade
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Binaries/Win64/MyPreset.ini"));
        assert!(reshade
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path == "SB/Binaries/Win64/reshade-shaders/Shaders/Bloom.fx"));
    }

    #[test]
    fn detects_unreal_multi_packages_and_variants_without_leaking_images() {
        let profile = stellar_blade_profile();

        let multi_pkg = ModDetector::analyze_entries(
            &[
                "MainSuit/SuitA_P.pak".into(),
                "MainSuit/SuitA_P.ucas".into(),
                "MainSuit/preview.jpg".into(),
                "OptionalVisor/Visor_P.pak".into(),
                "OptionalVisor/preview.png".into(),
            ],
            &profile,
            "/tmp/MultiSuitPack-200-1-0.zip",
        );
        assert_eq!(multi_pkg.components.len(), 2);
        assert!(multi_pkg.variants.is_empty());
        assert!(!multi_pkg
            .file_mappings
            .iter()
            .any(|m| m.target_relative_path.contains("~mods/preview")));

        let variants = ModDetector::analyze_entries(
            &[
                "Color Red/EveSuit_P.pak".into(),
                "Color Blue/EveSuit_P.pak".into(),
            ],
            &profile,
            "/tmp/ColorPack.zip",
        );
        assert_eq!(variants.variants.len(), 2);
        assert!(variants.components.is_empty());
    }

    #[test]
    fn analyze_entries_ignores_bare_directory_entries_without_trailing_slash() {
        let profile = stellar_blade_profile();
        let proposal = ModDetector::analyze_entries(
            &[
                "SrPoolStrange Eve Viessa Hot Springs".into(),
                "SrPoolStrange Eve Viessa Hot Springs/mod_P.pak".into(),
            ],
            &profile,
            "/tmp/Viessa.rar",
        );
        assert_eq!(proposal.file_mappings.len(), 1);
        assert_eq!(
            proposal.file_mappings[0].internal_path,
            "SrPoolStrange Eve Viessa Hot Springs/mod_P.pak"
        );
    }
}
