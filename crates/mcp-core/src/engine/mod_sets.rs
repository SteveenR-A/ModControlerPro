use super::{backups, catalog::GameCatalog, profiles::GameProfile};
use crate::error::AppError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModReference {
    pub category: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModSet {
    pub name: String,
    pub mods: Vec<ModReference>,
}

pub fn list(profile: &GameProfile) -> Result<Vec<ModSet>, AppError> {
    let path = profile.get_library_dir().join("mod-sets.json");
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn save(profile: &GameProfile, catalog: &GameCatalog, mut set: ModSet) -> Result<(), AppError> {
    set.name = set.name.trim().to_string();
    if set.name.is_empty() || set.name.chars().count() > 80 || set.mods.is_empty() {
        return Err(AppError::Custom(
            "El conjunto necesita un nombre (máximo 80 caracteres) y al menos un mod".into(),
        ));
    }
    set.mods.sort();
    set.mods.dedup();
    for item in &set.mods {
        if !profile.categories.iter().any(|c| c.id == item.category)
            || !catalog
                .categories
                .get(&item.category)
                .is_some_and(|m| m.contains_key(&item.name))
        {
            return Err(AppError::NotFound(format!(
                "Mod ajeno o ausente: {}/{}",
                item.category, item.name
            )));
        }
    }
    let mut sets = list(profile)?;
    sets.retain(|s| s.name != set.name);
    if sets.len() >= 50 {
        return Err(AppError::Custom("Máximo 50 conjuntos por juego".into()));
    }
    sets.push(set);
    sets.sort_by(|a, b| a.name.cmp(&b.name));
    backups::write(
        &profile.get_library_dir().join("mod-sets.json"),
        &serde_json::to_vec_pretty(&sets)?,
    )?;
    Ok(())
}

pub fn delete(profile: &GameProfile, name: &str) -> Result<(), AppError> {
    let mut sets = list(profile)?;
    sets.retain(|s| s.name != name);
    backups::write(
        &profile.get_library_dir().join("mod-sets.json"),
        &serde_json::to_vec_pretty(&sets)?,
    )?;
    Ok(())
}
