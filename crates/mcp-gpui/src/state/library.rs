use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use mcp_core::engine::adoption::UntrackedModGroup;
use mcp_core::engine::catalog::{GameCatalog, ModItem};
use mcp_core::engine::game_state::GameStateResponse;
use mcp_core::engine::mod_sets::ModReference;

pub fn plural(count: usize, singular: &str, plural_form: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural_form}")
    }
}

pub fn format_active_mods_summary(active: usize, total: usize) -> String {
    if total == 1 {
        format!(
            "{active} de 1 mod {}",
            if active == 1 { "activo" } else { "activos" }
        )
    } else {
        format!("{active} de {total} mods activos")
    }
}

pub fn should_show_card_checkbox(hovered: bool, selected: bool, selected_count: usize) -> bool {
    hovered || selected || selected_count > 0
}

/// Separa prefijos/sufijos técnicos (`[pl000f] ...`, `... (pl000d) ...`, `pl000f - ...`, `wp0200_...`)
/// del título legible de la tarjeta para mostrar una etiqueta técnica discreta en monoespaciado.
pub fn split_mod_title_and_tech_tag(name: &str) -> (String, Option<String>) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return (String::new(), None);
    }

    // 1. Prefijo entre corchetes: `[pl000f] YoRHa Dress`
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((tag, title)) = rest.split_once(']') {
            let clean_tag = tag.trim();
            let clean_title = title.trim_start_matches([' ', '-', '_']).trim();
            if !clean_tag.is_empty() && !clean_title.is_empty() {
                return (clean_title.to_string(), Some(clean_tag.to_string()));
            }
        }
    }

    // 2. Sufijo entre corchetes: `YoRHa Dress [pl000f]`
    if let Some(prefix_part) = trimmed.strip_suffix(']') {
        if let Some((title, tag)) = prefix_part.rsplit_once('[') {
            let clean_tag = tag.trim();
            let clean_title = title.trim_end_matches([' ', '-', '_']).trim();
            if !clean_tag.is_empty() && !clean_title.is_empty() {
                return (clean_title.to_string(), Some(clean_tag.to_string()));
            }
        }
    }

    // 3. Código técnico entre paréntesis: `10H (pl000d) and 127-Type` / `Gayle (pl010d) - No prosthetic`
    let mut scan = trimmed;
    let mut offset = 0usize;
    while let Some(open_rel) = scan.find('(') {
        let after_open = &scan[open_rel + 1..];
        if let Some(close_rel) = after_open.find(')') {
            let inner = after_open[..close_rel].trim();
            if is_tech_code(inner) {
                let start = offset + open_rel;
                let end = start + 1 + close_rel + 1;
                let before = trimmed[..start].trim_end();
                let after = trimmed[end..].trim_start();
                let joined = match (before.is_empty(), after.is_empty()) {
                    (false, false) => format!("{before} {after}"),
                    (false, true) => before.to_string(),
                    (true, false) => after.to_string(),
                    (true, true) => String::new(),
                };
                if !joined.is_empty() {
                    return (joined, Some(inner.to_string()));
                }
            }
            let advance = open_rel + 1 + close_rel + 1;
            offset += advance;
            scan = &scan[advance..];
        } else {
            break;
        }
    }

    // 4. Código de recurso tipo `pl000f - Nombre`, `wp0200_Nombre`
    let sep_pos = trimmed.find(['-', '_', ' ']);
    if let Some(pos) = sep_pos {
        let head = trimmed[..pos].trim();
        let rest = trimmed[pos..]
            .trim_start_matches([' ', '-', '_'])
            .trim();
        if is_tech_code(head) && !rest.is_empty() {
            let humanized = rest.replace('_', " ").trim().to_string();
            if !humanized.is_empty() {
                return (humanized, Some(head.to_string()));
            }
        }
    }

    (trimmed.to_string(), None)
}

fn is_tech_code(token: &str) -> bool {
    let lower = token.to_lowercase();
    let known_prefixes = ["pl", "wp", "em", "bg", "ui", "ch", "it", "st", "ev", "pak"];
    if lower.len() < 4 || !lower.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    let has_digit = lower.chars().any(|c| c.is_ascii_digit());
    let has_known_prefix = known_prefixes.iter().any(|p| lower.starts_with(p));
    has_digit && has_known_prefix
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModExceptionState {
    Incomplete,
    Conflict,
    ExternallyModified,
}

impl ModExceptionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Incomplete => "Incompleto",
            Self::Conflict => "Conflicto",
            Self::ExternallyModified => "Modificado externamente",
        }
    }
}

pub fn detect_mod_exceptions(
    all_mods: &[&ModItem],
    game_state: Option<&GameStateResponse>,
    untracked: &[UntrackedModGroup],
) -> HashMap<String, Vec<ModExceptionState>> {
    let mut out: HashMap<String, Vec<ModExceptionState>> = HashMap::new();
    let mut active_file_owners: HashMap<String, Vec<String>> = HashMap::new();

    for m in all_mods {
        let key = mod_key(&m.category, &m.name);
        if is_mod_effectively_active(m, game_state) {
            for rel in m.library_files() {
                let norm = rel.replace('\\', "/").to_lowercase();
                active_file_owners.entry(norm).or_default().push(key.clone());
            }
        }
    }

    let conflicted_keys: HashSet<String> = active_file_owners
        .values()
        .filter(|owners| owners.len() > 1)
        .flat_map(|owners| owners.iter().cloned())
        .collect();

    let untracked_categories: HashSet<&str> = untracked
        .iter()
        .map(|g| g.suggested_category.as_str())
        .collect();

    for m in all_mods {
        let key = mod_key(&m.category, &m.name);
        let mut flags = Vec::new();
        if m.is_orphaned {
            flags.push(ModExceptionState::Incomplete);
        }
        if conflicted_keys.contains(&key) {
            flags.push(ModExceptionState::Conflict);
        }
        let modified_externally = if m.is_active {
            if let Some(st) = game_state {
                let slot_vanilla = st
                    .active_slots
                    .get(&m.category)
                    .is_some_and(|slot| slot.contains("Vanilla"));
                slot_vanilla || untracked_categories.contains(m.category.as_str())
            } else {
                false
            }
        } else {
            false
        };
        if modified_externally {
            flags.push(ModExceptionState::ExternallyModified);
        }
        if !flags.is_empty() {
            out.insert(key, flags);
        }
    }

    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Active,
    Incomplete,
    NoCover,
}

impl LibraryFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::Active => "Activos",
            Self::Incomplete => "Incompletos",
            Self::NoCover => "Sin portada",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    Name,
    Date,
    Size,
}

impl LibrarySort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Activos + Nombre",
            Self::Date => "Más recientes",
            Self::Size => "Mayor tamaño",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogLoadStatus {
    Idle,
    Loading,
    Ready,
    Error,
}

pub fn mod_key(category: &str, name: &str) -> String {
    let needs_escape = |s: &str| s.bytes().any(|b| b < 0x20 || b == b'"' || b == b'\\');
    if !needs_escape(category) && !needs_escape(name) {
        let mut out = String::with_capacity(category.len() + name.len() + 7);
        out.push_str("[\"");
        out.push_str(category);
        out.push_str("\",\"");
        out.push_str(name);
        out.push_str("\"]");
        return out;
    }
    serde_json::to_string(&(category, name)).unwrap_or_else(|_| format!("{category}\0{name}"))
}

pub fn mod_ref_key(reference: &ModReference) -> String {
    mod_key(&reference.category, &reference.name)
}

pub fn is_mod_effectively_active(mod_item: &ModItem, state: Option<&GameStateResponse>) -> bool {
    if mod_item.is_active {
        return true;
    }
    if let Some(st) = state {
        if let Some(active_name) = st.active_slots.get(&mod_item.category) {
            if active_name == &mod_item.name {
                return true;
            }
        }
        if st.active_mods.iter().any(|name| name == &mod_item.name) {
            return true;
        }
    }
    false
}

/// Natural numeric-aware case-insensitive comparison matching JS `localeCompare(..., { numeric: true, sensitivity: "base" })`.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek(), ib.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&ca), Some(&cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(&d) = ia.peek() {
                    if d.is_ascii_digit() {
                        na.push(d);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut nb = String::new();
                while let Some(&d) = ib.peek() {
                    if d.is_ascii_digit() {
                        nb.push(d);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let va = na.trim_start_matches('0');
                let vb = nb.trim_start_matches('0');
                let ord = va
                    .len()
                    .cmp(&vb.len())
                    .then_with(|| va.cmp(vb))
                    .then_with(|| na.len().cmp(&nb.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(&ca), Some(&cb)) => {
                ia.next();
                ib.next();
                let la = ca.to_lowercase();
                let lb = cb.to_lowercase();
                let ord = la.cmp(lb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn sort_filtered_mods(
    out: &mut Vec<&ModItem>,
    sort: LibrarySort,
    game_state: Option<&GameStateResponse>,
) {
    out.sort_by(|a, b| match sort {
        LibrarySort::Date => b
            .imported_at
            .cmp(&a.imported_at)
            .then_with(|| natural_cmp(&a.name, &b.name)),
        LibrarySort::Size => b
            .size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| natural_cmp(&a.name, &b.name)),
        LibrarySort::Name => {
            let act_a = is_mod_effectively_active(a, game_state);
            let act_b = is_mod_effectively_active(b, game_state);
            act_b
                .cmp(&act_a)
                .then_with(|| natural_cmp(&a.name, &b.name))
        }
    });
}

fn filter_library_core<'a>(
    mods: &'a [ModItem],
    category: &str,
    query: &str,
    filter: LibraryFilter,
    sort: LibrarySort,
    game_state: Option<&GameStateResponse>,
    kept_visible_keys: Option<&HashSet<String>>,
) -> Vec<&'a ModItem> {
    let search = query.trim().to_lowercase();
    let mut out: Vec<&'a ModItem> = mods
        .iter()
        .filter(|mod_item| {
            let matches_category = category == "ALL"
                || mod_item.category == category
                || mod_item.components.iter().any(|c| c.category == category);

            let matches_search = search.is_empty()
                || mod_item.name.to_lowercase().contains(&search)
                || mod_item.category.to_lowercase().contains(&search)
                || mod_item
                    .files
                    .iter()
                    .any(|f| f.to_lowercase().contains(&search))
                || mod_item
                    .components
                    .iter()
                    .any(|c| c.name.to_lowercase().contains(&search));

            let active = is_mod_effectively_active(mod_item, game_state);
            let matches_filter = match filter {
                LibraryFilter::All => true,
                LibraryFilter::Active => {
                    active
                        || kept_visible_keys
                            .is_some_and(|keys| keys.contains(&mod_key(&mod_item.category, &mod_item.name)))
                }
                LibraryFilter::Incomplete => mod_item.is_orphaned,
                LibraryFilter::NoCover => mod_item.preview_image.is_none() || mod_item.preview_hidden,
            };

            matches_category && matches_search && matches_filter
        })
        .collect();

    sort_filtered_mods(&mut out, sort, game_state);
    out
}

pub fn filter_library<'a>(
    mods: &'a [ModItem],
    category: &str,
    query: &str,
    filter: LibraryFilter,
    sort: LibrarySort,
    game_state: Option<&GameStateResponse>,
) -> Vec<&'a ModItem> {
    filter_library_core(mods, category, query, filter, sort, game_state, None)
}

pub fn filter_library_stable<'a>(
    mods: &'a [ModItem],
    category: &str,
    query: &str,
    filter: LibraryFilter,
    sort: LibrarySort,
    game_state: Option<&GameStateResponse>,
    pinned_order: &[String],
    kept_visible_keys: &HashSet<String>,
) -> Vec<&'a ModItem> {
    let mut out = filter_library_core(
        mods,
        category,
        query,
        filter,
        sort,
        game_state,
        Some(kept_visible_keys),
    );
    if !pinned_order.is_empty() {
        let pos: HashMap<&str, usize> = pinned_order
            .iter()
            .enumerate()
            .map(|(idx, key)| (key.as_str(), idx))
            .collect();
        out.sort_by_key(|m| {
            pos.get(mod_key(&m.category, &m.name).as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    out
}

/// Guards asynchronous refreshes against stale responses when switching games or issuing rapid refreshes.
#[derive(Debug, Default)]
pub struct GameRequestTracker {
    active_game_id: Option<String>,
    generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestToken {
    pub game_id: String,
    pub generation: u64,
}

impl GameRequestTracker {
    pub fn select_game(&mut self, game_id: impl Into<String>) {
        self.active_game_id = Some(game_id.into());
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn begin_request(&mut self, game_id: &str) -> RequestToken {
        self.generation = self.generation.wrapping_add(1);
        RequestToken {
            game_id: game_id.to_string(),
            generation: self.generation,
        }
    }

    /// Issues a request token tied to the current game without invalidating sibling sub-requests
    /// started in the same load batch.
    pub fn current_token(&self) -> Option<RequestToken> {
        self.active_game_id.as_ref().map(|id| RequestToken {
            game_id: id.clone(),
            generation: self.generation,
        })
    }

    pub fn is_current(&self, token: &RequestToken) -> bool {
        self.active_game_id.as_deref() == Some(token.game_id.as_str())
            && self.generation == token.generation
    }
}

#[derive(Debug, Clone)]
pub struct LoadedGameBundle {
    pub catalog: GameCatalog,
    pub game_state: Option<GameStateResponse>,
    pub untracked: Option<Vec<UntrackedModGroup>>,
    pub warnings: Vec<String>,
}

pub fn load_game_bundle_parts(
    catalog_res: Result<GameCatalog, String>,
    state_res: Result<GameStateResponse, String>,
    untracked_res: Result<Vec<UntrackedModGroup>, String>,
) -> Result<LoadedGameBundle, String> {
    let catalog = catalog_res?;
    let mut warnings = Vec::new();

    let game_state = match state_res {
        Ok(st) => Some(st),
        Err(err) => {
            warnings.push(format!("No se pudo leer el estado del juego: {err}"));
            None
        }
    };

    let untracked = match untracked_res {
        Ok(groups) => Some(groups),
        Err(err) => {
            warnings.push(format!("No se pudieron escanear mods externos: {err}"));
            None
        }
    };

    Ok(LoadedGameBundle {
        catalog,
        game_state,
        untracked,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcp_core::engine::catalog::ModComponent;

    fn sample_mod(name: &str, category: &str) -> ModItem {
        ModItem {
            name: name.to_string(),
            category: category.to_string(),
            path: format!("/tmp/{name}"),
            ..Default::default()
        }
    }

    #[test]
    fn filters_distinguish_active_incomplete_and_unassigned_covers() {
        let mut m1 = sample_mod("Skin 10", "Skin");
        m1.is_active = true;
        m1.preview_image = Some("/tmp/a/preview.png".into());
        m1.imported_at = 20;
        m1.size_bytes = 5;

        let mut m2 = sample_mod("Skin 2", "Skin");
        m2.is_orphaned = true;
        m2.imported_at = 10;
        m2.size_bytes = 100;

        let mut m3 = sample_mod("Pack", "Weapon");
        m3.size_bytes = 10;

        let mods = [m1, m2, m3];

        let active: Vec<_> = filter_library(&mods, "ALL", "", LibraryFilter::Active, LibrarySort::Name, None)
            .into_iter()
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(active, vec!["Skin 10"]);

        let incomplete: Vec<_> =
            filter_library(&mods, "ALL", "", LibraryFilter::Incomplete, LibrarySort::Name, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(incomplete, vec!["Skin 2"]);

        let no_cover =
            filter_library(&mods, "ALL", "", LibraryFilter::NoCover, LibrarySort::Name, None);
        assert_eq!(no_cover.len(), 2);
    }

    #[test]
    fn category_and_trimmed_search_include_modular_components_and_filenames() {
        let mut m1 = sample_mod("Skin 10", "Skin");
        m1.files = vec!["character.dat".into()];

        let mut m2 = sample_mod("Pack", "Weapon");
        m2.components = vec![ModComponent {
            id: "skin".into(),
            name: "Costume".into(),
            category: "Skin".into(),
            files: vec![],
            is_active: false,
            preview_image: None,
            ..Default::default()
        }];
        let mods = [m1, m2];

        let by_comp: Vec<_> =
            filter_library(&mods, "Skin", "  COSTUME  ", LibraryFilter::All, LibrarySort::Name, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(by_comp, vec!["Pack"]);

        let by_file: Vec<_> =
            filter_library(&mods, "Skin", "character.dat", LibraryFilter::All, LibrarySort::Name, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(by_file, vec!["Skin 10"]);
    }

    #[test]
    fn natural_sort_and_date_size_orders_work_without_mutating_input() {
        let mut m1 = sample_mod("Skin 10", "Skin");
        m1.size_bytes = 5;
        m1.imported_at = 20;

        let mut m2 = sample_mod("Skin 2", "Skin");
        m2.size_bytes = 100;
        m2.imported_at = 10;

        let mut m3 = sample_mod("Pack", "Weapon");
        m3.size_bytes = 10;

        let mods = [m1, m2, m3];

        let by_name: Vec<_> =
            filter_library(&mods, "ALL", "", LibraryFilter::All, LibrarySort::Name, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(by_name, vec!["Pack", "Skin 2", "Skin 10"]);

        let by_date: Vec<_> =
            filter_library(&mods, "ALL", "", LibraryFilter::All, LibrarySort::Date, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(by_date, vec!["Skin 10", "Skin 2", "Pack"]);

        let by_size: Vec<_> =
            filter_library(&mods, "ALL", "", LibraryFilter::All, LibrarySort::Size, None)
                .into_iter()
                .map(|m| m.name.as_str())
                .collect();
        assert_eq!(by_size, vec!["Skin 2", "Pack", "Skin 10"]);
    }

    #[test]
    fn selection_keys_cannot_collide_when_names_contain_separators() {
        assert_ne!(mod_key("A:B", "C"), mod_key("A", "B:C"));
        for (cat, name) in [
            ("2B", "Simple Mod"),
            ("Mods", "With \"Quotes\" and \\Slash"),
            ("Paks", "Line\nBreak"),
        ] {
            assert_eq!(
                mod_key(cat, name),
                serde_json::to_string(&(cat, name)).unwrap()
            );
        }
    }

    #[test]
    fn request_tracker_invalidates_stale_game_and_earlier_refresh_tokens() {
        let mut tracker = GameRequestTracker::default();
        tracker.select_game("A");
        let t_a = tracker.begin_request("A");
        tracker.select_game("B");
        let t_b = tracker.begin_request("B");
        assert!(!tracker.is_current(&t_a));
        assert!(tracker.is_current(&t_b));

        // Returning to A still invalidates the older A token
        tracker.select_game("A");
        assert!(!tracker.is_current(&t_a));
        assert!(!tracker.is_current(&t_b));

        let t_a2 = tracker.begin_request("A");
        let t_a3 = tracker.begin_request("A");
        assert!(!tracker.is_current(&t_a2));
        assert!(tracker.is_current(&t_a3));
    }

    #[test]
    fn partial_failures_preserve_valid_catalog_and_broken_catalog_fails() {
        let cat = GameCatalog::default();
        let ok = load_game_bundle_parts(
            Ok(cat),
            Err("access denied".into()),
            Err("scan unavailable".into()),
        )
        .unwrap();
        assert!(ok.game_state.is_none());
        assert!(ok.untracked.is_none());
        assert_eq!(ok.warnings.len(), 2);

        let broken = load_game_bundle_parts(
            Err("invalid JSON".into()),
            Ok(GameStateResponse {
                is_game_running: false,
                active_slots: Default::default(),
                active_weapons_count: 0,
                active_mods: vec![],
                reshade_active_preset: None,
            }),
            Ok(vec![]),
        );
        assert!(broken.is_err());
    }

    #[test]
    fn pinned_order_keeps_toggled_mod_in_place_until_cleared() {
        let mut active = sample_mod("Alpha Active", "2B");
        active.is_active = true;
        let middle = sample_mod("Beta Inactive", "2B");
        let target = sample_mod("Gamma Target", "2B");

        let mods_before = [active.clone(), middle.clone(), target.clone()];
        let initial_order: Vec<String> = filter_library(
            &mods_before,
            "ALL",
            "",
            LibraryFilter::All,
            LibrarySort::Name,
            None,
        )
        .into_iter()
        .map(|m| mod_key(&m.category, &m.name))
        .collect();
        assert_eq!(
            initial_order,
            vec![
                mod_key("2B", "Alpha Active"),
                mod_key("2B", "Beta Inactive"),
                mod_key("2B", "Gamma Target"),
            ]
        );

        // Activar "Gamma Target": con orden fijado, permanece en la posición 2
        let mut target_on = target;
        target_on.is_active = true;
        let mods_after = [active, middle, target_on];
        let empty_kept = HashSet::new();

        let stable_names: Vec<&str> = filter_library_stable(
            &mods_after,
            "ALL",
            "",
            LibraryFilter::All,
            LibrarySort::Name,
            None,
            &initial_order,
            &empty_kept,
        )
        .into_iter()
        .map(|m| m.name.as_str())
        .collect();
        assert_eq!(stable_names, vec!["Alpha Active", "Beta Inactive", "Gamma Target"]);

        // Sin orden fijado (por ejemplo tras actualización manual), vuelve al bloque de activos
        let resorted_names: Vec<&str> = filter_library_stable(
            &mods_after,
            "ALL",
            "",
            LibraryFilter::All,
            LibrarySort::Name,
            None,
            &[],
            &empty_kept,
        )
        .into_iter()
        .map(|m| m.name.as_str())
        .collect();
        assert_eq!(resorted_names, vec!["Alpha Active", "Gamma Target", "Beta Inactive"]);
    }

    #[test]
    fn active_filter_keeps_recently_deactivated_mod_temporarily_visible() {
        let mut m1 = sample_mod("First Active", "2B");
        m1.is_active = true;
        let m2_deactivated = sample_mod("Second Toggled Off", "2B");
        let mods = [m1, m2_deactivated];
        let pinned = vec![
            mod_key("2B", "First Active"),
            mod_key("2B", "Second Toggled Off"),
        ];
        let mut kept = HashSet::new();
        kept.insert(mod_key("2B", "Second Toggled Off"));

        let visible: Vec<&str> = filter_library_stable(
            &mods,
            "ALL",
            "",
            LibraryFilter::Active,
            LibrarySort::Name,
            None,
            &pinned,
            &kept,
        )
        .into_iter()
        .map(|m| m.name.as_str())
        .collect();
        assert_eq!(visible, vec!["First Active", "Second Toggled Off"]);

        let empty_kept = HashSet::new();
        let after_reset: Vec<&str> = filter_library_stable(
            &mods,
            "ALL",
            "",
            LibraryFilter::Active,
            LibrarySort::Name,
            None,
            &[],
            &empty_kept,
        )
        .into_iter()
        .map(|m| m.name.as_str())
        .collect();
        assert_eq!(after_reset, vec!["First Active"]);
    }
}
