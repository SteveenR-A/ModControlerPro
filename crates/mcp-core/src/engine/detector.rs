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
        let mut name = stem.to_string();

        // 1. Remover timestamp ISO de Nexus y tokens de descarga (ej: " 815 1 2026-08-15T17-36Z uhO0pkP6n")
        if let Ok(re) = Regex::new(r"\s+\d+\s+\d+\s+\d{4}-\d{2}-\d{2}T[\d\-Zz]+\s+[a-zA-Z0-9]+") {
            name = re.replace_all(&name, "").to_string();
        }

        // 2. Remover fechas completas: _2024-05-12 o 2024-05-12T...
        if let Ok(re) = Regex::new(r"[\s_]\d{4}[-_]\d{2}[-_]\d{2}(T[\d\-Zz]+)?") {
            name = re.replace_all(&name, "").to_string();
        }

        // 3. Remover sufijos de Nexus: -<mod_id>-<ver>-<timestamp> (ej: "-719-1-0-1757290038")
        if let Ok(re) = Regex::new(r"-\d+-\d+.*$") {
            name = re.replace_all(&name, "").to_string();
        }

        // 4. Remover hashes largos alfanuméricos al final (_a1b2c3d4e5f6)
        if let Ok(re) = Regex::new(r"[\s_\-][a-fA-F0-9]{10,}$") {
            name = re.replace_all(&name, "").to_string();
        }

        // 5. Normalizar espacios alrededor de paréntesis pegados: "Vanilla(Dirty)" -> "Vanilla (Dirty)"
        if let Ok(re) = Regex::new(r"([a-zA-Z0-9])\(") {
            name = re.replace_all(&name, "$1 (").to_string();
        }
        if let Ok(re) = Regex::new(r"\)([a-zA-Z0-9])") {
            name = re.replace_all(&name, ") $1").to_string();
        }

        // 6. Reemplazar múltiples guiones bajos o dobles espacios
        if let Ok(re) = Regex::new(r"[_]+") {
            name = re.replace_all(&name, " ").to_string();
        }
        if let Ok(re) = Regex::new(r"\s{2,}") {
            name = re.replace_all(&name, " ").to_string();
        }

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

        // Normalizar rutas internas
        let norm_entries: Vec<(String, String)> = entries
            .iter()
            .filter(|e| !e.ends_with('/') && !e.ends_with('\\'))
            .map(|e| {
                let norm = e.replace('\\', "/");
                let filename = norm.split('/').last().unwrap_or("").to_string();
                (norm, filename)
            })
            .collect();

        // 1. Análisis heurístico según perfil de juego
        if profile.id == "nier_automata" {
            Self::analyze_nier_entries(
                &norm_entries,
                &clean_name,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else if profile.id == "nier_replicant" {
            Self::analyze_replicant_entries(
                &norm_entries,
                &clean_name,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else if profile.id == "black_myth_wukong" {
            Self::analyze_wukong_entries(
                &norm_entries,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else if profile.id == "elden_ring" {
            Self::analyze_elden_entries(
                &norm_entries,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else if profile.id == "alice_madness_returns" {
            Self::analyze_alice_entries(
                &norm_entries,
                &clean_name,
                profile,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
        } else {
            // Perfil genérico / custom
            Self::analyze_generic_entries(
                &norm_entries,
                profile,
                &mut category_scores,
                &mut file_mappings,
                &mut has_flat_files,
            );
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
            Self::detect_components_and_variants(&file_mappings, &norm_entries);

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

    pub fn detect_components_and_variants(
        file_mappings: &[FileMapping],
        entries: &[(String, String)],
    ) -> (Vec<ModComponent>, Vec<ModVariant>) {
        let mut components: Vec<ModComponent> = Vec::new();
        let mut variants: Vec<ModVariant> = Vec::new();

        // 1. Detección de Componentes (Separación Trajes / Armas)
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
            });
            components.push(ModComponent {
                id: "comp_weapon".to_string(),
                name: "Armas Temáticas".to_string(),
                category: "Weapon".to_string(),
                files: weapon_files,
                is_active: true,
            });
        }

        // 2. Detección de Variantes por subcarpetas (ej: "No Skirt", "With Skirt", "Option 1", "Color", etc.)
        let mut folder_groups: HashMap<String, Vec<String>> = HashMap::new();
        for (norm, filename) in entries {
            let parts: Vec<&str> = norm.split('/').collect();
            if parts.len() >= 2 {
                let folder = parts[0].trim();
                let f_low = folder.to_lowercase();
                if f_low.contains("option")
                    || f_low.contains("skirt")
                    || f_low.contains("visor")
                    || f_low.contains("color")
                    || f_low.contains("ver")
                    || f_low.contains("alt")
                    || f_low.contains("skin")
                    || f_low.contains("falda")
                    || f_low.contains("v1")
                    || f_low.contains("v2")
                {
                    folder_groups
                        .entry(folder.to_string())
                        .or_default()
                        .push(filename.clone());
                }
            }
        }

        if folder_groups.len() >= 2 {
            let mut sorted_groups: Vec<_> = folder_groups.into_iter().collect();
            sorted_groups.sort_by(|a, b| a.0.cmp(&b.0));
            for (idx, (folder_name, files)) in sorted_groups.into_iter().enumerate() {
                variants.push(ModVariant {
                    id: format!("var_{}", idx),
                    name: folder_name,
                    files,
                });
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

    fn analyze_generic_entries(
        entries: &[(String, String)],
        profile: &GameProfile,
        category_scores: &mut HashMap<String, f32>,
        file_mappings: &mut Vec<FileMapping>,
        _has_flat_files: &mut bool,
    ) {
        for (norm, filename) in entries {
            let l = filename.to_lowercase();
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
                    filename.clone()
                } else {
                    format!("{}/{}", c.target_dir, filename)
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
